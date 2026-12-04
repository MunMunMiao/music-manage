#![forbid(unsafe_code)]
//! Contracts for built-in plugins and the services their host provides.

use gpui_kit::{AnyView, App, SharedString, Window};
use mm_core::TabRecord;

mod host;
mod manifest;
pub mod pane;
pub mod realtime;
pub mod settings;
mod state;
pub mod tab_store;
pub mod tasks;

pub use host::{CoverLoad, HostEvent, HostEventBus, HostServices, NewTab, NowPlaying, PluginHost};
pub use manifest::{
    CommandContribution, DEFAULT_MIN_SIZE, Invocation, MenuContext, MenuContribution, MenuGroup,
    MenuItemAction, NativeMenuSlot, PluginCategory, PluginManifest, SettingsPageContribution,
    SettingsSearchContribution, Shortcut, SubmenuItem,
};
pub use state::{decode_state, encode_state, track_set_key};

/// A built-in plugin and its entry points for views, commands, and settings.
pub trait Plugin: 'static {
    fn manifest(&self) -> &PluginManifest;

    fn create_view(
        &self,
        tab_id: SharedString,
        host: PluginHost,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyView;

    fn run_command(
        &self,
        _command_id: &str,
        _invocation: Invocation,
        _host: &PluginHost,
        _cx: &mut App,
    ) {
    }

    /// Whether the tab holds unsaved data for its current subject, in the record or in the
    /// plugin's own tab stores. The host keeps no dirty flag: the tab marker, close
    /// confirmation and quit guard ask this each time, mounted or not. Report changes that
    /// only touch a tab store with [`HostServices::drafts_changed`].
    fn has_unsaved_changes(&self, _tab: &TabRecord, _cx: &App) -> bool {
        false
    }

    /// A workspace snapshot from outside this window's tabs is about to install `incoming`.
    /// `previous` is the live record when the tab keeps its subject. The plugin copies unsaved
    /// local data the snapshot would drop into `incoming` and returns `true`, so the host
    /// persists it; it also discards caches of data the snapshot supersedes.
    fn reconcile_replaced_tab(
        &self,
        _previous: Option<&TabRecord>,
        _incoming: &mut TabRecord,
        _cx: &mut App,
    ) -> bool {
        false
    }

    /// Whether a workspace replacement must remount a tab to bind its new subject.
    fn tab_subject_changed(&self, _previous: &TabRecord, _current: &TabRecord) -> bool {
        false
    }

    fn settings_page(
        &self,
        _page_id: &str,
        _host: PluginHost,
        _window: &mut Window,
        _cx: &mut App,
    ) -> Option<AnyView> {
        None
    }

    /// Contribute search entries using the current settings session's page bodies.
    fn settings_search_entries(
        &self,
        _host: &PluginHost,
        _views: &[(&'static str, AnyView)],
        _cx: &App,
    ) -> Vec<SettingsSearchContribution> {
        Vec::new()
    }
}

#[cfg(test)]
mod tests;
