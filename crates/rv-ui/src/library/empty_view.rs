//! Empty, loading, and filtered-out table bodies.
use rv_ui_kit::components::MonoButton;

use super::*;
use rv_ui_kit::theme::metrics;

pub(super) fn centered_message(
    id: &'static str,
    label: String,
    theme: MonoTheme,
    cx: &App,
) -> AnyElement {
    div()
        .id(id)
        .size_full()
        .flex_row_dir(cx)
        .items_center()
        .justify_center()
        .gap_2()
        .text_size(metrics::FONT_SIZE_SM)
        .text_color(theme.fg_3)
        .aria_label(SharedString::from(label.clone()))
        .child(Spinner::new().small().color(theme.fg_3))
        .child(SharedString::from(label.clone()).test_text(label))
        .test_support()
        .into_any_element()
}

pub(super) fn empty_body(
    theme: MonoTheme,
    query: &LibraryQuery,
    state: Entity<WorkbenchState>,
    cx: &mut Context<TrackTableView>,
) -> AnyElement {
    let locale_search = search_active(query);
    let filtered = query.filters.as_ref().is_some_and(filters_active) || view_filtered(query);
    let (title, mut body) = if locale_search {
        (
            state.read(cx).t("library.empty.search.title"),
            state.read(cx).t("library.empty.search.body"),
        )
    } else if matches!(query.view, Some(LibraryView::NeedsAttention)) {
        (
            state.read(cx).t("library.empty.view.title"),
            state.read(cx).t("library.empty.view.attention"),
        )
    } else if matches!(query.view, Some(LibraryView::RecentlyAdded)) {
        (
            state.read(cx).t("library.empty.view.title"),
            state.read(cx).t("library.empty.view.recent"),
        )
    } else if filtered {
        (
            state.read(cx).t("library.empty.view.title"),
            state.read(cx).t("library.empty.view.filtered"),
        )
    } else {
        (
            state.read(cx).t("library.import.title"),
            state.read(cx).t("library.import.body"),
        )
    };
    if locale_search {
        let quoted = query.text.as_deref().unwrap_or("").trim();
        body = format!("{body} \"{quoted}\"");
    }
    let clear_search = locale_search;
    let clear_filters = query.filters.as_ref().is_some_and(filters_active);
    let offer_import = !locale_search && !filtered;
    let search_label = state.read(cx).t("library.empty.clearSearch");
    let filter_label = state.read(cx).t("library.empty.clearFilters");
    let files_label = state.read(cx).t("library.import.addFiles");
    let folder_label = state.read(cx).t("library.import.addFolder");
    let mut actions = Vec::new();
    if clear_search {
        actions.push(empty_button(
            "empty-clear-search",
            search_label,
            theme,
            state.clone(),
            |state, cx| state.set_search_text("", cx),
        ));
    }
    if clear_filters {
        actions.push(empty_button(
            "empty-clear-filters",
            filter_label,
            theme,
            state.clone(),
            |state, cx| state.clear_filters(cx),
        ));
    }
    if offer_import {
        actions.push(empty_button(
            "empty-add-files",
            files_label,
            theme,
            state.clone(),
            |state, cx| state.open_import_dialog(ImportDialogMode::Files, cx),
        ));
        actions.push(empty_button(
            "empty-add-folder",
            folder_label,
            theme,
            state.clone(),
            |state, cx| state.open_import_dialog(ImportDialogMode::Folder, cx),
        ));
    }
    div()
        .id("track-table-empty-body")
        .size_full()
        .aria_label(SharedString::from(body.clone()))
        .test_support()
        .child(
            EmptyState::new(
                "track-table-empty",
                if locale_search {
                    IconName::SearchX
                } else {
                    IconName::Music
                },
                title,
                body,
                theme,
            )
            .action(
                div()
                    .w_full()
                    .min_w(px(0.))
                    .flex_row_dir(cx)
                    .flex_wrap()
                    .justify_center()
                    .gap_2()
                    .children(actions),
            ),
        )
        .into_any_element()
}

fn empty_button(
    id: &'static str,
    label: String,
    theme: MonoTheme,
    state: Entity<WorkbenchState>,
    on_press: impl Fn(&mut WorkbenchState, &mut Context<WorkbenchState>) + 'static,
) -> AnyElement {
    MonoButton::new(id, label)
        .size(MonoButtonSize::Xs)
        .on_press(move |_window, cx| {
            state.update(cx, |state, cx| on_press(state, cx));
        })
        .build_base(&theme)
        .into_any_element()
}
