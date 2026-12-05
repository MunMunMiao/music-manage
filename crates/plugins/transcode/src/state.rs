use gpui_kit::App;
use rv_core::{TabRecord, TranscodePresetId};
use rv_plugin_api::{PluginHost, tab_store::tab_store};
use serde::{Deserialize, Serialize};

struct WarnedInvalidState;

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", default)]
pub(super) struct TranscodeTabState {
    pub(super) preset_id: TranscodePresetId,
    pub(super) dest_dir: String,
    pub(super) target_track_ids: Vec<i64>,
    pub(super) worklist_id: Option<i64>,
}

impl TranscodeTabState {
    pub(super) fn from_record(record: &TabRecord, host: &PluginHost, cx: &mut App) -> Self {
        if record.state.is_null() {
            return Self::default();
        }
        if let Ok(state) = Self::deserialize(&record.state)
            && state.target_track_ids.iter().all(|&id| id > 0)
            && state.worklist_id.is_none_or(|id| id > 0)
        {
            return state;
        }
        let warnings = tab_store::<WarnedInvalidState>(host, cx);
        if !warnings.read(cx).entries.contains_key(record.id.as_str()) {
            tracing::warn!(tab_id = %record.id, "invalid transcode tab state, using defaults");
            warnings.update(cx, |warnings, _| {
                warnings
                    .entries
                    .insert(record.id.clone().into(), WarnedInvalidState);
            });
        }
        Self::default()
    }
}
