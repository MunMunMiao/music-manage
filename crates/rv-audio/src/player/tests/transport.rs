//! Transport, queue and snapshot behaviour through a real [`AudioPlayer`].
//!
//! These run the player's own threads: the output thread, a feeder, and the headless drain on a
//! real-time clock; several also run FFmpeg. Their waits are hang guards for those threads and
//! processes. The state machine itself is covered on a virtual clock in `simulated.rs`.

use super::*;
use std::process::Command;

#[test]
fn native_format_matrix_rejects_cue_and_non_rodio_codecs() {
    assert!(is_native_rodio_format("mp3", "mp3", None, None));
    assert!(is_native_rodio_format(" FLAC ", "FLAC", None, None));
    assert!(is_native_rodio_format("ogg", "vorbis", None, None));
    assert!(is_native_rodio_format("oga", "vorbis", None, None));
    assert!(is_native_rodio_format("wav", "pcm", None, None));
    assert!(is_native_rodio_format("wav", "pcm_u8", None, None));
    assert!(is_native_rodio_format("wav", "pcm_s16le", None, None));
    assert!(is_native_rodio_format("wav", "pcm_s24le", None, None));
    assert!(is_native_rodio_format("wav", "pcm_s32le", None, None));
    assert!(is_native_rodio_format("wav", "pcm_f32le", None, None));
    assert!(is_native_rodio_format("m4a", "aac", None, None));
    assert!(is_native_rodio_format("mp4", "aac", None, None));
    assert!(is_native_rodio_format("aac", "aac", None, None));
    assert!(!is_native_rodio_format("wav", "pcm_s16le", Some(0), None));
    assert!(!is_native_rodio_format(
        "wav",
        "pcm_s16le",
        None,
        Some(1000)
    ));
    assert!(!is_native_rodio_format("m4a", "alac", None, None));
    assert!(!is_native_rodio_format("ape", "ape", None, None));
    assert!(!is_native_rodio_format("wv", "wavpack", None, None));
    assert!(!is_native_rodio_format("wavpack", "wavpack", None, None));
    assert!(!is_native_rodio_format("wma", "wma", None, None));
    assert!(!is_native_rodio_format("dsf", "dsd_lsbf", None, None));
    assert!(!is_native_rodio_format("dff", "dsdiff", None, None));
    assert!(!is_native_rodio_format("tta", "tta", None, None));
    assert!(!is_native_rodio_format("shn", "shorten", None, None));
    assert!(!is_native_rodio_format("mpc", "mpc", None, None));
    assert!(!is_native_rodio_format("ogg", "opus", None, None));
    assert!(!is_native_rodio_format("opus", "opus", None, None));
}

#[test]
fn track_row_maps_into_a_source() {
    let row = TrackRow {
        id: 7,
        title: None,
        artist: Some("A".into()),
        album: Some("B".into()),
        album_artist: None,
        codec: "flac".into(),
        container: "flac".into(),
        duration_ms: 1200,
        bitrate: Some(900),
        sample_rate: Some(48_000),
        bit_depth: Some(16),
        channels: Some(2),
        genre: None,
        has_cover: true,
        cover_hash: Some("dead".into()),
        missing: false,
        scan_error: false,
        year: None,
        track_no: None,
        track_total: None,
        disc_no: None,
        disc_total: None,
        cue_path: Some("album.cue".into()),
        cue_track_no: Some(2),
        cue_start_ms: Some(1000),
        cue_end_ms: Some(2000),
        size_bytes: 10,
        mtime: 3,
        added_at: "now".into(),
        writable: true,
        path: "/music/a.flac".into(),
    };
    let source = AudioTrackSource::from_track_row(&row);
    assert_eq!(source.track_id, Some(7));
    assert_eq!(source.title, "");
    assert_eq!(source.file_path, PathBuf::from("/music/a.flac"));
    assert_eq!(source.cue_start_ms, Some(1000));
    assert_eq!(source.replay_gain_db, None);
    assert!(!is_native_rodio_format(
        &source.container,
        &source.codec,
        source.cue_start_ms,
        source.cue_end_ms
    ));
}

