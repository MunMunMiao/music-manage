//! The FFmpeg raw-PCM stream: argument building, the child process, and its deterministic
//! `kill` + `wait` reaping. Reads use 64 KiB pipe buffers and recycled chunk allocations, with
//! event-driven backpressure and cancellation.

use std::fs::{File, OpenOptions};
use std::io;
use std::path::Path;
use std::process::{ExitStatus, Stdio};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::process::{Child, Command};
use tokio::sync::{Notify, oneshot};
use tokio::time::{Instant, timeout_at};

use super::{
    AudioDecodeError, AudioDecodeErrorCode, DEFAULT_CHANNELS, DEFAULT_SAMPLE_RATE,
    DecodeCancelToken, DecodeOptions, GLOBAL_FFMPEG_ACTIVE, GLOBAL_FFMPEG_FRAMES_DECODED,
    GLOBAL_FFMPEG_REAPED, GLOBAL_FFMPEG_SPAWNED, StreamSummary,
};
use crate::dsp::BiquadEqBank;

const POST_EXIT_STDOUT_DRAIN_GRACE: Duration = Duration::from_secs(2);

/// 64 KiB pipe read buffer (~8,192 stereo f32 frames = ~170 ms @ 48 kHz), cutting `read()`
/// syscalls and cross-thread wakeups by 4× vs. the legacy 16 KiB pipe buffer.
const PIPE_READ_CHUNK_BYTES: usize = 64 * 1024;

/// Bounded PCM chunk queue depth (~2.7 s of buffered 48 kHz stereo PCM at 64 KiB/chunk).
const PCM_CHANNEL_CAPACITY: usize = 16;

pub fn build_ffmpeg_pcm_args(
    file_path: &Path,
    options: &DecodeOptions,
) -> Result<Vec<String>, AudioDecodeError> {
    ffmpeg_pcm_args(file_path, options, None)
}

fn ffmpeg_pcm_args(
    file_path: &Path,
    options: &DecodeOptions,
    opened_input: Option<&str>,
) -> Result<Vec<String>, AudioDecodeError> {
    let display = file_path.to_string_lossy();
    if display.trim().is_empty() {
        return Err(AudioDecodeError::new(
            AudioDecodeErrorCode::InvalidInput,
            "Audio file path must not be empty",
        ));
    }
    let sample_rate = options.sample_rate.unwrap_or(DEFAULT_SAMPLE_RATE);
    let channels = options.channels.unwrap_or(DEFAULT_CHANNELS);
    if sample_rate == 0 {
        return Err(AudioDecodeError::new(
            AudioDecodeErrorCode::InvalidInput,
            format!("sampleRate must be a positive integer, got {sample_rate}"),
        ));
    }
    if channels == 0 {
        return Err(AudioDecodeError::new(
            AudioDecodeErrorCode::InvalidInput,
            format!("channels must be a positive integer, got {channels}"),
        ));
    }
    if let Some(start_ms) = options.start_ms
        && (!start_ms.is_finite() || start_ms < 0.0)
    {
        return Err(AudioDecodeError::new(
            AudioDecodeErrorCode::InvalidInput,
            format!("startMs must be non-negative, got {start_ms}"),
        ));
    }
    if let Some(duration_ms) = options.duration_ms
        && (!duration_ms.is_finite() || duration_ms <= 0.0)
    {
        return Err(AudioDecodeError::new(
            AudioDecodeErrorCode::InvalidInput,
            format!("durationMs must be positive, got {duration_ms}"),
        ));
    }
    if let Some(replay_gain_db) = options.replay_gain_db
        && !replay_gain_db.is_finite()
    {
        return Err(AudioDecodeError::new(
            AudioDecodeErrorCode::InvalidInput,
            format!("replayGainDb must be finite, got {replay_gain_db}"),
        ));
    }

    let mut args = Vec::with_capacity(20);
    args.push("-hide_banner".to_owned());
    args.push("-nostdin".to_owned());
    args.push("-v".to_owned());
    args.push("error".to_owned());
    // Fast input demuxer seek BEFORE `-i` so FFmpeg jumps directly to the packet index.
    if let Some(start_ms) = options.start_ms
        && start_ms > 0.0
    {
        args.push("-ss".to_owned());
        args.push(format!("{:.6}", start_ms / 1000.0));
    }
    args.push("-i".to_owned());
    args.push(opened_input.map_or_else(
        || {
            let absolute =
                std::path::absolute(file_path).unwrap_or_else(|_| file_path.to_path_buf());
            format!("file:{}", absolute.display())
        },
        str::to_owned,
    ));
    if let Some(duration_ms) = options.duration_ms {
        args.push("-t".to_owned());
        args.push(format!("{:.6}", duration_ms / 1000.0));
    }
    if let Some(replay_gain_db) = options.replay_gain_db
        && replay_gain_db != 0.0
    {
        args.push("-af".to_owned());
        args.push(format!("volume={replay_gain_db}dB"));
    }
    args.push("-ar".to_owned());
    args.push(sample_rate.to_string());
    args.push("-ac".to_owned());
    args.push(channels.to_string());
    args.push("-c:a".to_owned());
    args.push("pcm_f32le".to_owned());
    args.push("-f".to_owned());
    args.push("f32le".to_owned());
    args.push("pipe:1".to_owned());
    Ok(args)
}

