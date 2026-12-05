//! [`compact_select`]: a small dropdown picker on a `gpui-component` [`Button`] trigger.
//!
//! The trigger (usually a [`super::MonoButton`]) gains a caret and opens a scrollable
//! [`PopupMenu`](gpui_kit::component::menu::PopupMenu) of checkable rows whose long labels
//! truncate. Picking a row calls `on_select` with its value; an empty option list disables
//! the trigger.

use super::overlay_layer::OverlayLayerRegistry;
use crate::theme::MonoTheme;
use crate::theme::metrics;
use gpui_kit::base::{
    Disableable as _, LayoutDirection, LogicalStyledExt as _, TestSupportExt, TestTextExt,
};
use gpui_kit::component::button::Button;
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::prelude::*;
use gpui_kit::{Anchor, App, IntoElement, ParentElement, SharedString, Styled, Toggled, div, px};
use std::rc::Rc;

/// Picker menus stay within a 240 px square; rows inside truncate at 208 px.
const PICKER_MENU_MAX: gpui_kit::Pixels = px(240.);
const PICKER_ROW_MAX_W: gpui_kit::Pixels = px(208.);

/// Options are `(element id, label, value, checked)`.
pub fn compact_select<T: Copy + 'static>(
    trigger: Button,
    options: Vec<(String, String, T, bool)>,
    theme: MonoTheme,
    on_select: impl Fn(T, &mut App) + 'static,
) -> impl IntoElement {
    compact_select_with_anchor(trigger, Anchor::TopLeft, options, theme, on_select)
}

/// Like [`compact_select`], anchored to the logical end edge (`TopRight` in LTR, `TopLeft` in
/// RTL) so dropdowns inside right-aligned popovers open inward and stay inside the viewport.
pub fn compact_select_end<T: Copy + 'static>(
    trigger: Button,
    options: Vec<(String, String, T, bool)>,
    theme: MonoTheme,
    cx: &App,
    on_select: impl Fn(T, &mut App) + 'static,
) -> impl IntoElement {
    let anchor = if LayoutDirection::global(cx).is_rtl() {
        Anchor::TopLeft
    } else {
        Anchor::TopRight
    };
    compact_select_with_anchor(trigger, anchor, options, theme, on_select)
}

fn compact_select_with_anchor<T: Copy + 'static>(
    mut trigger: Button,
    anchor: Anchor,
    options: Vec<(String, String, T, bool)>,
    theme: MonoTheme,
    on_select: impl Fn(T, &mut App) + 'static,
) -> impl IntoElement {
    let on_select = Rc::new(on_select);
    let menu_id = trigger
        .interactivity()
        .element_id
        .clone()
        .unwrap_or_else(|| 0.into());
    trigger
        .dropdown_caret(true)
        .disabled(options.is_empty())
        .dropdown_menu_with_anchor(anchor, move |menu, window, cx| {
            super::dismiss_popup_menu_on_modal(window, cx);
            options.iter().cloned().fold(
                menu.max_w(PICKER_MENU_MAX)
                    .max_h(PICKER_MENU_MAX)
                    .scrollable(true),
                |menu, (id, label, value, selected)| {
                    let on_select = on_select.clone();
                    // Keep an explicit inner max width so `PopupMenu::ElementItem`'s
                    // `h_flex()` still truncates 150-char playlist names cleanly.
                    menu.item(
                        PopupMenuItem::element(move |_, cx| {
                            div()
                                .id(SharedString::from(id.clone()))
                                .test_support()
                                .aria_label(SharedString::from(label.clone()))
                                .aria_toggled(Toggled::from(selected))
                                .cursor_pointer()
                                .min_w(px(0.))
                                .max_w(PICKER_ROW_MAX_W)
                                .min_h(metrics::CONTROL_H_SM)
                                .py(metrics::SPACE_2)
                                .flex_row_dir(cx)
                                .items_center()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .text_size(metrics::FONT_SIZE_SM)
                                .text_color(theme.fg)
                                .child(label.clone().test_text(label.clone()))
                        })
                        .checked(selected)
                        .on_click(move |_, _, cx| on_select(value, cx)),
                    )
                },
            )
        })
        .on_open_change(move |&open, window, cx| {
            OverlayLayerRegistry::set_dropdown_menu_open(window, menu_id.clone(), open, cx);
        })
}