#[test]
fn position_snapshots_share_the_queue_allocation_and_keep_json_compatible() {
    let player = headless_player();
    player.set_queue(vec![queue_item(1), queue_item(2)]);
    let before = player.state();
    {
        let mut model = player.lock_model();
        model.snapshot.current_time = 0.02;
        publish(&mut model, &player.shared.watch);
    }
    let after = player.state();
    assert_eq!(
        before.queue.as_ptr(),
        after.queue.as_ptr(),
        "progress must not deep-copy the queue"
    );
    assert_eq!(
        after.queue.as_ptr(),
        player.subscribe().borrow().queue.as_ptr()
    );
    let json = serde_json::to_value(&after).unwrap();
    assert_eq!(json["queue"].as_array().unwrap().len(), 2);
    assert_eq!(
        serde_json::from_value::<PlayerStateSnapshot>(json).unwrap(),
        after
    );
}

#[test]
fn queue_modes_transport_and_reactive_state() {
    let dir = tempfile::tempdir().unwrap();
    let wav = dir.path().join("long.wav");
    write_sine(&wav, 8.0);
    let player = headless_player();
    let rx = player.subscribe();
    assert_eq!(rx.borrow().status, PlayerStatus::Idle);
    let items = vec![queue_item(1), queue_item(2), queue_item(3)];
    player.set_queue(items.clone());
    assert_eq!(rx.borrow().queue.len(), 3);
    let json = serde_json::to_value(player.state()).unwrap();
    assert_eq!(json["status"], "idle");
    assert_eq!(json["trackId"], serde_json::Value::Null);
    assert_eq!(json["isTranscoded"], false);
    assert_eq!(json["mode"], "sequential");
    assert!(json.get("url").is_none());

    player.set_mode(PlaybackMode::Shuffle);
    assert_eq!(player.state().mode, PlaybackMode::Shuffle);
    player.set_track_resolver(Some(Arc::new({
        let wav = wav.clone();
        move |item: &PlayerQueueItem| Ok(source_for(&wav, item.id, 8.0))
    })));
    let rolls = Arc::new(AtomicU64::new(0));
    let rolls_for_fn = Arc::clone(&rolls);
    player.set_random_source(move || {
        let _ = rolls_for_fn.fetch_add(1, Ordering::Relaxed);
        0.0
    });

    assert!(player.play_next(false));
    assert_eq!(player.state().track_id, Some(1));
    assert!(player.play_next(false));
    assert_eq!(player.state().track_id, Some(2));
    assert!(player.play_next(false));
    assert_eq!(player.state().track_id, Some(3));
    player.set_queue(vec![queue_item(1), queue_item(2)]);
    assert!(player.play_next(false));
    assert_eq!(player.state().track_id, Some(1));

    player.set_current_time_for_test(1.0);
    assert!(player.play_previous());
    assert_eq!(player.state().track_id, Some(2));
    player.set_current_time_for_test(5.0);
    assert!(player.state().status == PlayerStatus::Playing);
    let generation = player.playback_generation();
    assert!(player.play_previous());
    assert_eq!(player.playback_generation(), generation);
    assert_eq!(player.state().track_id, Some(2));
    assert!(player.state().current_time < 0.2);

    player.set_mode(PlaybackMode::Sequential);
    player.set_queue(vec![queue_item(1), queue_item(2), queue_item(3)]);
    assert!(player.load_and_play(source_for(&wav, 2, 8.0), true));
    assert!(player.play_next(false));
    assert_eq!(player.state().track_id, Some(3));
    assert!(!player.play_next(false));
    player.set_current_time_for_test(1.0);
    assert!(player.play_previous());
    assert_eq!(player.state().track_id, Some(2));

    player.set_mode(PlaybackMode::RepeatAll);
    assert!(player.load_and_play(source_for(&wav, 3, 8.0), true));
    assert!(player.play_next(false));
    assert_eq!(player.state().track_id, Some(1));
    player.set_current_time_for_test(0.2);
    assert!(player.play_previous());
    assert_eq!(player.state().track_id, Some(3));

    player.set_mode(PlaybackMode::RepeatOne);
    assert!(player.load_and_play(source_for(&wav, 2, 8.0), true));
    assert!(player.play_next(true));
    assert_eq!(player.state().track_id, Some(2));
    assert!(player.play_next(false));
    assert_eq!(player.state().track_id, Some(3));

    player.set_mode(PlaybackMode::Random);
    player.set_random_source(|| 0.5);
    assert!(player.load_and_play(source_for(&wav, 1, 8.0), true));
    assert!(player.play_next(false));
    assert_eq!(player.state().track_id, Some(2));
    player.set_current_time_for_test(0.5);
    assert!(player.play_previous());
    assert_eq!(player.state().track_id, Some(1));

    player.pause();
    assert_eq!(player.state().status, PlayerStatus::Paused);
    assert!(player.toggle_play_pause());
    assert_eq!(player.state().status, PlayerStatus::Playing);
    player.pause();
    player.resume();
    assert_eq!(player.state().status, PlayerStatus::Playing);

    player.set_volume(f64::NAN);
    assert_eq!(player.state().volume, 1.0);
    assert!(!player.state().muted);
    player.set_volume(2.0);
    assert_eq!(player.state().volume, 1.0);
    player.set_volume(0.0);
    assert!(player.state().muted);
    player.set_volume(0.25);
    assert!(!player.state().muted);
    player.set_muted(true);
    player.set_mode(PlaybackMode::Shuffle);
    let queue = player.state().queue.clone();
    // `stop` returns once the output thread handled it.
    player.stop();
    let stopped = player.state();
    assert_eq!(stopped.status, PlayerStatus::Idle);
    assert_eq!(stopped.volume, 0.25);
    assert!(stopped.muted);
    assert_eq!(stopped.mode, PlaybackMode::Shuffle);
    assert_eq!(stopped.queue, queue);
    assert_eq!(stopped.track_id, None);
    assert_eq!(stopped.current_time, 0.0);
    assert!(!player.toggle_play_pause());

    assert!(!player.load_and_play(source_for(&dir.path().join("missing.wav"), 9, 1.0), true));
    assert_eq!(player.state().status, PlayerStatus::Error);
    assert!(player.state().error_message.is_some());
    player.dismiss_error();
    assert_eq!(player.state().error_message, None);
    assert_eq!(player.state().status, PlayerStatus::Error);

    player
        .set_eq_bands(vec![EqBand {
            freq_hz: 1000.0,
            gain_db: 3.0,
            q: None,
        }])
        .unwrap();
    assert!(
        player
            .set_eq_bands(vec![EqBand {
                freq_hz: 10.0,
                gain_db: 1.0,
                q: Some(0.0)
            }])
            .is_err()
    );
    player.set_transcode_fallback(false);
}

