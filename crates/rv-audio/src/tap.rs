//! Lock-free real-time PCM tap (decision #25).
//!
//! The render callback packs fixed-size [`TapBlock`]s into an `rtrb` ring **only while a plugin
//! holds an [`AudioTapLease`]**. The write side ([`TapWriter`]) allocates nothing, takes no lock
//! and never blocks; the UI drains the newest blocks under a UI-only mutex into a shared rolling
//! window so any number of analyser tabs can slice Pre- or Post-fader samples independently.
//!
//! The ring belongs to the stream, not to a voice: opening a device stream (or the headless silent
//! clock) installs a fresh [`rtrb::Consumer`] into the hub, so a device hot-switch keeps every
//! mounted lease fed. A block carries its own `generation` (stream sequence XOR voice sequence),
//! and the history flushes whenever it changes, so a seek or track switch never splices old and
//! new audio.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use rtrb::{Consumer, Producer, RingBuffer};
use serde::{Deserialize, Serialize};

/// Samples per tap block, aligned with the DSP block (`DSP_BLOCK_SAMPLES`).
pub const TAP_BLOCK_SAMPLES: usize = 1024;

/// 32 blocks: ~341 ms of 48 kHz stereo, ~113 ms of 48 kHz 5.1.
const TAP_RING_BLOCKS: usize = 32;

/// Frames kept in the shared history: ~341 ms at 48 kHz, capped at 96 kHz for FFT 8192.
const TAP_HISTORY_MAX_FRAMES: usize = 16_384;

/// Which side of the volume/mute gain a snapshot reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TapPoint {
    /// ReplayGain + EQ + peak limiting, before the main volume/mute.
    #[default]
    PreFader,
    /// The samples as sent to the device, after the volume/mute gain.
    PostFader,
}

/// A caller-reused snapshot of the tap's rolling window. `samples` is interleaved.
#[derive(Debug, Clone, Default)]
pub struct AudioTapSnapshot {
    pub samples: Vec<f32>,
    pub channels: usize,
    pub sample_rate: u32,
    /// Stream sequence XOR voice sequence; changes on stream replacement, track switch and seek.
    pub generation: u64,
    pub signal_active: bool,
    /// Bumped whenever new samples enter the history.
    pub seq: u64,
}

/// One fixed-size block of Pre-fader samples plus the gain in force while it was rendered.
#[derive(Clone, Copy)]
pub(crate) struct TapBlock {
    pub(crate) samples: [f32; TAP_BLOCK_SAMPLES],
    /// Valid interleaved `f32` count; always a whole number of frames.
    pub(crate) len: u16,
    pub(crate) channels: u16,
    pub(crate) sample_rate: u32,
    pub(crate) gain: f32,
    pub(crate) generation: u64,
}

#[derive(Debug, Default)]
struct TapHistory {
    pre: VecDeque<f32>,
    post: VecDeque<f32>,
    channels: usize,
    sample_rate: u32,
    generation: u64,
    seq: u64,
}

impl TapHistory {
    /// Appends one block, flushing everything first when the format or generation changed.
    fn push_block(
        &mut self,
        samples: &[f32],
        gain: f32,
        channels: usize,
        sample_rate: u32,
        generation: u64,
    ) {
        if channels == 0 {
            return;
        }
        if self.channels != channels
            || self.sample_rate != sample_rate
            || self.generation != generation
        {
            self.pre.clear();
            self.post.clear();
            self.channels = channels;
            self.sample_rate = sample_rate;
            self.generation = generation;
        }
        let usable = (samples.len() / channels) * channels;
        if usable == 0 {
            return;
        }
        let gain = if gain.is_finite() { gain } else { 0.0 };
        for sample in &samples[..usable] {
            self.pre.push_back(*sample);
            self.post.push_back(*sample * gain);
        }
        let cap = TAP_HISTORY_MAX_FRAMES * channels;
        while self.pre.len() > cap {
            self.pre.pop_front();
            self.post.pop_front();
        }
        self.seq = self.seq.wrapping_add(1);
    }
}

#[derive(Default)]
struct TapHubState {
    consumer: Option<Consumer<TapBlock>>,
    history: TapHistory,
}

/// Shared state behind every [`AudioTap`]: the current stream's consumer plus the rolling history.
pub(crate) struct AudioTapHub {
    active_consumers: Arc<AtomicUsize>,
    signal_active: Arc<AtomicBool>,
    stream_seq: AtomicU64,
    state: Mutex<TapHubState>,
}

impl std::fmt::Debug for AudioTapHub {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("AudioTapHub")
            .field(
                "active_consumers",
                &self.active_consumers.load(Ordering::Relaxed),
            )
            .field("signal_active", &self.signal_active.load(Ordering::Relaxed))
            .field("stream_seq", &self.stream_seq.load(Ordering::Relaxed))
            .finish_non_exhaustive()
    }
}

impl AudioTapHub {
    pub(crate) fn new() -> Self {
        Self {
            active_consumers: Arc::new(AtomicUsize::new(0)),
            signal_active: Arc::new(AtomicBool::new(false)),
            stream_seq: AtomicU64::new(0),
            state: Mutex::new(TapHubState::default()),
        }
    }

