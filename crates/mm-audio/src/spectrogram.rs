//! Offline streaming STFT for the spectrogram analyser plugin.
//!
//! One pass decodes PCM (native `rodio`/Symphonia first, the FFmpeg sidecar for CUE slices and
//! exotic codecs), runs a bounded hop-sampled STFT, and keeps only quantised `i16` (`0.01 dB`)
//! grids plus objective stats. Columns are merged 2:1 online when the adaptive ceiling is reached,
//! so memory never exceeds `SPECTROGRAM_BUDGET_BYTES` (20 MiB) regardless of track length. Switching
//! palettes, dB range, frequency scale, channel mode or comparison layout never re-decodes.

use std::fs::File;
use std::io::BufReader;
use std::path::PathBuf;

use rodio::Source;
use serde::{Deserialize, Serialize};

use crate::analysis::{ChannelMode, build_window, channel_labels, fft_in_place, linear_to_dbfs};
use crate::decoder::{
    AudioDecodeError, AudioDecodeErrorCode, DecodeCancelToken, DecodeOptions, stream_audio_pcm,
};

pub use crate::analysis::WindowKind;

/// Highest channel count analysed; 7.1 surround fits.
const MAX_ANALYZED_CHANNELS: usize = 8;
/// Hard ceiling for every `i16` grid of one track.
const SPECTROGRAM_BUDGET_BYTES: usize = 20 * 1024 * 1024;
/// Lowest dB the grids store, and the digital-silence reading.
const DB_FLOOR: f32 = -160.0;
/// Native decode read size in samples (interleaved), also the cancellation check cadence.
const NATIVE_CHUNK_SAMPLES: usize = 4096;
/// Fallback sample rate when neither the library nor a probe supplied one.
const FALLBACK_SAMPLE_RATE: u32 = 48_000;
/// Fallback channel count for the FFmpeg path.
const FALLBACK_CHANNELS: u16 = 2;

/// Vertical frequency mapping of a spectrogram.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SpectrogramFreqScale {
    /// `0 Hz ..= max_hz`, evenly spaced.
    #[default]
    Linear,
    /// `20 Hz ..= max_hz`, logarithmic.
    Log,
    /// Mel perceptual scale.
    Mel,
}

/// Which lane of a [`SpectrogramData`] is displayed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SpectrogramChannelMode {
    /// Physical channels averaged in the power (RMS) domain.
    #[default]
    Combined,
    /// One lane per physical channel.
    SplitChannels,
    /// Channel 0.
    Left,
    /// Channel 1, or channel 0 for mono.
    Right,
    /// `(L + R) / 2`.
    Mid,
    /// `(L - R) / 2`; a mono source reads the `-160 dB` floor.
    Side,
}

/// How a track's time axis is aligned against a shared comparison axis.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SpectrogramTimeAlign {
    /// Absolute seconds; a shorter track leaves the tail empty.
    #[default]
    Seconds,
    /// Each track is stretched across `0% ..= 100%` of the shared axis.
    Normalized,
}

/// One analysis request.
#[derive(Debug, Clone)]
pub struct SpectrogramRequest {
    pub file_path: PathBuf,
    /// The FFmpeg sidecar, when one is installed. Native formats decode without it.
    pub ffmpeg_path: Option<PathBuf>,
    /// Native sample rate, only used by the FFmpeg fallback (CUE slices, exotic codecs).
    pub source_sample_rate: Option<u32>,
    /// Native channel count, only used by the FFmpeg fallback.
    pub source_channels: Option<u16>,
    /// CUE slice start, in milliseconds.
    pub start_ms: Option<f64>,
    /// CUE slice duration, in milliseconds.
    pub duration_ms: Option<f64>,
    /// Duration estimate for hop sizing and progress.
    pub expected_duration_ms: Option<f64>,
    /// Requested FFT size; see [`sanitize_spectrogram_fft_size`].
    pub fft_size: usize,
    pub window: WindowKind,
    /// Requested column ceiling (clamped to `64 ..= 2048`).
    pub max_columns: usize,
}

/// Objective acoustic measurements of the whole analysed stream.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpectrogramStats {
    pub sample_rate: u32,
    pub channels: u16,
    pub total_frames: u64,
    pub duration_secs: f64,
    pub peak_dbfs: f32,
    pub rms_dbfs: f32,
    pub clipped_samples: u64,
    /// Highest frequency that sustains energy above the noise floor, if any.
    pub measured_cutoff_hz: Option<f32>,
}

/// Quantised STFT grids and stats of one track.
#[derive(Debug, Clone)]
pub struct SpectrogramData {
    stats: SpectrogramStats,
    fft_size: usize,
    window: WindowKind,
    columns: usize,
    freq_bins: usize,
    /// One column-major grid per analysed physical channel (`columns * freq_bins`).
    grids: Vec<Vec<i16>>,
    /// Eagerly computed Mid/Side grids for any source with at least two channels.
    mid_grid: Option<Vec<i16>>,
    side_grid: Option<Vec<i16>>,
}

impl SpectrogramData {
    pub fn stats(&self) -> &SpectrogramStats {
        &self.stats
    }

    pub fn fft_size(&self) -> usize {
        self.fft_size
    }

    pub fn window(&self) -> WindowKind {
        self.window
    }

    pub fn columns(&self) -> usize {
        self.columns
    }

    pub fn freq_bins(&self) -> usize {
        self.freq_bins
    }

