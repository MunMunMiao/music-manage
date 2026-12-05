//! The feeder-side sources (resampling, the FFmpeg chunk stream) and the DSP stage, each pulled
//! directly.

use std::sync::atomic::AtomicBool;

use super::super::sources::{DeviceSource, IterBlockAdapter, LinearResampleSource};
use super::super::stream::PcmStreamSource;
use super::*;
use crate::decoder::DecodeCancelToken;

#[test]
fn native_replay_gain_scales_before_rms() {
    let dir = tempfile::tempdir().unwrap();
    let wav = dir.path().join("constant.wav");
    write_wav(&wav, 8_000, 1, &vec![8_000_i16; 256]);
    let mut plain = source_for(&wav, 1, 256.0 / 8_000.0);
    plain.replay_gain_db = None;
    let mut gained = plain.clone();
    gained.replay_gain_db = Some(-6.0);
    let mut non_finite = plain.clone();
    non_finite.replay_gain_db = Some(f64::NAN);

    let plain_samples = pull_native(&plain);
    let gained_samples = pull_native(&gained);
    let non_finite_samples = pull_native(&non_finite);
    assert_eq!(plain_samples.len(), gained_samples.len());
    assert!(!plain_samples.is_empty());
    assert_eq!(plain_samples, non_finite_samples);

    let expected = 10f32.powf(-6.0 / 20.0);
    let mut compared = 0usize;
    for (raw, scaled) in plain_samples.iter().zip(gained_samples.iter()) {
        if raw.abs() < 1.0e-4 {
            continue;
        }
        let ratio = scaled / raw;
        assert!(
            (ratio - expected).abs() < 1.0e-3,
            "sample ratio {ratio} wanted {expected} (raw {raw}, scaled {scaled})"
        );
        compared += 1;
    }
    assert!(compared >= 64, "only compared {compared} samples");

    let plain_rms = rms_of(&plain_samples);
    let gained_rms = rms_of(&gained_samples);
    assert!(plain_rms > 0.0);
    assert!((gained_rms / plain_rms - expected).abs() < 1.0e-3);
}

fn pull_native(source: &AudioTrackSource) -> Vec<f32> {
    let rms = Arc::new(AtomicU64::new(0.0_f64.to_bits()));
    let decoded = build_native_source(source, 0.0, &[], rms, false).expect("native decode");
    let mut samples = Vec::new();
    for sample in decoded {
        samples.push(sample);
        if samples.len() > 10_000 {
            break;
        }
    }
    samples
}

#[test]
fn replay_gain_peak_limit_applies_after_native_dsp() {
    let dir = tempfile::tempdir().unwrap();
    let wav = dir.path().join("loud.wav");
    write_wav(&wav, 8_000, 2, &[16_000, -12_000, 16_000, -12_000]);
    let mut source = source_for(&wav, 1, 0.002);
    source.replay_gain_db = Some(20.0);
    let rms = Arc::new(AtomicU64::new(0.0_f64.to_bits()));
    let limited = build_native_source(&source, 0.0, &[], rms, true)
        .unwrap()
        .collect::<Vec<_>>();
    assert_eq!(limited, vec![1.0, -1.0, 1.0, -1.0]);
    assert!(pull_native(&source)[0] > 1.0);
}

fn rms_of(samples: &[f32]) -> f32 {
    let energy: f32 = samples.iter().map(|sample| sample * sample).sum();
    (energy / samples.len() as f32).sqrt()
}

