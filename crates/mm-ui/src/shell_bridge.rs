//! Desktop shell hooks and the commands they hand to the GPUI workbench.
//!
//! Shell commands enter the UI through [`apply_shell_command`]. Viewer and
//! locate requests use AppService's event stream.

use std::path::PathBuf;

use gpui_kit::{App, Entity};
use mm_app::{DesktopShellHooks, ProductionDesktopShellHooks};
use mm_core::{OpenImageViewerInput, OpenPopoutInput, WorkspaceState};

use crate::state::WorkbenchState;

/// One shell operation waiting for the GPUI thread.
#[derive(Debug)]
pub enum ShellCommand {
    QuitRequested(String),
    QuitAck(String),
    ConfirmQuit(String, bool),
    OpenPopout(OpenPopoutInput),
    DockBack(String),
    ClosePopout(String),
    SyncWorkspace(Box<WorkspaceState>, String),
    OpenImageViewer(OpenImageViewerInput),
    CloseImageViewer,
    LocateTrack(i64, Option<i64>),
}

/// Production OS hooks plus a channel into the GPUI workbench.
#[derive(Debug)]
pub struct GpuiDesktopShellHooks {
    production: ProductionDesktopShellHooks,
    tx: futures::channel::mpsc::UnboundedSender<ShellCommand>,
}

impl GpuiDesktopShellHooks {
    /// Pair the hooks with the receiver the process drains on the GPUI thread.
    pub fn new() -> (
        Self,
        futures::channel::mpsc::UnboundedReceiver<ShellCommand>,
    ) {
        let (tx, rx) = futures::channel::mpsc::unbounded();
        (
            Self {
                production: ProductionDesktopShellHooks::default(),
                tx,
            },
            rx,
        )
    }
}

impl DesktopShellHooks for GpuiDesktopShellHooks {
    fn reveal_in_file_manager(
        &self,
        path: &std::path::Path,
    ) -> Result<(), mm_core::RpcErrorPayload> {
        self.production.reveal_in_file_manager(path)
    }

    fn open_external_url(&self, url: &str) -> Result<(), mm_core::RpcErrorPayload> {
        self.production.open_external_url(url)
    }

    fn on_quit_requested(&self, request_id: &str) {
        let _ = self
            .tx
            .unbounded_send(ShellCommand::QuitRequested(request_id.to_owned()));
    }

    fn on_quit_ack(&self, request_id: &str) {
        let _ = self
            .tx
            .unbounded_send(ShellCommand::QuitAck(request_id.to_owned()));
    }

    fn on_confirm_quit(&self, request_id: &str, allow: bool) {
        let _ = self
            .tx
            .unbounded_send(ShellCommand::ConfirmQuit(request_id.to_owned(), allow));
    }

    fn open_popout(&self, params: &OpenPopoutInput) -> Result<(), mm_core::RpcErrorPayload> {
        let _ = self
            .tx
            .unbounded_send(ShellCommand::OpenPopout(params.clone()));
        Ok(())
    }

    fn dock_back(&self, window_id: &str) -> Result<(), mm_core::RpcErrorPayload> {
        let _ = self
            .tx
            .unbounded_send(ShellCommand::DockBack(window_id.to_owned()));
        Ok(())
    }

    fn close_popout(&self, window_id: &str) -> Result<(), mm_core::RpcErrorPayload> {
        let _ = self
            .tx
            .unbounded_send(ShellCommand::ClosePopout(window_id.to_owned()));
        Ok(())
    }

    fn sync_workspace(
        &self,
        workspace: &WorkspaceState,
        sender_window_id: &str,
    ) -> Result<(), mm_core::RpcErrorPayload> {
        let _ = self.tx.unbounded_send(ShellCommand::SyncWorkspace(
            Box::new(workspace.clone()),
            sender_window_id.to_owned(),
        ));
        Ok(())
    }

    fn open_image_viewer(
        &self,
        input: &OpenImageViewerInput,
    ) -> Result<mm_core::OpenedResult, mm_core::RpcErrorPayload> {
        // AppService emits ImageViewerShow/Hide after these hooks return.
        Ok(mm_core::OpenedResult {
            opened: crate::state::viewer_source_allowed(&input.src),
        })
    }

    fn close_image_viewer(&self) -> Result<(), mm_core::RpcErrorPayload> {
        Ok(())
    }