    /// Bytes held by the quantised grids.
    pub fn approx_bytes(&self) -> usize {
        let grid_count = self.grids.len()
            + usize::from(self.mid_grid.is_some())
            + usize::from(self.side_grid.is_some());
        grid_count
            .saturating_mul(self.columns)
            .saturating_mul(self.freq_bins)
            .saturating_mul(std::mem::size_of::<i16>())
    }

    pub fn nyquist_hz(&self) -> f32 {
        self.stats.sample_rate as f32 * 0.5
    }

    /// Number of lanes the given channel mode draws.
    pub fn lane_count(&self, mode: SpectrogramChannelMode) -> usize {
        match mode {
            SpectrogramChannelMode::SplitChannels => self.grids.len(),
            _ => 1,
        }
    }

    /// Stable per-lane labels for the given channel mode.
    pub fn lane_labels(&self, mode: SpectrogramChannelMode) -> Vec<&'static str> {
        match mode {
            SpectrogramChannelMode::SplitChannels => {
                channel_labels(self.grids.len(), ChannelMode::All)
            }
            SpectrogramChannelMode::Combined => vec!["Mix"],
            SpectrogramChannelMode::Left => vec!["L"],
            SpectrogramChannelMode::Right => vec!["R"],
            SpectrogramChannelMode::Mid => vec!["Mid"],
            SpectrogramChannelMode::Side => vec!["Side"],
        }
    }

    /// Grid dB at `(time_sec, hz)` for one lane, or `None` outside the track's coverage.
    ///
    /// `Combined` averages the physical channels in the power domain, which is the RMS energy
    /// average and never biased by phase cancellation.
    pub fn sample_db(
        &self,
        mode: SpectrogramChannelMode,
        lane: usize,
        time_sec: f64,
        hz: f32,
        total_time_sec: Option<f64>,
        align: SpectrogramTimeAlign,
    ) -> Option<f32> {
        if self.columns == 0 || self.freq_bins == 0 {
            return None;
        }
        if !hz.is_finite() || hz < 0.0 || hz > self.nyquist_hz() {
            return None;
        }
        let duration = self.stats.duration_secs;
        let frac = match align {
            SpectrogramTimeAlign::Seconds => {
                if !time_sec.is_finite() || time_sec < 0.0 || time_sec > duration {
                    return None;
                }
                if duration > 0.0 {
                    time_sec / duration
                } else {
                    0.0
                }
            }
            SpectrogramTimeAlign::Normalized => match total_time_sec {
                Some(total) if total.is_finite() && total > 0.0 => {
                    if !time_sec.is_finite() || time_sec < 0.0 || time_sec > total {
                        return None;
                    }
                    time_sec / total
                }
                _ => {
                    if !time_sec.is_finite() || time_sec < 0.0 || time_sec > duration {
                        return None;
                    }
                    if duration > 0.0 {
                        time_sec / duration
                    } else {
                        0.0
                    }
                }
            },
        };
        let column = (frac * self.columns as f64).floor();
        let column = column.clamp(0.0, self.columns as f64 - 1.0) as usize;
        let nyquist = self.nyquist_hz();
        let bin = if nyquist > 0.0 {
            ((hz / nyquist) * (self.freq_bins - 1) as f32).round()
        } else {
            0.0
        };
        let bin = bin.clamp(0.0, (self.freq_bins - 1) as f32) as usize;
        let offset = column * self.freq_bins + bin;
        let grid_db = |grid: &[i16]| f32::from(grid[offset]) * 0.01;

        match mode {
            SpectrogramChannelMode::Combined => {
                if self.grids.is_empty() {
                    return None;
                }
                let mut power = 0.0f64;
                for grid in &self.grids {
                    power += 10.0f64.powf(f64::from(grid_db(grid)) / 10.0);
                }
                let mean = power / self.grids.len() as f64;
                Some((10.0 * mean.log10()) as f32)
            }
            SpectrogramChannelMode::SplitChannels => self.grids.get(lane).map(|g| grid_db(g)),
            SpectrogramChannelMode::Left => self.grids.first().map(|g| grid_db(g)),
            SpectrogramChannelMode::Right => self
                .grids
                .get(1)
                .or_else(|| self.grids.first())
                .map(|g| grid_db(g)),
            SpectrogramChannelMode::Mid => self
                .mid_grid
                .as_deref()
                .or_else(|| self.grids.first().map(Vec::as_slice))
                .map(&grid_db),
            SpectrogramChannelMode::Side => {
                Some(self.side_grid.as_deref().map_or(DB_FLOOR, grid_db))
            }
        }
    }

    /// Pixel fraction (`0.0` bottom .. `1.0` top) to frequency.
    pub fn y_frac_to_hz(y_frac: f32, max_hz: f32, scale: SpectrogramFreqScale) -> f32 {
        let max_hz = if max_hz.is_finite() {
            max_hz.max(0.0)
        } else {
            0.0
        };
        let y = if y_frac.is_finite() {
            y_frac.clamp(0.0, 1.0)
        } else {
            0.0
        };
        match scale {
            SpectrogramFreqScale::Linear => y * max_hz,
            SpectrogramFreqScale::Log => {
                let low = 20.0f32.min(max_hz);
                if max_hz <= low {
                    y * max_hz
                } else {
                    low * (max_hz / low).powf(y)
                }
            }
            SpectrogramFreqScale::Mel => {
                let mel_max = hz_to_mel(max_hz);
                mel_to_hz(y * mel_max)
            }
        }
    }

    /// Frequency to pixel fraction, the exact inverse of [`Self::y_frac_to_hz`].
    pub fn hz_to_y_frac(hz: f32, max_hz: f32, scale: SpectrogramFreqScale) -> f32 {
        let max_hz = if max_hz.is_finite() {
            max_hz.max(0.0)
        } else {
            0.0
        };
        let hz = if hz.is_finite() {
            hz.clamp(0.0, max_hz)
        } else {
            0.0
        };
        match scale {
            SpectrogramFreqScale::Linear => {
                if max_hz > 0.0 {
                    hz / max_hz
                } else {
                    0.0
                }
            }
            SpectrogramFreqScale::Log => {
                let low = 20.0f32.min(max_hz);
                if max_hz <= low {
                    if max_hz > 0.0 { hz / max_hz } else { 0.0 }
                } else {
                    ((hz.max(low) / low).ln() / (max_hz / low).ln()).clamp(0.0, 1.0)
                }
            }
            SpectrogramFreqScale::Mel => {
                let mel_max = hz_to_mel(max_hz);
                if mel_max > 0.0 {
                    (hz_to_mel(hz) / mel_max).clamp(0.0, 1.0)
                } else {
                    0.0
                }
            }
        }
    }
}

