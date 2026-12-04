//! 40px window chrome: centered command trigger and dock toggles.

use super::client_caption_controls::{client_caption_controls, titlebar_mouse_down};
use crate::state::{CommandCenterMode, WorkbenchState};
use gpui_kit::assets::IconName;
use gpui_kit::base::{LogicalStyledExt, TestSupportExt, TestTextExt};
use gpui_kit::component::Icon;
use gpui_kit::component::button::ButtonRounded;
use gpui_kit::component::kbd::Kbd;
use gpui_kit::prelude::*;
use gpui_kit::{
    App, Entity, IntoElement, MouseButton, ParentElement, RenderOnce, SharedString, Styled, Window,
    WindowControlArea, div, px,
};
use mm_core::{DockZoneId, SupportedPlatform, TOP_BAR_HEIGHT, current_platform};
use mm_ui_kit::components::{MonoButton, MonoButtonSize, MonoButtonVariant};
use mm_ui_kit::theme::metrics;

/// Drag area reserved for the app title (narrower when the dock toggles are compact).
const TITLE_AREA_W: gpui_kit::Pixels = px(92.);
const TITLE_AREA_W_COMPACT: gpui_kit::Pixels = px(84.);
/// Width range of the titlebar search field.
const SEARCH_MIN_W: gpui_kit::Pixels = px(140.);
const SEARCH_MAX_W: gpui_kit::Pixels = px(460.);

/// Main window title bar.
#[derive(Debug, IntoElement)]
pub struct TopTitlebar {
    state: Entity<WorkbenchState>,
}

impl TopTitlebar {
    pub fn new(state: Entity<WorkbenchState>) -> Self {
        Self { state }
    }

    pub(crate) fn leading_padding(mac_traffic_lights: bool) -> f32 {
        if mac_traffic_lights {
            mm_core::MAC_TRAFFIC_LIGHTS_INSET_PX as f32
        } else {
            10.0
        }
    }

    pub(crate) fn leading_padding_edges(mac_traffic_lights: bool, rtl: bool) -> (f32, f32) {
        let leading = Self::leading_padding(mac_traffic_lights);
        if mac_traffic_lights && rtl {
            (leading, leading)
        } else {
            (leading, 10.0)
        }
    }
}

