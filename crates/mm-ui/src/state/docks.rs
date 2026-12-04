//! Dock tabs: open, focus, close, reorder, and move between groups.

use super::*;
use gpui_kit::{App, SharedString};
use mm_core::{DockNode, DropEdge, Placement, TabRecord};
use mm_plugin_api::{HostEvent, Invocation, NewTab, Plugin, PluginHost};
use serde_json::Value;

impl WorkbenchState {
    pub fn workspace(&self) -> &WorkspaceState {
        &self.workspace
    }

    pub(super) fn set_workspace(&mut self, workspace: WorkspaceState, cx: &mut Context<Self>) {
        let previous = std::mem::replace(&mut self.workspace, workspace);
        for (tab_id, previous) in previous.tabs {
            let retired = match self.workspace.tabs.get(&tab_id) {
                None => true,
                Some(current) if *current == previous => continue,
                Some(current) => PluginRegistry::global(cx)
                    .get(&current.plugin)
                    .map_or(current.plugin != previous.plugin, |plugin| {
                        !keeps_subject(plugin.as_ref(), &previous, current)
                    }),
            };
            let event = if retired {
                HostEvent::TabClosed {
                    tab_id: tab_id.into(),
                }
            } else {
                HostEvent::TabStateChanged {
                    tab_id: tab_id.into(),
                }
            };
            self.plugin_services.emit(event, cx);
        }
    }

    /// A snapshot from outside the local tabs is about to replace the workspace. Plugins keep
    /// the unsaved data it would drop; returns the snapshot to apply and whether any plugin
    /// wrote local data into it, which then needs persisting.
    pub(super) fn keep_local_drafts(
        &self,
        mut incoming: WorkspaceState,
        cx: &mut Context<Self>,
    ) -> (WorkspaceState, bool) {
        let mut kept = false;
        for (tab_id, record) in &mut incoming.tabs {
            let Some(plugin) = PluginRegistry::global(cx).get(&record.plugin).cloned() else {
                continue;
            };
            let previous = self
                .workspace
                .tabs
                .get(tab_id)
                .filter(|previous| keeps_subject(plugin.as_ref(), previous, record));
            kept |= plugin.reconcile_replaced_tab(previous, record, cx);
        }
        (incoming, kept)
    }

    pub(crate) fn right_drawer_open(&self) -> bool {
        self.viewport.0 <= f64::from(mm_core::RIGHT_DRAWER_MAX_WIDTH)
            && self.workspace.docks.right.open
    }

    pub fn activate_dock_tab(&mut self, tab_id: &str, cx: &mut Context<Self>) {
        let Some(location) = self.workspace.docks.locate(tab_id) else {
            return;
        };
        let zone = location.zone;
        self.focused_group_id = Some(location.group_id);
        let popout = self.bottom_popout_at(zone);
        let dock = self.workspace.docks.zone(zone);
        let already_active = self.active_tab(zone).is_some_and(|tab| tab.id == tab_id);
        if (!already_active || !(dock.open || popout.is_some()))
            && self.workspace.docks.activate(tab_id)
        {
            self.publish_workspace(cx);
        }
        if let Some(window_id) = popout {
            self.focus_popout_window(&window_id, cx);
        }
    }

    pub fn open_plugin_tab(
        &mut self,
        plugin: &str,
        zone: DockZoneId,
        title: Option<String>,
        state: Value,
        cx: &mut Context<Self>,
    ) -> String {
        self.insert_tab(
            zone,
            active_group_placement(),
            new_tab(plugin, title, state),
            cx,
        )
    }

    fn insert_tab(
        &mut self,
        zone: DockZoneId,
        placement: Placement,
        record: TabRecord,
        cx: &mut Context<Self>,
    ) -> String {
        let id = record.id.clone();
        self.workspace
            .docks
            .place(id.clone(), zone, placement)
            .expect("fresh tab and group IDs can be placed in a valid dock tree");
        self.workspace.tabs.insert(id.clone(), record);
        self.publish_workspace(cx);
        if let Some(window_id) = self.bottom_popout_at(zone) {
            self.focus_popout_window(&window_id, cx);
        }
        id
    }

    fn bottom_popout_at(&self, zone: DockZoneId) -> Option<String> {
        if zone == DockZoneId::Bottom {
            self.workspace.bottom_dock_popped_out_window_id.clone()
        } else {
            None
        }
    }

    pub(crate) fn plugin_host(&self, tab_id: Option<SharedString>) -> PluginHost {
        PluginHost::new(self.plugin_services.clone(), tab_id)
    }

    pub(crate) fn selection_invocation(&self) -> Invocation {
        Invocation {
            track_ids: self.selected_track_ids.to_vec(),
            worklist_id: self.active_worklist_id(),
            arg: None,
        }
    }

