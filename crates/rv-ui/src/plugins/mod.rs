use std::fmt;
use std::rc::Rc;

use gpui_kit::assets::IconName;
use gpui_kit::{App, Global};
use rv_core::TabRecord;
use rv_plugin_api::{CommandContribution, MenuContext, MenuContribution, Plugin};

mod host;

pub(crate) use host::WorkbenchHost;

#[cfg(test)]
mod tests;

pub(crate) struct PluginRegistry {
    plugins: Vec<Rc<dyn Plugin>>,
}

impl fmt::Debug for PluginRegistry {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_list()
            .entries(self.plugins.iter().map(|plugin| plugin.manifest().id))
            .finish()
    }
}

impl Global for PluginRegistry {}

pub(crate) fn builtin_plugins() -> Vec<Rc<dyn Plugin>> {
    vec![
        rv_plugin_chat::plugin(),
        rv_plugin_transcode::plugin(),
        rv_plugin_properties::plugin(),
        rv_plugin_cover_viewer::plugin(),
        rv_plugin_peak_meter::plugin(),
        rv_plugin_spectrum::plugin(),
        rv_plugin_oscilloscope::plugin(),
        rv_plugin_spectrogram::plugin(),
        rv_plugin_lyrics::plugin(),
    ]
}

impl PluginRegistry {
    pub(crate) fn install(cx: &mut App, plugins: Vec<Rc<dyn Plugin>>) {
        cx.set_global(Self { plugins });
    }

    pub(crate) fn global(cx: &App) -> &Self {
        cx.try_global::<Self>()
            .expect("workbench construction installs the plugin registry")
    }

    pub(crate) fn get(&self, id: &str) -> Option<&Rc<dyn Plugin>> {
        self.plugins
            .iter()
            .find(|plugin| plugin.manifest().id == id)
    }

    pub(crate) fn settings_plugins(&self) -> impl Iterator<Item = &Rc<dyn Plugin>> {
        self.plugins
            .iter()
            .filter(|plugin| !plugin.manifest().settings_pages.is_empty())
    }

    pub(crate) fn new_tab_entries(&self) -> Vec<(&'static str, &'static str)> {
        let mut entries: Vec<_> = self
            .plugins
            .iter()
            .filter_map(|plugin| {
                let manifest = plugin.manifest();
                Some((manifest.category, manifest.id, manifest.new_tab_command?))
            })
            .collect();
        entries.sort_by_key(|(category, _, _)| *category);
        entries
            .into_iter()
            .map(|(_, plugin, command)| (plugin, command))
            .collect()
    }

    pub(crate) fn menu_items(&self, _ctx: &MenuContext) -> Vec<(&'static str, &MenuContribution)> {
        let mut entries: Vec<_> = self
            .plugins
            .iter()
            .flat_map(|plugin| {
                let manifest = plugin.manifest();
                manifest.menu_items.iter().map(|item| (manifest.id, item))
            })
            .collect();
        entries.sort_by_key(|(_, item)| (item.group, item.order));
        entries
    }

    pub(crate) fn commands(&self) -> Vec<(&'static str, &CommandContribution)> {
        self.plugins
            .iter()
            .flat_map(|plugin| {
                let manifest = plugin.manifest();
                manifest
                    .commands
                    .iter()
                    .map(|command| (manifest.id, command))
            })
            .collect()
    }

    pub(crate) fn has_unsaved_changes(&self, tab: &TabRecord, cx: &App) -> bool {
        self.get(&tab.plugin)
            .is_some_and(|plugin| plugin.has_unsaved_changes(tab, cx))
    }
}

pub(crate) fn tab_icon(tab: &TabRecord, cx: &App) -> IconName {
    PluginRegistry::global(cx)
        .get(&tab.plugin)
        .map_or(IconName::PanelRight, |plugin| plugin.manifest().icon)
}