impl RenderOnce for TopTitlebar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let close_state = self.state.clone();
        let caption = client_caption_controls(&self.state, window, cx, move |_, window, cx| {
            if crate::app::request_main_window_close(&close_state, cx) {
                window.remove_window();
            }
        });
        let state = self.state.read(cx);
        let theme = state.mono_theme();
        let left_open = state.workspace().docks.left.open;
        let bottom_open = state.workspace().docks.bottom.open
            && state.workspace().bottom_dock_popped_out_window_id.is_none();
        let right_open = state.workspace().docks.right.open;
        let query = state.search_text().unwrap_or("").to_owned();
        let mac = current_platform() == SupportedPlatform::Darwin;
        let search_label = state.t("shell.commandCenter.placeholder");
        let left_label = state.t("shell.titlebar.toggleLeftDock").to_owned();
        let bottom_label = state.t("shell.titlebar.toggleBottomDock").to_owned();
        let right_label = state.t("shell.titlebar.toggleRightDock").to_owned();
        let left_shortcut = if mac { "⌘B" } else { "Ctrl+B" };
        let bottom_shortcut = if mac { "⌘J" } else { "Ctrl+J" };
        let right_shortcut = if mac { "⌘\\" } else { "Ctrl+\\" };
        let rtl = state.is_rtl();
        let rtl_traffic =
            mac && rtl && caption.is_none() && (!right_open || state.right_drawer_open());
        let widths = state.dock_track_widths(false);
        let center_width =
            window.viewport_size().width.as_f32() - ((widths.left + widths.right) as f32);
        let compact = caption.is_some() || center_width < 360.;
        let compact_toggles = center_width < 360.;
        let show_app_title = !left_open && !compact && caption.is_none() && center_width >= 700.;
        let app_title = show_app_title.then(|| state.t("shell.appName"));
        let title_traffic_inset = mac && show_app_title && !rtl_traffic;
        let handle = self.state.clone();
        div()
            .id("top-titlebar")
            .h(px(TOP_BAR_HEIGHT as f32))
            .w_full()
            .flex_shrink_0()
            .flex_row_dir(cx)
            .items_center()
            .justify_center()
            .gap_2()
            .px(metrics::SPACE_10)
            .when(title_traffic_inset, |this| {
                this.ps(
                    px(mm_core::MAC_TRAFFIC_LIGHTS_INSET_PX as f32 + mm_core::SPACE_4),
                    cx,
                )
            })
            .when(rtl_traffic, |this| {
                let clearance = px(mm_core::MAC_TRAFFIC_LIGHTS_INSET_PX as f32 + mm_core::SPACE_8);
                this.pl(clearance).pr(clearance)
            })
            .bg(theme.bg_chrome)
            .border_b(px(1.))
            .border_color(theme.border)
            .on_mouse_down(MouseButton::Left, titlebar_mouse_down)
            .on_mouse_down(MouseButton::Right, titlebar_mouse_down)
            .child(
                div()
                    .id("titlebar-leading")
                    .window_control_area(WindowControlArea::Drag)
                    .when(show_app_title, |this| this.flex_1().min_w(TITLE_AREA_W))
                    .when(!show_app_title, |this| {
                        this.w(if compact_toggles {
                            TITLE_AREA_W_COMPACT
                        } else {
                            TITLE_AREA_W
                        })
                        .when(caption.is_some(), |this| this.w(metrics::SPACE_8))
                        .flex_shrink_0()
                    })
                    .flex_row_dir(cx)
                    .items_center()
                    .overflow_hidden()
                    .h_full()
                    .when_some(app_title, |this, title| {
                        this.child(
                            div()
                                .id("titlebar-app-name")
                                .min_w_0()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .text_size(metrics::FONT_SIZE_SM)
                                .font_weight(gpui_kit::FontWeight::MEDIUM)
                                .text_color(theme.fg_3)
                                .aria_label(SharedString::from(title.clone()))
                                .test_text(SharedString::from(title.clone()))
                                .child(title)
                                .test_support(),
                        )
                    })
                    .test_support(),
            )
            .child(command_trigger(
                &theme,
                &query,
                &search_label,
                mac,
                compact,
                handle.clone(),
                cx,
            ))
            .child(
                div()
                    .id("titlebar-trailing")
                    .when(show_app_title, |this| this.flex_1().min_w(TITLE_AREA_W))
                    .when(!show_app_title, |this| {
                        this.w(if compact_toggles {
                            TITLE_AREA_W_COMPACT
                        } else {
                            TITLE_AREA_W
                        })
                        .flex_shrink_0()
                    })
                    .flex_row_dir(cx)
                    .items_center()
                    .justify_flex_end()
                    .gap_1()
                    .child(dock_button(
                        "titlebar-dock-left",
                        if rtl {
                            IconName::PanelRight
                        } else {
                            IconName::PanelLeft
                        },
                        &format!("{left_label} ({left_shortcut})"),
                        left_open,
                        DockZoneId::Left,
                        &theme,
                        compact_toggles,
                        handle.clone(),
                        cx,
                    ))
                    .child(dock_button(
                        "titlebar-dock-bottom",
                        IconName::PanelBottom,
                        &format!("{bottom_label} ({bottom_shortcut})"),
                        bottom_open,
                        DockZoneId::Bottom,
                        &theme,
                        compact_toggles,
                        handle.clone(),
                        cx,
                    ))
                    .child(dock_button(
                        "titlebar-dock-right",
                        if rtl {
                            IconName::PanelLeft
                        } else {
                            IconName::PanelRight
                        },
                        &format!("{right_label} ({right_shortcut})"),
                        right_open,
                        DockZoneId::Right,
                        &theme,
                        compact_toggles,
                        handle,
                        cx,
                    ))
                    .test_support(),
            )
            .children(caption)
            .test_support()
    }
}

