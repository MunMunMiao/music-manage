//! Workbench entity: library, playback, docks, and the async bridges into GPUI.
//!
//! `WorkbenchState` is defined here; its behaviour is split by concern into the
//! submodules below, each adding its own `impl WorkbenchState` block.

mod clipboard;
mod close_confirm;
mod cover_images;
mod dock_layout;
mod docks;
mod events;
mod image_viewer;
mod import;
mod library_cache;
mod library_query;
mod menu_commands;
mod modal_stack;
mod models;
mod playback_queue;
mod player;
mod popouts;
mod preferences;
mod selection_slice;
mod settings_writes;
mod toasts;
mod track_queries;
mod track_reload;
mod worklists;

pub(crate) use clipboard::OrderCommit;
pub(crate) use close_confirm::dirty_tab_close_dialog;
pub use cover_images::CoverTick;
pub(crate) use cover_images::viewer_source_allowed;
use cover_images::{
    CachedCover, CachedThumb, CoverCacheStore, CoverKey, decode_cover_full_and_thumb,
    decode_inline_image, inline_image_payload, media_cover_request, read_verified_cover_bytes,
};
pub(crate) use dock_layout::SplitDrag;
pub(crate) use dock_layout::resolve_workbench_dock_widths;
pub use dock_layout::{DockLayoutSlice, ResizeDrag};
use dock_layout::{SharedViewport, preferred_dock_size};
pub use docks::localized_tab_title;
use docks::sanitize_workspace;
pub(crate) use docks::{active_group_placement, split_placement};
pub(crate) use modal_stack::Modal;
#[cfg(test)]
pub(crate) use modal_stack::SEARCH_DEBOUNCE;
use models::ImportRetry;
pub use models::{
    CommandCenterMode, ImageViewerModel, ImportDialogMode, ImportDialogModel,
    PlaylistHistoryBucket, QuitGuardUi, SettingsTab, Toast, TrackClipboard, TrackClipboardMode,
    TrackSelectMode, WorklistDraftRequest,
};
pub use player::PlaybackTick;
use player::{PlaybackClock, PlaybackPosition};
use popouts::PoppedTabPosition;
pub(crate) use rv_core::{I64Map, I64Set, i64_map_with_capacity, i64_set_with_capacity};
pub use selection_slice::TrackSelectionSlice;
#[cfg(test)]
pub(crate) use settings_writes::WORKSPACE_PERSIST_DEBOUNCE;
use toasts::RetryToastTimer;
use track_queries::{
    default_worklist_id, empty_overview, empty_summary, get_track_row, load_track_query,
    query_playing_track, query_tracks_for_table,
};
use track_reload::{LocateTrack, PreparedPage, ReloadPlan, TrackReload};

use crate::menu;
use crate::plugins::{PluginRegistry, WorkbenchHost, builtin_plugins};
use futures::StreamExt;
use gpui_kit::{
    AnyWindowHandle, AppContext, Context, Entity, Pixels, Point, RenderImage, Task, WeakEntity,
};
use rv_app::{AppService, apply_dock_back_to_workspace};
use rv_audio::{AudioTrackSource, PlayerQueueItem, PlayerStateSnapshot, PlayerStatus};
use rv_core::{
    AddPathsParams, AppSettings, AttentionReason, BackendEvent, ColumnId, DockZoneId,
    LibraryFilters, LibraryPage, LibraryQuery, LibraryRootRow, LibraryView, OpenImageViewerInput,
    OpenPopoutInput, Overview, PlaybackMode, PopoutWindowKind, PopoutWindowState, ScanReport,
    SelectionSummary, SettingsPatch, SettingsResetParams, SortDir, SortField, SortSpec,
    SyncWorkspaceParams, ThemePreference, TrackIdsParams, TrackRow, ViewCounts, WorklistIdParams,
    WorklistSummary, WorklistTracksParams, WorkspaceState, current_platform,
};
use rv_db::{FTS_MIN_CHARS, MAX_QUERY_LIMIT, MAX_TABLE_QUERY_LIMIT, TrackQueryOptions};
use rv_i18n::{self, ApplicationMenuState};
use rv_plugin_api::HostEventBus;
use rv_ui_kit::components::ToastTone;
use rv_ui_kit::theme::{self, MonoTheme};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::future::Future;
use std::path::Path;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::{broadcast, mpsc};
use uuid::Uuid;

