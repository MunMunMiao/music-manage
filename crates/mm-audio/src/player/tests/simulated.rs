//! The output engine's state machine on a virtual clock ([`SimulatedOutput`], decision 13):
//! natural ends, advance errors, wakeups, and the pause-grace suspension, with exact assertions.

use super::*;

struct Playhead {
    previous: Option<f64>,
}

impl Playhead {
    fn observe(&mut self, snap: &PlayerStateSnapshot) -> bool {
        if snap.status != PlayerStatus::Playing {
            return false;
        }
        let reset = self
            .previous
            .is_some_and(|previous| previous > 0.12 && snap.current_time + 0.08 < previous);
        self.previous = Some(snap.current_time);
        reset
    }
}

/// How often a playing playhead jumps back to the start in `snaps`.
fn playhead_resets(snaps: &[PlayerStateSnapshot]) -> usize {
    let mut playhead = Playhead { previous: None };
    snaps.iter().filter(|snap| playhead.observe(snap)).count()
}

fn brief(snaps: &[PlayerStateSnapshot]) -> String {
    snaps
        .iter()
        .map(|snap| {
            format!(
                "{:?} #{:?} t={:.3} err={}",
                snap.status,
                snap.track_id,
                snap.current_time,
                snap.error_message.is_some()
            )
        })
        .collect::<Vec<_>>()
        .join(", ")
}

fn assert_end_pauses_reset_time(snaps: &[PlayerStateSnapshot]) {
    assert!(
        snaps
            .iter()
            .filter(|snap| snap.status == PlayerStatus::Paused)
            .all(|snap| snap.current_time == 0.0),
        "end pauses should reset time: {}",
        brief(snaps)
    );
}

fn assert_advance_error_preserved(sim: &mut SimulatedOutput) {
    let player = sim.player.clone();
    let published = sim.published();
    let state = player.state();
    assert_eq!(
        state.status,
        PlayerStatus::Error,
        "state drifted: {}",
        brief(&published)
    );
    assert!(
        state.error_message.is_some(),
        "state error_message cleared: {}",
        brief(&published)
    );
    assert_end_pauses_reset_time(&published);
    assert_end_pauses_reset_time(&sim.polled);
    assert!(
        sim.polled
            .iter()
            .any(|snap| snap.status == PlayerStatus::Error && snap.error_message.is_some()),
        "poll never saw Error: {}",
        brief(&sim.polled)
    );
    assert!(
        published
            .iter()
            .any(|snap| snap.status == PlayerStatus::Error && snap.error_message.is_some()),
        "watch never saw Error: {}",
        brief(&published)
    );

    // The failed advance stopped output: the stream is suspended and the loop parked.
    assert!(player.is_stream_suspended());
    assert_eq!(sim.engine.next_wait(), OutputWait::Forever);
    let wakes = sim.wakes();
    sim.advance(Duration::from_millis(300));
    assert_eq!(sim.wakes(), wakes, "a failed advance must not keep ticking");

    // Neither time nor a later wake (such as a stale decoder's) clears the error.
    sim.wake(Some(Cmd::Wake));
    let settled = player.state();
    assert_eq!(settled.status, PlayerStatus::Error);
    assert_eq!(settled.error_message, state.error_message);
    let latest = player.subscribe().borrow().clone();
    assert_eq!(latest.status, PlayerStatus::Error);
    assert_eq!(latest.error_message, state.error_message);
}

