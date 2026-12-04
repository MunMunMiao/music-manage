use std::fmt;

use gpui_kit::assets::IconName;
use gpui_kit::{App, Pixels, SharedString, Size, px};
use mm_core::{BOTTOM_DOCK_HEIGHT_MIN, DockZoneId, NARROW_DOCK_WIDTH_MIN};

use crate::PluginHost;

/// Default minimum size for a plugin pane in a dock.
pub const DEFAULT_MIN_SIZE: Size<Pixels> = Size {
    width: px(NARROW_DOCK_WIDTH_MIN as f32),
    height: px(BOTTOM_DOCK_HEIGHT_MIN as f32),
};

/// Static declarations used by the host to build plugin entry points.
#[derive(Debug)]
pub struct PluginManifest {
    pub id: &'static str,
    pub name_key: &'static str,
    pub icon: IconName,
    pub category: PluginCategory,
    pub new_tab_command: Option<&'static str>,
    pub default_zone: DockZoneId,
    pub min_size: Size<Pixels>,
    pub menu_items: Vec<MenuContribution>,
    pub commands: Vec<CommandContribution>,
    pub settings_pages: Vec<SettingsPageContribution>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum PluginCategory {
    Edit,
    View,
    Analyze,
    Ai,
    Tool,
}

pub struct MenuContribution {
    pub id: &'static str,
    pub group: MenuGroup,
    pub order: i32,
    pub label_key: fn(&MenuContext) -> &'static str,
    pub enabled: fn(&MenuContext) -> bool,
    pub action: MenuItemAction,
}

impl fmt::Debug for MenuContribution {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("MenuContribution")
            .field("id", &self.id)
            .field("group", &self.group)
            .field("order", &self.order)
            .field("action", &self.action)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum MenuGroup {
    View,
    Edit,
    Process,
}

pub enum MenuItemAction {
    Command(&'static str),
    Submenu(fn(&MenuContext, &PluginHost, &App) -> Vec<SubmenuItem>),
}

impl fmt::Debug for MenuItemAction {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Command(command) => formatter.debug_tuple("Command").field(command).finish(),
            Self::Submenu(_) => formatter.debug_tuple("Submenu").finish_non_exhaustive(),
        }
    }
}

#[derive(Debug)]
pub struct SubmenuItem {
    pub id: SharedString,
    pub label: SharedString,
    pub command: &'static str,
    pub arg: Option<SharedString>,
}

#[derive(Debug)]
pub struct MenuContext {
    pub track_ids: Vec<i64>,
    pub worklist_id: Option<i64>,
    pub row_has_cover: bool,
}

#[derive(Debug)]
pub struct CommandContribution {
    pub id: &'static str,
    pub label_key: &'static str,
    pub keywords: &'static [&'static str],
    pub shortcuts: &'static [Shortcut],
    pub native_menu: Option<NativeMenuSlot>,
    pub needs_selection: bool,
}

#[derive(Debug)]
pub struct Shortcut {
    pub mac: &'static str,
    pub other: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NativeMenuSlot {
    Edit,
}

#[derive(Debug)]
pub struct SettingsPageContribution {
    pub id: &'static str,
    pub label_key: &'static str,
    pub icon: IconName,
}

#[derive(Debug)]
pub struct SettingsSearchContribution {
    pub page_id: &'static str,
    pub item_id: String,
    pub title: String,
    pub subtitle: Option<String>,
    pub keywords: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct Invocation {
    pub track_ids: Vec<i64>,
    pub worklist_id: Option<i64>,
    pub arg: Option<SharedString>,
}
