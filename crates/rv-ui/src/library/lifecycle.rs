//! Table construction, menu open/close/focus state, and locate-request handling.

use super::*;

impl TrackTableView {
    pub fn new(
        state: Entity<WorkbenchState>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        // Keep Space on the focused button instead of the Workbench playback shortcut.
        cx.bind_keys([gpui_kit::KeyBinding::new(
            "space",
            gpui_kit::NoAction,
            Some("TrackPlayButton"),
        )]);
        let column_order = state.read(cx).visible_columns().to_vec();
        let focused_worklist = state.read(cx).active_worklist_id();
        let selection_slice = state.read(cx).selection_slice().clone();
        let cover_tick = state.read(cx).cover_tick().clone();
        cx.observe(&cover_tick, |_, _, cx| cx.notify()).detach();
        let selection_watch = cx.observe(&selection_slice, |_, _, cx| cx.notify());
        cx.observe(&state, |table, state, cx| {
            if state.read(cx).dialog_open() {
                table.close_menus(cx);
            }
            table.remember_locate_request(cx);
        })
        .detach();
        let weak = cx.entity().downgrade();
        let redo_keystrokes = cx.intercept_keystrokes(move |event, window, cx| {
            let key = &event.keystroke;
            let mods = key.modifiers;
            if (mods.platform || mods.control)
                && mods.shift
                && !mods.alt
                && key.key.eq_ignore_ascii_case("z")
            {
                let _ = weak.update(cx, |table, cx| {
                    let state = table.state.read(cx);
                    if table.focus.contains_focused(window, cx)
                        && state.last_edit_batch_id().is_none()
                        && !state.modal_open()
                        && !state.text_editing()
                        && !table
                            .editor
                            .as_ref()
                            .is_some_and(|editor| editor.has_focus(window, cx))
                        && state
                            .active_worklist_id()
                            .is_some_and(|id| state.can_redo_playlist_order(id))
                    {
                        window.prevent_default();
                        cx.stop_propagation();
                        table.redo_order(cx);
                    }
                });
            }
        });
        Self {
            state,
            selection_slice,
            focus: cx.focus_handle(),
            row_focus: cx.focus_handle(),
            header_focus: cx.focus_handle(),
            picker_focus: cx.focus_handle(),
            focused_header: column_order.first().copied(),
            header_widths: Arc::from([]),
            header_index_width: 0.,
            cached_resolved_widths: CachedResolvedWidths::default(),
            scroll_handle: UniformListScrollHandle::new(),
            h_scroll: ScrollHandle::new(),
            rtl_scroll: None,
            column_order,
            header_menu: None,
            row_menu: None,
            canvas_menu: None,
            submenu: None,
            menu_focus: cx.focus_handle(),
            submenu_focus: cx.focus_handle(),
            menu_origin: None,
            menu_cursor: 0,
            submenu_cursor: 0,
            menu_scroll: ScrollHandle::new(),
            submenu_scroll: ScrollHandle::new(),
            resize: None,
            column_drag: None,
            drop_slot: None,
            drag_pointer: None,
            drag_ids: Arc::from([]),
            drag_block: None,
            drag_frame_pending: false,
            focused_track_id: None,
            focused_worklist,
            memberships: SubmenuMemberships::Idle,
            #[cfg(test)]
            membership_queries_for_test: 0,
            selection_anchor: None,
            focused_column: None,
            editor: None,
            located_track_id: None,
            locate_pulse_generation: 0,
            last_locate_revision: 0,
            pending_locates: HashMap::new(),
            cached_selection_order_key: (u64::MAX, u64::MAX),
            cached_selection_order: Arc::from([]),
            row_cache: Rc::new(RefCell::new(RowDisplayCache::default())),
            _selection_watch: selection_watch,
            _redo_keystrokes: redo_keystrokes,
            type_find: String::new(),
            type_find_at: None,
            type_find_keys: None,
            #[cfg(test)]
            tracks_error_override: None,
            #[cfg(test)]
            tracks_loading_override: false,
            #[cfg(test)]
            render_count_for_test: 0,
        }
    }

    pub(super) fn close_menus(&mut self, cx: &mut Context<Self>) {
        self.memberships = SubmenuMemberships::Idle;
        if self.header_menu.is_none() && self.row_menu.is_none() && self.canvas_menu.is_none() {
            self.submenu = None;
            return;
        }
        self.header_menu = None;
        self.row_menu = None;
        self.canvas_menu = None;
        self.submenu = None;
        cx.notify();
    }

    pub(super) fn open_header_menu(
        &mut self,
        column: ColumnId,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.header_menu = Some(HeaderMenuState { column, position });
        self.row_menu = None;
        self.canvas_menu = None;
        self.submenu = None;
        self.focus_menu(window, cx);
        cx.notify();
    }