fn open_audio_file(path: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;

        #[cfg(any(
            target_vendor = "apple",
            target_os = "freebsd",
            target_os = "netbsd",
            target_os = "openbsd",
            target_os = "dragonfly"
        ))]
        const O_NONBLOCK: i32 = 0x4;
        #[cfg(any(target_os = "linux", target_os = "android"))]
        const O_NONBLOCK: i32 = 0x800;
        options.custom_flags(O_NONBLOCK);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;

        // Windows has no filesystem FIFOs. Keep the regular file in place while FFmpeg opens it.
        const FILE_SHARE_READ_WRITE: u32 = 0x3;
        options.share_mode(FILE_SHARE_READ_WRITE);
    }
    let file = options.open(path)?;
    if !file.metadata()?.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Audio source must be a regular file",
        ));
    }
    Ok(file)
}

pub fn stream_audio_pcm(
    file_path: &Path,
    on_chunk: impl FnMut(&[f32]),
    options: &DecodeOptions,
) -> Result<StreamSummary, AudioDecodeError> {
    if options
        .cancel
        .as_ref()
        .is_some_and(DecodeCancelToken::is_cancelled)
    {
        return Err(AudioDecodeError::new(
            AudioDecodeErrorCode::Cancelled,
            "Audio decode aborted before launch",
        ));
    }
    let sample_rate = options.sample_rate.unwrap_or(DEFAULT_SAMPLE_RATE);
    let channels = options.channels.unwrap_or(DEFAULT_CHANNELS);
    // The file protocol can seek on this descriptor and is enabled in the bundled FFmpeg.
    #[cfg(any(target_os = "linux", target_os = "android"))]
    let opened_input = Some("file:/proc/self/fd/0");
    #[cfg(all(unix, not(any(target_os = "linux", target_os = "android"))))]
    let opened_input = Some("file:/dev/fd/0");
    #[cfg(not(unix))]
    let opened_input = None;
    let args = ffmpeg_pcm_args(file_path, options, opened_input)?;
    let mut eq_bank = BiquadEqBank::new(
        f64::from(sample_rate),
        usize::from(channels),
        &options.eq_bands,
    )
    .map_err(|err| AudioDecodeError::new(AudioDecodeErrorCode::InvalidInput, err.to_string()))?;

    let absolute = std::path::absolute(file_path).unwrap_or_else(|_| file_path.to_path_buf());
    let file = open_audio_file(&absolute).map_err(|err| {
        AudioDecodeError::new(
            AudioDecodeErrorCode::Io,
            format!("Cannot access audio file for decoding: {err}"),
        )
    })?;
    let Some(ffmpeg) = options.ffmpeg_path.clone() else {
        return Err(AudioDecodeError::new(
            AudioDecodeErrorCode::Io,
            "FFmpeg is unavailable: no ffmpeg sidecar was found for this installation",
        ));
    };

    let mut command = Command::new(&ffmpeg);
    command.args(&args).stdin(Stdio::from(file));
    #[cfg(not(windows))]
    command.stdout(Stdio::piped()).stderr(Stdio::piped());
    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }

    // Keep the synchronous callback on its caller, even when called from a Tokio runtime.
    let total_frames = thread::scope(|scope| {
        let (tx, rx) = mpsc::sync_channel::<Vec<u8>>(PCM_CHANNEL_CAPACITY);
        let (recycle_tx, recycle_rx) = mpsc::sync_channel::<Vec<u8>>(PCM_CHANNEL_CAPACITY);
        let slot_freed = Arc::new(Notify::new());
        let worker_slot_freed = Arc::clone(&slot_freed);
        let (consumer, consumer_done) = oneshot::channel();
        let cancel = options.cancel.as_ref();
        let decoder = thread::Builder::new()
            .name("mm-audio-ffmpeg".to_owned())
            .spawn_scoped(scope, move || {
                let runtime = tokio::runtime::Builder::new_current_thread()
                    .enable_io()
                    .enable_time()
                    .build()
                    .map_err(|err| {
                        AudioDecodeError::new(
                            AudioDecodeErrorCode::Io,
                            format!("Failed to start ffmpeg runtime: {err}"),
                        )
                    })?;
                runtime.block_on(run_decoder(
                    command,
                    tx,
                    recycle_rx,
                    worker_slot_freed,
                    cancel,
                    consumer_done,
                ))
            })
            .map_err(|err| {
                AudioDecodeError::new(
                    AudioDecodeErrorCode::Io,
                    format!("Failed to spawn ffmpeg helper: {err}"),
                )
            })?;

        let channels_usize = usize::from(channels);
        let frame_bytes = 4 * channels_usize;
        let mut carry = Vec::with_capacity(frame_bytes);
        let mut floats = Vec::with_capacity(PIPE_READ_CHUNK_BYTES / 4 + channels_usize);
        let mut total_frames = 0u64;
        let mut on_chunk = on_chunk;
        for chunk in rx {
            slot_freed.notify_one();
            if cancel.is_some_and(DecodeCancelToken::is_cancelled) {
                break;
            }
            floats.clear();
            let mut slice = chunk.as_slice();
            if !carry.is_empty() {
                let needed = frame_bytes - carry.len();
                if slice.len() < needed {
                    carry.extend_from_slice(slice);
                    let _ = recycle_tx.try_send(chunk);
                    continue;
                }
                carry.extend_from_slice(&slice[..needed]);
                slice = &slice[needed..];
                append_pcm_f32le(&carry, &mut floats);
                carry.clear();
            }
            let aligned = (slice.len() / frame_bytes) * frame_bytes;
            if aligned > 0 {
                append_pcm_f32le(&slice[..aligned], &mut floats);
            }
            if aligned < slice.len() {
                carry.extend_from_slice(&slice[aligned..]);
            }
            let _ = recycle_tx.try_send(chunk);
            if !floats.is_empty() {
                if !eq_bank.is_bypassed() {
                    eq_bank.process_in_place(&mut floats);
                }
                let frames = (floats.len() / channels_usize) as u64;
                total_frames += frames;
                GLOBAL_FFMPEG_FRAMES_DECODED.fetch_add(frames, Ordering::Relaxed);
                on_chunk(&floats);
            }
        }
        drop(consumer);
        let result = decoder.join().map_err(|_| {
            AudioDecodeError::new(AudioDecodeErrorCode::Io, "FFmpeg helper thread failed")
        })?;
        if cancel.is_some_and(DecodeCancelToken::is_cancelled) {
            return Err(stream_aborted());
        }
        result?;
        Ok(total_frames)
    })?;

    Ok(StreamSummary {
        total_frames,
        sample_rate,
        channels,
    })
}

