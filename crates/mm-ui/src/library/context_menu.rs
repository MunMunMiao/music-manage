//! Right-click menus for a track row and for empty table space.

mod plugin_items;

use mm_ui_kit::theme::metrics;
use std::collections::HashMap;
use std::rc::Rc;

use super::formatting::cell_text;
use super::{MenuSubmenu, RowMenuState, SubmenuMemberships, TrackTableView};
use gpui_kit::assets::IconName;
use gpui_kit::base::{LayoutDirection, ObservedElement, Placement, TestSupportExt};
use gpui_kit::component::Icon;
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Context, Div, ElementId, IntoElement, KeyDownEvent, ParentElement, SharedString,
    Stateful, StyleRefinement, Styled, Window, div, point, px,
};
use mm_core::{MenuAction, TrackIdParams, WorklistSummary};
use mm_i18n::Locale;
use mm_ui_kit::components::{
    AnchoredPopover, ContextPopup, MonoMenuRow, PopoverAlign, ToastTone, mono_menu_separator,
    mono_menu_surface,
};
use mm_ui_kit::theme::MonoTheme;

/// Track context menu: minimum width and height cap (it also leaves `SPACE_16` of the
/// window height free).
const ROW_MENU_MIN_W: gpui_kit::Pixels = px(220.);
const ROW_MENU_MAX_H: gpui_kit::Pixels = px(780.);
/// Worklist / column submenus.
const SUBMENU_MIN_W: gpui_kit::Pixels = px(180.);
const SUBMENU_MAX_H: gpui_kit::Pixels = px(320.);

impl TrackTableView {
    /// Membership counts for the open Add/Move submenu. The first render after the submenu
    /// opens (or after the selection or library changes) starts one background query; until it
    /// lands the rows show no membership marks.
    fn submenu_memberships(
        &mut self,
        menu: &RowMenuState,
        cx: &mut Context<Self>,
    ) -> Rc<HashMap<i64, usize>> {
        let selection = self.selection_slice.read(cx);
        let on_selection = selection.selected_track_id_set().contains(&menu.track_id);
        let key = (
            menu.track_id,
            on_selection.then(|| selection.selection_revision()),
            self.state.read(cx).library_revision(),
        );
        match &self.memberships {
            SubmenuMemberships::Ready { key: ready, counts } if *ready == key => {
                return Rc::clone(counts);
            }
            SubmenuMemberships::Loading { key: loading, .. } if *loading == key => {
                return Rc::default();
            }
            _ => {}
        }
        let ids = if on_selection {
            selection.selected_track_ids().to_vec()
        } else {
            vec![menu.track_id]
        };
        let app = std::sync::Arc::clone(self.state.read(cx).app());
        #[cfg(test)]
        {
            self.membership_queries_for_test += 1;
        }
        let lookup =
            cx.background_spawn(async move { app.worklist_membership_counts_blocking(&ids) });
        let task = cx.spawn(async move |this, cx| {
            let counts = lookup.await;
            let _ = this.update(cx, |table, cx| {
                if !matches!(&table.memberships, SubmenuMemberships::Loading { key: loading, .. } if *loading == key)
                {
                    return;
                }
                let counts = counts
                    .unwrap_or_default()
                    .into_iter()
                    .map(|count| (count.worklist_id, count.track_count.max(0) as usize))
                    .collect();
                table.memberships = SubmenuMemberships::Ready {
                    key,
                    counts: Rc::new(counts),
                };
                cx.notify();
            });
        });
        self.memberships = SubmenuMemberships::Loading { key, _task: task };
        Rc::default()
    }

    pub(super) fn render_context_layer(
        &mut self,
        theme: MonoTheme,
        locale: Locale,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if let Some(menu) = self.row_menu.clone() {
            return self.render_row_menu(menu, theme, locale, window, cx);
        }
        if let Some(position) = self.canvas_menu {
            return self.render_canvas_menu(position, theme, window, cx);
        }
        div().into_any_element()
    }

