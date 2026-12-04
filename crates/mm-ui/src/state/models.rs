//! Plain UI models owned by the workbench: dialog pages, toasts, clipboard, and viewer state.

use super::*;

/// Settings pages owned by the shell or contributed by a plugin.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsTab {
    General,
    Playback,
    About,
    Plugin {
        plugin: &'static str,
        page: &'static str,
    },
}

impl SettingsTab {
    /// Stable id used by the settings stub and tests.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::General => "general",
            Self::Playback => "playback",
            Self::About => "about",
            Self::Plugin { page, .. } => page,
        }
    }
}

/// How the import dialog asks for paths.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImportDialogMode {
    Folder,
    Files,
    Cue,
}

/// Command palette versus quick-find.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommandCenterMode {
    Search,
    Command,
}

/// How a track-row click changes the selection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrackSelectMode {
    Replace,
    Toggle,
    Range,
}

/// One transient message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Toast {
    pub id: u64,
    pub message: String,
    pub tone: ToastTone,
    pub(crate) action: Option<(String, ImportRetry)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ImportRetry {
    pub(super) paths: Vec<String>,
    pub(super) worklist_id: i64,
    pub(super) mode: ImportDialogMode,
    pub(super) full: bool,
}

/// Inline rename request for the active worklist tab.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WorklistDraftRequest {
    pub worklist_id: i64,
    pub revision: u64,
}

/// Quit dialog model. `request_id` is set only while the dialog is up.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QuitGuardUi {
    pub request_id: Option<String>,
    pub properties_dirty: bool,
    pub active_ai_runs: i64,
    pub active_long_tasks: usize,
    pub active: bool,
}

/// In-window image viewer, plus the flag that keeps the fallback overlay up.
#[derive(Clone, Debug, PartialEq)]
pub struct ImageViewerModel {
    pub open: bool,
    pub src: String,
    pub title: String,
    pub subtitle: Option<String>,
    pub zoom: f32,
    pub pan_x: f32,
    pub pan_y: f32,
    pub use_fallback: bool,
    pub(crate) locale: Option<mm_core::Locale>,
    pub(super) cover_request: Option<CoverKey>,
}

impl Default for ImageViewerModel {
    fn default() -> Self {
        Self {
            open: false,
            src: String::new(),
            title: String::new(),
            subtitle: None,
            zoom: 1.0,
            pan_x: 0.0,
            pan_y: 0.0,
            use_fallback: true,
            locale: None,
            cover_request: None,
        }
    }
}

/// Import dialog fields.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImportDialogModel {
    pub open: bool,
    pub mode: ImportDialogMode,
    pub paths_text: String,
    pub full_rescan: bool,
    pub target_worklist_id: Option<i64>,
    pub scanning: bool,
    pub report: Option<ScanReport>,
    pub error: Option<String>,
}

impl Default for ImportDialogModel {
    fn default() -> Self {
        Self {
            open: false,
            mode: ImportDialogMode::Folder,
            paths_text: String::new(),
            full_rescan: false,
            target_worklist_id: None,
            scanning: false,
            report: None,
            error: None,
        }
    }
}

/// Whether a clipboard payload is copied or cut from a worklist.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrackClipboardMode {
    Copy,
    Cut,
}

/// Tracks waiting to be pasted into a worklist.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrackClipboard {
    pub mode: TrackClipboardMode,
    pub source_worklist_id: i64,
    pub track_ids: Vec<i64>,
}

/// Undo and redo stacks for one worklist's track order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PlaylistHistoryBucket {
    pub past: Vec<Vec<i64>>,
    pub future: Vec<Vec<i64>>,
}
