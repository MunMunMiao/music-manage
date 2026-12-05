//! Compose plugin row menu items and dispatch their commands.

use std::rc::Rc;

use gpui_kit::{Context, IntoElement, SharedString};
use rv_plugin_api::{Invocation, MenuContext, MenuContribution, MenuGroup, MenuItemAction};
use rv_ui_kit::{components::mono_menu_section_label, theme::MonoTheme};

use crate::plugins::PluginRegistry;

use super::{MenuEntry, MenuSubmenu, TrackTableView, action_row, row_submenu, submenu_row};

impl TrackTableView {
    pub(super) fn plugin_menu_items(
        &self,
        track_ids: Vec<i64>,
        worklist_id: Option<i64>,
        row_has_cover: bool,
        theme: MonoTheme,
        cx: &Context<Self>,
    ) -> Vec<MenuEntry> {
        let mut items = Vec::new();
        let menu_context = MenuContext {
            track_ids: track_ids.clone(),
            worklist_id,
            row_has_cover,
        };
        let invocation = Rc::new(Invocation {
            track_ids,
            worklist_id,
            arg: None,
        });
        let contributions = PluginRegistry::global(cx).menu_items(&menu_context);
        for (group, id, key) in [
            (
                MenuGroup::View,
                "ctx-group-view",
                "library.contextMenu.group.view",
            ),
            (
                MenuGroup::Edit,
                "ctx-group-edit",
                "library.contextMenu.group.edit",
            ),
            (
                MenuGroup::Process,
                "ctx-group-process",
                "library.contextMenu.group.process",
            ),
        ] {
            if !contributions.iter().any(|(_, item)| item.group == group) {
                continue;
            }
            items.push(MenuEntry::Decoration(
                mono_menu_section_label(id, self.state.read(cx).t(key), &theme, cx)
                    .into_any_element(),
            ));
            items.extend(
                contributions
                    .iter()
                    .filter(|(_, item)| item.group == group)
                    .map(|&(plugin, item)| {
                        self.plugin_menu_row(plugin, item, &menu_context, &invocation, theme, cx)
                    }),
            );
        }
        items
    }

    fn plugin_menu_row(
        &self,
        plugin: &'static str,
        item: &MenuContribution,
        context: &MenuContext,
        invocation: &Rc<Invocation>,
        theme: MonoTheme,
        cx: &Context<Self>,
    ) -> MenuEntry {
        let id = SharedString::from(format!("ctx-{plugin}-{}", item.id));
        let label = self.state.read(cx).t((item.label_key)(context));
        let enabled = (item.enabled)(context);
        let command_row = |id: SharedString,
                           label: SharedString,
                           icon,
                           command: &'static str,
                           arg: Option<SharedString>| {
            let invocation = invocation.clone();
            action_row(id, label, enabled, icon, theme, move |this, cx| {
                let mut invocation = invocation.as_ref().clone();
                invocation.arg = arg.clone();
                this.state.update(cx, |state, cx| {
                    state.run_plugin_command(plugin, command, invocation, None, cx)
                });
                this.close_menus(cx);
            })
        };
        match item.action {
            MenuItemAction::Command(command) => {
                let icon = PluginRegistry::global(cx)
                    .get(plugin)
                    .map(|plugin| plugin.manifest().icon);
                command_row(id, label.into(), icon, command, None)
            }
            MenuItemAction::Submenu(resolve) => {
                let kind = MenuSubmenu::Plugin {
                    plugin,
                    item: item.id,
                };
                let popover = (enabled && self.submenu == Some(kind)).then(|| {
                    let host = self.state.read(cx).plugin_host(None);
                    let rows = resolve(context, &host, cx)
                        .into_iter()
                        .map(|sub| {
                            command_row(
                                format!("{id}-{}", sub.id).into(),
                                sub.label,
                                None,
                                sub.command,
                                sub.arg,
                            )
                        })
                        .collect();
                    row_submenu(
                        format!("{id}-submenu").into(),
                        theme,
                        rows,
                        self,
                        cx.entity(),
                        cx,
                    )
                });
                submenu_row(cx, id, label, enabled, theme, kind, popover)
            }
        }
    }
}