    fn render_canvas_menu(
        &mut self,
        position: gpui_kit::Point<gpui_kit::Pixels>,
        theme: MonoTheme,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let snapshot = self.state.read(cx);
        let can_paste = snapshot.active_worklist_id().is_some()
            && snapshot
                .track_clipboard()
                .is_some_and(|clipboard| !clipboard.track_ids.is_empty());
        let new_list = snapshot.t("shell.worklists.action.newList");
        let paste_label = snapshot.t("shell.worklists.action.pasteTracks");
        let frame = menu_frame(
            "track-canvas-context-menu",
            theme,
            window,
            self,
            cx.entity(),
            vec![
                action_row(
                    "ctx-canvas-new-worklist",
                    new_list,
                    true,
                    Some(IconName::Plus),
                    theme,
                    |this, cx| {
                        this.state.update(cx, |state, cx| {
                            state.create_worklist(None, None, cx);
                        });
                        this.close_menus(cx);
                    },
                ),
                action_row(
                    "ctx-canvas-paste-tracks",
                    paste_label,
                    can_paste,
                    Some(IconName::ClipboardPaste),
                    theme,
                    |this, cx| {
                        this.paste_tracks(this.current_track_id(cx), cx);
                        this.close_menus(cx);
                    },
                ),
            ],
        );
        host_context_popup("track-canvas-context-menu-layer", position, theme, cx)
            .child(frame)
            .into_any_element()
    }

