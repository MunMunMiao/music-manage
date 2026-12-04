//! A decoder followed by the callback's DSP stage, pulled on one thread: the reference that
//! voice output is compared with in tests, and the DSP throughput benchmark.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use rodio::Source;

use super::render::DspStage;
use super::sources::{BlockSampleInput, BlockSource};
use super::telemetry::GLOBAL_NATIVE_FRAMES_PROCESSED;
use crate::dsp::{BiquadEqBank, EqBand};

/// `inner` through a [`DspStage`], read sample by sample or in blocks.
pub(super) struct NativeDspSource<S> {
    inner: S,
    pub(super) stage: DspStage,
    frames_counter: Option<Arc<AtomicU64>>,
    eof: bool,
    channels: u16,
    sample_rate: u32,
}

impl<S> NativeDspSource<S> {
    pub(super) fn new(
        inner: S,
        eq: BiquadEqBank,
        preamp: Option<f32>,
        limit_peaks: bool,
        rms: Arc<AtomicU64>,
        frames_counter: Option<Arc<AtomicU64>>,
        channels: u16,
        sample_rate: u32,
    ) -> Self {
        Self {
            inner,
            stage: DspStage::new(eq, preamp, limit_peaks, rms, usize::from(channels)),
            frames_counter,
            eof: false,
            channels,
            sample_rate,
        }
    }

    fn refill(&mut self) -> bool
    where
        S: BlockSampleInput,
    {
        if self.eof {
            return false;
        }
        let channels = self.stage.channels();
        let (count, hit_eof) = self.inner.fill_block(self.stage.input());
        self.eof = hit_eof;
        let aligned = (count / channels) * channels;
        if aligned == 0 {
            return false;
        }
        self.stage.commit(aligned);
        if let Some(counter) = &self.frames_counter {
            let frames = (aligned / channels) as u64;
            counter.fetch_add(frames, Ordering::Relaxed);
            GLOBAL_NATIVE_FRAMES_PROCESSED.fetch_add(frames, Ordering::Relaxed);
        }
        true
    }
}

impl<S: BlockSampleInput> Iterator for NativeDspSource<S> {
    type Item = f32;

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        if self.stage.is_drained() && !self.refill() {
            return None;
        }
        let sample = self.stage.pending()[0];
        self.stage.consume(1);
        Some(sample)
    }
}

impl<S: BlockSampleInput> Source for NativeDspSource<S> {
    fn current_span_len(&self) -> Option<usize> {
        None
    }

    fn channels(&self) -> rodio::ChannelCount {
        rodio::ChannelCount::new(self.channels.max(1)).expect("channel count")
    }

    fn sample_rate(&self) -> rodio::SampleRate {
        rodio::SampleRate::new(self.sample_rate.max(1)).expect("sample rate")
    }

    fn total_duration(&self) -> Option<Duration> {
        self.inner.total_duration()
    }
}

impl<S: BlockSampleInput + Send> BlockSource for NativeDspSource<S> {
    fn read_block(&mut self, dst: &mut [f32]) -> usize {
        let channels = self.stage.channels();
        let capacity = (dst.len() / channels) * channels;
        let mut written = 0_usize;
        while written < capacity {
            if self.stage.is_drained() && !self.refill() {
                break;
            }
            let pending = self.stage.pending();
            let take = (capacity - written).min(pending.len());
            dst[written..written + take].copy_from_slice(&pending[..take]);
            self.stage.consume(take);
            written += take;
        }
        written
    }
}

