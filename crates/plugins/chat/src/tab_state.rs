use mm_core::{ReasoningEffort, TabRecord};
use serde::{Deserialize, Serialize};

#[cfg_attr(
    not(feature = "test-support"),
    expect(unreachable_pub, reason = "Exposed to chat integration tests")
)]
pub const CHAT_PLUGIN: &str = "chat";

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", default)]
#[cfg_attr(
    not(feature = "test-support"),
    expect(unreachable_pub, reason = "Exposed to chat integration tests")
)]
pub struct ChatTabState {
    pub conversation_id: Option<i64>,
    pub draft: String,
    pub provider_id: Option<i64>,
    pub model: Option<String>,
    pub reasoning_effort: Option<ReasoningEffort>,
    pub attached_skills: Vec<String>,
}

impl ChatTabState {
    #[cfg_attr(
        not(feature = "test-support"),
        expect(unreachable_pub, reason = "Exposed to chat integration tests")
    )]
    pub fn from_record(record: &TabRecord) -> Option<Self> {
        if record.plugin != CHAT_PLUGIN {
            return None;
        }
        let state: Self = mm_plugin_api::decode_state(&record.state);
        if state.conversation_id.is_some_and(|id| id <= 0)
            || state.provider_id.is_some_and(|id| id <= 0)
        {
            tracing::warn!(tab_id = %record.id, "invalid chat tab IDs");
            return Some(Self::default());
        }
        Some(state)
    }
}