#[test]
fn natural_end_resets_playhead_and_preserves_advance_errors() {
    let dir = tempfile::tempdir().unwrap();
    let wav = dir.path().join("loop.wav");
    write_sine(&wav, 0.3);

    {
        let player = headless_player();
        player.set_mode(PlaybackMode::RepeatOne);
        player.set_queue(vec![queue_item(1)]);
        let mut sim = SimulatedOutput::new(&player);
        assert!(sim.load(source_for(&wav, 1, 0.3), true));
        sim.advance(Duration::from_secs(1));

        let published = sim.published();
        assert_end_pauses_reset_time(&published);
        let loop_backs = published
            .windows(2)
            .filter(|pair| {
                pair[0].status == PlayerStatus::Paused
                    && pair[0].current_time == 0.0
                    && pair[0].track_id == Some(1)
                    && pair[1].status == PlayerStatus::Playing
                    && pair[1].current_time == 0.0
                    && pair[1].track_id == Some(1)
            })
            .count();
        assert!(
            loop_backs >= 2,
            "a 0.3 s RepeatOne track should loop back to Playing at least twice in 1 s: {}",
            brief(&published)
        );
        assert!(
            playhead_resets(&published) >= 1,
            "watch never saw the playhead reset: {}",
            brief(&published)
        );
        assert!(
            playhead_resets(&sim.polled) >= 1,
            "poll never saw the playhead reset: {}",
            brief(&sim.polled)
        );
        // The end pause and the restart happen inside the wake that detects the end.
        assert!(
            sim.polled
                .iter()
                .all(|snap| { snap.status == PlayerStatus::Playing && snap.track_id == Some(1) }),
            "RepeatOne left Playing between wakes: {}",
            brief(&sim.polled)
        );
        let state = player.state();
        assert_eq!(state.track_id, Some(1));
        assert_eq!(state.status, PlayerStatus::Playing);
        let subscribed = player.subscribe();
        assert_eq!(subscribed.borrow().status, PlayerStatus::Playing);
        assert_eq!(subscribed.borrow().track_id, Some(1));
        // Looping restarts in place: the stream never suspends and every period is rendered.
        assert!(!player.is_stream_suspended());
        assert_eq!(sim.callbacks(), 100);
    }

    {
        let player = headless_player();
        player.set_mode(PlaybackMode::Sequential);
        player.set_queue(vec![queue_item(1)]);
        let mut sim = SimulatedOutput::new(&player);
        assert!(sim.load(source_for(&wav, 1, 0.3), true));
        sim.advance(Duration::from_secs(1));

        let state = player.state();
        assert_eq!(state.status, PlayerStatus::Paused, "{}", brief(&sim.polled));
        assert_eq!(state.current_time, 0.0);
        assert_eq!(state.track_id, Some(1));
        let latest = player.subscribe().borrow().clone();
        assert_eq!(latest.status, PlayerStatus::Paused);
        assert_eq!(latest.current_time, 0.0);
        let published = sim.published();
        assert_end_pauses_reset_time(&published);
        assert!(
            sim.polled
                .iter()
                .any(|snap| snap.status == PlayerStatus::Paused && snap.current_time == 0.0),
            "poll missed terminal pause: {}",
            brief(&sim.polled)
        );
        let end = published
            .iter()
            .position(|snap| snap.status == PlayerStatus::Paused && snap.current_time == 0.0)
            .unwrap_or_else(|| panic!("watch missed terminal pause: {}", brief(&published)));
        assert!(
            published[end..]
                .iter()
                .all(|snap| snap.status == PlayerStatus::Paused),
            "the end of a sequential queue must stay paused: {}",
            brief(&published)
        );
        // The stream is kept for the pause grace, so the loop's only wake is its deadline.
        assert!(matches!(sim.engine.next_wait(), OutputWait::Deadline(_)));
    }

    {
        let player = headless_player();
        let missing = dir.path().join("missing-next.wav");
        player.set_mode(PlaybackMode::Sequential);
        player.set_queue(vec![queue_item(1), queue_item(2)]);
        player.set_track_resolver(Some(Arc::new({
            let wav = wav.clone();
            move |item: &PlayerQueueItem| {
                let path = if item.id == 2 { &missing } else { &wav };
                Ok(source_for(path, item.id, 0.3))
            }
        })));
        let mut sim = SimulatedOutput::new(&player);
        assert!(sim.load(source_for(&wav, 1, 0.3), true));
        sim.advance(Duration::from_secs(1));
        assert_advance_error_preserved(&mut sim);
    }

    {
        let player = headless_player();
        player.set_mode(PlaybackMode::Sequential);
        player.set_queue(vec![queue_item(1), queue_item(2)]);
        player.set_track_resolver(Some(Arc::new({
            let wav = wav.clone();
            move |item: &PlayerQueueItem| {
                if item.id == 2 {
                    Err(TrackResolveError::NotFound(item.id))
                } else {
                    Ok(source_for(&wav, item.id, 0.3))
                }
            }
        })));
        let mut sim = SimulatedOutput::new(&player);
        assert!(sim.load(source_for(&wav, 1, 0.3), true));
        sim.advance(Duration::from_secs(1));
        assert_advance_error_preserved(&mut sim);
        assert_eq!(
            player.state().error_message.as_deref(),
            Some("Track 2 not found")
        );
    }
}

