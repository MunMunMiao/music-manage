//! Track clipboard, transactional paste, checked worklist reorders, and per-worklist
//! playlist order undo/redo.

use super::*;
use mm_core::{PasteMode, PasteTracksParams, ReorderWorklistParams, WorklistReorder};

/// What a checked worklist reorder does with the order history once it lands.
pub(crate) enum OrderCommit {
    /// A user edit: the order it replaced becomes an undo step and redo is cleared. `toast`
    /// is an i18n key announced on success.
    Edit { toast: Option<&'static str> },
    /// Undo of `snapshot` (popped from the undo stack): the order it replaced goes to redo on
    /// success, and `snapshot` returns to the undo stack on failure.
    Undo { snapshot: Vec<i64> },
    /// Redo of `snapshot`, symmetric to [`OrderCommit::Undo`].
    Redo { snapshot: Vec<i64> },
}

const PLAYLIST_HISTORY_LIMIT: usize = 50;

impl WorkbenchState {
    pub fn track_clipboard(&self) -> Option<&TrackClipboard> {
        self.track_clipboard.as_ref()
    }

    pub fn set_track_clipboard(
        &mut self,
        clipboard: Option<TrackClipboard>,
        cx: &mut Context<Self>,
    ) {
        if self.track_clipboard == clipboard {
            return;
        }
        self.track_clipboard = clipboard;
        cx.notify();
    }

    pub fn copy_tracks_to_clipboard(
        &mut self,
        worklist_id: i64,
        track_ids: Vec<i64>,
        cx: &mut Context<Self>,
    ) {
        self.set_track_clipboard(
            Some(TrackClipboard {
                mode: TrackClipboardMode::Copy,
                source_worklist_id: worklist_id,
                track_ids,
            }),
            cx,
        );
    }

    pub fn cut_tracks_to_clipboard(
        &mut self,
        worklist_id: i64,
        track_ids: Vec<i64>,
        cx: &mut Context<Self>,
    ) {
        self.set_track_clipboard(
            Some(TrackClipboard {
                mode: TrackClipboardMode::Cut,
                source_worklist_id: worklist_id,
                track_ids,
            }),
            cx,
        );
    }

    /// Tab paste: the anchor is looked up in the target's manual order.
    pub fn paste_tracks_from_clipboard(
        &mut self,
        target_worklist_id: i64,
        insert_after_track_id: Option<i64>,
        cx: &mut Context<Self>,
    ) {
        self.paste_clipboard(target_worklist_id, insert_after_track_id, None, cx);
    }

