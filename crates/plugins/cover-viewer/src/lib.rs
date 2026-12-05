#![forbid(unsafe_code)]
//! Built-in viewer for the playing track's cover or a fixed selection of tracks.

use std::rc::Rc;

use gpui_kit::assets::IconName;
use gpui_kit::{AnyView, App, AppContext, Pixels, SharedString, Window, px, size};
use rv_core::{DockZoneId, SPACE_32, TabRecord, dedup_ids};
use rv_plugin_api::{
    CommandContribution, Invocation, MenuContribution, MenuGroup, MenuItemAction, NewTab, Plugin,
    PluginCategory, PluginHost, PluginManifest, decode_state, encode_state, track_set_key,
};
use serde::{Deserialize, Serialize};

mod gallery;
mod view;

const ID: &str = "cover-viewer";
const MIN_WIDTH: Pixels = px(SPACE_32 * 6.);
const MIN_HEIGHT: Pixels = px(SPACE_32 * 5.);

#[derive(Debug, Deserialize, Serialize)]
#[serde(default)]
struct CoverViewerState {
    follow: bool,
    track_ids: Vec<i64>,
    zoom: f32,
    pan: (f32, f32),
}

impl Default for CoverViewerState {
    fn default() -> Self {
        Self {
            follow: false,
            track_ids: Vec::new(),
            zoom: 1.,
            pan: (0., 0.),
        }
    }
}

struct CoverViewer(PluginManifest);

/// Create the built-in cover viewer plugin.
pub fn plugin() -> Rc<dyn Plugin> {
    Rc::new(CoverViewer(PluginManifest {
        id: ID,
        name_key: "coverViewer.name",
        icon: IconName::Image,
        category: PluginCategory::View,
        new_tab_command: Some("open"),
        default_zone: DockZoneId::Right,
        min_size: size(MIN_WIDTH, MIN_HEIGHT),
        menu_items: vec![MenuContribution {
            id: "view",
            group: MenuGroup::View,
            order: 10,
            label_key: |_| "coverViewer.menu.view",
            enabled: |context| context.row_has_cover,
            action: MenuItemAction::Command("view"),
        }],
        commands: vec![CommandContribution {
            id: "open",
            label_key: "coverViewer.command.open",
            keywords: &["cover", "artwork"],
            shortcuts: &[],
            native_menu: None,
            needs_selection: false,
        }],
        settings_pages: vec![],
    }))
}

impl Plugin for CoverViewer {
    fn manifest(&self) -> &PluginManifest {
        &self.0
    }

    fn create_view(
        &self,
        tab_id: SharedString,
        host: PluginHost,
        _: &mut Window,
        cx: &mut App,
    ) -> AnyView {
        cx.new(|cx| view::CoverViewerView::new(tab_id, host, cx))
            .into()
    }

    fn tab_subject_changed(&self, previous: &TabRecord, current: &TabRecord) -> bool {
        let previous: CoverViewerState = decode_state(&previous.state);
        let current: CoverViewerState = decode_state(&current.state);
        previous.follow != current.follow || previous.track_ids != current.track_ids
    }

    fn run_command(&self, command: &str, invocation: Invocation, host: &PluginHost, cx: &mut App) {
        let mut state = CoverViewerState::default();
        let (existing, title) = match command {
            "open" => {
                state.follow = true;
                (
                    host.find_tab::<CoverViewerState>(ID, cx, |tab| tab.follow),
                    Some(host.t("coverViewer.tab.following", cx)),
                )
            }
            "view" if !invocation.track_ids.is_empty() => {
                let key = track_set_key(&invocation.track_ids);
                state.track_ids = dedup_ids(&invocation.track_ids);
                (
                    host.find_tab::<CoverViewerState>(ID, cx, |tab| {
                        !tab.follow && track_set_key(&tab.track_ids) == key
                    }),
                    (key.len() > 1).then(|| gallery_title(host, key.len(), cx)),
                )
            }
            _ => return,
        };
        if let Some(id) = existing {
            host.services().focus_tab(&id, cx);
        } else {
            host.services().open_tab(
                ID,
                NewTab {
                    title,
                    state: encode_state(&state),
                    zone: None,
                },
                cx,
            );
        }
    }
}

fn gallery_title(host: &PluginHost, count: usize, cx: &App) -> String {
    rv_i18n::t_args(
        host.services().locale(cx),
        "coverViewer.tab.count",
        &[("count", &count.to_string())],
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use rv_plugin_api::{MenuContext, decode_state};

    #[test]
    fn default_state_fits_and_round_trips_selection_and_transform() {
        assert_eq!(CoverViewerState::default().zoom, 1.);
        let state = CoverViewerState {
            follow: false,
            track_ids: vec![7, 9],
            zoom: 2.2,
            pan: (4., -5.),
        };
        let restored: CoverViewerState = decode_state(&encode_state(&state));
        assert!(!restored.follow);
        assert_eq!(restored.track_ids, [7, 9]);
        assert_eq!(restored.zoom, 2.2);
        assert_eq!(restored.pan, (4., -5.));
    }

    #[test]
    fn menu_uses_the_clicked_rows_cover_for_mixed_selection() {
        let plugin = plugin();
        let enabled = plugin.manifest().menu_items[0].enabled;
        let mut context = MenuContext {
            track_ids: vec![7, 9],
            worklist_id: None,
            row_has_cover: false,
        };
        assert!(!enabled(&context));
        context.row_has_cover = true;
        assert!(enabled(&context));
    }
}