#[test]
fn linear_resample_source_interpolates_stereo_without_dropping_tail() {
    let dir = tempfile::tempdir().unwrap();
    let wav = dir.path().join("short_44k1.wav");
    let frames = 441_usize;
    let mut samples = Vec::with_capacity(frames * 2);
    for i in 0..frames {
        let v = ((i as f64 / frames as f64) * 16_000.0).round() as i16;
        samples.push(v);
        samples.push(-v);
    }
    write_wav(&wav, 44_100, 2, &samples);
    let raw = build_native_source(
        &source_for(&wav, 1, 0.01),
        0.0,
        &[],
        Arc::new(AtomicU64::new(0)),
        false,
    )
    .unwrap();
    let resampled = DeviceSource::for_output(
        Box::new(raw),
        Some((
            rodio::ChannelCount::new(2).unwrap(),
            rodio::SampleRate::new(48_000).unwrap(),
        )),
    );
    let out: Vec<f32> = resampled.collect();
    assert_eq!(out.len() % 2, 0);
    // 441 frames @ 44.1kHz -> ~480 stereo frames (960 samples) @ 48kHz
    assert!(
        (950..=964).contains(&out.len()),
        "got {} samples",
        out.len()
    );
    for pair in out.as_chunks::<2>().0 {
        assert!((pair[0] + pair[1]).abs() < 1.0e-5, "stereo L=-R violated");
    }
    assert!(out[out.len() - 2] > 0.3, "tail frame truncated early");
}

#[test]
fn native_dsp_source_inline_block_avoids_heap_and_reads_blocks() {
    let bands = vec![
        EqBand {
            freq_hz: 250.0,
            gain_db: 6.0,
            q: Some(1.414),
        },
        EqBand {
            freq_hz: 4_000.0,
            gain_db: -4.5,
            q: Some(1.2),
        },
    ];
    for channels in [2u16, 6u16] {
        let ch_usize = usize::from(channels);
        let total_frames = 1_500usize;
        let mut pcm = Vec::with_capacity(total_frames * ch_usize);
        for frame in 0..total_frames {
            for c in 0..ch_usize {
                let phase = (frame as f64 / 48_000.0) * (220.0 * (c + 1) as f64);
                pcm.push((phase * std::f64::consts::TAU).sin() as f32 * 0.65);
            }
        }
        let src_iter = rodio::buffer::SamplesBuffer::new(
            rodio::ChannelCount::new(channels).unwrap(),
            rodio::SampleRate::new(48_000).unwrap(),
            pcm.clone(),
        );
        let src_blk = rodio::buffer::SamplesBuffer::new(
            rodio::ChannelCount::new(channels).unwrap(),
            rodio::SampleRate::new(48_000).unwrap(),
            pcm,
        );
        let rms_iter = Arc::new(AtomicU64::new(0));
        let rms_blk = Arc::new(AtomicU64::new(0));
        let eq_iter = BiquadEqBank::new(48_000.0, ch_usize, &bands).unwrap();
        let eq_blk = BiquadEqBank::new(48_000.0, ch_usize, &bands).unwrap();

        let mut dsp_iter = NativeDspSource::new(
            src_iter,
            eq_iter,
            Some(1.15),
            true,
            Arc::clone(&rms_iter),
            None,
            channels,
            48_000,
        );
        let mut dsp_blk = NativeDspSource::new(
            src_blk,
            eq_blk,
            Some(1.15),
            true,
            Arc::clone(&rms_blk),
            None,
            channels,
            48_000,
        );
        assert_eq!(
            dsp_blk.stage.block_overflow.capacity(),
            0,
            "channels <= 8 must not heap-allocate block buffer"
        );

        let expected: Vec<f32> = dsp_iter.by_ref().collect();
        let mut actual = Vec::new();
        let mut buf = vec![0.0f32; 128 * ch_usize];
        loop {
            let n = dsp_blk.read_block(&mut buf);
            if n == 0 {
                break;
            }
            assert_eq!(n % ch_usize, 0);
            actual.extend_from_slice(&buf[..n]);
        }
        assert_eq!(actual, expected, "block read diverged for {channels}ch");
        assert_eq!(
            rms_blk.load(Ordering::Relaxed),
            rms_iter.load(Ordering::Relaxed),
            "RMS diverged for {channels}ch"
        );
    }
}