fn hz_to_mel(hz: f32) -> f32 {
    2595.0 * (1.0 + hz / 700.0).log10()
}

fn mel_to_hz(mel: f32) -> f32 {
    700.0 * (10.0f32.powf(mel / 2595.0) - 1.0)
}

/// Snaps an FFT size to the supported set (nearest, `2048` for `0`).
pub fn sanitize_spectrogram_fft_size(size: usize) -> usize {
    const SUPPORTED: [usize; 4] = [1024, 2048, 4096, 8192];
    if size == 0 {
        return 2048;
    }
    let mut best = SUPPORTED[0];
    let mut best_distance = usize::MAX;
    for candidate in SUPPORTED {
        let distance = candidate.abs_diff(size);
        if distance < best_distance {
            best = candidate;
            best_distance = distance;
        }
    }
    best
}

/// Analyses `request`, reporting progress in `0.0 ..= 1.0`.
pub fn compute_spectrogram(
    request: &SpectrogramRequest,
    cancel: &DecodeCancelToken,
    mut on_progress: impl FnMut(f32),
) -> Result<SpectrogramData, AudioDecodeError> {
    if cancel.is_cancelled() {
        return Err(cancelled_error());
    }
    let fft_size = sanitize_spectrogram_fft_size(request.fft_size);
    let native_allowed = request.start_ms.is_none() && request.duration_ms.is_none();

    if native_allowed {
        match decode_native(request, cancel, fft_size, &mut on_progress)? {
            NativeOutcome::Done(data) => return Ok(data),
            NativeOutcome::Unsupported(error) => {
                if request.ffmpeg_path.is_none() {
                    return Err(error);
                }
            }
        }
    }

    decode_streamed(request, cancel, fft_size, &mut on_progress)
}

/// Analyses interleaved PCM already in memory; the deterministic test and fixture entry point.
pub fn compute_spectrogram_from_pcm(
    samples: &[f32],
    sample_rate: u32,
    channels: u16,
    fft_size: usize,
    window: WindowKind,
    max_columns: usize,
) -> SpectrogramData {
    let mut accumulator = Accumulator::new(
        sample_rate.max(1),
        channels.max(1),
        sanitize_spectrogram_fft_size(fft_size),
        window,
        max_columns,
        None,
    );
    accumulator.push_interleaved(samples);
    accumulator.finish()
}

enum NativeOutcome {
    Done(SpectrogramData),
    /// The in-process decoder cannot open this container; the caller may fall back to FFmpeg.
    Unsupported(AudioDecodeError),
}

fn decode_native(
    request: &SpectrogramRequest,
    cancel: &DecodeCancelToken,
    fft_size: usize,
    on_progress: &mut impl FnMut(f32),
) -> Result<NativeOutcome, AudioDecodeError> {
    let file = File::open(&request.file_path).map_err(|err| {
        AudioDecodeError::new(
            AudioDecodeErrorCode::Io,
            format!("Cannot open audio file: {err}"),
        )
    })?;
    let mut decoder = match rodio::Decoder::new(BufReader::new(file)) {
        Ok(decoder) => decoder,
        Err(err) => {
            return Ok(NativeOutcome::Unsupported(AudioDecodeError::new(
                AudioDecodeErrorCode::Decode,
                format!("Native decoder cannot open this file: {err}"),
            )));
        }
    };
    let sample_rate = decoder.sample_rate().get().max(1);
    let channels = decoder.channels().get().max(1);
    let mut progress = Progress::new(request.expected_duration_ms, sample_rate);
    let mut accumulator = Accumulator::new(
        sample_rate,
        channels,
        fft_size,
        request.window,
        request.max_columns,
        request.expected_duration_ms,
    );

    let mut chunk = Vec::with_capacity(NATIVE_CHUNK_SAMPLES);
    loop {
        if cancel.is_cancelled() {
            return Err(cancelled_error());
        }
        match decoder.next() {
            Some(sample) => {
                chunk.push(sample);
                if chunk.len() >= NATIVE_CHUNK_SAMPLES {
                    accumulator.push_interleaved(&chunk);
                    chunk.clear();
                    progress.update(accumulator.total_frames, on_progress);
                }
            }
            None => break,
        }
    }
    if !chunk.is_empty() {
        accumulator.push_interleaved(&chunk);
    }
    progress.finish(on_progress);
    Ok(NativeOutcome::Done(accumulator.finish()))
}

