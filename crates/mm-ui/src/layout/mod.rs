//! Shell chrome: title bar, worklist tabs, command palette, footer, and resize handles.

pub(crate) mod client_caption_controls;
mod command_center;
mod panel_resize_handle;
mod playback_progress;
mod project_tabs_bar;
pub(crate) mod toast_overlay;
mod top_titlebar;
mod unified_footer;

pub use command_center::CommandCenter;
pub(crate) use panel_resize_handle::DOCK_RESIZE_HANDLE_THICKNESS;
pub use panel_resize_handle::{PanelResizeHandle, ResizeEdge};
pub use playback_progress::PlaybackProgressView;
pub use project_tabs_bar::{
    ClearWorklistDialog, ProjectTabsBar, TrackDragPayload, WorklistActionsMenu,
    WorklistTabDragPayload,
};
pub use top_titlebar::TopTitlebar;
pub use unified_footer::UnifiedFooter;

#[cfg(test)]
pub(crate) use panel_resize_handle::resize_key_delta;
#[cfg(test)]
pub(crate) use unified_footer::{format_clock, volume_icon};