#[test]
fn output_loop_parks_when_idle_paused_or_stopped_and_ticks_while_playing() {
    let dir = tempfile::tempdir().unwrap();
    let wav = dir.path().join("idle_wake.wav");
    write_sine(&wav, 2.0);
    let player = headless_player();
    let mut sim = SimulatedOutput::new(&player);

    assert_eq!(sim.engine.next_wait(), OutputWait::Forever);
    let wakes = sim.wakes();
    sim.advance(Duration::from_millis(250));
    assert_eq!(
        sim.wakes() - wakes,
        0,
        "idle AudioPlayer must sleep in rx.recv() with 0 periodic wakeups"
    );

    assert!(sim.load(source_for(&wav, 1, 2.0), false));
    assert_eq!(player.state().status, PlayerStatus::Paused);
    assert_eq!(sim.engine.next_wait(), OutputWait::Forever);
    let wakes = sim.wakes();
    sim.advance(Duration::from_millis(250));
    assert_eq!(
        sim.wakes() - wakes,
        0,
        "paused AudioPlayer must sleep with 0 periodic wakeups"
    );

    // A parked loop handles a command on the wake that delivers it; no timeout is involved
    // (`recv_next_cmd` maps `Forever` to `recv()`, see `output_wait_maps_to_the_blocking_receive`).
    let (wakes, sent_at) = (sim.wakes(), sim.now());
    sim.resume();
    assert_eq!(sim.wakes() - wakes, 1);
    assert_eq!(sim.now(), sent_at);
    assert_eq!(player.state().status, PlayerStatus::Playing);
    assert!(!player.is_stream_suspended());

    let wakes = sim.wakes();
    sim.advance(Duration::from_millis(200));
    assert_eq!(
        sim.wakes() - wakes,
        10,
        "active playback should tick every {OUTPUT_TICK:?}"
    );
    assert!((player.state().current_time - 0.2).abs() < 1.0e-9);
    assert!(player.measure_rms() > 0.01);
    assert_eq!(player.telemetry().buffer_underruns, 0);

    sim.pause();
    assert_eq!(
        sim.engine.next_wait(),
        OutputWait::Deadline(sim.now() + DEFAULT_PAUSE_SUSPEND_GRACE)
    );
    let wakes = sim.wakes();
    sim.advance(Duration::from_millis(250));
    assert_eq!(
        sim.wakes() - wakes,
        0,
        "re-paused AudioPlayer must return to 0 periodic wakeups"
    );

    sim.stop();
    assert_eq!(sim.engine.next_wait(), OutputWait::Forever);
    let wakes = sim.wakes();
    sim.advance(Duration::from_millis(250));
    assert_eq!(
        sim.wakes() - wakes,
        0,
        "stopped AudioPlayer must return to 0 periodic wakeups"
    );

    assert!(sim.load(source_for(&wav, 2, 2.0), true));
    assert_eq!(player.state().status, PlayerStatus::Playing);
    sim.stop();
}

