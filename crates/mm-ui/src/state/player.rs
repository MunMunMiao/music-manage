//! Transport commands, the playback clock, and the position timer that redraws the footer.

use super::*;
use mm_plugin_api::HostEvent;

/// Light entity notified when only playback `current_time` changes so timer
/// ticks redraw the footer without re-rendering the full workbench.
#[derive(Debug)]
pub struct PlaybackTick(pub u64);

#[derive(Clone, Copy)]
pub(super) struct PlaybackPosition {
    track_id: Option<i64>,
    status: PlayerStatus,
    seconds: f64,
}

impl From<&PlayerStateSnapshot> for PlaybackPosition {
    fn from(player: &PlayerStateSnapshot) -> Self {
        Self {
            track_id: player.track_id,
            status: player.status,
            seconds: player.current_time,
        }
    }
}

pub(super) struct PlaybackClock {
    pub(super) position: PlaybackPosition,
    pub(super) loop_revision: u64,
    pub(super) repositioning: bool,
    pub(super) manual_revision: u64,
    pub(super) manual_generation: u64,
}

impl PlaybackClock {
    fn observe(&mut self, player: &mm_app::PlayerTransport) -> PlayerStateSnapshot {
        let snapshot = player.state();
        let next = PlaybackPosition::from(&snapshot);
        // Repeat One keeps playing the same ID while rewinding the audio clock.
        if !self.repositioning
            && self.position.track_id.is_some()
            && self.position.track_id == next.track_id
            && self.position.status == PlayerStatus::Playing
            && matches!(next.status, PlayerStatus::Playing | PlayerStatus::Paused)
            && next.seconds + 0.05 < self.position.seconds
        {
            self.loop_revision = self.loop_revision.wrapping_add(1);
        }
        self.position = next;
        snapshot
    }

    fn finish_reposition(&mut self, player: &mm_app::PlayerTransport) {
        self.position = PlaybackPosition::from(&player.state());
        self.repositioning = false;
    }

    pub(super) fn reposition<T>(
        clock: &Mutex<Self>,
        player: &mm_app::PlayerTransport,
        command: impl FnOnce() -> T,
    ) -> T {
        // The output thread can publish the new position before acknowledging the command.
        clock.lock().expect("playback clock").repositioning = true;
        let result = command();
        let mut clock = clock.lock().expect("playback clock");
        clock.finish_reposition(player);
        clock.manual_revision = clock.manual_revision.wrapping_add(1);
        clock.manual_generation = player.playback_generation();
        result
    }
}

