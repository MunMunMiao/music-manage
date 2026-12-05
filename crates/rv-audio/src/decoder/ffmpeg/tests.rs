use super::*;
use crate::decoder::decode_audio_to_pcm;
use crate::dsp::EqBand;
use std::path::PathBuf;
use std::process::Command;
use std::time::Instant;

#[cfg(unix)]
#[tokio::test]
async fn exited_decoder_delivers_delayed_pcm_inside_a_tokio_runtime() {
    use std::os::unix::fs::PermissionsExt;

    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("audio.wav");
    let binary = dir.path().join("decoder");
    std::fs::write(&input, b"audio").unwrap();
    std::fs::write(
        &binary,
        r#"#!/bin/sh
printf '\000\000\200\076\000\000\200\276'
(
/bin/sleep 0.8
printf '\000\000\100\076\000\000\100\276'
/bin/sleep 0.8
printf '\000\000\000'
/bin/sleep 0.8
printf '\077\000\000\000\277\000\000\200'
) &
exit 0
"#,
    )
    .unwrap();
    std::fs::set_permissions(&binary, std::fs::Permissions::from_mode(0o700)).unwrap();

    let mut chunk_lengths = Vec::new();
    let mut pcm = Vec::new();
    let summary = stream_audio_pcm(
        &input,
        |chunk| {
            chunk_lengths.push(chunk.len());
            pcm.extend_from_slice(chunk);
        },
        &DecodeOptions {
            ffmpeg_path: Some(binary),
            ..DecodeOptions::default()
        },
    )
    .unwrap();
    assert_eq!(summary.total_frames, 3);
    assert_eq!(pcm, [0.25, -0.25, 0.1875, -0.1875, 0.5, -0.5]);
    assert!(chunk_lengths.iter().all(|len| len % 2 == 0));
}

#[cfg(unix)]
#[test]
fn exited_decoder_drains_rapid_pcm_past_the_grace_period_under_backpressure() {
    use std::os::unix::fs::PermissionsExt;

    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("audio.wav");
    let binary = dir.path().join("decoder");
    std::fs::write(&input, b"audio").unwrap();
    std::fs::write(
        &binary,
        r#"#!/bin/sh
printf '\000\000\200\076\000\000\200\276'
(
/bin/sleep 0.25
dd if=/dev/zero bs=65536 count=24 2>/dev/null
printf '\000\000\000\077\000\000\000\277'
) &
exit 0
"#,
    )
    .unwrap();
    std::fs::set_permissions(&binary, std::fs::Permissions::from_mode(0o700)).unwrap();

    let mut pcm = Vec::new();
    let summary = stream_audio_pcm(
        &input,
        |chunk| {
            if pcm.is_empty() {
                // Stall the consumer long enough to fill the bounded queue and pass the deadline.
                thread::sleep(POST_EXIT_STDOUT_DRAIN_GRACE + Duration::from_millis(200));
            }
            pcm.extend_from_slice(chunk);
        },
        &DecodeOptions {
            ffmpeg_path: Some(binary),
            ..DecodeOptions::default()
        },
    )
    .unwrap();
    assert_eq!(summary.total_frames, 2 + 24 * 65536 / 8);
    assert_eq!(pcm.len() as u64, summary.total_frames * 2);
    assert_eq!(pcm[..2], [0.25, -0.25]);
    assert_eq!(pcm[pcm.len() - 2..], [0.5, -0.5]);
}