    fn render_row_menu(
        &mut self,
        menu: RowMenuState,
        theme: MonoTheme,
        locale: Locale,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let memberships = if matches!(self.submenu, Some(MenuSubmenu::Add | MenuSubmenu::Move)) {
            self.submenu_memberships(&menu, cx)
        } else {
            Rc::default()
        };
        let snapshot = self.state.read(cx);
        let Some(target) = snapshot.track_by_id(menu.track_id).cloned() else {
            return div().into_any_element();
        };
        let effective = self.effective_track_ids(Some(target.id), cx);
        let player = snapshot.player_snapshot().clone();
        let playing =
            player.track_id == Some(target.id) && player.status == mm_audio::PlayerStatus::Playing;
        let active_id = snapshot.active_worklist_id();
        let others = snapshot
            .worklists()
            .iter()
            .filter(|worklist| Some(worklist.id) != active_id)
            .cloned()
            .collect::<Vec<_>>();
        let can_remove = active_id.is_some() && !effective.is_empty();
        let can_paste = active_id.is_some()
            && snapshot
                .track_clipboard()
                .is_some_and(|clipboard| !clipboard.track_ids.is_empty());
        let undo_enabled = snapshot.last_edit_batch_id().is_some();
        let copy = mm_i18n::menu_copy(locale);
        let play_label = snapshot.t(if playing {
            "library.contextMenu.pause"
        } else {
            "library.contextMenu.play"
        });
        let reveal_label = snapshot.t(if cfg!(target_os = "macos") {
            "library.contextMenu.revealMac"
        } else {
            "library.contextMenu.revealOther"
        });
        let column = menu.column.unwrap_or(mm_core::ColumnId::Title);
        let cell_label = format!("{} · {}", copy.copy, mm_i18n::column_label(locale, column));
        let cell_value = cell_text(&target, column, locale);
        let copy_path_label = snapshot.t("library.contextMenu.copyPath");
        let copy_tsv_label = snapshot.t("library.contextMenu.copyTsv");
        let add_label = snapshot.t("library.contextMenu.copyToWorklist");
        let move_label = snapshot.t("library.contextMenu.moveToWorklist");
        let remove_label = snapshot.t("library.contextMenu.removeFromWorklist");
        let cut_label = snapshot.t("library.contextMenu.cutTracks");
        let copy_tracks_label = snapshot.t("library.contextMenu.copyTracks");
        let paste_tracks_label = snapshot.t("library.contextMenu.pasteTracks");
        let empty_label = snapshot.t("library.contextMenu.noOtherWorklists");
        let columns = self.column_order.clone();
        let submenu = self.submenu;
        let position = menu.position;
        let paste_anchor = menu.paste_anchor;

        let target_id = target.id;
        let path_ready = !target.path.trim().is_empty();

        let mut items = vec![
            action_row(
                "ctx-play",
                play_label,
                true,
                Some(if playing {
                    IconName::Pause
                } else {
                    IconName::Play
                }),
                theme,
                move |this, cx| {
                    this.state.update(cx, |state, cx| {
                        super::play_or_toggle_track_by_id(state, target_id, cx);
                    });
                    this.close_menus(cx);
                },
            ),
            separator(theme),
        ];
        items.extend(self.plugin_menu_items(
            effective.clone(),
            active_id,
            target.has_cover,
            theme,
            cx,
        ));
        items.extend([
            separator(theme),
            action_row(
                "ctx-reveal",
                reveal_label,
                path_ready,
                Some(IconName::FolderOpen),
                theme,
                move |this, cx| {
                    let failed = this.state.update(cx, |state, _| {
                        state
                            .app()
                            .reveal_track(&TrackIdParams { id: target_id })
                            .is_err()
                    });
                    if failed {
                        this.state.update(cx, |state, cx| {
                            state.push_toast(
                                state.t("library.contextMenu.revealError"),
                                ToastTone::Err,
                                cx,
                            );
                        });
                    }
                    this.close_menus(cx);
                },
            ),
            action_row(
                "ctx-copy-paths",
                copy_path_label,
                path_ready,
                Some(IconName::Copy),
                theme,
                {
                    let path = target.path.clone();
                    move |this, cx| {
                        cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(path.clone()));
                        this.state.update(cx, |state, cx| {
                            state.push_toast(
                                state.t("library.contextMenu.pathCopied"),
                                ToastTone::Ok,
                                cx,
                            );
                        });
                        this.close_menus(cx);
                    }
                },
            ),
            action_row(
                "ctx-cut-tracks",
                cut_label,
                active_id.is_some() && !effective.is_empty(),
                Some(IconName::Scissors),
                theme,
                {
                    let ids = effective.clone();
                    move |this, cx| {
                        if let Some(worklist_id) = this.state.read(cx).active_worklist_id() {
                            let ids = ids.clone();
                            this.state.update(cx, |state, cx| {
                                state.cut_tracks_to_clipboard(worklist_id, ids, cx);
                            });
                        }
                        this.close_menus(cx);
                    }
                },
            ),
            action_row(
                "ctx-copy-tracks",
                copy_tracks_label,
                active_id.is_some() && !effective.is_empty(),
                Some(IconName::Copy),
                theme,
                {
                    let ids = effective.clone();
                    move |this, cx| {
                        if let Some(worklist_id) = this.state.read(cx).active_worklist_id() {
                            let ids = ids.clone();
                            this.state.update(cx, |state, cx| {
                                state.copy_tracks_to_clipboard(worklist_id, ids, cx);
                            });
                        }
                        this.close_menus(cx);
                    }
                },
            ),
            action_row(
                "ctx-paste-tracks",
                paste_tracks_label,
                can_paste,
                Some(IconName::ClipboardPaste),
                theme,
                move |this, cx| {
                    this.paste_tracks(paste_anchor, cx);
                    this.close_menus(cx);
                },
            ),
            action_row(
                "ctx-copy-cell",
                cell_label,
                !cell_value.is_empty(),
                Some(IconName::Copy),
                theme,
                {
                    let cell_value = cell_value.clone();
                    move |this, cx| {
                        let value = cell_value.clone();
                        cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(value.clone()));
                        let preview = concise_copy_text(&value);
                        this.state.update(cx, |state, cx| {
                            state.push_toast(preview, ToastTone::Ok, cx);
                        });
                        this.close_menus(cx);
                    }
                },
            ),
            action_row(
                "ctx-copy-tsv",
                copy_tsv_label,
                !effective.is_empty(),
                Some(IconName::Copy),
                theme,
                {
                    let ids = effective.clone();
                    let columns = columns.clone();
                    move |this, cx| {
                        let text = this.tsv_for(&ids, &columns, cx);
                        cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(text));
                        let count = ids.len().to_string();
                        this.state.update(cx, |state, cx| {
                            let label = mm_i18n::menu_copy(state.locale()).copy;
                            state.push_toast(format!("{label}: {count}"), ToastTone::Info, cx);
                        });
                        this.close_menus(cx);
                    }
                },
            ),
            separator(theme),
            submenu_row(
                cx,
                "ctx-add-to-worklist",
                add_label,
                !effective.is_empty(),
                theme,
                MenuSubmenu::Add,
                (submenu == Some(MenuSubmenu::Add)).then(|| {
                    worklist_submenu(
                        cx,
                        WorklistMenu {
                            id: "ctx-add-worklist-submenu",
                            item_prefix: "ctx-add-worklist",
                            worklists: &others,
                            track_ids: &effective,
                            memberships: &memberships,
                            from_id: active_id,
                            move_tracks: false,
                            theme,
                            empty_label: &empty_label,
                        },
                        self,
                        cx.entity(),
                    )
                }),
            ),
            submenu_row(
                cx,
                "ctx-move-to-worklist",
                move_label,
                active_id.is_some() && !effective.is_empty(),
                theme,
                MenuSubmenu::Move,
                (submenu == Some(MenuSubmenu::Move)).then(|| {
                    worklist_submenu(
                        cx,
                        WorklistMenu {
                            id: "ctx-move-worklist-submenu",
                            item_prefix: "ctx-move-worklist",
                            worklists: &others,
                            track_ids: &effective,
                            memberships: &memberships,
                            from_id: active_id,
                            move_tracks: true,
                            theme,
                            empty_label: &empty_label,
                        },
                        self,
                        cx.entity(),
                    )
                }),
            ),
            destructive_row(
                "ctx-remove-from-worklist",
                remove_label,
                can_remove,
                Some(IconName::Trash),
                theme,
                {
                    let ids = effective.clone();
                    move |this, cx| {
                        if let Some(worklist_id) = this.state.read(cx).active_worklist_id() {
                            let ids = ids.clone();
                            this.state.update(cx, |state, cx| {
                                state.remove_tracks_from_worklist(worklist_id, ids, cx);
                            });
                        }
                        this.close_menus(cx);
                    }
                },
            ),
            action_row(
                "ctx-undo-edit",
                copy.undo_tag_edit.to_owned(),
                undo_enabled,
                Some(IconName::Undo2),
                theme,
                |this, cx| {
                    this.state.update(cx, |state, cx| {
                        state.apply_menu_action(MenuAction::EditUndo, cx);
                    });
                    this.close_menus(cx);
                },
            ),
        ]);
        let frame = menu_frame(
            "track-context-menu",
            theme,
            window,
            self,
            cx.entity(),
            items,
        );
        host_context_popup("track-context-menu-layer", position, theme, cx)
            .child(frame)
            .into_any_element()
    }
}