impl WorkbenchState {
    pub(super) fn ensure_position_timer(&mut self, cx: &mut Context<Self>) {
        if self.player_snapshot.status != PlayerStatus::Playing || self.position_timer_running {
            return;
        }
        self.position_timer_running = true;
        cx.spawn(async move |this: WeakEntity<Self>, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(250))
                    .await;
                let keep_going = this
                    .update(cx, |state, cx| {
                        #[cfg(test)]
                        if state.position_timer_frozen {
                            return true;
                        }
                        state.refresh_player(cx);
                        let playing = state.player_snapshot.status == PlayerStatus::Playing;
                        if !playing {
                            state.position_timer_running = false;
                        }
                        playing
                    })
                    .unwrap_or(false);
                if !keep_going {
                    break;
                }
            }
        })
        .detach();
    }

    pub(super) fn refresh_player(&mut self, cx: &mut Context<Self>) {
        let (snapshot, loop_revision) = {
            let mut clock = self.playback_clock.lock().expect("playback clock");
            let snapshot = clock.observe(self.app.transport());
            (snapshot, clock.loop_revision)
        };
        let restarted = self.observed_loop_revision != loop_revision;
        self.observed_loop_revision = loop_revision;
        if restarted
            || (self.pending_player_commands == 0
                && self.player_snapshot.track_id != snapshot.track_id)
        {
            self.playback_revision = self.playback_revision.wrapping_add(1);
        }
        if self.pending_player_commands == 0 {
            if self.player_snapshot.track_id != snapshot.track_id {
                self.playing_track = None;
            }
            let structural =
                restarted || player_structural_changed(&self.player_snapshot, &snapshot);
            // GPUI flushes PlayerChanged after this update, so subscribers see reconciled state.
            self.update_player_snapshot(|player| *player = snapshot, cx);
            if structural {
                self.published_playback_position = Some((
                    self.player_snapshot.track_id,
                    self.player_snapshot.current_time,
                ));
                cx.notify();
            } else if should_emit_playback_tick(
                self.published_playback_position,
                &self.player_snapshot,
            ) {
                self.published_playback_position = Some((
                    self.player_snapshot.track_id,
                    self.player_snapshot.current_time,
                ));
                self.playback_tick.update(cx, |tick, cx| {
                    tick.0 = tick.0.wrapping_add(1);
                    cx.notify();
                });
            }
        } else if restarted {
            let mut notify_tick = false;
            if self.player_snapshot.track_id == snapshot.track_id {
                self.player_snapshot.current_time = snapshot.current_time;
                notify_tick = should_emit_playback_tick(
                    self.published_playback_position,
                    &self.player_snapshot,
                );
                if notify_tick {
                    self.published_playback_position = Some((
                        self.player_snapshot.track_id,
                        self.player_snapshot.current_time,
                    ));
                }
            }
            if notify_tick {
                self.playback_tick.update(cx, |tick, cx| {
                    tick.0 = tick.0.wrapping_add(1);
                    cx.notify();
                });
            }
            cx.notify();
        }
    }

    pub fn player_snapshot(&self) -> &PlayerStateSnapshot {
        &self.player_snapshot
    }

    pub(super) fn update_player_snapshot(
        &mut self,
        update: impl FnOnce(&mut PlayerStateSnapshot),
        cx: &mut Context<Self>,
    ) {
        let previous = (self.player_snapshot.track_id, self.player_snapshot.status);
        update(&mut self.player_snapshot);
        let snapshot = &self.player_snapshot;
        if previous != (snapshot.track_id, snapshot.status) {
            self.plugin_services.emit(
                HostEvent::PlayerChanged {
                    now_playing: WorkbenchHost::now_playing_from_snapshot(snapshot),
                },
                cx,
            );
        }
    }

    /// Project a deterministic playback snapshot without opening an OS audio device.
    pub fn set_playback_preview(
        &mut self,
        snapshot: PlayerStateSnapshot,
        track: Option<TrackRow>,
        cx: &mut Context<Self>,
    ) {
        self.update_player_snapshot(|player| *player = snapshot, cx);
        self.playing_track = track;
        self.playback_revision = self.playback_revision.wrapping_add(1);
        self.published_playback_position = Some((
            self.player_snapshot.track_id,
            self.player_snapshot.current_time,
        ));
        self.playback_tick.update(cx, |tick, cx| {
            tick.0 = tick.0.wrapping_add(1);
            cx.notify();
        });
        cx.notify();
    }

    pub(crate) fn playing_track(&self) -> Option<&TrackRow> {
        let id = self.player_snapshot.track_id?;
        self.playing_track.as_ref().filter(|row| row.id == id)
    }

    pub fn player(&self) -> &mm_app::PlayerTransport {
        self.app.transport()
    }

    pub(super) fn enqueue_player<T: Send + 'static>(
        &mut self,
        command: impl FnOnce(&AppService) -> T + Send + 'static,
        finish: impl FnOnce(&mut Self, T, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) {
        let (reply, result) = futures::channel::oneshot::channel();
        let sent = self.player_commands.send(Box::new(move |app| {
            let _ = reply.send(command(app));
        }));
        drop(sent);
        self.pending_player_commands += 1;
        cx.notify();
        cx.spawn(async move |this: WeakEntity<Self>, cx| {
            let result = result.await;
            let _ = this.update(cx, |state, cx| {
                state.pending_player_commands -= 1;
                if let Ok(value) = result {
                    finish(state, value, cx);
                }
                state.refresh_player(cx);
                state.ensure_position_timer(cx);
            });
        })
        .detach();
    }

    pub(super) fn run_transport(
        &mut self,
        command: impl FnOnce(&mm_app::PlayerTransport) + Send + 'static,
        cx: &mut Context<Self>,
    ) {
        self.enqueue_player(move |app| command(app.transport()), |_, (), _| {}, cx);
    }

    pub(crate) fn playback_revision(&self) -> u64 {
        self.playback_revision
    }

    pub(crate) fn playback_tick(&self) -> &Entity<PlaybackTick> {
        &self.playback_tick
    }

    pub(crate) fn cover_tick(&self) -> &Entity<CoverTick> {
        &self.cover_tick
    }

    pub fn toggle_play_pause(&mut self, cx: &mut Context<Self>) {
        if self.player_snapshot.track_id.is_none()
            && self.player_snapshot.status == PlayerStatus::Idle
        {
            let target_id = self
                .active_track_id
                .filter(|id| self.track_index_by_id(*id).is_some())
                .or_else(|| {
                    self.selected_track_ids
                        .iter()
                        .copied()
                        .find(|id| self.track_index_by_id(*id).is_some())
                })
                .or_else(|| self.tracks_page.rows.first().map(|row| row.id));
            if let Some(target_id) = target_id {
                self.play_track(target_id, cx);
                return;
            }
            self.install_queue_from_query(cx);
        }
        self.update_player_snapshot(
            |player| {
                player.status = match player.status {
                    PlayerStatus::Playing => PlayerStatus::Paused,
                    PlayerStatus::Paused => PlayerStatus::Playing,
                    status => status,
                };
            },
            cx,
        );
        self.run_transport(
            |player| {
                player.toggle_play_pause();
            },
            cx,
        );
    }

    pub(crate) fn toggle_spacebar_playback(&mut self, cx: &mut Context<Self>) {
        if !self.text_editing() && !self.dialog_open() && !self.right_drawer_open() {
            self.toggle_play_pause(cx);
        }
    }

    pub fn play_next(&mut self, cx: &mut Context<Self>) {
        self.navigate_queue(false, cx);
    }

    pub fn play_previous(&mut self, cx: &mut Context<Self>) {
        self.navigate_queue(true, cx);
    }

    fn navigate_queue(&mut self, previous: bool, cx: &mut Context<Self>) {
        self.project_queue_navigation(previous, cx);
        self.sync_selection_slice(cx);
        let clock = self.playback_clock.clone();
        self.run_transport(
            move |player| {
                PlaybackClock::reposition(&clock, player, || {
                    if previous {
                        player.play_previous();
                    } else {
                        player.play_next(false);
                    }
                });
            },
            cx,
        );
    }

    fn project_queue_navigation(&mut self, previous: bool, cx: &mut Context<Self>) {
        let player = &self.player_snapshot;
        if previous && player.status == PlayerStatus::Playing && player.current_time > 3.0 {
            self.player_snapshot.current_time = 0.0;
            self.playback_revision = self.playback_revision.wrapping_add(1);
            return;
        }
        let queue = &player.queue;
        let target = if matches!(player.mode, PlaybackMode::Random | PlaybackMode::Shuffle)
            && queue.len() > 1
        {
            // The audio player owns random choice and shuffle history.
            if player.track_id.is_none() {
                self.update_player_snapshot(|player| player.status = PlayerStatus::Loading, cx);
            }
            None
        } else {
            let current = queue
                .iter()
                .position(|item| Some(item.id) == player.track_id);
            match (previous, current, player.mode) {
                (true, Some(index @ 1..), _) => queue.get(index - 1),
                (true, _, PlaybackMode::RepeatAll) => queue.last(),
                (true, _, _) | (false, None, _) => queue.first(),
                (false, Some(index), PlaybackMode::RepeatAll | PlaybackMode::RepeatOne) => {
                    queue.get(index + 1).or_else(|| queue.first())
                }
                (false, _, PlaybackMode::Random | PlaybackMode::Shuffle) => queue.first(),
                (false, Some(index), _) => queue.get(index + 1),
            }
        };
        if let Some(track_id) = target.map(|item| item.id) {
            self.project_track(track_id, false, cx);
        } else {
            self.playback_revision = self.playback_revision.wrapping_add(1);
        }
    }

    pub fn stop_playback(&mut self, cx: &mut Context<Self>) {
        self.playback_revision = self.playback_revision.wrapping_add(1);
        self.playing_track = None;
        let snapshot = self.unloaded_player_snapshot();
        self.update_player_snapshot(|player| *player = snapshot, cx);
        self.run_transport(mm_app::PlayerTransport::stop, cx);
    }

    pub(super) fn unloaded_player_snapshot(&mut self) -> PlayerStateSnapshot {
        let snapshot = &mut self.player_snapshot;
        PlayerStateSnapshot {
            volume: snapshot.volume,
            muted: snapshot.muted,
            mode: snapshot.mode,
            queue: std::mem::take(&mut snapshot.queue),
            ..PlayerStateSnapshot::default()
        }
    }

    pub fn seek(&mut self, seconds: f64, cx: &mut Context<Self>) {
        self.seek_with_resume(seconds, false, cx);
    }

    /// Seeks the loaded track and guarantees it ends up playing (click-to-audition).
    pub fn seek_and_play(&mut self, seconds: f64, cx: &mut Context<Self>) {
        self.seek_with_resume(seconds, true, cx);
    }

    fn seek_with_resume(&mut self, seconds: f64, resume: bool, cx: &mut Context<Self>) {
        let Some(track_id) = self.player_snapshot.track_id else {
            return;
        };
        if !seconds.is_finite() {
            return;
        }
        let seconds = seconds.clamp(0.0, self.player_snapshot.duration.max(0.0));
        // Optimistic: the seek command resumes playback atomically on the output thread.
        if resume && self.player_snapshot.status == PlayerStatus::Paused {
            self.update_player_snapshot(|player| player.status = PlayerStatus::Playing, cx);
        }
        let expected_loop = self.observed_loop_revision;
        let clock = self.playback_clock.clone();
        let (expected_generation, manual_revision) = {
            let clock = clock.lock().expect("playback clock");
            (self.player().playback_generation(), clock.manual_revision)
        };
        #[cfg(test)]
        let before_seek = self.before_seek_for_test.take();
        self.player_snapshot.current_time = seconds;
        self.run_transport(
            move |player| {
                let (valid, expected_generation) = {
                    let mut clock = clock.lock().expect("playback clock");
                    // A queued manual restart owns the seek; natural restarts never retarget it.
                    let expected_generation = if clock.manual_revision != manual_revision {
                        clock.manual_generation
                    } else {
                        expected_generation
                    };
                    let valid = clock.observe(player).track_id == Some(track_id)
                        && clock.loop_revision == expected_loop;
                    clock.repositioning = valid;
                    (valid, expected_generation)
                };
                if valid {
                    #[cfg(test)]
                    if let Some(before_seek) = before_seek {
                        before_seek();
                    }
                    let applied = if resume {
                        player.seek_and_play_if_generation(seconds, expected_generation)
                    } else {
                        player.seek_if_generation(seconds, expected_generation)
                    };
                    let mut clock = clock.lock().expect("playback clock");
                    if !applied {
                        clock.loop_revision = clock.loop_revision.wrapping_add(1);
                    }
                    clock.finish_reposition(player);
                }
            },
            cx,
        );
    }

    /// Update the live player gain without writing settings.
    pub fn preview_volume(&mut self, volume: f64, cx: &mut Context<Self>) {
        let volume = volume.clamp(0.0, 1.0);
        if !volume.is_finite() {
            return;
        }
        let muted = volume == 0.0;
        if self.player_snapshot.volume == volume && self.player_snapshot.muted == muted {
            return;
        }
        self.player_snapshot.volume = volume;
        self.player_snapshot.muted = muted;
        self.pending_gain_commands += 1;
        self.enqueue_player(
            move |app| app.transport().set_volume(volume),
            |state, (), _| state.pending_gain_commands -= 1,
            cx,
        );
    }

    pub fn set_volume(&mut self, volume: f64, cx: &mut Context<Self>) {
        let volume = volume.clamp(0.0, 1.0);
        if !volume.is_finite() {
            return;
        }
        self.preview_volume(volume, cx);
        let mut playback = self.settings.playback;
        if (playback.volume - volume).abs() < 0.000_1 {
            return;
        }
        playback.volume = volume;
        self.write_patch(
            SettingsPatch {
                playback: Some(Some(playback)),
                ..SettingsPatch::default()
            },
            cx,
        );
    }

    pub fn toggle_mute(&mut self, cx: &mut Context<Self>) {
        let muted = !self.player_snapshot.muted;
        self.player_snapshot.muted = muted;
        self.pending_gain_commands += 1;
        self.enqueue_player(
            move |app| app.transport().set_muted(muted),
            |state, (), _| state.pending_gain_commands -= 1,
            cx,
        );
    }

    pub fn set_playback_mode(&mut self, mode: PlaybackMode, cx: &mut Context<Self>) {
        let mut playback = self.settings.playback;
        playback.mode = mode;
        self.write_patch(
            SettingsPatch {
                playback: Some(Some(playback)),
                ..SettingsPatch::default()
            },
            cx,
        );
    }

    pub fn cycle_playback_mode(&mut self, cx: &mut Context<Self>) {
        let next = match self.player_snapshot.mode {
            PlaybackMode::Sequential => PlaybackMode::RepeatAll,
            PlaybackMode::RepeatAll => PlaybackMode::RepeatOne,
            PlaybackMode::RepeatOne => PlaybackMode::Random,
            PlaybackMode::Random => PlaybackMode::Shuffle,
            PlaybackMode::Shuffle => PlaybackMode::Sequential,
        };
        self.set_playback_mode(next, cx);
    }

    pub fn dismiss_player_error(&mut self, cx: &mut Context<Self>) {
        self.player_snapshot.error_message = None;
        self.run_transport(mm_app::PlayerTransport::dismiss_error, cx);
    }

    #[cfg(test)]
    pub(crate) fn gate_player_for_test(
        &mut self,
        cx: &mut Context<Self>,
    ) -> std::sync::mpsc::Sender<()> {
        let (resume, gate) = std::sync::mpsc::channel();
        self.run_transport(
            move |_| {
                let _ = gate.recv();
            },
            cx,
        );
        resume
    }

    #[cfg(test)]
    pub(crate) fn player_worker_idle_for_test(&self) -> bool {
        self.pending_player_commands == 0
    }

    #[cfg(test)]
    pub(crate) fn signal_after_player_commands_for_test(
        &mut self,
        cx: &mut Context<Self>,
    ) -> std::sync::mpsc::Receiver<()> {
        let (done, receiver) = std::sync::mpsc::channel();
        self.run_transport(
            move |_| {
                let _ = done.send(());
            },
            cx,
        );
        receiver
    }

    #[cfg(test)]
    pub(crate) fn freeze_position_timer_for_test(&mut self) {
        self.position_timer_frozen = true;
    }

    #[cfg(test)]
    pub(crate) fn refresh_player_for_test(&mut self, cx: &mut Context<Self>) {
        self.refresh_player(cx);
    }
}

