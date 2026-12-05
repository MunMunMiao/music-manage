//! Copy, cut, and paste of tracks between worklists, plus TSV export.

use super::*;

impl TrackTableView {
    pub(super) fn acted_track_ids(&self, cx: &gpui_kit::App) -> Vec<i64> {
        let selection = self.selection_slice.read(cx);
        let selected = selection.selected_track_ids().to_vec();
        if !selected.is_empty() {
            return selected;
        }
        self.focused_track_id
            .or_else(|| selection.active_track_id())
            .into_iter()
            .collect()
    }

    pub(super) fn copy_tracks(&mut self, cx: &mut Context<Self>) {
        let Some(worklist_id) = self.state.read(cx).active_worklist_id() else {
            return;
        };
        let ids = self.acted_track_ids(cx);
        if ids.is_empty() {
            return;
        }
        self.state.update(cx, |state, cx| {
            state.copy_tracks_to_clipboard(worklist_id, ids, cx);
        });
    }

    pub(super) fn cut_tracks(&mut self, cx: &mut Context<Self>) {
        let Some(worklist_id) = self.state.read(cx).active_worklist_id() else {
            return;
        };
        let ids = self.acted_track_ids(cx);
        if ids.is_empty() {
            return;
        }
        self.state.update(cx, |state, cx| {
            state.cut_tracks_to_clipboard(worklist_id, ids, cx);
        });
    }

    /// Table paste: the anchor is found in the displayed rows, which are sent as the view
    /// order so a sorted or filtered table pastes where the user sees it.
    pub(super) fn paste_tracks(&mut self, insert_after: Option<i64>, cx: &mut Context<Self>) {
        let Some(worklist_id) = self.state.read(cx).active_worklist_id() else {
            return;
        };
        let view_order = self.row_ids(cx).to_vec();
        self.state.update(cx, |state, cx| {
            state.paste_clipboard(worklist_id, insert_after, Some(view_order), cx);
        });
    }

    pub(super) fn tsv_for(&self, ids: &[i64], columns: &[ColumnId], cx: &gpui_kit::App) -> String {
        let snapshot = self.state.read(cx);
        let locale = snapshot.locale();
        let mut wanted = crate::state::i64_set_with_capacity(ids.len());
        wanted.extend(ids.iter().copied());
        snapshot
            .tracks_page()
            .rows
            .iter()
            .filter(|row| wanted.contains(&row.id))
            .map(|row| {
                columns
                    .iter()
                    .map(|column| cell_text(row, *column, locale).replace(['\t', '\n'], " "))
                    .collect::<Vec<_>>()
                    .join("\t")
            })
            .collect::<Vec<_>>()
            .join("\n")
    }
}
