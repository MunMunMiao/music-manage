use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use image::{ImageBuffer, ImageFormat, Rgb, Rgba};
use rv_db::{LibraryDatabase, NewTrack};
use tempfile::TempDir;

use crate::binaries::resolve_ffmpeg_binary;

pub(crate) struct Scratch {
    pub dir: TempDir,
}

impl Scratch {
    pub(crate) fn new() -> Self {
        Self {
            dir: TempDir::new().expect("temp dir"),
        }
    }

    pub(crate) fn path(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }
}

pub(crate) fn open_db() -> LibraryDatabase {
    LibraryDatabase::open_in_memory().expect("memory db")
}

pub(crate) fn ffmpeg() -> PathBuf {
    resolve_ffmpeg_binary().expect("ffmpeg on PATH or bundled")
}

pub(crate) fn ff(args: &[&str]) {
    let status = Command::new(ffmpeg())
        .args(args)
        .status()
        .expect("spawn ffmpeg");
    assert!(status.success(), "ffmpeg failed: {args:?}");
}

/// True when `ffmpeg -hide_banner -encoders` lists `name` as an audio encoder.
/// Missing or failing ffmpeg reports false so callers can skip optional codecs.
pub(crate) fn ffmpeg_supports_encoder(name: &str) -> bool {
    let Ok(output) = Command::new(ffmpeg())
        .args(["-hide_banner", "-encoders"])
        .output()
    else {
        return false;
    };
    if !output.status.success() {
        return false;
    }
    String::from_utf8_lossy(&output.stdout).lines().any(|line| {
        let mut fields = line.split_whitespace();
        let flags = fields.next().unwrap_or("");
        let encoder = fields.next().unwrap_or("");
        flags.starts_with('A') && encoder == name
    })
}

pub(crate) fn write_sine_wav(path: &Path, sample_rate: u32, duration_ms: u32) {
    let bits = 16_u16;
    let frames = u64::from(sample_rate) * u64::from(duration_ms) / 1000;
    let block = 4_usize;
    let mut data = vec![0_u8; frames as usize * block];
    for frame in 0..frames as usize {
        let sample =
            ((frame as f64 / f64::from(sample_rate)) * 440.0 * std::f64::consts::TAU).sin();
        let value = (sample * 12_000.0) as i16;
        let bytes = value.to_le_bytes();
        let offset = frame * block;
        data[offset..offset + 2].copy_from_slice(&bytes);
        data[offset + 2..offset + 4].copy_from_slice(&bytes);
    }
    let data_len = data.len() as u32;
    let mut body = Vec::new();
    body.extend_from_slice(b"RIFF");
    body.extend_from_slice(&(36 + data_len).to_le_bytes());
    body.extend_from_slice(b"WAVE");
    body.extend_from_slice(b"fmt ");
    body.extend_from_slice(&16_u32.to_le_bytes());
    body.extend_from_slice(&1_u16.to_le_bytes());
    body.extend_from_slice(&2_u16.to_le_bytes());
    body.extend_from_slice(&sample_rate.to_le_bytes());
    let byte_rate = sample_rate * 2 * u32::from(bits) / 8;
    body.extend_from_slice(&byte_rate.to_le_bytes());
    body.extend_from_slice(&(2_u16 * bits / 8).to_le_bytes());
    body.extend_from_slice(&bits.to_le_bytes());
    body.extend_from_slice(b"data");
    body.extend_from_slice(&data_len.to_le_bytes());
    body.extend_from_slice(&data);
    fs::write(path, body).expect("write wav");
}

