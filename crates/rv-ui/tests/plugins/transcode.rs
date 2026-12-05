use std::path::{Path, PathBuf};

use gpui_kit::test::TestWindowExt;
use gpui_kit::{AppContext, Element, Entity, IntoElement, RenderOnce, TestAppContext, px, size};
use rv_core::{DockZoneId, Locale, TrackIdsParams, TranscodePresetId};
use rv_media::{
    TranscodeTracksRequest, probe_audio_file, resolve_ffmpeg_binary, resolve_ffprobe_binary,
};
use rv_plugin_api::Invocation;
use rv_plugin_transcode::{TranscodeView, transcode_with_progress};
use rv_ui::WorkbenchState;
use rv_ui::test_support::{
    Boot, assert_mirrored_order, boot, create_worklist, has_fill, import, open_pane, painted_under,
    render, require_media_tool, run_tool_command, seed_tracks, track_ids, until, wait_for_element,
    write_wav,
};
use serde_json::json;

const TRANSCODE_PLUGIN: &str = "transcode";

fn tab_id_of(cx: &mut TestAppContext, state: &Entity<WorkbenchState>) -> String {
    cx.read(|cx| {
        let mut tabs = state
            .read(cx)
            .workspace()
            .tabs
            .values()
            .filter(|tab| tab.plugin == TRANSCODE_PLUGIN);
        let tab = tabs.next().expect("transcode queue");
        assert!(tabs.next().is_none(), "only one transcode queue");
        tab.id.clone()
    })
}

#[gpui_kit::test]
fn corrupt_transcode_state_warns_once_per_tab_across_redraws(cx: &mut TestAppContext) {
    let log = tempfile::NamedTempFile::new().unwrap();
    let subscriber = tracing_subscriber::fmt()
        .with_ansi(false)
        .with_writer(std::sync::Mutex::new(log.reopen().unwrap()))
        .finish();
    let tabs = tracing::subscriber::with_default(subscriber, || {
        let Boot { state, .. } = boot(cx);
        [json!({"destDir": false}), json!({"targetTrackIds": [0]})].map(|invalid| {
            let tab = cx.update(|cx| {
                state.update(cx, |state, cx| {
                    state.open_plugin_tab(TRANSCODE_PLUGIN, DockZoneId::Right, None, invalid, cx)
                })
            });
            let (window, pane) = open_pane::<TranscodeView>(cx, &state, &tab);
            for _ in 0..3 {
                cx.update(|cx| pane.update(cx, |_, cx| cx.notify()));
                render(cx, window);
            }
            tab
        })
    });
    let log = std::fs::read_to_string(log.path()).unwrap();
    let warnings: Vec<_> = log
        .lines()
        .filter(|line| {
            line.contains("invalid plugin tab state") || line.contains("invalid transcode tab")
        })
        .collect();
    assert_eq!(warnings.len(), tabs.len(), "{warnings:?}");
    for tab in tabs {
        assert_eq!(
            warnings.iter().filter(|line| line.contains(&tab)).count(),
            1
        );
    }
}

