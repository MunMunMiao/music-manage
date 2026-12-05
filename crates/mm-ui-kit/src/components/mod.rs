//! Monochrome Pro primitives shared by the shell.

pub mod anchored_popover;
pub mod badges;
pub mod breadcrumb;
pub mod button;
pub mod compact_select;
pub mod confirm_dialog;
pub mod context_popup;
pub mod cover_art;
pub mod disclosure;
pub mod empty_state;
pub mod focus_scope;
pub mod inline_confirm;
pub mod menu_row;
pub mod modal_dialog;
pub(crate) mod overlay_layer;
pub mod panel;
pub mod plot_canvas;
pub mod segmented_tabs;
pub mod tabs;
pub mod toast;

pub use anchored_popover::{AnchoredPopover, PopoverAlign};
pub use badges::{AlertBanner, AlertTone, BadgeVariant, MonoTagChip, StatusBadge};
pub use breadcrumb::{Crumb, MonoBreadcrumb};
pub use button::{MonoButton, MonoButtonSize, MonoButtonVariant};
pub use compact_select::{compact_select, compact_select_end};
pub use confirm_dialog::ConfirmDialog;
pub use context_popup::ContextPopup;
pub use cover_art::{CoverArt, CoverSize, cover_placeholder};
pub use disclosure::{Disclosure, DisclosureChevron, disclosure_chevron};
pub use empty_state::{EmptyDensity, EmptyState};
pub use inline_confirm::InlineConfirm;
pub use menu_row::{
    MonoMenuRow, MonoPopupMenuItem, ScrollMenuRow, mono_menu_section_label, mono_menu_separator,
    mono_menu_surface, mono_popup_menu_header, move_menu_focus, scroll_menu_row,
};
pub use modal_dialog::{MODAL_SCRIM, ModalDialog, ModalHeader, drawer_backdrop, modal_scrim};
pub use overlay_layer::dismiss_popup_menu_on_modal;
pub use panel::{FieldLabel, FieldRow, Panel, SectionHeader};
pub use plot_canvas::{
    PlotCanvas, PlotPainter, PlotPoint, PlotPointerEvent, PlotRect, PlotScrollEvent, PlotTextAlign,
};
pub use segmented_tabs::{MonoSegmentedTab, MonoSegmentedTabs};
pub use tabs::{NavTab, NavTabs, strip_tab, tab_strip};
pub use toast::{ToastAction, ToastItem, ToastStack, ToastTone};