#[test]
fn seek_if_generation_updates_position_for_current_playback() {
    let dir = tempfile::tempdir().unwrap();
    let wav = dir.path().join("tone.wav");
    write_sine(&wav, 3.0);
    let player = headless_player();
    assert_eq!(player.playback_generation(), 0);
    assert!(!player.seek_if_generation(1.25, 0));
    assert!(player.load_track(source_for(&wav, 1, 3.0), false));

    let generation = player.playback_generation();
    assert_ne!(generation, 0);
    assert!(player.seek_if_generation(1.25, generation));
    assert_eq!(player.state().current_time, 1.25);
    assert_eq!(player.playback_generation(), generation);
}

#[test]
fn seek_if_generation_rejects_replaced_or_stopped_playback() {
    let dir = tempfile::tempdir().unwrap();
    let wav = dir.path().join("tone.wav");
    write_sine(&wav, 3.0);
    let source = source_for(&wav, 1, 3.0);
    let player = headless_player();
    assert!(player.load_track(source.clone(), false));

    let before_load = player.playback_generation();
    assert!(player.load_and_play(source, false));
    player.pause();
    let reloaded = player.state();
    let before_stop = player.playback_generation();
    assert_ne!(before_stop, before_load);
    assert!(!player.seek_if_generation(1.25, before_load));
    assert_eq!(player.state(), reloaded);

    player.stop();
    let stopped = player.state();
    assert_eq!(stopped.status, PlayerStatus::Idle);
    assert_eq!(stopped.current_time, 0.0);
    assert_ne!(player.playback_generation(), before_stop);
    assert!(!player.seek_if_generation(1.25, before_stop));
    assert_eq!(player.state(), stopped);
}

