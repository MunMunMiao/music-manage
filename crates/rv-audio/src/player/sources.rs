//! Block sources read by the feeder: native decoders, conversion to the output format, and the
//! adapters between `rodio`'s per-sample iterators and block reads.

use std::fs::File;
use std::io::BufReader;
use std::path::Path;
use std::time::Duration;

use rodio::Source;
use rodio::conversions::{ChannelCountConverter, SampleRateConverter};

use super::AudioTrackSource;
use crate::dsp::db_to_linear_f32;

/// 64 KiB read buffer for native Symphonia/rodio decoding (8× fewer `read()` syscalls than 8 KiB).
const NATIVE_DECODER_BUF_BYTES: usize = 64 * 1024;

/// Channels the zero-allocation linear resampler handles inline.
const INLINE_QUEUED_CHANNELS: usize = 8;

/// Block-capable audio source: decoders, the FFmpeg stream and format converters, all read on a
/// feeder thread in blocks instead of one dynamically dispatched sample at a time.
pub(super) trait BlockSource: Source + Send {
    fn read_block(&mut self, dst: &mut [f32]) -> usize;
}

impl Source for Box<dyn BlockSource> {
    #[inline]
    fn current_span_len(&self) -> Option<usize> {
        (**self).current_span_len()
    }

    #[inline]
    fn channels(&self) -> rodio::ChannelCount {
        (**self).channels()
    }

    #[inline]
    fn sample_rate(&self) -> rodio::SampleRate {
        (**self).sample_rate()
    }

    #[inline]
    fn total_duration(&self) -> Option<Duration> {
        (**self).total_duration()
    }

    #[inline]
    fn try_seek(&mut self, pos: Duration) -> Result<(), rodio::source::SeekError> {
        (**self).try_seek(pos)
    }
}

#[cfg(test)]
pub(super) struct IterBlockAdapter(pub(super) Box<dyn Source + Send>);

#[cfg(test)]
impl Iterator for IterBlockAdapter {
    type Item = f32;

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        self.0.next()
    }
}

#[cfg(test)]
impl Source for IterBlockAdapter {
    fn current_span_len(&self) -> Option<usize> {
        self.0.current_span_len()
    }

    fn channels(&self) -> rodio::ChannelCount {
        self.0.channels()
    }

    fn sample_rate(&self) -> rodio::SampleRate {
        self.0.sample_rate()
    }

    fn total_duration(&self) -> Option<Duration> {
        self.0.total_duration()
    }

    fn try_seek(&mut self, pos: Duration) -> Result<(), rodio::source::SeekError> {
        self.0.try_seek(pos)
    }
}

#[cfg(test)]
impl BlockSource for IterBlockAdapter {
    fn read_block(&mut self, dst: &mut [f32]) -> usize {
        let ch = usize::from(self.0.channels().get().max(1));
        fill_interleaved_from_iter(&mut self.0, dst, ch).0
    }
}

fn fill_interleaved_from_iter(
    iter: &mut impl Iterator<Item = f32>,
    dst: &mut [f32],
    channels: usize,
) -> (usize, bool) {
    let aligned_cap = (dst.len() / channels) * channels;
    let mut count = 0_usize;
    let mut eof = false;
    if channels == 2 {
        while count + 1 < aligned_cap {
            let Some(left) = iter.next() else {
                eof = true;
                break;
            };
            let Some(right) = iter.next() else {
                eof = true;
                break;
            };
            dst[count] = left;
            dst[count + 1] = right;
            count += 2;
        }
    } else {
        while count + channels <= aligned_cap {
            let mut got_all = true;
            for slot in &mut dst[count..count + channels] {
                let Some(sample) = iter.next() else {
                    got_all = false;
                    break;
                };
                *slot = sample;
            }
            if !got_all {
                eof = true;
                break;
            }
            count += channels;
        }
    }
    (count, eof)
}

pub(super) trait BlockSampleInput: Source {
    fn fill_block(&mut self, dst: &mut [f32]) -> (usize, bool);
}

impl<R: std::io::Read + std::io::Seek> BlockSampleInput for rodio::Decoder<R> {
    fn fill_block(&mut self, dst: &mut [f32]) -> (usize, bool) {
        let ch = usize::from(self.channels().get().max(1));
        fill_interleaved_from_iter(self, dst, ch)
    }
}

