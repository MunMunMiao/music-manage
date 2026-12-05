#![forbid(unsafe_code)]
//! Desktop application service.
//!
//! [`AppService`] owns the library database, playback, secrets, agent, and the
//! shell hooks the GPUI process uses. [`AppService::dispatch`] covers every
//! method in [`rv_core::RPC_METHODS`].

mod dispatch;
mod error;
mod logging;
mod lyrics_ops;
mod media_ops;
mod service;
mod shell;
mod spectrogram_ops;
mod transport;
mod ui_ops;
mod validate;
mod worklist_ops;

#[cfg(test)]
mod tests;

pub use error::{AppError, map_domain_error_to_rpc, redact_rpc_payload};
pub use logging::init_tracing;
pub use media_ops::{AppMediaOps, MediaOperation, MediaPhase, MediaProgress};
pub use rv_media::lyrics::{
    LyricsKind, LyricsPluginSettings, LyricsReadSource, LyricsSaveTarget, SaveLyricsResult,
    TrackLyricsSnapshot,
};
pub use service::{AppService, AppServiceConfig, EventBatchGuard, desktop_secret_cipher};
pub use shell::{
    DesktopShellHooks, HeadlessDesktopShellHooks, HeadlessShellLog, PopoutOpenParams,
    PopoutWindowHandle, PopoutWindowHooks, PopoutWindowManager, PopoutWindowManagerDeps,
    ProductionDesktopShellHooks, QuitGuard, apply_dock_back_to_workspace,
    dispatch_external_auth_url_with, is_safe_external_url,
};
pub use transport::PlayerTransport;

/// Crate name marker so the workspace member links its dependencies.
pub const CRATE_NAME: &str = "mm-app";