    /// A new stream took over: install its consumer under the non-RT mutex and hand the producer
    /// to the renderer. The previous consumer is dropped, so its producer pushes are ignored.
    pub(crate) fn install_stream(&self) -> TapWriter {
        let (producer, consumer) = RingBuffer::new(TAP_RING_BLOCKS);
        let stream_seq = self
            .stream_seq
            .fetch_add(1, Ordering::AcqRel)
            .wrapping_add(1);
        lock(&self.state).consumer = Some(consumer);
        TapWriter {
            producer,
            active_consumers: Arc::clone(&self.active_consumers),
            signal_active: Arc::clone(&self.signal_active),
            stream_seq,
        }
    }

    /// Drains the newest blocks into the history and copies the latest frames to `out`.
    pub(crate) fn read_snapshot(
        &self,
        point: TapPoint,
        max_frames: usize,
        out: &mut AudioTapSnapshot,
    ) {
        let mut state = lock(&self.state);
        let TapHubState { consumer, history } = &mut *state;
        if let Some(consumer) = consumer.as_mut() {
            while let Ok(block) = consumer.pop() {
                let len = usize::from(block.len).min(TAP_BLOCK_SAMPLES);
                history.push_block(
                    &block.samples[..len],
                    block.gain,
                    usize::from(block.channels),
                    block.sample_rate,
                    block.generation,
                );
            }
        }
        out.channels = history.channels;
        out.sample_rate = history.sample_rate;
        out.generation = history.generation;
        out.seq = history.seq;
        out.signal_active = self.signal_active.load(Ordering::Acquire);
        out.samples.clear();
        let channels = history.channels;
        if channels == 0 || max_frames == 0 {
            return;
        }
        let source = match point {
            TapPoint::PreFader => &history.pre,
            TapPoint::PostFader => &history.post,
        };
        let frames = (source.len() / channels).min(max_frames);
        if frames == 0 {
            return;
        }
        let skip = source.len() - frames * channels;
        out.samples.extend(source.iter().skip(skip));
    }
}

/// The render callback's end of the tap ring. Every method is allocation-free and lock-free.
pub(crate) struct TapWriter {
    producer: Producer<TapBlock>,
    active_consumers: Arc<AtomicUsize>,
    signal_active: Arc<AtomicBool>,
    stream_seq: u64,
}

impl TapWriter {
    /// Publishes whether the voice is currently rendering audio (a plain atomic store).
    pub(crate) fn set_signal_active(&self, active: bool) {
        self.signal_active.store(active, Ordering::Release);
    }

    /// Packs whole frames into blocks and pushes them. Skipped entirely with no lease mounted,
    /// and full rings drop blocks instead of blocking.
    pub(crate) fn push_samples(
        &mut self,
        samples: &[f32],
        channels: usize,
        sample_rate: u32,
        gain: f32,
        voice_generation: u64,
    ) {
        if self.active_consumers.load(Ordering::Relaxed) == 0
            || channels == 0
            || channels > TAP_BLOCK_SAMPLES
        {
            return;
        }
        let usable = (samples.len() / channels) * channels;
        if usable == 0 {
            return;
        }
        let generation = (self.stream_seq << 32) ^ voice_generation;
        let per_block = (TAP_BLOCK_SAMPLES / channels) * channels;
        let mut block = TapBlock {
            samples: [0.0; TAP_BLOCK_SAMPLES],
            len: 0,
            channels: channels as u16,
            sample_rate,
            gain,
            generation,
        };
        let mut offset = 0;
        while offset < usable {
            let len = per_block.min(usable - offset);
            block.len = len as u16;
            block.samples[..len].copy_from_slice(&samples[offset..offset + len]);
            // Full (UI fell behind) or abandoned (stream replaced): drop, never block.
            let _ = self.producer.push(block);
            offset += len;
        }
    }
}

/// Monotonic per-voice generation, seeded before the voice reaches the callback.
pub(crate) fn next_tap_generation() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

/// Cheap handle to the player's real-time tap. Any number of analyser tabs can clone it.
#[derive(Debug, Clone)]
pub struct AudioTap {
    hub: Arc<AudioTapHub>,
}

impl AudioTap {
    pub(crate) fn new(hub: Arc<AudioTapHub>) -> Self {
        Self { hub }
    }

    /// A RAII lease: while any lease lives, the callback copies samples (and only then).
    pub fn subscribe(&self) -> AudioTapLease {
        self.hub.active_consumers.fetch_add(1, Ordering::AcqRel);
        AudioTapLease {
            hub: Arc::clone(&self.hub),
        }
    }

    pub fn is_signal_active(&self) -> bool {
        self.hub.signal_active.load(Ordering::Acquire)
    }

    /// Drains new blocks and copies the latest `max_frames` frames of `point` into `out`.
    pub fn read_snapshot(&self, point: TapPoint, max_frames: usize, out: &mut AudioTapSnapshot) {
        self.hub.read_snapshot(point, max_frames, out);
    }

