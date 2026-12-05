//! Tag edits, batch rules, and transcode contracts.

use crate::ids::{
    BatchEditWarningKind, CaseMode, EditSource, TranscodeOutcomeStatus, TranscodePresetId,
};
use serde::{Deserialize, Deserializer, Serialize};
use std::collections::{BTreeMap, HashMap};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum SelectionSharedField {
    Same { value: String },
    Empty,
    Mixed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SelectionCoverKind {
    Same,
    Mixed,
    None,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SelectionCoverSummary {
    pub kind: SelectionCoverKind,
    #[serde(deserialize_with = "Option::deserialize")]
    pub sample_track_id: Option<i64>,
    #[serde(deserialize_with = "Option::deserialize")]
    pub preview_url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SelectionSummary {
    pub count: i64,
    pub total_duration_ms: i64,
    pub by_container: BTreeMap<String, i64>,
    pub cover: SelectionCoverSummary,
    pub shared_fields: BTreeMap<String, SelectionSharedField>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum FieldAction {
    Keep,
    Clear,
    Set { values: Vec<String> },
}

pub fn normalize_tag_key(raw: &str) -> String {
    let key = raw
        .trim_matches(crate::is_ecmascript_whitespace)
        .to_uppercase();
    match key.as_str() {
        "YEAR" => "DATE".into(),
        "ALBUM ARTIST" | "ALBUM_ARTIST" => "ALBUMARTIST".into(),
        "TOTALTRACKS" | "TRACK_TOTAL" => "TRACKTOTAL".into(),
        "TOTALDISCS" | "DISC_TOTAL" => "DISCTOTAL".into(),
        "TRACK_NO" => "TRACKNUMBER".into(),
        "DISC_NO" => "DISCNUMBER".into(),
        _ => key,
    }
}

fn edit_fields<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<BTreeMap<String, FieldAction>, D::Error> {
    let raw = serde_json::Map::<String, serde_json::Value>::deserialize(deserializer)?;
    let mut fields = BTreeMap::new();
    let mut aliases = HashMap::new();
    // Resolve conflicting aliases in JSON order before storing the unordered contract.
    for (name, value) in raw {
        let action = FieldAction::deserialize(value).map_err(serde::de::Error::custom)?;
        let key = normalize_tag_key(&name);
        if matches!(action, FieldAction::Keep) && aliases.contains_key(&key) {
            continue;
        }
        if let Some(previous) = aliases.insert(key, name.clone()) {
            fields.remove(&previous);
        }
        fields.insert(name, action);
    }
    Ok(fields)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind")]
pub enum CoverEdit {
    #[serde(rename = "keep")]
    Keep,
    #[serde(rename = "clear")]
    Clear,
    #[serde(rename = "set_base64")]
    SetBase64 { base64: String },
    #[serde(rename = "set_file")]
    SetFile { path: String },
    #[serde(rename = "copy_from_track", rename_all = "camelCase")]
    CopyFromTrack { source_track_id: i64 },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrackEditPlan {
    pub track_id: i64,
    #[serde(deserialize_with = "edit_fields")]
    pub fields: BTreeMap<String, FieldAction>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::wire::present"
    )]
    pub cover: Option<CoverEdit>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnsavedWarning {
    #[serde(rename = "trackId")]
    pub track_id: i64,
    pub fields: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApplyEditsResult {
    pub batch_id: i64,
    pub updated_track_ids: Vec<i64>,
    pub unsaved_warnings: Vec<UnsavedWarning>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FieldDiff {
    pub key: String,
    pub before: Vec<String>,
    pub after: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EditBatchDiffItem {
    pub track_id: i64,
    pub path: String,
    pub diffs: Vec<FieldDiff>,
    pub cover_changed: bool,
    /// The track's `TITLE` after the edit (before it, when the edit cleared it); `None` when
    /// the track has none. History shows a UI edit, which stores no prose summary, by this
    /// title in the reader's locale.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EditBatchDiff {
    pub batch_id: i64,
    pub source: EditSource,
    pub summary: String,
    pub created_at: String,
    #[serde(deserialize_with = "Option::deserialize")]
    pub undone_at: Option<String>,
    pub items: Vec<EditBatchDiffItem>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind")]
pub enum BatchRule {
    #[serde(rename = "auto_number", rename_all = "camelCase")]
    AutoNumber {
        start: i64,
        pad_width: i64,
        write_total: bool,
        reset_per_disc: bool,
    },
    #[serde(rename = "find_replace", rename_all = "camelCase")]
    FindReplace {
        fields: Vec<String>,
        pattern: String,
        replacement: String,
        regex: bool,
        case_sensitive: bool,
    },
    #[serde(rename = "text_cleanup", rename_all = "camelCase")]
    TextCleanup {
        fields: Vec<String>,
        trim: bool,
        collapse_spaces: bool,
        case_mode: CaseMode,
    },
    #[serde(rename = "filename_extract")]
    FilenameExtract { pattern: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchEditRequest {
    pub worklist_id: i64,
    pub track_ids: Vec<i64>,
    #[serde(deserialize_with = "edit_fields")]
    pub fields: BTreeMap<String, FieldAction>,
    pub rules: Vec<BatchRule>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::wire::present"
    )]
    pub cover: Option<CoverEdit>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::wire::present"
    )]
    pub summary: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BatchEditWarning {
    #[serde(rename = "trackId")]
    pub track_id: i64,
    pub kind: BatchEditWarningKind,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BatchEditPreview {
    pub items: Vec<EditBatchDiffItem>,
    pub warnings: Vec<BatchEditWarning>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateTagsInput {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::wire::present"
    )]
    pub source: Option<EditSource>,
    pub summary: String,
    pub edits: Vec<TrackEditPlan>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SetCoverInput {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::wire::present"
    )]
    pub source: Option<EditSource>,
    pub summary: String,
    pub track_ids: Vec<i64>,
    pub cover: CoverEdit,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UndoBatchParams {
    pub batch_id: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UndoBatchResult {
    pub batch_id: i64,
    pub restored_track_ids: Vec<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TranscodePreset {
    pub id: TranscodePresetId,
    pub container: String,
    pub codec: String,
    pub extension: String,
    #[serde(deserialize_with = "Option::deserialize")]
    pub bitrate_kbps: Option<i64>,
    pub variable_bitrate: bool,
    pub lossless: bool,
    pub carries_cover: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TranscodeOutcome {
    pub track_id: i64,
    pub source_path: String,
    #[serde(deserialize_with = "Option::deserialize")]
    pub output_path: Option<String>,
    pub status: TranscodeOutcomeStatus,
    #[serde(deserialize_with = "Option::deserialize")]
    pub error_message: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TranscodeTracksResult {
    pub completed: i64,
    pub failed: i64,
    pub skipped: i64,
    pub outcomes: Vec<TranscodeOutcome>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TranscodeStartParams {
    pub worklist_id: i64,
    pub track_ids: Vec<i64>,
    pub preset_id: TranscodePresetId,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::wire::present"
    )]
    pub dest_dir: Option<String>,
}