fn decode_streamed(
    request: &SpectrogramRequest,
    cancel: &DecodeCancelToken,
    fft_size: usize,
    on_progress: &mut impl FnMut(f32),
) -> Result<SpectrogramData, AudioDecodeError> {
    if cancel.is_cancelled() {
        return Err(cancelled_error());
    }
    let sample_rate = request
        .source_sample_rate
        .unwrap_or(FALLBACK_SAMPLE_RATE)
        .max(1);
    let channels = request.source_channels.unwrap_or(FALLBACK_CHANNELS).max(1);
    let mut accumulator = Accumulator::new(
        sample_rate,
        channels,
        fft_size,
        request.window,
        request.max_columns,
        request.expected_duration_ms,
    );
    let mut progress = Progress::new(request.expected_duration_ms, sample_rate);
    let options = DecodeOptions {
        sample_rate: Some(sample_rate),
        channels: Some(channels),
        start_ms: request.start_ms,
        duration_ms: request.duration_ms,
        ffmpeg_path: request.ffmpeg_path.clone(),
        cancel: Some(cancel.clone()),
        ..DecodeOptions::default()
    };
    stream_audio_pcm(
        &request.file_path,
        |pcm| {
            accumulator.push_interleaved(pcm);
            progress.update(accumulator.total_frames, on_progress);
        },
        &options,
    )?;
    progress.finish(on_progress);
    Ok(accumulator.finish())
}

fn cancelled_error() -> AudioDecodeError {
    AudioDecodeError::new(
        AudioDecodeErrorCode::Cancelled,
        "Spectrogram analysis cancelled",
    )
}

/// Throttled progress emitter: at most one callback per 1 % change.
struct Progress {
    expected_frames: Option<f64>,
    last: f32,
}

impl Progress {
    fn new(expected_duration_ms: Option<f64>, sample_rate: u32) -> Self {
        let expected_frames = expected_duration_ms
            .filter(|ms| ms.is_finite() && *ms > 0.0)
            .map(|ms| ms / 1000.0 * f64::from(sample_rate));
        Self {
            expected_frames,
            last: -1.0,
        }
    }

    fn update(&mut self, frames: u64, on: &mut impl FnMut(f32)) {
        let Some(expected) = self.expected_frames.filter(|expected| *expected > 0.0) else {
            return;
        };
        let progress = (frames as f64 / expected) as f32;
        self.emit(progress, on);
    }

    fn finish(&mut self, on: &mut impl FnMut(f32)) {
        self.last = 1.0;
        on(1.0);
    }

    fn emit(&mut self, progress: f32, on: &mut impl FnMut(f32)) {
        let progress = if progress.is_finite() {
            progress.clamp(0.0, 0.99)
        } else {
            0.0
        };
        if progress - self.last >= 0.01 {
            self.last = progress;
            on(progress);
        }
    }
}

fn quantize_db(db: f32) -> i16 {
    let db = if db.is_finite() { db } else { DB_FLOOR };
    (db.clamp(DB_FLOOR, 0.0) * 100.0).round() as i16
}

/// One streaming STFT pass: rolling windows -> quantised columns -> stats.
struct Accumulator {
    sample_rate: u32,
    /// Source channel count (may exceed [`MAX_ANALYZED_CHANNELS`] for `Combined` stats).
    channels: u16,
    /// Channels actually transformed and stored.
    analyzed: usize,
    fft_size: usize,
    bins: usize,
    window: WindowKind,
    window_sum: f32,
    window_coeffs: Vec<f32>,
    re: Vec<f32>,
    im: Vec<f32>,
    rings: Vec<Vec<f32>>,
    mid_ring: Option<Vec<f32>>,
    side_ring: Option<Vec<f32>>,
    ring_pos: usize,
    filled: usize,
    since_column: usize,
    hop: usize,
    columns: usize,
    effective_max_columns: usize,
    grids: Vec<Vec<i16>>,
    mid_grid: Option<Vec<i16>>,
    side_grid: Option<Vec<i16>>,
    column_scratch: Vec<i16>,
    peak_abs: f32,
    sum_sq: f64,
    sample_count: u64,
    clipped: u64,
    total_frames: u64,
}

