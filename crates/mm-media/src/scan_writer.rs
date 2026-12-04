//! The single database writer behind a scan: rows stream in over a bounded channel and are
//! committed in batches while the readers keep going.
//!
//! Memory stays bounded by the batch size: the writer holds at most one batch, the channel at
//! most `batch_size` more rows, and each reader at most the one row it is handing over.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicUsize, Ordering};
use std::time::Duration;

use mm_db::{LibraryRepository, NewTrack};
use tokio::sync::mpsc;
use tokio::time::Instant;

use crate::scanner::{ScanError, scan_worker_error};

/// A partial batch older than this is committed even if no further rows arrive, so a slow
/// source (network share, ffprobe fallbacks) still makes durable progress.
pub(crate) const FLUSH_INTERVAL: Duration = Duration::from_secs(1);

/// Shared between the readers, the progress reporter and the writer.
#[derive(Default)]
pub(crate) struct WriterState {
    added: AtomicI64,
    updated: AtomicI64,
    buffered: AtomicUsize,
    peak_buffered: AtomicUsize,
    failed: AtomicBool,
}

impl WriterState {
    /// Rows the writer has committed as inserts so far.
    pub(crate) fn added(&self) -> i64 {
        self.added.load(Ordering::SeqCst)
    }

    /// Rows the writer has committed as updates so far.
    pub(crate) fn updated(&self) -> i64 {
        self.updated.load(Ordering::SeqCst)
    }

    /// `rows` were built and now wait for a commit.
    pub(crate) fn produced(&self, rows: usize) {
        let now = self.buffered.fetch_add(rows, Ordering::SeqCst) + rows;
        self.peak_buffered.fetch_max(now, Ordering::SeqCst);
    }

    /// `rows` were committed or dropped.
    pub(crate) fn released(&self, rows: usize) {
        self.buffered.fetch_sub(rows, Ordering::SeqCst);
    }

    /// The scan failed: the writer drops its partial batch instead of committing it. Must be
    /// set before the last row sender is dropped.
    pub(crate) fn mark_failed(&self) {
        self.failed.store(true, Ordering::SeqCst);
    }

    fn failed(&self) -> bool {
        self.failed.load(Ordering::SeqCst)
    }

    #[cfg(test)]
    pub(crate) fn peak_buffered(&self) -> usize {
        self.peak_buffered.load(Ordering::SeqCst)
    }
}

/// Deterministic scan counters for tests (`ScanOptions::probe`).
#[cfg(test)]
#[derive(Default)]
pub(crate) struct ScanProbe {
    /// Commit only full batches (and the final remainder), never on the timer.
    pub(crate) disable_time_flush: bool,
    pub(crate) peak_buffered_rows: AtomicUsize,
    pub(crate) committed_batches: AtomicUsize,
    pub(crate) committed_rows: AtomicUsize,
    pub(crate) max_batch_rows: AtomicUsize,
}

pub(crate) struct RowWriter {
    pub(crate) repo: LibraryRepository,
    pub(crate) worklist_id: Option<i64>,
    pub(crate) batch_size: usize,
    pub(crate) flush_interval: Option<Duration>,
    pub(crate) state: Arc<WriterState>,
    #[cfg(test)]
    pub(crate) probe: Option<Arc<ScanProbe>>,
}

impl RowWriter {
    /// Upserts `batch` (and its worklist membership) in one transaction on the blocking pool,
    /// then empties it, keeping its allocation.
    async fn commit(&self, batch: &mut Vec<NewTrack>) -> Result<(), ScanError> {
        if batch.is_empty() {
            return Ok(());
        }
        let rows = std::mem::take(batch);
        let count = rows.len();
        let repo = self.repo.clone();
        let worklist_id = self.worklist_id;
        let joined = tokio::task::spawn_blocking(move || {
            let report = repo.upsert_tracks_into_worklist(&rows, worklist_id);
            (report, rows)
        })
        .await;
        self.state.released(count);
        let (report, mut rows) = joined.map_err(scan_worker_error)?;
        let report = report?;
        self.state
            .added
            .fetch_add(report.inserted, Ordering::SeqCst);
        self.state
            .updated
            .fetch_add(report.updated, Ordering::SeqCst);
        #[cfg(test)]
        if let Some(probe) = &self.probe {
            probe.committed_batches.fetch_add(1, Ordering::SeqCst);
            probe.committed_rows.fetch_add(count, Ordering::SeqCst);
            probe.max_batch_rows.fetch_max(count, Ordering::SeqCst);
        }
        rows.clear();
        *batch = rows;
        Ok(())
    }

    /// Receives rows until every sender is gone, committing each full batch, and a partial
    /// batch after [`FLUSH_INTERVAL`]. The final partial batch is committed unless the scan
    /// was marked failed. On a database error it stops, closing the channel so readers fail
    /// fast instead of waiting on a full channel.
    pub(crate) async fn run(self, mut rows: mpsc::Receiver<NewTrack>) -> Result<(), ScanError> {
        let mut batch = Vec::with_capacity(self.batch_size);
        let mut deadline: Option<Instant> = None;
        let result = loop {
            let received = match deadline {
                Some(at) => tokio::select! {
                    row = rows.recv() => Some(row),
                    () = tokio::time::sleep_until(at) => None,
                },
                None => Some(rows.recv().await),
            };
            match received {
                Some(Some(row)) => {
                    if batch.is_empty() {
                        deadline = self
                            .flush_interval
                            .map(|interval| Instant::now() + interval);
                    }
                    batch.push(row);
                    if batch.len() >= self.batch_size {
                        deadline = None;
                        if let Err(error) = self.commit(&mut batch).await {
                            break Err(error);
                        }
                    }
                }
                Some(None) => {
                    if self.state.failed() {
                        break Ok(());
                    }
                    break self.commit(&mut batch).await;
                }
                None => {
                    deadline = None;
                    if !self.state.failed()
                        && let Err(error) = self.commit(&mut batch).await
                    {
                        break Err(error);
                    }
                }
            }
        };
        rows.close();
        let mut dropped = batch.len();
        while rows.try_recv().is_ok() {
            dropped += 1;
        }
        self.state.released(dropped);
        #[cfg(test)]
        if let Some(probe) = &self.probe {
            probe
                .peak_buffered_rows
                .store(self.state.peak_buffered(), Ordering::SeqCst);
        }
        result
    }
}
