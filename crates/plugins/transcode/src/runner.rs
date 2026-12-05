//! Bridges the media worker pool to the queue's progress and result state.

use std::path::PathBuf;

use futures::StreamExt as _;
#[cfg(any(test, feature = "test-support"))]
use rv_core::RpcErrorPayload;
use rv_media::TranscodeTracksRequest;

use super::*;

#[cfg(any(test, feature = "test-support"))]
pub async fn transcode_with_progress(
    app: &rv_app::AppService,
    request: TranscodeTracksRequest,
    mut progress: impl FnMut(usize, Option<String>),
    cancel_after_publish: bool,
    pause_before_track: Option<(usize, tokio::sync::oneshot::Receiver<()>)>,
) -> Result<(TranscodeTracksResult, bool), RpcErrorPayload> {
    let mut report = TranscodeTracksResult {
        completed: 0,
        failed: 0,
        skipped: 0,
        outcomes: Vec::new(),
    };
    let (split, pause) = pause_before_track.map_or((0, None), |(index, gate)| (index, Some(gate)));
    if split > 0 {
        let mut first = request.clone();
        first.track_ids.truncate(split);
        let (part, cancelled) = app
            .transcode_start_with_progress(&first, &mut progress)
            .await?;
        report = part;
        if cancelled {
            return Ok((report, true));
        }
    }
    let mut remaining = request.clone();
    remaining.track_ids = request.track_ids.into_iter().skip(split).collect();
    if let Some(pause) = pause {
        let path = app
            .get_tracks(&TrackIdsParams {
                ids: remaining.track_ids.iter().copied().take(1).collect(),
            })
            .ok()
            .and_then(|tracks| tracks.first().map(|track| track.row.path.clone()));
        progress(report.outcomes.len(), path);
        let _ = pause.await;
    }
    if remaining
        .cancel
        .as_ref()
        .is_some_and(|flag| flag.load(Ordering::Relaxed))
    {
        return Ok((report, true));
    }
    if cancel_after_publish {
        remaining.track_ids.truncate(1);
    }
    let offset = report.outcomes.len();
    let cancel = remaining.cancel.clone();
    let (part, cancelled) = app
        .transcode_start_with_progress(&remaining, |count, path| {
            progress(offset + count, path);
            if cancel_after_publish
                && count > 0
                && let Some(cancel) = &cancel
            {
                cancel.store(true, Ordering::Relaxed);
            }
        })
        .await?;
    report.completed += part.completed;
    report.failed += part.failed;
    report.skipped += part.skipped;
    report.outcomes.extend(part.outcomes);
    Ok((report, cancelled))
}

