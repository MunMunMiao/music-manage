//! Integration tests for the offline spectrogram analyzer plugin.
//!
//! Every track is analyzed through `AppService::seed_spectrogram_for_test`, so these tests never
//! launch FFmpeg and stay fast and parallel under `nextest`.

use std::path::Path;
use std::sync::{Arc, Mutex};

use gpui_kit::test::TestWindowExt;
use gpui_kit::{AnyWindowHandle, AppContext, ScrollDelta, TestAppContext, point, px, size};
use rv_audio::{
    PlayerStateSnapshot, PlayerStatus, SpectrogramData, WindowKind, compute_spectrogram_from_pcm,
};
use rv_core::{DockZoneId, Locale};
use rv_plugin_api::{Invocation, decode_state};
use rv_plugin_spectrogram::test_support::set_export_sink_for_test;
use rv_plugin_spectrogram::{CompareLayout, SpectrogramTabState, SpectrogramView};
use rv_ui::test_support::{
    Boot, BootOptions, boot, boot_with, open_pane, sample_track, seed_one_track, until,
};
use rv_ui::ui_tree_audit::{assert_no_unexpected_text_overlap, assert_within_viewport};
use rv_ui_kit::components::ToastTone;

const PLUGIN: &str = "spectrogram";

// ---------------------------------------------------------------------------------------------
// Fixtures
// ---------------------------------------------------------------------------------------------

/// Stereo PCM holding the given sine tones, analyzed into a deterministic spectrogram.
fn synthetic_spectrum(sample_rate: u32, tones: &[f32], seconds: f64) -> Arc<SpectrogramData> {
    let frames = (f64::from(sample_rate) * seconds) as usize;
    let mut samples = Vec::with_capacity(frames * 2);
    for frame in 0..frames {
        let time = frame as f32 / sample_rate as f32;
        let sample: f32 = tones
            .iter()
            .map(|hz| 0.4 * (std::f32::consts::TAU * hz * time).sin())
            .sum();
        samples.push(sample);
        samples.push(sample);
    }
    Arc::new(compute_spectrogram_from_pcm(
        &samples,
        sample_rate,
        2,
        2048,
        WindowKind::Hann,
        256,
    ))
}

fn seed_track(
    boot: &Boot,
    cx: &mut TestAppContext,
    index: i64,
    title: &str,
    data: Arc<SpectrogramData>,
) -> i64 {
    cx.update(|cx| {
        boot.state.update(cx, |state, cx| {
            let id = seed_one_track(state, cx, sample_track(index, title));
            state.app().seed_spectrogram_for_test(id, None, None, data);
            id
        })
    })
}

fn write_test_wav(path: &Path, sample_rate: u32, seconds: f64) {
    let frames = (f64::from(sample_rate) * seconds) as u32;
    let data_len = frames * 2;
    let mut bytes = Vec::with_capacity(44 + data_len as usize);
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&(36 + data_len).to_le_bytes());
    bytes.extend_from_slice(b"WAVEfmt ");
    bytes.extend_from_slice(&16_u32.to_le_bytes());
    bytes.extend_from_slice(&1_u16.to_le_bytes());
    bytes.extend_from_slice(&1_u16.to_le_bytes());
    bytes.extend_from_slice(&sample_rate.to_le_bytes());
    bytes.extend_from_slice(&(sample_rate * 2).to_le_bytes());
    bytes.extend_from_slice(&2_u16.to_le_bytes());
    bytes.extend_from_slice(&16_u16.to_le_bytes());
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&data_len.to_le_bytes());
    for frame in 0..frames {
        let time = frame as f32 / sample_rate as f32;
        let sample = (0.4 * (std::f32::consts::TAU * 1_000.0 * time).sin() * 32_767.0) as i16;
        bytes.extend_from_slice(&sample.to_le_bytes());
    }
    std::fs::write(path, bytes).expect("write test wav");
}