#[test]
fn pcm_stream_source_block_read_matches_sample_iter_and_honors_cancel() {
    let (tx, rx) = mpsc::sync_channel::<Arc<[f32]>>(8);
    let cancel = DecodeCancelToken::new();
    let release = Arc::new(AtomicBool::new(false));
    let chunk1: Arc<[f32]> = Arc::from((0..200).map(|i| i as f32 * 0.001).collect::<Vec<_>>());
    let chunk2: Arc<[f32]> = Arc::from((200..450).map(|i| i as f32 * 0.001).collect::<Vec<_>>());
    tx.send(Arc::clone(&chunk1)).unwrap();
    tx.send(Arc::clone(&chunk2)).unwrap();
    drop(tx);

    let mut stream = PcmStreamSource {
        rx,
        buf: Arc::default(),
        index: 0,
        cancel_countdown: 0,
        channels: 2,
        sample_rate: 48_000,
        duration: None,
        cancel: cancel.clone(),
        release,
    };

    let mut out = Vec::new();
    let mut scratch = [0.0f32; 128];
    loop {
        let n = stream.read_block(&mut scratch);
        if n == 0 {
            break;
        }
        out.extend_from_slice(&scratch[..n]);
    }
    let mut expected = Vec::new();
    expected.extend_from_slice(&chunk1);
    expected.extend_from_slice(&chunk2);
    assert_eq!(out, expected);

    // Cancelled stream must terminate immediately with 0 samples.
    let (tx2, rx2) = mpsc::sync_channel::<Arc<[f32]>>(4);
    tx2.send(chunk1).unwrap();
    let cancel2 = DecodeCancelToken::new();
    cancel2.cancel();
    let mut cancelled_stream = PcmStreamSource {
        rx: rx2,
        buf: Arc::default(),
        index: 0,
        cancel_countdown: 0,
        channels: 2,
        sample_rate: 48_000,
        duration: None,
        cancel: cancel2,
        release: Arc::new(AtomicBool::new(false)),
    };
    assert_eq!(cancelled_stream.read_block(&mut scratch), 0);
}

#[test]
fn linear_resample_source_block_matches_iter_for_up_and_down_sampling() {
    for (from_hz, to_hz, ch) in [
        (44_100u32, 48_000u32, 2u16),
        (44_100, 96_000, 2),
        (96_000, 48_000, 2),
        (192_000, 44_100, 1),
    ] {
        let frames = 600usize;
        let mut input = Vec::with_capacity(frames * usize::from(ch));
        for i in 0..frames {
            let v = ((i as f64 / frames as f64) * 0.8 - 0.4) as f32;
            input.push(v);
            if ch == 2 {
                input.push(-v * 0.5);
            }
        }
        let make = || {
            let buf = rodio::buffer::SamplesBuffer::new(
                rodio::ChannelCount::new(ch).unwrap(),
                rodio::SampleRate::new(from_hz).unwrap(),
                input.clone(),
            );
            LinearResampleSource::new(
                Box::new(IterBlockAdapter(Box::new(buf))),
                rodio::SampleRate::new(to_hz).unwrap(),
            )
        };
        let iter_out: Vec<f32> = make().collect();
        let mut blk = make();
        let mut blk_out = Vec::new();
        let mut scratch = vec![0.0f32; 64 * usize::from(ch)];
        loop {
            let n = blk.read_block(&mut scratch);
            if n == 0 {
                break;
            }
            assert_eq!(n % usize::from(ch), 0);
            blk_out.extend_from_slice(&scratch[..n]);
        }
        assert_eq!(
            blk_out.len(),
            iter_out.len(),
            "len mismatch for {from_hz}->{to_hz} ({ch}ch)"
        );
        for (idx, (a, b)) in blk_out.iter().zip(iter_out.iter()).enumerate() {
            assert!(
                (a - b).abs() < 1.0e-6,
                "sample {idx} mismatch for {from_hz}->{to_hz}: blk={a} vs iter={b}"
            );
        }
    }
}
