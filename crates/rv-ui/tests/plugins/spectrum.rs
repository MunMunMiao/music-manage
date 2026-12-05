use gpui_kit::test::TestWindowExt;
use gpui_kit::{AnyWindowHandle, AppContext, TestAppContext, px, size};
use rv_core::{DockZoneId, Locale};
use rv_plugin_api::{Invocation, decode_state};
use rv_plugin_spectrum::test_support::{SpectrumDisplayMode, SpectrumState, SpectrumView};
use rv_ui::test_support::{Boot, BootOptions, boot, boot_with, open_pane, until};
use rv_ui::ui_tree_audit::{assert_no_unexpected_text_overlap, assert_within_viewport};

const PLUGIN: &str = "spectrum";

fn open_spectrum(boot: &Boot, cx: &mut TestAppContext) -> String {
    cx.update(|cx| {
        boot.state.update(cx, |state, cx| {
            state.run_plugin_command(
                PLUGIN,
                "open",
                Invocation {
                    track_ids: Vec::new(),
                    worklist_id: None,
                    arg: None,
                },
                None,
                cx,
            );
        });
    });
    active_spectrum(boot, cx)
}

fn active_spectrum(boot: &Boot, cx: &mut TestAppContext) -> String {
    cx.read(|cx| {
        let tab = boot
            .state
            .read(cx)
            .active_tab(DockZoneId::Bottom)
            .expect("active spectrum tab");
        assert_eq!(tab.plugin, PLUGIN);
        tab.id.clone()
    })
}

fn spectrum_tab_count(boot: &Boot, cx: &mut TestAppContext) -> usize {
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

fn tab_state(boot: &Boot, tab: &str, cx: &mut TestAppContext) -> SpectrumState {
    cx.read(|cx| {
        let record = boot
            .state
            .read(cx)
            .workspace()
            .tabs
            .get(tab)
            .expect("spectrum tab record");
        decode_state::<SpectrumState>(&record.state)
    })
}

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
    tab: &str,
    trigger: &str,
    option: &str,
    cx: &mut TestAppContext,
) {
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.click(format!("spectrum-{tab}-{trigger}"), cx);
        window.render_frame(cx);
        window.click(format!("spectrum-{tab}-opt-{option}"), cx);
        window.render_frame(cx);
    })
    .expect("workbench");
}

#[gpui_kit::test]
fn opens_multiple_spectrum_tabs_with_independent_band_counts_and_modes(cx: &mut TestAppContext) {
    let boot = boot(cx);
    let first = open_spectrum(&boot, cx);
    let (first_window, first_pane) = open_pane::<SpectrumView>(cx, &boot.state, &first);
    render(first_window, cx);

    click(first_window, format!("spectrum-{first}-config-btn"), cx);
    choose_option(first_window, &first, "bands", "bands-16", cx);
    choose_option(first_window, &first, "mode", "mode-curve", cx);

    assert_eq!(tab_state(&boot, &first, cx).band_count, 16);
    assert_eq!(
        tab_state(&boot, &first, cx).display_mode,
        SpectrumDisplayMode::Curve
    );
    assert_eq!(
        cx.read(|cx| first_pane.read(cx).state_snapshot(cx)),
        tab_state(&boot, &first, cx)
    );

    let second = open_spectrum(&boot, cx);
    assert_ne!(first, second);
    assert_eq!(spectrum_tab_count(&boot, cx), 2);
    assert_eq!(tab_state(&boot, &second, cx), SpectrumState::default());

    let (second_window, second_pane) = open_pane::<SpectrumView>(cx, &boot.state, &second);
    render(second_window, cx);
    click(second_window, format!("spectrum-{second}-config-btn"), cx);
    choose_option(second_window, &second, "bands", "bands-128", cx);
    choose_option(second_window, &second, "mode", "mode-segmentedLed", cx);
    choose_option(second_window, &second, "fft", "fft-4096", cx);

    let second_state = tab_state(&boot, &second, cx);
    assert_eq!(second_state.band_count, 128);
    assert_eq!(second_state.display_mode, SpectrumDisplayMode::SegmentedLed);
    assert_eq!(second_state.fft_size, 4096);
    assert_eq!(
        cx.read(|cx| second_pane.read(cx).state_snapshot(cx)),
        second_state,
        "the second tab must not disturb the first"
    );

    let first_state = tab_state(&boot, &first, cx);
    assert_eq!(first_state.band_count, 16);
    assert_eq!(first_state.display_mode, SpectrumDisplayMode::Curve);
    assert_eq!(first_state.fft_size, 2048);
}