#[gpui_kit::test]
fn transcode_presets_target_queue_and_dispatch(cx: &mut TestAppContext) {
    let Boot {
        window: root,
        state,
        ..
    } = boot(cx);
    render(cx, root);
    let dir = tempfile::tempdir().expect("dir");
    let wav = dir.path().join("source.wav");
    let dest = dir.path().join("out");
    std::fs::create_dir_all(&dest).expect("dest");
    write_wav(&wav);
    import(cx, &state, vec![wav.to_string_lossy().to_string()]);
    let ids = track_ids(cx, &state);
    let stale_import_target = create_worklist(cx, &state, "Other playlist");
    cx.update(|cx| {
        state.update(cx, |state, cx| {
            state.set_import_worklist(stale_import_target, cx);
            state.select_tracks(ids.clone(), cx);
            state.run_plugin_command(
                TRANSCODE_PLUGIN,
                "open",
                Invocation {
                    track_ids: state.selected_track_ids().to_vec(),
                    worklist_id: state.active_worklist_id(),
                    arg: None,
                },
                None,
                cx,
            );
        });
    });
    let tab = tab_id_of(cx, &state);
    let (pane_window, pane) = open_pane::<TranscodeView>(cx, &state, &tab);
    render(cx, pane_window);
    for preset in [
        "mp3-cbr-320",
        "mp3-vbr-0",
        "aac-256",
        "alac",
        "flac",
        "opus-160",
        "wav",
    ] {
        assert!(
            cx.update_window(pane_window, |_, window, _cx| {
                window
                    .try_find(gpui_kit::SharedString::from(format!(
                        "transcode-preset-{tab}-{preset}"
                    )))
                    .is_some()
            })
            .unwrap(),
            "{preset}"
        );
    }
    let body_copy = cx.update(|cx| state.read(cx).t("transcode.body"));
    cx.update_window(pane_window, |_, window, _cx| {
        for preset in ["mp3-cbr-320", "flac", "wav"] {
            let id = format!("transcode-preset-{tab}-{preset}");
            let card = window.find(gpui_kit::SharedString::from(id.clone()));
            assert!(
                !card
                    .label()
                    .unwrap_or("")
                    .contains("Originals are never overwritten"),
                "{preset} label {:?}",
                card.label()
            );
            let painted = painted_under(window, &id);
            assert!(
                !painted.contains("Originals are never overwritten")
                    && !painted.contains(&body_copy),
                "{preset} painted {painted}"
            );
        }
        assert_ne!(
            window
                .find(format!("transcode-add-selected-{tab}"))
                .disabled(),
            Some(true)
        );
        let clear = format!("transcode-clear-{tab}");
        let state = state.read(_cx);
        assert!(has_fill(
            window,
            clear.clone(),
            state.mono_theme().surface_button
        ));
        assert_eq!(
            window.find(clear).label(),
            Some(state.t("transcode.clearTargets").as_str())
        );
    })
    .unwrap();
    cx.update_window(pane_window, |_, window, cx| {
        window.click(
            gpui_kit::SharedString::from(format!("transcode-clear-{tab}")),
            cx,
        );
    })
    .unwrap();
    render(cx, pane_window);
    cx.update_window(pane_window, |_, window, _| {
        assert!(window.try_find(format!("transcode-clear-{tab}")).is_none());
    })
    .unwrap();
    cx.update(|cx| {
        state.update(cx, |state, cx| state.select_tracks(Vec::new(), cx));
    });
    render(cx, pane_window);
    assert_eq!(
        cx.update_window(pane_window, |_, window, _cx| {
            window
                .find(format!("transcode-add-selected-{tab}"))
                .disabled()
        })
        .unwrap(),
        Some(true)
    );
    cx.update(|cx| {
        state.update(cx, |state, cx| state.select_tracks(ids.clone(), cx));
        pane.update(cx, |pane, cx| {
            pane.set_preset(rv_core::TranscodePresetId::Wav, cx);
            pane.set_dest(dest.to_string_lossy().to_string(), cx);
        });
    });
    render(cx, pane_window);
    assert_ne!(
        cx.update_window(pane_window, |_, window, _cx| {
            window
                .find(format!("transcode-add-selected-{tab}"))
                .disabled()
        })
        .unwrap(),
        Some(true)
    );
    cx.update_window(pane_window, |_, window, cx| {
        window.click(format!("transcode-add-selected-{tab}"), cx);
    })
    .unwrap();
    until(cx, |cx| {
        cx.update_window(pane_window, |_, window, _cx| {
            window
                .try_find(gpui_kit::SharedString::from(format!(
                    "transcode-target-{tab}-{}",
                    ids[0]
                )))
                .is_some()
        })
        .unwrap_or(false)
    });
    let queued = cx
        .update_window(pane_window, |_, window, _cx| {
            (
                window
                    .find(gpui_kit::SharedString::from(format!(
                        "transcode-clear-{tab}"
                    )))
                    .disabled(),
                window
                    .find(gpui_kit::SharedString::from(format!(
                        "transcode-remove-{tab}-{}",
                        ids[0]
                    )))
                    .label()
                    .unwrap_or_default()
                    .to_owned(),
            )
        })
        .unwrap();
    cx.update_window(pane_window, |_, window, _| {
        assert!(
            painted_under(window, &format!("transcode-queue-heading-{tab}")).contains("Tracks (1)")
        );
        assert!(
            painted_under(window, &format!("transcode-target-{tab}-{}", ids[0])).contains("→ wav")
        );
    })
    .unwrap();
    assert_ne!(
        queued.0,
        Some(true),
        "clear should be enabled once the queue has a track"
    );
    assert_eq!(
        queued.1,
        cx.update(|cx| state.read(cx).t("transcode.removeTarget"))
    );
    let (resume, paused) = tokio::sync::oneshot::channel();
    cx.update(|cx| pane.update(cx, |pane, _| pane.pause_before_track = Some((0, paused))));
    cx.update_window(pane_window, |_, window, cx| {
        window.click(format!("transcode-start-{tab}"), cx);
    })
    .unwrap();
    let running = cx
        .update_window(pane_window, |_, window, _cx| {
            let banner = window.find(gpui_kit::SharedString::from(format!(
                "transcode-running-{tab}"
            )));
            let clear = window
                .find(gpui_kit::SharedString::from(format!(
                    "transcode-clear-{tab}"
                )))
                .disabled();
            let remove = window
                .find(gpui_kit::SharedString::from(format!(
                    "transcode-remove-{tab}-{}",
                    ids[0]
                )))
                .disabled();
            let banner_text = painted_under(window, &format!("transcode-running-{tab}"));
            (
                banner.label().unwrap_or_default().to_owned(),
                clear,
                remove,
                banner_text,
            )
        })
        .unwrap();
    let running_label = cx.update(|cx| state.read(cx).t("transcode.running"));
    assert_eq!(running.0, running_label);
    assert_eq!(running.1, Some(true));
    assert_eq!(running.2, Some(true));
    assert!(
        !running.3.contains("Originals are never overwritten"),
        "running banner duplicated the body: {}",
        running.3
    );
    resume.send(()).unwrap();
    until(cx, |cx| {
        cx.update(|cx| state.read(cx).quit_guard_state(cx).active_long_tasks == 0)
            && cx
                .update_window(pane_window, |_, window, _cx| {
                    window.try_find("transcode-result-banner").is_some()
                        || window
                            .try_find(gpui_kit::SharedString::from(format!(
                                "transcode-error-{tab}"
                            )))
                            .is_some()
                })
                .unwrap_or(false)
    });
    assert_eq!(
        cx.update(|cx| state.read(cx).quit_guard_state(cx).active_long_tasks),
        0
    );
    require_media_tool("ffmpeg", resolve_ffmpeg_binary);
    assert_eq!(std::fs::read_dir(&dest).unwrap().count(), 1);
    let job_worklist = cx.update(|cx| state.read(cx).active_worklist_id().unwrap());
    cx.update(|cx| {
        state.update(cx, |state, cx| {
            state.select_worklist(stale_import_target, cx)
        })
    });
    render(cx, pane_window);
    cx.update_window(pane_window, |_, window, cx| {
        assert_eq!(
            window
                .find(format!("transcode-outcome-badge-{tab}-0"))
                .label(),
            Some("Completed")
        );
        assert_eq!(
            window.find(format!("transcode-count-{tab}")).label(),
            Some("1 / 1")
        );
        if cfg!(target_os = "macos") {
            assert_eq!(
                window.find(format!("transcode-reveal-{tab}-0")).label(),
                Some("Reveal in Finder")
            );
        }
        window.click(format!("transcode-import-{tab}-0"), cx);
    })
    .unwrap();
    until(cx, |cx| {
        cx.update(|cx| {
            state
                .read(cx)
                .app()
                .worklist_track_ids_blocking(job_worklist)
                .unwrap()
                .len()
                == 2
        })
    });
    cx.update(|cx| {
        let app = state.read(cx).app();
        assert!(
            app.worklist_track_ids_blocking(stale_import_target)
                .unwrap()
                .is_empty()
        );
        let members = app.worklist_track_ids_blocking(job_worklist).unwrap();
        assert_eq!(members[0], ids[0]);
        let imported = app
            .get_tracks(&TrackIdsParams {
                ids: vec![members[1]],
            })
            .unwrap();
        assert!(
            std::path::Path::new(&imported[0].row.path)
                .starts_with(rv_media::support::canonicalize(&dest).unwrap())
        );
    });
    cx.update_window(pane_window, |_, window, cx| {
        window.click(format!("transcode-clear-{tab}"), cx);
        assert!(window.try_find("transcode-result-banner").is_none());
        assert!(
            window
                .try_find(format!("transcode-target-{tab}-{}", ids[0]))
                .is_none()
        );
    })
    .unwrap();
}