#[test]
fn output_wait_maps_to_the_blocking_receive() {
    let now = Instant::now();
    assert_eq!(OutputWait::Tick.wake_at(now), Some(now + OUTPUT_TICK));
    assert_eq!(OutputWait::Deadline(now).wake_at(now), Some(now));
    assert_eq!(OutputWait::Forever.wake_at(now), None);

    let (tx, rx) = mpsc::channel();
    // A command that is already queued ends every wait at once, a parked `recv()` included.
    for wait in [
        OutputWait::Tick,
        OutputWait::Deadline(now + Duration::from_secs(3600)),
        OutputWait::Forever,
    ] {
        tx.send(Cmd::Wake).unwrap();
        assert!(matches!(
            recv_next_cmd(&rx, wait, now),
            Some(Some(Cmd::Wake))
        ));
    }
    // A deadline that has passed is a timeout wake, and leaves the queued command in place.
    tx.send(Cmd::Wake).unwrap();
    let later = now + Duration::from_millis(1);
    assert!(matches!(
        recv_next_cmd(&rx, OutputWait::Deadline(now), later),
        Some(None)
    ));
    assert!(matches!(
        recv_next_cmd(&rx, OutputWait::Forever, later),
        Some(Some(Cmd::Wake))
    ));
    drop(tx);
    assert!(recv_next_cmd(&rx, OutputWait::Forever, later).is_none());
    assert!(recv_next_cmd(&rx, OutputWait::Tick, later).is_none());
}

#[test]
fn stream_suspends_on_stop_and_after_pause_grace_and_resumes_on_play() {
    let dir = tempfile::tempdir().unwrap();
    let wav = dir.path().join("idle_suspend.wav");
    write_sine(&wav, 4.0);
    let player = headless_player();
    let grace = Duration::from_millis(40);
    player.set_pause_suspend_grace(grace);
    let mut sim = SimulatedOutput::new(&player);
    assert!(player.is_stream_suspended());

    assert!(sim.load(source_for(&wav, 1, 4.0), true));
    assert!(!player.is_stream_suspended());
    sim.advance(Duration::from_millis(100));
    assert_eq!(sim.callbacks(), 10);
    assert!(player.measure_rms() > 0.01);

    // Stop suspends the stream within the command, with 0 callbacks or wakes afterward.
    sim.stop();
    assert!(player.is_stream_suspended());
    let (callbacks, wakes) = (sim.callbacks(), sim.wakes());
    sim.advance(Duration::from_millis(80));
    assert_eq!(
        sim.callbacks() - callbacks,
        0,
        "stopped stream must have 0 hardware/drain callbacks"
    );
    assert_eq!(sim.wakes() - wakes, 0);

    // Playing again resumes the stream within the load command.
    assert!(sim.load(source_for(&wav, 2, 4.0), true));
    assert!(!player.is_stream_suspended());
    let callbacks = sim.callbacks();
    sim.advance(Duration::from_millis(50));
    assert_eq!(sim.callbacks() - callbacks, 5);
    assert!(player.measure_rms() > 0.01);

    // A pause inside the grace keeps the stream; resuming cancels the pending suspend.
    sim.pause();
    assert!(!player.is_stream_suspended());
    assert_eq!(
        sim.engine.next_wait(),
        OutputWait::Deadline(sim.now() + grace)
    );
    sim.advance(Duration::from_millis(10));
    assert!(!player.is_stream_suspended());
    sim.resume();
    assert!(!player.is_stream_suspended());
    assert_eq!(sim.engine.next_wait(), OutputWait::Tick);
    sim.advance(grace * 2);
    assert!(
        !player.is_stream_suspended(),
        "a cancelled grace must not suspend playback"
    );

    // A pause that outlives the grace suspends the stream on the one wake scheduled for it.
    sim.pause();
    let control = control_of(&sim.engine);
    let paused_frame = control.frame_position.load(Ordering::Relaxed);
    let paused_time = player.state().current_time;
    let wakes = sim.wakes();
    sim.advance(grace - Duration::from_nanos(1));
    assert!(!player.is_stream_suspended());
    assert_eq!(sim.wakes(), wakes);
    sim.advance(Duration::from_nanos(1));
    assert!(
        player.is_stream_suspended(),
        "stream did not suspend after pause grace window"
    );
    assert_eq!(sim.wakes() - wakes, 1);
    assert_eq!(sim.engine.next_wait(), OutputWait::Forever);
    let (callbacks, wakes) = (sim.callbacks(), sim.wakes());
    sim.advance(Duration::from_millis(100));
    assert_eq!(
        sim.callbacks() - callbacks,
        0,
        "paused stream after grace must have 0 callbacks"
    );
    assert_eq!(
        sim.wakes() - wakes,
        0,
        "paused stream after grace must have 0 output loop wakes"
    );

    // Resume from a suspended pause restarts the stream within the command and continues
    // from the paused position.
    sim.resume();
    assert!(!player.is_stream_suspended());
    assert_eq!(player.state().status, PlayerStatus::Playing);
    assert_eq!(control.frame_position.load(Ordering::Relaxed), paused_frame);
    let callbacks = sim.callbacks();
    sim.advance(Duration::from_millis(50));
    assert_eq!(sim.callbacks() - callbacks, 5);
    assert!(player.measure_rms() > 0.01);
    assert!(
        Arc::ptr_eq(&control_of(&sim.engine), &control),
        "resume must not reload"
    );
    assert_eq!(
        control.frame_position.load(Ordering::Relaxed),
        paused_frame + 5 * 480,
        "resume must continue from the paused frame"
    );
    assert!(player.state().current_time > paused_time);
    assert_eq!(player.telemetry().buffer_underruns, 0);
    sim.stop();
    assert!(player.is_stream_suspended());
}