    /// Run a registered plugin command with the selection and worklist captured by the caller.
    pub fn run_plugin_command(
        &mut self,
        plugin: &str,
        command: &str,
        invocation: Invocation,
        origin_group: Option<String>,
        cx: &mut Context<Self>,
    ) {
        let origin =
            origin_group.and_then(|group_id| {
                DockZoneId::ALL
                    .into_iter()
                    .find(|&zone| {
                        self.workspace.docks.groups(zone).iter().any(
                            |node| matches!(node, DockNode::Group { id, .. } if id == &group_id),
                        )
                    })
                    .map(|zone| (zone, Some(group_id)))
            });
        self.dispatch_plugin_command(plugin, command, invocation, origin, cx);
    }

    pub(crate) fn run_plugin_command_in_dock(
        &mut self,
        plugin: &str,
        command: &str,
        zone: DockZoneId,
        cx: &mut Context<Self>,
    ) {
        let invocation = self.selection_invocation();
        let group = self.workspace.docks.zone(zone).active_group_id.clone();
        if group.is_some() {
            self.run_plugin_command(plugin, command, invocation, group, cx);
        } else {
            self.dispatch_plugin_command(plugin, command, invocation, Some((zone, None)), cx);
        }
    }

    fn dispatch_plugin_command(
        &mut self,
        plugin_id: &str,
        command: &str,
        invocation: Invocation,
        origin: Option<(DockZoneId, Option<String>)>,
        cx: &mut Context<Self>,
    ) {
        let Some(plugin) = PluginRegistry::global(cx).get(plugin_id).cloned() else {
            return;
        };
        let command = command.to_owned();
        let host = self.plugin_host(None);
        let state = cx.weak_entity();
        // The plugin may read or update the workbench, so release the current entity lease.
        cx.defer(move |cx| {
            let Some(state) = state.upgrade() else { return };
            let previous = state.update(cx, |state, _| {
                std::mem::replace(&mut state.plugin_command_origin, origin)
            });
            plugin.run_command(&command, invocation, &host, cx);
            state.update(cx, |state, _| state.plugin_command_origin = previous);
        });
    }

    pub(crate) fn open_contributed_tab(
        &mut self,
        plugin: &str,
        default_zone: DockZoneId,
        tab: NewTab,
        cx: &mut Context<Self>,
    ) -> String {
        let (zone, group) = if let Some(zone) = tab.zone {
            (zone, None)
        } else {
            self.plugin_command_origin
                .clone()
                .unwrap_or((default_zone, None))
        };
        let placement = group
            .filter(|group_id| self.workspace.docks.group_tabs(group_id).is_some())
            .map_or_else(active_group_placement, |group_id| Placement::Into {
                group_id,
                index: None,
            });
        self.insert_tab(zone, placement, new_tab(plugin, tab.title, tab.state), cx)
    }

    pub fn focus_existing_tab(&mut self, tab_id: String, cx: &mut Context<Self>) {
        if let Some(window_id) = self
            .workspace
            .popouts
            .iter()
            .find(|(_, popout)| popout.tab_id.as_deref() == Some(tab_id.as_str()))
            .map(|(window_id, _)| window_id.clone())
        {
            self.focus_popout_window(&window_id, cx);
        } else {
            self.activate_dock_tab(&tab_id, cx);
        }
    }

    pub(super) fn focus_popout_window(&mut self, window_id: &str, cx: &mut Context<Self>) {
        if !self.native_dialogs {
            cx.notify();
            return;
        }
        let window_id = window_id.to_owned();
        let this = cx.entity();
        cx.defer(move |cx| {
            let _ = crate::app::open_popout_window(this, window_id, cx);
        });
        cx.notify();
    }

    pub fn update_tab_state(&mut self, tab_id: &str, value: Value, cx: &mut Context<Self>) {
        if self.update_tab_state_quiet(tab_id, value) {
            self.publish_workspace(cx);
            self.plugin_services.emit(
                HostEvent::TabStateChanged {
                    tab_id: tab_id.into(),
                },
                cx,
            );
        }
    }

    pub(crate) fn update_tab_state_quiet(&mut self, tab_id: &str, value: Value) -> bool {
        let Some(record) = self.workspace.tabs.get_mut(tab_id) else {
            return false;
        };
        record.state = value;
        true
    }

    pub(crate) fn set_tab_title(&mut self, tab_id: &str, title: Option<String>) {
        if let Some(record) = self.workspace.tabs.get_mut(tab_id) {
            record.title = title;
        }
    }

    pub fn tab_dirty(&self, tab_id: &str, cx: &App) -> bool {
        self.workspace
            .tabs
            .get(tab_id)
            .is_some_and(|tab| PluginRegistry::global(cx).has_unsaved_changes(tab, cx))
    }