#[test]
fn native_wav_playback_seek_rms_and_natural_advance() {
    let dir = tempfile::tempdir().unwrap();
    let wav = dir.path().join("tone.wav");
    write_sine(&wav, 3.0);
    let player = headless_player();
    assert!(player.load_and_play(source_for(&wav, 1, 3.0), true));
    assert_eq!(player.state().status, PlayerStatus::Playing);
    assert!(!player.state().is_transcoded);
    assert!(wait_until(
        || player.measure_rms() > 0.01 && player.state().current_time > 0.0,
        Duration::from_secs(2)
    ));
    player.set_muted(true);
    assert_eq!(player.measure_rms(), 0.0);
    player.toggle_mute();
    assert!(wait_until(
        || player.measure_rms() > 0.01,
        Duration::from_secs(2)
    ));
    player.seek(1.25);
    let after_seek = player.state().current_time;
    assert!(
        (0.9..1.7).contains(&after_seek),
        "current_time after seek was {after_seek}"
    );
    player.seek(-3.0);
    assert!(
        player.state().current_time < 0.2,
        "{}",
        player.state().current_time
    );
    player.seek(f64::NAN);
    assert!(
        player.state().current_time < 0.2,
        "{}",
        player.state().current_time
    );
    player.seek(100.0);
    assert!(
        player.state().current_time <= 3.05,
        "{}",
        player.state().current_time
    );

    let short = dir.path().join("short.wav");
    write_sine(&short, 0.3);
    let player = headless_player();
    player.set_queue(vec![queue_item(1), queue_item(2)]);
    let track_two_resolutions = Arc::new(AtomicU64::new(0));
    player.set_track_resolver(Some(Arc::new({
        let short = short.clone();
        let track_two_resolutions = Arc::clone(&track_two_resolutions);
        move |item: &PlayerQueueItem| {
            if item.id == 2 {
                track_two_resolutions.fetch_add(1, Ordering::Relaxed);
            }
            Ok(source_for(&short, item.id, 0.3))
        }
    })));
    assert!(player.load_and_play(source_for(&short, 1, 0.3), false));
    assert!(wait_until(
        || player.state().track_id == Some(2),
        Duration::from_secs(3)
    ));

    player.stop();
    player.set_mode(PlaybackMode::RepeatOne);
    let snapshots = player.subscribe();
    {
        // Hold the lock used by play_next so the restart cannot overwrite the pause.
        let _random = lock_mutex(&player.shared.random);
        assert!(player.load_and_play(source_for(&short, 1, 0.3), true));
        assert!(
            wait_until(
                || {
                    let state = snapshots.borrow();
                    state.track_id == Some(1)
                        && state.status == PlayerStatus::Paused
                        && state.current_time == 0.0
                },
                Duration::from_secs(3),
            ),
            "RepeatOne did not pause at the natural end of track 1"
        );
    }
    assert!(
        wait_until(
            || {
                let state = player.state();
                assert_eq!(state.track_id, Some(1));
                state.status == PlayerStatus::Playing && player.measure_rms() > 0.01
            },
            Duration::from_secs(3),
        ),
        "RepeatOne did not resume audible playback on track 1"
    );
    drop(player);
    assert_eq!(
        track_two_resolutions.load(Ordering::Relaxed),
        1,
        "track 2 should only be resolved during sequential playback"
    );
}