fn concise_copy_text(value: &str) -> String {
    let flat: String = value
        .chars()
        .map(|ch| if ch == '\n' || ch == '\t' { ' ' } else { ch })
        .collect();
    let mut chars = flat.chars();
    let head: String = chars.by_ref().take(48).collect();
    if chars.next().is_some() {
        format!("{head}…")
    } else {
        head
    }
}

type MenuPress = Rc<dyn Fn(&mut TrackTableView, &mut Window, &mut Context<TrackTableView>)>;

pub(super) enum MenuEntry {
    Decoration(AnyElement),
    Item {
        row: Box<MonoMenuRow>,
        press: Option<MenuPress>,
        submenu: Option<MenuSubmenu>,
        popover: Option<Box<AnchoredPopover>>,
    },
}

impl MenuEntry {
    pub(super) fn command(
        row: MonoMenuRow,
        enabled: bool,
        press: impl Fn(&mut TrackTableView, &mut Window, &mut Context<TrackTableView>) + 'static,
    ) -> Self {
        Self::Item {
            row: Box::new(row),
            press: enabled.then(|| Rc::new(press) as MenuPress),
            submenu: None,
            popover: None,
        }
    }
}

pub(super) fn host_context_popup(
    id: &'static str,
    position: gpui_kit::Point<gpui_kit::Pixels>,
    theme: MonoTheme,
    cx: &Context<TrackTableView>,
) -> ContextPopup {
    let view = cx.entity();
    ContextPopup::new(id, position, theme)
        .surface(false)
        .role(None)
        .auto_focus(false)
        .trap_tab(false)
        .close_on_escape(false)
        .on_close(move |window, cx| {
            view.update(cx, |this, cx| {
                // The anchored submenu sits outside the main popup's hitbox.
                if this.submenu.is_none()
                    || !this
                        .submenu_scroll
                        .bounds()
                        .contains(&window.mouse_position())
                {
                    this.close_menus(cx);
                }
            });
        })
}

