//! Standalone window for one popped-out tab or the whole bottom dock.

use crate::actions::{CloseWindow, DockBackPopout};
use crate::dialogs::ImageViewerWindow;
use crate::dock::DockZoneView;
use crate::dock::dock_tab_body::{BodyTab, DockTabBody};
use crate::layout::client_caption_controls::{client_caption_controls, titlebar_mouse_down};
use crate::layout::toast_overlay::ToastOverlay;
use crate::state::{self, DockLayoutSlice, WorkbenchState};
use gpui_kit::assets::IconName;
use gpui_kit::base::{LogicalStyledExt, TestSupportExt, TestTextExt};
use gpui_kit::prelude::*;
use gpui_kit::{
    App, Context, Entity, FocusHandle, IntoElement, MouseButton, ParentElement, Render,
    SharedString, Subscription, Window, WindowAppearance, WindowControlArea, div, px,
};
use mm_core::{DockZoneId, PopoutWindowKind, SupportedPlatform, current_platform};
use mm_ui_kit::components::{MonoButton, MonoButtonSize, MonoButtonVariant};
use mm_ui_kit::theme::metrics;
use std::time::Duration;

pub(super) const POPOUT_TITLEBAR_HEIGHT: f32 = 40.0;

fn popout_window_title(snapshot: &WorkbenchState, window_id: &str, cx: &App) -> String {
    match snapshot.workspace().popouts.get(window_id) {
        Some(popout) if popout.kind == PopoutWindowKind::BottomDock => {
            snapshot.t("shell.dock.bottomTitle")
        }
        Some(popout) => popout
            .tab_id
            .as_ref()
            .and_then(|id| snapshot.workspace().tabs.get(id))
            .map(|tab| state::localized_tab_title(snapshot, tab, cx))
            .unwrap_or_else(|| snapshot.t("shell.appName")),
        None => snapshot.t("shell.appName"),
    }
}

/// Popout root view.
#[derive(Debug)]
pub struct PopoutWindowView {
    state: Entity<WorkbenchState>,
    window_id: String,
    last_title: String,
    body: Option<Entity<DockTabBody>>,
    panel: Option<Entity<DockZoneView>>,
    toasts: Entity<ToastOverlay>,
    viewer: Entity<ImageViewerWindow>,
    focus: FocusHandle,
    bounds_save_gen: u64,
    _bounds_watch: Subscription,
    _display_watch: Subscription,
    _appearance_watch: Subscription,
    _activation_watch: Subscription,
}

impl PopoutWindowView {
    pub fn new(
        state: Entity<WorkbenchState>,
        window_id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let last_title = popout_window_title(state.read(cx), &window_id, cx);
        window.set_window_title(&last_title);
        let popout = state.read(cx).workspace().popouts.get(&window_id).cloned();
        let (body, panel) = if let Some(popout) = popout {
            if popout.kind == PopoutWindowKind::BottomDock {
                (
                    None,
                    Some(
                        cx.new(|cx| DockZoneView::new(state.clone(), DockZoneId::Bottom, true, cx)),
                    ),
                )
            } else if let Some(tab_id) = popout.tab_id {
                (
                    Some(cx.new(|cx| {
                        DockTabBody::new(state.clone(), BodyTab::Pinned(tab_id), window, cx)
                    })),
                    None,
                )
            } else {
                (None, None)
            }
        } else {
            (None, None)
        };
        let state_for_close = state.clone();
        let id_for_close = window_id.clone();
        window.on_window_should_close(cx, move |_window, cx| {
            crate::app::note_popout_user_close(&id_for_close, cx);
            state_for_close.update(cx, |state, cx| {
                state.dock_back_popout(id_for_close.clone(), cx);
            });
            cx.defer(crate::app::focus_main_window);
            true
        });
        let dark = matches!(
            window.appearance(),
            WindowAppearance::Dark | WindowAppearance::VibrantDark
        );
        state.update(cx, |state, cx| state.set_system_dark(dark, cx));
        let _appearance_watch = cx.observe_window_appearance(window, |this, window, cx| {
            let dark = matches!(
                window.appearance(),
                WindowAppearance::Dark | WindowAppearance::VibrantDark
            );
            this.state
                .update(cx, |state, cx| state.set_system_dark(dark, cx));
        });
        let _bounds_watch = cx.observe_window_bounds(window, Self::queue_geometry_save);
        let _display_watch = cx.observe_window_display(window, Self::queue_geometry_save);
        let _activation_watch = cx.observe_window_activation(window, |this, window, cx| {
            if this.panel.is_some() && !window.is_window_active() {
                let layout = this.state.read(cx).dock_layout_slice().clone();
                if layout.read(cx).split_drag_zone() == Some(DockZoneId::Bottom) {
                    layout.update(cx, DockLayoutSlice::cancel_pointer_resize);
                }
            }
        });
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        let toasts = cx.new(|_| ToastOverlay::new(state.clone()));
        let viewer = cx.new(|cx| ImageViewerWindow::new(state.clone(), window, cx));
        Self {
            state,
            window_id,
            last_title,
            body,
            panel,
            toasts,
            viewer,
            focus,
            bounds_save_gen: 0,
            _bounds_watch,
            _display_watch,
            _appearance_watch,
            _activation_watch,
        }
    }

