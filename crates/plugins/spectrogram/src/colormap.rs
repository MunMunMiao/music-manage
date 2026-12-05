//! Heatmap rasterisation: dB grids to RGBA images and GPUI GPU textures.
//!
//! The same RGBA path feeds both the live GPU texture (`rgba_to_render_image`, with the
//! red/blue swap Metal and WGPU expect) and the WYSIWYG PNG exporter (which keeps true RGBA).
//! Rendering is pure: no GPUI context, no filesystem, no audio decoding.

use std::sync::Arc;

use gpui_kit::RenderImage;
use image::{Rgba, RgbaImage};
use mm_audio::{SpectrogramChannelMode, SpectrogramData};
use mm_core::{spectrogram_diff_rgb, spectrogram_palette_rgb};

use crate::state::SpectrogramConfig;

/// One texture's geometry and colour mapping.
#[derive(Debug, Clone, Copy)]
pub(crate) struct TextureParams {
    pub(crate) width: u32,
    pub(crate) height: u32,
    /// Shared vertical-axis ceiling in Hz.
    pub(crate) max_hz: f32,
    /// Shared horizontal-axis length in seconds, for `Normalized` alignment.
    pub(crate) total_duration_sec: Option<f64>,
    pub(crate) config: SpectrogramConfig,
    /// Whether the host theme is light (only affects the `Mono` palette).
    pub(crate) light_theme: bool,
}

/// Renders one lane of `data` over a `(time, frequency)` sub-range of the full track.
///
/// `t_range` and `f_range` are fractions of the whole track; `f_range.0` is the bottom
/// (low frequency) edge. Output row `0` is the top edge (`f_range.1`).
pub(crate) fn render_track_rgba(
    data: &SpectrogramData,
    mode: SpectrogramChannelMode,
    lane: usize,
    params: &TextureParams,
    t_range: (f32, f32),
    f_range: (f32, f32),
) -> RgbaImage {
    let width = params.width.max(1);
    let height = params.height.max(1);
    let mut image = RgbaImage::new(width, height);
    let denom_x = width.saturating_sub(1).max(1) as f32;
    let denom_y = height.saturating_sub(1).max(1) as f32;
    let floor = params.config.floor_db as f32;
    let ceiling = params.config.ceiling_db as f32;
    let span = (ceiling - floor).max(1.0);
    let palette = params.config.palette;
    let total = resolve_total(data, params);

    for py in 0..height {
        let y_frac = lerp(f_range.1, f_range.0, py as f32 / denom_y);
        let hz = SpectrogramData::y_frac_to_hz(y_frac, params.max_hz, params.config.freq_scale);
        for px in 0..width {
            let t_norm = lerp(t_range.0, t_range.1, px as f32 / denom_x);
            let time_sec = f64::from(t_norm) * total;
            let norm = match data.sample_db(
                mode,
                lane,
                time_sec,
                hz,
                Some(total),
                params.config.time_align,
            ) {
                Some(db) => ((db - floor) / span).clamp(0.0, 1.0),
                // Above this track's Nyquist, or past its duration: paint the floor colour.
                None => 0.0,
            };
            let [r, g, b] = spectrogram_palette_rgb(palette, norm, params.light_theme);
            image.put_pixel(px, py, Rgba([r, g, b, 255]));
        }
    }
    image
}

