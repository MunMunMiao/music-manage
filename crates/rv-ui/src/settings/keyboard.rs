use super::*;

pub(super) fn handle_key(
    view: &mut SettingsDialogView,
    event: &gpui_kit::KeyDownEvent,
    window: &mut Window,
    cx: &mut Context<SettingsDialogView>,
) {
    // Input's Escape action runs first, including cancellation of marked text.
    if event.keystroke.key == "escape" && view.focused_input(window, cx).is_none() {
        handle_escape(view, window, cx);
    }
    // Up/Down/Home/End on the sidebar tabs belong to `NavTabs`.
}

pub(super) fn handle_escape(
    view: &mut SettingsDialogView,
    window: &mut Window,
    cx: &mut Context<SettingsDialogView>,
) {
    if !view.search_query.is_empty() {
        view.clear_search(window, cx);
        view.search.read(cx).focus_handle(cx).focus(window, cx);
    } else if let Some((_, focus)) = view.armed_root.take() {
        focus.focus(window, cx);
        cx.notify();
    } else if !view
        .active_plugin_controls()
        .cloned()
        .is_some_and(|controls| {
            controls.update(cx, |controls, cx| controls.cancel_confirmation(window, cx))
        })
    {
        view.state.update(cx, |state, cx| state.close_settings(cx));
    }
    cx.stop_propagation();
}

pub(super) fn handle_search_key(
    view: &mut SettingsDialogView,
    key: &str,
    window: &mut Window,
    cx: &mut Context<SettingsDialogView>,
) {
    if view.search_query.is_empty() || !view.search.read(cx).focus_handle(cx).is_focused(window) {
        return;
    }
    if view.search.update(cx, |input, cx| {
        input.marked_text_range(window, cx).is_some()
    }) {
        cx.stop_propagation();
        return;
    }
    let hits = view.search_hits(cx, &view.search_query);
    if !hits.is_empty() {
        let current = view.search_cursor.min(hits.len() - 1);
        if key == "enter" {
            view.activate_entry(hits[current].clone(), window, cx);
        } else {
            let delta = if key == "up" { -1 } else { 1 };
            view.search_cursor =
                (current as isize + delta).rem_euclid(hits.len() as isize) as usize;
            view.search_scroll.scroll_to_item(view.search_cursor + 1);
        }
    }
    cx.stop_propagation();
    cx.notify();
}
