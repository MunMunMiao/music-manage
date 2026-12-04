//! Library query, rows, and scan reports.

use crate::ids::{
    AttentionReason, FileFailureCode, LibraryView, ListField, MissingField, SearchColumn, SortDir,
    SortField,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SortSpec {
    pub field: SortField,
    pub dir: SortDir,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct LibraryFilters {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::wire::present"
    )]
    pub format: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::wire::present"
    )]
    pub formats: Option<Vec<String>>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::wire::present"
    )]
    pub codec: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::wire::present"
    )]
    pub path_prefix: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::wire::present"
    )]
    pub has_cover: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::wire::present"
    )]
    pub min_bitrate: Option<f64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::wire::present"
    )]
    pub max_bitrate: Option<f64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::wire::present"
    )]
    pub min_year: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::wire::present"
    )]
    pub max_year: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::wire::present"
    )]
    pub missing_fields: Option<Vec<MissingField>>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::wire::present"
    )]
    pub missing_tags: Option<Vec<String>>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::wire::present"
    )]
    pub attention: Option<Vec<AttentionReason>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct LibraryQuery {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::wire::present"
    )]
    pub worklist_id: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::wire::present"
    )]
    pub text: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::wire::present"
    )]
    pub search_fields: Option<Vec<SearchColumn>>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::wire::present"
    )]
    pub view: Option<LibraryView>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::wire::present"
    )]
    pub sort: Option<SortSpec>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::wire::present"
    )]
    pub then_by: Option<Vec<SortSpec>>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::wire::present"
    )]
    pub filters: Option<LibraryFilters>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::wire::present"
    )]
    pub offset: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::wire::present"
    )]
    pub limit: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrackRow {
    pub id: i64,
    #[serde(deserialize_with = "Option::deserialize")]
    pub title: Option<String>,
    #[serde(deserialize_with = "Option::deserialize")]
    pub artist: Option<String>,
    #[serde(deserialize_with = "Option::deserialize")]
    pub album: Option<String>,
    #[serde(deserialize_with = "Option::deserialize")]
    pub album_artist: Option<String>,
    pub codec: String,
    pub container: String,
    pub duration_ms: i64,
    #[serde(deserialize_with = "Option::deserialize")]
    pub bitrate: Option<i64>,
    #[serde(deserialize_with = "Option::deserialize")]
    pub sample_rate: Option<i64>,
    #[serde(deserialize_with = "Option::deserialize")]
    pub bit_depth: Option<i64>,
    #[serde(deserialize_with = "Option::deserialize")]
    pub channels: Option<i64>,
    #[serde(deserialize_with = "Option::deserialize")]
    pub genre: Option<String>,
    pub has_cover: bool,
    #[serde(deserialize_with = "Option::deserialize")]
    pub cover_hash: Option<String>,
    pub missing: bool,
    pub scan_error: bool,
    #[serde(deserialize_with = "Option::deserialize")]
    pub year: Option<i64>,
    #[serde(deserialize_with = "Option::deserialize")]
    pub track_no: Option<i64>,
    #[serde(deserialize_with = "Option::deserialize")]
    pub track_total: Option<i64>,
    #[serde(deserialize_with = "Option::deserialize")]
    pub disc_no: Option<i64>,
    #[serde(deserialize_with = "Option::deserialize")]
    pub disc_total: Option<i64>,
    #[serde(deserialize_with = "Option::deserialize")]
    pub cue_path: Option<String>,
    #[serde(deserialize_with = "Option::deserialize")]
    pub cue_track_no: Option<i64>,
    #[serde(deserialize_with = "Option::deserialize")]
    pub cue_start_ms: Option<i64>,
    #[serde(deserialize_with = "Option::deserialize")]
    pub cue_end_ms: Option<i64>,
    pub size_bytes: i64,
    pub mtime: i64,
    pub added_at: String,
    pub writable: bool,
    pub path: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrackDetail {
    #[serde(flatten)]
    pub row: TrackRow,
    pub track_key: String,
    #[serde(deserialize_with = "Option::deserialize")]
    pub artist_key: Option<String>,
    #[serde(deserialize_with = "Option::deserialize")]
    pub artist_id: Option<String>,
    #[serde(deserialize_with = "Option::deserialize")]
    pub album_key: Option<String>,
    #[serde(deserialize_with = "Option::deserialize")]
    pub album_id: Option<String>,
    #[serde(deserialize_with = "Option::deserialize")]
    pub comment: Option<String>,
    pub tags: BTreeMap<String, Vec<String>>,
    #[serde(deserialize_with = "Option::deserialize")]
    pub scan_error_message: Option<String>,
    pub updated_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryPage {
    pub rows: Vec<TrackRow>,
    pub total: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ViewCounts {
    pub all: i64,
    pub needs_attention: i64,
    pub recently_added: i64,
    pub missing: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ValueCount {
    pub value: String,
    pub count: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MissingCounts {
    pub title: i64,
    pub artist: i64,
    pub album: i64,
    pub album_artist: i64,
    pub genre: i64,
    pub year: i64,
    pub track_no: i64,
    pub cover: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Overview {
    pub total_tracks: i64,
    pub by_format: Vec<ValueCount>,
    pub missing: MissingCounts,
    pub total_duration_ms: i64,
    pub total_size: i64,
    #[serde(deserialize_with = "Option::deserialize")]
    pub last_scan_at: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AlbumGroup {
    pub key: String,
    pub title: String,
    pub artist: String,
    #[serde(deserialize_with = "Option::deserialize")]
    pub year: Option<i64>,
    pub track_count: i64,
    pub duration_ms: i64,
    pub added_at: String,
    pub has_cover: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtistGroup {
    pub key: String,
    pub name: String,
    pub variants: Vec<ValueCount>,
    pub album_count: i64,
    pub track_count: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryRootRow {
    pub id: i64,
    pub path: String,
    pub added_at: String,
    #[serde(deserialize_with = "Option::deserialize")]
    pub last_scan_at: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorklistSummary {
    pub id: i64,
    pub name: String,
    pub position: i64,
    pub is_default: bool,
    pub track_count: i64,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileFailure {
    pub path: String,
    pub code: FileFailureCode,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanReport {
    pub total_files: i64,
    pub added: i64,
    pub updated: i64,
    pub skipped: i64,
    pub failed: i64,
    pub marked_missing: i64,
    pub cancelled: bool,
    pub failures: Vec<FileFailure>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorklistIdParams {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::wire::present"
    )]
    pub worklist_id: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ListValuesParams {
    pub field: ListField,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::wire::present"
    )]
    pub worklist_id: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrackIdsParams {
    pub ids: Vec<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrackIdParams {
    pub id: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrackWorklistsParams {
    pub track_id: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrackWorklistsResult {
    pub worklist_ids: Vec<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PathParams {
    pub path: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemovedCount {
    pub removed_count: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateWorklistParams {
    pub name: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::wire::present"
    )]
    pub insert_at: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RenameWorklistParams {
    pub worklist_id: i64,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReorderWorklistsParams {
    pub ordered_ids: Vec<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DuplicateWorklistParams {
    pub worklist_id: i64,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorklistIdOnlyParams {
    pub worklist_id: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AddPathsParams {
    pub worklist_id: i64,
    pub paths: Vec<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::wire::present"
    )]
    pub full: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorklistTracksParams {
    pub worklist_id: i64,
    pub track_ids: Vec<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MoveTracksParams {
    pub from_worklist_id: i64,
    pub to_worklist_id: i64,
    pub track_ids: Vec<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReorderTracksParams {
    pub worklist_id: i64,
    pub ordered_track_ids: Vec<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CountResult {
    pub count: i64,
}

/// How many of a set of tracks one worklist holds (`AppService::worklist_membership_counts`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorklistMembershipCount {
    pub worklist_id: i64,
    pub track_count: i64,
}

/// Whether a paste keeps the tracks in their source worklist.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PasteMode {
    Copy,
    /// Also removes the pasted tracks from `source_worklist_id` when it differs from the target.
    Cut,
}

/// One transactional paste of clipboard tracks into a worklist.
///
/// Tracks already in the target stay where they are; the others are inserted, in clipboard
/// order, directly after `insert_after_track_id` (or at the end when the anchor is absent or
/// not a member). Either everything happens or nothing does.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PasteTracksParams {
    pub target_worklist_id: i64,
    pub source_worklist_id: i64,
    pub mode: PasteMode,
    pub track_ids: Vec<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub insert_after_track_id: Option<i64>,
    /// `None`: the anchor is looked up in the target's manual order. `Some`: the target's
    /// members as the table shows them (a subset when filtered, in display order, possibly
    /// sorted by another column). The anchor is looked up there, and the shown members plus
    /// the inserted tracks are dealt into the slots they occupy, as
    /// [`WorklistReorder::Visible`] would; hidden members keep their slots. Non-members in
    /// the list are ignored. Nothing is reordered when no track is inserted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub view_order: Option<Vec<i64>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PasteTracksResult {
    pub target_worklist_id: i64,
    /// Tracks that became members of the target, in clipboard order.
    pub inserted_track_ids: Vec<i64>,
    /// Memberships a cut removed from the source worklist (0 for a copy).
    pub removed_from_source: i64,
    /// The target's manual order before the paste, usable as an undo snapshot.
    pub previous_order: Vec<i64>,
    /// The target's manual order after the paste.
    pub order: Vec<i64>,
}

/// How a checked reorder derives the new manual order from the live one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum WorklistReorder {
    /// `ordered_track_ids` lists every current member exactly once.
    #[serde(rename_all = "camelCase")]
    Exact { ordered_track_ids: Vec<i64> },
    /// The view showed `visible` (members, in display order) and wants `next_visible`, a
    /// permutation of it. Members that were not visible keep their slots.
    #[serde(rename_all = "camelCase")]
    Visible {
        visible: Vec<i64>,
        next_visible: Vec<i64>,
    },
    /// Undo/redo: snapshot members fill the slots they occupy in snapshot order; members
    /// added since the snapshot keep their slots and removed ones are ignored.
    #[serde(rename_all = "camelCase")]
    Restore { snapshot: Vec<i64> },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReorderWorklistParams {
    pub worklist_id: i64,
    pub reorder: WorklistReorder,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorklistOrderResult {
    pub worklist_id: i64,
    /// The manual order the reorder was applied to, read inside its transaction.
    pub previous_order: Vec<i64>,
    /// The manual order after the reorder.
    pub order: Vec<i64>,
    /// Members whose stored position was rewritten.
    pub repositioned_track_ids: Vec<i64>,
}
