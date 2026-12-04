#![forbid(unsafe_code)]
//! Built-in real-time oscilloscope and X-Y stereo vectorscope plugin.

use std::rc::Rc;

use gpui_kit::assets::IconName;
use gpui_kit::{AnyView, App, AppContext, Pixels, SharedString, Window, px, size};
use mm_core::{DockZoneId, SPACE_32};
use mm_plugin_api::{
    CommandContribution, Invocation, NewTab, Plugin, PluginCategory, PluginHost, PluginManifest,
    encode_state,
};

mod render;
pub mod state;
mod view;

pub use state::OscilloscopeState;
pub use view::OscilloscopeView;

const ID: &str = "oscilloscope";
const MIN_WIDTH: Pixels = px(SPACE_32 * 6.);
const MIN_HEIGHT: Pixels = px(SPACE_32 * 4.);

struct Oscilloscope(PluginManifest);

/// Create the built-in oscilloscope plugin.
pub fn plugin() -> Rc<dyn Plugin> {
    Rc::new(Oscilloscope(PluginManifest {
        id: ID,
        name_key: "oscilloscope.name",
        icon: IconName::Activity,
        category: PluginCategory::Analyze,
        new_tab_command: Some("open"),
        default_zone: DockZoneId::Bottom,
        min_size: size(MIN_WIDTH, MIN_HEIGHT),
        menu_items: vec![],
        commands: vec![CommandContribution {
            id: "open",
            label_key: "oscilloscope.command.open",
            keywords: &[
                "oscilloscope",
                "scope",
                "waveform",
                "phase",
                "vectorscope",
                "xy",
            ],
            shortcuts: &[],
            native_menu: None,
            needs_selection: false,
        }],
        settings_pages: vec![],
    }))
}

impl Plugin for Oscilloscope {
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
        cx.new(|cx| view::OscilloscopeView::new(tab_id, host, cx))
            .into()
    }

    fn run_command(&self, command: &str, _: Invocation, host: &PluginHost, cx: &mut App) {
        if command != "open" {
            return;
        }
        // Every invocation opens a fresh, independent tab so configs can sit side by side.
        host.services().open_tab(
            ID,
            NewTab {
                title: None,
                state: encode_state(&OscilloscopeState::default()),
                zone: None,
            },
            cx,
        );
    }
}

#[cfg(any(test, feature = "test-support"))]
pub mod test_support {
    pub use crate::state::{OscilloscopeState, ScopeLineWidth, ScopeViewMode};
    pub use crate::view::OscilloscopeView;
}