fn seed_playable_track(
    boot: &Boot,
    cx: &mut TestAppContext,
    index: i64,
    title: &str,
    dir: &Path,
    seconds: f64,
    data: Arc<SpectrogramData>,
) -> i64 {
    let path = dir.join(format!("{title}.wav"));
    write_test_wav(&path, 44_100, seconds);
    cx.update(|cx| {
        boot.state.update(cx, |state, cx| {
            let mut track = sample_track(index, title);
            track.path = path.to_string_lossy().into_owned();
            track.container = "wav".into();
            track.codec = "pcm_s16le".into();
            track.sample_rate = Some(44_100);
            track.channels = Some(1);
            track.duration_ms = (seconds * 1000.0) as i64;
            let id = seed_one_track(state, cx, track);
            state.app().seed_spectrogram_for_test(id, None, None, data);
            id
        })
    })
}

// ---------------------------------------------------------------------------------------------
// Workbench helpers
// ---------------------------------------------------------------------------------------------

fn render(window: AnyWindowHandle, cx: &mut TestAppContext) {
    cx.update_window(window, |_, window, cx| window.render_frame(cx))
        .expect("workbench");
}

fn click(window: AnyWindowHandle, id: String, cx: &mut TestAppContext) {
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.click(id, cx);
    })
    .expect("workbench");
}

fn choose_option(
    window: AnyWindowHandle,
    trigger: String,
    option: String,
    cx: &mut TestAppContext,
) {
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.click(trigger, cx);
        window.render_frame(cx);
        window.click(option, cx);
        window.render_frame(cx);
    })
    .expect("workbench");
}

fn open_command(
    boot: &Boot,
    cx: &mut TestAppContext,
    command: &str,
    track_ids: Vec<i64>,
) -> String {
    cx.update(|cx| {
        boot.state.update(cx, |state, cx| {
            state.run_plugin_command(
                PLUGIN,
                command,
                Invocation {
                    track_ids,
                    worklist_id: None,
                    arg: None,
                },
                None,
                cx,
            );
        });
    });
    cx.run_until_parked();
    cx.read(|cx| {
        let tab = boot
            .state
            .read(cx)
            .active_tab(DockZoneId::Bottom)
            .expect("active spectrogram tab");
        assert_eq!(tab.plugin, PLUGIN);
        tab.id.clone()
    })
}

fn tab_count(boot: &Boot, cx: &mut TestAppContext) -> usize {
    cx.read(|cx| {
        boot.state
            .read(cx)
            .workspace()
            .tabs
            .values()
            .filter(|tab| tab.plugin == PLUGIN)
            .count()
    })
}

fn tab_state(boot: &Boot, tab: &str, cx: &mut TestAppContext) -> SpectrogramTabState {
    cx.read(|cx| {
        let record = boot
            .state
            .read(cx)
            .workspace()
            .tabs
            .get(tab)
            .expect("spectrogram tab record");
        decode_state::<SpectrogramTabState>(&record.state)
    })
}

/// Draws a deterministic playback snapshot so a following tab picks up the track.
fn play_preview(boot: &Boot, cx: &mut TestAppContext, track_id: i64, title: &str, duration: f64) {
    cx.update(|cx| {
        boot.state.update(cx, |state, cx| {
            state.set_playback_preview(
                PlayerStateSnapshot {
                    track_id: Some(track_id),
                    status: PlayerStatus::Playing,
                    title: title.to_owned(),
                    duration,
                    ..Default::default()
                },
                state.track_by_id(track_id).cloned(),
                cx,
            );
        });
    });
}

fn canvas_id(tab: &str) -> String {
    format!("spectrogram-{tab}-canvas")
}

fn visible(window: AnyWindowHandle, id: String, cx: &mut TestAppContext) -> bool {
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window
            .try_find(id.clone())
            .is_some_and(|element| element.visible())
    })
    .expect("workbench")
}

// ---------------------------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------------------------