    pub(super) fn open_row_menu(
        &mut self,
        track_id: i64,
        column: Option<ColumnId>,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let paste_anchor = self.current_track_id(cx);
        if !self
            .selection_slice
            .read(cx)
            .selected_track_id_set()
            .contains(&track_id)
        {
            self.select_row(track_id, TrackSelectMode::Replace, cx);
        }
        self.row_menu = Some(RowMenuState {
            track_id,
            column,
            position,
            paste_anchor,
        });
        self.header_menu = None;
        self.canvas_menu = None;
        self.submenu = None;
        self.focus_menu(window, cx);
        cx.notify();
    }

    pub(super) fn open_canvas(
        &mut self,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.canvas_menu = Some(position);
        self.row_menu = None;
        self.header_menu = None;
        self.submenu = None;
        self.focus_menu(window, cx);
        cx.notify();
    }

    fn focus_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.menu_focus.is_focused(window) && !self.submenu_focus.is_focused(window) {
            self.menu_origin = window.focused(cx);
        }
        self.menu_cursor = 0;
        self.submenu_cursor = 0;
        self.menu_scroll.set_offset(gpui_kit::point(px(0.), px(0.)));
        self.menu_focus.focus(window, cx);
    }

    pub(super) fn restore_menu_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.header_menu.is_none()
            && self.row_menu.is_none()
            && self.canvas_menu.is_none()
            && let Some(focus) = self.menu_origin.take()
        {
            focus.focus(window, cx);
        }
    }

    pub(super) fn remember_locate_request(&mut self, cx: &mut Context<Self>) {
        let revision = self.state.read(cx).pending_locate_revision();
        if revision == self.last_locate_revision {
            return;
        }
        self.last_locate_revision = revision;
        let Some(track_id) = self
            .state
            .update(cx, |state, _| state.take_pending_locate_track_id())
        else {
            return;
        };
        let state = self.state.read(cx);
        let active = state.active_worklist_id();
        if state.tracks_error().is_none() && state.track_index_by_id(track_id).is_some() {
            self.note_pending_locate(active, active, track_id, cx);
            return;
        }
        // The row is not on this page: look up its worklists off the GPUI thread (this runs
        // from render) and remember the locate once they are known.
        let app = Arc::clone(state.app());
        // Resolve against the worklists as they were when the locate arrived; a render can
        // switch `focused_worklist` before the lookup lands.
        let focused = self.focused_worklist;
        let lookup = cx.background_spawn(async move {
            app.track_worklists(&rv_core::TrackWorklistsParams { track_id })
                .map(|result| result.worklist_ids)
        });
        cx.spawn(async move |this, cx| {
            let worklists = lookup.await;
            let _ = this.update(cx, |table, cx| {
                if table.last_locate_revision != revision {
                    return;
                }
                let worklist_id = match worklists {
                    Ok(worklists) => active
                        .filter(|id| worklists.contains(id))
                        .or_else(|| focused.filter(|id| worklists.contains(id)))
                        .or(match worklists.as_slice() {
                            [worklist] => Some(*worklist),
                            _ => None,
                        }),
                    Err(_) => active,
                };
                table.note_pending_locate(worklist_id, active, track_id, cx);
            });
        })
        .detach();
    }

    fn note_pending_locate(
        &mut self,
        worklist_id: Option<i64>,
        active: Option<i64>,
        track_id: i64,
        cx: &mut Context<Self>,
    ) {
        if worklist_id.is_some() || active.is_none() {
            self.pending_locates.insert(worklist_id, track_id);
            cx.notify();
        }
    }

    pub(super) fn consume_locate(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let state = self.state.read(cx);
        if state.tracks_error().is_some() || state.tracks_loading() {
            return;
        }
        #[cfg(test)]
        if self.tracks_error_override.is_some() || self.tracks_loading_override {
            return;
        }
        let worklist_id = state.active_worklist_id();
        let Some(&track_id) = self.pending_locates.get(&worklist_id) else {
            return;
        };
        let Some(index) = state.track_index_by_id(track_id) else {
            return;
        };
        if self.finish_editor_for_locate(window, cx) {
            return;
        }
        self.pending_locates.remove(&worklist_id);
        self.close_menus(cx);
        self.scroll_handle
            .scroll_to_item_strict(index, ScrollStrategy::Center);
        self.select_row(track_id, TrackSelectMode::Replace, cx);
        self.located_track_id = Some(track_id);
        cx.defer_in(window, |this, window, cx| this.row_focus.focus(window, cx));
        self.locate_pulse_generation = self.locate_pulse_generation.wrapping_add(1);
        let generation = self.locate_pulse_generation;
        cx.spawn(async move |this, async_cx| {
            async_cx
                .background_executor()
                .timer(Duration::from_millis(1500))
                .await;
            let _ = this.update(async_cx, |view, cx| {
                if view.locate_pulse_generation == generation {
                    view.located_track_id = None;
                    cx.notify();
                }
            });
        })
        .detach();
    }
}
