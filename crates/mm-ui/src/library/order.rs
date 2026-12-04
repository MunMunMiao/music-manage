//! Manual worklist order: keyboard/drag/selection-sort reorders and undo/redo.
//!
//! Every write goes through `AppService::reorder_worklist` (checked against the live
//! membership inside one transaction, off the GPUI thread): table edits send the displayed
//! rows as `WorklistReorder::Visible`, undo/redo send `WorklistReorder::Restore`. The service
//! returns the order it replaced, which becomes the opposite history step, so nothing is read
//! back here.

use super::*;
use crate::state::OrderCommit;
use mm_core::WorklistReorder;

impl TrackTableView {
    pub(super) fn row_ids(&self, cx: &gpui_kit::App) -> Arc<[i64]> {
        Arc::clone(self.state.read(cx).track_row_ids())
    }

    /// Commits the table's displayed rows `visible` reordered as `next_visible`. Hidden members
    /// keep their slots; a view sorted by another column becomes the manual order. Returns
    /// whether a write started (`false` when nothing would change).
    pub(super) fn commit_visible_order(
        &mut self,
        worklist_id: i64,
        visible: &[i64],
        next_visible: Vec<i64>,
        toast: Option<&'static str>,
        cx: &mut Context<Self>,
    ) -> bool {
        if next_visible == visible && manual_order(self.state.read(cx).query()) {
            return false;
        }
        let reorder = WorklistReorder::Visible {
            visible: visible.to_vec(),
            next_visible,
        };
        self.state.update(cx, |state, cx| {
            state.commit_worklist_order(worklist_id, reorder, OrderCommit::Edit { toast }, cx)
        })
    }

    pub(super) fn reorder_by(&mut self, delta: i32, cx: &mut Context<Self>) {
        let Some(worklist_id) = self.state.read(cx).active_worklist_id() else {
            return;
        };
        let selection = self.selection_slice.read(cx);
        let mut selected = selection.selected_track_ids().to_vec();
        if selected.is_empty()
            && let Some(active) = selection.active_track_id()
        {
            selected.push(active);
        }
        if selected.is_empty() {
            return;
        }
        let visible = self.row_ids(cx);
        let next_visible = move_selection(&visible, &selected, delta);
        let toast = if delta < 0 {
            "library.table.reorderedUp"
        } else {
            "library.table.reorderedDown"
        };
        self.commit_visible_order(worklist_id, &visible, next_visible, Some(toast), cx);
    }

    pub(super) fn undo_order(&mut self, cx: &mut Context<Self>) {
        let Some(worklist_id) = self.state.read(cx).active_worklist_id() else {
            return;
        };
        self.state
            .update(cx, |state, cx| state.undo_worklist_order(worklist_id, cx));
    }

    pub(super) fn redo_order(&mut self, cx: &mut Context<Self>) {
        let Some(worklist_id) = self.state.read(cx).active_worklist_id() else {
            return;
        };
        self.state
            .update(cx, |state, cx| state.redo_worklist_order(worklist_id, cx));
    }
}