type PlayerCommand = Box<dyn FnOnce(&AppService) + Send>;
#[cfg(test)]
type ImportGate = (
    std::sync::mpsc::Sender<()>,
    tokio::sync::oneshot::Receiver<()>,
);

/// Desktop workbench state. Every mutating method notifies GPUI.
pub struct WorkbenchState {
    app: Arc<AppService>,
    tokio: tokio::runtime::Handle,
    settings: AppSettings,
    system_dark: bool,
    mono: MonoTheme,
    workspace: WorkspaceState,
    window_displays: HashMap<String, crate::app::WindowDisplayRecord>,
    popout_positions: HashMap<String, PoppedTabPosition>,
    popout_rollback_focus: HashMap<String, String>,
    /// The popout-positions sidecar as read at startup, consumed by `prepare_popout_restore`.
    stored_popout_positions: HashMap<String, PoppedTabPosition>,
    worklists: Vec<WorklistSummary>,
    query: LibraryQuery,
    tracks_page: LibraryPage,
    tracks_revision: u64,
    track_row_ids: Arc<[i64]>,
    track_row_index: Arc<I64Map<usize>>,
    tracks_worklist_id: Option<i64>,
    tracks_query: Option<LibraryQuery>,
    tracks_error: Option<String>,
    tracks_loading: bool,
    track_query_revision: u64,
    locate_request_revision: u64,
    locate_request: Option<LocateTrack>,
    library_reload_pending: bool,
    #[cfg(test)]
    async_track_reloads: bool,
    #[cfg(any(test, feature = "test-support"))]
    next_track_reload_gate: Option<crate::test_support::CompletionGate>,
    view_counts: ViewCounts,
    overview: Overview,
    library_roots: Vec<LibraryRootRow>,
    selected_track_ids: Arc<[i64]>,
    selection_revision: u64,
    selected_track_id_set: Arc<I64Set>,
    active_track_id: Option<i64>,
    selection_anchor: Option<i64>,
    selection_summary: SelectionSummary,
    /// `(selection_revision, library_revision)` the summary was computed for.
    summary_key: (u64, u64),
    selection_summary_task: Option<Task<()>>,
    /// `(worklist, library_revision)` the view counts and overview were fetched for.
    counts_key: Option<(Option<i64>, u64)>,
    search_debounce: Option<Task<()>>,
    library_writes_in_flight: usize,
    order_commits_in_flight: HashSet<i64>,
    /// A worklist-wide change arrived without track ids: compare the playback queue's
    /// worklist summary when the next reload brings the worklist list.
    queue_worklist_check: bool,
    #[cfg(test)]
    track_reloads_started: usize,
    /// `(counts and overview fetched, selection summarized)` by the last reload.
    #[cfg(test)]
    last_reload_plan: (bool, bool),
    /// `(Theme applies, menu rebuilds)` since boot.
    #[cfg(test)]
    appearance_applies: (usize, usize),
    selection_slice: Entity<TrackSelectionSlice>,
    pending_locate_track_id: Option<i64>,
    pending_locate_revision: u64,
    player_snapshot: PlayerStateSnapshot,
    playback_queue_query: Option<LibraryQuery>,
    playing_track: Option<TrackRow>,
    player_commands: mpsc::UnboundedSender<PlayerCommand>,
    pending_player_commands: usize,
    pending_gain_commands: usize,
    playback_revision: u64,
    playback_tick: Entity<PlaybackTick>,
    published_playback_position: Option<(Option<i64>, f64)>,
    playback_clock: Arc<Mutex<PlaybackClock>>,
    #[cfg(test)]
    pub(crate) before_seek_for_test: Option<Box<dyn FnOnce() + Send>>,
    observed_loop_revision: u64,
    position_timer_running: bool,
    #[cfg(test)]
    position_timer_frozen: bool,
    pending_tab_close: Option<close_confirm::PendingTabClose>,
    active_ai_runs: i64,
    active_long_tasks: HashMap<String, usize>,
    quit_guard_request_id: Option<String>,
    quit_confirmed: bool,
    auto_quit_on_confirm: bool,
    settings_open: bool,
    settings_tab: SettingsTab,
    import_dialog: ImportDialogModel,
    import_revision: u64,
    #[cfg(test)]
    import_gate: Option<ImportGate>,
    image_viewer: ImageViewerModel,
    viewer_origin_window: Option<AnyWindowHandle>,
    viewer_revision: u64,
    viewer_image: Option<Arc<RenderImage>>,
    viewer_decode_requested: bool,
    viewer_decoding: bool,
    command_center_open: bool,
    command_center_mode: CommandCenterMode,
    command_center_query: String,
    command_center_suspended_search: Option<String>,
    toasts: Vec<Toast>,
    retry_toast_timers: HashMap<u64, RetryToastTimer>,
    next_toast_id: u64,
    backend_event_revision: u64,
    #[cfg(any(test, feature = "test-support"))]
    last_backend_event: Option<BackendEvent>,
    library_revision: u64,
    library_content_revision: u64,
    covers: CoverCacheStore,
    cover_tick: Entity<CoverTick>,
    dock_layout: Entity<DockLayoutSlice>,
    #[cfg(any(test, feature = "test-support"))]
    pub(crate) mounted_dock_views: crate::dock::MountedDockViews,
    shared_viewport: Arc<SharedViewport>,
    worklist_actions_for: Option<i64>,
    worklist_actions_at: Option<Point<Pixels>>,
    worklist_actions_empty: bool,
    close_latch: bool,
    plugin_services: Rc<WorkbenchHost>,
    plugin_command_origin: Option<(DockZoneId, Option<String>)>,
    context_tab_id: Option<String>,
    focused_group_id: Option<String>,
    context_zone: Option<DockZoneId>,
    worklist_draft: Option<WorklistDraftRequest>,
    draft_revision: u64,
    last_edit_batch_id: Option<i64>,
    track_clipboard: Option<TrackClipboard>,
    playlist_history: HashMap<i64, PlaylistHistoryBucket>,
    viewport: (f64, f64),
    native_dialogs: bool,
    text_editing: u32,
    clear_confirm_worklist_id: Option<i64>,
    /// `(deleted, fallback)` while the active worklist is being deleted: the worklist to show
    /// once it is gone, even if its change is drained before the delete completes.
    delete_fallback: Option<(i64, i64)>,
    worklist_error: Option<String>,
    /// Theme/locale/system-dark inputs last pushed into the gpui-component `Theme`.
    applied_appearance: Option<(ThemePreference, rv_core::Locale, bool)>,
    /// Inputs of the native menu bar last built.
    applied_menu: Option<preferences::MenuInputs>,
    /// The settings writer: queued writes, the applied revision, and the workspace persist.
    settings_sync: settings_writes::SettingsSync,
    sync_events: broadcast::Receiver<BackendEvent>,
    draining_events: bool,
    bridges_started: bool,
}

