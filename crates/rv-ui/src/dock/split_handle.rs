//! Internal dock splitters use the same local drag path as the outer dock handles.

use crate::state::{DockLayoutSlice, SplitDrag, WorkbenchState};
use gpui_kit::base::TestSupportExt;
use gpui_kit::prelude::*;
use gpui_kit::{App, Entity, IntoElement, MouseButton, Pixels, RenderOnce, Role, Window, div, px};
use rv_core::{DockZoneId, SplitAxis};
use std::{cell::RefCell, rc::Rc};

pub(super) const HANDLE_THICKNESS: Pixels = px(5.);

pub(crate) fn split_handle_sizes(
    start: &[f32],
    handle_index: usize,
    delta: f32,
    mins: &[f32],
) -> Vec<f32> {
    let mut sizes = start.to_vec();
    let (Some(&[before, after, ..]), Some(&[min_before, min_after, ..])) =
        (start.get(handle_index..), mins.get(handle_index..))
    else {
        return sizes;
    };
    let available = before + after;
    let minimum = min_before + min_after;
    let scale = if available <= minimum && minimum > 0. {
        // Share the compressed minimums proportionally after reserving divider travel.
        let travel = (available * (1. - available / minimum)).max(1.);
        (available - travel).max(0.) / minimum
    } else {
        1.
    };
    let lower = min_before * scale - before;
    let upper = after - min_after * scale;
    // A pane that started undersized can move toward its minimum without jumping.
    let delta = delta.clamp(lower.min(0.), upper.max(0.));
    sizes[handle_index] += delta;
    sizes[handle_index + 1] -= delta;
    sizes
}

#[derive(Clone, Debug)]
pub(super) struct SplitGeometry {
    pub(super) id: Rc<str>,
    pub(super) axis: SplitAxis,
    pub(super) minimums: Rc<[f32]>,
    pub(super) sizes: Rc<RefCell<Vec<f32>>>,
}

#[derive(IntoElement, Debug)]
pub(super) struct SplitResizeHandle {
    pub(super) state: Entity<WorkbenchState>,
    pub(super) zone: DockZoneId,
    pub(super) index: usize,
    pub(super) geometry: SplitGeometry,
}

impl RenderOnce for SplitResizeHandle {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let id = format!("dock-split-{}-{}", self.geometry.id, self.index);
        let focus = window
            .use_keyed_state(format!("{id}-focus"), cx, |_, cx| cx.focus_handle())
            .read(cx)
            .clone();
        let snapshot = self.state.read(cx);
        let layout = snapshot.dock_layout_slice().clone();
        let rtl = snapshot.is_rtl();
        let horizontal = self.geometry.axis == SplitAxis::Horizontal;
        let active = layout
            .read(cx)
            .split_handle_active(&self.geometry.id, self.index);
        let keyboard_focused = focus.is_focused(window) && window.last_input_was_keyboard();
        let tint = snapshot.mono_theme().accent.opacity(0.45);
        let label = snapshot.t("shell.dock.resizeSplit");
        let start = self.geometry.clone();
        let index = self.index;
        let zone = self.zone;
        let drag_layout = layout.clone();
        div()
            .id(id)
            .test_support()
            .track_focus(&focus)
            .tab_stop(true)
            .role(Role::Splitter)
            .aria_label(label)
            .aria_orientation(if horizontal {
                gpui_kit::accesskit::Orientation::Vertical
            } else {
                gpui_kit::accesskit::Orientation::Horizontal
            })
            .flex_shrink_0()
            .when(horizontal, |this| {
                this.w(HANDLE_THICKNESS).h_full().cursor_ew_resize()
            })
            .when(!horizontal, |this| {
                this.h(HANDLE_THICKNESS).w_full().cursor_ns_resize()
            })
            .group("dock-split-handle")
            .flex()
            .items_center()
            .justify_center()
            .child(
                div()
                    .when(horizontal, |line| line.h_full().w(px(1.)))
                    .when(!horizontal, |line| line.w_full().h(px(1.)))
                    .when(active || keyboard_focused, |line| line.bg(tint))
                    .group_hover("dock-split-handle", move |style| style.bg(tint)),
            )
            .on_mouse_down(MouseButton::Left, move |event, window, cx| {
                let sizes = start.sizes.borrow();
                if sizes.len() != start.minimums.len()
                    || drag_layout.read(cx).pointer_resize_active()
                {
                    return;
                }
                focus.focus(window, cx);
                window.prevent_default();
                let start_cursor = if horizontal {
                    event.position.x
                } else {
                    event.position.y
                };
                drag_layout.update(cx, |layout, cx| {
                    layout.begin_split_drag(
                        SplitDrag {
                            split_id: start.id.to_string(),
                            handle_index: index,
                            start_cursor: start_cursor.as_f32(),
                            start_sizes: sizes.clone(),
                        },
                        zone,
                        start.axis,
                        start.minimums.clone(),
                        cx,
                    );
                });
                cx.stop_propagation();
            })
            .on_key_down(move |event, _, cx| {
                if event.keystroke.key == "escape" && layout.read(cx).pointer_resize_active() {
                    layout.update(cx, DockLayoutSlice::cancel_pointer_resize);
                    cx.stop_propagation();
                    return;
                }
                if layout.read(cx).pointer_resize_active() {
                    return;
                }
                let step = if event.keystroke.modifiers.shift {
                    40.
                } else {
                    12.
                };
                let delta = match event.keystroke.key.as_str() {
                    "left" if horizontal => {
                        if rtl {
                            step
                        } else {
                            -step
                        }
                    }
                    "right" if horizontal => {
                        if rtl {
                            -step
                        } else {
                            step
                        }
                    }
                    "up" if !horizontal => -step,
                    "down" if !horizontal => step,
                    "home" => f32::NEG_INFINITY,
                    "end" => f32::INFINITY,
                    _ => return,
                };
                let start = self.geometry.sizes.borrow();
                let sizes = split_handle_sizes(&start, index, delta, &self.geometry.minimums);
                if sizes != *start {
                    self.state.update(cx, |state, cx| {
                        state.commit_split_sizes(&self.geometry.id, &sizes, cx);
                    });
                }
                cx.stop_propagation();
            })
    }
}