#[cfg(unix)]
#[test]
fn cancellation_reaps_decoder_even_after_stdout_closes() {
    use std::os::unix::fs::PermissionsExt;

    let dir = tempfile::Builder::new()
        .prefix("decoder's-")
        .tempdir()
        .unwrap();
    let wav = dir.path().join("audio.wav");
    let pid = dir.path().join("decoder.pid");
    let binary = dir.path().join("decoder");
    std::fs::write(&wav, b"audio").unwrap();
    std::fs::write(
        &binary,
        "#!/bin/sh\nexec 1>&-\nprintf '%s\\n' \"$$\" > \"$0.pid\"\nexec /bin/sleep 5\n",
    )
    .unwrap();
    std::fs::set_permissions(&binary, std::fs::Permissions::from_mode(0o700)).unwrap();
    let cancel = DecodeCancelToken::new();
    let worker_cancel = cancel.clone();
    let (done, completed) = std::sync::mpsc::channel();
    let worker = thread::spawn(move || {
        done.send(stream_audio_pcm(
            &wav,
            |_| {},
            &DecodeOptions {
                ffmpeg_path: Some(binary),
                cancel: Some(worker_cancel),
                ..DecodeOptions::default()
            },
        ))
        .unwrap();
    });
    // Wait for the helper to start and write its pid. Spawn latency is not what this test
    // asserts, and a loaded machine can take seconds; the cancellation bound below is.
    let started = std::time::Instant::now();
    while std::fs::metadata(&pid).map_or(true, |file| file.len() == 0) {
        assert!(started.elapsed() < Duration::from_secs(15));
        thread::sleep(Duration::from_millis(10));
    }
    thread::sleep(Duration::from_millis(40));
    cancel.cancel();
    let result = completed.recv_timeout(Duration::from_secs(2)).unwrap();
    assert_eq!(result.unwrap_err().code(), AudioDecodeErrorCode::Cancelled);
    worker.join().unwrap();
    assert!(
        !Command::new("/bin/kill")
            .args(["-0", std::fs::read_to_string(pid).unwrap().trim()])
            .stderr(Stdio::null())
            .status()
            .unwrap()
            .success()
    );
}

#[cfg(unix)]
#[test]
fn cancellation_does_not_wait_for_inherited_pipes() {
    use std::os::unix::fs::PermissionsExt;

    let dir = tempfile::tempdir().unwrap();
    let wav = dir.path().join("audio.wav");
    let binary = dir.path().join("decoder");
    let descendant_pid = dir.path().join("decoder.pid");
    std::fs::write(&wav, b"audio").unwrap();
    std::fs::write(
        &binary,
        "#!/bin/sh\n/bin/sleep 10 &\nprintf '%s\\n' \"$!\" > \"$0.pid\"\nwait\n",
    )
    .unwrap();
    std::fs::set_permissions(&binary, std::fs::Permissions::from_mode(0o700)).unwrap();
    let cancel = DecodeCancelToken::new();
    let options = DecodeOptions {
        ffmpeg_path: Some(binary),
        cancel: Some(cancel.clone()),
        ..DecodeOptions::default()
    };
    let (done, completed) = std::sync::mpsc::channel();
    let worker = thread::spawn(move || {
        done.send(stream_audio_pcm(&wav, |_| {}, &options)).unwrap();
    });
    // Wait for the helper shell to start and write its child pid. Spawn latency is not
    // what this test asserts, and a loaded machine can take seconds; the cancellation
    // bound below is the behaviour under test.
    let deadline = Instant::now() + Duration::from_secs(15);
    let pid = loop {
        if let Ok(pid) = std::fs::read_to_string(&descendant_pid)
            && !pid.trim().is_empty()
        {
            break pid;
        }
        assert!(Instant::now() < deadline);
        thread::sleep(Duration::from_millis(5));
    };
    cancel.cancel();
    let result = completed.recv_timeout(Duration::from_secs(2));
    assert!(
        Command::new("/bin/kill")
            .arg(pid.trim())
            .status()
            .unwrap()
            .success()
    );
    worker.join().unwrap();
    assert_eq!(
        result.unwrap().unwrap_err().code(),
        AudioDecodeErrorCode::Cancelled
    );
}

#[cfg(unix)]
#[test]
fn exited_decoder_drains_pcm_without_waiting_for_inherited_stdout() {
    assert_exited_decoder_drain("exec /bin/sleep 10");
}

#[cfg(unix)]
#[test]
fn exited_decoder_stderr_progress_does_not_extend_stdout_idle_grace() {
    assert_exited_decoder_drain(
        "/bin/sleep 1.5; printf 'decoder diagnostic' >&2; exec /bin/sleep 10",
    );
}