    pub(super) fn has_dirty_tabs(&self, cx: &App) -> bool {
        let registry = PluginRegistry::global(cx);
        self.workspace
            .tabs
            .values()
            .any(|tab| registry.has_unsaved_changes(tab, cx))
    }

    pub fn close_dock_tab(&mut self, tab_id: &str, cx: &mut Context<Self>) {
        if self.remove_tab(tab_id) {
            self.publish_workspace(cx);
            self.plugin_services.emit(
                HostEvent::TabClosed {
                    tab_id: tab_id.into(),
                },
                cx,
            );
        }
    }

    fn remove_tab(&mut self, tab_id: &str) -> bool {
        if let Some(source) = self.workspace.docks.remove(tab_id) {
            self.close_emptied_bottom_popout(source.zone);
        }
        self.workspace
            .popouts
            .retain(|_, popout| popout.tab_id.as_deref() != Some(tab_id));
        self.workspace.tabs.remove(tab_id).is_some()
    }

    pub(super) fn other_tabs_in_group(&self, keep_tab_id: &str) -> Vec<String> {
        self.workspace
            .docks
            .locate(keep_tab_id)
            .and_then(|location| self.workspace.docks.group_tabs(&location.group_id))
            .unwrap_or_default()
            .iter()
            .filter(|id| id.as_str() != keep_tab_id)
            .cloned()
            .collect()
    }

    pub fn reorder_dock_tab(
        &mut self,
        group_id: &str,
        from: usize,
        to: usize,
        cx: &mut Context<Self>,
    ) {
        if self.workspace.docks.reorder(group_id, from, to) {
            self.publish_workspace(cx);
        }
    }

    pub fn move_tab(
        &mut self,
        tab_id: String,
        zone: DockZoneId,
        placement: Placement,
        cx: &mut Context<Self>,
    ) {
        if !self.workspace.tabs.contains_key(&tab_id) {
            return;
        }
        let source = self.workspace.docks.locate(&tab_id);
        if let Placement::Split { group_id, .. } = &placement
            && source.as_ref().is_some_and(|at| &at.group_id == group_id)
            && self
                .workspace
                .docks
                .group_tabs(group_id)
                .is_some_and(|tabs| tabs.len() == 1)
        {
            return;
        }
        let target = match self.workspace.docks.place(tab_id.clone(), zone, placement) {
            Ok(target) => target,
            Err(error) => {
                tracing::warn!(%error, %tab_id, "could not move dock tab");
                return;
            }
        };
        self.focused_group_id = Some(target.group_id);
        if let Some(source) = source {
            self.close_emptied_bottom_popout(source.zone);
        }
        self.workspace
            .popouts
            .retain(|_, popout| popout.tab_id.as_ref() != Some(&tab_id));
        self.publish_workspace(cx);
    }

    pub(crate) fn split_tab(&mut self, tab_id: &str, edge: DropEdge, cx: &mut Context<Self>) {
        let Some(at) = self.workspace.docks.locate(tab_id) else {
            return;
        };
        if self
            .workspace
            .docks
            .group_tabs(&at.group_id)
            .is_some_and(|tabs| tabs.len() > 1)
        {
            self.move_tab(
                tab_id.to_owned(),
                at.zone,
                split_placement(at.group_id, edge),
                cx,
            );
        }
    }

    pub(crate) fn tabs_to_right(&self, group_id: &str, tab_id: &str) -> &[String] {
        let tabs = self
            .workspace
            .docks
            .group_tabs(group_id)
            .unwrap_or_default();
        let Some(index) = tabs.iter().position(|id| id == tab_id) else {
            return &[];
        };
        if self.is_rtl() {
            &tabs[..index]
        } else {
            &tabs[index + 1..]
        }
    }

    pub(crate) fn close_tabs_to_right(
        &mut self,
        group_id: &str,
        tab_id: &str,
        cx: &mut Context<Self>,
    ) {
        self.request_close_tabs(self.tabs_to_right(group_id, tab_id).to_vec(), cx);
    }

    pub(crate) fn focused_group_id(&self) -> Option<&str> {
        self.focused_group_id
            .as_deref()
            .filter(|id| self.workspace.docks.group_tabs(id).is_some())
    }

    pub(crate) fn focus_dock_group(
        &mut self,
        zone: DockZoneId,
        group_id: &str,
        cx: &mut Context<Self>,
    ) {
        self.focused_group_id = Some(group_id.to_owned());
        if self.workspace.docks.zone(zone).active_group_id.as_deref() != Some(group_id)
            && let Some(tab_id) =
                active_tab_in_zone_group(&self.workspace, zone, group_id).map(|tab| tab.id.clone())
            && self.workspace.docks.activate(&tab_id)
        {
            self.publish_workspace(cx);
        }
    }