#[gpui_kit::test]
fn config_popover_updates_state_and_reset_restores_defaults(cx: &mut TestAppContext) {
    let boot = boot(cx);
    let tab = open_spectrum(&boot, cx);
    let (window, pane) = open_pane::<SpectrumView>(cx, &boot.state, &tab);
    render(window, cx);

    let popover = format!("spectrum-{tab}-config-popover");
    assert!(
        cx.update_window(window, |_, window, _| window
            .try_find(popover.clone())
            .is_none())
            .expect("workbench")
    );

    click(window, format!("spectrum-{tab}-config-btn"), cx);
    assert!(
        cx.update_window(window, |_, window, _| window
            .try_find(popover.clone())
            .is_some())
            .expect("workbench"),
        "the gear opens the anchored popover"
    );

    choose_option(window, &tab, "bands", "bands-128", cx);
    choose_option(window, &tab, "mode", "mode-curve", cx);
    choose_option(window, &tab, "fft", "fft-4096", cx);
    choose_option(window, &tab, "range", "range-120", cx);
    choose_option(window, &tab, "channels", "channels-stereoLr", cx);
    choose_option(window, &tab, "peak", "peak-infinite", cx);
    click(window, format!("spectrum-{tab}-toggle-grid"), cx);

    let changed = tab_state(&boot, &tab, cx);
    assert_eq!(changed.band_count, 128);
    assert_eq!(changed.display_mode, SpectrumDisplayMode::Curve);
    assert_eq!(changed.fft_size, 4096);
    assert_eq!(changed.range_db, 120);
    assert!(!changed.show_grid);
    assert_eq!(cx.read(|cx| pane.read(cx).state_snapshot(cx)), changed);

    click(window, format!("spectrum-{tab}-reset"), cx);

    let reset = tab_state(&boot, &tab, cx);
    assert_eq!(reset, SpectrumState::default());
    assert_eq!(
        cx.read(|cx| pane.read(cx).state_snapshot(cx)),
        SpectrumState::default()
    );
    assert_eq!(cx.read(|cx| pane.read(cx).peak_band_index()), None);
}

#[gpui_kit::test]
fn injected_1khz_sine_lights_spectrum_and_settles_on_stop(cx: &mut TestAppContext) {
    let boot = boot(cx);
    let tab = open_spectrum(&boot, cx);
    let (_window, pane) = open_pane::<SpectrumView>(cx, &boot.state, &tab);

    let rate = 48_000u32;
    let sine: Vec<f32> = (0..4096)
        .map(|index| (std::f32::consts::TAU * 1_000.0 * index as f32 / rate as f32).sin() * 0.9)
        .collect();
    let tap = cx.read(|cx| boot.state.read(cx).app().transport().audio_tap());
    tap.inject_test_samples(&sine, 1, rate, 1.0, 7, true);

    let keep_animating = cx.update(|cx| pane.update(cx, |view, cx| view.step_for_test(0.016, cx)));
    assert!(keep_animating, "live audio keeps requesting frames");
    let peak = cx
        .read(|cx| pane.read(cx).peak_band_index())
        .expect("the sine lights one band");
    assert!(
        (30..=42).contains(&peak),
        "1 kHz must land in the log band around 1 kHz, got {peak}"
    );

    tap.inject_test_samples(&[0.0; 2048], 1, rate, 1.0, 8, false);
    let mut settled = false;
    for _ in 0..400 {
        settled = !cx.update(|cx| pane.update(cx, |view, cx| view.step_for_test(0.05, cx)));
        if settled {
            break;
        }
    }
    assert!(settled, "silence decays to a settled spectrum");
    assert_eq!(cx.read(|cx| pane.read(cx).peak_band_index()), None);
}

#[gpui_kit::test]
fn spectrum_layout_holds_in_rtl_and_narrow_pane(cx: &mut TestAppContext) {
    let boot = boot_with(
        cx,
        BootOptions {
            size: size(px(900.), px(640.)),
            ..Default::default()
        },
    );
    cx.update(|cx| {
        boot.state.update(cx, |state, cx| {
            state.set_locale(Locale::Ar, cx);
            state.set_bottom_height(160., cx);
            state.set_dock_open(DockZoneId::Bottom, true, cx);
        });
    });
    let tab = open_spectrum(&boot, cx);
    let root = format!("spectrum-{tab}");
    let header = format!("spectrum-{tab}-header");
    let readout = format!("spectrum-{tab}-readout");
    let canvas = format!("spectrum-{tab}-canvas");

    for locale in [Locale::Ar, Locale::EnUs] {
        cx.update(|cx| {
            boot.state
                .update(cx, |state, cx| state.set_locale(locale, cx));
        });
        render(boot.window, cx);
        cx.update_window(boot.window, |_, window, _| {
            assert!(window.find(root.clone()).visible());
            assert!(window.find(canvas.clone()).visible());
            assert!(window.find(readout.clone()).visible());
            assert_within_viewport(
                window,
                &[
                    root.as_str(),
                    header.as_str(),
                    readout.as_str(),
                    canvas.as_str(),
                ],
            );
            assert_no_unexpected_text_overlap(window, Some(&root));
        })
        .expect("workbench");
    }

    until(cx, |cx| {
        cx.update_window(boot.window, |_, window, cx| {
            window.render_frame(cx);
            window.find(canvas.clone()).visible()
        })
        .expect("workbench")
    });
}
