//! SQLite error types and track write records.
//! Numeric ranges and wire names follow `electron/backend/db/schema.ts`.

use chrono::{SecondsFormat, Utc};
use rv_core::{AttentionReason, RpcErrorCode, RpcErrorPayload, SearchColumn};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const FTS_MIN_CHARS: usize = 3;
pub const MAX_QUERY_LIMIT: i64 = 500;
pub const MAX_TABLE_QUERY_LIMIT: i64 = 100_000;
pub const MAX_SECONDARY_SORTS: usize = 3;

pub const ALL_ATTENTION_REASONS: [AttentionReason; 6] = [
    AttentionReason::MissingFile,
    AttentionReason::Unreadable,
    AttentionReason::NoCover,
    AttentionReason::NoTitle,
    AttentionReason::NoArtist,
    AttentionReason::NoAlbum,
];

pub const ALL_SEARCH_COLUMNS: [SearchColumn; 6] = [
    SearchColumn::Title,
    SearchColumn::Artist,
    SearchColumn::Album,
    SearchColumn::AlbumArtist,
    SearchColumn::Genre,
    SearchColumn::Path,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DatabaseErrorCode {
    InvalidInput,
    Io,
    Constraint,
    NotFound,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{message}")]
pub struct DatabaseError {
    pub code: DatabaseErrorCode,
    pub message: String,
}

impl DatabaseError {
    pub fn new(code: DatabaseErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }

    pub fn invalid_input(message: impl Into<String>) -> Self {
        Self::new(DatabaseErrorCode::InvalidInput, message)
    }

    pub fn io(message: impl Into<String>) -> Self {
        Self::new(DatabaseErrorCode::Io, message)
    }

    pub fn constraint(message: impl Into<String>) -> Self {
        Self::new(DatabaseErrorCode::Constraint, message)
    }

    pub fn not_found(message: impl Into<String>) -> Self {
        Self::new(DatabaseErrorCode::NotFound, message)
    }

    pub fn to_rpc_code(&self) -> RpcErrorCode {
        match self.code {
            DatabaseErrorCode::InvalidInput => RpcErrorCode::InvalidArgument,
            DatabaseErrorCode::NotFound => RpcErrorCode::NotFound,
            DatabaseErrorCode::Constraint => RpcErrorCode::Conflict,
            DatabaseErrorCode::Io => RpcErrorCode::DatabaseError,
        }
    }

    pub fn to_rpc_payload(&self) -> RpcErrorPayload {
        RpcErrorPayload::new(self.to_rpc_code(), self.message.clone(), None)
    }
}

impl From<rusqlite::Error> for DatabaseError {
    fn from(error: rusqlite::Error) -> Self {
        let constraint = error
            .sqlite_error()
            .is_some_and(|sqlite| sqlite.code == rusqlite::ErrorCode::ConstraintViolation);
        if constraint {
            Self::constraint(error.to_string())
        } else {
            Self::io(error.to_string())
        }
    }
}

pub type DbResult<T> = Result<T, DatabaseError>;

/// One track prepared for `INSERT ... ON CONFLICT(track_key)`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewTrack {
    pub path: String,
    pub track_key: String,
    pub cue_path: Option<String>,
    pub cue_track_no: Option<i64>,
    pub cue_start_ms: Option<i64>,
    pub cue_end_ms: Option<i64>,
    pub size: i64,
    pub mtime: i64,
    pub container: String,
    pub codec: String,
    pub duration_ms: i64,
    pub bitrate: Option<i64>,
    pub sample_rate: Option<i64>,
    pub channels: Option<i64>,
    pub bit_depth: Option<i64>,
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub album_artist: Option<String>,
    pub genre: Option<String>,
    pub year: Option<i64>,
    pub track_no: Option<i64>,
    pub track_total: Option<i64>,
    pub disc_no: Option<i64>,
    pub disc_total: Option<i64>,
    pub comment: Option<String>,
    pub has_cover: bool,
    pub cover_hash: Option<String>,
    pub tags: BTreeMap<String, Vec<String>>,
    pub writable: bool,
    pub scan_error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpsertReport {
    pub inserted: i64,
    pub updated: i64,
    pub track_ids_by_key: BTreeMap<String, i64>,
}

/// Minimal track metadata needed to resolve or skip artwork lookup without decoding full tags.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrackCoverSource {
    pub path: String,
    pub size: i64,
    pub mtime: i64,
    pub missing: bool,
    pub has_cover: bool,
    pub cover_hash: Option<String>,
}

/// Controls whether track queries decode `tags` JSON and fetch full `comment` / `scan_error` text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrackQueryOptions {
    pub include_tags: bool,
}

impl Default for TrackQueryOptions {
    fn default() -> Self {
        Self::full()
    }
}

impl TrackQueryOptions {
    pub const fn full() -> Self {
        Self { include_tags: true }
    }

    pub const fn table() -> Self {
        Self {
            include_tags: false,
        }
    }
}

pub(crate) use rv_core::now_iso;

pub(crate) fn recently_added_cutoff_iso() -> String {
    let cutoff = Utc::now() - chrono::Duration::days(7);
    cutoff.to_rfc3339_opts(SecondsFormat::Millis, true)
}

/// [`recently_added_cutoff_iso`] truncated to the minute, so cached view counts stay valid
/// for up to a minute instead of a millisecond.
pub(crate) fn recently_added_cutoff_minute_iso() -> String {
    let now = Utc::now().timestamp();
    let minute = now - now.rem_euclid(60);
    let cutoff = chrono::DateTime::<Utc>::from_timestamp(minute, 0).unwrap_or_else(Utc::now)
        - chrono::Duration::days(7);
    cutoff.to_rfc3339_opts(SecondsFormat::Millis, true)
}