#[gpui_kit::test]
fn transcode_runs_all_presets_preserves_existing_files_and_reports_failure(
    cx: &mut TestAppContext,
) {
    let ffmpeg = require_media_tool("ffmpeg", resolve_ffmpeg_binary);
    let ffprobe = require_media_tool("ffprobe", resolve_ffprobe_binary);
    let Boot { state, .. } = boot(cx);
    let dir = tempfile::tempdir().unwrap();
    let fixture = dir.path().join("fixture.wav");
    let source = dir.path().join("source.wav");
    let dest = dir.path().join("out");
    write_wav(&fixture);
    std::fs::create_dir(&dest).unwrap();
    let conversion = std::process::Command::new(ffmpeg)
        .args(["-loglevel", "error", "-i"])
        .arg(fixture)
        .args(["-ar", "44100", "-c:a", "pcm_s24le"])
        .arg(&source)
        .output()
        .unwrap();
    assert!(conversion.status.success(), "{:?}", conversion.stderr);
    let original = std::fs::read(&source).unwrap();
    let collision = dest.join("source.wav");
    std::fs::write(&collision, b"existing output").unwrap();
    import(cx, &state, vec![source.to_string_lossy().into_owned()]);
    let ids = track_ids(cx, &state);
    assert_eq!(ids.len(), 1);
    let presets = cx.update(|cx| {
        state.update(cx, |state, cx| {
            run_tool_command(state, TRANSCODE_PLUGIN, "add", ids, cx);
            state.app().transcode_presets_list()
        })
    });
    let tab = tab_id_of(cx, &state);
    let (window, pane) = open_pane::<TranscodeView>(cx, &state, &tab);
    cx.update(|cx| pane.update(cx, |pane, cx| pane.set_dest(dest.display().to_string(), cx)));
    cx.update_window(window, |_, window, cx| {
        let group = pane
            .read(cx)
            .preset_group(480., cx)
            .render(window, cx)
            .into_element();
        let role = group.a11y_role().expect("preset group role");
        let mut node = gpui_kit::accesskit::Node::new(role);
        group.write_a11y_info(&mut node);
        assert_eq!(node.role(), gpui_kit::Role::RadioGroup);
        assert_eq!(
            node.label(),
            Some(state.read(cx).t("transcode.preset").as_str())
        );
    })
    .unwrap();
    let start = format!("transcode-start-{tab}");
    let summary = "transcode-result-banner".to_owned();
    let badge = format!("transcode-outcome-badge-{tab}-0");
    let handle = cx.update(|cx| state.read(cx).tokio_handle().clone());
    let mut output_paths = std::collections::BTreeSet::new();
    for preset in &presets {
        cx.update_window(window, |_, window, cx| {
            let control = format!("transcode-preset-{tab}-{}", preset.id.as_str());
            let card = window.find(control.clone());
            assert_eq!(card.role(), Some(gpui_kit::Role::RadioButton));
            assert!(card.path().contains(&"transcode-presets".into()));
            window.click(control.clone(), cx);
            assert_eq!(window.find(control).checked(), Some(true));
            window.click(start.clone(), cx);
        })
        .unwrap();
        wait_for_element(cx, window, summary.clone());
        let output = cx.update(|cx| {
            let (report, cancelled) = pane.read(cx).report(cx).unwrap();
            assert!(!cancelled);
            assert_eq!((report.completed, report.failed, report.skipped), (1, 0, 0));
            assert_eq!(report.outcomes.len(), 1);
            PathBuf::from(report.outcomes[0].output_path.as_ref().unwrap())
                .canonicalize()
                .unwrap()
        });
        assert!(output_paths.insert(output.clone()));
        assert_eq!(
            output.parent(),
            Some(dest.canonicalize().unwrap().as_path())
        );
        assert_eq!(output.extension().unwrap(), preset.extension.as_str());
        let probe = handle
            .block_on(probe_audio_file(&output, Some(&ffprobe)))
            .unwrap();
        assert_eq!(probe.container, preset.container, "{:?}", preset.id);
        if preset.id == rv_core::TranscodePresetId::Wav {
            assert_eq!(probe.codec, "pcm_s24le");
            assert_eq!(probe.bit_depth, Some(24));
        } else {
            assert_eq!(probe.codec, preset.codec, "{:?}", preset.id);
        }
        assert_eq!(probe.channels, Some(2));
        assert!(probe.duration_ms > 0);
        cx.update_window(window, |_, window, cx| {
            assert_eq!(
                window.find(badge.clone()).label(),
                Some("Completed"),
                "{:?}",
                preset.id
            );
            assert!(window.find(format!("transcode-import-{tab}-0")).visible());
            assert_eq!(
                window.find(summary.clone()).label(),
                Some("Transcoded 1 tracks, 0 failed.")
            );
            assert_eq!(state.read(cx).quit_guard_state(cx).active_long_tasks, 0);
        })
        .unwrap();
    }
    assert_eq!(presets.len(), 7);
    assert_eq!(std::fs::read_dir(&dest).unwrap().count(), 8);
    assert_eq!(std::fs::read(&source).unwrap(), original);
    assert_eq!(std::fs::read(&collision).unwrap(), b"existing output");
    assert!(output_paths.contains(&dest.join("source (1).wav").canonicalize().unwrap()));

    std::fs::write(source, b"invalid WAV").unwrap();
    cx.update_window(window, |_, window, cx| window.click(start, cx))
        .unwrap();
    wait_for_element(cx, window, summary.clone());
    cx.update_window(window, |_, window, _| {
        assert_eq!(window.find(badge).label(), Some("Failed"));
        assert_eq!(
            window.find(summary).label(),
            Some("Transcoded 0 tracks, 1 failed.")
        );
        assert!(
            window
                .try_find(format!("transcode-import-{tab}-0"))
                .is_none()
        );
    })
    .unwrap();
    assert_eq!(std::fs::read_dir(dest).unwrap().count(), 8);
}

