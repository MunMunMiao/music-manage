//! Table and header keyboard handling, type-to-find, and keyboard-driven row actions.

use super::*;
use mm_ui_kit::theme::metrics;

impl TrackTableView {
    pub(super) fn handle_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = event.keystroke.key.as_str();
        let mods = event.keystroke.modifiers;
        if self
            .editor
            .as_ref()
            .is_some_and(|editor| editor.has_focus(window, cx))
        {
            return;
        }
        if key == "escape" {
            let cleared_edit = self.editor.take().is_some();
            let cleared_drop = self.drop_slot.take().is_some();
            let cleared_resize = self.resize.take().is_some();
            self.close_menus(cx);
            if cleared_drop || cleared_resize || cleared_edit {
                cx.notify();
            }
            cx.stop_propagation();
            return;
        }
        if self.state.read(cx).text_editing() {
            return;
        }
        if is_context_key(event) {
            if let Some(id) = self
                .current_track_id(cx)
                .or_else(|| self.state.read(cx).track_row_ids().first().copied())
            {
                let bounds = self.scroll_handle.0.borrow().base_handle.bounds();
                let index = self
                    .state
                    .read(cx)
                    .track_index_by_id(id)
                    .unwrap_or_default();
                let y = bounds.top()
                    + self.scroll_handle.0.borrow().base_handle.offset().y
                    + px((index + 1) as f32 * TRACK_ROW_HEIGHT as f32);
                let x = if self.state.read(cx).is_rtl() {
                    self.h_scroll.bounds().right() - metrics::SPACE_12
                } else {
                    self.h_scroll.bounds().left() + metrics::SPACE_12
                };
                self.open_row_menu(
                    id,
                    self.focused_column,
                    gpui_kit::point(x, y.clamp(bounds.top(), bounds.bottom())),
                    window,
                    cx,
                );
            } else {
                self.open_canvas(
                    self.h_scroll.bounds().origin
                        + gpui_kit::point(metrics::SPACE_12, px(TRACK_HEADER_HEIGHT as f32)),
                    window,
                    cx,
                );
            }
            cx.stop_propagation();
            return;
        }
        let command = mods.platform || mods.control;
        if command && !mods.shift && !mods.alt && key == "a" {
            let ids = self.row_ids(cx).to_vec();
            self.focused_track_id = ids.first().copied();
            self.selection_anchor = self.focused_track_id;
            self.state
                .update(cx, |state, cx| state.select_tracks(ids, cx));
            cx.stop_propagation();
            return;
        }
        if command && !mods.shift && !mods.alt && key == "c" {
            self.copy_tracks(cx);
            cx.stop_propagation();
            return;
        }
        if command && !mods.shift && !mods.alt && key == "x" {
            self.cut_tracks(cx);
            cx.stop_propagation();
            return;
        }
        if command && !mods.shift && !mods.alt && key == "v" {
            let insert_after = self.current_track_id(cx);
            self.paste_tracks(insert_after, cx);
            cx.stop_propagation();
            return;
        }
        if command && !mods.shift && !mods.alt && key == "i" {
            let focused = self
                .focused_track_id
                .filter(|id| self.state.read(cx).track_index_by_id(*id).is_some());
            let track_ids = self.effective_track_ids(focused, cx);
            self.state.update(cx, |state, cx| {
                let invocation = mm_plugin_api::Invocation {
                    track_ids,
                    worklist_id: state.active_worklist_id(),
                    arg: None,
                };
                state.run_plugin_command("properties", "view", invocation, None, cx);
            });
            cx.stop_propagation();
            return;
        }
        if command && !mods.alt && (key == "up" || key == "down") {
            self.move_focus(if key == "up" { -1 } else { 1 }, mods.shift, cx);
            self.row_focus.focus(window, cx);
            cx.stop_propagation();
            return;
        }
        if command && !mods.shift && !mods.alt && key == "space" {
            let target_id = {
                let state = self.state.read(cx);
                let selection = self.selection_slice.read(cx);
                self.focused_track_id
                    .filter(|id| state.track_index_by_id(*id).is_some())
                    .or_else(|| selection.active_track_id())
                    .filter(|id| state.track_index_by_id(*id).is_some())
                    .or_else(|| state.track_row_ids().first().copied())
            };
            if let Some(target_id) = target_id {
                self.select_row(target_id, TrackSelectMode::Toggle, cx);
                self.row_focus.focus(window, cx);
            }
            cx.stop_propagation();
            return;
        }
        if command && key == "z" && !mods.shift {
            self.undo_order(cx);
            cx.stop_propagation();
            return;
        }
        if command && key == "y" {
            self.redo_order(cx);
            cx.stop_propagation();
            return;
        }
        if mods.alt && !command && (key == "up" || key == "down") {
            self.reorder_by(if key == "up" { -1 } else { 1 }, cx);
            cx.stop_propagation();
            return;
        }
        if !command && !mods.alt && key == "f2" {
            self.edit_focused_cell(window, cx);
            cx.stop_propagation();
            return;
        }
        if !command && matches!(key, "up" | "down" | "home" | "end" | "pageup" | "pagedown") {
            let count = self.state.read(cx).tracks_page().rows.len();
            if count > 0 {
                let viewport = self
                    .scroll_handle
                    .0
                    .borrow()
                    .base_handle
                    .bounds()
                    .size
                    .height;
                let page = ((viewport.as_f32() / TRACK_ROW_HEIGHT as f32) as usize).max(1);
                let last = count - 1;
                let next = match (self.cursor_index(cx), key) {
                    (_, "home") => 0,
                    (_, "end") => last,
                    (Some(index), "up") => index.saturating_sub(1),
                    (Some(index), "pageup") => index.saturating_sub(page),
                    (Some(index), "pagedown") => (index + page).min(last),
                    (Some(index), _) => (index + 1).min(last),
                    (None, "up" | "pageup") => last,
                    (None, _) => 0,
                };
                if !matches!(key, "up" | "down") || self.cursor_index(cx) != Some(next) {
                    self.move_cursor(next, mods.shift, cx);
                    self.row_focus.focus(window, cx);
                }
            }
            cx.stop_propagation();
            return;
        }
        if !command && !mods.alt && key == "enter" {
            self.play_active(cx);
            cx.stop_propagation();
            return;
        }
        if !command
            && !mods.alt
            && key == "space"
            && (self.row_focus.is_focused(window) || self.focus.is_focused(window))
        {
            self.toggle_playback(window, cx);
            cx.stop_propagation();
            return;
        }
        if !command && (key == "delete" || key == "backspace") {
            self.remove_selected(cx);
            cx.stop_propagation();
            return;
        }
        self.type_find(event, cx);
    }

    pub(super) fn handle_header_key(
        &mut self,
        column: Option<ColumnId>,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mods = event.keystroke.modifiers;
        let key = event.keystroke.key.as_str();
        let rtl = self.state.read(cx).is_rtl();
        if is_context_key(event) || (column.is_none() && matches!(key, "enter" | "space")) {
            self.open_header_menu_from_key(column, window, cx);
        } else if matches!(key, "enter" | "space") {
            if !mods.modified() {
                // GPUI translates unmodified Enter and Space into a click.
                cx.stop_propagation();
                return;
            }
            if let Some(column) = column {
                self.sort_by_click(column, mods, cx);
            }
        } else if matches!(key, "left" | "right" | "home" | "end") {
            let index = column.and_then(|id| self.column_order.iter().position(|col| *col == id));
            let next = match key {
                "home" => None,
                "end" => self.column_order.len().checked_sub(1),
                _ if (key == "right") != rtl => Some(index.map_or(0, |index| index + 1)),
                _ => index.and_then(|index| index.checked_sub(1)),
            };
            if let Some(index) = next {
                if let Some(column) = self.column_order.get(index).copied() {
                    self.focused_header = Some(column);
                    let (left, width) = self.header_column_position(column, rtl);
                    let mut offset = self.h_scroll.offset();
                    let viewport = self.h_scroll.bounds().size.width.as_f32();
                    offset.x = px(offset
                        .x
                        .as_f32()
                        .min(-left + (viewport - width).max(0.))
                        .max(-left));
                    self.h_scroll.set_offset(offset);
                    self.header_focus.focus(window, cx);
                    cx.notify();
                }
            } else {
                self.h_scroll.set_offset(gpui_kit::point(
                    if rtl {
                        -self.h_scroll.max_offset().x
                    } else {
                        px(0.)
                    },
                    px(0.),
                ));
                self.picker_focus.focus(window, cx);
                cx.notify();
            }
        } else if key == "down" && !mods.shift && !mods.alt {
            self.row_focus.focus(window, cx);
        } else {
            return;
        }
        cx.stop_propagation();
    }

    pub(super) fn open_header_menu_from_key(
        &mut self,
        column: Option<ColumnId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let rtl = self.state.read(cx).is_rtl();
        let bounds = self.h_scroll.bounds();
        let x = column
            .map(|column| self.header_column_position(column, rtl).0)
            .unwrap_or(if rtl {
                bounds.size.width.as_f32() - self.header_index_width
            } else {
                0.
            });
        let x =
            (bounds.left() + px(x) + self.h_scroll.offset().x).clamp(bounds.left(), bounds.right());
        let column = column
            .or_else(|| self.column_order.first().copied())
            .unwrap_or(ColumnId::Title);
        self.open_header_menu(
            column,
            gpui_kit::point(x, bounds.top() + px(TRACK_HEADER_HEIGHT as f32)),
            window,
            cx,
        );
    }

    fn header_column_position(&self, column: ColumnId, rtl: bool) -> (f32, f32) {
        let mut start = self.header_index_width;
        for &(id, width) in self.header_widths.iter() {
            if id == column {
                if rtl {
                    let total = self.header_index_width
                        + self
                            .header_widths
                            .iter()
                            .map(|(_, width)| width)
                            .sum::<f32>();
                    start = total - start - width;
                }
                return (start, width);
            }
            start += width;
        }
        (0., 0.)
    }

    fn play_active(&mut self, cx: &mut Context<Self>) {
        let id = self.current_track_id(cx).or_else(|| {
            self.state
                .read(cx)
                .tracks_page()
                .rows
                .first()
                .map(|row| row.id)
        });
        if let Some(id) = id {
            self.state
                .update(cx, |state, cx| play_or_toggle_track_by_id(state, id, cx));
        }
    }

    pub(super) fn toggle_playback(&mut self, window: &Window, cx: &mut Context<Self>) {
        let state = self.state.read(cx);
        if state.modal_open()
            || state.text_editing()
            || self
                .editor
                .as_ref()
                .is_some_and(|editor| editor.has_focus(window, cx))
        {
            return;
        }
        if state.player_snapshot().track_id.is_some() || self.cursor_index(cx).is_none() {
            self.state.update(cx, WorkbenchState::toggle_play_pause);
        } else {
            self.play_active(cx);
        }
    }

    fn remove_selected(&mut self, cx: &mut Context<Self>) {
        let Some(worklist_id) = self.state.read(cx).active_worklist_id() else {
            return;
        };
        let ids = self.acted_track_ids(cx);
        if ids.is_empty() {
            return;
        }
        self.state.update(cx, |state, cx| {
            state.remove_tracks_from_worklist(worklist_id, ids, cx);
        });
    }

    fn type_find(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let mods = event.keystroke.modifiers;
        if mods.platform || mods.control || mods.alt {
            return;
        }
        let Some(text) = event
            .keystroke
            .key_char
            .as_deref()
            .filter(|text| text.chars().count() == 1 && *text != " ")
        else {
            return;
        };
        let now = std::time::Instant::now();
        if self
            .type_find_at
            .is_none_or(|stamp| now.duration_since(stamp) > Duration::from_secs(1))
        {
            self.type_find.clear();
        }
        self.type_find.push_str(&text.to_lowercase());
        self.type_find_at = Some(now);
        let all_same = {
            let mut chars = self.type_find.chars();
            let Some(first) = chars.next() else {
                return;
            };
            self.type_find.chars().count() > 1 && chars.all(|ch| ch == first)
        };
        let focused = self.cursor_index(cx).unwrap_or(0);
        let state = self.state.read(cx);
        let revision = state.tracks_revision();
        if self
            .type_find_keys
            .as_ref()
            .is_none_or(|keys| keys.tracks_revision != revision)
        {
            self.type_find_keys = Some(TypeFindKeys::build(&state.tracks_page().rows, revision));
        }
        let lower = self
            .type_find_keys
            .as_ref()
            .map(|keys| Arc::clone(&keys.lower))
            .unwrap_or_else(|| Arc::from([]));
        if let Some(matched) = next_type_find_match(&lower, &self.type_find, focused, all_same) {
            self.move_cursor(matched, false, cx);
            cx.stop_propagation();
        }
    }
}

fn is_context_key(event: &KeyDownEvent) -> bool {
    let key = event.keystroke.key.as_str();
    matches!(key, "contextmenu" | "context-menu" | "menu")
        || (key == "f10" && event.keystroke.modifiers.shift)
}