#[cfg(unix)]
#[tokio::test]
async fn stdout_eof_at_the_deadline_completes_with_inherited_stderr_open() {
    use std::pin::Pin;
    use std::task::{Context, Poll};

    struct DeadlineStdout {
        pipe: tokio::process::ChildStdout,
        first_poll: bool,
    }

    impl AsyncRead for DeadlineStdout {
        fn poll_read(
            mut self: Pin<&mut Self>,
            cx: &mut Context<'_>,
            buf: &mut tokio::io::ReadBuf<'_>,
        ) -> Poll<io::Result<()>> {
            // The cached child exit is the only ready event on the first poll.
            if std::mem::take(&mut self.first_poll) {
                return Poll::Pending;
            }
            let before = buf.filled().len();
            let result = Pin::new(&mut self.pipe).poll_read(cx, buf);
            if matches!(result, Poll::Ready(Ok(()))) && buf.filled().len() == before {
                // Make the real EOF win the pipe poll after the drain deadline expires.
                thread::sleep(POST_EXIT_STDOUT_DRAIN_GRACE);
            }
            result
        }
    }

    let mut child = tokio::process::Command::new("/bin/sh")
        .args([
            "-c",
            r#"exec 3<&0
(read -r keep_open <&3) >/dev/null &
printf '\000\000\200\076\000\000\200\276'
"#,
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let descendant_input = child.stdin.take().unwrap();
    let stdout = DeadlineStdout {
        pipe: child.stdout.take().unwrap(),
        first_poll: true,
    };
    let stderr = child.stderr.take().unwrap();
    assert!(child.wait().await.unwrap().success());
    let (tx, rx) = mpsc::sync_channel(2);
    drain_decoder(&mut child, &tx, stdout, stderr)
        .await
        .unwrap();
    drop(descendant_input);
    drop(tx);
    assert_eq!(
        pcm_f32le_to_samples(&rx.into_iter().flatten().collect::<Vec<_>>()),
        [0.25, -0.25]
    );
}

#[cfg(unix)]
fn assert_exited_decoder_drain(descendant: &str) {
    use std::os::unix::fs::PermissionsExt;

    let dir = tempfile::tempdir().unwrap();
    let wav = dir.path().join("audio.wav");
    let binary = dir.path().join("decoder");
    let descendant_pid = dir.path().join("decoder.pid");
    std::fs::write(&wav, b"audio").unwrap();
    std::fs::write(
        &binary,
        format!("#!/bin/sh\n({descendant}) &\nprintf '%s\\n' \"$!\" > \"$0.pid\"\ndd if=/dev/zero bs=8 count=4096 2>/dev/null\n"),
    )
    .unwrap();
    std::fs::set_permissions(&binary, std::fs::Permissions::from_mode(0o700)).unwrap();
    let (done, completed) = std::sync::mpsc::channel();
    let waiting = std::time::Instant::now();
    let worker = thread::spawn(move || {
        let summary = stream_audio_pcm(
            &wav,
            |_| {},
            &DecodeOptions {
                ffmpeg_path: Some(binary),
                ..DecodeOptions::default()
            },
        );
        done.send(summary).unwrap();
    });
    let result = completed.recv_timeout(POST_EXIT_STDOUT_DRAIN_GRACE + Duration::from_secs(1));
    let waited = waiting.elapsed();
    let pid = std::fs::read_to_string(descendant_pid).unwrap();
    assert!(
        Command::new("/bin/kill")
            .arg(pid.trim())
            .status()
            .unwrap()
            .success()
    );
    worker.join().unwrap();
    assert_eq!(result.unwrap().unwrap().total_frames, 4096);
    assert!(waited >= POST_EXIT_STDOUT_DRAIN_GRACE - Duration::from_millis(250));
}

/// Cancelling must not wait for a descendant of the killed decoder that still holds the
/// inherited pipe writers.
///
/// On Windows every inheritable handle is inherited, so that descendant also holds the test
/// harness's stdout/stderr. It is therefore release-gated: the test checks that it is still
/// alive when cancellation returns, then releases it and waits until it has exited, otherwise
/// nextest reports the test as leaky.
#[cfg(windows)]
#[test]
fn cancelled_decoder_releases_windows_pipe_workers_with_inherited_writers() {
    const FIXTURE: &str = "RV_AUDIO_DECODER_INHERITED_PIPES";
    const DESCENDANT: &str = "RV_AUDIO_DECODER_PIPE_DESCENDANT";
    // Caps a fixture whose test died before releasing it; normal runs release it at once.
    const HANG_GUARD: Duration = Duration::from_secs(60);
    // Waits for other processes to be scheduled; none of these is a latency bound.
    const PATIENCE: Duration = Duration::from_secs(30);
    // The fixture re-runs this test binary filtered to this test. Derive the libtest name from
    // the module path (minus the crate name) so moving the module cannot silently select nothing.
    let test_name = format!(
        "{}::cancelled_decoder_releases_windows_pipe_workers_with_inherited_writers",
        module_path!()
            .split_once("::")
            .expect("module path below the crate root")
            .1
    );
    let test_args = ["--exact", test_name.as_str()];
    let exe = std::env::current_exe().unwrap();
    if let Some(dir) = std::env::var_os(FIXTURE) {
        let dir = PathBuf::from(dir);
        let wait_for_release = || {
            let deadline = Instant::now() + HANG_GUARD;
            while !dir.join("release").exists() && Instant::now() < deadline {
                thread::sleep(Duration::from_millis(10));
            }
        };
        if std::env::var_os(DESCENDANT).is_some() {
            // Hold the decoder's inherited pipe writers, and an exclusive lock that tells
            // the test when this process has exited, until the test releases us.
            let alive = File::create(dir.join("alive")).unwrap();
            alive.lock().unwrap();
            std::fs::write(dir.join("ready"), []).unwrap();
            wait_for_release();
            return;
        }
        // The decoder, which cancellation kills: its child inherits stdout/stderr, the pipe
        // writers. Its own lock tells the test when it has exited too.
        let alive = File::create(dir.join("decoder-alive")).unwrap();
        alive.lock().unwrap();
        let mut descendant = Command::new(exe)
            .args(test_args)
            .env(DESCENDANT, "1")
            .spawn()
            .unwrap();
        wait_for_release();
        descendant.wait().unwrap();
        return;
    }

    // `true` once the fixture process holding this lock has exited: process exit closes every
    // handle it held, the lock and the inherited harness stdout/stderr alike.
    let exited = |alive: &File| match alive.try_lock() {
        Ok(()) => {
            alive.unlock().unwrap();
            true
        }
        Err(std::fs::TryLockError::WouldBlock) => false,
        Err(std::fs::TryLockError::Error(err)) => panic!("lock probe failed: {err}"),
    };
    let dir = tempfile::tempdir().unwrap();
    let mut command = tokio::process::Command::new(exe);
    command
        .args(test_args)
        .env(FIXTURE, dir.path())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let cancel = DecodeCancelToken::new();
    let worker_cancel = cancel.clone();
    let (done, completed) = mpsc::channel();
    let worker = thread::spawn(move || {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let (tx, _rx) = mpsc::sync_channel(8);
        let (_rtx, recycle_rx) = mpsc::sync_channel(8);
        let slot_freed = Arc::new(Notify::new());
        let (_consumer, consumer_done) = oneshot::channel();
        let result = runtime.block_on(run_decoder(
            command,
            tx,
            recycle_rx,
            slot_freed,
            Some(&worker_cancel),
            consumer_done,
        ));
        drop(runtime);
        done.send(result).unwrap();
    });

    let deadline = Instant::now() + PATIENCE;
    while !dir.path().join("ready").exists() && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(10));
    }
    // The decoder locks its file before spawning the descendant, so both exist once ready.
    let locks = dir.path().join("ready").exists().then(|| {
        (
            File::open(dir.path().join("decoder-alive")).unwrap(),
            File::open(dir.path().join("alive")).unwrap(),
        )
    });
    cancel.cancel();
    // The descendant holds the writers until released, so any return here is one that did
    // not wait for it; the timeout only bounds a failing run.
    let result = completed.recv_timeout(PATIENCE);
    let held_while_cancelling = locks.as_ref().map(|(_, alive)| !exited(alive));

    // Release the fixture processes and wait until both have exited before returning, even
    // when an assertion below is about to fail.
    std::fs::write(dir.path().join("release"), []).unwrap();
    worker.join().unwrap();
    let wait_exited = |alive: &File| {
        let deadline = Instant::now() + PATIENCE;
        while !exited(alive) {
            if Instant::now() >= deadline {
                return false;
            }
            thread::sleep(Duration::from_millis(10));
        }
        true
    };
    let reaped = locks
        .as_ref()
        .map(|(decoder, descendant)| (wait_exited(decoder), wait_exited(descendant)));

    assert!(
        locks.is_some(),
        "decoder fixture did not start its descendant"
    );
    assert_eq!(
        reaped,
        Some((true, true)),
        "(decoder, descendant) did not both exit"
    );
    assert_eq!(
        held_while_cancelling,
        Some(true),
        "the descendant exited before cancellation returned, so it was not exercised"
    );
    assert_eq!(
        result.unwrap().unwrap_err().code(),
        AudioDecodeErrorCode::Cancelled
    );
}

