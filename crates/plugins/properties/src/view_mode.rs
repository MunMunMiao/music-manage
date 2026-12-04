//! Text-only fields shared by single and batch properties.

use gpui_kit::base::{LogicalStyledExt, TestSupportExt};
use gpui_kit::prelude::*;
use gpui_kit::{App, Div, SharedString, div, px};
use mm_plugin_api::pane::{empty_mark, observed_text};
use mm_ui_kit::theme::{MonoTheme, metrics};

pub(crate) fn field(id: String, label: String, value: String, theme: MonoTheme, cx: &App) -> Div {
    let value = if value.is_empty() {
        empty_mark().into()
    } else {
        value
    };
    div()
        .flex()
        .flex_col()
        .min_w(px(0.))
        .gap_1()
        .text_start(cx)
        .child(
            div()
                .text_size(metrics::FONT_SIZE_2XS)
                .text_color(theme.fg_3)
                .child(observed_text(label)),
        )
        .child(
            div()
                .id(SharedString::from(id))
                .test_support()
                .min_w_0()
                .child(observed_text(value)),
        )
}