#[gpui_kit::test]
fn follow_tab_deduplicates_tracks_now_playing_and_handles_empty_state(cx: &mut TestAppContext) {
    let boot = boot(cx);
    let tab = open_command(&boot, cx, "open", Vec::new());
    let (window, _pane) = open_pane::<SpectrogramView>(cx, &boot.state, &tab);
    render(window, cx);

    assert!(
        visible(window, format!("spectrogram-{tab}-empty"), cx),
        "a follow tab with no playing track shows the empty state"
    );
    assert!(
        !visible(window, canvas_id(&tab), cx),
        "an empty spectrogram tab paints no canvas"
    );

    // A second `open` focuses the existing follow tab instead of stacking another one.
    let again = open_command(&boot, cx, "open", Vec::new());
    assert_eq!(again, tab);
    assert_eq!(tab_count(&boot, cx), 1);

    let data = synthetic_spectrum(96_000, &[1_000.0, 30_000.0], 4.0);
    let track = seed_track(&boot, cx, 1, "Alpha", data);
    play_preview(&boot, cx, track, "Alpha", 4.0);

    until(cx, |cx| {
        visible(window, canvas_id(&tab), cx)
            && !cx
                .update_window(window, |_, window, _| {
                    window
                        .try_find(format!("spectrogram-{tab}-empty"))
                        .is_some()
                })
                .expect("workbench")
    });
}

#[gpui_kit::test]
fn context_menu_inspect_opens_single_multi_and_caps_at_six_tracks(cx: &mut TestAppContext) {
    let boot = boot(cx);
    let alpha = seed_track(
        &boot,
        cx,
        1,
        "Alpha",
        synthetic_spectrum(96_000, &[1_000.0], 4.0),
    );

    let single = open_command(&boot, cx, "inspect", vec![alpha]);
    let state = tab_state(&boot, &single, cx);
    assert!(!state.follow);
    assert_eq!(state.track_ids, vec![alpha]);

    // Re-inspecting the same set focuses the existing tab.
    assert_eq!(open_command(&boot, cx, "inspect", vec![alpha]), single);
    assert_eq!(tab_count(&boot, cx), 1);

    let bravo = seed_track(
        &boot,
        cx,
        2,
        "Bravo",
        synthetic_spectrum(44_100, &[1_000.0], 4.0),
    );
    let multi = open_command(&boot, cx, "inspect", vec![alpha, bravo]);
    assert_ne!(multi, single);
    assert_eq!(tab_state(&boot, &multi, cx).track_ids.len(), 2);

    let eight: Vec<i64> = (3..=10)
        .map(|index| {
            seed_track(
                &boot,
                cx,
                index,
                &format!("Track {index}"),
                synthetic_spectrum(48_000, &[1_000.0], 2.0),
            )
        })
        .collect();
    let capped = open_command(&boot, cx, "inspect", eight);
    let capped_state = tab_state(&boot, &capped, cx);
    assert_eq!(
        capped_state.track_ids.len(),
        6,
        "comparison caps at six tracks"
    );
    let toast = cx.read(|cx| {
        boot.state
            .read(cx)
            .toasts()
            .iter()
            .find(|toast| toast.tone == ToastTone::Info)
            .map(|toast| toast.message.clone())
    });
    assert!(
        toast.as_ref().is_some_and(|message| message.contains('6')),
        "truncation announces the six-track cap: {toast:?}"
    );
}

