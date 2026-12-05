//! The FFmpeg playback stream: a decode thread that runs the sidecar (or replays cached PCM) and
//! the [`PcmStreamSource`] the feeder reads its chunks from.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use rodio::Source;

use super::engine::OutputEngine;
use super::sources::{BlockSampleInput, BlockSource, Blocks};
use super::{AudioTrackSource, Cmd, lock_mutex};
use crate::cache::DecodedPcm;
use crate::decoder::{AudioDecodeErrorCode, DecodeCancelToken, DecodeOptions, stream_audio_pcm};

/// Decoded PCM chunk queue depth between the FFmpeg helper and the feeder.
const STREAM_PCM_QUEUE_CAPACITY: usize = 64;

pub(super) struct BuiltStream {
    /// Raw PCM in the FFmpeg output format; ReplayGain is already applied.
    pub(super) source: Box<dyn BlockSource>,
    pub(super) worker: DecodeWorker,
}

/// The thread that runs FFmpeg for a stream. Dropping it cancels the decode and joins the
/// thread, which kills and reaps the child process.
pub(super) struct DecodeWorker {
    pub(super) cancel: DecodeCancelToken,
    pub(super) thread: Option<JoinHandle<()>>,
}

impl Drop for DecodeWorker {
    fn drop(&mut self) {
        self.cancel.cancel();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

pub(super) fn build_stream_source(
    engine: &OutputEngine,
    source: &AudioTrackSource,
    seek_seconds: f64,
) -> Result<BuiltStream, String> {
    let (sample_rate, channels) = output_format(source);
    let (start_ms, duration_ms) = stream_window(source, seek_seconds);
    let cancel = DecodeCancelToken::new();
    let (tx, rx) = mpsc::sync_channel::<Arc<[f32]>>(STREAM_PCM_QUEUE_CAPACITY);
    let path = source.file_path.clone();
    let worker_cancel = cancel.clone();
    let worker_error = Arc::clone(&engine.stream_error);
    let worker_ready = Arc::clone(&engine.stream_ready);
    let worker_cvar = Arc::clone(&engine.stream_cvar);
    let worker_wake = engine.shared.cmd_tx.clone();
    let workers_spawned = Arc::clone(&engine.shared.telemetry.stream_workers_spawned);
    let workers_reaped = Arc::clone(&engine.shared.telemetry.stream_workers_reaped);
    let workers_active = Arc::clone(&engine.shared.telemetry.stream_workers_active);
    let options = DecodeOptions {
        sample_rate: Some(sample_rate),
        channels: Some(channels),
        start_ms,
        duration_ms,
        replay_gain_db: source.replay_gain_db,
        eq_bands: Vec::new(),
        cancel: Some(worker_cancel.clone()),
        ffmpeg_path: engine.shared.ffmpeg_path.clone(),
    };
    let cache = lock_mutex(&engine.shared.playback_cache).clone();
    let track_id = source.track_id;
    workers_spawned.fetch_add(1, Ordering::Relaxed);
    workers_active.fetch_add(1, Ordering::Relaxed);
    let handle = match thread::Builder::new()
        .name("rv-audio-decode".to_owned())
        .spawn(move || {
            struct WorkerReapGuard {
                reaped: Arc<AtomicU64>,
                active: Arc<AtomicU64>,
            }
            impl Drop for WorkerReapGuard {
                fn drop(&mut self) {
                    self.reaped.fetch_add(1, Ordering::Relaxed);
                    self.active.fetch_sub(1, Ordering::Relaxed);
                }
            }
            let _reap_guard = WorkerReapGuard {
                reaped: workers_reaped,
                active: workers_active,
            };
            let signal_ready = || {
                if !worker_ready.swap(true, Ordering::Release) {
                    let _guard = lock_mutex(&worker_error);
                    worker_cvar.notify_all();
                }
            };
            let send = |mut samples: Arc<[f32]>| {
                while !worker_cancel.is_cancelled() {
                    let seen_seq = worker_cancel.sync_seq();
                    match tx.try_send(samples) {
                        Ok(()) => {
                            signal_ready();
                            return;
                        }
                        Err(mpsc::TrySendError::Full(returned)) => {
                            samples = returned;
                            // Woken immediately when the feeder drains a slot or cancel fires.
                            worker_cancel.wait_sync_since(seen_seq, Duration::from_millis(5));
                        }
                        Err(mpsc::TrySendError::Disconnected(_)) => {
                            worker_cancel.cancel();
                            return;
                        }
                    }
                }
            };
            let decoded = cache.as_ref().map_or(DecodedPcm::Miss(None), |cache| {
                cache.decoded_pcm(track_id, &path, &options, false)
            });
            match decoded {
                DecodedPcm::Hit(chunks) => {
                    for chunk in chunks {
                        send(chunk);
                        if worker_cancel.is_cancelled() {
                            break;
                        }
                    }
                }
                DecodedPcm::Miss(fill) => {
                    let result = stream_audio_pcm(
                        &path,
                        |chunk| {
                            let samples: Arc<[f32]> = Arc::from(chunk);
                            if let Some(fill) = &fill {
                                fill.push(Arc::clone(&samples));
                            }
                            send(samples);
                        },
                        &options,
                    );
                    if !worker_cancel.is_cancelled() {
                        let maybe_err = match result {
                            Err(err) if err.code != AudioDecodeErrorCode::Cancelled => {
                                Some(err.message)
                            }
                            Ok(summary) if summary.total_frames == 0 => {
                                Some("FFmpeg decoded no audio frames".to_owned())
                            }
                            Ok(_) => {
                                if let Some(fill) = fill {
                                    fill.finish();
                                }
                                None
                            }
                            _ => None,
                        };
                        if maybe_err.is_some() {
                            *lock_mutex(&worker_error) = maybe_err;
                            worker_cvar.notify_all();
                            let _ = worker_wake.send(Cmd::Wake);
                        }
                    }
                }
            }
            worker_ready.store(true, Ordering::Release);
            let _guard = lock_mutex(&worker_error);
            worker_cvar.notify_all();
        }) {
        Ok(handle) => handle,
        Err(err) => {
            engine
                .shared
                .telemetry
                .stream_workers_reaped
                .fetch_add(1, Ordering::Relaxed);
            engine
                .shared
                .telemetry
                .stream_workers_active
                .fetch_sub(1, Ordering::Relaxed);
            return Err(err.to_string());
        }
    };
    let stream = PcmStreamSource {
        rx,
        buf: Arc::default(),
        index: 0,
        cancel_countdown: 0,
        channels,
        sample_rate,
        duration: Some(Duration::from_secs_f64(
            (source.duration_secs() - seek_seconds).max(0.0),
        )),
        cancel: cancel.clone(),
        release: Arc::clone(&engine.release),
    };
    Ok(BuiltStream {
        source: Box::new(Blocks(stream)),
        worker: DecodeWorker {
            cancel,
            thread: Some(handle),
        },
    })
}

pub(super) fn output_format(source: &AudioTrackSource) -> (u32, u16) {
    let sample_rate = source
        .sample_rate
        .and_then(|value| u32::try_from(value).ok())
        .filter(|value| *value > 0)
        .unwrap_or(48_000);
    (sample_rate, 2)
}

pub(super) fn stream_window(
    source: &AudioTrackSource,
    seek_seconds: f64,
) -> (Option<f64>, Option<f64>) {
    let seek_ms = (seek_seconds.max(0.0)) * 1000.0;
    let origin = source.cue_start_ms.unwrap_or(0) as f64;
    let start = origin + seek_ms;
    // `-t` is a CUE slice bound only. A whole-file `duration_ms` must not cap the stream.
    let duration = source
        .cue_stop_ms()
        .map(|end| end as f64 - start)
        .filter(|remaining| *remaining > 0.0);
    let start = (start > 0.0).then_some(start);
    (start, duration)
}

/// The FFmpeg PCM chunks, read on the feeder thread. A read waits for the next chunk only when it
/// has no whole frame to return.
pub(super) struct PcmStreamSource {
    pub(super) rx: Receiver<Arc<[f32]>>,
    pub(super) buf: Arc<[f32]>,
    pub(super) index: usize,
    pub(super) cancel_countdown: usize,
    pub(super) channels: u16,
    pub(super) sample_rate: u32,
    pub(super) duration: Option<Duration>,
    pub(super) cancel: DecodeCancelToken,
    pub(super) release: Arc<AtomicBool>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ChunkFetch {
    Ready,
    Empty,
    Eof,
}

impl PcmStreamSource {
    #[inline]
    fn is_stopped(&self) -> bool {
        self.cancel.is_cancelled() || self.release.load(Ordering::Acquire)
    }

    fn recv_next_chunk(&mut self, block_if_empty: bool) -> ChunkFetch {
        if self.is_stopped() {
            return ChunkFetch::Eof;
        }
        match self.rx.try_recv() {
            Ok(chunk) if !chunk.is_empty() => {
                self.cancel.notify_sync_waiters();
                self.buf = chunk;
                self.index = 0;
                return ChunkFetch::Ready;
            }
            Err(mpsc::TryRecvError::Disconnected) => return ChunkFetch::Eof,
            Ok(_) | Err(mpsc::TryRecvError::Empty) => {
                if !block_if_empty {
                    return ChunkFetch::Empty;
                }
            }
        }
        loop {
            if self.is_stopped() {
                return ChunkFetch::Eof;
            }
            match self.rx.recv_timeout(Duration::from_millis(5)) {
                Err(mpsc::RecvTimeoutError::Disconnected) => return ChunkFetch::Eof,
                Ok(chunk) if chunk.is_empty() => {
                    self.cancel.notify_sync_waiters();
                }
                Ok(chunk) => {
                    self.cancel.notify_sync_waiters();
                    self.buf = chunk;
                    self.index = 0;
                    return ChunkFetch::Ready;
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
            }
        }
    }

    fn read_block_inner(&mut self, dst: &mut [f32]) -> (usize, bool) {
        if self.is_stopped() {
            return (0, true);
        }
        let ch = usize::from(self.channels.max(1));
        let aligned_cap = (dst.len() / ch) * ch;
        let mut written = 0_usize;
        while written < aligned_cap {
            if self.index < self.buf.len() {
                let take = (aligned_cap - written).min(self.buf.len() - self.index);
                dst[written..written + take]
                    .copy_from_slice(&self.buf[self.index..self.index + take]);
                self.index += take;
                written += take;
                continue;
            }
            // Wait for FFmpeg only with no whole frame to hand back.
            let need_frame = written < ch;
            match self.recv_next_chunk(need_frame) {
                ChunkFetch::Ready => {}
                ChunkFetch::Empty => return (written, false),
                ChunkFetch::Eof => return (written, true),
            }
        }
        (written, false)
    }

    #[cfg(test)]
    pub(super) fn read_block(&mut self, dst: &mut [f32]) -> usize {
        self.read_block_inner(dst).0
    }
}

impl BlockSampleInput for PcmStreamSource {
    fn fill_block(&mut self, dst: &mut [f32]) -> (usize, bool) {
        self.read_block_inner(dst)
    }
}

impl Iterator for PcmStreamSource {
    type Item = f32;

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        if self.index < self.buf.len() {
            if self.cancel_countdown == 0 {
                if self.is_stopped() {
                    return None;
                }
                self.cancel_countdown = 256;
            }
            self.cancel_countdown -= 1;
            let sample = self.buf[self.index];
            self.index += 1;
            return Some(sample);
        }
        self.cancel_countdown = 256;
        if self.recv_next_chunk(true) != ChunkFetch::Ready {
            return None;
        }
        let sample = self.buf[0];
        self.index = 1;
        Some(sample)
    }
}

impl Source for PcmStreamSource {
    fn current_span_len(&self) -> Option<usize> {
        None
    }

    fn channels(&self) -> rodio::ChannelCount {
        rodio::ChannelCount::new(self.channels.max(1)).expect("channel count")
    }

    fn sample_rate(&self) -> rodio::SampleRate {
        rodio::SampleRate::new(self.sample_rate.max(1)).expect("sample rate")
    }

    fn total_duration(&self) -> Option<Duration> {
        self.duration
    }

    fn try_seek(&mut self, _pos: Duration) -> Result<(), rodio::source::SeekError> {
        Err(rodio::source::SeekError::NotSupported {
            underlying_source: "PcmStreamSource",
        })
    }
}