fn write_interleaved_wav(
    path: &Path,
    audio_format: u16,
    bits: u16,
    sample_rate: u32,
    duration_ms: u32,
    mut encode_sample: impl FnMut(f64) -> Vec<u8>,
) {
    let channels = 2_u16;
    let frames = (u64::from(sample_rate) * u64::from(duration_ms) / 1000) as usize;
    let mut data = Vec::new();
    for frame in 0..frames {
        let sample =
            ((frame as f64 / f64::from(sample_rate)) * 440.0 * std::f64::consts::TAU).sin();
        let encoded = encode_sample(sample);
        for _ in 0..channels {
            data.extend_from_slice(&encoded);
        }
    }
    let data_len = u32::try_from(data.len()).expect("wav data fits u32");
    let block_align = channels * bits / 8;
    let byte_rate = sample_rate * u32::from(block_align);
    let mut body = Vec::new();
    body.extend_from_slice(b"RIFF");
    body.extend_from_slice(&(36 + data_len).to_le_bytes());
    body.extend_from_slice(b"WAVE");
    body.extend_from_slice(b"fmt ");
    body.extend_from_slice(&16_u32.to_le_bytes());
    body.extend_from_slice(&audio_format.to_le_bytes());
    body.extend_from_slice(&channels.to_le_bytes());
    body.extend_from_slice(&sample_rate.to_le_bytes());
    body.extend_from_slice(&byte_rate.to_le_bytes());
    body.extend_from_slice(&block_align.to_le_bytes());
    body.extend_from_slice(&bits.to_le_bytes());
    body.extend_from_slice(b"data");
    body.extend_from_slice(&data_len.to_le_bytes());
    body.extend_from_slice(&data);
    fs::write(path, body).expect("write wav");
}

pub(crate) fn write_pcm_u8_wav(path: &Path, sample_rate: u32, duration_ms: u32) {
    write_interleaved_wav(path, 1, 8, sample_rate, duration_ms, |sample| {
        let centered = (128.0 + sample * 40.0).round().clamp(0.0, 255.0);
        vec![centered as u8]
    });
}

pub(crate) fn write_pcm_f64_wav(path: &Path, sample_rate: u32, duration_ms: u32) {
    write_interleaved_wav(path, 3, 64, sample_rate, duration_ms, |sample| {
        (sample * 0.25).to_le_bytes().to_vec()
    });
}

fn extended80_sample_rate(sample_rate: u32) -> [u8; 10] {
    let bits = f64::from(sample_rate).to_bits();
    let sign = ((bits >> 63) as u16) << 15;
    let exponent = ((bits >> 52) & 0x7ff) as i32;
    let fraction = bits & 0x000f_ffff_ffff_ffff;
    let (exp80, significand) = if exponent == 0 && fraction == 0 {
        (0_u16, 0_u64)
    } else {
        let biased = u16::try_from(exponent - 1023 + 16_383).expect("sample rate exponent");
        let significand = (1_u64 << 63) | (fraction << 11);
        (biased, significand)
    };
    let mut out = [0_u8; 10];
    out[..2].copy_from_slice(&(sign | exp80).to_be_bytes());
    out[2..].copy_from_slice(&significand.to_be_bytes());
    out
}

pub(crate) fn write_pcm_aiff(path: &Path, sample_rate: u32, duration_ms: u32) {
    let channels = 2_u16;
    let bits = 16_u16;
    let frames = u32::try_from(u64::from(sample_rate) * u64::from(duration_ms) / 1000)
        .expect("aiff frame count");
    let mut pcm = Vec::with_capacity(frames as usize * 4);
    for frame in 0..frames as usize {
        let sample =
            ((frame as f64 / f64::from(sample_rate)) * 440.0 * std::f64::consts::TAU).sin();
        let value = (sample * 12_000.0) as i16;
        let bytes = value.to_be_bytes();
        pcm.extend_from_slice(&bytes);
        pcm.extend_from_slice(&bytes);
    }
    let sample_rate_bytes = extended80_sample_rate(sample_rate);
    if sample_rate == 44_100 {
        assert_eq!(
            sample_rate_bytes,
            [0x40, 0x0E, 0xAC, 0x44, 0, 0, 0, 0, 0, 0]
        );
    }
    let comm_size = 18_u32;
    let ssnd_size = 8 + u32::try_from(pcm.len()).expect("aiff data fits u32");
    let form_size = 4 + 8 + comm_size + 8 + ssnd_size;
    let mut body = Vec::new();
    body.extend_from_slice(b"FORM");
    body.extend_from_slice(&form_size.to_be_bytes());
    body.extend_from_slice(b"AIFF");
    body.extend_from_slice(b"COMM");
    body.extend_from_slice(&comm_size.to_be_bytes());
    body.extend_from_slice(&channels.to_be_bytes());
    body.extend_from_slice(&frames.to_be_bytes());
    body.extend_from_slice(&bits.to_be_bytes());
    body.extend_from_slice(&sample_rate_bytes);
    body.extend_from_slice(b"SSND");
    body.extend_from_slice(&ssnd_size.to_be_bytes());
    body.extend_from_slice(&0_u32.to_be_bytes());
    body.extend_from_slice(&0_u32.to_be_bytes());
    body.extend_from_slice(&pcm);
    fs::write(path, body).expect("write aiff");
}