#[test]
fn cue_and_non_native_formats_use_ffmpeg_when_fallback_is_enabled() {
    let ffmpeg = crate::test_support::ffmpeg();
    let dir = tempfile::tempdir().unwrap();
    let wav = dir.path().join("wide.wav");
    write_sine(&wav, 0.8);
    let opus = dir.path().join("tone.opus");
    let status = Command::new(&ffmpeg)
        .args(["-y", "-hide_banner", "-loglevel", "error", "-i"])
        .arg(&wav)
        .args(["-c:a", "libopus"])
        .arg(&opus)
        .status()
        .unwrap();
    assert!(status.success(), "opus encode");
    let alac = dir.path().join("tone.m4a");
    let status = Command::new(ffmpeg)
        .args(["-y", "-hide_banner", "-loglevel", "error", "-i"])
        .arg(&wav)
        .args(["-c:a", "alac"])
        .arg(&alac)
        .status()
        .unwrap();
    assert!(status.success(), "alac encode");

    let player = headless_player();
    let mut cue = source_for(&wav, 4, 0.4);
    cue.cue_start_ms = Some(100);
    cue.cue_end_ms = Some(500);
    cue.container = "wav".into();
    cue.codec = "pcm_s16le".into();
    assert!(!player.load_and_play(cue.clone(), false));
    assert_eq!(player.state().status, PlayerStatus::Error);
    let paused_started = Instant::now();
    assert!(player.load_track(cue.clone(), true));
    let paused_elapsed = paused_started.elapsed();
    assert!(
        paused_elapsed < Duration::from_millis(450),
        "paused transcode load stalled for {paused_elapsed:?}"
    );
    let paused = player.state();
    assert_eq!(paused.status, PlayerStatus::Paused);
    assert_eq!(paused.current_time, 0.0);
    assert!(paused.is_transcoded);
    let generation = player.playback_generation();
    assert!(player.seek_if_generation(0.2, generation));
    assert_eq!(player.state().current_time, 0.2);
    assert_eq!(player.playback_generation(), generation);
    assert!(player.load_and_play(cue, true));
    assert!(player.state().is_transcoded);
    assert!(wait_until(
        || player.measure_rms() > 0.01,
        Duration::from_secs(2)
    ));

    let mut opus_source = source_for(&opus, 5, 0.8);
    opus_source.container = "opus".into();
    opus_source.codec = "opus".into();
    assert!(!player.load_and_play(opus_source.clone(), false));
    assert_eq!(player.state().status, PlayerStatus::Error);
    assert!(player.load_and_play(opus_source, true));
    assert!(player.state().is_transcoded);
    assert!(wait_until(
        || player.state().status == PlayerStatus::Playing,
        Duration::from_secs(2)
    ));
    player.seek(0.35);
    thread::sleep(Duration::from_millis(100));
    let after_seek = player.state().current_time;
    assert!(
        after_seek >= 0.30,
        "transcoded current_time snapped back to {after_seek}"
    );

    let mut alac_source = source_for(&alac, 6, 0.8);
    alac_source.container = "m4a".into();
    alac_source.codec = "alac".into();
    assert!(player.load_and_play(alac_source, true));
    assert!(player.state().is_transcoded);
}

#[test]
fn device_open_failure_falls_back_to_headless_playback() {
    let dir = tempfile::tempdir().unwrap();
    let wav = dir.path().join("tone.wav");
    write_sine(&wav, 0.4);
    FORCE_DEVICE_FAILURE.store(true, Ordering::SeqCst);
    let player = AudioPlayer::new();
    let mut events = player.subscribe();
    let played = player.load_and_play(source_for(&wav, 1, 0.4), true);
    FORCE_DEVICE_FAILURE.store(false, Ordering::SeqCst);
    assert!(played);
    assert_eq!(player.state().status, PlayerStatus::Playing);
    assert!(
        events
            .borrow_and_update()
            .error_message
            .as_deref()
            .unwrap()
            .contains("audio device unavailable")
    );
    player.dismiss_error();
    assert_eq!(player.state().error_message, None);
    assert!(wait_until(
        || player.measure_rms() > 0.01,
        Duration::from_secs(2)
    ));
}

#[test]
fn flac_decodes_natively_when_ffmpeg_can_write_it() {
    let ffmpeg = crate::test_support::ffmpeg();
    let dir = tempfile::tempdir().unwrap();
    let seed_wav = dir.path().join("seed.wav");
    write_sine(&seed_wav, 0.4);
    let flac = dir.path().join("tone.flac");
    let output = Command::new(ffmpeg)
        .args(["-y", "-hide_banner", "-loglevel", "error", "-i"])
        .arg(&seed_wav)
        .args(["-c:a", "flac"])
        .arg(&flac)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "ffmpeg flac encode failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let player = headless_player();
    let mut source = source_for(&flac, 3, 0.4);
    source.container = "flac".into();
    source.codec = "flac".into();
    assert!(player.load_and_play(source, false));
    assert!(!player.state().is_transcoded);
    assert!(wait_until(
        || player.measure_rms() > 0.01,
        Duration::from_secs(2)
    ));
}

#[test]
fn set_mode_same_value_preserves_shuffle_pool() {
    let player = headless_player();
    player.set_mode(PlaybackMode::Shuffle);
    {
        let mut model = lock_mutex(&player.shared.model);
        model.shuffle_pool = vec![11, 22, 33];
    }
    let mut watch = player.subscribe();
    watch.borrow_and_update();
    player.set_mode(PlaybackMode::Shuffle);
    assert!(
        !watch.has_changed().unwrap(),
        "unchanged set_mode must not publish"
    );
    {
        let model = lock_mutex(&player.shared.model);
        assert_eq!(model.snapshot.mode, PlaybackMode::Shuffle);
        assert_eq!(model.shuffle_pool, vec![11, 22, 33]);
    }
    player.set_mode(PlaybackMode::Sequential);
    assert!(watch.has_changed().unwrap());
    {
        let model = lock_mutex(&player.shared.model);
        assert_eq!(model.snapshot.mode, PlaybackMode::Sequential);
        assert!(model.shuffle_pool.is_empty());
    }
}