    pub fn context_tab_id(&self) -> Option<&str> {
        self.context_tab_id.as_deref()
    }

    pub fn context_zone(&self) -> Option<DockZoneId> {
        self.context_zone
    }

    pub fn set_context_tab(
        &mut self,
        tab_id: Option<String>,
        zone: Option<DockZoneId>,
        cx: &mut Context<Self>,
    ) {
        if tab_id.is_some() && self.quit_guard_request_id.is_some() {
            return;
        }
        if self.context_tab_id == tab_id && self.context_zone == zone {
            return;
        }
        self.context_tab_id = tab_id;
        self.context_zone = zone;
        cx.notify();
    }

    pub fn zone_of_tab(&self, tab_id: &str) -> Option<DockZoneId> {
        self.workspace
            .docks
            .locate(tab_id)
            .map(|location| location.zone)
    }

    pub fn active_tab_in_group(&self, group_id: &str) -> Option<&TabRecord> {
        DockZoneId::ALL
            .into_iter()
            .find_map(|zone| active_tab_in_zone_group(&self.workspace, zone, group_id))
    }

    pub fn active_tab(&self, zone: DockZoneId) -> Option<&TabRecord> {
        active_tab(&self.workspace, zone)
    }

    #[cfg(test)]
    pub(crate) fn root_tab_ids(&self, zone: DockZoneId) -> &[String] {
        match &self.workspace.docks.zone(zone).root {
            Some(DockNode::Group { tab_ids, .. }) => tab_ids,
            _ => &[],
        }
    }
}

fn keeps_subject(plugin: &dyn Plugin, previous: &TabRecord, current: &TabRecord) -> bool {
    current.plugin == previous.plugin && !plugin.tab_subject_changed(previous, current)
}

fn new_tab(plugin: &str, title: Option<String>, state: Value) -> TabRecord {
    TabRecord {
        id: Uuid::new_v4().to_string(),
        plugin: plugin.to_owned(),
        title,
        state,
    }
}

pub(crate) fn active_group_placement() -> Placement {
    Placement::ActiveGroup {
        new_group_id: Uuid::new_v4().to_string(),
    }
}

pub(crate) fn split_placement(group_id: String, edge: DropEdge) -> Placement {
    Placement::Split {
        group_id,
        edge,
        new_group_id: Uuid::new_v4().to_string(),
        new_split_id: Uuid::new_v4().to_string(),
    }
}

pub fn localized_tab_title(state: &WorkbenchState, tab: &TabRecord, cx: &App) -> String {
    if let Some(title) = &tab.title
        && !title.trim().is_empty()
    {
        return title.clone();
    }
    PluginRegistry::global(cx).get(&tab.plugin).map_or_else(
        || tab.plugin.clone(),
        |plugin| state.t(plugin.manifest().name_key),
    )
}

fn active_tab_in_zone_group<'a>(
    workspace: &'a WorkspaceState,
    zone: DockZoneId,
    group_id: &str,
) -> Option<&'a TabRecord> {
    workspace.docks.groups(zone).into_iter().find_map(|group| {
        let DockNode::Group {
            id, active_tab_id, ..
        } = group
        else {
            return None;
        };
        if id != group_id {
            return None;
        }
        workspace.tabs.get(active_tab_id.as_ref()?)
    })
}

fn active_tab(workspace: &WorkspaceState, zone: DockZoneId) -> Option<&TabRecord> {
    let group_id = workspace.docks.zone(zone).active_group_id.as_deref()?;
    active_tab_in_zone_group(workspace, zone, group_id)
}

pub(super) fn sanitize_workspace(
    mut workspace: WorkspaceState,
    registry: &PluginRegistry,
) -> WorkspaceState {
    let right_open = workspace.docks.right.open;
    workspace.tabs.retain(|id, record| {
        let known = registry.get(&record.plugin).is_some();
        if !known {
            workspace.docks.remove(id);
        }
        known
    });
    workspace.popouts.retain(|_, popout| {
        popout
            .tab_id
            .as_ref()
            .is_none_or(|tab_id| workspace.tabs.contains_key(tab_id))
    });
    for zone in DockZoneId::ALL {
        let dock = workspace.docks.zone_mut(zone);
        dock.size = i64::from(preferred_dock_size(zone, dock.size as f64));
    }
    if right_open && workspace.docks.right.root.is_none() && registry.get("chat").is_some() {
        let tab = new_tab("chat", None, Value::Null);
        workspace
            .docks
            .place(tab.id.clone(), DockZoneId::Right, active_group_placement())
            .expect("fresh chat tab and group IDs can be placed in a valid dock tree");
        workspace.tabs.insert(tab.id.clone(), tab);
    }
    if workspace.bottom_dock_popped_out_window_id.is_some() {
        workspace.docks.bottom.open = false;
    }
    workspace
}
