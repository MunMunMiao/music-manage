//! Drag preview card for single and multi-row track drags.

use gpui_kit::base::{LogicalStyledExt, TestSupportExt};
use gpui_kit::prelude::*;
use gpui_kit::{Context, Entity, IntoElement, ParentElement, Render, Styled, Window, div, px};
use rv_core::ColumnId;
use rv_ui_kit::theme::metrics;

use crate::cover::{TrackCover, track_cover};
use crate::state::WorkbenchState;
use rv_ui_kit::components::CoverSize;
use rv_ui_kit::theme::{MonoTheme, tabular_font_features};

use rv_ui_kit::format::format_duration;

use super::formatting::{cell_text, row_index_label};

/// Row-number column inside the drag ghost.
const INDEX_COLUMN_W: gpui_kit::Pixels = px(24.);

#[derive(Clone, Debug)]
struct GhostRow {
    index: usize,
    track_id: i64,
    title: String,
    artist: String,
    duration: String,
    cover_hash: Option<String>,
    has_cover: bool,
}

pub(super) struct RowGhost {
    rows: Vec<GhostRow>,
    total: usize,
    more: Option<String>,
    count_label: Option<String>,
    state: Entity<WorkbenchState>,
    theme: MonoTheme,
}

pub(super) fn row_ghost_model(
    state: &Entity<WorkbenchState>,
    drag_ids: &[i64],
    theme: MonoTheme,
    cx: &gpui_kit::App,
) -> RowGhost {
    let snapshot = state.read(cx);
    let locale = snapshot.locale();
    let page = snapshot.tracks_page();
    let mut rows = Vec::new();
    for id in drag_ids.iter().take(4) {
        let Some(index) = snapshot.track_index_by_id(*id) else {
            continue;
        };
        let Some(row) = page.rows.get(index) else {
            continue;
        };
        rows.push(GhostRow {
            index,
            track_id: row.id,
            title: cell_text(row, ColumnId::Title, locale),
            artist: row.artist.clone().unwrap_or_default(),
            duration: format_duration(row.duration_ms),
            cover_hash: row.cover_hash.clone(),
            has_cover: row.has_cover,
        });
    }
    let more = (drag_ids.len() > 4).then(|| {
        snapshot.t_args(
            "library.table.draggingMore",
            &[("count", &(drag_ids.len() - 4).to_string())],
        )
    });
    let count_label = (drag_ids.len() > 1).then(|| {
        snapshot.t_args(
            "library.table.draggingCount",
            &[("count", &drag_ids.len().to_string())],
        )
    });
    RowGhost {
        rows,
        total: drag_ids.len(),
        more,
        count_label,
        state: state.clone(),
        theme,
    }
}

impl Render for RowGhost {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let single = self.total <= 1;
        let row_cover = |row: &GhostRow, cx: &mut Context<Self>| {
            track_cover(
                &self.state,
                TrackCover {
                    track_id: row.track_id,
                    cover_hash: row.cover_hash.clone().map(Into::into),
                    has_cover: row.has_cover,
                    cleared: false,
                    size: CoverSize::Xs,
                    preview: false,
                    title: None,
                    subtitle: None,
                },
                cx,
            )
        };
        let mut card = div()
            .id("row-drag-overlay")
            .test_support()
            .px_2()
            .py_1()
            .flex_row_dir(cx)
            .gap_1()
            .rounded(px(self.theme.radius_md))
            .bg(self.theme.bg_elev)
            .border_1()
            .border_color(self.theme.border_strong)
            .text_size(metrics::FONT_SIZE_SM)
            .text_color(self.theme.fg)
            .shadow_md();
        if single {
            card = card.flex_row_dir(cx).items_center().gap_2();
            if let Some(row) = self.rows.first() {
                card = card
                    .child(row_cover(row, cx))
                    .child(row.title.clone())
                    .when(!row.artist.is_empty(), |card| {
                        card.child(div().text_color(self.theme.fg_3).child(row.artist.clone()))
                    });
            }
            return card;
        }
        card = card.flex_col();
        for row in &self.rows {
            card = card.child(
                div().id(row.track_id as usize).child(
                    div()
                        .id("row-drag-preview-item")
                        .test_support()
                        .flex_row_dir(cx)
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .w(INDEX_COLUMN_W)
                                .font_features(tabular_font_features())
                                .text_color(self.theme.fg_3)
                                .child(row_index_label(row.index)),
                        )
                        .child(row_cover(row, cx))
                        .child(row.title.clone())
                        .child(div().text_color(self.theme.fg_3).child(row.artist.clone()))
                        .child(
                            div()
                                .font_features(tabular_font_features())
                                .text_color(self.theme.fg_3)
                                .child(row.duration.clone()),
                        ),
                ),
            );
        }
        if let Some(count) = self.count_label.clone() {
            card = card.child(
                div()
                    .flex_row_dir(cx)
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .text_size(metrics::FONT_SIZE_2XS)
                    .children(
                        self.more
                            .clone()
                            .map(|more| div().text_color(self.theme.fg_3).child(more)),
                    )
                    .child(
                        div()
                            .id("row-drag-count")
                            .test_support()
                            .aria_label(count.clone())
                            .px_1()
                            .rounded(px(self.theme.radius_sm))
                            .bg(self.theme.bg_subtle)
                            .text_color(self.theme.fg_2)
                            .child(count),
                    ),
            );
        }
        card
    }
}