/// Renders the diverging `A − B` difference map over a `(time, frequency)` sub-range.
///
/// Both sides are clamped to `[floor_db, ceiling_db]` *before* subtracting, and missing
/// regions (above the lower Nyquist, or past the shorter duration) count as `floor_db`, so a
/// 24-bit dither floor minus digital zero never tints the silent background.
pub(crate) fn render_diff_rgba(
    track_a: &SpectrogramData,
    track_b: &SpectrogramData,
    mode: SpectrogramChannelMode,
    params: &TextureParams,
    t_range: (f32, f32),
    f_range: (f32, f32),
) -> RgbaImage {
    let width = params.width.max(1);
    let height = params.height.max(1);
    let mut image = RgbaImage::new(width, height);
    let denom_x = width.saturating_sub(1).max(1) as f32;
    let denom_y = height.saturating_sub(1).max(1) as f32;
    let floor = params.config.floor_db as f32;
    let ceiling = params.config.ceiling_db as f32;
    let total = resolve_total(track_a, params);

    for py in 0..height {
        let y_frac = lerp(f_range.1, f_range.0, py as f32 / denom_y);
        let hz = SpectrogramData::y_frac_to_hz(y_frac, params.max_hz, params.config.freq_scale);
        for px in 0..width {
            let t_norm = lerp(t_range.0, t_range.1, px as f32 / denom_x);
            let time_sec = f64::from(t_norm) * total;
            let sample = |data: &SpectrogramData| {
                data.sample_db(mode, 0, time_sec, hz, Some(total), params.config.time_align)
                    .unwrap_or(floor)
                    .clamp(floor, ceiling)
            };
            let delta = (sample(track_a) - sample(track_b)).clamp(-60.0, 60.0);
            let delta_norm = ((delta + 60.0) / 120.0).clamp(0.0, 1.0);
            let [r, g, b] = spectrogram_diff_rgb(delta_norm);
            image.put_pixel(px, py, Rgba([r, g, b, 255]));
        }
    }
    image
}

/// Converts true-RGBA pixels to the BGRA texture format GPUI's Metal/WGPU renderer expects.
pub(crate) fn rgba_to_render_image(mut rgba: RgbaImage) -> Arc<RenderImage> {
    for pixel in rgba.as_chunks_mut::<4>().0 {
        pixel.as_mut_slice().swap(0, 2);
    }
    Arc::new(RenderImage::new([image::Frame::new(rgba)]))
}

/// Full-track textures, one per lane drawn by `mode`.
pub(crate) fn build_track_textures(
    data: &SpectrogramData,
    mode: SpectrogramChannelMode,
    params: &TextureParams,
) -> Vec<Arc<RenderImage>> {
    let lanes = data.lane_count(mode).max(1);
    (0..lanes)
        .map(|lane| {
            rgba_to_render_image(render_track_rgba(
                data,
                mode,
                lane,
                params,
                (0.0, 1.0),
                (0.0, 1.0),
            ))
        })
        .collect()
}

/// Full-track `A − B` difference texture.
pub(crate) fn build_diff_texture(
    track_a: &SpectrogramData,
    track_b: &SpectrogramData,
    mode: SpectrogramChannelMode,
    params: &TextureParams,
) -> Arc<RenderImage> {
    rgba_to_render_image(render_diff_rgba(
        track_a,
        track_b,
        mode,
        params,
        (0.0, 1.0),
        (0.0, 1.0),
    ))
}

fn resolve_total(data: &SpectrogramData, params: &TextureParams) -> f64 {
    params
        .total_duration_sec
        .filter(|value| value.is_finite() && *value > 0.0)
        .unwrap_or_else(|| data.stats().duration_secs.max(0.0))
}

fn lerp(from: f32, to: f32, t: f32) -> f32 {
    from + (to - from) * t
}

#[cfg(test)]
mod tests {
    use super::*;
    use mm_audio::{WindowKind, compute_spectrogram_from_pcm};
    use mm_core::SpectrogramPaletteChoice;

    fn tone_data(sample_rate: u32, tones: &[(f32, f32)], noise: f32) -> SpectrogramData {
        let frames = sample_rate as usize;
        let mut samples = vec![0.0f32; frames];
        let mut seed = 0x1234_5678u32;
        for (index, sample) in samples.iter_mut().enumerate() {
            let time = index as f64 / f64::from(sample_rate);
            let mut value = 0.0_f64;
            for (hz, amplitude) in tones {
                value +=
                    (std::f64::consts::TAU * f64::from(*hz) * time).sin() * f64::from(*amplitude);
            }
            if noise > 0.0 {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let unit = seed as f64 / f64::from(u32::MAX);
                value += (unit * 2.0 - 1.0) * f64::from(noise);
            }
            *sample = value as f32;
        }
        compute_spectrogram_from_pcm(&samples, sample_rate, 1, 2048, WindowKind::Hann, 256)
    }

