//! Playback queues retain the query that started playback, independent of browsing.

use super::*;

impl WorkbenchState {
    pub fn play_track(&mut self, track_id: i64, cx: &mut Context<Self>) {
        self.play_track_at(track_id, 0.0, cx);
    }

    /// Loads `track_id` and starts it at `start_seconds` (click-to-audition), instead of the
    /// brief 0 s start a later seek would cause.
    pub fn play_track_at(&mut self, track_id: i64, start_seconds: f64, cx: &mut Context<Self>) {
        let start_seconds = if start_seconds.is_finite() {
            start_seconds.max(0.0)
        } else {
            0.0
        };
        let query = self.project_playback_queue();
        self.project_track(track_id, true, cx);
        self.sync_selection_slice(cx);
        self.player_snapshot.current_time = start_seconds;
        self.published_playback_position = Some((Some(track_id), start_seconds));
        let fallback = self.settings.playback.transcode_fallback;
        let clock = self.playback_clock.clone();
        self.enqueue_player(
            move |app| {
                let items = load_playback_queue(app, query).map_err(|error| error.to_string())?;
                app.transport().set_queue(items);
                let details = app
                    .get_tracks_with_options(
                        &TrackIdsParams {
                            ids: vec![track_id],
                        },
                        TrackQueryOptions::table(),
                    )
                    .map_err(|error| error.to_string())?;
                Ok(details.first().map(|detail| {
                    let player = app.transport();
                    PlaybackClock::reposition(&clock, player, || {
                        player.load_and_play_at(
                            AudioTrackSource::from_track_row(&detail.row),
                            fallback,
                            start_seconds,
                        );
                    });
                }))
            },
            move |state, result: Result<Option<()>, String>, cx| match result {
                Ok(Some(())) => {}
                Ok(None) => state.push_toast(state.t("player.error.notFound"), ToastTone::Err, cx),
                Err(error) => state.push_toast(error, ToastTone::Err, cx),
            },
            cx,
        );
    }

    pub(super) fn project_track(
        &mut self,
        track_id: i64,
        activate_row: bool,
        cx: &mut Context<Self>,
    ) {
        self.playback_revision = self.playback_revision.wrapping_add(1);
        self.playing_track = None;
        // The queue holds ids only. A track whose row is not loaded here shows as loading
        // until the player publishes its metadata.
        let row = self.track_by_id(track_id).cloned();
        if activate_row && row.is_some() {
            self.active_track_id = Some(track_id);
        }
        let mut snapshot = self.unloaded_player_snapshot();
        snapshot.track_id = Some(track_id);
        if self.pending_gain_commands == 0 {
            let actual = self.app.transport().state();
            snapshot.volume = actual.volume;
            snapshot.muted = actual.muted;
        }
        let Some(row) = row else {
            snapshot.status = PlayerStatus::Loading;
            self.update_player_snapshot(|player| *player = snapshot, cx);
            return;
        };
        // Pending transport commands own the projected status until the output thread catches up.
        snapshot.status = PlayerStatus::Playing;
        snapshot.title = row.title.unwrap_or_default();
        snapshot.artist = row.artist;
        snapshot.album = row.album;
        snapshot.has_cover = row.has_cover;
        snapshot.cover_hash = row.cover_hash;
        snapshot.container = Some(row.container);
        snapshot.codec = Some(row.codec);
        snapshot.bit_depth = row.bit_depth;
        snapshot.sample_rate = row.sample_rate;
        snapshot.bitrate = row.bitrate;
        snapshot.duration = match row.cue_start_ms.zip(row.cue_end_ms) {
            Some((start, end)) => (end - start).max(0) as f64 / 1000.0,
            _ => row.duration_ms.max(0) as f64 / 1000.0,
        };
        self.update_player_snapshot(|player| *player = snapshot, cx);
    }