    /// Feeds deterministic synthetic audio into the history: UI/rendering tests never need a
    /// device. A new `generation` or format flushes the stale history first.
    #[cfg(any(test, feature = "test-support"))]
    pub fn inject_test_samples(
        &self,
        samples: &[f32],
        channels: usize,
        sample_rate: u32,
        gain: f32,
        generation: u64,
        signal_active: bool,
    ) {
        lock(&self.hub.state)
            .history
            .push_block(samples, gain, channels, sample_rate, generation);
        self.hub
            .signal_active
            .store(signal_active, Ordering::Release);
    }
}

/// Keeps the tap active while it lives; the last drop lets the callback skip the copy.
#[derive(Debug)]
pub struct AudioTapLease {
    hub: Arc<AudioTapHub>,
}

impl Drop for AudioTapLease {
    fn drop(&mut self) {
        self.hub.active_consumers.fetch_sub(1, Ordering::AcqRel);
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poison| poison.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn subscribed() -> (AudioTap, AudioTapLease, TapWriter) {
        let hub = Arc::new(AudioTapHub::new());
        let tap = AudioTap::new(Arc::clone(&hub));
        let lease = tap.subscribe();
        let writer = hub.install_stream();
        (tap, lease, writer)
    }

    #[test]
    fn tap_skips_when_no_consumers_and_delivers_when_subscribed() {
        let hub = Arc::new(AudioTapHub::new());
        let tap = AudioTap::new(Arc::clone(&hub));
        let mut writer = hub.install_stream();
        writer.set_signal_active(true);
        writer.push_samples(&[0.5, -0.5], 2, 48_000, 1.0, 1);

        let mut out = AudioTapSnapshot::default();
        tap.read_snapshot(TapPoint::PreFader, 16, &mut out);
        assert!(
            out.samples.is_empty(),
            "no lease mounted: nothing was copied"
        );
        assert!(out.signal_active, "the signal flag is still published");

        let _lease = tap.subscribe();
        writer.push_samples(&[0.25, -0.25], 2, 48_000, 1.0, 1);
        tap.read_snapshot(TapPoint::PreFader, 16, &mut out);
        assert_eq!(out.samples, vec![0.25, -0.25]);
        assert_eq!((out.channels, out.sample_rate), (2, 48_000));
        assert!(out.seq > 0);
    }

    #[test]
    fn pre_and_post_fader_diverge_on_mute_and_seek_resets_history() {
        let (tap, _lease, mut writer) = subscribed();
        let mut out = AudioTapSnapshot::default();

        writer.push_samples(&[0.5, -0.5], 2, 48_000, 1.0, 1);
        tap.read_snapshot(TapPoint::PreFader, 8, &mut out);
        assert_eq!(out.samples, vec![0.5, -0.5]);
        tap.read_snapshot(TapPoint::PostFader, 8, &mut out);
        assert_eq!(out.samples, vec![0.5, -0.5]);

        // Muted: Post-fader goes silent, Pre-fader keeps the programme material.
        writer.push_samples(&[0.5, -0.5], 2, 48_000, 0.0, 1);
        tap.read_snapshot(TapPoint::PreFader, 1, &mut out);
        assert_eq!(out.samples, vec![0.5, -0.5]);
        tap.read_snapshot(TapPoint::PostFader, 1, &mut out);
        assert_eq!(out.samples, vec![0.0, 0.0]);

        // A seek bumps the voice generation: the old frames must not be spliced in.
        writer.push_samples(&[0.1, 0.2], 2, 48_000, 0.5, 2);
        tap.read_snapshot(TapPoint::PreFader, 64, &mut out);
        assert_eq!(out.samples, vec![0.1, 0.2]);
        tap.read_snapshot(TapPoint::PostFader, 64, &mut out);
        assert_eq!(out.samples, vec![0.05, 0.1]);

        writer.set_signal_active(false);
        tap.read_snapshot(TapPoint::PreFader, 1, &mut out);
        assert!(!out.signal_active);
    }

    #[test]
    fn tap_survives_stream_replacement_and_clears_stale_history() {
        let hub = Arc::new(AudioTapHub::new());
        let tap = AudioTap::new(Arc::clone(&hub));
        let _lease = tap.subscribe();
        let mut first = hub.install_stream();
        first.push_samples(&[1.0, -1.0], 2, 48_000, 1.0, 1);

        // The device stream is reopened: a fresh consumer takes over while the lease lives on.
        let mut second = hub.install_stream();
        first.push_samples(&[0.75, -0.75], 2, 48_000, 1.0, 1);
        second.push_samples(&[0.25, -0.25], 2, 48_000, 1.0, 1);

        let mut out = AudioTapSnapshot::default();
        tap.read_snapshot(TapPoint::PreFader, 64, &mut out);
        assert_eq!(out.samples, vec![0.25, -0.25]);
        assert_eq!(
            out.generation,
            (2u64 << 32) ^ 1,
            "the new stream's sequence identifies the generation"
        );
    }
}