#[cfg(unix)]
#[test]
fn rejects_fifo_without_a_writer() {
    let dir = tempfile::tempdir().unwrap();
    let fifo = dir.path().join("input.fifo");
    assert!(
        Command::new("mkfifo")
            .arg(&fifo)
            .status()
            .unwrap()
            .success()
    );
    let (done, completed) = std::sync::mpsc::channel();
    thread::spawn(move || {
        let _ = done.send(stream_audio_pcm(&fifo, |_| {}, &DecodeOptions::default()));
    });
    let error = completed
        .recv_timeout(Duration::from_secs(2))
        .unwrap()
        .unwrap_err();
    assert_eq!(error.code(), AudioDecodeErrorCode::Io);
    assert!(error.message.contains("regular file"));
}

#[cfg(unix)]
#[test]
fn ffmpeg_reads_the_opened_file_after_the_path_is_replaced() {
    use std::os::unix::fs::PermissionsExt;

    let dir = tempfile::tempdir().unwrap();
    let wav = dir.path().join("audio.wav");
    write_pcm_wav(&wav, 48_000, 1.0);
    let ffmpeg = crate::test_support::ffmpeg();
    let binary = dir.path().join("decoder");
    std::fs::write(
        binary.with_extension("ffmpeg"),
        ffmpeg.as_os_str().as_encoded_bytes(),
    )
    .unwrap();
    std::fs::write(
        &binary,
        "#!/bin/sh\nset -e\ncd \"$(dirname \"$0\")\"\nmv audio.wav opened.wav\nmkfifo audio.wav\nexec \"$(cat decoder.ffmpeg)\" \"$@\"\n",
    )
    .unwrap();
    std::fs::set_permissions(&binary, std::fs::Permissions::from_mode(0o700)).unwrap();
    let cancel = DecodeCancelToken::new();
    let options = DecodeOptions {
        start_ms: Some(125.0),
        duration_ms: Some(250.0),
        ffmpeg_path: Some(binary),
        cancel: Some(cancel.clone()),
        ..DecodeOptions::default()
    };
    let (done, completed) = std::sync::mpsc::channel();
    let worker = thread::spawn(move || {
        done.send(decode_audio_to_pcm(&wav, &options)).unwrap();
    });
    let result = completed.recv_timeout(Duration::from_secs(3));
    cancel.cancel();
    worker.join().unwrap();
    let decoded = result.unwrap().unwrap();
    assert_eq!(decoded.total_frames, 12_000);
    assert!(decoded.rms > 0.1);
}