impl std::fmt::Debug for WorkbenchState {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("WorkbenchState")
            .finish_non_exhaustive()
    }
}

const MAIN_SENDER: &str = "main";

impl WorkbenchState {
    /// Create the shell state and start loading the library.
    pub fn new(
        app: Arc<AppService>,
        tokio: tokio::runtime::Handle,
        cx: &mut Context<Self>,
    ) -> Self {
        Self::new_with_library_loading(app, tokio, cfg!(test), cx)
    }

    /// Create the shell state with explicit control over synchronous vs async initial library load.
    pub fn new_with_library_loading(
        app: Arc<AppService>,
        tokio: tokio::runtime::Handle,
        synchronous: bool,
        cx: &mut Context<Self>,
    ) -> Self {
        if !cx.has_global::<PluginRegistry>() {
            PluginRegistry::install(cx, builtin_plugins());
        }
        let snapshot = app
            .settings_snapshot()
            .unwrap_or_else(|_| rv_core::SettingsSnapshot {
                settings: AppSettings::default(),
                revision: 0,
            });
        let settings_sync = settings_writes::SettingsSync::new(&snapshot);
        let settings = snapshot.settings;
        let system_dark = false;
        let mono = MonoTheme::resolve(settings.theme, system_dark);
        let registry = PluginRegistry::global(cx);
        let workspace = sanitize_workspace(
            if settings.startup.restore_workspace {
                settings.workspace.clone()
            } else {
                WorkspaceState::default()
            },
            registry,
        );
        let sync_events = app.subscribe_events();
        let window_displays = std::fs::read(app.data_dir().join("window-displays.json"))
            .ok()
            .and_then(|bytes| {
                serde_json::from_slice::<HashMap<String, serde_json::Value>>(&bytes).ok()
            })
            .unwrap_or_default()
            .into_iter()
            .filter_map(|(key, value)| {
                serde_json::from_value(value)
                    .ok()
                    .map(|record| (key, record))
            })
            .collect();
        let stored_popout_positions = std::fs::read(app.data_dir().join("popout-positions.json"))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        let player_snapshot = app.transport().state();
        let playback_clock = Arc::new(Mutex::new(PlaybackClock {
            position: PlaybackPosition::from(&player_snapshot),
            loop_revision: 0,
            repositioning: false,
            manual_revision: 0,
            manual_generation: app.transport().playback_generation(),
        }));
        let (player_commands, mut commands) = mpsc::unbounded_channel::<PlayerCommand>();
        let player_app = app.clone();
        tokio.spawn(async move {
            while let Some(command) = commands.recv().await {
                let app = player_app.clone();
                let _ = tokio::task::spawn_blocking(move || command(&app)).await;
            }
        });
        let shared_viewport = Arc::new(SharedViewport::new(1280.0, 820.0));
        let initial_rtl = rv_i18n::is_rtl_locale(settings.locale);
        let dock_layout = cx.new(|_| {
            DockLayoutSlice::from_state(Arc::clone(&shared_viewport), initial_rtl, &workspace)
        });
        let selection_slice = cx.new(|_| TrackSelectionSlice::new(empty_summary()));
        let plugin_services = Rc::new(WorkbenchHost {
            state: cx.weak_entity(),
            events: cx.new(|_| HostEventBus),
            appearance: cx.new(|_| (settings.locale, mono)),
            selection: selection_slice.clone(),
            dock_layout: dock_layout.clone(),
            worklists: cx.new(|_| (workspace.active_worklist_id, Vec::new())),
        });
        let mut state = Self {
            app,
            tokio,
            settings,
            system_dark,
            mono,
            workspace,
            window_displays,
            popout_positions: HashMap::new(),
            popout_rollback_focus: HashMap::new(),
            stored_popout_positions,
            worklists: Vec::new(),
            query: LibraryQuery {
                sort: Some(SortSpec {
                    field: SortField::WorklistPosition,
                    dir: SortDir::Asc,
                }),
                limit: Some(MAX_QUERY_LIMIT),
                ..LibraryQuery::default()
            },
            tracks_page: LibraryPage {
                rows: Vec::new(),
                total: 0,
            },
            tracks_revision: 0,
            track_row_ids: Arc::from([]),
            track_row_index: Arc::new(i64_map_with_capacity(0)),
            tracks_worklist_id: None,
            tracks_query: None,
            tracks_error: None,
            tracks_loading: false,
            track_query_revision: 0,
            locate_request_revision: 0,
            locate_request: None,
            library_reload_pending: true,
            #[cfg(test)]
            async_track_reloads: !synchronous,
            #[cfg(any(test, feature = "test-support"))]
            next_track_reload_gate: None,
            view_counts: ViewCounts {
                all: 0,
                needs_attention: 0,
                recently_added: 0,
                missing: 0,
            },
            overview: empty_overview(),
            library_roots: Vec::new(),
            selected_track_ids: Arc::from([]),
            selection_revision: 0,
            selected_track_id_set: Arc::new(i64_set_with_capacity(0)),
            active_track_id: None,
            selection_anchor: None,
            selection_summary: empty_summary(),
            summary_key: (0, 0),
            selection_summary_task: None,
            counts_key: None,
            search_debounce: None,
            library_writes_in_flight: 0,
            order_commits_in_flight: HashSet::new(),
            queue_worklist_check: false,
            #[cfg(test)]
            track_reloads_started: 0,
            #[cfg(test)]
            last_reload_plan: (false, false),
            #[cfg(test)]
            appearance_applies: (0, 0),
            selection_slice,
            pending_locate_track_id: None,
            pending_locate_revision: 0,
            player_snapshot,
            playback_queue_query: None,
            playing_track: None,
            player_commands,
            pending_player_commands: 0,
            pending_gain_commands: 0,
            playback_revision: 0,
            playback_tick: cx.new(|_| PlaybackTick(0)),
            published_playback_position: None,
            playback_clock,
            #[cfg(test)]
            before_seek_for_test: None,
            observed_loop_revision: 0,
            position_timer_running: false,
            #[cfg(test)]
            position_timer_frozen: false,
            pending_tab_close: None,
            active_ai_runs: 0,
            active_long_tasks: HashMap::new(),
            quit_guard_request_id: None,
            quit_confirmed: false,
            auto_quit_on_confirm: false,
            settings_open: false,
            settings_tab: SettingsTab::General,
            import_dialog: ImportDialogModel::default(),
            import_revision: 0,
            #[cfg(test)]
            import_gate: None,
            image_viewer: ImageViewerModel::default(),
            viewer_origin_window: None,
            viewer_revision: 0,
            viewer_image: None,
            viewer_decode_requested: false,
            viewer_decoding: false,
            command_center_open: false,
            command_center_mode: CommandCenterMode::Search,
            command_center_query: String::new(),
            command_center_suspended_search: None,
            toasts: Vec::new(),
            retry_toast_timers: HashMap::new(),
            next_toast_id: 1,
            backend_event_revision: 0,
            #[cfg(any(test, feature = "test-support"))]
            last_backend_event: None,
            library_revision: 0,
            library_content_revision: 0,
            covers: CoverCacheStore::default(),
            cover_tick: cx.new(|_| CoverTick(0)),
            dock_layout,
            #[cfg(any(test, feature = "test-support"))]
            mounted_dock_views: Default::default(),
            shared_viewport,
            worklist_actions_for: None,
            worklist_actions_at: None,
            worklist_actions_empty: false,
            close_latch: false,
            plugin_services,
            plugin_command_origin: None,
            context_tab_id: None,
            focused_group_id: None,
            context_zone: None,
            worklist_draft: None,
            draft_revision: 0,
            last_edit_batch_id: None,
            track_clipboard: None,
            playlist_history: HashMap::new(),
            viewport: (1280.0, 820.0),
            native_dialogs: false,
            text_editing: 0,
            clear_confirm_worklist_id: None,
            delete_fallback: None,
            worklist_error: None,
            applied_appearance: None,
            applied_menu: None,
            settings_sync,
            sync_events,
            draining_events: false,
            bridges_started: false,
        };
        state.library_revision = 1;
        cx.observe_self(Self::sync_retry_toast_timers).detach();
        state.sync_quit_guard(cx);
        if cx.has_global::<gpui_kit::component::Theme>() {
            state.reapply_appearance(cx);
        }
        if synchronous {
            state.reload_tracks_silent(cx);
        } else {
            state.reload_tracks_async(cx);
        }
        state
    }
}

/// Marker so the entity type stays named in rustdoc.
pub type WorkbenchEntity = Entity<WorkbenchState>;
