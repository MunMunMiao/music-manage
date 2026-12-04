//! Folding live stream notes and wire events into the active conversation.

use super::*;

impl ChatView {
    pub(super) fn on_stream_note(
        &mut self,
        conversation_id: &mut Option<i64>,
        token: u64,
        note: StreamNote,
        cx: &mut Context<Self>,
    ) {
        let Some(run) = self
            .local_runs
            .get_mut(conversation_id)
            .filter(|run| run.token == token)
        else {
            return;
        };
        let current = self.chat.conversation_id == *conversation_id;
        match note {
            StreamNote::ConversationCreated(created) => {
                let run = self
                    .local_runs
                    .remove(conversation_id)
                    .expect("creating run");
                *conversation_id = Some(created.id);
                if current {
                    self.retry_creation = None;
                    self.chat.conversation_id = *conversation_id;
                    self.conversation.worklist = Some(created.worklist_id);
                    self.tab_title = created
                        .title
                        .clone()
                        .filter(|title| !title.trim().is_empty())
                        .unwrap_or_else(|| mm_ai::derive_auto_chat_title(&run.prompt));
                    if run.submitted_draft.as_ref() == Some(&self.chat.draft) {
                        self.clear_submitted_draft(cx);
                    } else {
                        self.write_chat(cx);
                    }
                }
                self.local_runs.insert(*conversation_id, run);
                self.conversations_epoch = self.conversations_epoch.wrapping_add(1);
                self.conversations.insert(0, created);
                cx.notify();
            }
            StreamNote::Started(id) => {
                run.stream_id = Some(id.clone());
                let stop_requested = run.stop_requested.load(Ordering::Relaxed);
                self.direct_streams.insert(id.clone());
                if stop_requested {
                    self.app().cancel_agent_stream(&id);
                }
                self.conversation_view(*conversation_id).active_stream_id = Some(id);
                if current {
                    self.busy_action = false;
                }
                cx.notify();
            }
            StreamNote::Event(event) => {
                if matches!(event, AgentStreamWireEvent::End { .. }) {
                    self.local_runs.remove(conversation_id);
                }
                self.on_wire_for(event, *conversation_id, cx);
            }
            StreamNote::Failed(message) => {
                let cancelled = run.stop_requested.load(Ordering::Relaxed);
                if let Some(id) = &run.stream_id {
                    self.direct_streams.remove(id);
                    self.ended_streams.insert(id.clone());
                }
                self.local_runs.remove(conversation_id);
                if current {
                    self.busy_action = false;
                    if cancelled {
                        self.retry_creation = None;
                    }
                }
                if conversation_id.is_none() {
                    let view = self.conversation_view(None);
                    view.optimistic_user = None;
                    view.note_live_dirty();
                    self.sync_transcript_scroller_for(None, false, cx);
                }
                let code = if cancelled {
                    mm_core::RpcErrorCode::Cancelled
                } else {
                    mm_core::RpcErrorCode::ProviderError
                };
                self.finish_stream(
                    *conversation_id,
                    Some(mm_core::RpcErrorPayload::new(code, message, None)),
                    cx,
                );
            }
        }
    }

    pub(super) fn on_wire(
        &mut self,
        event: AgentStreamWireEvent,
        from_broadcast: bool,
        cx: &mut Context<Self>,
    ) {
        let stream_id = match &event {
            AgentStreamWireEvent::Chunk { stream_id, .. }
            | AgentStreamWireEvent::End { stream_id, .. } => stream_id,
        };
        if self.ended_streams.contains(stream_id)
            || (from_broadcast && self.direct_streams.contains(stream_id))
        {
            return;
        }
        let id = match self.observed_streams.get(stream_id) {
            Some(id) => *id,
            None => {
                let AgentStreamWireEvent::Chunk { chunk, .. } = &event else {
                    return;
                };
                let Some(id) = chunk
                    .get("threadId")
                    .and_then(|id| id.as_i64().or_else(|| id.as_str()?.parse().ok()))
                else {
                    return;
                };
                if self.local_runs.contains_key(&Some(id)) {
                    return;
                }
                let view = self.conversation_view(Some(id));
                if view.active_stream_id.is_some() {
                    return;
                }
                view.active_stream_id = Some(stream_id.clone());
                view.folded_live = None;
                view.folded_snapshot.clear();
                view.optimistic_after_row = view.rows.last().map_or(0, |row| row.id);
                view.streaming = true;
                view.outcome = None;
                view.visible_error = None;
                view.live_status = None;
                view.note_live_dirty();
                view.refresh_persisted_messages();
                self.observed_streams.insert(stream_id.clone(), id);
                self.sync_transcript_scroller_for(Some(id), false, cx);
                id
            }
        };
        self.on_wire_for(event, Some(id), cx);
    }

    pub(super) fn on_wire_for(
        &mut self,
        event: AgentStreamWireEvent,
        conversation_id: Option<i64>,
        cx: &mut Context<Self>,
    ) {
        match event {
            AgentStreamWireEvent::Chunk { stream_id, chunk } => {
                let locale = self.locale(cx);
                let view = self.conversation_view(conversation_id);
                if view.active_stream_id.as_deref() != Some(&stream_id) {
                    return;
                }
                let previous_id = view.reducer.message_id().to_owned();
                let snapshot = (chunk["type"] == "MESSAGES_SNAPSHOT")
                    .then(|| view.reducer.live_message())
                    .flatten();
                if !view.reducer.apply_chunk(&chunk) {
                    return;
                }
                view.note_live_dirty();
                move_trace_disclosure(
                    &mut view.trace_open,
                    &previous_id,
                    view.reducer.message_id(),
                );
                if let Some(previous) = snapshot
                    && let Some(mut next) = view.reducer.live_message()
                {
                    view.reconcile_replay(&previous, &mut next);
                    view.reducer.keep_receipts_from(&next);
                }
                if chunk["type"] == "CUSTOM"
                    && chunk["name"] == "context_compacted"
                    && let Some(tokens) = view.reducer.compacted_tokens
                {
                    view.context_override = Some(CompactedContext {
                        tokens,
                        history_count: view.persisted_message_count,
                        stream_id: stream_id.clone(),
                        tool_result_id: view.reducer.last_tool_result_id.clone(),
                        reply_tokens: 0,
                    });
                }
                if previous_id != view.reducer.message_id()
                    && view.optimistic_after_row == 0
                    && view.run_start() < view.rows.len()
                {
                    view.refresh_persisted_messages();
                }
                if view.reducer.outcome == Some(RunOutcome::Failed) {
                    view.visible_error = Some(reducer_error(&view.reducer, locale));
                }
                self.sync_transcript_scroller_for(conversation_id, false, cx);
                cx.notify();
            }
            AgentStreamWireEvent::End { stream_id, error } => {
                self.observed_streams.remove(&stream_id);
                self.direct_streams.remove(&stream_id);
                if !self.ended_streams.insert(stream_id.clone())
                    || self
                        .conversation_view(conversation_id)
                        .active_stream_id
                        .as_deref()
                        != Some(&stream_id)
                {
                    return;
                }
                self.finish_stream(conversation_id, error, cx);
            }
        }
    }
}