#[gpui_kit::test]
fn config_popover_switches_palettes_scales_compare_modes_persists_and_resets(
    cx: &mut TestAppContext,
) {
    let boot = boot(cx);
    let alpha = seed_track(
        &boot,
        cx,
        1,
        "Alpha",
        synthetic_spectrum(96_000, &[1_000.0, 30_000.0], 4.0),
    );
    let bravo = seed_track(
        &boot,
        cx,
        2,
        "Bravo",
        synthetic_spectrum(44_100, &[1_000.0], 4.0),
    );
    let tab = open_command(&boot, cx, "inspect", vec![alpha, bravo]);
    let (window, _pane) = open_pane::<SpectrogramView>(cx, &boot.state, &tab);
    render(window, cx);

    click(window, format!("spectrogram-{tab}-config-btn"), cx);

    for (trigger, option, expected) in [
        ("palette", "palette-magma", CompareExpect::PaletteMagma),
        ("scale", "scale-log", CompareExpect::ScaleLog),
        ("floor", "floor--140", CompareExpect::Floor),
        ("compare-layout", "compare-layout-diff", CompareExpect::Diff),
        ("compare-layout", "compare-layout-wipe", CompareExpect::Wipe),
    ] {
        choose_option(
            window,
            format!("spectrogram-{tab}-{trigger}"),
            format!("spectrogram-{tab}-opt-{option}"),
            cx,
        );
        let config = tab_state(&boot, &tab, cx).config;
        match expected {
            CompareExpect::PaletteMagma => {
                assert_eq!(config.palette, rv_core::SpectrogramPaletteChoice::Magma);
            }
            CompareExpect::ScaleLog => {
                assert_eq!(config.freq_scale, rv_audio::SpectrogramFreqScale::Log);
            }
            CompareExpect::Floor => assert_eq!(config.floor_db, -140),
            CompareExpect::Diff => assert_eq!(config.compare_layout, CompareLayout::Diff),
            CompareExpect::Wipe => assert_eq!(config.compare_layout, CompareLayout::Wipe),
        }
    }

    click(window, format!("spectrogram-{tab}-reset"), cx);
    let reset = tab_state(&boot, &tab, cx);
    assert_eq!(
        reset.config,
        rv_plugin_spectrogram::SpectrogramConfig::default()
    );
    assert_eq!(
        reset.track_ids,
        vec![alpha, bravo],
        "reset keeps the tab subject"
    );
    assert!(!reset.follow);
}

#[derive(Clone, Copy)]
enum CompareExpect {
    PaletteMagma,
    ScaleLog,
    Floor,
    Diff,
    Wipe,
}

#[gpui_kit::test]
fn zoom_pan_double_click_reset_and_click_to_audition_seek_or_play(cx: &mut TestAppContext) {
    let boot = boot(cx);
    let dir = tempfile::tempdir().expect("tempdir");
    let alpha = seed_playable_track(
        &boot,
        cx,
        1,
        "Alpha",
        dir.path(),
        8.0,
        synthetic_spectrum(96_000, &[1_000.0, 30_000.0], 8.0),
    );
    let bravo = seed_playable_track(
        &boot,
        cx,
        2,
        "Bravo",
        dir.path(),
        8.0,
        synthetic_spectrum(44_100, &[1_000.0], 8.0),
    );
    let tab = open_command(&boot, cx, "inspect", vec![alpha, bravo]);
    let (window, _pane) = open_pane::<SpectrogramView>(cx, &boot.state, &tab);
    render(window, cx);

    let canvas = canvas_id(&tab);
    assert!(visible(window, canvas.clone(), cx), "the canvas mounts");

    // Wheel zoom paints the 1:1 reset affordance.
    cx.update_window(window, |_, window, cx| {
        window.scroll(canvas.clone(), ScrollDelta::Lines(point(0., 2.)), cx);
        window.render_frame(cx);
    })
    .expect("workbench");
    let reset_zoom = format!("spectrogram-{tab}-reset-zoom");
    assert!(
        visible(window, reset_zoom.clone(), cx),
        "zooming reveals the reset-zoom button"
    );

    // Double-click restores 1:1 and hides the affordance again.
    cx.update_window(window, |_, window, cx| {
        window.double_click(canvas.clone(), cx);
        window.render_frame(cx);
    })
    .expect("workbench");
    assert!(
        !cx.update_window(window, |_, window, _| window.try_find(reset_zoom).is_some())
            .expect("workbench"),
        "double-click resets the viewport to 1:1"
    );

    // Play the first track, then click the canvas: the click must audition that time.
    cx.update(|cx| {
        boot.state
            .update(cx, |state, cx| state.play_track(alpha, cx))
    });
    until(cx, |cx| {
        cx.read(|cx| {
            let player = boot.state.read(cx).app().transport().state();
            player.track_id == Some(alpha) && player.status == PlayerStatus::Playing
        })
    });

    cx.update_window(window, |_, window, cx| {
        window.click_at(canvas.clone(), point(px(600.0), px(160.0)), cx);
    })
    .expect("workbench");
    until(cx, |cx| {
        cx.read(|cx| {
            let snapshot = boot.state.read(cx).player_snapshot();
            snapshot.track_id == Some(alpha) && snapshot.current_time > 0.5
        })
    });

    // A paused current track is resumed atomically by the same click.
    cx.update(|cx| {
        boot.state
            .update(cx, |state, cx| state.toggle_play_pause(cx))
    });
    until(cx, |cx| {
        cx.read(|cx| boot.state.read(cx).player_snapshot().status == PlayerStatus::Paused)
    });
    cx.update_window(window, |_, window, cx| {
        window.click_at(canvas.clone(), point(px(600.0), px(160.0)), cx);
    })
    .expect("workbench");
    until(cx, |cx| {
        cx.read(|cx| {
            let snapshot = boot.state.read(cx).player_snapshot();
            snapshot.track_id == Some(alpha)
                && snapshot.status == PlayerStatus::Playing
                && snapshot.current_time > 0.5
        })
    });
}