#[test]
fn set_volume_preserving_mute_keeps_mute_across_loads() {
    let dir = tempfile::tempdir().unwrap();
    let wav = dir.path().join("mute.wav");
    write_sine(&wav, 0.4);
    let player = headless_player();
    player.toggle_mute();
    assert!(player.state().muted);
    assert_eq!(output_gain(&player.state()), 0.0);

    player.set_volume_preserving_mute(0.6);
    let kept = player.state();
    assert!(kept.muted);
    assert_eq!(kept.volume, 0.6);
    assert_eq!(output_gain(&kept), 0.0);

    assert!(player.load_and_play(source_for(&wav, 1, 0.4), true));
    let playing = player.state();
    assert_eq!(playing.status, PlayerStatus::Playing);
    assert!(playing.muted);
    assert_eq!(playing.volume, 0.6);
    assert_eq!(output_gain(&playing), 0.0);
    assert_eq!(player.measure_rms(), 0.0);

    player.set_volume(0.6);
    let audible = player.state();
    assert!(!audible.muted);
    assert_eq!(audible.volume, 0.6);
    assert_eq!(output_gain(&audible), 0.6_f32);

    player.set_volume_preserving_mute(0.0);
    let silenced = player.state();
    assert!(silenced.muted);
    assert_eq!(silenced.volume, 0.0);
    assert_eq!(output_gain(&silenced), 0.0);
}

#[test]
fn stream_window_omits_duration_cap_without_cue_end() {
    let mut source = source_for(Path::new("tone.wav"), 1, 120.0);
    source.duration_ms = 120_000;
    source.cue_start_ms = None;
    source.cue_end_ms = None;
    assert_eq!(stream_window(&source, 0.0), (None, None));
    assert_eq!(stream_window(&source, 5.0), (Some(5_000.0), None));

    source.cue_end_ms = Some(90_000);
    assert_eq!(stream_window(&source, 0.0), (None, Some(90_000.0)));
    assert_eq!(stream_window(&source, 5.0), (Some(5_000.0), Some(85_000.0)));
}

#[test]
fn cue_seek_at_end_stays_paused_and_natural_end_advances() {
    crate::test_support::ffmpeg();
    let dir = tempfile::tempdir().unwrap();
    let wav = dir.path().join("cue.wav");
    write_sine(&wav, 1.0);
    let mut cue = source_for(&wav, 1, 1.0);
    cue.cue_start_ms = Some(100);
    cue.cue_end_ms = Some(400);
    let player = headless_player();
    let cache = PlaybackCache::new(dir.path().join("cached"));
    cache.set_limit(256 * 1024);
    player.set_playback_cache(cache.clone());
    player.set_queue(vec![queue_item(1), queue_item(2)]);
    let watch = player.subscribe();
    player.set_track_resolver(Some(Arc::new(move |item| {
        let before_advance = watch.borrow();
        assert_eq!(before_advance.track_id, Some(1));
        assert_eq!(before_advance.status, PlayerStatus::Paused);
        assert_eq!(before_advance.current_time, 0.0);
        Ok(source_for(&wav, item.id, 1.0))
    })));
    assert!(player.load_track(cue.clone(), true));
    assert!(wait_until(
        || cache.status(256 * 1024).unwrap().files == 1,
        Duration::from_secs(2)
    ));
    assert_eq!(player.state().duration, 0.3);

    player.seek(9.0);
    thread::sleep(Duration::from_millis(100));
    let state = player.state();
    assert_eq!(state.status, PlayerStatus::Paused);
    assert_eq!(state.track_id, Some(1));
    assert_eq!(state.current_time, 0.3);
    assert_eq!(cache.status(256 * 1024).unwrap().files, 1);

    player.seek(-10.0);
    assert_eq!(player.state().current_time, 0.0);
    assert_eq!(player.state().status, PlayerStatus::Paused);
    player.resume();
    assert!(wait_until(
        || player.state().track_id == Some(2),
        Duration::from_secs(2)
    ));

    cue.cue_end_ms = cue.cue_start_ms;
    assert_eq!(stream_window(&cue, 0.0), (Some(100.0), None));
    assert!(player.load_and_play(cue, true));
    assert_eq!(player.state().status, PlayerStatus::Playing);
    assert!(player.state().is_transcoded);
    player.stop();
    assert_eq!(player.state().status, PlayerStatus::Idle);
    assert_eq!(player.state().queue.len(), 2);
}

