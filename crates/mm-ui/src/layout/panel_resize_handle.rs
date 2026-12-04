//! Keyboard and pointer resize handles for the three docks.
//!
//! `[DOMAIN_EXCEPTION]` These handles are hand-rolled rather than built on
//! `gpui_base::resizable::resize_handle`. That component calls `Window::refresh()`
//! unconditionally on every drag move (five call sites in
//! `gpui-base-0.11.0/src/resizable/resize_handle.rs`), which invalidates the whole
//! window and re-renders `AppRootView`. Projected over 60 drag steps that measured
//! **117 root renders**, while
//! `tests::dock_resize_drag_60_steps_emits_zero_workbench_notifies_and_skips_root_renders`
//! requires exactly 0 — the workbench's retained-rendering contract depends on a drag
//! touching only the `DockLayoutSlice` entity and the affected panel.
//!
//! Do not migrate these handles to the library component. Doing so requires upstream
//! work: the handle needs a way to redraw itself without invalidating the window.

use crate::state::{DockLayoutSlice, WorkbenchState};
use gpui_kit::base::{LayoutDirection, TestSupportExt};
use gpui_kit::prelude::*;
use gpui_kit::{
    Context, Entity, FocusHandle, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent, Render,
    SharedString, Styled, Subscription, Window, div, px,
};
use mm_core::DockZoneId;

/// Hit area of a dock splitter: wide enough to grab, thin enough not to steal clicks.
pub(crate) const DOCK_RESIZE_HANDLE_THICKNESS: gpui_kit::Pixels = px(5.);

/// Which dock edge this handle drags.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResizeEdge {
    Left,
    Right,
    Top,
}

/// Drag handle. Arrow keys step 12px, Shift steps 40px, Home/End jump to the clamp.
#[derive(Debug)]
pub struct PanelResizeHandle {
    state: Entity<WorkbenchState>,
    dock_layout: Entity<DockLayoutSlice>,
    edge: ResizeEdge,
    focus: FocusHandle,
    _dock_layout_watch: Subscription,
}

impl PanelResizeHandle {
    pub fn new(state: Entity<WorkbenchState>, edge: ResizeEdge, cx: &mut Context<Self>) -> Self {
        let dock_layout = state.read(cx).dock_layout_slice().clone();
        let _dock_layout_watch = cx.observe(&dock_layout, |_, layout, cx| {
            if layout.read(cx).split_drag_zone().is_none() {
                cx.notify();
            }
        });
        Self {
            state,
            dock_layout,
            edge,
            focus: cx.focus_handle(),
            _dock_layout_watch,
        }
    }

    fn zone(&self) -> DockZoneId {
        match self.edge {
            ResizeEdge::Left => DockZoneId::Left,
            ResizeEdge::Right => DockZoneId::Right,
            ResizeEdge::Top => DockZoneId::Bottom,
        }
    }

    fn nudge(&mut self, delta: f32, cx: &mut Context<Self>) {
        let zone = self.zone();
        let current = self.dock_layout.read(cx).resize_size(zone);
        self.state.update(cx, |state, cx| {
            state.set_dock_width(zone, current + f64::from(delta), cx);
        });
    }

    fn apply_key(&mut self, key: &str, step: f32, cx: &mut Context<Self>) -> bool {
        let rtl = LayoutDirection::global(cx).is_rtl();
        if let Some(delta) = resize_key_delta(self.edge, key, step, rtl) {
            self.nudge(delta, cx);
            true
        } else {
            false
        }
    }

    fn jump(&mut self, to_end: bool, cx: &mut Context<Self>) {
        let zone = self.zone();
        self.state.update(cx, |state, cx| {
            let extreme = if to_end { 100_000.0 } else { 0.0 };
            state.set_dock_width(zone, extreme, cx);
        });
    }
}

