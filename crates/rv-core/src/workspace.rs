//! Dock tabs, popouts, and the persisted workspace document.

use crate::{DockTreeError, DockZone, DockZoneId, DockZones, PopoutWindowKind, TabRecord};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowBounds {
    pub x: i64,
    pub y: i64,
    pub width: i64,
    pub height: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PopoutWindowState {
    pub window_id: String,
    pub kind: PopoutWindowKind,
    #[serde(deserialize_with = "Option::deserialize")]
    pub tab_id: Option<String>,
    pub origin_dock: DockZoneId,
    #[serde(default)]
    pub bounds: Option<WindowBounds>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceState {
    pub docks: DockZones,
    pub tabs: BTreeMap<String, TabRecord>,
    pub popouts: BTreeMap<String, PopoutWindowState>,
    #[serde(default)]
    pub bottom_dock_popped_out_window_id: Option<String>,
    #[serde(default)]
    pub active_worklist_id: Option<i64>,
    #[serde(default)]
    pub main_window_bounds: Option<WindowBounds>,
}

impl Default for WorkspaceState {
    fn default() -> Self {
        let empty_zone = |open, size| DockZone {
            open,
            size,
            root: None,
            active_group_id: None,
        };
        Self {
            docks: DockZones {
                left: empty_zone(false, 300),
                right: empty_zone(true, 360),
                bottom: empty_zone(false, 240),
            },
            tabs: BTreeMap::new(),
            popouts: BTreeMap::new(),
            bottom_dock_popped_out_window_id: None,
            active_worklist_id: None,
            main_window_bounds: None,
        }
    }
}

fn bounds_are_usable(bounds: &WindowBounds) -> bool {
    bounds.width >= 320 && bounds.height >= 260
}

/// Why [`WorkspaceState::validate`] rejects a workspace document.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum WorkspaceError {
    #[error("dock size {zone} must be from 140 to 900")]
    DockSize { zone: &'static str },
    #[error("window bounds must be at least 320x260")]
    WindowTooSmall,
    #[error("{field} must be positive")]
    NonPositiveId { field: &'static str },
    #[error("empty tab key")]
    EmptyTabKey,
    #[error("tab id mismatch for \"{0}\"")]
    TabIdMismatch(String),
    #[error("empty plugin id for tab \"{0}\"")]
    EmptyPlugin(String),
    #[error(transparent)]
    Tree(#[from] DockTreeError),
    #[error("missing dock tab \"{0}\"")]
    MissingTabRecord(String),
    #[error("tab \"{0}\" has no dock group or popout")]
    UnplacedTab(String),
    #[error("empty popout key")]
    EmptyPopoutKey,
    #[error("popout window_id mismatch for \"{0}\"")]
    PopoutIdMismatch(String),
    #[error("popout tab_id missing for \"{0}\"")]
    PopoutTabMissing(String),
    #[error("popout tab_id empty for \"{0}\"")]
    PopoutTabEmpty(String),
    #[error("missing popout tab \"{0}\"")]
    MissingPopoutTab(String),
    #[error("docked popout tab \"{0}\"")]
    DockedPopoutTab(String),
    #[error("duplicate popout tab \"{0}\"")]
    DuplicatePopoutTab(String),
    #[error("bottom dock tab_id set on \"{0}\"")]
    BottomDockWithTab(String),
    #[error("bottom_dock_popped_out_window_id is empty")]
    BottomDockWindowEmpty,
    #[error("bottom_dock_popped_out_window_id is not a bottom dock")]
    BottomDockWindowNotBottomDock,
    #[error("bottom_dock_popped_out_window_id is dangling")]
    BottomDockWindowDangling,
    #[error("bottom dock popout \"{0}\" is missing its workspace reference")]
    UnreferencedBottomDock(String),
}

impl WorkspaceState {
    /// Checks sizes, bounds, ids, and dock/popout placement.
    ///
    /// Saved documents still deserialize when a field is out of range.
    /// Callers reject those documents here instead of inside `Deserialize`.
    pub fn validate(&self) -> Result<(), WorkspaceError> {
        for (name, size) in [
            ("left", self.docks.left.size),
            ("right", self.docks.right.size),
            ("bottom", self.docks.bottom.size),
        ] {
            if !(140..=900).contains(&size) {
                return Err(WorkspaceError::DockSize { zone: name });
            }
        }
        if let Some(bounds) = &self.main_window_bounds
            && !bounds_are_usable(bounds)
        {
            return Err(WorkspaceError::WindowTooSmall);
        }
        for popout in self.popouts.values() {
            if let Some(bounds) = &popout.bounds
                && !bounds_are_usable(bounds)
            {
                return Err(WorkspaceError::WindowTooSmall);
            }
        }
        if self.active_worklist_id.is_some_and(|id| id <= 0) {
            return Err(WorkspaceError::NonPositiveId {
                field: "active_worklist_id",
            });
        }

        for (key, tab) in &self.tabs {
            if key.is_empty() {
                return Err(WorkspaceError::EmptyTabKey);
            }
            if tab.id != *key {
                return Err(WorkspaceError::TabIdMismatch(key.clone()));
            }
            if tab.plugin.is_empty() {
                return Err(WorkspaceError::EmptyPlugin(key.clone()));
            }
        }

        self.docks.validate()?;
        let mut docked = HashSet::new();
        for tab_id in self.docks.tab_ids() {
            if !self.tabs.contains_key(tab_id) {
                return Err(WorkspaceError::MissingTabRecord(tab_id.to_owned()));
            }
            docked.insert(tab_id);
        }

        let mut popped = HashSet::new();
        for (key, popout) in &self.popouts {
            if key.is_empty() {
                return Err(WorkspaceError::EmptyPopoutKey);
            }
            if popout.window_id != *key {
                return Err(WorkspaceError::PopoutIdMismatch(key.clone()));
            }
            match popout.kind {
                PopoutWindowKind::Tab => {
                    let Some(tab_id) = popout.tab_id.as_deref() else {
                        return Err(WorkspaceError::PopoutTabMissing(key.clone()));
                    };
                    if tab_id.is_empty() {
                        return Err(WorkspaceError::PopoutTabEmpty(key.clone()));
                    }
                    if !self.tabs.contains_key(tab_id) {
                        return Err(WorkspaceError::MissingPopoutTab(tab_id.to_owned()));
                    }
                    if docked.contains(tab_id) {
                        return Err(WorkspaceError::DockedPopoutTab(tab_id.to_owned()));
                    }
                    if !popped.insert(tab_id) {
                        return Err(WorkspaceError::DuplicatePopoutTab(tab_id.to_owned()));
                    }
                }
                PopoutWindowKind::BottomDock => {
                    if popout.tab_id.is_some() {
                        return Err(WorkspaceError::BottomDockWithTab(key.clone()));
                    }
                }
            }
        }
        if let Some(window_id) = &self.bottom_dock_popped_out_window_id {
            if window_id.is_empty() {
                return Err(WorkspaceError::BottomDockWindowEmpty);
            }
            match self.popouts.get(window_id) {
                Some(popout) if popout.kind == PopoutWindowKind::BottomDock => {}
                Some(_) => {
                    return Err(WorkspaceError::BottomDockWindowNotBottomDock);
                }
                None => {
                    return Err(WorkspaceError::BottomDockWindowDangling);
                }
            }
        }
        if let Some((id, _)) = self.popouts.iter().find(|(id, popout)| {
            popout.kind == PopoutWindowKind::BottomDock
                && self.bottom_dock_popped_out_window_id.as_ref() != Some(*id)
        }) {
            return Err(WorkspaceError::UnreferencedBottomDock(id.clone()));
        }
        for id in self.tabs.keys() {
            if !docked.contains(id.as_str()) && !popped.contains(id.as_str()) {
                return Err(WorkspaceError::UnplacedTab(id.clone()));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_workspace_has_open_empty_right_zone() {
        let state = WorkspaceState::default();
        assert!(!state.docks.left.open);
        assert!(state.docks.right.open);
        assert!(!state.docks.bottom.open);
        assert_eq!(state.docks.left.size, 300);
        assert_eq!(state.docks.right.size, 360);
        assert_eq!(state.docks.bottom.size, 240);
        let json = serde_json::to_value(&state).unwrap();
        for zone in ["left", "right", "bottom"] {
            assert_eq!(
                json["docks"][zone].get("root"),
                Some(&serde_json::Value::Null)
            );
        }
    }

    fn grouped_workspace(plugin: &str) -> WorkspaceState {
        serde_json::from_value(serde_json::json!({
            "docks": {
                "left": {"open": false, "size": 300, "root": null, "activeGroupId": null},
                "right": {
                    "open": true, "size": 360, "activeGroupId": "g",
                    "root": {"type": "group", "id": "g", "tabIds": ["tab"], "activeTabId": "tab"}
                },
                "bottom": {"open": false, "size": 240, "root": null, "activeGroupId": null}
            },
            "tabs": {"tab": {"id": "tab", "plugin": plugin, "title": null, "state": {}}},
            "popouts": {}
        }))
        .expect("workspace with a group and plugin tab")
    }

    #[test]
    fn validate_rejects_empty_plugin_id() {
        assert_eq!(
            grouped_workspace("").validate(),
            Err(WorkspaceError::EmptyPlugin("tab".to_owned()))
        );
    }

    #[test]
    fn validate_rejects_tab_in_group_and_popout() {
        let mut state = grouped_workspace("chat");
        state.popouts.insert(
            "win".to_owned(),
            PopoutWindowState {
                window_id: "win".to_owned(),
                kind: PopoutWindowKind::Tab,
                tab_id: Some("tab".to_owned()),
                origin_dock: DockZoneId::Right,
                bounds: None,
            },
        );
        assert_eq!(
            state.validate(),
            Err(WorkspaceError::DockedPopoutTab("tab".to_owned()))
        );
    }

    #[test]
    fn legacy_v1_json_does_not_parse() {
        let json = r#"{
            "docks": {
                "left": {"open":false,"size":300,"tabIds":[],"activeTabId":null},
                "right": {"open":true,"size":360,"tabIds":[],"activeTabId":null},
                "bottom": {"open":false,"size":240,"tabIds":[],"activeTabId":null}
            },
            "tabs": {}, "popouts": {}
        }"#;
        assert!(serde_json::from_str::<WorkspaceState>(json).is_err());
    }

    fn bounds(width: i64, height: i64) -> WindowBounds {
        WindowBounds {
            x: 0,
            y: 0,
            width,
            height,
        }
    }

    fn populated() -> WorkspaceState {
        let mut state = grouped_workspace("chat");
        state.tabs.insert(
            "property".to_owned(),
            TabRecord {
                id: "property".to_owned(),
                plugin: "properties".to_owned(),
                title: None,
                state: serde_json::json!({"trackIds": [9]}),
            },
        );
        state.popouts.insert(
            "win-tab".to_owned(),
            PopoutWindowState {
                window_id: "win-tab".to_owned(),
                kind: PopoutWindowKind::Tab,
                tab_id: Some("property".to_owned()),
                origin_dock: DockZoneId::Right,
                bounds: Some(bounds(400, 300)),
            },
        );
        state.popouts.insert(
            "win-bottom".to_owned(),
            PopoutWindowState {
                window_id: "win-bottom".to_owned(),
                kind: PopoutWindowKind::BottomDock,
                tab_id: None,
                origin_dock: DockZoneId::Bottom,
                bounds: None,
            },
        );
        state.bottom_dock_popped_out_window_id = Some("win-bottom".to_owned());
        state.active_worklist_id = Some(1);
        state.main_window_bounds = Some(bounds(320, 260));
        state
    }

    fn assert_invalid(token: &str, mutate: impl FnOnce(&mut WorkspaceState)) {
        let mut state = populated();
        mutate(&mut state);
        let err = state.validate().expect_err(token).to_string();
        assert!(err.contains(token), "{err}");
    }

    #[test]
    fn default_and_populated_workspaces_validate() {
        assert!(WorkspaceState::default().validate().is_ok());
        let mut edges = populated();
        edges.docks.left.size = 140;
        edges.docks.right.size = 900;
        edges.docks.bottom.size = 140;
        edges.validate().expect("edge sizes");
    }

    #[test]
    fn validate_rejects_every_broken_invariant() {
        assert_invalid("dock size", |state| state.docks.left.size = 139);
        assert_invalid("dock size", |state| state.docks.right.size = 901);
        assert_invalid("dock size", |state| state.docks.bottom.size = 0);
        assert_invalid("window bounds", |state| {
            state.main_window_bounds = Some(bounds(319, 260));
        });
        assert_invalid("window bounds", |state| {
            state.main_window_bounds = Some(bounds(320, 259));
        });
        assert_invalid("window bounds", |state| {
            state.popouts.get_mut("win-tab").unwrap().bounds = Some(bounds(100, 100));
        });
        assert_invalid("active_worklist_id", |state| {
            state.active_worklist_id = Some(0);
        });
        assert_invalid("active_worklist_id", |state| {
            state.active_worklist_id = Some(-4);
        });
        assert_invalid("tab id mismatch", |state| {
            state.tabs.get_mut("tab").unwrap().id = "other".to_owned();
        });
        assert_invalid("empty tab key", |state| {
            let tab = state.tabs.get("tab").unwrap().clone();
            state.tabs.insert(String::new(), tab);
        });
        assert_invalid("missing dock tab", |state| {
            state.tabs.remove("tab");
        });
        assert_invalid("has no dock group or popout", |state| {
            state.docks.remove("tab").unwrap();
        });
        assert_invalid("duplicate dock tab", |state| {
            let Some(crate::DockNode::Group { tab_ids, .. }) = &mut state.docks.right.root else {
                panic!("expected group");
            };
            tab_ids.push("tab".to_owned());
        });
        assert_invalid("active group", |state| {
            state.docks.right.active_group_id = Some("missing".to_owned());
        });
        assert_invalid("popout window_id", |state| {
            state.popouts.get_mut("win-tab").unwrap().window_id = "other".to_owned();
        });
        assert_invalid("empty popout key", |state| {
            state.popouts.insert(
                String::new(),
                PopoutWindowState {
                    window_id: String::new(),
                    kind: PopoutWindowKind::BottomDock,
                    tab_id: None,
                    origin_dock: DockZoneId::Bottom,
                    bounds: None,
                },
            );
        });
        assert_invalid("popout tab_id", |state| {
            state.popouts.get_mut("win-tab").unwrap().tab_id = None;
        });
        assert_invalid("popout tab_id", |state| {
            state.popouts.get_mut("win-tab").unwrap().tab_id = Some(String::new());
        });
        assert_invalid("missing popout tab", |state| {
            state.popouts.get_mut("win-tab").unwrap().tab_id = Some("gone".to_owned());
        });
        assert_invalid("duplicate popout tab", |state| {
            state.popouts.insert(
                "win-tab-2".to_owned(),
                PopoutWindowState {
                    window_id: "win-tab-2".to_owned(),
                    kind: PopoutWindowKind::Tab,
                    tab_id: Some("property".to_owned()),
                    origin_dock: DockZoneId::Left,
                    bounds: None,
                },
            );
        });
        assert_invalid("bottom dock tab_id", |state| {
            state.popouts.get_mut("win-bottom").unwrap().tab_id = Some("tab".to_owned());
        });
        assert_invalid("missing its workspace reference", |state| {
            state.bottom_dock_popped_out_window_id = None;
        });
        assert_invalid("bottom_dock_popped_out_window_id", |state| {
            state.bottom_dock_popped_out_window_id = Some(String::new());
        });
        assert_invalid("bottom_dock_popped_out_window_id", |state| {
            state.bottom_dock_popped_out_window_id = Some("missing-window".to_owned());
        });
        assert_invalid("bottom_dock_popped_out_window_id", |state| {
            state.bottom_dock_popped_out_window_id = Some("win-tab".to_owned());
        });
    }

    #[test]
    fn lenient_deserialize_succeeds_before_validate_rejects() {
        let mut value = serde_json::to_value(WorkspaceState::default()).unwrap();
        value["docks"]["left"]["size"] = serde_json::json!(10);
        let state: WorkspaceState = serde_json::from_value(value).expect("lenient deserialize");
        assert_eq!(state.docks.left.size, 10);
        assert!(state.validate().is_err());
    }
}