#[test]
fn shared_cache_lets_a_second_player_play_during_a_paused_fill() {
    let dir = tempfile::tempdir().unwrap();
    let wav = dir.path().join("long.wav");
    write_sine(&wav, 12.0);
    let mut source = source_for(&wav, 1, 12.0);
    source.cue_start_ms = Some(0);
    let cache = PlaybackCache::new(dir.path().join("cache"));
    cache.set_limit(8 * 1024 * 1024);
    let first = headless_player();
    let second = headless_player();
    first.set_playback_cache(cache.clone());
    second.set_playback_cache(cache.clone());

    assert!(first.load_track(source.clone(), true));
    assert_eq!(first.state().status, PlayerStatus::Paused);
    assert_eq!(cache.status(8 * 1024 * 1024).unwrap().files, 0);
    assert!(second.load_and_play(source, true));
    assert!(wait_until(
        || second.measure_rms() > 0.1,
        Duration::from_secs(2)
    ));
    assert_eq!(first.state().status, PlayerStatus::Paused);
}

#[test]
fn stopped_paused_stream_releases_backpressured_decoder() {
    crate::test_support::ffmpeg();
    let dir = tempfile::tempdir().unwrap();
    let wav = dir.path().join("long.wav");
    write_sine(&wav, 12.0);
    let player = headless_player();
    let mut source = source_for(&wav, 1, 12.0);
    source.cue_start_ms = Some(0);
    assert!(player.load_track(source.clone(), true));
    thread::sleep(Duration::from_millis(100));
    let called = Instant::now();
    player.seek(1.0);
    assert_eq!(player.state().current_time, 1.0);
    player.stop();
    assert_eq!(player.state().status, PlayerStatus::Idle);
    assert!(called.elapsed() < Duration::from_secs(2));
    assert!(player.load_and_play(source, true));
    let called = Instant::now();
    drop(player);
    assert!(called.elapsed() < Duration::from_secs(2));
}

#[test]
fn corrupted_native_header_falls_back_to_ffmpeg_and_records_telemetry() {
    let ffmpeg = crate::test_support::ffmpeg();
    let dir = tempfile::tempdir().unwrap();
    let seed_wav = dir.path().join("seed.wav");
    write_sine(&seed_wav, 0.5);
    // Encode Opus in Ogg container, then mislabel metadata as native WAV/PCM so rodio/Symphonia
    // rejects the header while FFmpeg decodes it cleanly via transcode fallback!
    let disguised = dir.path().join("corrupted-header.wav");
    let status = Command::new(ffmpeg)
        .args(["-y", "-hide_banner", "-loglevel", "error", "-i"])
        .arg(&seed_wav)
        .args(["-c:a", "libopus", "-f", "ogg"])
        .arg(&disguised)
        .status()
        .unwrap();
    assert!(status.success());

    let player = headless_player();
    player.reset_telemetry();
    let src = source_for(&disguised, 77, 0.5);
    assert!(src.is_native());

    // With fallback disabled, native header rejection surfaces an error.
    assert!(!player.load_and_play(src.clone(), false));
    assert_eq!(player.state().status, PlayerStatus::Error);
    assert_eq!(player.telemetry().decode_errors, 1);

    // With fallback enabled, player recovers seamlessly via FFmpeg PCM stream!
    assert!(player.load_and_play(src, true));
    assert!(player.state().is_transcoded);
    assert!(wait_until(
        || player.measure_rms() > 0.01,
        Duration::from_secs(2)
    ));
    let telem = player.telemetry();
    assert_eq!(telem.native_fallback_recoveries, 1);
    assert_eq!(telem.ffmpeg_fallback_decodes, 1);
    player.stop();
    assert_eq!(player.telemetry().ffmpeg_processes_active, 0);
}
