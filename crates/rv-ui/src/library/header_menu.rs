//! Column header menu: sort, fit, visibility, and reset.

use gpui_kit::{AnyElement, Context, IntoElement, ParentElement, Role, SharedString, Window, div};
use rv_core::{ColumnId, SortDir, SortField};
use rv_i18n::Locale;

use super::TrackTableView;
use super::context_menu::{MenuEntry, host_context_popup, menu_frame, separator};
use rv_ui_kit::components::{MonoMenuRow, mono_menu_section_label};
use rv_ui_kit::theme::MonoTheme;

impl TrackTableView {
    pub(super) fn render_header_menu(
        &mut self,
        theme: MonoTheme,
        locale: Locale,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(menu) = self.header_menu.clone() else {
            return div().into_any_element();
        };
        let selected_count = self.selection_slice.read(cx).selected_track_ids().len();
        let snapshot = self.state.read(cx);
        let meta = rv_core::column_meta(menu.column);
        let sortable = meta.sort_field.is_some();
        let can_selection_sort = selected_count >= 2 && snapshot.active_worklist_id().is_some();
        let auto = snapshot.auto_size_columns();
        let visible = snapshot.visible_columns().to_vec();
        let last_column = visible.len() <= 1;
        let sort_asc = snapshot.t("library.columns.sortAsc");
        let sort_desc = snapshot.t("library.columns.sortDesc");
        let clear_sort = snapshot.t("library.columns.clearSort");
        let selection_asc = snapshot.t("library.columns.selectionSortAsc");
        let selection_desc = snapshot.t("library.columns.selectionSortDesc");
        let auto_fit = snapshot.t("library.columns.autoFit");
        let auto_size = snapshot.t("library.columns.autoSizeColumns");
        let default_group = snapshot.t("library.columns.defaultGroup");
        let optional_group = snapshot.t("library.columns.optionalGroup");
        let reset = snapshot.t("library.columns.resetDefaults");
        let sort_cleared = snapshot
            .query()
            .sort
            .is_none_or(|spec| spec.field == SortField::WorklistPosition)
            && snapshot
                .query()
                .then_by
                .as_ref()
                .is_none_or(|specs| specs.is_empty());

        let mut items = vec![
            sort_row(
                "col-menu-sort-asc",
                sort_asc,
                sortable,
                theme,
                menu.column,
                Some(SortDir::Asc),
            ),
            sort_row(
                "col-menu-sort-desc",
                sort_desc,
                sortable,
                theme,
                menu.column,
                Some(SortDir::Desc),
            ),
            sort_row(
                "col-menu-clear-sort",
                clear_sort,
                sortable && !sort_cleared,
                theme,
                menu.column,
                None,
            ),
            command_row(
                "col-menu-selection-sort-asc",
                selection_asc,
                can_selection_sort,
                None,
                theme,
                move |this, _window, cx| this.selection_sort(menu.column, SortDir::Asc, cx),
            ),
            command_row(
                "col-menu-selection-sort-desc",
                selection_desc,
                can_selection_sort,
                None,
                theme,
                move |this, _window, cx| this.selection_sort(menu.column, SortDir::Desc, cx),
            ),
            separator(theme),
            command_row(
                "col-menu-auto-fit",
                auto_fit,
                true,
                None,
                theme,
                move |this, window, cx| this.auto_fit_column(menu.column, window, cx),
            ),
            command_row(
                "col-menu-auto-size",
                auto_size,
                true,
                Some(auto),
                theme,
                move |this, _window, cx| {
                    let enabled = this.state.read(cx).auto_size_columns();
                    this.set_auto_size(!enabled, cx);
                },
            ),
            separator(theme),
            group_label(cx, "col-menu-default-group", default_group, theme),
        ];
        push_toggles(
            &mut items,
            &rv_core::CORE_COLUMN_IDS,
            &visible,
            last_column,
            locale,
            theme,
        );
        items.push(separator(theme));
        items.push(group_label(
            cx,
            "col-menu-optional-group",
            optional_group,
            theme,
        ));
        push_toggles(
            &mut items,
            &rv_core::OPTIONAL_COLUMN_IDS,
            &visible,
            last_column,
            locale,
            theme,
        );
        items.push(separator(theme));
        items.push(command_row(
            "col-menu-reset",
            reset,
            true,
            None,
            theme,
            |this, _window, cx| this.reset_columns(cx),
        ));
        let frame = menu_frame(
            "column-header-context-menu",
            theme,
            window,
            self,
            cx.entity(),
            items,
        );
        host_context_popup("column-header-context-menu-layer", menu.position, theme, cx)
            .child(frame)
            .into_any_element()
    }
}

fn push_toggles(
    items: &mut Vec<MenuEntry>,
    columns: &[ColumnId],
    visible: &[ColumnId],
    last_column: bool,
    locale: Locale,
    theme: MonoTheme,
) {
    for column in columns.iter().copied() {
        let shown = visible.contains(&column);
        let enabled = !(shown && last_column);
        let label = rv_i18n::column_label(locale, column).to_owned();
        let id = SharedString::from(format!("col-menu-toggle-{}", column.as_str()));
        items.push(command_row(
            id,
            label,
            enabled,
            Some(shown),
            theme,
            move |this, _window, cx| {
                this.state
                    .update(cx, |state, cx| state.toggle_column(column, cx));
            },
        ));
    }
}

fn sort_row(
    id: &'static str,
    label: String,
    enabled: bool,
    theme: MonoTheme,
    column: ColumnId,
    dir: Option<SortDir>,
) -> MenuEntry {
    command_row(id, label, enabled, None, theme, move |this, _window, cx| {
        this.apply_header_sort_command(column, dir, cx);
    })
}

fn command_row(
    id: impl Into<gpui_kit::ElementId>,
    label: impl Into<SharedString>,
    enabled: bool,
    checked: Option<bool>,
    theme: MonoTheme,
    on_press: impl Fn(&mut TrackTableView, &mut Window, &mut Context<TrackTableView>) + 'static,
) -> MenuEntry {
    let mut row = MonoMenuRow::new(id, label, theme)
        .disabled(!enabled)
        .tab_stop(false)
        .reserve_check_slot(true);
    if let Some(checked) = checked {
        row = row.role(Role::MenuItemCheckBox).checked(checked);
    }
    MenuEntry::command(row, enabled, on_press)
}

fn group_label(cx: &gpui_kit::App, id: &'static str, label: String, theme: MonoTheme) -> MenuEntry {
    MenuEntry::Decoration(mono_menu_section_label(id, label, &theme, cx).into_any_element())
}