#[gpui_kit::test]
fn single_transcode_shows_progress_wraps_and_mirrors_actions(cx: &mut TestAppContext) {
    require_media_tool("ffmpeg", resolve_ffmpeg_binary);
    require_media_tool("ffprobe", resolve_ffprobe_binary);
    let Boot { state, .. } = boot(cx);
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("single.wav");
    let output = dir.path().join("out");
    write_wav(&source);
    import(cx, &state, vec![source.display().to_string()]);
    let ids = track_ids(cx, &state);
    assert_eq!(ids.len(), 1);
    cx.update(|cx| {
        state.update(cx, |state, cx| {
            run_tool_command(state, TRANSCODE_PLUGIN, "add", ids, cx)
        })
    });
    let tab = tab_id_of(cx, &state);
    cx.update(|cx| state.update(cx, |state, cx| state.open_popout_tab(tab.clone(), cx)));
    let (window, pane) = open_pane::<TranscodeView>(cx, &state, &tab);
    let add = format!("transcode-add-selected-{tab}");
    let start = format!("transcode-start-{tab}");
    let clear = format!("transcode-clear-{tab}");
    cx.update_window(window, |_, window, _| {
        let start = window.find(start.clone()).bounds();
        let add = window.find(add.clone()).bounds();
        assert_eq!(start.top(), add.top());
        assert!(add.right() <= start.left());
    })
    .unwrap();
    let locale = cx.update(|cx| {
        state.update(cx, |state, cx| {
            let locale = state.locale();
            state.set_locale(Locale::Ar, cx);
            locale
        })
    });
    render(cx, window);
    cx.update_window(window, |_, window, _| {
        let start = window.find(start.clone()).bounds();
        let add = window.find(add.clone()).bounds();
        let clear = window.find(clear.clone()).bounds();
        assert_eq!(start.top(), add.top());
        assert!(start.right() <= clear.left() && clear.right() <= add.left());
    })
    .unwrap();
    cx.update(|cx| state.update(cx, |state, cx| state.set_locale(locale, cx)));
    cx.simulate_window_resize(window, size(px(190.), px(1400.)));
    render(cx, window);
    cx.update_window(window, |_, window, _| {
        let add = window.find(add).bounds();
        let clear = window.find(clear).bounds();
        let start = window.find(start.clone()).bounds();
        let row = window.find(format!("transcode-actions-{tab}")).bounds();
        assert!(start.top() >= add.bottom());
        assert_eq!(add.top(), clear.top());
        assert!(row.contains(&start.origin));
        assert!(start.right() <= row.right());
    })
    .unwrap();
    cx.simulate_window_resize(window, size(px(780.), px(1400.)));
    let (resume, paused) = tokio::sync::oneshot::channel();
    cx.update(|cx| {
        pane.update(cx, |pane, cx| {
            pane.pause_before_track = Some((0, paused));
            pane.set_dest(output.display().to_string(), cx);
            pane.set_preset(rv_core::TranscodePresetId::Mp3Cbr320, cx);
        })
    });
    render(cx, window);
    cx.update_window(window, |_, window, cx| window.click(start, cx))
        .unwrap();
    wait_for_element(cx, window, format!("transcode-current-{tab}"));
    cx.update_window(window, |_, window, cx| {
        let bar = window.find(format!("transcode-progress-{tab}"));
        assert_eq!(bar.role(), Some(gpui_kit::Role::ProgressIndicator));
        assert_eq!(state.read(cx).quit_guard_state(cx).active_long_tasks, 1);
        assert_eq!(
            window.find(format!("transcode-count-{tab}")).label(),
            Some("0 / 1")
        );
        assert_eq!(
            bar.label(),
            Some(state.read(cx).t("transcode.running").as_str())
        );
        assert!(bar.bounds().size.width > px(0.));
        assert_eq!(bar.bounds().size.height, px(4.));
    })
    .unwrap();
    resume.send(()).unwrap();
    let banner = "transcode-result-banner";
    wait_for_element(cx, window, banner.into());
    cx.update_window(window, |_, window, cx| {
        let state = state.read(cx);
        let theme = state.mono_theme();
        let summary = "Transcoded 1 tracks, 0 failed.";
        let node = window.find(banner);
        assert_eq!(node.role(), Some(gpui_kit::Role::Status));
        assert_eq!(node.label(), Some(summary));
        assert!(node.visible());
        assert_eq!(state.quit_guard_state(cx).active_long_tasks, 0);
        let bounds = node.bounds();
        assert!(bounds.size.width > px(0.) && bounds.size.height > px(0.));
        let scale = window.scale_factor();
        assert!(has_fill(window, banner.into(), theme.bg_subtle));
        let border = window
            .painted_quads()
            .into_iter()
            .find(|quad| quad.bounds == bounds.scale(scale) && quad.border_color == theme.border)
            .expect("painted result border");
        assert_eq!(
            border.border_widths,
            gpui_kit::Edges::all(px(1.).scale(scale))
        );
        // The banner's inset-card radius snapped from 10 px to the `RADIUS_MD` token.
        assert_eq!(
            border.corner_radii,
            gpui_kit::Corners::all(rv_ui_kit::theme::metrics::RADIUS_MD.scale(scale))
        );
    })
    .unwrap();
    assert_eq!(std::fs::read_dir(output).unwrap().count(), 1);
}

#[gpui_kit::test]
fn transcode_preserves_enqueued_worklist_id_and_disables_add_while_running(
    cx: &mut TestAppContext,
) {
    let Boot { state, .. } = boot(cx);
    let dir = tempfile::tempdir().unwrap();
    let paths = ["running.wav", "queued.wav"].map(|name| {
        let path = dir.path().join(name);
        write_wav(&path);
        path.display().to_string()
    });
    import(cx, &state, paths.to_vec());
    let ids = track_ids(cx, &state);
    cx.update(|cx| {
        state.update(cx, |state, cx| {
            run_tool_command(state, TRANSCODE_PLUGIN, "add", vec![ids[0]], cx);
            state.select_tracks(vec![ids[1]], cx);
        })
    });
    let source_worklist = cx.read(|cx| state.read(cx).active_worklist_id().unwrap());
    let other = create_worklist(cx, &state, "Other source");
    cx.update(|cx| {
        state.update(cx, |state, cx| {
            state.select_worklist(other, cx);
            state.select_tracks(vec![ids[1]], cx);
            run_tool_command(state, TRANSCODE_PLUGIN, "add", vec![ids[1]], cx);
        })
    });
    let tab = tab_id_of(cx, &state);
    let (window, pane) = open_pane::<TranscodeView>(cx, &state, &tab);
    cx.read(|cx| {
        let queue = &state.read(cx).workspace().tabs[&tab].state;
        assert_eq!(queue["worklistId"], json!(source_worklist));
        assert_eq!(queue["targetTrackIds"], json!([ids[0]]));
    });
    let (resume, paused) = tokio::sync::oneshot::channel();
    cx.update(|cx| pane.update(cx, |pane, _| pane.pause_before_track = Some((0, paused))));
    cx.update_window(window, |_, window, cx| {
        window.click(format!("transcode-start-{tab}"), cx)
    })
    .unwrap();
    wait_for_element(cx, window, format!("transcode-current-{tab}"));
    cx.update(|cx| {
        state.update(cx, |state, cx| {
            state.select_worklist(source_worklist, cx);
            state.select_tracks(vec![ids[1]], cx);
            state.run_plugin_command(
                TRANSCODE_PLUGIN,
                "open",
                Invocation {
                    track_ids: state.selected_track_ids().to_vec(),
                    worklist_id: state.active_worklist_id(),
                    arg: None,
                },
                None,
                cx,
            );
        });
    });
    cx.update_window(window, |_, window, cx| {
        assert_eq!(state.read(cx).quit_guard_state(cx).active_long_tasks, 1);
        assert_eq!(
            window
                .find(format!("transcode-add-selected-{tab}"))
                .disabled(),
            Some(true)
        );
        window.click(format!("transcode-add-selected-{tab}"), cx);
        let queue = &state.read(cx).workspace().tabs[&tab].state;
        assert_eq!(queue["targetTrackIds"], json!([ids[0]]));
        assert_eq!(
            window.find(format!("transcode-count-{tab}")).label(),
            Some("0 / 1")
        );
        window.click(format!("transcode-cancel-{tab}"), cx);
    })
    .unwrap();
    resume.send(()).unwrap();
    until(cx, |cx| {
        cx.read(|cx| {
            pane.read(cx)
                .report(cx)
                .is_some_and(|(_, cancelled)| cancelled)
        })
    });
    cx.update(|cx| {
        pane.update(cx, |pane, cx| {
            pane.set_dest(dir.path().join("out").display().to_string(), cx);
            pane.set_preset(rv_core::TranscodePresetId::Wav, cx);
        })
    });
    render(cx, window);
    cx.update_window(window, |_, window, cx| {
        window.click(format!("transcode-start-{tab}"), cx)
    })
    .unwrap();
    until(cx, |cx| {
        cx.read(|cx| {
            pane.read(cx)
                .report(cx)
                .is_some_and(|(report, cancelled)| !cancelled && report.completed == 1)
        })
    });
    cx.update_window(window, |_, window, cx| {
        window.click(format!("transcode-clear-{tab}"), cx);
        let queue = &state.read(cx).workspace().tabs[&tab].state;
        assert_eq!(queue["targetTrackIds"], json!([]));
        assert!(queue["worklistId"].is_null());
    })
    .unwrap();
}