pub(super) fn menu_frame(
    id: &'static str,
    theme: MonoTheme,
    window: &Window,
    table: &TrackTableView,
    view: gpui_kit::Entity<TrackTableView>,
    items: Vec<MenuEntry>,
) -> AnyElement {
    let frame = mono_menu_surface(id, &theme)
        .min_w(ROW_MENU_MIN_W)
        .max_h((window.viewport_size().height - metrics::SPACE_16).clamp(px(0.), ROW_MENU_MAX_H))
        .overflow_y_scroll();
    menu_items(frame, items, theme, table, view, false)
}

fn menu_items(
    frame: ObservedElement<Stateful<Div>>,
    items: Vec<MenuEntry>,
    _theme: MonoTheme,
    table: &TrackTableView,
    view: gpui_kit::Entity<TrackTableView>,
    in_submenu: bool,
) -> AnyElement {
    let (focus, scroll, cursor) = if in_submenu {
        (
            &table.submenu_focus,
            &table.submenu_scroll,
            table.submenu_cursor,
        )
    } else {
        (&table.menu_focus, &table.menu_scroll, table.menu_cursor)
    };
    let mut actions = Vec::new();
    let mut rows = Vec::with_capacity(items.len());
    for (index, item) in items.into_iter().enumerate() {
        let (row, press, submenu, popover) = match item {
            MenuEntry::Decoration(element) => {
                rows.push(element);
                continue;
            }
            MenuEntry::Item {
                row,
                press,
                submenu,
                popover,
            } => (*row, press, submenu, popover),
        };
        if press.is_none() && submenu.is_none() {
            rows.push(row.into_any_element());
            continue;
        }
        let ordinal = actions.len();
        let action = (press, submenu);
        actions.push((index, action.clone()));
        let active = ordinal == cursor;
        let click_view = view.clone();
        let row = row
            .selected(active)
            .when(active, |row| row.focus_handle(focus))
            .when_some(submenu, |row, kind| {
                let view = view.clone();
                row.on_hover(move |hover: &bool, _, cx| {
                    if *hover {
                        view.update(cx, |this, cx| {
                            if this.submenu != Some(kind) {
                                this.submenu = Some(kind);
                                this.submenu_cursor = 0;
                                cx.notify();
                            }
                        });
                    }
                })
            })
            .on_click(move |_, window, cx| {
                click_view.update(cx, |this, cx| {
                    if !in_submenu {
                        this.menu_cursor = ordinal;
                    }
                    activate_menu_item(this, &action, window, cx);
                });
            })
            .into_any_element();
        rows.push(match popover {
            Some(popover) => popover.trigger(row).into_any_element(),
            None => row,
        });
    }
    let actions = Rc::new(actions);
    let space_actions = actions.clone();
    let space_view = view.clone();
    let focus_empty = actions.is_empty() || cursor >= actions.len();
    frame
        .track_scroll(scroll)
        .when(focus_empty, |frame| frame.track_focus(focus))
        .on_action(
            move |_: &crate::actions::SpacebarPlaybackToggle, window, cx| {
                cx.stop_propagation();
                space_view.update(cx, |this, cx| {
                    let cursor = if in_submenu {
                        this.submenu_cursor
                    } else {
                        this.menu_cursor
                    };
                    if let Some((_, action)) = space_actions.get(cursor) {
                        activate_menu_item(this, action, window, cx);
                    }
                });
            },
        )
        .capture_key_down(move |event: &KeyDownEvent, window, cx| {
            if !in_submenu && view.read(cx).submenu_focus.is_focused(window) {
                return;
            }
            let key = event.keystroke.key.as_str();
            view.update(cx, |this, cx| {
                let rtl = this.state.read(cx).is_rtl();
                let forward = if rtl { "left" } else { "right" };
                let back = if rtl { "right" } else { "left" };
                if in_submenu && matches!(key, "escape" | "left" | "right") {
                    if key == "escape" || key == back {
                        this.submenu = None;
                        this.menu_focus.focus(window, cx);
                        cx.notify();
                    }
                } else if matches!(key, "escape" | "tab") {
                    this.close_menus(cx);
                    this.restore_menu_focus(window, cx);
                } else {
                    let cursor = if in_submenu {
                        &mut this.submenu_cursor
                    } else {
                        &mut this.menu_cursor
                    };
                    let len = actions.len();
                    if len > 0 && matches!(key, "up" | "down" | "home" | "end") {
                        *cursor = match key {
                            "up" => cursor.checked_sub(1).unwrap_or(len - 1),
                            "down" => (*cursor + 1) % len,
                            "home" => 0,
                            _ => len - 1,
                        };
                        let scroll = if in_submenu {
                            &this.submenu_scroll
                        } else {
                            &this.menu_scroll
                        };
                        scroll.scroll_to_item(actions[*cursor].0);
                        cx.notify();
                    } else if let Some((_, action)) = actions.get(*cursor)
                        && (matches!(key, "enter" | "space")
                            || (key == forward && action.1.is_some()))
                    {
                        activate_menu_item(this, action, window, cx);
                    }
                }
            });
            if key != "tab" {
                cx.stop_propagation();
            }
        })
        .children(rows)
        .into_any_element()
}