fn stream_aborted() -> AudioDecodeError {
    AudioDecodeError::new(AudioDecodeErrorCode::Cancelled, "Audio stream aborted")
}

#[cfg(windows)]
async fn decoder_pipe() -> io::Result<(tokio::net::windows::named_pipe::NamedPipeServer, File)> {
    use std::sync::atomic::AtomicU64;
    use tokio::net::windows::named_pipe::ServerOptions;

    static NEXT_PIPE: AtomicU64 = AtomicU64::new(0);
    let id = NEXT_PIPE.fetch_add(1, Ordering::Relaxed);
    let name = format!(r"\\.\pipe\music-manage-ffmpeg-{}-{id}", std::process::id());
    // The reader uses overlapped I/O so cancellation can drop it while descendants hold the writer.
    let reader = ServerOptions::new()
        .first_pipe_instance(true)
        .max_instances(1)
        .access_outbound(false)
        .create(&name)?;
    let writer = OpenOptions::new().write(true).open(&name)?;
    reader.connect().await?;
    Ok((reader, writer))
}

async fn run_decoder(
    mut command: Command,
    tx: mpsc::SyncSender<Vec<u8>>,
    recycle_rx: mpsc::Receiver<Vec<u8>>,
    slot_freed: Arc<Notify>,
    cancel: Option<&DecodeCancelToken>,
    consumer_done: oneshot::Receiver<()>,
) -> Result<(), AudioDecodeError> {
    #[cfg(windows)]
    let (stdout, stderr) = {
        let pipe_error = |err| {
            AudioDecodeError::new(
                AudioDecodeErrorCode::Io,
                format!("Failed to open ffmpeg output pipe: {err}"),
            )
        };
        let (stdout, stdout_writer) = decoder_pipe().await.map_err(pipe_error)?;
        let (stderr, stderr_writer) = decoder_pipe().await.map_err(pipe_error)?;
        command.stdout(stdout_writer).stderr(stderr_writer);
        (stdout, stderr)
    };
    let mut child = command.kill_on_drop(true).spawn().map_err(|err| {
        AudioDecodeError::new(
            AudioDecodeErrorCode::Io,
            format!("Failed to spawn ffmpeg decoder: {err}"),
        )
    })?;
    drop(command);
    GLOBAL_FFMPEG_SPAWNED.fetch_add(1, Ordering::Relaxed);
    GLOBAL_FFMPEG_ACTIVE.fetch_add(1, Ordering::Relaxed);
    let mut reaped = false;

    let cancelled = async {
        if let Some(cancel) = cancel {
            cancel.wait_cancelled().await;
        } else {
            std::future::pending::<()>().await;
        }
    };
    let result = tokio::select! {
        biased;
        _ = consumer_done => Err(stream_aborted()),
        _ = cancelled => Err(stream_aborted()),
        result = async {
            #[cfg(not(windows))]
            let (stdout, stderr) = (
                child.stdout.take().ok_or_else(|| AudioDecodeError::new(
                    AudioDecodeErrorCode::Io, "ffmpeg stdout pipe was missing",
                ))?,
                child.stderr.take().ok_or_else(|| AudioDecodeError::new(
                    AudioDecodeErrorCode::Io, "ffmpeg stderr pipe was missing",
                ))?,
            );
            drain_decoder_pooled(&mut child, &mut reaped, &tx, Some(&recycle_rx), &slot_freed, stdout, stderr).await
        } => result,
    };

    // Deterministic child-process reaping (`start_kill` + `wait`) before dropping the Tokio
    // runtime so rapid track-skipping or cancellation NEVER leaks zombie `ffmpeg` processes!
    if !reaped {
        if child.id().is_some() {
            let _ = child.start_kill();
            let _ = tokio::time::timeout(Duration::from_secs(1), child.wait()).await;
        }
        GLOBAL_FFMPEG_REAPED.fetch_add(1, Ordering::Relaxed);
        GLOBAL_FFMPEG_ACTIVE.fetch_sub(1, Ordering::Relaxed);
    }
    result
}