#[gpui_kit::test]
fn real_transcode_progress_and_cancel_survive_a_dock_move(cx: &mut TestAppContext) {
    require_media_tool("ffmpeg", resolve_ffmpeg_binary);
    require_media_tool("ffprobe", resolve_ffprobe_binary);
    let Boot { state, .. } = boot(cx);
    let dir = tempfile::tempdir().unwrap();
    let first = dir.path().join("quick.wav");
    let second = dir.path().join("paused.wav");
    let out = dir.path().join("out");
    write_wav(&first);
    write_wav(&second);
    import(
        cx,
        &state,
        vec![first.display().to_string(), second.display().to_string()],
    );
    cx.update(|cx| {
        state.update(cx, |state, cx| {
            let rows = &state.tracks_page().rows;
            let ids = [&first, &second].map(|path| {
                rows.iter()
                    .find(|row| {
                        row.path
                            == rv_media::support::canonicalize(path)
                                .unwrap()
                                .to_string_lossy()
                    })
                    .unwrap()
                    .id
            });
            run_tool_command(state, TRANSCODE_PLUGIN, "add", ids.to_vec(), cx);
        })
    });
    let tab = tab_id_of(cx, &state);
    let mount = |cx: &mut TestAppContext| open_pane::<TranscodeView>(cx, &state, &tab);
    let (first_window, pane) = mount(cx);
    let (resume, paused) = tokio::sync::oneshot::channel();
    cx.update(|cx| {
        state.update(cx, |state, cx| state.set_locale(Locale::ZhHans, cx));
        pane.update(cx, |pane, cx| {
            pane.pause_before_track = Some((1, paused));
            pane.set_dest(out.display().to_string(), cx);
            pane.set_preset(rv_core::TranscodePresetId::Mp3Cbr320, cx);
        });
    });
    render(cx, first_window);
    cx.update_window(first_window, |_, window, cx| {
        assert_eq!(
            window
                .find(format!("transcode-output-dir-{tab}"))
                .placeholder(),
            Some(
                state
                    .read(cx)
                    .t("transcode.summaryDefaultDestination")
                    .as_str()
            )
        );
        window.click(format!("transcode-start-{tab}"), cx);
        assert_eq!(state.read(cx).quit_guard_state(cx).active_long_tasks, 1);
    })
    .unwrap();
    cx.update_window(first_window, |_, window, _| window.remove_window())
        .unwrap();
    drop(pane);
    cx.update(|cx| {
        state.update(cx, |state, cx| {
            state.move_tab(
                tab.clone(),
                DockZoneId::Bottom,
                rv_core::Placement::ActiveGroup {
                    new_group_id: "transcode-bottom".into(),
                },
                cx,
            )
        })
    });
    let (second_window, _) = mount(cx);
    until(cx, |cx| {
        cx.update_window(second_window, |_, window, cx| {
            window.render_frame(cx);
            window
                .try_find(format!("transcode-count-{tab}"))
                .is_some_and(|count| count.label() == Some("1 / 2"))
                && window
                    .try_find(format!("transcode-current-{tab}"))
                    .is_some_and(|file| {
                        file.label()
                            .is_some_and(|path| path.ends_with("paused.wav"))
                    })
        })
        .unwrap()
    });
    cx.update_window(second_window, |_, window, cx| {
        assert!(window.find(format!("transcode-progress-{tab}")).visible());
        assert!(window.find(format!("transcode-in-flight-{tab}")).visible());
        assert_eq!(state.read(cx).quit_guard_state(cx).active_long_tasks, 1);
        window.click(format!("transcode-cancel-{tab}"), cx);
    })
    .unwrap();
    resume.send(()).unwrap();
    wait_for_element(cx, second_window, format!("transcode-cancelled-{tab}"));
    cx.update_window(second_window, |_, window, cx| {
        assert_eq!(
            window.find(format!("transcode-cancelled-{tab}")).label(),
            Some(state.read(cx).t("transcode.status.cancelled").as_str())
        );
        assert_eq!(
            window.find(format!("transcode-count-{tab}")).label(),
            Some("1 / 2")
        );
        assert_eq!(
            window
                .find(format!("transcode-outcome-badge-{tab}-0"))
                .label(),
            Some(state.read(cx).t("transcode.status.completed").as_str())
        );
        assert!(
            window
                .try_find(format!("transcode-outcome-{tab}-1"))
                .is_none()
        );
        assert_eq!(state.read(cx).quit_guard_state(cx).active_long_tasks, 0);
    })
    .unwrap();
    assert_eq!(std::fs::read_dir(out).unwrap().count(), 1);
}