    fn locate_track(
        &self,
        _track_id: i64,
        _worklist_id: Option<i64>,
    ) -> Result<(), mm_core::RpcErrorPayload> {
        // AppService emits WindowsLocateTrack after the hook returns.
        Ok(())
    }
}

/// Apply one shell command. Callers must not invoke the hook that enqueued it.
pub fn apply_shell_command(command: ShellCommand, state: &Entity<WorkbenchState>, cx: &mut App) {
    match command {
        ShellCommand::QuitRequested(id) => {
            state.update(cx, |state, cx| {
                state.handle_quit_requested_from_shell(id, cx);
            });
        }
        ShellCommand::OpenPopout(params) => {
            let _ = crate::app::open_popout_window(state.clone(), params.window_id, cx);
        }
        ShellCommand::DockBack(window_id) => {
            state.update(cx, |state, cx| {
                state.dock_back_popout(window_id, cx);
            });
            crate::app::reconcile_shell_windows(state, cx);
            crate::app::focus_main_window(cx);
        }
        ShellCommand::ClosePopout(window_id) => {
            state.update(cx, |state, cx| {
                state.close_popout(window_id, cx);
            });
            crate::app::reconcile_shell_windows(state, cx);
        }
        ShellCommand::SyncWorkspace(workspace, sender) => {
            state.update(cx, |state, cx| {
                state.apply_synced_workspace(*workspace, &sender, cx);
            });
            crate::app::reconcile_shell_windows(state, cx);
        }
        ShellCommand::OpenImageViewer(input) => {
            state.update(cx, |state, cx| {
                state.open_image_viewer_from_shell(input, cx);
            });
            crate::app::reconcile_shell_windows(state, cx);
        }
        ShellCommand::CloseImageViewer => {
            state.update(cx, |state, cx| state.close_image_viewer_from_shell(cx));
            crate::app::reconcile_shell_windows(state, cx);
        }
        ShellCommand::LocateTrack(track_id, worklist_id) => {
            state.update(cx, |state, cx| {
                state.locate_track_from_shell(track_id, worklist_id, cx);
            });
            crate::app::focus_main_window(cx);
        }
        ShellCommand::QuitAck(id) => {
            tracing::debug!(request_id = %id, "quit acknowledged");
        }
        ShellCommand::ConfirmQuit(id, allow) => {
            state.update(cx, |state, cx| {
                state.handle_confirm_quit_from_shell(&id, allow, cx);
            });
        }
    }
}

/// `MM_DATA_DIR`, or the platform directory with the legacy `library.db` fallback.
pub fn resolve_data_dir() -> PathBuf {
    resolve_data_dir_with(std::env::var_os("MM_DATA_DIR"), platform_data_dir())
}

/// Resolve the data directory from an explicit env value and a platform base.
///
/// A non-empty `env_dir` wins. Otherwise the target is `base/music-manage-data`,
/// unless that directory is missing and `base/library.db` already exists.
pub fn resolve_data_dir_with(env_dir: Option<std::ffi::OsString>, base: PathBuf) -> PathBuf {
    if let Some(dir) = env_dir.filter(|dir| !dir.is_empty()) {
        return PathBuf::from(dir);
    }
    let target = base.join("music-manage-data");
    if !target.exists() && base.join("library.db").exists() {
        base
    } else {
        target
    }
}

#[cfg(target_os = "macos")]
fn platform_data_dir() -> PathBuf {
    home_dir().join("Library/Application Support/music-manage")
}

#[cfg(target_os = "windows")]
fn platform_data_dir() -> PathBuf {
    if let Some(appdata) = std::env::var_os("APPDATA").filter(|value| !value.is_empty()) {
        return PathBuf::from(appdata).join("music-manage");
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA").filter(|value| !value.is_empty()) {
        return PathBuf::from(local).join("music-manage");
    }
    PathBuf::from("music-manage")
}

#[cfg(all(unix, not(target_os = "macos")))]
fn platform_data_dir() -> PathBuf {
    if let Some(xdg) = std::env::var_os("XDG_DATA_HOME").filter(|value| !value.is_empty()) {
        return PathBuf::from(xdg).join("music-manage");
    }
    home_dir().join(".local/share/music-manage")
}

// Only the macOS and Linux data-directory paths call this; Windows resolves APPDATA instead.
#[cfg(not(target_os = "windows"))]
fn home_dir() -> PathBuf {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}