pub(crate) fn convert(input: &Path, output: &Path, codec_args: &[&str]) {
    let mut args = vec!["-y", "-hide_banner", "-v", "error", "-i"];
    let input_text = input.display().to_string();
    let output_text = output.display().to_string();
    args.push(&input_text);
    args.extend(codec_args);
    args.push(&output_text);
    ff(&args);
}

pub(crate) fn synth_library(dir: &Path) -> PathBuf {
    let wav = dir.join("seed.wav");
    write_sine_wav(&wav, 44_100, 400);
    convert(&wav, &dir.join("track.flac"), &["-c:a", "flac"]);
    convert(
        &wav,
        &dir.join("track.mp3"),
        &["-c:a", "libmp3lame", "-b:a", "128k"],
    );
    convert(
        &wav,
        &dir.join("track-aac.m4a"),
        &["-c:a", "aac", "-b:a", "128k"],
    );
    convert(&wav, &dir.join("track-alac.m4a"), &["-c:a", "alac"]);
    convert(
        &wav,
        &dir.join("track.opus"),
        &["-c:a", "libopus", "-b:a", "64k"],
    );
    if ffmpeg_supports_encoder("wmav2") {
        convert(&wav, &dir.join("track.wma"), &["-c:a", "wmav2"]);
    }
    write_pcm_aiff(&dir.join("track.aiff"), 44_100, 400);
    if ffmpeg_supports_encoder("wavpack") {
        convert(&wav, &dir.join("track.wv"), &["-c:a", "wavpack"]);
    }
    convert(&wav, &dir.join("track-24.wav"), &["-c:a", "pcm_s24le"]);
    convert(
        &wav,
        &dir.join("track-24.flac"),
        &[
            "-c:a",
            "flac",
            "-sample_fmt",
            "s32",
            "-bits_per_raw_sample",
            "24",
        ],
    );
    write_pcm_u8_wav(&dir.join("track-u8.wav"), 44_100, 400);
    write_pcm_f64_wav(&dir.join("track-f64.wav"), 44_100, 400);
    wav
}

fn encode_image(image: &ImageBuffer<Rgba<u8>, Vec<u8>>, format: ImageFormat) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut cursor = std::io::Cursor::new(&mut bytes);
    image.write_to(&mut cursor, format).expect("encode image");
    bytes
}

pub(crate) fn png_bytes() -> Vec<u8> {
    let image: ImageBuffer<Rgba<u8>, Vec<u8>> =
        ImageBuffer::from_fn(8, 8, |x, y| Rgba([x as u8, y as u8, 180, 255]));
    encode_image(&image, ImageFormat::Png)
}

pub(crate) fn jpeg_bytes() -> Vec<u8> {
    let image: ImageBuffer<Rgb<u8>, Vec<u8>> = ImageBuffer::from_fn(8, 8, |_, _| Rgb([20, 40, 60]));
    let mut bytes = Vec::new();
    let mut cursor = std::io::Cursor::new(&mut bytes);
    image
        .write_to(&mut cursor, ImageFormat::Jpeg)
        .expect("jpeg");
    bytes
}

