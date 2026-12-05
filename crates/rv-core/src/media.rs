//! Playback, cover/audio resolution, diagnostics, and app commands.

use crate::health::RpcErrorPayload;
use crate::ids::{FrontendLogLevel, LogLevel};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayableInfo {
    pub track_id: i64,
    pub container: String,
    pub codec: String,
    #[serde(deserialize_with = "Option::deserialize")]
    pub mime: Option<String>,
    #[serde(deserialize_with = "Option::deserialize")]
    pub direct_url: Option<String>,
    #[serde(deserialize_with = "Option::deserialize")]
    pub transcode_url: Option<String>,
    pub duration_ms: i64,
    #[serde(deserialize_with = "Option::deserialize")]
    pub cue_start_ms: Option<i64>,
    #[serde(deserialize_with = "Option::deserialize")]
    pub cue_end_ms: Option<i64>,
    #[serde(deserialize_with = "Option::deserialize")]
    pub unplayable: Option<RpcErrorPayload>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CacheStatus {
    pub bytes: i64,
    pub files: i64,
    pub limit_bytes: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedCover {
    pub file_path: String,
    pub mime: String,
    pub version: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedAudio {
    pub file_path: String,
    pub mime: String,
    pub container: String,
    pub codec: String,
    #[serde(deserialize_with = "Option::deserialize")]
    pub cue_start_ms: Option<i64>,
    #[serde(deserialize_with = "Option::deserialize")]
    pub cue_end_ms: Option<i64>,
    pub duration_ms: i64,
    pub size_bytes: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FrontendLogEntry {
    pub level: FrontendLogLevel,
    #[serde(deserialize_with = "crate::wire::bounded_string::<1, 128, _>")]
    pub source: String,
    #[serde(deserialize_with = "crate::wire::bounded_string::<1, 4096, _>")]
    pub message: String,
    #[serde(deserialize_with = "crate::wire::nullable_log_detail")]
    pub detail: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LogsStatus {
    pub dir: String,
    pub retention_days: i64,
    pub file_count: i64,
    pub total_bytes: i64,
    pub log_level: LogLevel,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiagnosticsExport {
    pub path: String,
    pub size_bytes: i64,
    pub log_file_count: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct OkResult {
    #[serde(deserialize_with = "crate::wire::literal_true")]
    pub ok: bool,
}

impl OkResult {
    pub const OK: Self = Self { ok: true };
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuitGuardState {
    pub active: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuitAckParams {
    pub request_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfirmQuitParams {
    pub request_id: String,
    pub allow: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct EmptyParams {}