impl Accumulator {
    fn new(
        sample_rate: u32,
        channels: u16,
        fft_size: usize,
        window: WindowKind,
        max_columns: usize,
        expected_duration_ms: Option<f64>,
    ) -> Self {
        let channels = channels.max(1);
        let analyzed = usize::from(channels).min(MAX_ANALYZED_CHANNELS);
        let bins = fft_size / 2 + 1;
        let grid_count = if analyzed >= 2 { analyzed + 2 } else { 1 };
        let cap_by_mem = SPECTROGRAM_BUDGET_BYTES / (bins * grid_count * 2).max(1);
        let effective_max_columns = max_columns.clamp(64, 2048).min(cap_by_mem.max(64)) & !1;
        let hop = initial_hop(
            fft_size,
            effective_max_columns,
            expected_duration_ms,
            sample_rate,
        );
        let window_coeffs = build_window(window, fft_size);
        let window_sum = window_coeffs.iter().sum::<f32>().max(f32::MIN_POSITIVE);
        let mut grids = Vec::with_capacity(analyzed);
        for _ in 0..analyzed {
            grids.push(Vec::new());
        }
        let (mid_ring, mid_grid, side_ring, side_grid) = if analyzed >= 2 {
            (
                Some(vec![0.0; fft_size]),
                Some(Vec::new()),
                Some(vec![0.0; fft_size]),
                Some(Vec::new()),
            )
        } else {
            (None, None, None, None)
        };
        Self {
            sample_rate,
            channels,
            analyzed,
            fft_size,
            bins,
            window,
            window_sum,
            window_coeffs,
            re: vec![0.0; fft_size],
            im: vec![0.0; fft_size],
            rings: (0..analyzed).map(|_| vec![0.0; fft_size]).collect(),
            mid_ring,
            side_ring,
            ring_pos: 0,
            filled: 0,
            since_column: 0,
            hop: hop.max(1),
            columns: 0,
            effective_max_columns: effective_max_columns.max(2),
            grids,
            mid_grid,
            side_grid,
            column_scratch: Vec::with_capacity(bins),
            peak_abs: 0.0,
            sum_sq: 0.0,
            sample_count: 0,
            clipped: 0,
            total_frames: 0,
        }
    }

    fn push_interleaved(&mut self, samples: &[f32]) {
        let stride = usize::from(self.channels);
        if stride == 0 {
            return;
        }
        let frames = samples.len() / stride;
        for frame in 0..frames {
            let base = frame * stride;
            for (channel, ring) in self.rings.iter_mut().enumerate() {
                ring[self.ring_pos] = samples[base + channel];
            }
            if let (Some(mid), Some(side)) = (self.mid_ring.as_mut(), self.side_ring.as_mut()) {
                let left = samples[base];
                let right = samples[base + 1];
                mid[self.ring_pos] = (left + right) * 0.5;
                side[self.ring_pos] = (left - right) * 0.5;
            }
            for sample in &samples[base..base + stride] {
                let magnitude = sample.abs();
                if magnitude > self.peak_abs {
                    self.peak_abs = magnitude;
                }
                self.sum_sq += f64::from(*sample) * f64::from(*sample);
                if magnitude >= 1.0 - 1.0e-6 {
                    self.clipped += 1;
                }
                self.sample_count += 1;
            }
            self.ring_pos = (self.ring_pos + 1) % self.fft_size;
            self.filled = (self.filled + 1).min(self.fft_size);
            self.total_frames += 1;
            self.since_column += 1;
            if self.filled == self.fft_size && self.since_column >= self.hop {
                self.emit_column();
                self.since_column = 0;
            }
        }
    }

    /// Computes one column for every lane and merges 2:1 when the adaptive ceiling is reached.
    fn emit_column(&mut self) {
        for channel in 0..self.analyzed {
            self.compute_lane(channel);
            self.grids[channel].extend_from_slice(&self.column_scratch);
        }
        if self.mid_ring.is_some() {
            self.compute_lane(self.analyzed);
            if let Some(grid) = self.mid_grid.as_mut() {
                grid.extend_from_slice(&self.column_scratch);
            }
        }
        if self.side_ring.is_some() {
            self.compute_lane(self.analyzed + 1);
            if let Some(grid) = self.side_grid.as_mut() {
                grid.extend_from_slice(&self.column_scratch);
            }
        }
        self.columns += 1;
        if self.columns >= self.effective_max_columns {
            self.merge_columns();
        }
    }

    fn compute_lane(&mut self, lane: usize) {
        self.re.fill(0.0);
        self.im.fill(0.0);
        let ring = if lane < self.analyzed {
            &self.rings[lane]
        } else if lane == self.analyzed {
            self.mid_ring.as_ref().expect("mid ring exists when laned")
        } else {
            self.side_ring
                .as_ref()
                .expect("side ring exists when laned")
        };
        let (pos, filled, n) = (self.ring_pos, self.filled, self.fft_size);
        for (k, coeff) in self.window_coeffs.iter().enumerate() {
            if filled >= n {
                self.re[k] = ring[(pos + k) % n] * *coeff;
            } else if k < filled {
                self.re[k] = ring[k] * *coeff;
            } else {
                break;
            }
        }
        fft_in_place(&mut self.re, &mut self.im);
        let scale = 2.0 / self.window_sum;
        self.column_scratch.clear();
        for bin in 0..self.bins {
            let re = self.re[bin];
            let im = self.im[bin];
            let magnitude = (re * re + im * im).sqrt() * scale;
            let db = if magnitude > f32::MIN_POSITIVE {
                20.0 * magnitude.log10()
            } else {
                DB_FLOOR
            };
            self.column_scratch.push(quantize_db(db));
        }
    }

    fn merge_columns(&mut self) {
        let bins = self.bins;
        for grid in &mut self.grids {
            merge_grid(grid, bins);
        }
        if let Some(grid) = self.mid_grid.as_mut() {
            merge_grid(grid, bins);
        }
        if let Some(grid) = self.side_grid.as_mut() {
            merge_grid(grid, bins);
        }
        self.columns /= 2;
        self.hop = self.hop.saturating_mul(2);
    }