    pub fn play_queue(&mut self, track_ids: Vec<i64>, cx: &mut Context<Self>) {
        if track_ids.is_empty() {
            if let Some(first) = self.tracks_page.rows.first().map(|row| row.id) {
                self.play_track(first, cx);
            } else {
                self.install_queue_from_query(cx);
            }
            return;
        }
        self.playback_queue_query = None;
        let ids = track_ids;
        let rows: HashMap<_, _> = self
            .tracks_page
            .rows
            .iter()
            .map(|row| (row.id, row))
            .collect();
        self.player_snapshot.queue = Arc::new(
            ids.iter()
                .filter_map(|id| rows.get(id).map(|row| queue_item(row)))
                .collect(),
        );
        if let Some(&first) = ids.first() {
            self.project_track(first, true, cx);
            self.sync_selection_slice(cx);
        }
        let fallback = self.settings.playback.transcode_fallback;
        let clock = self.playback_clock.clone();
        self.enqueue_player(
            move |app| {
                // The queue holds ids only: load the row of the track that starts playing,
                // not of every queued track.
                let Some(first) = ids.first().and_then(|&id| get_track_row(app, id)) else {
                    return;
                };
                let player = app.transport();
                player.set_queue(ids.into_iter().map(|id| PlayerQueueItem { id }).collect());
                PlaybackClock::reposition(&clock, player, || {
                    player.load_and_play(AudioTrackSource::from_track_row(&first), fallback);
                });
            },
            |_, (), _| {},
            cx,
        );
    }

    fn project_playback_queue(&mut self) -> LibraryQuery {
        let query = self.tracks_query.as_ref().unwrap_or(&self.query).clone();
        if self.playback_queue_query.as_ref() != Some(&query)
            || self.player_snapshot.queue.is_empty()
        {
            self.player_snapshot.queue =
                Arc::new(self.tracks_page.rows.iter().map(queue_item).collect());
        }
        self.playback_queue_query = Some(query.clone());
        query
    }

    pub(super) fn install_queue_from_query(&mut self, cx: &mut Context<Self>) {
        let query = self.project_playback_queue();
        self.enqueue_queue_query(query, cx);
    }

    pub(super) fn refresh_playback_queue(&mut self, cx: &mut Context<Self>) {
        if let Some(query) = self.playback_queue_query.clone() {
            self.enqueue_queue_query(query, cx);
        }
    }

    fn enqueue_queue_query(&mut self, query: LibraryQuery, cx: &mut Context<Self>) {
        self.enqueue_player(
            move |app| {
                let items = load_playback_queue(app, query)?;
                let player = app.transport();
                if player.state().queue.as_ref() != &items {
                    player.set_queue(items);
                }
                Ok(())
            },
            |state, result: Result<(), rv_core::RpcErrorPayload>, cx| {
                if let Err(error) = result {
                    state.push_toast(error.to_string(), ToastTone::Err, cx);
                }
            },
            cx,
        );
    }

    /// Decides whether a library change touches the playback queue's worklist. A change that
    /// names tracks refreshes the queue; a worklist-wide one is checked against the worklist
    /// summary the following reload brings back, instead of listing worklists here.
    pub(super) fn note_playback_queue_event(
        &self,
        payload: &rv_core::LibraryChangedPayload,
        batch: &mut events::LibraryEventBatch,
    ) {
        if !matches!(
            payload.reason,
            rv_core::LibraryChangeReason::Worklists
                | rv_core::LibraryChangeReason::Import
                | rv_core::LibraryChangeReason::Scan
                | rv_core::LibraryChangeReason::Remove
        ) || self
            .playback_queue_query
            .as_ref()
            .and_then(|query| query.worklist_id)
            .is_none()
        {
            return;
        }
        if payload.track_ids.is_empty() {
            batch.check_queue_worklist = true;
        } else {
            batch.refresh_queue = true;
        }
    }

    pub(super) fn install_playback_queue(
        &mut self,
        items: Vec<PlayerQueueItem>,
        cx: &mut Context<Self>,
    ) {
        let items = Arc::new(items);
        self.player_snapshot.queue = items.clone();
        self.run_transport(
            move |player| {
                player.set_shared_queue(items);
            },
            cx,
        );
    }
}

/// The queue for `query`: the ids of every matching track in table order, from one id query
/// on the player thread, instead of paging every full table row.
fn load_playback_queue(
    app: &AppService,
    query: LibraryQuery,
) -> Result<Vec<PlayerQueueItem>, rv_core::RpcErrorPayload> {
    Ok(app
        .query_track_ids_blocking(&query)?
        .into_iter()
        .map(|id| PlayerQueueItem { id })
        .collect())
}

fn queue_item(row: &TrackRow) -> PlayerQueueItem {
    PlayerQueueItem { id: row.id }
}