#[test]
fn end_of_queue_pause_grace_suspends_stream_automatically() {
    let dir = tempfile::tempdir().unwrap();
    let wav = dir.path().join("short_end.wav");
    write_sine(&wav, 0.12);
    let player = headless_player();
    let grace = Duration::from_millis(40);
    player.set_pause_suspend_grace(grace);
    let mut sim = SimulatedOutput::new(&player);
    assert!(sim.load(source_for(&wav, 1, 0.12), true));

    let mut ticks = 0;
    while player.state().status == PlayerStatus::Playing {
        assert!(ticks < 50, "0.12 s track never reached its natural end");
        sim.advance(OUTPUT_TICK);
        ticks += 1;
    }
    assert_eq!(player.state().status, PlayerStatus::Paused);
    assert_eq!(player.state().current_time, 0.0);
    assert!(
        !player.is_stream_suspended(),
        "the end keeps the stream for the grace"
    );
    sim.advance(grace - Duration::from_nanos(1));
    assert!(!player.is_stream_suspended());
    sim.advance(Duration::from_nanos(1));
    assert!(
        player.is_stream_suspended(),
        "stream did not auto-suspend after natural end of queue"
    );
    assert_eq!(sim.engine.next_wait(), OutputWait::Forever);
    let (callbacks, wakes) = (sim.callbacks(), sim.wakes());
    sim.advance(Duration::from_millis(80));
    assert_eq!(sim.callbacks() - callbacks, 0);
    assert_eq!(sim.wakes() - wakes, 0);
}

#[test]
fn headless_drain_parks_while_the_stream_is_suspended() {
    let player = headless_player();
    let mut engine = OutputEngine::new(Arc::clone(&player.shared), true);
    engine.open_backend();
    let gate = match &engine.backend.as_ref().unwrap().stream {
        StreamHandle::Headless { gate, .. } => Arc::clone(gate),
        _ => panic!("a forced-headless backend drains on a thread"),
    };
    let parked = || gate.parked.load(Ordering::SeqCst);
    // Waits below are for another thread to get scheduled; none of them is a latency bound.
    let patience = Duration::from_secs(30);

    assert!(player.is_stream_suspended());
    assert!(wait_until(parked, patience), "a new drain must park");
    assert_eq!(player.stream_callback_count(), 0);

    engine.ensure_stream_playing().unwrap();
    assert!(!player.is_stream_suspended());
    assert!(wait_until(|| player.stream_callback_count() > 0, patience));

    // Callbacks are counted under the gate lock, so none can be counted after the suspend
    // returns, even with a period in flight. The drain then parks on the gate, and a parked
    // drain leaves `wait_open` only when the gate reopens.
    engine.suspend_stream_now();
    assert!(player.is_stream_suspended());
    let suspended_callbacks = player.stream_callback_count();
    assert!(wait_until(parked, patience), "a suspended drain must park");
    assert_eq!(
        player.stream_callback_count(),
        suspended_callbacks,
        "suspended stream must have 0 drain callbacks"
    );

    engine.ensure_stream_playing().unwrap();
    assert!(!player.is_stream_suspended());
    assert!(wait_until(
        || player.stream_callback_count() > suspended_callbacks,
        patience
    ));
    drop(engine);
}