    /// Pastes the clipboard into `target_worklist_id` in one transaction off the GPUI thread.
    ///
    /// `view_order` is the table's displayed rows for a table paste (the anchor is found there
    /// and a view sorted by another column becomes the manual order); `None` is a tab paste.
    /// A table paste that moved the new members away from the end records an undo step that
    /// returns them to the end while keeping them.
    pub(crate) fn paste_clipboard(
        &mut self,
        target_worklist_id: i64,
        insert_after_track_id: Option<i64>,
        view_order: Option<Vec<i64>>,
        cx: &mut Context<Self>,
    ) {
        let Some(clipboard) = self.track_clipboard.clone() else {
            return;
        };
        if clipboard.track_ids.is_empty() {
            return;
        }
        let cut_across = clipboard.mode == TrackClipboardMode::Cut
            && clipboard.source_worklist_id != target_worklist_id;
        let table = view_order.is_some();
        let mut seen = i64_set_with_capacity(clipboard.track_ids.len());
        let pasted = clipboard
            .track_ids
            .iter()
            .filter(|id| seen.insert(**id))
            .count();
        let params = PasteTracksParams {
            target_worklist_id,
            source_worklist_id: clipboard.source_worklist_id,
            mode: match clipboard.mode {
                TrackClipboardMode::Copy => PasteMode::Copy,
                TrackClipboardMode::Cut => PasteMode::Cut,
            },
            track_ids: clipboard.track_ids.clone(),
            insert_after_track_id,
            view_order,
        };
        self.spawn_library_write(
            move |app| app.paste_worklist_tracks_blocking(&params),
            move |state, result, cx| {
                let result = match result {
                    Ok(result) => result,
                    Err(error) => {
                        state.push_toast(error.to_string(), ToastTone::Err, cx);
                        return false;
                    }
                };
                let inserted = !result.inserted_track_ids.is_empty();
                let mut query_changed = false;
                if table && inserted {
                    let switch_sort = !crate::library::manual_order(&state.query)
                        && state.active_worklist_id() == Some(target_worklist_id);
                    let mut appended = result.previous_order;
                    appended.extend_from_slice(&result.inserted_track_ids);
                    if result.order != appended || switch_sort {
                        state.push_playlist_history(target_worklist_id, appended, cx);
                    }
                    if switch_sort {
                        state.query = crate::library::worklist_position_query(&state.query);
                        query_changed = true;
                    }
                }
                if cut_across && state.track_clipboard.as_ref() == Some(&clipboard) {
                    state.set_track_clipboard(None, cx);
                }
                if inserted || cut_across {
                    state.push_toast(
                        state.t_args("library.table.pasted", &[("count", &pasted.to_string())]),
                        ToastTone::Ok,
                        cx,
                    );
                }
                query_changed
            },
            cx,
        );
    }

    /// Applies a checked reorder of `worklist_id` off the GPUI thread and records history.
    ///
    /// One reorder per worklist runs at a time; a request that arrives while one is running is
    /// dropped (an undo/redo snapshot it popped goes back on its stack) so each starts from the
    /// order the previous one wrote. Returns whether the reorder started.
    pub(crate) fn commit_worklist_order(
        &mut self,
        worklist_id: i64,
        reorder: WorklistReorder,
        commit: OrderCommit,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.order_commits_in_flight.insert(worklist_id) {
            self.return_snapshot(worklist_id, commit, cx);
            return false;
        }
        let params = ReorderWorklistParams {
            worklist_id,
            reorder,
        };
        self.spawn_library_write(
            move |app| app.reorder_worklist_blocking(&params),
            move |state, result, cx| {
                state.order_commits_in_flight.remove(&worklist_id);
                let result = match result {
                    Ok(result) => result,
                    Err(error) => {
                        state.return_snapshot(worklist_id, commit, cx);
                        state.push_toast(error.to_string(), ToastTone::Err, cx);
                        return false;
                    }
                };
                let bucket = state.playlist_history.entry(worklist_id).or_default();
                let toast = match commit {
                    OrderCommit::Edit { toast } => {
                        bucket.past.push(result.previous_order);
                        trim_history(&mut bucket.past);
                        bucket.future.clear();
                        toast
                    }
                    OrderCommit::Undo { .. } => {
                        bucket.future.push(result.previous_order);
                        trim_history(&mut bucket.future);
                        Some("library.table.undoneOrder")
                    }
                    OrderCommit::Redo { .. } => {
                        bucket.past.push(result.previous_order);
                        trim_history(&mut bucket.past);
                        Some("library.table.redoneOrder")
                    }
                };
                let switch_sort = !crate::library::manual_order(&state.query)
                    && state.active_worklist_id() == Some(worklist_id);
                if switch_sort {
                    state.query = crate::library::worklist_position_query(&state.query);
                }
                if let Some(key) = toast {
                    state.push_toast(state.t(key), ToastTone::Info, cx);
                }
                cx.notify();
                switch_sort
            },
            cx,
        );
        true
    }

    fn return_snapshot(&mut self, worklist_id: i64, commit: OrderCommit, cx: &mut Context<Self>) {
        let bucket = self.playlist_history.entry(worklist_id).or_default();
        match commit {
            OrderCommit::Edit { .. } => return,
            OrderCommit::Undo { snapshot } => bucket.past.push(snapshot),
            OrderCommit::Redo { snapshot } => bucket.future.push(snapshot),
        }
        cx.notify();
    }