fn command_trigger(
    theme: &mm_ui_kit::theme::MonoTheme,
    query: &str,
    search_label: &str,
    mac: bool,
    compact: bool,
    state: Entity<WorkbenchState>,
    cx: &App,
) -> impl IntoElement {
    let placeholder = query.is_empty();
    let shown = if placeholder {
        search_label.to_owned()
    } else {
        query.to_owned()
    };
    let clear_label = state.read(cx).t("library.search.clear");
    let open = state.clone();
    let clear = state;
    div()
        .id("command-trigger")
        .flex_1()
        .max_w(SEARCH_MAX_W)
        .min_w(SEARCH_MIN_W)
        // Keep traffic clearance and controls reachable below a 360px center pane.
        .when(compact, |this| this.min_w_0())
        .child(
            MonoButton::new("command-center-trigger", shown.clone())
                .custom_content()
                .on_press(move |_window, cx| {
                    open.update(cx, |state, cx| {
                        state.open_command_center(CommandCenterMode::Search, cx);
                    });
                })
                .build_base(theme)
                .h(metrics::CONTROL_H_MD)
                .w_full()
                .px(metrics::SPACE_10)
                .bg(theme.bg_subtle)
                .rounded(px(theme.radius_md))
                .border_1()
                .border_color(theme.border)
                .child(
                    div()
                        .flex_row_dir(cx)
                        .items_center()
                        .gap(metrics::SPACE_6)
                        .w_full()
                        .min_w(px(0.))
                        .child(
                            Icon::new(IconName::Search)
                                .size(metrics::ICON_SIZE_SM)
                                .flex_shrink_0()
                                .text_color(if placeholder { theme.fg_3 } else { theme.fg }),
                        )
                        .child(
                            div()
                                .id("command-trigger-text")
                                .flex_1()
                                .min_w(px(0.))
                                .overflow_hidden()
                                .text_ellipsis()
                                .whitespace_nowrap()
                                .text_start(cx)
                                .text_size(metrics::FONT_SIZE_SM)
                                .text_color(if placeholder { theme.fg_3 } else { theme.fg })
                                .aria_label(SharedString::from(shown.clone()))
                                .test_text(SharedString::from(shown.clone()))
                                .child(shown)
                                .test_support(),
                        )
                        .when(!placeholder, |this| {
                            this.child(
                                MonoButton::icon_only(
                                    "titlebar-search-clear",
                                    IconName::X,
                                    clear_label,
                                )
                                .variant(MonoButtonVariant::Ghost)
                                .size(MonoButtonSize::Xs)
                                .on_press(move |_window, cx| {
                                    cx.stop_propagation();
                                    clear.update(cx, |state, cx| state.set_search_text("", cx));
                                })
                                .build_base(theme)
                                .flex_shrink_0()
                                .w(metrics::CONTROL_H_XS)
                                .h(metrics::CONTROL_H_XS)
                                .text_color(theme.fg_3),
                            )
                        })
                        .when(!compact, |this| {
                            this.child(
                                Kbd::new(
                                    gpui_kit::Keystroke::parse(if mac {
                                        "cmd-k"
                                    } else {
                                        "ctrl-k"
                                    })
                                    .expect("search shortcut"),
                                )
                                .bg(theme.bg_elev)
                                .border_1()
                                .border_color(theme.border)
                                .text_color(theme.fg_3)
                                .px(metrics::SPACE_4)
                                .rounded(metrics::RADIUS_XS)
                                .text_size(metrics::FONT_SIZE_2XS),
                            )
                        }),
                ),
        )
        .test_support()
}

#[expect(
    clippy::too_many_arguments,
    reason = "one toolbar button: its id, icon, tooltip, state flags and zone"
)]
fn dock_button(
    id: &'static str,
    icon: IconName,
    tooltip: &str,
    active: bool,
    zone: DockZoneId,
    theme: &mm_ui_kit::theme::MonoTheme,
    compact: bool,
    state: Entity<WorkbenchState>,
    cx: &App,
) -> impl IntoElement {
    let mut button = MonoButton::icon_only(id, icon, tooltip)
        .variant(MonoButtonVariant::Ghost)
        .size(if compact {
            MonoButtonSize::Xs
        } else {
            MonoButtonSize::Sm
        })
        .build(theme, cx)
        .rounded(ButtonRounded::Size(px(theme.radius_md)))
        .toggled(active);
    if active {
        button = button
            .bg(theme.accent_soft)
            .border_1()
            .border_color(theme.border)
            .text_color(theme.fg);
    }
    button.on_click(move |_event, _window, cx| {
        state.update(cx, |state, cx| state.toggle_dock(zone, cx));
    })
}
