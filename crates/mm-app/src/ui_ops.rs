//! Narrow reads and writes the desktop UI needs beyond the RPC surface: a conversation's full
//! transcript and portable compaction checkpoint, one provider, and the cover cache.
//!
//! The engine handles behind them are `pub(crate)` (see `engine_handles!` in `service.rs`).
//! As with the worklist APIs, the `async` form runs its blocking work on Tokio's blocking pool
//! ([`AppService::run_blocking`]) and the `_blocking` form is for callers already on a
//! blocking thread.

use mm_ai::{PortableCheckpoint, StaleCompactionCheckpoint, StoredMessage};
use mm_audio::CoverCacheStatus;
use mm_core::{ProviderSummary, RpcErrorPayload};

use crate::error::rpc;
use crate::service::AppService;

impl AppService {
    /// Every stored message of `conversation_id`, oldest first, as the agent replays them.
    pub async fn agent_stored_messages(
        &self,
        conversation_id: i64,
    ) -> Result<Vec<StoredMessage>, RpcErrorPayload> {
        self.run_blocking(move |app| app.agent_stored_messages_blocking(conversation_id))
            .await
    }

    /// Blocking form of [`Self::agent_stored_messages`].
    pub fn agent_stored_messages_blocking(
        &self,
        conversation_id: i64,
    ) -> Result<Vec<StoredMessage>, RpcErrorPayload> {
        rpc(self.persistence().load_stored_messages(conversation_id))
    }

    /// The portable checkpoint stored for `conversation_id` when it still describes
    /// `messages` under `strategy_key`; `Ok(None)` when none is stored, `Err` when the stored
    /// one is stale or cannot be read.
    pub async fn agent_portable_checkpoint(
        &self,
        conversation_id: i64,
        strategy_key: String,
        messages: Vec<StoredMessage>,
    ) -> Result<Option<PortableCheckpoint>, StaleCompactionCheckpoint> {
        self.run_blocking(move |app| {
            Ok(app.agent_portable_checkpoint_blocking(conversation_id, &strategy_key, &messages))
        })
        .await
        .unwrap_or(Err(StaleCompactionCheckpoint))
    }

    /// Blocking form of [`Self::agent_portable_checkpoint`].
    pub fn agent_portable_checkpoint_blocking(
        &self,
        conversation_id: i64,
        strategy_key: &str,
        messages: &[StoredMessage],
    ) -> Result<Option<PortableCheckpoint>, StaleCompactionCheckpoint> {
        mm_ai::load_portable_checkpoint(self.persistence(), conversation_id, strategy_key, messages)
    }

    /// Provider `provider_id`. `NotFound` when it does not exist.
    pub async fn providers_get(
        &self,
        provider_id: i64,
    ) -> Result<ProviderSummary, RpcErrorPayload> {
        self.run_blocking(move |app| app.providers_get_blocking(provider_id))
            .await
    }

    /// Blocking form of [`Self::providers_get`].
    pub fn providers_get_blocking(
        &self,
        provider_id: i64,
    ) -> Result<ProviderSummary, RpcErrorPayload> {
        rpc(self.providers().get_provider(provider_id))
    }

    /// Size and file count of the extracted-cover cache (walks the cache directory).
    pub async fn cover_cache_status(&self) -> Result<CoverCacheStatus, RpcErrorPayload> {
        self.run_blocking(|app| app.cover_cache_status_blocking())
            .await
    }

    /// Blocking form of [`Self::cover_cache_status`].
    pub fn cover_cache_status_blocking(&self) -> Result<CoverCacheStatus, RpcErrorPayload> {
        rpc(self.cover_cache().status())
    }

    /// Deletes every extracted cover; they are extracted again when next shown.
    pub async fn cover_cache_clear(&self) -> Result<(), RpcErrorPayload> {
        self.run_blocking(|app| app.cover_cache_clear_blocking())
            .await
    }

    /// Blocking form of [`Self::cover_cache_clear`].
    pub fn cover_cache_clear_blocking(&self) -> Result<(), RpcErrorPayload> {
        rpc(self.cover_cache().clear())
    }
}