#[gpui_kit::test]
fn late_transcode_cancel_reports_and_imports_the_published_output(cx: &mut TestAppContext) {
    require_media_tool("ffmpeg", resolve_ffmpeg_binary);
    let Boot { state, .. } = boot(cx);
    let dir = tempfile::tempdir().unwrap();
    let first = dir.path().join("first.wav");
    let second = dir.path().join("second.wav");
    let dest = dir.path().join("transcoded");
    write_wav(&first);
    write_wav(&second);
    import(
        cx,
        &state,
        vec![first.display().to_string(), second.display().to_string()],
    );
    let first = rv_media::support::canonicalize(&first).unwrap();
    let ids = cx.update(|cx| {
        state.update(cx, |state, cx| {
            let rows = &state.tracks_page().rows;
            let first = rows
                .iter()
                .find(|row| row.path == first.to_string_lossy())
                .unwrap()
                .id;
            let second = rows.iter().find(|row| row.id != first).unwrap().id;
            let ids = [first, second];
            run_tool_command(state, TRANSCODE_PLUGIN, "add", ids.to_vec(), cx);
            ids
        })
    });
    let tab = tab_id_of(cx, &state);
    let (window, pane) = open_pane::<TranscodeView>(cx, &state, &tab);
    cx.update(|cx| {
        pane.update(cx, |pane, cx| {
            pane.set_dest(dest.display().to_string(), cx);
            pane.set_preset(rv_core::TranscodePresetId::Flac, cx);
            pane.cancel_after_publish = true;
        })
    });
    render(cx, window);
    cx.update_window(window, |_, window, cx| {
        window.click(format!("transcode-start-{tab}"), cx)
    })
    .unwrap();
    wait_for_element(cx, window, format!("transcode-cancelled-{tab}"));
    let output = dest.join("first.flac");
    cx.update_window(window, |_, window, cx| {
        let (report, cancelled) = pane.read(cx).report(cx).unwrap();
        assert!(cancelled);
        assert_eq!((report.completed, report.failed, report.skipped), (1, 0, 0));
        assert_eq!(
            report.outcomes.as_slice(),
            [rv_core::TranscodeOutcome {
                track_id: ids[0],
                source_path: first.to_string_lossy().into_owned(),
                output_path: Some(output.to_string_lossy().into_owned()),
                status: rv_core::TranscodeOutcomeStatus::Completed,
                error_message: None,
            }]
        );
        assert_eq!(
            window.find(format!("transcode-count-{tab}")).label(),
            Some("1 / 2")
        );
        window.click(format!("transcode-import-{tab}-0"), cx);
    })
    .unwrap();
    assert_eq!(std::fs::read_dir(&dest).unwrap().count(), 1);
    let output = rv_media::support::canonicalize(&output).unwrap();
    until(cx, |cx| {
        cx.update(|cx| {
            let state = state.read(cx);
            state
                .tracks_page()
                .rows
                .iter()
                .any(|row| row.path == output.to_string_lossy())
        })
    });
    cx.update(|cx| {
        let state = state.read(cx);
        let report = state.import_dialog().report.as_ref().unwrap();
        assert_eq!((report.added, report.updated, report.failed), (1, 0, 0));
        assert_eq!(state.quit_guard_state(cx).active_long_tasks, 0);
    });
}

#[gpui_kit::test]
fn transcode_mp3_vbr0_not_labeled_lossless_and_add_btn_has_single_plus(cx: &mut TestAppContext) {
    let Boot { state, .. } = boot(cx);
    cx.update(|cx| {
        state.update(cx, |state, cx| {
            run_tool_command(state, TRANSCODE_PLUGIN, "add", vec![], cx)
        })
    });
    let tab = tab_id_of(cx, &state);
    let (window, _) = open_pane::<TranscodeView>(cx, &state, &tab);
    cx.update_window(window, |_, window, cx| {
        let label = window
            .find(format!("transcode-preset-{tab}-mp3-vbr-0"))
            .label()
            .unwrap()
            .to_owned();
        assert!(label.contains("VBR"), "{label}");
        assert!(!label.to_lowercase().contains("lossless"));
        assert!(!state.read(cx).t("transcode.addSelected").starts_with('+'));
        let texts = gpui_kit::base::test_support::texts(window);
        assert!(!texts.iter().any(|text| text.text().contains("+ +")));
    })
    .unwrap();
}

#[gpui_kit::test]
fn arabic_transcode_mirrors_actions_presets_and_targets(cx: &mut TestAppContext) {
    let Boot { state, .. } = boot(cx);
    let ids = seed_tracks(&state, cx);

    cx.update(|cx| {
        state.update(cx, |state, cx| {
            run_tool_command(state, TRANSCODE_PLUGIN, "add", ids.clone(), cx)
        })
    });
    let tab = tab_id_of(cx, &state);
    cx.update(|cx| state.update(cx, |state, cx| state.open_popout_tab(tab.clone(), cx)));
    let (window, _) = open_pane::<TranscodeView>(cx, &state, &tab);
    cx.simulate_window_resize(window, size(px(1280.), px(2200.)));
    wait_for_element(cx, window, format!("transcode-target-{tab}-{}", ids[0]));
    for locale in [Locale::EnUs, Locale::Ar] {
        let rtl = locale == Locale::Ar;
        cx.update_window(window, |_, window, cx| {
            state.update(cx, |state, cx| state.set_locale(locale, cx));
            window.render_frame(cx);
            assert_mirrored_order(
                window,
                rtl,
                &[
                    format!("transcode-add-selected-{tab}"),
                    format!("transcode-clear-{tab}"),
                    format!("transcode-start-{tab}"),
                ],
            );
            let presets = state.read(cx).app().transcode_presets_list();
            let preset_ids = presets
                .iter()
                .take(3)
                .map(|preset| format!("transcode-preset-{tab}-{}", preset.id.as_str()))
                .collect::<Vec<_>>();
            assert_mirrored_order(window, rtl, &preset_ids);
            let row = window
                .find(format!("transcode-target-{tab}-{}", ids[0]))
                .bounds();
            let remove = window
                .find(format!("transcode-remove-{tab}-{}", ids[0]))
                .bounds();
            assert!(if rtl {
                remove.center().x < row.center().x
            } else {
                remove.center().x > row.center().x
            });
            let text = painted_under(window, &format!("transcode-target-{tab}-{}", ids[0]));
            assert!(text.contains(if rtl { '←' } else { '→' }));
        })
        .unwrap();
    }
}