#[gpui_kit::test]
fn rapid_track_change_and_config_updates_stay_consistent(cx: &mut TestAppContext) {
    let boot = boot(cx);
    let alpha = seed_track(
        &boot,
        cx,
        1,
        "Alpha",
        synthetic_spectrum(96_000, &[1_000.0, 30_000.0], 4.0),
    );
    let bravo = seed_track(
        &boot,
        cx,
        2,
        "Bravo",
        synthetic_spectrum(44_100, &[1_000.0], 4.0),
    );
    let tab = open_command(&boot, cx, "open", Vec::new());
    let (window, pane) = open_pane::<SpectrogramView>(cx, &boot.state, &tab);
    render(window, cx);

    // Rapid A → B → A without waiting for any decode to finish.
    play_preview(&boot, cx, alpha, "Alpha", 4.0);
    play_preview(&boot, cx, bravo, "Bravo", 4.0);
    play_preview(&boot, cx, alpha, "Alpha", 4.0);
    render(window, cx);

    click(window, format!("spectrogram-{tab}-config-btn"), cx);
    for fft in ["1024", "4096", "2048"] {
        choose_option(
            window,
            format!("spectrogram-{tab}-fft"),
            format!("spectrogram-{tab}-opt-fft-{fft}"),
            cx,
        );
        render(window, cx);
    }

    assert_eq!(tab_state(&boot, &tab, cx).config.fft_size, 2048);
    until(cx, |cx| {
        visible(window, canvas_id(&tab), cx)
            && !cx
                .update_window(window, |_, window, _| {
                    window
                        .try_find(format!("spectrogram-{tab}-error"))
                        .is_some()
                })
                .expect("workbench")
    });
    until(cx, |cx| {
        cx.read(|cx| pane.read(cx).displayed_track_ids(cx) == vec![alpha])
    });
    let snapshot = cx.read(|cx| pane.read(cx).state_snapshot(cx));
    assert_eq!(snapshot.config.fft_size, 2048);
    assert_eq!(snapshot.config.window, WindowKind::Hann);
}