impl TranscodeView {
    pub(super) fn start(&mut self, cx: &mut Context<Self>) {
        if self.running(cx) || self.presets.is_empty() {
            return;
        }
        let queue = self.tab(cx);
        let Some(worklist_id) = queue.worklist_id else {
            return;
        };
        if queue.target_track_ids.is_empty() {
            return;
        }
        let dest = rv_core::js_trim(&self.dest_text).to_owned();
        let mut seen = HashSet::new();
        let ids = queue
            .target_track_ids
            .iter()
            .copied()
            .filter(|id| seen.insert(*id))
            .collect::<Vec<_>>();
        let total = ids.len();
        let cancel = Arc::new(AtomicBool::new(false));
        let request = TranscodeTracksRequest {
            worklist_id,
            track_ids: ids,
            preset_id: queue.preset_id,
            dest_dir: (!dest.is_empty()).then(|| PathBuf::from(&dest)),
            cancel: Some(cancel.clone()),
        };
        let tab = self.tab_id.clone();
        let services = self.host.services();
        let app = services.app(cx);
        services.begin_long_task(&tab, cx);
        self.jobs.update(cx, |store, cx| {
            store.entries.remove(&tab);
            store.entries.insert(
                ACTIVE_JOB.into(),
                Job::Running(JobProgress {
                    queue: Rc::new(queue),
                    total,
                    processed: 0,
                    current_path: None,
                    cancel: cancel.clone(),
                }),
            );
            cx.notify();
        });
        let (progress_tx, mut progress_rx) =
            futures::channel::mpsc::unbounded::<(usize, Option<String>)>();
        let progress_store = self.jobs.downgrade();
        cx.spawn(async move |_, cx| {
            while let Some((processed, path)) = progress_rx.next().await {
                let _ = progress_store.update(cx, |store, cx| {
                    if let Some(Job::Running(progress)) = store.entries.get_mut(ACTIVE_JOB)
                        && Arc::ptr_eq(&progress.cancel, &cancel)
                    {
                        progress.processed = processed;
                        progress.current_path = path;
                        cx.notify();
                    }
                });
            }
        })
        .detach();

        #[cfg(any(test, feature = "test-support"))]
        let cancel_after_publish = self.cancel_after_publish;
        #[cfg(any(test, feature = "test-support"))]
        let pause_before_track = self.pause_before_track.take();
        let worker = services.tokio(cx).spawn(async move {
            let progress = |processed, path| {
                let _ = progress_tx.unbounded_send((processed, path));
            };
            #[cfg(any(test, feature = "test-support"))]
            if cancel_after_publish || pause_before_track.is_some() {
                return transcode_with_progress(
                    &app,
                    request,
                    progress,
                    cancel_after_publish,
                    pause_before_track,
                )
                .await;
            }
            app.transcode_start_with_progress(&request, progress).await
        });
        // Complete through the store so dropping the initiating view cannot strand the quit guard.
        let store = self.jobs.downgrade();
        let host = self.host.clone();
        cx.spawn(async move |_, cx| {
            let result = worker
                .await
                .map_err(|error| error.to_string())
                .and_then(|result| result.map_err(|error| error.to_string()));
            let _ = store.update(cx, |store, cx| {
                let services = host.services();
                services.end_long_task(&tab, cx);
                let cancelled = result.as_ref().is_ok_and(|(_, cancelled)| *cancelled);
                let processed = result
                    .as_ref()
                    .map_or(0, |(report, _)| report.outcomes.len());
                match &result {
                    Ok((report, _)) => {
                        let count = report.completed.to_string();
                        let failed = report.failed.to_string();
                        let (msg, tone) = if cancelled {
                            ("transcode.status.cancelled", ToastTone::Info)
                        } else if report.failed > 0 {
                            ("transcode.partialFailureToast", ToastTone::Warn)
                        } else {
                            (
                                match (dest.is_empty(), report.completed) {
                                    (true, 1) => "transcode.completedToastOne",
                                    (true, _) => "transcode.completedToast",
                                    (false, 1) => "transcode.completedWithDirToastOne",
                                    (false, _) => "transcode.completedWithDirToast",
                                },
                                ToastTone::Ok,
                            )
                        };
                        services.push_toast(
                            host.t_args(
                                msg,
                                &[
                                    ("count", &count),
                                    ("succeeded", &count),
                                    ("failed", &failed),
                                    ("dir", &dest),
                                ],
                                cx,
                            ),
                            tone,
                            cx,
                        );
                        services.reload_library(cx);
                    }
                    Err(error) => services.push_toast(error.clone(), ToastTone::Err, cx),
                }
                store.entries.remove(ACTIVE_JOB);
                if let Some(current) = services
                    .tabs_of(crate::TRANSCODE_PLUGIN, cx)
                    .into_iter()
                    .next()
                {
                    store.entries.insert(
                        current.id.into(),
                        Job::Finished {
                            worklist_id,
                            result: result.map(|(report, _)| Arc::new(report)),
                            cancelled,
                            processed,
                            total,
                        },
                    );
                }
                cx.notify();
            });
        })
        .detach();
    }
}