impl BlockSampleInput for rodio::buffer::SamplesBuffer {
    fn fill_block(&mut self, dst: &mut [f32]) -> (usize, bool) {
        let ch = usize::from(self.channels().get().max(1));
        fill_interleaved_from_iter(self, dst, ch)
    }
}

/// A [`BlockSampleInput`] read as a [`BlockSource`].
pub(super) struct Blocks<S>(pub(super) S);

impl<S: BlockSampleInput> Iterator for Blocks<S> {
    type Item = f32;

    #[inline]
    fn next(&mut self) -> Option<f32> {
        self.0.next()
    }
}

impl<S: BlockSampleInput> Source for Blocks<S> {
    fn current_span_len(&self) -> Option<usize> {
        None
    }

    fn channels(&self) -> rodio::ChannelCount {
        self.0.channels()
    }

    fn sample_rate(&self) -> rodio::SampleRate {
        self.0.sample_rate()
    }

    fn total_duration(&self) -> Option<Duration> {
        self.0.total_duration()
    }
}

impl<S: BlockSampleInput + Send> BlockSource for Blocks<S> {
    fn read_block(&mut self, dst: &mut [f32]) -> usize {
        self.0.fill_block(dst).0
    }
}

fn gcd_u64(mut a: u64, mut b: u64) -> u64 {
    while b != 0 {
        let r = a % b;
        a = b;
        b = r;
    }
    a.max(1)
}

const RESAMPLE_IN_BLOCK_FRAMES: usize = 64;
const INLINE_RESAMPLE_IN_SAMPLES: usize = RESAMPLE_IN_BLOCK_FRAMES * INLINE_QUEUED_CHANNELS;

/// Zero-allocation inline linear resampler for device sample-rate matching when channel count
/// stays unchanged (`<= INLINE_QUEUED_CHANNELS`).
pub(super) struct LinearResampleSource {
    input: Box<dyn BlockSource>,
    channels: usize,
    channels_typed: rodio::ChannelCount,
    sample_rate: rodio::SampleRate,
    duration: Option<Duration>,
    from: u64,
    to: u64,
    inv_to: f32,
    frames: [[f32; INLINE_QUEUED_CHANNELS]; 2],
    cur_slot: usize,
    out_frame: [f32; INLINE_QUEUED_CHANNELS],
    in_buf: [f32; INLINE_RESAMPLE_IN_SAMPLES],
    in_pos: usize,
    in_filled: usize,
    in_eof: bool,
    has_cur: bool,
    has_next: bool,
    pending_init: bool,
    phase_rem: u64,
    out_idx: usize,
    out_len: usize,
}

impl LinearResampleSource {
    pub(super) fn new(input: Box<dyn BlockSource>, target_sample_rate: rodio::SampleRate) -> Self {
        let channels_typed = input.channels();
        let channels = usize::from(channels_typed.get());
        let from_hz = u64::from(input.sample_rate().get().max(1));
        let to_hz = u64::from(target_sample_rate.get().max(1));
        let g = gcd_u64(from_hz, to_hz);
        let from = from_hz / g;
        let to = to_hz / g;
        let duration = input.total_duration();
        Self {
            input,
            channels,
            channels_typed,
            sample_rate: target_sample_rate,
            duration,
            from,
            to,
            inv_to: 1.0 / to as f32,
            frames: [[0.0; INLINE_QUEUED_CHANNELS]; 2],
            cur_slot: 0,
            out_frame: [0.0; INLINE_QUEUED_CHANNELS],
            in_buf: [0.0; INLINE_RESAMPLE_IN_SAMPLES],
            in_pos: 0,
            in_filled: 0,
            in_eof: false,
            has_cur: false,
            has_next: false,
            pending_init: true,
            phase_rem: 0,
            out_idx: 0,
            out_len: 0,
        }
    }

    #[inline]
    fn read_next_input_frame(&mut self, slot: usize) -> bool {
        let ch = self.channels;
        if self.in_pos + ch > self.in_filled {
            if self.in_eof {
                return false;
            }
            let max_samples = RESAMPLE_IN_BLOCK_FRAMES * ch;
            let read = self.input.read_block(&mut self.in_buf[..max_samples]);
            let aligned = (read / ch) * ch;
            self.in_pos = 0;
            self.in_filled = aligned;
            if aligned == 0 {
                self.in_eof = true;
                return false;
            }
        }
        if ch == 2 {
            self.frames[slot][0] = self.in_buf[self.in_pos];
            self.frames[slot][1] = self.in_buf[self.in_pos + 1];
        } else {
            self.frames[slot][..ch].copy_from_slice(&self.in_buf[self.in_pos..self.in_pos + ch]);
        }
        self.in_pos += ch;
        true
    }