// Only the unix decoder tests drive this helper.
#[cfg(all(test, unix))]
async fn drain_decoder(
    child: &mut Child,
    tx: &mpsc::SyncSender<Vec<u8>>,
    stdout: impl AsyncRead + Unpin,
    stderr: impl AsyncRead + Unpin,
) -> Result<(), AudioDecodeError> {
    let mut reaped = false;
    let slot_freed = Notify::new();
    drain_decoder_pooled(child, &mut reaped, tx, None, &slot_freed, stdout, stderr).await
}

async fn drain_decoder_pooled(
    child: &mut Child,
    reaped: &mut bool,
    tx: &mpsc::SyncSender<Vec<u8>>,
    recycle_rx: Option<&mpsc::Receiver<Vec<u8>>>,
    slot_freed: &Notify,
    mut stdout: impl AsyncRead + Unpin,
    mut stderr: impl AsyncRead + Unpin,
) -> Result<(), AudioDecodeError> {
    enum Event {
        Exit(io::Result<ExitStatus>),
        Stdout(io::Result<usize>),
        Stderr(io::Result<usize>),
    }

    let mut stdout_open = true;
    let mut stderr_open = true;
    let mut pcm = vec![0u8; PIPE_READ_CHUNK_BYTES];
    let mut stderr_buf = [0u8; 1024];
    let mut detail = Vec::new();
    let mut exited = None;
    let status = loop {
        let poll_stderr =
            stderr_open && exited.is_none_or(|(_, deadline)| Instant::now() < deadline);
        if let Some((status, _)) = exited
            && !stdout_open
            && !poll_stderr
        {
            break status;
        }
        let ready = async {
            tokio::select! {
                status = child.wait(), if exited.is_none() => Event::Exit(status),
                result = stdout.read(&mut pcm), if stdout_open => Event::Stdout(result),
                result = stderr.read(&mut stderr_buf), if poll_stderr => Event::Stderr(result),
            }
        };
        let event = if let Some((status, deadline)) = exited {
            // Poll the pipes first at the deadline. A descendant may still hold them open.
            match timeout_at(deadline, ready).await {
                Ok(event) => event,
                Err(_) => break status,
            }
        } else {
            ready.await
        };

        match event {
            Event::Exit(status) => {
                let status = status.map_err(|err| {
                    AudioDecodeError::new(
                        AudioDecodeErrorCode::Io,
                        format!("Failed to wait for ffmpeg: {err}"),
                    )
                })?;
                if !*reaped {
                    *reaped = true;
                    GLOBAL_FFMPEG_REAPED.fetch_add(1, Ordering::Relaxed);
                    GLOBAL_FFMPEG_ACTIVE.fetch_sub(1, Ordering::Relaxed);
                }
                exited = Some((status, Instant::now() + POST_EXIT_STDOUT_DRAIN_GRACE));
            }
            Event::Stdout(Ok(0)) => stdout_open = false,
            Event::Stdout(Ok(size)) => {
                // Reuse recycled chunk Vec<u8> from consumer when available (zero steady-state allocs).
                let mut chunk = recycle_rx
                    .and_then(|rx| rx.try_recv().ok())
                    .unwrap_or_else(|| Vec::with_capacity(PIPE_READ_CHUNK_BYTES));
                chunk.clear();
                chunk.extend_from_slice(&pcm[..size]);
                loop {
                    let notified = slot_freed.notified();
                    match tx.try_send(chunk) {
                        Ok(()) => break,
                        Err(mpsc::TrySendError::Full(bytes)) => chunk = bytes,
                        Err(mpsc::TrySendError::Disconnected(_)) => return Err(stream_aborted()),
                    }
                    // Wait for consumer wakeup (with 5ms safety fallback when drain_decoder is
                    // exercised standalone in unit tests without consumer notify).
                    let _ = tokio::time::timeout(Duration::from_millis(5), notified).await;
                }
                if let Some((_, deadline)) = &mut exited {
                    *deadline = Instant::now() + POST_EXIT_STDOUT_DRAIN_GRACE;
                }
            }
            Event::Stdout(Err(err)) => {
                return Err(AudioDecodeError::new(
                    AudioDecodeErrorCode::Io,
                    format!("Failed to read ffmpeg stdout: {err}"),
                ));
            }
            Event::Stderr(Ok(0) | Err(_)) => stderr_open = false,
            Event::Stderr(Ok(size)) => {
                let room = 8192usize.saturating_sub(detail.len());
                detail.extend_from_slice(&stderr_buf[..size.min(room)]);
            }
        }
    };

    if status.success() {
        return Ok(());
    }
    let detail = String::from_utf8_lossy(&detail);
    let detail = detail.trim();
    Err(AudioDecodeError::new(
        AudioDecodeErrorCode::Decode,
        if detail.is_empty() {
            format!("ffmpeg exited with code {}", status.code().unwrap_or(-1))
        } else {
            detail.to_owned()
        },
    ))
}

#[inline]
fn append_pcm_f32le(bytes: &[u8], out: &mut Vec<f32>) {
    let (chunks, _) = bytes.as_chunks::<4>();
    out.reserve(chunks.len());
    out.extend(chunks.iter().map(|chunk| f32::from_le_bytes(*chunk)));
}

#[cfg(test)]
fn pcm_f32le_to_samples(bytes: &[u8]) -> Vec<f32> {
    let mut out = Vec::with_capacity(bytes.len() / 4);
    append_pcm_f32le(bytes, &mut out);
    out
}

#[cfg(test)]
mod tests;