/// Benchmarks `NativeDspSource` end-to-end sample throughput (`MSPS`) across:
/// `(legacy_per_frame_msps, native_iter_next_msps, native_block_eq_msps, native_block_bypass_msps)`.
#[doc(hidden)]
pub fn bench_native_dsp_source_msps(frames: usize, bands: &[EqBand]) -> (f64, f64, f64, f64) {
    let frames = frames.max(512);
    let total_samples = frames * 2;
    let mut pcm = Vec::with_capacity(total_samples);
    for frame in 0..frames {
        let x = frame as f32 * 0.017;
        pcm.push((x.sin() * 0.5).clamp(-1.0, 1.0));
        pcm.push(((x * 1.7).cos() * 0.5).clamp(-1.0, 1.0));
    }
    let scale = 0.891_250_9_f32;
    let preamp = Some(scale);
    let sample_rate = 48_000_u32;
    let channels = 2_u16;

    // 1. Legacy per-frame reference path (sample-by-sample inner.next + process_in_place(&mut [l, r])).
    let legacy_buf = rodio::buffer::SamplesBuffer::new(
        rodio::ChannelCount::new(channels).expect("ch"),
        rodio::SampleRate::new(sample_rate).expect("sr"),
        pcm.clone(),
    );
    let mut legacy_eq =
        BiquadEqBank::new(f64::from(sample_rate), usize::from(channels), bands).expect("eq");
    let legacy_rms = Arc::new(AtomicU64::new(0));
    let legacy_frames = Arc::new(AtomicU64::new(0));
    let mut legacy_iter = legacy_buf;
    let t0 = Instant::now();
    let mut sum_sq = 0.0_f64;
    let mut acc = 0.0_f64;
    let mut frame_in_blk = 0_usize;
    while let (Some(l), Some(r)) = (legacy_iter.next(), legacy_iter.next()) {
        let mut pair = [l * scale, r * scale];
        legacy_eq.process_in_place(&mut pair);
        let ol = pair[0].clamp(-1.0, 1.0);
        let or = pair[1].clamp(-1.0, 1.0);
        acc += f64::from(ol) * f64::from(ol) + f64::from(or) * f64::from(or);
        frame_in_blk += 1;
        legacy_frames.fetch_add(1, Ordering::Relaxed);
        if frame_in_blk == 512 {
            let rms = (acc / 1024.0).sqrt();
            legacy_rms.store(rms.to_bits(), Ordering::Relaxed);
            acc = 0.0;
            frame_in_blk = 0;
        }
        sum_sq += f64::from(ol) + f64::from(or);
    }
    let legacy_msps = (total_samples as f64 / t0.elapsed().as_secs_f64().max(1e-9)) / 1e6;
    std::hint::black_box((sum_sq, legacy_rms.load(Ordering::Relaxed)));

    // 2. Vectorized NativeDspSource pulled via Iterator::next (inline block refill).
    let iter_buf = rodio::buffer::SamplesBuffer::new(
        rodio::ChannelCount::new(channels).expect("ch"),
        rodio::SampleRate::new(sample_rate).expect("sr"),
        pcm.clone(),
    );
    let mut dsp_iter = NativeDspSource::new(
        iter_buf,
        BiquadEqBank::new(f64::from(sample_rate), usize::from(channels), bands).expect("eq"),
        preamp,
        true,
        Arc::new(AtomicU64::new(0)),
        Some(Arc::new(AtomicU64::new(0))),
        channels,
        sample_rate,
    );
    let t1 = Instant::now();
    let mut iter_acc = 0.0_f64;
    for sample in &mut dsp_iter {
        iter_acc += f64::from(sample);
    }
    let iter_msps = (total_samples as f64 / t1.elapsed().as_secs_f64().max(1e-9)) / 1e6;
    std::hint::black_box(iter_acc);

    // 3. Vectorized NativeDspSource pulled via BlockSource::read_block (512-frame pipeline).
    let blk_buf = rodio::buffer::SamplesBuffer::new(
        rodio::ChannelCount::new(channels).expect("ch"),
        rodio::SampleRate::new(sample_rate).expect("sr"),
        pcm.clone(),
    );
    let mut dsp_blk = NativeDspSource::new(
        blk_buf,
        BiquadEqBank::new(f64::from(sample_rate), usize::from(channels), bands).expect("eq"),
        preamp,
        true,
        Arc::new(AtomicU64::new(0)),
        Some(Arc::new(AtomicU64::new(0))),
        channels,
        sample_rate,
    );
    let mut out = [0.0_f32; 1024];
    let t2 = Instant::now();
    let mut blk_acc = 0.0_f64;
    loop {
        let n = dsp_blk.read_block(&mut out);
        if n == 0 {
            break;
        }
        blk_acc += f64::from(out[0]) + f64::from(out[n - 1]);
    }
    let blk_eq_msps = (total_samples as f64 / t2.elapsed().as_secs_f64().max(1e-9)) / 1e6;
    std::hint::black_box(blk_acc);

    // 4. Vectorized NativeDspSource with bypassed EQ pulled via BlockSource::read_block.
    let byp_buf = rodio::buffer::SamplesBuffer::new(
        rodio::ChannelCount::new(channels).expect("ch"),
        rodio::SampleRate::new(sample_rate).expect("sr"),
        pcm,
    );
    let flat_bands: Vec<EqBand> = bands
        .iter()
        .map(|b| EqBand {
            freq_hz: b.freq_hz,
            gain_db: 0.0,
            q: b.q,
        })
        .collect();
    let mut dsp_byp = NativeDspSource::new(
        byp_buf,
        BiquadEqBank::new(f64::from(sample_rate), usize::from(channels), &flat_bands).expect("eq"),
        preamp,
        true,
        Arc::new(AtomicU64::new(0)),
        Some(Arc::new(AtomicU64::new(0))),
        channels,
        sample_rate,
    );
    let t3 = Instant::now();
    let mut byp_acc = 0.0_f64;
    loop {
        let n = dsp_byp.read_block(&mut out);
        if n == 0 {
            break;
        }
        byp_acc += f64::from(out[0]) + f64::from(out[n - 1]);
    }
    let blk_byp_msps = (total_samples as f64 / t3.elapsed().as_secs_f64().max(1e-9)) / 1e6;
    std::hint::black_box(byp_acc);

    (legacy_msps, iter_msps, blk_eq_msps, blk_byp_msps)
}