    fn finish(mut self) -> SpectrogramData {
        // A stream shorter than one FFT window still yields one zero-padded column.
        if self.columns == 0 && self.total_frames > 0 && self.filled > 0 {
            self.emit_column();
        }
        let duration_secs = if self.sample_rate > 0 {
            self.total_frames as f64 / f64::from(self.sample_rate)
        } else {
            0.0
        };
        let rms_linear = if self.sample_count > 0 {
            (self.sum_sq / self.sample_count as f64).sqrt() as f32
        } else {
            0.0
        };
        let measured_cutoff_hz = self.measured_cutoff();
        SpectrogramData {
            stats: SpectrogramStats {
                sample_rate: self.sample_rate,
                channels: self.channels,
                total_frames: self.total_frames,
                duration_secs,
                peak_dbfs: linear_to_dbfs(self.peak_abs, DB_FLOOR),
                rms_dbfs: linear_to_dbfs(rms_linear, DB_FLOOR),
                clipped_samples: self.clipped,
                measured_cutoff_hz,
            },
            fft_size: self.fft_size,
            window: self.window,
            columns: self.columns,
            freq_bins: self.bins,
            grids: self.grids,
            mid_grid: self.mid_grid,
            side_grid: self.side_grid,
        }
    }

    /// Highest sustained frequency above the noise floor, or `None` for silence.
    fn measured_cutoff(&self) -> Option<f32> {
        if self.columns == 0 || self.bins < 3 || self.grids.is_empty() {
            return None;
        }
        let bins = self.bins;
        let grid = &self.grids[0];
        let mut voiced = Vec::new();
        for (column, slice) in grid.chunks_exact(bins).enumerate() {
            let peak = slice.iter().copied().max().unwrap_or(i16::MIN);
            if f32::from(peak) * 0.01 > -75.0 {
                voiced.push(column);
            }
        }
        if voiced.is_empty() {
            return None;
        }
        let mut envelope = vec![DB_FLOOR; bins];
        let mut values = Vec::with_capacity(voiced.len());
        for (bin, slot) in envelope.iter_mut().enumerate() {
            values.clear();
            values.extend(
                voiced
                    .iter()
                    .map(|column| f32::from(grid[column * bins + bin]) * 0.01),
            );
            values.sort_unstable_by(f32::total_cmp);
            let index = (values.len() * 95 / 100).min(values.len().saturating_sub(1));
            *slot = values.get(index).copied().unwrap_or(DB_FLOOR);
        }
        let max_envelope = envelope.iter().copied().fold(f32::MIN, f32::max);
        if max_envelope <= -85.0 {
            return None;
        }
        let top_start = (bins * 95 / 100).min(bins - 1);
        let mut top = envelope[top_start..].to_vec();
        top.sort_unstable_by(f32::total_cmp);
        let noise_floor = top
            .get(top.len() / 2)
            .copied()
            .unwrap_or(DB_FLOOR)
            .min(-70.0);
        let threshold = (-85.0f32).max(noise_floor + 12.0);
        for bin in (2..bins).rev() {
            if envelope[bin] >= threshold
                && envelope[bin - 1] >= threshold
                && envelope[bin - 2] >= threshold
            {
                let hz = bin as f32 * self.sample_rate as f32 / self.fft_size as f32;
                return Some(hz.min(self.sample_rate as f32 * 0.5));
            }
        }
        None
    }
}

fn merge_grid(grid: &mut Vec<i16>, bins: usize) {
    if bins == 0 {
        return;
    }
    let pairs = grid.len() / bins / 2;
    for pair in 0..pairs {
        let first = 2 * pair * bins;
        let second = (2 * pair + 1) * bins;
        let dest = pair * bins;
        for bin in 0..bins {
            grid[dest + bin] = grid[first + bin].max(grid[second + bin]);
        }
    }
    grid.truncate(pairs * bins);
}