fn activate_menu_item(
    table: &mut TrackTableView,
    (press, submenu): &(Option<MenuPress>, Option<MenuSubmenu>),
    window: &mut Window,
    cx: &mut Context<TrackTableView>,
) {
    if let Some(submenu) = submenu {
        table.submenu = Some(*submenu);
        table.submenu_cursor = 0;
        table.submenu_scroll.set_offset(point(px(0.), px(0.)));
        table.submenu_focus.focus(window, cx);
        cx.notify();
    } else if let Some(press) = press {
        press(table, window, cx);
        table.restore_menu_focus(window, cx);
    }
}

pub(super) fn separator(theme: MonoTheme) -> MenuEntry {
    MenuEntry::Decoration(mono_menu_separator(&theme).into_any_element())
}

fn action_row(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    enabled: bool,
    icon: Option<IconName>,
    theme: MonoTheme,
    on_press: impl Fn(&mut TrackTableView, &mut Context<TrackTableView>) + 'static,
) -> MenuEntry {
    menu_row(id, label, enabled, icon, false, theme, on_press)
}

fn destructive_row(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    enabled: bool,
    icon: Option<IconName>,
    theme: MonoTheme,
    on_press: impl Fn(&mut TrackTableView, &mut Context<TrackTableView>) + 'static,
) -> MenuEntry {
    menu_row(id, label, enabled, icon, true, theme, on_press)
}

fn menu_row(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    enabled: bool,
    icon: Option<IconName>,
    destructive: bool,
    theme: MonoTheme,
    on_press: impl Fn(&mut TrackTableView, &mut Context<TrackTableView>) + 'static,
) -> MenuEntry {
    let label: SharedString = label.into();
    let aria_label = if icon == Some(IconName::Check) {
        SharedString::from(format!("✓ {label}"))
    } else {
        label.clone()
    };
    let row = MonoMenuRow::new(id, label, theme)
        .disabled(!enabled)
        .destructive(destructive)
        .tab_stop(false)
        .icon(icon)
        .aria_label(aria_label);
    MenuEntry::command(row, enabled, move |this, _, cx| on_press(this, cx))
}

pub(super) fn submenu_row(
    cx: &gpui_kit::App,
    id: impl Into<ElementId>,
    label: String,
    enabled: bool,
    theme: MonoTheme,
    kind: MenuSubmenu,
    popover: Option<AnchoredPopover>,
) -> MenuEntry {
    let chevron = if gpui_kit::base::LayoutDirection::global(cx).is_rtl() {
        IconName::ChevronLeft
    } else {
        IconName::ChevronRight
    };
    let row = MonoMenuRow::new(id, label, theme)
        .disabled(!enabled)
        .tab_stop(false)
        .aria_expanded(enabled && popover.is_some())
        .trailing(
            div()
                .id("submenu-chevron")
                .test_support()
                .flex_shrink_0()
                .child(
                    Icon::new(chevron)
                        .size(metrics::ICON_SIZE_SM)
                        .text_color(theme.fg_3),
                ),
        );
    MenuEntry::Item {
        row: Box::new(row),
        press: None,
        submenu: enabled.then_some(kind),
        popover: popover.map(Box::new),
    }
}