    /// Restores the newest undo snapshot of `worklist_id` (`Restore`), moving the order it
    /// replaced onto the redo stack. Returns whether a restore started.
    pub(crate) fn undo_worklist_order(&mut self, worklist_id: i64, cx: &mut Context<Self>) -> bool {
        if self.order_commits_in_flight.contains(&worklist_id) {
            return false;
        }
        let Some(snapshot) = self
            .playlist_history
            .get_mut(&worklist_id)
            .and_then(|bucket| bucket.past.pop())
        else {
            return false;
        };
        let reorder = WorklistReorder::Restore {
            snapshot: snapshot.clone(),
        };
        self.commit_worklist_order(worklist_id, reorder, OrderCommit::Undo { snapshot }, cx)
    }

    /// Re-applies the newest redo snapshot of `worklist_id`, moving the order it replaced onto
    /// the undo stack. Returns whether a restore started.
    pub(crate) fn redo_worklist_order(&mut self, worklist_id: i64, cx: &mut Context<Self>) -> bool {
        if self.order_commits_in_flight.contains(&worklist_id) {
            return false;
        }
        let Some(snapshot) = self
            .playlist_history
            .get_mut(&worklist_id)
            .and_then(|bucket| bucket.future.pop())
        else {
            return false;
        };
        let reorder = WorklistReorder::Restore {
            snapshot: snapshot.clone(),
        };
        self.commit_worklist_order(worklist_id, reorder, OrderCommit::Redo { snapshot }, cx)
    }

    /// Whether a reorder of `worklist_id` is still being written.
    pub fn worklist_order_commit_in_flight(&self, worklist_id: i64) -> bool {
        self.order_commits_in_flight.contains(&worklist_id)
    }

    pub fn push_playlist_history(
        &mut self,
        worklist_id: i64,
        order: Vec<i64>,
        cx: &mut Context<Self>,
    ) {
        let bucket = self.playlist_history.entry(worklist_id).or_default();
        bucket.past.push(order);
        trim_history(&mut bucket.past);
        bucket.future.clear();
        cx.notify();
    }

    pub fn pop_undo_playlist_order(
        &mut self,
        worklist_id: i64,
        current: Vec<i64>,
        cx: &mut Context<Self>,
    ) -> Option<Vec<i64>> {
        let previous = self.playlist_history.get_mut(&worklist_id)?.past.pop()?;
        let bucket = self.playlist_history.entry(worklist_id).or_default();
        bucket.future.push(current);
        trim_history(&mut bucket.future);
        cx.notify();
        Some(previous)
    }

    pub fn pop_redo_playlist_order(
        &mut self,
        worklist_id: i64,
        current: Vec<i64>,
        cx: &mut Context<Self>,
    ) -> Option<Vec<i64>> {
        let next = self.playlist_history.get_mut(&worklist_id)?.future.pop()?;
        let bucket = self.playlist_history.entry(worklist_id).or_default();
        bucket.past.push(current);
        trim_history(&mut bucket.past);
        cx.notify();
        Some(next)
    }

    pub fn can_undo_playlist_order(&self, worklist_id: i64) -> bool {
        self.playlist_history
            .get(&worklist_id)
            .is_some_and(|bucket| !bucket.past.is_empty())
    }

    pub fn can_redo_playlist_order(&self, worklist_id: i64) -> bool {
        self.playlist_history
            .get(&worklist_id)
            .is_some_and(|bucket| !bucket.future.is_empty())
    }
}

fn trim_history(entries: &mut Vec<Vec<i64>>) {
    if entries.len() > PLAYLIST_HISTORY_LIMIT {
        let overflow = entries.len() - PLAYLIST_HISTORY_LIMIT;
        entries.drain(0..overflow);
    }
}