fn initial_hop(
    fft_size: usize,
    effective_max_columns: usize,
    expected_duration_ms: Option<f64>,
    sample_rate: u32,
) -> usize {
    let quarter = (fft_size / 4).max(1);
    let Some(ms) = expected_duration_ms.filter(|ms| ms.is_finite() && *ms > 0.0) else {
        return (fft_size / 2).max(1);
    };
    let estimated_frames = (ms / 1000.0 * f64::from(sample_rate)).max(0.0) as usize;
    quarter
        .max(estimated_frames / effective_max_columns.max(1))
        .max(1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn sine_samples(
        sample_rate: u32,
        channels: u16,
        seconds: f64,
        tones: &[(f64, f32)],
    ) -> Vec<f32> {
        let frames = (seconds * f64::from(sample_rate)).round() as usize;
        let stride = usize::from(channels);
        let mut samples = vec![0.0f32; frames * stride];
        for frame in 0..frames {
            let t = frame as f64 / f64::from(sample_rate);
            let value = tones
                .iter()
                .map(|(hz, amp)| (std::f64::consts::TAU * hz * t).sin() as f32 * amp)
                .sum::<f32>();
            for channel in 0..stride {
                samples[frame * stride + channel] = value;
            }
        }
        samples
    }

    fn write_wav(path: &Path, sample_rate: u32, channels: u16, samples: &[f32]) {
        let pcm: Vec<i16> = samples
            .iter()
            .map(|sample| (sample.clamp(-1.0, 1.0) * f32::from(i16::MAX)) as i16)
            .collect();
        let data_len = u32::try_from(pcm.len() * 2).unwrap();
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
        for sample in &pcm {
            bytes.extend_from_slice(&sample.to_le_bytes());
        }
        std::fs::write(path, bytes).unwrap();
    }

    #[test]
    fn sine_wave_peaks_at_expected_frequency_and_detects_cutoff_and_clipping() {
        let sample_rate = 48_000u32;
        let mut samples = sine_samples(sample_rate, 2, 2.0, &[(1_000.0, 0.4), (18_000.0, 0.4)]);
        // Five deliberately clipped samples, one channel each.
        for index in [100, 500, 900, 1_300, 1_700] {
            samples[index * 2] = 1.0;
        }
        let data =
            compute_spectrogram_from_pcm(&samples, sample_rate, 2, 2048, WindowKind::Hann, 512);
        let duration = data.stats().duration_secs;
        let at = |hz: f32| {
            data.sample_db(
                SpectrogramChannelMode::Combined,
                0,
                duration * 0.5,
                hz,
                None,
                SpectrogramTimeAlign::Seconds,
            )
            .unwrap()
        };
        assert!(at(1_000.0) > -15.0, "1 kHz peak: {}", at(1_000.0));
        assert!(at(18_000.0) > -15.0, "18 kHz peak: {}", at(18_000.0));
        assert!(at(21_000.0) < -70.0, "above 20 kHz: {}", at(21_000.0));
        let cutoff = data.stats().measured_cutoff_hz.expect("a cutoff");
        assert!(
            (17_000.0..=19_500.0).contains(&cutoff),
            "cutoff {cutoff} Hz"
        );
        assert_eq!(data.stats().clipped_samples, 5);
    }

    #[test]
    fn mid_and_side_are_phase_accurate() {
        let sample_rate = 48_000u32;
        let frames = 48_000usize;
        let mut in_phase = Vec::with_capacity(frames * 2);
        let mut out_of_phase = Vec::with_capacity(frames * 2);
        for frame in 0..frames {
            let t = frame as f64 / f64::from(sample_rate);
            let value = (std::f64::consts::TAU * 1_000.0 * t).sin() as f32 * 0.5;
            in_phase.push(value);
            in_phase.push(value);
            out_of_phase.push(value);
            out_of_phase.push(-value);
        }
        let sample = |data: &SpectrogramData, mode| {
            data.sample_db(
                mode,
                0,
                data.stats().duration_secs * 0.5,
                1_000.0,
                None,
                SpectrogramTimeAlign::Seconds,
            )
            .unwrap()
        };

        let same =
            compute_spectrogram_from_pcm(&in_phase, sample_rate, 2, 2048, WindowKind::Hann, 256);
        assert!(sample(&same, SpectrogramChannelMode::Mid) > -15.0);
        assert!(sample(&same, SpectrogramChannelMode::Side) < -100.0);

        let inverted = compute_spectrogram_from_pcm(
            &out_of_phase,
            sample_rate,
            2,
            2048,
            WindowKind::Hann,
            256,
        );
        assert!(sample(&inverted, SpectrogramChannelMode::Mid) < -100.0);
        assert!(sample(&inverted, SpectrogramChannelMode::Side) > -15.0);
    }

    #[test]
    fn online_column_merge_bounds_columns_and_memory_on_long_stream() {
        let samples = sine_samples(48_000, 1, 8.0, &[(1_000.0, 0.5)]);
        let data = compute_spectrogram_from_pcm(&samples, 48_000, 1, 2048, WindowKind::Hann, 64);
        assert!(data.columns() > 0);
        assert!(
            data.columns() <= 64,
            "columns {} exceeded the ceiling",
            data.columns()
        );
        assert!(
            data.approx_bytes() <= SPECTROGRAM_BUDGET_BYTES,
            "bytes {} exceeded the budget",
            data.approx_bytes()
        );
    }

    #[test]
    fn silent_and_ultrashort_streams_produce_finite_grid_without_cutoff() {
        let silence = vec![0.0f32; 48_000];
        let data = compute_spectrogram_from_pcm(&silence, 48_000, 1, 2048, WindowKind::Hann, 256);
        assert!(data.stats().peak_dbfs.is_finite());
        assert!(data.stats().rms_dbfs.is_finite());
        assert_eq!(data.stats().clipped_samples, 0);
        assert_eq!(data.stats().measured_cutoff_hz, None);
        let db = data
            .sample_db(
                SpectrogramChannelMode::Combined,
                0,
                0.5,
                1_000.0,
                None,
                SpectrogramTimeAlign::Seconds,
            )
            .expect("a grid sample");
        assert!(db.is_finite() && !db.is_nan());

        let ultra_short = sine_samples(48_000, 1, 20.0 / 48_000.0, &[(1_000.0, 0.5)]);
        let data =
            compute_spectrogram_from_pcm(&ultra_short, 48_000, 1, 2048, WindowKind::Hann, 256);
        assert_eq!(data.columns(), 1, "an ultra-short stream yields one column");
        assert_eq!(data.stats().measured_cutoff_hz, None);
        assert_eq!(data.stats().clipped_samples, 0);
        let db = data
            .sample_db(
                SpectrogramChannelMode::Combined,
                0,
                0.0,
                1_000.0,
                None,
                SpectrogramTimeAlign::Seconds,
            )
            .expect("a padded column");
        assert!(db.is_finite() && !db.is_nan());
    }

    #[test]
    fn diff_clamps_subfloor_dither_and_fills_missing_nyquist_with_floor() {
        // A: 96 kHz, a 30 kHz tone over sub-floor noise. B: 44.1 kHz digital zero.
        let sample_rate_a = 96_000u32;
        let frames = 48_000usize;
        let mut a = Vec::with_capacity(frames);
        let mut seed = 0x1234_5678u32;
        for frame in 0..frames {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let dither = f32::from((seed >> 24) as u8) / 255.0 * 2.0e-6 - 1.0e-6;
            let t = frame as f64 / f64::from(sample_rate_a);
            let tone = (std::f64::consts::TAU * 30_000.0 * t).sin() as f32 * 0.5;
            a.push(dither + tone);
        }
        let track_a =
            compute_spectrogram_from_pcm(&a, sample_rate_a, 1, 2048, WindowKind::Hann, 256);
        let track_b = compute_spectrogram_from_pcm(
            &vec![0.0f32; frames / 2],
            44_100,
            1,
            2048,
            WindowKind::Hann,
            256,
        );

        let floor_db = -120.0f32;
        let clamp = |db: f32| db.clamp(floor_db, 0.0);
        let read = |data: &SpectrogramData, hz: f32| {
            data.sample_db(
                SpectrogramChannelMode::Combined,
                0,
                0.25,
                hz,
                None,
                SpectrogramTimeAlign::Seconds,
            )
        };

        // Sub-floor dither on A and digital zero on B both clamp to the same floor: delta 0.
        let a_quiet = read(&track_a, 1_000.0).expect("dither floor");
        let b_quiet = read(&track_b, 1_000.0).expect("digital zero");
        assert!(a_quiet < -120.0, "dither floor {a_quiet} dB");
        assert!(b_quiet <= DB_FLOOR, "digital zero {b_quiet} dB");
        assert!((clamp(a_quiet) - clamp(b_quiet)).abs() < f32::EPSILON);

        // B has no coverage at 30 kHz, so it counts as the floor and A shows a positive delta.
        let a_high = read(&track_a, 30_000.0).expect("30 kHz tone");
        assert!(a_high > -20.0, "30 kHz tone {a_high} dB");
        assert!(
            read(&track_b, 30_000.0).is_none(),
            "30 kHz is above B's Nyquist"
        );
        assert!(clamp(a_high) - clamp(floor_db) > 20.0);
    }

    #[test]
    fn native_wav_decodes_without_ffmpeg_and_preserves_sample_rate() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("native.wav");
        let samples = sine_samples(44_100, 1, 0.5, &[(1_000.0, 0.5)]);
        write_wav(&path, 44_100, 1, &samples);
        let request = SpectrogramRequest {
            file_path: path,
            ffmpeg_path: None,
            source_sample_rate: None,
            source_channels: None,
            start_ms: None,
            duration_ms: None,
            expected_duration_ms: Some(500.0),
            fft_size: 2048,
            window: WindowKind::Hann,
            max_columns: 256,
        };
        let cancel = DecodeCancelToken::new();
        let data = compute_spectrogram(&request, &cancel, |_| {}).expect("native decode");
        assert_eq!(data.stats().sample_rate, 44_100);
        assert_eq!(data.stats().channels, 1);
        assert!(data.columns() > 0);
    }

    #[test]
    fn cancel_token_aborts_decode_cleanly() {
        let cancel = DecodeCancelToken::new();
        cancel.cancel();
        let request = SpectrogramRequest {
            file_path: PathBuf::from("unused.wav"),
            ffmpeg_path: None,
            source_sample_rate: None,
            source_channels: None,
            start_ms: None,
            duration_ms: None,
            expected_duration_ms: None,
            fft_size: 2048,
            window: WindowKind::Hann,
            max_columns: 256,
        };
        let error = compute_spectrogram(&request, &cancel, |_| {}).expect_err("cancelled");
        assert_eq!(error.code(), AudioDecodeErrorCode::Cancelled);
    }

    #[test]
    fn freq_scale_round_trips_linear_log_and_mel() {
        let max_hz = 24_000.0f32;
        for scale in [
            SpectrogramFreqScale::Linear,
            SpectrogramFreqScale::Log,
            SpectrogramFreqScale::Mel,
        ] {
            for step in 0..=20 {
                let y = step as f32 / 20.0;
                let hz = SpectrogramData::y_frac_to_hz(y, max_hz, scale);
                let back = SpectrogramData::hz_to_y_frac(hz, max_hz, scale);
                assert!(
                    (back - y).abs() < 1.0e-4,
                    "{scale:?} y={y} -> {hz} Hz -> {back}"
                );
            }
            assert!((SpectrogramData::y_frac_to_hz(1.0, max_hz, scale) - max_hz).abs() < 0.5);
        }
        assert_eq!(
            SpectrogramData::y_frac_to_hz(0.0, max_hz, SpectrogramFreqScale::Log),
            20.0
        );
        assert_eq!(
            SpectrogramData::y_frac_to_hz(0.0, max_hz, SpectrogramFreqScale::Linear),
            0.0
        );
        assert_eq!(
            SpectrogramData::y_frac_to_hz(0.0, max_hz, SpectrogramFreqScale::Mel),
            0.0
        );
    }

    #[test]
    fn fft_size_sanitizer_snaps_to_the_supported_set() {
        assert_eq!(sanitize_spectrogram_fft_size(0), 2048);
        assert_eq!(sanitize_spectrogram_fft_size(1024), 1024);
        assert_eq!(sanitize_spectrogram_fft_size(1500), 1024);
        assert_eq!(sanitize_spectrogram_fft_size(5000), 4096);
        assert_eq!(sanitize_spectrogram_fft_size(9000), 8192);
    }
}
