#![forbid(unsafe_code)]
//! Built-in real-time peak and RMS meter plugin.
//!
//! Each tab reads the lock-free `rv_audio::AudioTap` independently, so several peak meters can
//! show different palettes, tap points, ranges and channel layouts side by side.

use std::rc::Rc;

use gpui_kit::assets::IconName;
use gpui_kit::{AnyView, App, AppContext as _, Pixels, SharedString, Window, px, size};
use rv_core::{DockZoneId, SPACE_32};
use rv_plugin_api::{
    CommandContribution, Invocation, NewTab, Plugin, PluginCategory, PluginHost, PluginManifest,
    encode_state,
};

mod render;
mod state;
mod view;

pub use state::{MeterBarStyle, MeterOrientation, PeakMeterState};
pub use view::PeakMeterView;

const ID: &str = "peak-meter";
const MIN_WIDTH: Pixels = px(SPACE_32 * 4.);
const MIN_HEIGHT: Pixels = px(SPACE_32 * 5.);

struct PeakMeterPlugin(PluginManifest);

/// Create the built-in peak-meter plugin.
pub fn plugin() -> Rc<dyn Plugin> {
    Rc::new(PeakMeterPlugin(PluginManifest {
        id: ID,
        name_key: "peakMeter.name",
        icon: IconName::ChartNoAxesColumn,
        category: PluginCategory::Analyze,
        new_tab_command: Some("open"),
        default_zone: DockZoneId::Right,
        min_size: size(MIN_WIDTH, MIN_HEIGHT),
        menu_items: vec![],
        commands: vec![CommandContribution {
            id: "open",
            label_key: "peakMeter.command.open",
            keywords: &["peak", "meter", "vu", "db", "level", "clip"],
            shortcuts: &[],
            native_menu: None,
            needs_selection: false,
        }],
        settings_pages: vec![],
    }))
}

impl Plugin for PeakMeterPlugin {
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
        cx.new(|cx| PeakMeterView::new(tab_id, host, cx)).into()
    }

    fn run_command(&self, command: &str, _: Invocation, host: &PluginHost, cx: &mut App) {
        if command != "open" {
            return;
        }
        // Multi-instance by design: every invocation opens a fresh tab with factory defaults.
        host.services().open_tab(
            ID,
            NewTab {
                title: None,
                state: encode_state(&PeakMeterState::default()),
                zone: None,
            },
            cx,
        );
    }
}

/// Test hooks for the shared `rv-ui` plugin integration tests.
#[cfg(any(test, feature = "test-support"))]
pub mod test_support {
    pub use crate::state::{MeterBarStyle, MeterOrientation, PeakMeterState};
    pub use crate::view::PeakMeterView;
}

#[cfg(test)]
mod tests {
    use super::*;
    use rv_plugin_api::{decode_state, encode_state};

    #[test]
    fn manifest_is_an_autonomous_analyzer_without_row_menu_or_settings() {
        let plugin = plugin();
        let manifest = plugin.manifest();
        assert_eq!(manifest.id, "peak-meter");
        assert_eq!(manifest.category, PluginCategory::Analyze);
        assert_eq!(manifest.new_tab_command, Some("open"));
        assert_eq!(manifest.default_zone, DockZoneId::Right);
        assert!(manifest.menu_items.is_empty());
        assert!(manifest.settings_pages.is_empty());
        assert_eq!(manifest.commands.len(), 1);
        assert_eq!(manifest.commands[0].id, "open");
        assert_eq!(manifest.min_size, size(MIN_WIDTH, MIN_HEIGHT));
    }

    #[test]
    fn open_state_carries_factory_defaults() {
        let state: PeakMeterState = decode_state(&encode_state(&PeakMeterState::default()));
        assert_eq!(state, PeakMeterState::default());
    }
}