#[gpui_kit::test]
fn transcode_add_merges_into_singleton_tab(cx: &mut TestAppContext) {
    let Boot { window, state, .. } = boot(cx);
    let ids = seed_tracks(&state, cx);
    for (index, id) in ids[..2].iter().enumerate() {
        cx.update_window(window, |_, window, cx| {
            if index == 1 {
                state.update(cx, |state, cx| state.select_tracks(vec![*id], cx));
            }
            window.render_frame(cx);
            window.right_click(format!("track-row-{id}"), cx);
            window.click("ctx-transcode-add", cx);
        })
        .unwrap();
    }
    let tab = tab_id_of(cx, &state);
    cx.read(|cx| {
        let state = state.read(cx);
        let queue = &state.workspace().tabs[&tab].state;
        assert_eq!(queue["targetTrackIds"], json!(ids[..2]));
        assert_eq!(queue["worklistId"], json!(state.active_worklist_id()));
    });
    cx.update(|cx| {
        state.update(cx, |state, cx| {
            run_tool_command(state, TRANSCODE_PLUGIN, "open", ids[1..].to_vec(), cx);
        })
    });
    assert_eq!(tab_id_of(cx, &state), tab);
    cx.read(|cx| {
        assert_eq!(
            state.read(cx).workspace().tabs[&tab].state["targetTrackIds"],
            json!(ids)
        )
    });
}

const TRANSCODE_AS: &str = "ctx-transcode-transcode-as";

#[gpui_kit::test]
fn transcode_as_rejects_a_different_worklist_without_changing_the_queue(cx: &mut TestAppContext) {
    let Boot { window, state, .. } = boot(cx);
    let ids = seed_tracks(&state, cx);
    let other = create_worklist(cx, &state, "Other worklist");
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.right_click(format!("track-row-{}", ids[0]), cx);
        window.click(TRANSCODE_AS, cx);
        window.click("ctx-transcode-transcode-as-wav", cx);
    })
    .unwrap();
    let tab = tab_id_of(cx, &state);
    let original = cx.read(|cx| {
        let state = state.read(cx);
        let queue = &state.workspace().tabs[&tab].state;
        assert_eq!(queue["presetId"], json!(TranscodePresetId::Wav));
        assert_eq!(queue["targetTrackIds"], json!([ids[0]]));
        state
            .app()
            .repo()
            .add_tracks_to_worklist(other, &[ids[1]])
            .unwrap();
        queue.clone()
    });
    cx.update(|cx| state.update(cx, |state, cx| state.select_worklist(other, cx)));
    wait_for_element(cx, window, format!("track-row-{}", ids[1]));
    cx.update_window(window, |_, window, cx| {
        window.right_click(format!("track-row-{}", ids[1]), cx);
        window.click(TRANSCODE_AS, cx);
        window.click("ctx-transcode-transcode-as-flac", cx);
    })
    .unwrap();
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        let state = state.read(cx);
        assert_eq!(state.active_worklist_id(), Some(other));
        assert_eq!(state.workspace().tabs[&tab].state, original);
        let toast = state.toasts().last().expect("rejected selection warning");
        assert!(matches!(toast.tone, rv_ui_kit::components::ToastTone::Warn));
        assert_eq!(
            toast.message.as_str(),
            state.t("transcode.queue.worklistConflict")
        );
        assert!(window.find(format!("toast-{}", toast.id)).visible());
    })
    .unwrap();
}

#[gpui_kit::test]
fn transcode_as_submenu_lists_presets_and_preselects(cx: &mut TestAppContext) {
    let Boot { window, state, .. } = boot(cx);
    let ids = seed_tracks(&state, cx);
    cx.update_window(window, |_, window, cx| {
        state.update(cx, |state, cx| state.select_tracks(ids[..2].to_vec(), cx));
        window.render_frame(cx);
        window.right_click(format!("track-row-{}", ids[0]), cx);
        assert!(
            window.try_find(TRANSCODE_AS).is_some(),
            "missing Transcode to submenu"
        );
        window.click(TRANSCODE_AS, cx);
        for preset in state.read(cx).app().transcode_presets_list() {
            let item = window.find(format!("{TRANSCODE_AS}-{}", preset.id.as_str()));
            assert_eq!(item.label(), Some(preset.id.as_str()));
        }
        window.click("ctx-transcode-transcode-as-wav", cx);
    })
    .unwrap();
    let tab = tab_id_of(cx, &state);
    cx.update_window(window, |_, window, cx| {
        assert_eq!(
            window.find(format!("transcode-preset-{tab}-wav")).checked(),
            Some(true)
        );
        window.right_click(format!("track-row-{}", ids[0]), cx);
        window.click(TRANSCODE_AS, cx);
        window.click("ctx-transcode-transcode-as-flac", cx);
    })
    .unwrap();
    assert_eq!(tab_id_of(cx, &state), tab);
    wait_for_element(cx, window, format!("transcode-target-{tab}-{}", ids[0]));
    cx.update_window(window, |_, window, cx| {
        assert_eq!(
            window
                .find(format!("transcode-preset-{tab}-flac"))
                .checked(),
            Some(true)
        );
        assert!(
            window
                .try_find(format!("transcode-running-{tab}"))
                .is_none()
        );
        let queue = &state.read(cx).workspace().tabs[&tab].state;
        assert_eq!(queue["targetTrackIds"], json!(ids[..2]));
        assert_eq!(queue["presetId"], json!(TranscodePresetId::Flac));
    })
    .unwrap();
}

fn start_paused(
    boot: &Boot,
    id: i64,
    cx: &mut TestAppContext,
) -> (String, tokio::sync::oneshot::Sender<()>) {
    let Boot {
        window,
        state,
        view,
    } = boot;
    cx.simulate_window_resize(*window, size(px(1280.), px(1100.)));
    cx.update(|cx| {
        state.update(cx, |state, cx| {
            state.set_dock_width(DockZoneId::Right, 440., cx);
            run_tool_command(state, TRANSCODE_PLUGIN, "add", vec![id], cx);
        })
    });
    let tab = tab_id_of(cx, state);
    render(cx, *window);
    let (resume, paused) = tokio::sync::oneshot::channel();
    cx.update_window(*window, |_, window, cx| {
        let pane = view
            .read(cx)
            .mounted_view_for_test(&tab)
            .expect("mounted queue")
            .downcast::<TranscodeView>()
            .expect("transcode pane");
        pane.update(cx, |pane, cx| {
            pane.pause_before_track = Some((0, paused));
            pane.set_preset(TranscodePresetId::Wav, cx);
        });
        window.render_frame(cx);
        window.click(format!("transcode-start-{tab}"), cx);
        assert!(window.find(format!("transcode-running-{tab}")).visible());
    })
    .expect("start the paused job in the workbench");
    (tab, resume)
}

