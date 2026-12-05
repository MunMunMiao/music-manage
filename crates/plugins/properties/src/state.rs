use std::collections::BTreeMap;

use rv_core::TabRecord;
use rv_plugin_api::decode_state;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;
use uuid::Uuid;

#[cfg_attr(
    not(feature = "test-support"),
    expect(unreachable_pub, reason = "Used by shell test fixtures")
)]
pub const PROPERTIES_PLUGIN: &str = "properties";

#[cfg_attr(
    not(feature = "test-support"),
    expect(unreachable_pub, reason = "Used by shell test fixtures")
)]
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PropertiesTabState {
    pub track_ids: Vec<i64>,
    pub worklist_id: Option<i64>,
    pub mode: PropertiesMode,
    pub single_sub_tab: SingleSubTab,
    pub batch_sub_tab: BatchSubTab,
    #[serde(deserialize_with = "decode_draft")]
    pub draft: Option<PersistedTrackDraft>,
}

#[cfg_attr(
    not(feature = "test-support"),
    expect(
        unreachable_pub,
        reason = "Part of the tab state exposed to shell test fixtures"
    )
)]
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PersistedTrackDraft {
    track_id: i64,
    // Resolving one version leaves the other writers' drafts available in the same tab.
    #[serde(flatten)]
    primary: TrackDraftVersion,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    alternatives: Vec<TrackDraftVersion>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub(crate) struct TrackDraftVersion {
    pub(crate) fields: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    edit: Option<DraftEdit>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
struct DraftEdit {
    writer: Uuid,
    version: Uuid,
}

impl TrackDraftVersion {
    pub(crate) fn edited(writer: Uuid, fields: BTreeMap<String, String>) -> Self {
        Self {
            fields,
            edit: Some(DraftEdit {
                writer,
                version: Uuid::new_v4(),
            }),
        }
    }

    fn writer(&self) -> Option<Uuid> {
        self.edit.as_ref().map(|edit| edit.writer)
    }
}

impl PersistedTrackDraft {
    fn versions(&self) -> impl Iterator<Item = &TrackDraftVersion> {
        std::iter::once(&self.primary).chain(&self.alternatives)
    }

    pub(crate) fn owned_by(&self, writer: Uuid) -> Option<&TrackDraftVersion> {
        self.versions().find(|draft| draft.writer() == Some(writer))
    }

    pub(crate) fn has_alternatives(&self) -> bool {
        !self.alternatives.is_empty()
    }

    pub(crate) fn has_edits(&self) -> bool {
        // Edits held in the pane, such as artwork, can leave canonical fields empty.
        self.versions()
            .any(|draft| draft.edit.is_some() || !draft.fields.is_empty())
    }
}

fn decode_draft<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<PersistedTrackDraft>, D::Error> {
    // An unbound draft can be dropped while retaining the rest of the tab.
    Ok(serde_json::from_value(Value::deserialize(deserializer)?).ok())
}

#[cfg_attr(
    not(feature = "test-support"),
    expect(unreachable_pub, reason = "Used by shell test fixtures")
)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum PropertiesMode {
    View,
    #[default]
    Edit,
}

#[cfg_attr(
    not(feature = "test-support"),
    expect(unreachable_pub, reason = "Used by shell test fixtures")
)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum SingleSubTab {
    #[default]
    Common,
    AllTags,
    File,
}

#[cfg_attr(
    not(feature = "test-support"),
    expect(unreachable_pub, reason = "Used by shell test fixtures")
)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum BatchSubTab {
    #[default]
    Common,
    Cover,
    Rules,
}

impl PropertiesTabState {
    #[cfg_attr(
        not(feature = "test-support"),
        expect(unreachable_pub, reason = "Used by shell test fixtures")
    )]
    pub fn from_record(record: &TabRecord) -> Option<Self> {
        if record.plugin != PROPERTIES_PLUGIN {
            return None;
        }
        let state: Self = decode_state(&record.state);
        if state.track_ids.iter().any(|&id| id <= 0) || state.worklist_id.is_some_and(|id| id <= 0)
        {
            tracing::warn!(tab_id = %record.id, "invalid properties tab IDs");
            return Some(Self::default());
        }
        Some(state)
    }

    pub(crate) fn single_track_id(&self) -> Option<i64> {
        let first = *self.track_ids.first()?;
        (first > 0 && self.track_ids.iter().all(|&id| id == first)).then_some(first)
    }

    pub(crate) fn bound_draft(&self) -> Option<&PersistedTrackDraft> {
        let track_id = self.single_track_id()?;
        self.draft
            .as_ref()
            .filter(|draft| draft.track_id == track_id)
    }

    pub(crate) fn selected_version(&self, writer: Uuid) -> Option<&TrackDraftVersion> {
        let draft = self.bound_draft()?;
        Some(draft.owned_by(writer).unwrap_or(&draft.primary))
    }

    pub(crate) fn replace_draft_version(
        &mut self,
        previous: Option<&TrackDraftVersion>,
        replacement: Option<TrackDraftVersion>,
    ) -> bool {
        let Some(track_id) = self.single_track_id() else {
            return false;
        };
        let mut versions = self
            .bound_draft()
            .into_iter()
            .flat_map(PersistedTrackDraft::versions)
            .cloned()
            .collect::<Vec<_>>();
        if let Some(previous) = previous {
            let Some(index) = versions.iter().position(|draft| draft == previous) else {
                return false;
            };
            versions.remove(index);
        }
        versions.extend(replacement);
        // Every writer publishes the same order, with drafts of unknown origin last.
        versions.sort_by_key(|draft| (draft.writer().is_none(), draft.writer()));
        let mut versions = versions.into_iter();
        self.draft = versions.next().map(|primary| PersistedTrackDraft {
            track_id,
            primary,
            alternatives: versions.collect(),
        });
        true
    }
}
