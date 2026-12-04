//! Popout windows, dock-back positions, and persisted window geometry.
//!
//! Dock-back positions and window geometry live in this state; they reach disk only through
//! the debounced workspace persist, never by a read-modify-write on the GPUI thread.

use super::*;

use mm_core::Placement;

#[derive(serde::Serialize, serde::Deserialize)]
pub(super) struct PoppedTabPosition {
    zone: DockZoneId,
    group_id: String,
    index: usize,
}

impl WorkbenchState {
    pub(super) fn close_emptied_bottom_popout(&mut self, source: DockZoneId) {
        if source == DockZoneId::Bottom
            && self.workspace.docks.bottom.root.is_none()
            && let Some(window_id) = self.workspace.bottom_dock_popped_out_window_id.take()
        {
            self.workspace.popouts.remove(&window_id);
        }
    }

    pub fn open_popout(&mut self, mut params: OpenPopoutInput, cx: &mut Context<Self>) {
        if params.window_id.is_empty() || self.workspace.popouts.contains_key(&params.window_id) {
            return;
        }
        let position = match params.kind {
            PopoutWindowKind::Tab => {
                let Some(location) = params
                    .tab_id
                    .as_deref()
                    .and_then(|id| self.workspace.docks.locate(id))
                else {
                    return;
                };
                params.origin_dock = location.zone;
                Some(PoppedTabPosition {
                    zone: location.zone,
                    group_id: location.group_id,
                    index: location.index,
                })
            }
            PopoutWindowKind::BottomDock => {
                if params.tab_id.is_some()
                    || self.workspace.bottom_dock_popped_out_window_id.is_some()
                {
                    return;
                }
                None
            }
        };
        if let Err(error) = self.app.open_popout(&params) {
            self.push_toast(error.to_string(), ToastTone::Err, cx);
            return;
        }
        let window_id = params.window_id.clone();
        if let Some(position) = position {
            if let Some(tab_id) = &params.tab_id {
                if let Some(active) = self.active_tab_in_group(&position.group_id)
                    && active.id != *tab_id
                {
                    self.popout_rollback_focus
                        .insert(window_id.clone(), active.id.clone());
                }
                self.workspace.docks.remove(tab_id);
                self.close_emptied_bottom_popout(position.zone);
            }
            self.popout_positions.insert(window_id.clone(), position);
            self.settings_sync.popout_positions_dirty = true;
        } else {
            self.workspace.bottom_dock_popped_out_window_id = Some(window_id.clone());
            self.workspace.docks.bottom.open = false;
        }
        self.workspace.popouts.insert(
            window_id,
            PopoutWindowState {
                window_id: params.window_id,
                kind: params.kind,
                tab_id: params.tab_id,
                origin_dock: params.origin_dock,
                bounds: params.bounds,
            },
        );
        self.publish_workspace(cx);
    }

    /// Restores dock-back positions of the stored popouts from the sidecar read at startup.
    pub(crate) fn prepare_popout_restore(&mut self, cx: &mut Context<Self>) -> Vec<String> {
        let saved = std::mem::take(&mut self.stored_popout_positions);
        let count = saved.len();
        let mut restored = 0;
        for (id, position) in saved {
            if self.workspace.popouts.get(&id).is_some_and(|popout| {
                popout.kind == PopoutWindowKind::Tab && popout.origin_dock == position.zone
            }) {
                self.popout_positions.entry(id).or_insert(position);
                restored += 1;
            }
        }
        if restored != count {
            self.settings_sync.popout_positions_dirty = true;
            self.schedule_sidecar_persist(cx);
        }
        self.workspace.popouts.keys().cloned().collect()
    }

    fn restore_popout(&mut self, window_id: &str, cx: &mut Context<Self>) {
        if let Some(position) = self.popout_positions.get(window_id)
            && let Some(tab_id) = self
                .workspace
                .popouts
                .get(window_id)
                .and_then(|popout| popout.tab_id.as_ref())
            && self.workspace.tabs.contains_key(tab_id)
            && self
                .workspace
                .docks
                .place(
                    tab_id.clone(),
                    position.zone,
                    Placement::Into {
                        group_id: position.group_id.clone(),
                        index: Some(position.index),
                    },
                )
                .is_ok()
        {
            self.workspace.popouts.remove(window_id);
        } else {
            let workspace = apply_dock_back_to_workspace(
                &self.workspace,
                window_id,
                &Uuid::new_v4().to_string(),
            );
            self.set_workspace(workspace, cx);
        }
    }

    pub(crate) fn recover_failed_popout(&mut self, window_id: &str, cx: &mut Context<Self>) {
        let zone = self.workspace.popouts.get(window_id).and_then(|popout| {
            (popout.kind == PopoutWindowKind::Tab).then_some(popout.origin_dock)
        });
        let keep_closed = zone.is_some_and(|zone| {
            let dock = self.workspace.docks.zone(zone);
            !dock.open && dock.root.is_some()
        });
        self.restore_popout(window_id, cx);
        if let Some(zone) = zone {
            if let Some(active) = self.popout_rollback_focus.remove(window_id)
                && self.zone_of_tab(&active) == Some(zone)
            {
                self.workspace.docks.activate(&active);
            }
            if keep_closed {
                self.workspace.docks.zone_mut(zone).open = false;
            }
        }
        self.publish_workspace(cx);
    }