struct WorklistMenu<'a> {
    id: &'static str,
    item_prefix: &'static str,
    worklists: &'a [WorklistSummary],
    track_ids: &'a [i64],
    memberships: &'a HashMap<i64, usize>,
    from_id: Option<i64>,
    move_tracks: bool,
    theme: MonoTheme,
    empty_label: &'a str,
}

fn worklist_submenu(
    cx: &gpui_kit::App,
    menu: WorklistMenu<'_>,
    table: &TrackTableView,
    view: gpui_kit::Entity<TrackTableView>,
) -> AnchoredPopover {
    let WorklistMenu {
        id,
        item_prefix,
        worklists,
        track_ids,
        memberships,
        from_id,
        move_tracks,
        theme,
        empty_label,
    } = menu;
    let rows = if worklists.is_empty() || (move_tracks && from_id.is_none()) {
        vec![action_row(
            if move_tracks {
                "ctx-move-worklist-empty"
            } else {
                "ctx-add-worklist-empty"
            },
            empty_label.to_owned(),
            false,
            None,
            theme,
            |_, _| {},
        )]
    } else {
        worklists
            .iter()
            .map(|worklist| {
                let worklist_id = worklist.id;
                let name = worklist.name.clone();
                let ids = track_ids.to_vec();
                let present = memberships.get(&worklist_id).copied().unwrap_or(0);
                let checked = present == ids.len();
                let label = if present > 0 && !checked {
                    format!("{name} ({present}/{})", ids.len())
                } else {
                    name.clone()
                };
                action_row(
                    SharedString::from(format!("{item_prefix}-{worklist_id}")),
                    label,
                    move_tracks || present < ids.len(),
                    checked.then_some(IconName::Check),
                    theme,
                    move |this, cx| {
                        let ids = ids.clone();
                        let name = name.clone();
                        this.state.update(cx, |state, cx| {
                            let key = if move_tracks {
                                "library.contextMenu.movedToWorklist"
                            } else {
                                "library.contextMenu.copiedToWorklist"
                            };
                            let toast = Some(state.t_args(key, &[("name", name.as_str())]));
                            if move_tracks {
                                if let Some(from_id) = from_id {
                                    state.move_tracks_between_worklists_with_toast(
                                        from_id,
                                        worklist_id,
                                        ids,
                                        toast,
                                        cx,
                                    );
                                }
                            } else {
                                state.add_tracks_to_worklist_with_toast(
                                    worklist_id,
                                    ids,
                                    toast,
                                    cx,
                                );
                            }
                        });
                        this.close_menus(cx);
                    },
                )
            })
            .collect()
    };
    row_submenu(id.into(), theme, rows, table, view, cx)
}

fn row_submenu(
    id: SharedString,
    theme: MonoTheme,
    rows: Vec<MenuEntry>,
    table: &TrackTableView,
    view: gpui_kit::Entity<TrackTableView>,
    cx: &gpui_kit::App,
) -> AnchoredPopover {
    let frame = mono_menu_surface(id.clone(), &theme)
        .min_w(SUBMENU_MIN_W)
        .max_h(SUBMENU_MAX_H)
        .overflow_y_scroll();
    AnchoredPopover::new(SharedString::from(format!("{id}-popover")), theme)
        .open(true)
        .placement(if LayoutDirection::global(cx).is_rtl() {
            Placement::Left
        } else {
            Placement::Right
        })
        .align(PopoverAlign::Start)
        .offset(metrics::SPACE_12)
        .max_height(SUBMENU_MAX_H)
        .trigger_style(StyleRefinement {
            flex_shrink: Some(0.),
            ..Default::default()
        })
        .surface(false)
        .role(None)
        .scrollable(false)
        .auto_focus(false)
        .close_on_escape(false)
        .close_on_outside_press(false)
        .child(menu_items(frame, rows, theme, table, view.clone(), true))
        .on_close(move |_, cx| {
            view.update(cx, |this, cx| this.close_menus(cx));
        })
}