// Needs a real output device: it checks that pausing a cpal stream stops the device's own
// callback thread, which only the OS audio stack can show. The state machine behind it is
// covered deterministically by `stream_suspends_on_stop_and_after_pause_grace_and_resumes_on_play`;
// the stop-to-play and pause-to-resume latencies are measured by the
// `native_dsp_pipeline_and_hardware_idle_benchmark` in tests/perf_and_stress.rs.
#[ignore = "real audio device: checks that a paused cpal stream stops calling back; run with --ignored on a machine with audio output"]
#[test]
fn real_device_stream_stops_callbacks_on_stop_and_pause_grace() {
    let dir = tempfile::tempdir().unwrap();
    let wav = dir.path().join("hw_idle.wav");
    write_sine(&wav, 4.0);
    let player = AudioPlayer::new();
    player.set_volume(0.0);
    player.set_pause_suspend_grace(Duration::from_millis(40));

    assert!(player.load_and_play(source_for(&wav, 1, 4.0), false));
    if player.state().error_message.is_some() {
        // No hardware output device on this host; the simulated output covers the engine.
        return;
    }
    assert!(wait_until(
        || !player.is_stream_suspended() && player.stream_callback_count() > 0,
        Duration::from_secs(2)
    ));

    player.stop();
    assert!(player.is_stream_suspended());
    let cb_stopped = player.stream_callback_count();
    thread::sleep(Duration::from_millis(120));
    assert_eq!(
        player.stream_callback_count() - cb_stopped,
        0,
        "hardware stream kept firing callbacks after stop()"
    );

    assert!(player.load_and_play(source_for(&wav, 2, 4.0), false));
    assert!(!player.is_stream_suspended());
    let cb_playing = player.stream_callback_count();
    assert!(wait_until(
        || player.stream_callback_count() > cb_playing,
        Duration::from_secs(2)
    ));

    player.pause();
    assert!(
        wait_until(|| player.is_stream_suspended(), Duration::from_secs(1)),
        "hardware stream did not suspend after pause grace"
    );
    let cb_paused = player.stream_callback_count();
    thread::sleep(Duration::from_millis(120));
    assert_eq!(
        player.stream_callback_count() - cb_paused,
        0,
        "hardware stream kept firing callbacks after pause grace"
    );

    player.resume();
    assert!(!player.is_stream_suspended());
    let cb_resumed = player.stream_callback_count();
    assert!(wait_until(
        || player.stream_callback_count() > cb_resumed,
        Duration::from_secs(2)
    ));
    assert_eq!(player.telemetry().buffer_underruns, 0);
    player.stop();
}

#[test]
fn seek_if_generation_rejects_a_seek_from_before_the_natural_end_reload() {
    let dir = tempfile::tempdir().unwrap();
    let wav = dir.path().join("tone.wav");
    write_sine(&wav, 0.3);
    for (mode, next_id) in [(PlaybackMode::RepeatOne, 1), (PlaybackMode::Sequential, 2)] {
        let player = headless_player();
        player.set_mode(mode);
        player.set_queue(vec![queue_item(1), queue_item(2)]);
        player.set_track_resolver(Some(Arc::new({
            let wav = wav.clone();
            move |item| Ok(source_for(&wav, item.id, 0.3))
        })));
        let mut sim = SimulatedOutput::new(&player);
        assert!(sim.load(source_for(&wav, 1, 0.3), false));
        let before_end = player.playback_generation();
        sim.resume();
        // The wake that sees the end pauses (+1 generation) and reloads (+1) before it takes
        // the next command, so a seek sent in between carries `before_end + 1`.
        let mut ticks = 0;
        while player.playback_generation() == before_end {
            assert!(ticks < 50, "{mode:?} did not reach the natural end");
            sim.advance(OUTPUT_TICK);
            ticks += 1;
        }
        let ended_generation = before_end + 1;
        assert_eq!(player.playback_generation(), ended_generation + 1);
        assert!(
            sim.published()
                .iter()
                .any(|snap| snap.status == PlayerStatus::Paused
                    && snap.current_time == 0.0
                    && snap.track_id == Some(1)),
            "{mode:?} published no end pause: {}",
            brief(&sim.published())
        );

        assert!(!sim.send(|reply| Cmd::SeekIfGeneration {
            seconds: 0.2,
            expected_generation: ended_generation,
            resume: false,
            reply,
        }));
        sim.pause();
        let reloaded = player.state();
        assert_eq!(reloaded.track_id, Some(next_id));
        assert_eq!(reloaded.status, PlayerStatus::Paused);
        assert_eq!(reloaded.current_time, 0.0);
        assert!(!sim.send(|reply| Cmd::SeekIfGeneration {
            seconds: 0.2,
            expected_generation: before_end,
            resume: false,
            reply,
        }));
        assert_eq!(player.state(), reloaded);
    }
}