    #[test]
    fn diff_texture_clamps_subfloor_and_highlights_extra_ultrasonics() {
        // A: 96 kHz, a 30 kHz tone on a -138 dB dither floor. B: 44.1 kHz digital silence,
        // whose Nyquist (22.05 kHz) cannot carry the tone at all.
        let track_a = tone_data(96_000, &[(30_000.0, 0.316)], 1.2e-7);
        let track_b = tone_data(44_100, &[], 0.0);
        let params = TextureParams {
            width: 64,
            height: 128,
            max_hz: 48_000.0,
            total_duration_sec: Some(1.0),
            config: SpectrogramConfig::default(),
            light_theme: false,
        };
        let image = render_diff_rgba(
            &track_a,
            &track_b,
            SpectrogramChannelMode::Combined,
            &params,
            (0.0, 1.0),
            (0.0, 1.0),
        );

        let y_30k = ((1.0_f32 - 30_000.0 / 48_000.0) * 127.0).round() as u32;
        let ultrasonic = image.get_pixel(32, y_30k);
        assert!(
            ultrasonic[2] > ultrasonic[0] + 20,
            "30 kHz A-only energy must read as a cool A>B delta, got {ultrasonic:?}"
        );

        let y_2k = ((1.0_f32 - 2_000.0 / 48_000.0) * 127.0).round() as u32;
        let sub_floor = image.get_pixel(32, y_2k);
        assert!(
            (i32::from(sub_floor[0]) - i32::from(sub_floor[1])).abs() <= 8
                && (i32::from(sub_floor[1]) - i32::from(sub_floor[2])).abs() <= 12,
            "sub-floor silence must clamp to a neutral 0 dB delta, got {sub_floor:?}"
        );
    }

    #[test]
    fn mono_palette_inverts_between_light_and_dark_themes() {
        let data = tone_data(44_100, &[(1_000.0, 0.3)], 0.0);
        let config = SpectrogramConfig {
            palette: SpectrogramPaletteChoice::Mono,
            ..SpectrogramConfig::default()
        };
        let light_params = TextureParams {
            width: 32,
            height: 256,
            max_hz: 24_000.0,
            total_duration_sec: Some(1.0),
            config,
            light_theme: true,
        };
        let dark_params = TextureParams {
            light_theme: false,
            ..light_params
        };
        let light = render_track_rgba(
            &data,
            SpectrogramChannelMode::Combined,
            0,
            &light_params,
            (0.0, 1.0),
            (0.0, 1.0),
        );
        let dark = render_track_rgba(
            &data,
            SpectrogramChannelMode::Combined,
            0,
            &dark_params,
            (0.0, 1.0),
            (0.0, 1.0),
        );

        // 1 kHz tone: light theme paints it dark ink, dark theme paints it bright.
        let y_tone = ((1.0_f32 - 1_000.0 / 24_000.0) * 255.0).round() as u32;
        assert!(
            light.get_pixel(16, y_tone)[0] < dark.get_pixel(16, y_tone)[0],
            "a strong tone must invert between Mono light and dark"
        );
        // 20 kHz silence: light theme leaves paper, dark theme leaves black.
        let y_silent = ((1.0_f32 - 20_000.0 / 24_000.0) * 255.0).round() as u32;
        assert!(
            light.get_pixel(16, y_silent)[0] > dark.get_pixel(16, y_silent)[0],
            "the silent floor must invert between Mono light and dark"
        );
    }
}