impl Render for PanelResizeHandle {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = self.state.read(cx).mono_theme();
        let id = match self.edge {
            ResizeEdge::Left => "left-dock-resize-handle",
            ResizeEdge::Right => "right-dock-resize-handle",
            ResizeEdge::Top => "bottom-dock-resize-handle",
        };
        let horizontal = matches!(self.edge, ResizeEdge::Top);
        let layout = self.dock_layout.read(cx);
        let dragging = layout
            .resize_drag()
            .is_some_and(|drag| drag.zone == self.zone());
        let (min, max, current) = layout.dock_size_limits(self.zone());
        let resize_label = match self.edge {
            ResizeEdge::Left => self.state.read(cx).t("shell.dock.resizeLeft"),
            ResizeEdge::Right => self.state.read(cx).t("shell.dock.resizeRight"),
            ResizeEdge::Top => self.state.read(cx).t("shell.dock.resizeBottom"),
        };
        let hover_tint = theme.accent.opacity(0.45);
        let focused = self.focus.is_focused(window) && window.last_input_was_keyboard();
        div()
            .id(id)
            .role(gpui_kit::Role::Splitter)
            .aria_label(SharedString::from(resize_label))
            .aria_orientation(if horizontal {
                gpui_kit::accesskit::Orientation::Horizontal
            } else {
                gpui_kit::accesskit::Orientation::Vertical
            })
            .aria_min_numeric_value(min)
            .aria_max_numeric_value(max)
            .aria_numeric_value(current)
            .flex_shrink_0()
            .when(horizontal, |this| {
                this.h(DOCK_RESIZE_HANDLE_THICKNESS)
                    .w_full()
                    .cursor_ns_resize()
            })
            .when(!horizontal, |this| {
                this.w(DOCK_RESIZE_HANDLE_THICKNESS)
                    .h_full()
                    .cursor_ew_resize()
            })
            .group("resize-handle")
            .flex()
            .items_center()
            .justify_center()
            .bg(gpui_kit::transparent_black())
            .child(
                div()
                    .when(horizontal, |line| line.w_full().h(px(1.)))
                    .when(!horizontal, |line| line.h_full().w(px(1.)))
                    .bg(if dragging || focused {
                        hover_tint
                    } else {
                        gpui_kit::transparent_black()
                    })
                    .group_hover("resize-handle", move |s| s.bg(hover_tint)),
            )
            .test_support()
            .track_focus(&self.focus)
            .tab_stop(true)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, window, cx| {
                    // The root view tracks the pointer after it leaves this 5px strip.
                    let cursor = if matches!(this.edge, ResizeEdge::Top) {
                        event.position.y.as_f32()
                    } else {
                        event.position.x.as_f32()
                    };
                    let zone = this.zone();
                    this.focus.focus(window, cx);
                    this.dock_layout.update(cx, |layout, cx| {
                        layout.begin_resize_drag(zone, cursor, cx);
                    });
                }),
            )
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _window, cx| {
                let step = if event.keystroke.modifiers.shift {
                    40.0
                } else {
                    12.0
                };
                match event.keystroke.key.as_str() {
                    "escape" if this.dock_layout.read(cx).resize_drag().is_some() => {
                        this.dock_layout
                            .update(cx, |layout, cx| layout.cancel_resize_drag(cx));
                    }
                    "home" => this.jump(false, cx),
                    "end" => this.jump(true, cx),
                    key => {
                        if !this.apply_key(key, step, cx) {
                            return;
                        }
                    }
                }
                cx.stop_propagation();
            }))
    }
}

/// Signed size change for one arrow key.
///
/// Vertical handles ignore up/down. The bottom handle ignores left/right.
/// Right and left edges widen toward the center, and RTL mirrors that axis.
pub(crate) fn resize_key_delta(edge: ResizeEdge, key: &str, step: f32, rtl: bool) -> Option<f32> {
    match edge {
        ResizeEdge::Left => match key {
            "right" => Some(if rtl { -step } else { step }),
            "left" => Some(if rtl { step } else { -step }),
            _ => None,
        },
        ResizeEdge::Right => match key {
            "left" => Some(if rtl { -step } else { step }),
            "right" => Some(if rtl { step } else { -step }),
            _ => None,
        },
        ResizeEdge::Top => match key {
            "up" => Some(step),
            "down" => Some(-step),
            _ => None,
        },
    }
}