#[gpui_kit::test]
fn responsive_layout_audits_cleanly_across_locales_and_narrow_widths(cx: &mut TestAppContext) {
    let boot = boot_with(
        cx,
        BootOptions {
            size: size(px(900.), px(640.)),
            ..Default::default()
        },
    );
    let alpha = seed_track(
        &boot,
        cx,
        1,
        "夜曲 · Nocturne",
        synthetic_spectrum(96_000, &[1_000.0, 30_000.0], 4.0),
    );
    let bravo = seed_track(
        &boot,
        cx,
        2,
        "ليلة حب",
        synthetic_spectrum(44_100, &[1_000.0], 4.0),
    );
    let tab = open_command(&boot, cx, "inspect", vec![alpha, bravo]);
    let (window, _pane) = open_pane::<SpectrogramView>(cx, &boot.state, &tab);
    render(window, cx);

    // Choose side-by-side so the narrow audit also exercises the automatic stack fallback.
    click(window, format!("spectrogram-{tab}-config-btn"), cx);
    choose_option(
        window,
        format!("spectrogram-{tab}-compare-layout"),
        format!("spectrogram-{tab}-opt-compare-layout-sideBySide"),
        cx,
    );
    click(window, format!("spectrogram-{tab}-config-btn"), cx);

    let root = format!("spectrogram-{tab}");
    let header = format!("spectrogram-{tab}-header");
    let readout = format!("spectrogram-{tab}-readout");
    for locale in [Locale::EnUs, Locale::ZhHans, Locale::Ar] {
        cx.update(|cx| {
            boot.state
                .update(cx, |state, cx| state.set_locale(locale, cx));
        });
        for pane_size in [size(px(680.), px(360.)), size(px(220.), px(260.))] {
            cx.simulate_window_resize(window, pane_size);
            render(window, cx);
            cx.update_window(window, |_, window, cx| {
                window.render_frame(cx);
                assert_within_viewport(window, &[root.as_str(), header.as_str(), readout.as_str()]);
                assert_no_unexpected_text_overlap(window, Some(&root));
            })
            .expect("workbench");
        }
    }
}

struct ExportSinkGuard;

impl Drop for ExportSinkGuard {
    fn drop(&mut self) {
        set_export_sink_for_test(None);
    }
}

#[gpui_kit::test]
fn export_png_button_produces_valid_wysiwyg_png_bytes(cx: &mut TestAppContext) {
    let boot = boot(cx);
    let captured: Arc<Mutex<Option<(String, Vec<u8>)>>> = Arc::new(Mutex::new(None));
    let sink = Arc::clone(&captured);
    set_export_sink_for_test(Some(Arc::new(move |filename, bytes| {
        *sink.lock().expect("export sink") = Some((filename, bytes));
    })));
    let _guard = ExportSinkGuard;

    let track = seed_track(
        &boot,
        cx,
        1,
        "Alpha",
        synthetic_spectrum(96_000, &[1_000.0, 30_000.0], 4.0),
    );
    let tab = open_command(&boot, cx, "inspect", vec![track]);
    let (window, _pane) = open_pane::<SpectrogramView>(cx, &boot.state, &tab);
    render(window, cx);

    let export = format!("spectrogram-{tab}-export-png");
    until(cx, |cx| {
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            if window.try_find(export.clone()).is_some()
                && captured.lock().expect("export sink").is_none()
            {
                window.click(export.clone(), cx);
            }
        })
        .expect("workbench");
        captured.lock().expect("export sink").is_some()
    });

    let (filename, bytes) = captured
        .lock()
        .expect("export sink")
        .clone()
        .expect("captured PNG");
    assert!(
        filename.ends_with("_spectrogram.png"),
        "default export name keeps the subject: {filename}"
    );
    assert!(
        bytes.starts_with(b"\x89PNG\r\n\x1a\n"),
        "export writes a valid PNG signature"
    );
    let image = image::load_from_memory(&bytes).expect("decode exported PNG");
    assert_eq!(image.width(), 1600);
    assert!(image.height() >= 900, "export height {}", image.height());
    let rgba = image.to_rgba8();
    let first = *rgba.get_pixel(0, 0);
    assert!(
        rgba.pixels().any(|pixel| *pixel != first),
        "the exported heatmap must not be a uniform fill"
    );
}
