//! Dock zones, tab groups, and popped-out windows.

mod dock_tab_body;
mod drop_zone;
mod group_view;
mod popout_window_view;
mod split_handle;
#[cfg(test)]
mod tests;
mod zone_view;

#[cfg(any(test, feature = "test-support"))]
pub(crate) use dock_tab_body::MountedDockViews;
pub use popout_window_view::PopoutWindowView;
pub(crate) use split_handle::split_handle_sizes;
pub(crate) use zone_view::DockZoneView;

/// Drag payload for moving a dock tab between groups.
#[derive(Clone, Debug)]
pub(crate) struct DockTabDragPayload {
    pub(crate) tab_id: String,
    pub(crate) from_group_id: String,
}