    fn queue_geometry_save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (bounds, display) = crate::app::capture_window_geometry(window, cx);
        self.bounds_save_gen = self.bounds_save_gen.wrapping_add(1);
        let generation = self.bounds_save_gen;
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(250))
                .await;
            let _ = this.update(cx, |this, cx| {
                if this.bounds_save_gen == generation {
                    this.state.update(cx, |state, cx| {
                        state.save_window_geometry(Some(&this.window_id), bounds, display, cx)
                    });
                }
            });
        })
        .detach();
    }

    fn dock_back(&mut self, cx: &mut Context<Self>) {
        let window_id = self.window_id.clone();
        let state = self.state.clone();
        cx.defer(move |cx| {
            state.update(cx, |state, cx| state.dock_back_popout(window_id, cx));
            crate::app::focus_main_window(cx);
        });
    }
}

impl Render for PopoutWindowView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Read everything needed from the state up front. Holding the snapshot borrow across
        // the builder would make `cx` unavailable for the in-window menu below, and the chain
        // itself uses `snapshot` deep inside (`is_rtl`), so the borrow cannot be shortened later.
        let (theme, title, dock_label, rtl, traffic) = {
            let snapshot = self.state.read(cx);
            (
                snapshot.mono_theme(),
                popout_window_title(snapshot, &self.window_id, cx),
                snapshot.t("shell.dock.dockBack"),
                snapshot.is_rtl(),
                current_platform() == SupportedPlatform::Darwin,
            )
        };
        if title != self.last_title {
            _window.set_window_title(&title);
            self.last_title = title.clone();
        }
        // The in-window menu bar only exists off macOS, and it needs `&mut` access to the
        // window and app. It is built here, after the state snapshot is dropped and before
        // `caption` takes its own borrow of `_window`, so no two borrows overlap.
        #[cfg(not(target_os = "macos"))]
        let in_window_menu: Option<gpui_kit::AnyElement> =
            Some(crate::menu::in_window_menu(_window, cx).into_any_element());
        #[cfg(target_os = "macos")]
        let in_window_menu: Option<gpui_kit::AnyElement> = None;
        let caption = client_caption_controls(
            &self.state,
            _window,
            cx,
            cx.listener(|this, _, _, cx| this.dock_back(cx)),
        );
        let (left_pad, right_pad) =
            crate::layout::TopTitlebar::leading_padding_edges(traffic && caption.is_none(), rtl);
        div()
            .id("popout-window")
            .test_support()
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(theme.bg)
            .key_context("PopoutWindow")
            .track_focus(&self.focus)
            .role(gpui_kit::Role::Window)
            .on_action(cx.listener(|this, _: &CloseWindow, _window, cx| {
                this.dock_back(cx);
                cx.stop_propagation();
            }))
            .on_action(cx.listener(|this, _: &DockBackPopout, _window, cx| {
                this.dock_back(cx);
                cx.stop_propagation();
            }))
            .when(self.panel.is_some(), |this| {
                let layout = self.state.read(cx).dock_layout_slice().clone();
                this.on_mouse_move({
                    let layout = layout.clone();
                    move |event, _, cx| {
                        DockLayoutSlice::route_pointer_resize(&layout, event.position, cx)
                    }
                })
                .capture_any_mouse_up({
                    let state = self.state.clone();
                    move |event, _, cx| {
                        if event.button == MouseButton::Left
                            && layout.read(cx).split_drag_zone() == Some(DockZoneId::Bottom)
                        {
                            state.update(cx, WorkbenchState::end_pointer_resize);
                        }
                    }
                })
                .on_mouse_up_out(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        if this
                            .state
                            .read(cx)
                            .dock_layout_slice()
                            .read(cx)
                            .split_drag_zone()
                            == Some(DockZoneId::Bottom)
                        {
                            this.state.update(cx, WorkbenchState::end_pointer_resize);
                        }
                    }),
                )
            })
            .children(in_window_menu)
            .child(
                div()
                    .id("popout-titlebar")
                    .test_support()
                    .h(px(POPOUT_TITLEBAR_HEIGHT))
                    .flex_row_dir(cx)
                    .flex_shrink_0()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .pl(px(left_pad))
                    .pr(px(right_pad))
                    .bg(theme.bg_chrome)
                    .border_b(px(1.))
                    .border_color(theme.border)
                    .child(
                        div()
                            .id("popout-title")
                            .window_control_area(WindowControlArea::Drag)
                            .on_mouse_down(gpui_kit::MouseButton::Left, titlebar_mouse_down)
                            .on_mouse_down(gpui_kit::MouseButton::Right, titlebar_mouse_down)
                            .flex_1()
                            .h_full()
                            .flex()
                            .items_center()
                            .min_w(px(0.))
                            .overflow_hidden()
                            .text_ellipsis()
                            .whitespace_nowrap()
                            .text_start(cx)
                            .text_size(metrics::FONT_SIZE_SM)
                            .font_weight(gpui_kit::FontWeight::MEDIUM)
                            .text_color(theme.fg)
                            .aria_label(SharedString::from(title.clone()))
                            .test_text(SharedString::from(title.clone()))
                            .child(title)
                            .test_support(),
                    )
                    .child(
                        MonoButton::icon_only(
                            "popout-dock-back",
                            if rtl {
                                IconName::ArrowDownRight
                            } else {
                                IconName::ArrowDownLeft
                            },
                            dock_label,
                        )
                        .variant(MonoButtonVariant::Ghost)
                        .size(MonoButtonSize::Xs)
                        .build(&theme, cx)
                        .on_mouse_down(gpui_kit::MouseButton::Left, |_, _, cx| {
                            cx.stop_propagation()
                        })
                        .on_click(cx.listener(|this, _, _, cx| this.dock_back(cx))),
                    )
                    .children(caption),
            )
            .child(
                div()
                    .flex_1()
                    .min_h(px(0.))
                    .bg(theme.bg_panel)
                    .children(self.panel.clone())
                    .children(self.body.clone()),
            )
            .child(self.viewer.clone())
            .child(self.toasts.clone())
    }
}