    #[inline]
    fn advance_input_frame(&mut self) {
        let prev_cur = self.cur_slot;
        self.cur_slot ^= 1;
        self.has_cur = self.has_next;
        if self.has_cur {
            self.has_next = self.read_next_input_frame(prev_cur);
        }
    }

    #[inline]
    fn ensure_init(&mut self) {
        if self.pending_init {
            self.pending_init = false;
            self.cur_slot = 0;
            self.has_cur = self.read_next_input_frame(0);
            if self.has_cur {
                self.has_next = self.read_next_input_frame(1);
            }
        }
    }

    #[inline(always)]
    fn write_next_frame(&mut self, dst: &mut [f32]) -> bool {
        if !self.has_cur {
            return false;
        }
        let ch = self.channels;
        if self.has_next {
            let t = self.phase_rem as f32 * self.inv_to;
            let cur = &self.frames[self.cur_slot];
            let nxt = &self.frames[self.cur_slot ^ 1];
            if ch == 2 {
                dst[0] = cur[0] + (nxt[0] - cur[0]) * t;
                dst[1] = cur[1] + (nxt[1] - cur[1]) * t;
            } else {
                for c in 0..ch {
                    dst[c] = cur[c] + (nxt[c] - cur[c]) * t;
                }
            }
            self.phase_rem += self.from;
            while self.phase_rem >= self.to && self.has_cur {
                self.phase_rem -= self.to;
                self.advance_input_frame();
            }
        } else {
            dst[..ch].copy_from_slice(&self.frames[self.cur_slot][..ch]);
            self.has_cur = false;
        }
        true
    }
    #[inline(always)]
    fn fill_out_frame(&mut self) -> bool {
        let ch = self.channels;
        let mut tmp = [0.0f32; INLINE_QUEUED_CHANNELS];
        if !self.write_next_frame(&mut tmp[..ch]) {
            return false;
        }
        self.out_frame[..ch].copy_from_slice(&tmp[..ch]);
        true
    }
}

impl Iterator for LinearResampleSource {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        if self.out_idx < self.out_len {
            let sample = self.out_frame[self.out_idx];
            self.out_idx += 1;
            return Some(sample);
        }
        self.ensure_init();
        if !self.fill_out_frame() {
            return None;
        }
        self.out_len = self.channels;
        self.out_idx = 1;
        Some(self.out_frame[0])
    }
}

impl Source for LinearResampleSource {
    fn current_span_len(&self) -> Option<usize> {
        None
    }

    fn channels(&self) -> rodio::ChannelCount {
        self.channels_typed
    }

    fn sample_rate(&self) -> rodio::SampleRate {
        self.sample_rate
    }

    fn total_duration(&self) -> Option<Duration> {
        self.duration
    }
}

impl BlockSource for LinearResampleSource {
    fn read_block(&mut self, dst: &mut [f32]) -> usize {
        let ch = self.channels;
        let mut written = 0_usize;
        if self.out_idx < self.out_len {
            let take = (dst.len() - written).min(self.out_len - self.out_idx);
            dst[..take].copy_from_slice(&self.out_frame[self.out_idx..self.out_idx + take]);
            self.out_idx += take;
            written += take;
            if written == dst.len() {
                return written;
            }
        }
        self.ensure_init();
        let aligned_end = written + ((dst.len() - written) / ch) * ch;
        while written < aligned_end {
            if !self.write_next_frame(&mut dst[written..written + ch]) {
                break;
            }
            written += ch;
        }
        if written == aligned_end && dst.len() > written && self.has_cur && self.fill_out_frame() {
            let tail = dst.len() - written;
            dst[written..written + tail].copy_from_slice(&self.out_frame[..tail]);
            self.out_idx = tail;
            self.out_len = ch;
            written += tail;
        }
        written
    }
}

type DeviceSamples = ChannelCountConverter<SampleRateConverter<Box<dyn BlockSource>>>;

pub(super) struct DeviceSource {
    pending: Option<Box<dyn BlockSource>>,
    converted: Option<DeviceSamples>,
    channels: rodio::ChannelCount,
    sample_rate: rodio::SampleRate,
    duration: Option<Duration>,
}