#[test]
fn resolver_error_stops_playback_and_drops_previous_metadata() {
    let dir = tempfile::tempdir().unwrap();
    let wav = dir.path().join("alpha.wav");
    write_sine(&wav, 1.0);
    let player = headless_player();
    let mut alpha = source_for(&wav, 1, 8.0);
    alpha.title = "Alpha".into();
    alpha.artist = Some("Alpha Artist".into());
    alpha.album = Some("Alpha Album".into());
    alpha.container = "wav".into();
    alpha.codec = "pcm_s16le".into();
    alpha.has_cover = true;
    alpha.cover_hash = Some("alpha-cover".into());

    player.set_mode(PlaybackMode::Sequential);
    player.set_queue(vec![queue_item(1), queue_item(2)]);
    player.set_track_resolver(Some(Arc::new({
        let wav = wav.clone();
        move |item: &PlayerQueueItem| {
            if item.id == 2 {
                Err(TrackResolveError::Lookup("boom".into()))
            } else {
                let mut source = source_for(&wav, item.id, 8.0);
                source.title = "Alpha".into();
                source.artist = Some("Alpha Artist".into());
                source.album = Some("Alpha Album".into());
                Ok(source)
            }
        }
    })));
    let mut sim = SimulatedOutput::new(&player);
    assert!(sim.load(alpha, true));
    let playing = player.state();
    assert_eq!(playing.status, PlayerStatus::Playing);
    assert_eq!(playing.track_id, Some(1));
    assert_eq!(playing.artist.as_deref(), Some("Alpha Artist"));
    assert_eq!(playing.album.as_deref(), Some("Alpha Album"));
    assert_eq!(playing.container.as_deref(), Some("wav"));
    assert_eq!(playing.codec.as_deref(), Some("pcm_s16le"));

    let generation = player.playback_generation();
    assert!(!sim.send(|reply| Cmd::PlayNext { auto: false, reply }));
    assert_ne!(player.playback_generation(), generation);
    let failed = player.state();
    assert_eq!(failed.status, PlayerStatus::Error);
    // The queue holds only the id: nothing of track 1 may survive into track 2's error.
    assert_eq!(failed.track_id, Some(2));
    assert_eq!(failed.title, "");
    assert_eq!(failed.error_message.as_deref(), Some("boom"));
    assert_eq!(failed.artist, None);
    assert_eq!(failed.album, None);
    assert_eq!(failed.container, None);
    assert_eq!(failed.codec, None);
    assert!(!failed.has_cover);
    assert_eq!(failed.cover_hash, None);
    assert_eq!(failed.bit_depth, None);
    assert_eq!(failed.sample_rate, None);
    assert_eq!(failed.bitrate, None);
    assert_eq!(failed.duration, 0.0);
    assert_eq!(failed.current_time, 0.0);
    assert!(!failed.is_transcoded);
    {
        let model = lock_mutex(&player.shared.model);
        assert!(!model.loaded);
        assert!(model.active.is_none());
        assert!(!model.playback_armed);
    }
    sim.advance(Duration::from_millis(80));
    let settled = player.state();
    assert_eq!(settled.status, PlayerStatus::Error);
    assert_eq!(settled.current_time, 0.0);
    assert_eq!(settled.track_id, Some(2));
    assert_eq!(player.measure_rms(), 0.0);
}