/// Decode options that run the test machine's `ffmpeg`.
fn with_ffmpeg() -> DecodeOptions {
    DecodeOptions {
        ffmpeg_path: Some(crate::test_support::ffmpeg()),
        ..DecodeOptions::default()
    }
}

fn write_pcm_wav(path: &Path, sample_rate: u32, seconds: f64) {
    let channels: u16 = 2;
    let frames = (seconds * f64::from(sample_rate)).round() as usize;
    let data_len = u32::try_from(frames * usize::from(channels) * 2).unwrap();
    let mut bytes = Vec::with_capacity(44 + data_len as usize);
    bytes.extend(b"RIFF");
    bytes.extend_from_slice(&(36 + data_len).to_le_bytes());
    bytes.extend(b"WAVEfmt ");
    bytes.extend_from_slice(&16u32.to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&channels.to_le_bytes());
    bytes.extend_from_slice(&sample_rate.to_le_bytes());
    let byte_rate = sample_rate * u32::from(channels) * 2;
    bytes.extend_from_slice(&byte_rate.to_le_bytes());
    bytes.extend_from_slice(&(channels * 2).to_le_bytes());
    bytes.extend_from_slice(&16u16.to_le_bytes());
    bytes.extend(b"data");
    bytes.extend_from_slice(&data_len.to_le_bytes());
    for frame in 0..frames {
        let t = frame as f64 / f64::from(sample_rate);
        let value = ((t * 440.0 * std::f64::consts::TAU).sin() * 0.4 * f64::from(i16::MAX)) as i16;
        bytes.extend_from_slice(&value.to_le_bytes());
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    std::fs::write(path, bytes).unwrap();
}

fn write_tone(dir: &Path, name: &str, extra: &[&str]) -> PathBuf {
    let ffmpeg = crate::test_support::ffmpeg();
    let path = dir.join(name);
    let seed = dir.join(format!("{name}.seed.wav"));
    write_pcm_wav(&seed, 48_000, 0.6);
    let output = Command::new(ffmpeg)
        .args(["-y", "-hide_banner", "-loglevel", "error", "-i"])
        .arg(&seed)
        .args(extra)
        .arg(&path)
        .output()
        .expect("ffmpeg failed to spawn");
    assert!(
        output.status.success(),
        "ffmpeg failed to write {name}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    path
}

#[test]
fn ffmpeg_opened_inputs_match_path_seeks_for_audio_formats_and_cue_windows() {
    let dir = tempfile::tempdir().unwrap();
    let wav = dir.path().join("source.wav");
    write_pcm_wav(&wav, 48_000, 12.0);
    let ffmpeg = crate::test_support::ffmpeg();
    for (extension, encoder) in [
        ("mp3", "libmp3lame"),
        ("flac", "flac"),
        ("wav", "pcm_s16le"),
        ("aac", "aac"),
        ("ogg", "libopus"),
        ("m4a", "aac"),
        ("mp4", "aac"),
    ] {
        let path = dir.path().join(format!("audio.{extension}"));
        // The sidecar decodes AAC but intentionally omits the ADTS output muxer.
        let encoder_binary = if extension == "aac" {
            crate::test_support::path_ffmpeg()
                .expect("system ffmpeg is required to generate the raw AAC fixture")
        } else {
            ffmpeg.clone()
        };
        let output = Command::new(encoder_binary)
            .args(["-v", "error", "-i"])
            .arg(&wav)
            .args(["-c:a", encoder])
            .arg(&path)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{extension}: {}",
            String::from_utf8_lossy(&output.stderr)
        );

        // CUE slice, then a seek inside that slice with the same end boundary.
        for (start_ms, duration_ms) in [(4321.0, 5540.0), (9514.0, 347.0)] {
            let options = DecodeOptions {
                start_ms: Some(start_ms),
                duration_ms: Some(duration_ms),
                ffmpeg_path: Some(ffmpeg.clone()),
                ..DecodeOptions::default()
            };
            let expected = Command::new(&ffmpeg)
                .args(build_ffmpeg_pcm_args(&path, &options).unwrap())
                .output()
                .unwrap();
            assert!(
                expected.status.success(),
                "{extension}: {}",
                String::from_utf8_lossy(&expected.stderr)
            );
            let actual = decode_audio_to_pcm(&path, &options).unwrap();
            assert_eq!(
                actual.total_frames,
                (duration_ms * 48.0) as u64,
                "{extension}"
            );
            assert!(
                actual.samples == pcm_f32le_to_samples(&expected.stdout),
                "PCM differs for {extension} at {start_ms} ms"
            );
        }
    }
}

#[test]
fn ffmpeg_pcm_args_match_the_typescript_builder() {
    let err = build_ffmpeg_pcm_args(Path::new("  "), &DecodeOptions::default()).unwrap_err();
    assert_eq!(err.code(), AudioDecodeErrorCode::InvalidInput);
    assert_eq!(
        build_ffmpeg_pcm_args(
            Path::new("a.wav"),
            &DecodeOptions {
                sample_rate: Some(0),
                ..DecodeOptions::default()
            }
        )
        .unwrap_err()
        .code(),
        AudioDecodeErrorCode::InvalidInput
    );
    assert_eq!(
        build_ffmpeg_pcm_args(
            Path::new("a.wav"),
            &DecodeOptions {
                channels: Some(0),
                ..DecodeOptions::default()
            }
        )
        .unwrap_err()
        .code(),
        AudioDecodeErrorCode::InvalidInput
    );
    assert_eq!(
        build_ffmpeg_pcm_args(
            Path::new("a.wav"),
            &DecodeOptions {
                start_ms: Some(-1.0),
                ..DecodeOptions::default()
            }
        )
        .unwrap_err()
        .code(),
        AudioDecodeErrorCode::InvalidInput
    );
    assert_eq!(
        build_ffmpeg_pcm_args(
            Path::new("a.wav"),
            &DecodeOptions {
                duration_ms: Some(0.0),
                ..DecodeOptions::default()
            }
        )
        .unwrap_err()
        .code(),
        AudioDecodeErrorCode::InvalidInput
    );
    assert_eq!(
        build_ffmpeg_pcm_args(
            Path::new("a.wav"),
            &DecodeOptions {
                replay_gain_db: Some(f64::NAN),
                ..DecodeOptions::default()
            }
        )
        .unwrap_err()
        .code(),
        AudioDecodeErrorCode::InvalidInput
    );

    let path = std::env::temp_dir().join("a.wav");
    let input = format!("file:{}", std::path::absolute(&path).unwrap().display());
    let args = build_ffmpeg_pcm_args(
        &path,
        &DecodeOptions {
            sample_rate: Some(44_100),
            channels: Some(1),
            start_ms: Some(1500.0),
            duration_ms: Some(250.0),
            replay_gain_db: Some(-6.0),
            ..DecodeOptions::default()
        },
    )
    .unwrap();
    assert_eq!(
        args,
        vec![
            "-hide_banner",
            "-nostdin",
            "-v",
            "error",
            "-ss",
            "1.500000",
            "-i",
            &input,
            "-t",
            "0.250000",
            "-af",
            "volume=-6dB",
            "-ar",
            "44100",
            "-ac",
            "1",
            "-c:a",
            "pcm_f32le",
            "-f",
            "f32le",
            "pipe:1",
        ]
    );

    let defaults = build_ffmpeg_pcm_args(&path, &DecodeOptions::default()).unwrap();
    assert!(
        !defaults
            .iter()
            .any(|arg| arg == "-ss" || arg == "-t" || arg == "-af")
    );
    assert!(defaults.windows(2).any(|pair| pair == ["-ar", "48000"]));
    assert!(defaults.windows(2).any(|pair| pair == ["-ac", "2"]));
    let zero_gain = build_ffmpeg_pcm_args(
        &path,
        &DecodeOptions {
            start_ms: Some(0.0),
            replay_gain_db: Some(0.0),
            ..DecodeOptions::default()
        },
    )
    .unwrap();
    assert!(!zero_gain.iter().any(|arg| arg == "-ss" || arg == "-af"));
}

#[test]
fn streams_real_pcm_and_reports_faults() {
    let dir = tempfile::tempdir().unwrap();
    let wav = write_tone(dir.path(), "tone.wav", &["-c:a", "pcm_s16le"]);
    let flac = write_tone(dir.path(), "tone.flac", &["-c:a", "flac"]);

    let decoded = decode_audio_to_pcm(
        &wav,
        &DecodeOptions {
            sample_rate: Some(44_100),
            channels: Some(2),
            ..with_ffmpeg()
        },
    )
    .unwrap();
    assert!(decoded.total_frames > 0);
    assert!(decoded.rms > 0.01);
    assert_eq!(decoded.sample_rate, 44_100);
    assert_eq!(decoded.channels, 2);
    assert_eq!(decoded.samples.len() as u64, decoded.total_frames * 2);

    let flat = decode_audio_to_pcm(
        &flac,
        &DecodeOptions {
            duration_ms: Some(400.0),
            ..with_ffmpeg()
        },
    )
    .unwrap();
    let quieter = decode_audio_to_pcm(
        &flac,
        &DecodeOptions {
            start_ms: Some(50.0),
            duration_ms: Some(400.0),
            replay_gain_db: Some(-6.0),
            ..with_ffmpeg()
        },
    )
    .unwrap();
    assert!(
        quieter.rms < flat.rms * 0.65,
        "quieter {} flat {}",
        quieter.rms,
        flat.rms
    );

    let boosted = decode_audio_to_pcm(
        &wav,
        &DecodeOptions {
            sample_rate: Some(48_000),
            channels: Some(2),
            eq_bands: vec![EqBand {
                freq_hz: 440.0,
                gain_db: 6.0,
                q: Some(1.414),
            }],
            ..with_ffmpeg()
        },
    )
    .unwrap();
    let flat_wav = decode_audio_to_pcm(
        &wav,
        &DecodeOptions {
            sample_rate: Some(48_000),
            channels: Some(2),
            ..with_ffmpeg()
        },
    )
    .unwrap();
    assert!(boosted.rms > flat_wav.rms * 1.5);

    let cancel = DecodeCancelToken::new();
    cancel.cancel();
    let err = stream_audio_pcm(
        &wav,
        |_| {},
        &DecodeOptions {
            cancel: Some(cancel),
            ..with_ffmpeg()
        },
    )
    .unwrap_err();
    assert_eq!(err.code(), AudioDecodeErrorCode::Cancelled);

    let cancel = DecodeCancelToken::new();
    let cancel_in_chunk = cancel.clone();
    let err = stream_audio_pcm(
        &flac,
        |_| {
            cancel_in_chunk.cancel();
        },
        &DecodeOptions {
            cancel: Some(cancel),
            ..with_ffmpeg()
        },
    )
    .unwrap_err();
    assert_eq!(err.code(), AudioDecodeErrorCode::Cancelled);

    let missing =
        decode_audio_to_pcm(&dir.path().join("missing.flac"), &with_ffmpeg()).unwrap_err();
    assert_eq!(missing.code(), AudioDecodeErrorCode::Io);

    let corrupt = dir.path().join("fault-empty.mp3");
    std::fs::write(&corrupt, b"not audio").unwrap();
    let err = decode_audio_to_pcm(&corrupt, &with_ffmpeg()).unwrap_err();
    assert_eq!(err.code(), AudioDecodeErrorCode::Decode);
    assert!(
        !err.message.starts_with("ffmpeg exited with code "),
        "{err}"
    );

    let err = decode_audio_to_pcm(
        &wav,
        &DecodeOptions {
            ffmpeg_path: Some(dir.path().join("missing-ffmpeg-bin")),
            ..DecodeOptions::default()
        },
    )
    .unwrap_err();
    assert_eq!(err.code(), AudioDecodeErrorCode::Io);
}

#[test]
fn cancel_token_sync_wait_wakes_immediately_on_slot_notification() {
    let token = DecodeCancelToken::new();
    let seen = token.sync_seq();
    let notifier = token.clone();
    let (woke, waiter_woke) = mpsc::channel();
    let waiter = thread::spawn(move || {
        // Far longer than the test may run: returning at all means the notification woke it.
        token.wait_sync_since(seen, Duration::from_secs(3600));
        woke.send(()).unwrap();
    });
    // Notify only once the waiter has registered, so the condvar wake is what gets tested.
    // This waits for the thread to be scheduled; it is not a latency bound.
    let registered = Instant::now() + Duration::from_secs(30);
    while notifier.inner.sync_waiters.load(Ordering::SeqCst) == 0 {
        assert!(
            Instant::now() < registered,
            "wait_sync_since never registered"
        );
        thread::sleep(Duration::from_millis(1));
    }
    notifier.notify_sync_waiters();
    let result = waiter_woke.recv_timeout(Duration::from_secs(30));
    if result.is_err() {
        // Release the waiter so the failure does not leave a thread parked for an hour.
        notifier.cancel();
    }
    waiter.join().unwrap();
    assert!(
        result.is_ok(),
        "notify_sync_waiters did not wake wait_sync_since"
    );
    assert!(!notifier.is_cancelled());
}