impl DeviceSource {
    pub(super) fn for_output(
        source: Box<dyn BlockSource>,
        format: Option<(rodio::ChannelCount, rodio::SampleRate)>,
    ) -> Box<dyn BlockSource> {
        if let Some((channels, sample_rate)) = format
            && (source.channels(), source.sample_rate()) != (channels, sample_rate)
        {
            if source.channels() == channels
                && usize::from(channels.get()) <= INLINE_QUEUED_CHANNELS
            {
                return Box::new(LinearResampleSource::new(source, sample_rate));
            }
            return Box::new(Self {
                duration: source.total_duration(),
                pending: Some(source),
                converted: None,
                channels,
                sample_rate,
            });
        }
        source
    }
}

impl Iterator for DeviceSource {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        // Resampler initialization pulls PCM, so it happens on the first read (the feeder).
        if let Some(source) = self.pending.take() {
            let channels = source.channels();
            let sample_rate = source.sample_rate();
            self.converted = Some(ChannelCountConverter::new(
                SampleRateConverter::new(source, sample_rate, self.sample_rate, channels),
                channels,
                self.channels,
            ));
        }
        self.converted.as_mut()?.next()
    }
}

impl Source for DeviceSource {
    fn current_span_len(&self) -> Option<usize> {
        None
    }

    fn channels(&self) -> rodio::ChannelCount {
        self.channels
    }

    fn sample_rate(&self) -> rodio::SampleRate {
        self.sample_rate
    }

    fn total_duration(&self) -> Option<Duration> {
        self.duration
    }
}

impl BlockSource for DeviceSource {
    fn read_block(&mut self, dst: &mut [f32]) -> usize {
        if let Some(source) = self.pending.take() {
            let channels = source.channels();
            let sample_rate = source.sample_rate();
            self.converted = Some(ChannelCountConverter::new(
                SampleRateConverter::new(source, sample_rate, self.sample_rate, channels),
                channels,
                self.channels,
            ));
        }
        let Some(converted) = self.converted.as_mut() else {
            return 0;
        };
        let ch = usize::from(self.channels.get().max(1));
        fill_interleaved_from_iter(converted, dst, ch).0
    }
}

fn native_format_hint<'a>(container: &'a str, path: &'a Path) -> Option<&'a str> {
    let trimmed = container.trim();
    if !trimmed.is_empty() {
        return Some(trimmed);
    }
    path.extension().and_then(|ext| ext.to_str())
}

/// Opens a native track with Symphonia (through `rodio`) at `seek_seconds`: decoded PCM in the
/// file's own format, before ReplayGain, EQ or conversion.
pub(super) fn open_native(
    source: &AudioTrackSource,
    seek_seconds: f64,
) -> Result<Box<dyn BlockSource>, String> {
    let file = File::open(&source.file_path).map_err(|err| err.to_string())?;
    let byte_len = file.metadata().map_err(|err| err.to_string())?.len();
    let mut builder = rodio::Decoder::builder()
        .with_data(BufReader::with_capacity(NATIVE_DECODER_BUF_BYTES, file))
        .with_byte_len(byte_len)
        .with_seekable(true);
    if let Some(hint) = native_format_hint(&source.container, &source.file_path) {
        builder = builder.with_hint(hint);
    }
    let mut decoder = match builder.build() {
        Ok(dec) => dec,
        Err(first_err) => {
            // Retry without container hint in case extension/container tag was mislabeled.
            let file = File::open(&source.file_path).map_err(|err| err.to_string())?;
            rodio::Decoder::builder()
                .with_data(BufReader::with_capacity(NATIVE_DECODER_BUF_BYTES, file))
                .with_byte_len(byte_len)
                .with_seekable(true)
                .build()
                .map_err(|_| first_err.to_string())?
        }
    };
    if seek_seconds > 0.0 {
        decoder
            .try_seek(Duration::from_secs_f64(seek_seconds))
            .map_err(|error| format!("seek to {seek_seconds:.3}s failed: {error}"))?;
    }
    Ok(Box::new(Blocks(decoder)))
}

/// Linear ReplayGain preamp of a native track (FFmpeg applies it itself for streams).
pub(super) fn native_preamp(source: &AudioTrackSource) -> Option<f32> {
    source
        .replay_gain_db
        .filter(|db| db.is_finite())
        .map(db_to_linear_f32)
}