fn player_structural_changed(prev: &PlayerStateSnapshot, next: &PlayerStateSnapshot) -> bool {
    prev.status != next.status
        || prev.track_id != next.track_id
        || prev.title != next.title
        || prev.artist != next.artist
        || prev.album != next.album
        || prev.has_cover != next.has_cover
        || prev.cover_hash != next.cover_hash
        || prev.container != next.container
        || prev.codec != next.codec
        || prev.bit_depth != next.bit_depth
        || prev.sample_rate != next.sample_rate
        || prev.bitrate != next.bitrate
        || prev.is_transcoded != next.is_transcoded
        || prev.duration != next.duration
        || prev.volume != next.volume
        || prev.muted != next.muted
        || prev.mode != next.mode
        || (!Arc::ptr_eq(&prev.queue, &next.queue) && prev.queue != next.queue)
        || prev.error_message != next.error_message
}

fn should_emit_playback_tick(
    published: Option<(Option<i64>, f64)>,
    next: &PlayerStateSnapshot,
) -> bool {
    let Some((prev_track, prev_time)) = published else {
        return true;
    };
    if prev_track != next.track_id {
        return true;
    }
    let delta = (next.current_time - prev_time).abs();
    if delta <= f64::EPSILON {
        return false;
    }
    if next.status != PlayerStatus::Playing {
        return true;
    }
    let clock_second = |seconds: f64| -> i64 {
        if seconds.is_finite() && seconds >= 0.0 {
            seconds as i64
        } else {
            0
        }
    };
    clock_second(prev_time) != clock_second(next.current_time) || delta >= 0.25
}
