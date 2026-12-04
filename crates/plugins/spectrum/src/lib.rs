#![forbid(unsafe_code)]
//! Built-in real-time FFT spectrum analyzer plugin.

use std::rc::Rc;

use gpui_kit::assets::IconName;
use gpui_kit::{AnyView, App, AppContext, Pixels, SharedString, Window, px, size};
use mm_core::{DockZoneId, SPACE_32};
use mm_plugin_api::{
    CommandContribution, Invocation, NewTab, Plugin, PluginCategory, PluginHost, PluginManifest,
    encode_state,
};

mod render;
mod state;
mod view;

pub use state::{SpectrumDisplayMode, SpectrumState};
pub use view::SpectrumView;

const ID: &str = "spectrum";
const MIN_WIDTH: Pixels = px(SPACE_32 * 6.);
const MIN_HEIGHT: Pixels = px(SPACE_32 * 4.);

struct Spectrum(PluginManifest);

/// Create the built-in spectrum analyzer plugin.
pub fn plugin() -> Rc<dyn Plugin> {
    Rc::new(Spectrum(PluginManifest {
        id: ID,
        name_key: "spectrum.name",
        icon: IconName::AudioLines,
        category: PluginCategory::Analyze,
        new_tab_command: Some("open"),
        default_zone: DockZoneId::Bottom,
        min_size: size(MIN_WIDTH, MIN_HEIGHT),
        menu_items: vec![],
        commands: vec![CommandContribution {
            id: "open",
            label_key: "spectrum.command.open",
            keywords: &["spectrum", "fft", "frequency", "eq", "analyzer"],
            shortcuts: &[],
            native_menu: None,
            needs_selection: false,
        }],
        settings_pages: vec![],
    }))
}

impl Plugin for Spectrum {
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
        cx.new(|cx| view::SpectrumView::new(tab_id, host, cx))
            .into()
    }

    /// Every invocation opens a fresh tab so two spectra can sit side by side with their own
    /// bands, scale and display mode.
    fn run_command(&self, command: &str, _: Invocation, host: &PluginHost, cx: &mut App) {
        if command != "open" {
            return;
        }
        host.services().open_tab(
            ID,
            NewTab {
                title: None,
                state: encode_state(&SpectrumState::default()),
                zone: None,
            },
            cx,
        );
    }
}

#[cfg(any(test, feature = "test-support"))]
pub mod test_support {
    pub use crate::state::{SpectrumDisplayMode, SpectrumState};
    pub use crate::view::SpectrumView;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_matches_the_realtime_analyzer_contract() {
        let plugin = plugin();
        let manifest = plugin.manifest();
        assert_eq!(manifest.id, "spectrum");
        assert_eq!(manifest.name_key, "spectrum.name");
        assert_eq!(manifest.icon, IconName::AudioLines);
        assert_eq!(manifest.category, PluginCategory::Analyze);
        assert_eq!(manifest.new_tab_command, Some("open"));
        assert_eq!(manifest.default_zone, DockZoneId::Bottom);
        assert!(manifest.menu_items.is_empty());
        assert!(manifest.settings_pages.is_empty());
        assert_eq!(manifest.commands.len(), 1);
        assert_eq!(manifest.commands[0].id, "open");
    }
}