    pub fn open_popout_tab(&mut self, tab_id: String, cx: &mut Context<Self>) {
        if let Some(window_id) = self
            .workspace
            .popouts
            .iter()
            .find(|(_, popout)| popout.tab_id.as_deref() == Some(tab_id.as_str()))
            .map(|(window_id, _)| window_id.clone())
        {
            self.focus_popout_window(&window_id, cx);
            return;
        }
        let Some(tab) = self.workspace.tabs.get(&tab_id).cloned() else {
            return;
        };
        let origin = self.zone_of_tab(&tab_id).unwrap_or(DockZoneId::Right);
        let params = OpenPopoutInput {
            window_id: format!("popout-{}", Uuid::new_v4()),
            kind: PopoutWindowKind::Tab,
            tab_id: Some(tab_id),
            origin_dock: origin,
            title: localized_tab_title(self, &tab, cx),
            bounds: None,
        };
        self.open_popout(params, cx);
    }

    pub fn popout_bottom_dock(&mut self, cx: &mut Context<Self>) {
        if let Some(existing_id) = self.workspace.bottom_dock_popped_out_window_id.clone()
            && self.workspace.popouts.contains_key(&existing_id)
        {
            self.focus_popout_window(&existing_id, cx);
            return;
        }
        let params = OpenPopoutInput {
            window_id: format!("popout-bottom-{}", Uuid::new_v4()),
            kind: PopoutWindowKind::BottomDock,
            tab_id: None,
            origin_dock: DockZoneId::Bottom,
            title: self.t("shell.dock.bottomTitle").to_owned(),
            bounds: None,
        };
        self.open_popout(params, cx);
    }

    pub fn dock_back_popout(&mut self, window_id: String, cx: &mut Context<Self>) {
        self.restore_popout(&window_id, cx);
        self.publish_workspace(cx);
        if self.native_dialogs {
            cx.defer(crate::app::focus_main_window);
        }
    }

    pub fn close_popout(&mut self, window_id: String, cx: &mut Context<Self>) {
        if let Some(tab_id) = self
            .workspace
            .popouts
            .get(&window_id)
            .and_then(|popout| popout.tab_id.clone())
        {
            self.close_dock_tab(&tab_id, cx);
        } else if self.workspace.popouts.remove(&window_id).is_some() {
            self.workspace.bottom_dock_popped_out_window_id = None;
            self.publish_workspace(cx);
        }
    }

    pub fn reset_layout(&mut self, cx: &mut Context<Self>) {
        let defaults = WorkspaceState::default().docks;
        let mut changed = false;
        for zone in DockZoneId::ALL {
            let dock = self.workspace.docks.zone_mut(zone);
            let default = defaults.zone(zone);
            changed |= (dock.open, dock.size) != (default.open, default.size);
            dock.open = default.open;
            dock.size = default.size;
        }
        if changed {
            self.publish_workspace(cx);
        }
    }

    pub fn set_main_window_bounds(
        &mut self,
        bounds: mm_core::WindowBounds,
        cx: &mut Context<Self>,
    ) {
        self.persist_window_bounds(None, bounds, cx);
    }

    pub(crate) fn saved_display(
        &self,
        popout: Option<&str>,
        bounds: &mm_core::WindowBounds,
    ) -> Option<&crate::app::SavedDisplay> {
        self.window_displays
            .get(&window_display_key(popout))
            .filter(|record| &record.bounds == bounds)
            .map(|record| &record.display)
    }

    pub(crate) fn save_window_geometry(
        &mut self,
        popout: Option<&str>,
        bounds: mm_core::WindowBounds,
        display: Option<crate::app::SavedDisplay>,
        cx: &mut Context<Self>,
    ) {
        if let Some(id) = popout {
            self.set_popout_bounds(id, bounds.clone(), cx);
        } else {
            self.set_main_window_bounds(bounds.clone(), cx);
        }
        let Some(display) = display else { return };
        if popout.is_some_and(|id| !self.workspace.popouts.contains_key(id))
            || self.saved_display(popout, &bounds) == Some(&display)
        {
            return;
        }
        self.window_displays.retain(|key, _| {
            key.strip_prefix("popout:")
                .is_none_or(|id| self.settings.workspace.popouts.contains_key(id))
        });
        self.window_displays.insert(
            window_display_key(popout),
            crate::app::WindowDisplayRecord { bounds, display },
        );
        self.settings_sync.window_displays_dirty = true;
        self.schedule_sidecar_persist(cx);
    }

    pub fn set_popout_bounds(
        &mut self,
        window_id: &str,
        bounds: mm_core::WindowBounds,
        cx: &mut Context<Self>,
    ) {
        self.persist_window_bounds(Some(window_id), bounds, cx);
    }

    /// Records window bounds in the local workspace and in the workspace of record; the
    /// debounced workspace persist writes them with any pending dock change, so neither
    /// replaces the other. Nothing else in the workspace of record changes: without workspace
    /// restore it is still the stored layout, which stays restorable.
    fn persist_window_bounds(
        &mut self,
        popout: Option<&str>,
        bounds: mm_core::WindowBounds,
        cx: &mut Context<Self>,
    ) {
        if bounds.width < 320 || bounds.height < 260 {
            return;
        }
        let mut changed = false;
        for workspace in [&mut self.workspace, &mut self.settings.workspace] {
            let target = match popout {
                Some(id) => match workspace.popouts.get_mut(id) {
                    Some(entry) => &mut entry.bounds,
                    None => continue,
                },
                None => &mut workspace.main_window_bounds,
            };
            if target.as_ref() != Some(&bounds) {
                *target = Some(bounds.clone());
                changed = true;
            }
        }
        if changed {
            self.schedule_workspace_persist(cx);
            cx.notify();
        }
    }
}

fn window_display_key(popout: Option<&str>) -> String {
    popout.map_or_else(|| "main".to_owned(), |id| format!("popout:{id}"))
}