fn cancel_paused(
    boot: &Boot,
    tab: &str,
    resume: tokio::sync::oneshot::Sender<()>,
    cx: &mut TestAppContext,
) {
    cx.update_window(boot.window, |_, window, cx| {
        window.click(format!("transcode-cancel-{tab}"), cx);
    })
    .expect("cancel from the open queue");
    resume.send(()).expect("release the paused job");
    wait_for_element(cx, boot.window, format!("transcode-cancelled-{tab}"));
    cx.read(|cx| {
        assert_eq!(
            boot.state.read(cx).quit_guard_state(cx).active_long_tasks,
            0
        )
    });
}

#[gpui_kit::test]
fn transcode_as_does_not_change_preset_while_running(cx: &mut TestAppContext) {
    let boot = boot(cx);
    let ids = seed_tracks(&boot.state, cx);
    let (tab, resume) = start_paused(&boot, ids[0], cx);
    cx.update_window(boot.window, |_, window, cx| {
        window.right_click(format!("track-row-{}", ids[1]), cx);
        assert!(
            window.try_find(TRANSCODE_AS).is_some(),
            "missing Transcode to submenu"
        );
        window.click(TRANSCODE_AS, cx);
        window.click("ctx-transcode-transcode-as-flac", cx);
    })
    .unwrap();
    assert_eq!(tab_id_of(cx, &boot.state), tab);
    cx.update_window(boot.window, |_, window, cx| {
        assert_eq!(
            window.find(format!("transcode-preset-{tab}-wav")).checked(),
            Some(true)
        );
        let queue = &boot.state.read(cx).workspace().tabs[&tab].state;
        assert_eq!(queue["presetId"], json!(TranscodePresetId::Wav));
        assert_eq!(queue["targetTrackIds"], json!([ids[0]]));
    })
    .unwrap();
    cancel_paused(&boot, &tab, resume, cx);
}

#[gpui_kit::test]
fn running_job_survives_tab_remount_and_guards_quit(cx: &mut TestAppContext) {
    let boot = boot(cx);
    let ids = seed_tracks(&boot.state, cx);
    let (tab, resume) = start_paused(&boot, ids[0], cx);
    cx.update(|cx| {
        boot.state.update(cx, |state, cx| {
            run_tool_command(state, "cover-viewer", "open", vec![], cx);
        })
    });
    render(cx, boot.window);
    cx.read(|cx| assert!(boot.view.read(cx).mounted_view_for_test(&tab).is_none()));
    cx.update_window(boot.window, |_, window, cx| {
        window.click(format!("dock-tab-{tab}"), cx);
        assert!(window.find(format!("transcode-running-{tab}")).visible());
        boot.state.update(cx, |state, cx| {
            state.request_close_dock_tab(tab.clone(), cx)
        });
        window.render_frame(cx);
        assert!(
            window
                .try_find(format!("transcode-running-{tab}"))
                .is_none()
        );
        boot.state
            .update(cx, |state, cx| assert!(!state.request_quit(cx)));
        window.render_frame(cx);
        assert!(window.find("quit-guard-card").visible());
        assert_eq!(
            window.find("quit-guard-blockers").label(),
            Some("Transcode queue 1")
        );
        window.click("quit-keep", cx);
    })
    .unwrap();
    cx.update(|cx| {
        boot.state.update(cx, |state, cx| {
            run_tool_command(state, TRANSCODE_PLUGIN, "open", vec![], cx);
        })
    });
    let reopened = tab_id_of(cx, &boot.state);
    cx.update_window(boot.window, |_, window, cx| {
        window.render_frame(cx);
        assert!(
            window
                .try_find(format!("transcode-running-{reopened}"))
                .is_some_and(|banner| banner.visible()),
            "reopening the queue must show the same running job",
        );
        let queue = &boot.state.read(cx).workspace().tabs[&reopened].state;
        assert_eq!(queue["presetId"], json!(TranscodePresetId::Wav));
        assert_eq!(queue["targetTrackIds"], json!([ids[0]]));
    })
    .unwrap();
    cancel_paused(&boot, &reopened, resume, cx);
}

#[tokio::test]
async fn transcode_reloads_source_path_after_the_test_gate() {
    use futures::FutureExt as _;

    let dir = tempfile::tempdir().unwrap();
    let old_source = dir.path().join("old/track.wav");
    let new_source = dir.path().join("moved/track.wav");
    let app = rv_app::AppService::open(rv_app::AppServiceConfig::in_memory_for_testing(dir.path()))
        .unwrap();
    let db = app.db();
    let worklist_id = db.default_worklist_id();
    let id = db.with_conn(|conn| {
        conn.execute(
            "INSERT INTO tracks (path, track_key, size, mtime, container, codec, duration_ms, added_at, updated_at)
             VALUES (?1, 'track', 0, 0, 'wav', 'pcm_s16le', 0, '', '')",
            [old_source.to_str().unwrap()],
        )?;
        Ok(conn.last_insert_rowid())
    }).unwrap();
    rv_db::LibraryRepository::new(db.clone())
        .add_tracks_to_worklist(worklist_id, &[id])
        .unwrap();
    let update_path = |path: &Path| {
        db.with_conn(|conn| {
            conn.execute(
                "UPDATE tracks SET path = ?1 WHERE id = ?2",
                (path.to_str().unwrap(), id),
            )?;
            Ok(())
        })
        .unwrap();
    };

    for dest_dir in [None, Some(dir.path().join("explicit"))] {
        update_path(&old_source);
        let destination = dest_dir
            .clone()
            .unwrap_or_else(|| dir.path().join("moved/transcoded"));
        let (resume, paused) = tokio::sync::oneshot::channel();
        let request = TranscodeTracksRequest {
            worklist_id,
            track_ids: vec![id],
            preset_id: TranscodePresetId::Wav,
            dest_dir,
            cancel: None,
        };
        let mut job = std::pin::pin!(transcode_with_progress(
            &app,
            request,
            |_, _| {},
            false,
            Some((0, paused))
        ));
        assert!(job.as_mut().now_or_never().is_none());
        update_path(&new_source);
        resume.send(()).unwrap();

        let (report, cancelled) = job.await.unwrap();
        assert!(!cancelled);
        assert_eq!(report.skipped, 1);
        assert_eq!(report.outcomes[0].source_path, new_source.to_str().unwrap());
        assert!(!destination.exists());
    }
}