pub(crate) fn b64(bytes: &[u8]) -> String {
    STANDARD.encode(bytes)
}

pub(crate) fn build_pcm_caf_bytes(frame_count: usize) -> Vec<u8> {
    let info_payload = b"title\0CAF Title\0artist\0CAF Artist\0emptykey\0\0";
    let pcm_payload_bytes = frame_count * 4;
    let desc_size = 32_u64;
    let info_size = 4 + info_payload.len() as u64;
    let data_size = 4 + pcm_payload_bytes as u64;
    let total = 8 + 12 + desc_size + 12 + info_size + 12 + data_size;
    let mut buf = vec![0_u8; total as usize];
    let mut pos = 0;
    let put = |buf: &mut [u8], pos: &mut usize, bytes: &[u8]| {
        buf[*pos..*pos + bytes.len()].copy_from_slice(bytes);
        *pos += bytes.len();
    };
    put(&mut buf, &mut pos, b"caff");
    put(&mut buf, &mut pos, &1_u16.to_be_bytes());
    put(&mut buf, &mut pos, &0_u16.to_be_bytes());
    put(&mut buf, &mut pos, b"desc");
    put(&mut buf, &mut pos, &desc_size.to_be_bytes());
    put(&mut buf, &mut pos, &44100_f64.to_be_bytes());
    put(&mut buf, &mut pos, b"lpcm");
    put(&mut buf, &mut pos, &0_u32.to_be_bytes());
    put(&mut buf, &mut pos, &4_u32.to_be_bytes());
    put(&mut buf, &mut pos, &1_u32.to_be_bytes());
    put(&mut buf, &mut pos, &2_u32.to_be_bytes());
    put(&mut buf, &mut pos, &16_u32.to_be_bytes());
    put(&mut buf, &mut pos, b"info");
    put(&mut buf, &mut pos, &info_size.to_be_bytes());
    put(&mut buf, &mut pos, &3_u32.to_be_bytes());
    put(&mut buf, &mut pos, info_payload);
    put(&mut buf, &mut pos, b"data");
    put(&mut buf, &mut pos, &data_size.to_be_bytes());
    buf
}

pub(crate) fn dummy_track(path: &str) -> NewTrack {
    NewTrack {
        path: path.to_owned(),
        track_key: format!("file:{path}"),
        cue_path: None,
        cue_track_no: None,
        cue_start_ms: None,
        cue_end_ms: None,
        size: 1,
        mtime: 1,
        container: "flac".to_owned(),
        codec: "flac".to_owned(),
        duration_ms: 1000,
        bitrate: Some(100),
        sample_rate: Some(44100),
        channels: Some(2),
        bit_depth: Some(16),
        title: Some("T".to_owned()),
        artist: Some("A".to_owned()),
        album: Some("B".to_owned()),
        album_artist: None,
        genre: None,
        year: None,
        track_no: Some(1),
        track_total: None,
        disc_no: None,
        disc_total: None,
        comment: None,
        has_cover: false,
        cover_hash: None,
        tags: std::collections::BTreeMap::new(),
        writable: true,
        scan_error: None,
    }
}

#[cfg(unix)]
pub(crate) fn set_mode(path: &Path, mode: u32) {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).expect("chmod");
}

#[cfg(unix)]
pub(crate) struct ModeGuard {
    pub path: PathBuf,
    pub mode: u32,
}

#[cfg(unix)]
impl Drop for ModeGuard {
    fn drop(&mut self) {
        #[cfg(unix)]
        set_mode(&self.path, self.mode);
    }
}

#[cfg(unix)]
pub(crate) fn write_denied(path: &Path) -> bool {
    std::fs::OpenOptions::new().write(true).open(path).is_err()
}
