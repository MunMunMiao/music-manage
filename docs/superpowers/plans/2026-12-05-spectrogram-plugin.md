# Spectrogram Plugin (Project 3/4) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Build the offline Spek-style Acoustic Spectrum Analyzer plugin (`mm-plugin-spectrogram`) with hybrid native/FFmpeg streaming STFT, `128 MB` bounded LRU cache, GPU `RenderImage` + `PlotCanvas` rendering, 4 multi-track comparison modes, zoom/pan/click-to-audition playback, per-tab autonomous `⚙` config with Reset to Defaults, and WYSIWYG HD PNG export.

**Architecture:** `mm-core` defines pure palette RGB tables and overlay color tokens; `mm-audio::spectrogram` streams PCM (native `rodio`/Symphonia first for non-CUE formats, `stream_audio_pcm` fallback with probed rate/channels for CUE and exotic codecs) into bounded `i16` (`0.01 dB`) per-channel + eager `Mid`/`Side` grids and objective acoustic stats, while `mm-audio::player` gains atomic `load_and_play_at` and `seek_and_play_if_generation`. `mm-app` bridges `mm-media` probing/binaries and owns a `128 MB` / `12`-entry LRU cache behind narrow methods; `mm-ui-kit::PlotCanvas` adds GPU `draw_image` clipping/scaling and scroll/pointer events; `mm-plugin-api::HostServices` adds `seek_or_play_track`; `crates/plugins/spectrogram` implements the 6-module GPUI plugin and `image` + `cosmic-text` PNG exporter.

**Tech Stack:** Rust 2024, `gpui-kit` `0.11.0` (`gpui-fast` default + `gpui-pre` compat), `rodio` `0.23.0`, external LGPL `ffmpeg`/`ffprobe` sidecar, `image` `0.25`, `cosmic-text` `0.19.0` (already in `Cargo.lock`), `rfd` `0.18.0`, `cargo-nextest`.

**Spec:** [2026-12-05-spectrogram-plugin-design.md](../specs/2026-12-05-spectrogram-plugin-design.md)

## Global Constraints

- Crate DAG (`AGENTS.md §2`): `mm-core` (Tier 0) has zero internal deps; `mm-audio` (Tier 2) never searches for binaries or reads SQLite; `mm-app` (Tier 3) exposes narrow methods only (decision #30); `mm-ui-kit` (Tier 4) is the sole home of `canvas(` and `paint_image` (Rule 5) and `theme.rs` is the sole UI color constructor (Rule 9); `mm-plugin-spectrogram` (Tier 6) never depends on `mm-ui` or other plugins.
- `#![forbid(unsafe_code)]` at crate root and `[lints] workspace = true` in every crate.
- UI source files `<= 1200` non-test lines; `.test_support()` before `.track_focus(&handle)` on every interactive element; zero raw `px(<literal>)`/`rgb`/`rgba`/`hsla` in production UI outside `theme.rs` and named `const`s.
- Zero new entries added to `Cargo.lock` (`cosmic-text = "0.19.0"`, `image = "0.25"`, `rfd = "0.18.0"` are already locked and pass `cargo deny`).
- All 10 locales (`en-US`, `zh-Hans`, `zh-Hant-HK`, `zh-Hant-TW`, `ja`, `ko`, `ar`, `es`, `fr`, `ru`) must have identical keys and `{placeholder}` parity.
- Do NOT call `HostServices::begin_long_task` / `end_long_task` (arms Quit Guard "Transcode Queue"); keep decode progress local to the pane.
- Drop replaced/unmounted `Arc<RenderImage>` textures via `cx.drop_image(old, None)` to prevent GPU sprite atlas leaks.
- Prefix all Cargo commands with `CARGO_BUILD_JOBS=3 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0`; never create separate worktrees duplicating `target/`; never run `git push`.

## Review Focus

1. **Silent, zero-duration, or ultra-short (`< 100 ms`) streams** must produce finite grids with `measured_cutoff_hz = None`, `clipped_samples = 0`, and zero division-by-zero / `NaN` coordinates → pinned in Task 2 (`silent_and_ultrashort_streams_produce_finite_grid_without_cutoff`).
2. **Heterogeneous comparison (`96 kHz / 24-bit` vs `44.1 kHz / 16-bit`, mismatched durations, sub-floor `-138 dB` dither vs `-160 dB` digital zero)** must clamp both tracks to `[floor_db, ceiling_db]` before subtracting and treat missing Nyquist/duration regions as `floor_db` → pinned in Task 2 (`diff_clamps_subfloor_dither_and_fills_missing_nyquist_with_floor`) and Task 5A (`diff_texture_clamps_subfloor_and_highlights_extra_ultrasonics`).
3. **Modified track files on disk & CUE subtrack slicing** must invalidate LRU cache on `(size, mtime)` change and decode only `[cue_start_ms, cue_end_ms]` → pinned in Task 4 (`lru_cache_invalidates_on_file_stamp_change_and_bounds_memory` and `cue_track_analyzes_only_subtrack_slice`).
4. **Rapid track switches / FFT changes / tab closes during decode** must cancel via `DecodeCancelToken` leaving `ffmpeg_processes_active == 0`, discard stale results by generation, and release old GPU textures via `cx.drop_image` → pinned in Task 2 (`cancel_token_aborts_decode_cleanly`) and Task 6 (`rapid_track_change_and_config_updates_stay_consistent`).
5. **Non-ASCII / CJK / Arabic titles, illegal filename chars (`/` `:` `*` `?`), and zoomed WYSIWYG PNG export** must sanitize default filenames, render legible Unicode titles with `cosmic-text`, and crop axes + header annotation to the zoomed viewport → pinned in Task 5A (`export_png_sanitizes_filename_renders_cjk_and_respects_zoomed_viewport`).

---

## Parallel Execution Wave Overview

- **Stage 0**: Task 1 (`mm-core` tokens)
- **Stage 1 (2-way parallel, strictly disjoint crates)**: Task 2 (`mm-audio`) ∥ Task 3 (`mm-ui-kit`)
- **Stage 2**: Task 4 (`mm-app` + `mm-plugin-api` + `mm-ui` playback host hook)
- **Stage 3 (2-way parallel inside `crates/plugins/spectrogram/`, strictly disjoint files)**: Task 5A (`state.rs`, `colormap.rs`, `export.rs`, 10-locale `messages/`) ∥ Task 5B (`lib.rs`, `render.rs`, `view.rs`)
- **Stage 4**: Task 6 (`mm-ui` registration, integration tests, Metal rendering probe, playground, docs, `scripts/guardrails.sh --full`, commit)

---

### Task 1: `mm-core` Spectrogram Palettes & Overlay Tokens (Stage 0)

**Files:**
- Modify: `crates/mm-core/src/tokens.rs`
- Modify: `crates/mm-core/src/lib.rs` (if `tokens::*` is explicitly re-exported)

**Interfaces:**
- Consumes: existing `RgbaColor`, `ThemeTokens`, `VIEWER_BACKDROP`, `WHITE`, `BLACK` in `crates/mm-core/src/tokens.rs`.
- Produces (exported from `mm_core`):
  - `pub enum SpectrogramPaletteChoice { Spek, Magma, Viridis, Inferno, Mono, DarkScope }` (`#[default] Spek`, `#[serde(rename_all = "camelCase")]`)
  - `pub struct SpectrogramOverlayTokens { pub bg: RgbaColor, pub plot_border: RgbaColor, pub grid: RgbaColor, pub cutoff_guide: RgbaColor, pub nyquist_guide: RgbaColor, pub axis_label: RgbaColor, pub crosshair: RgbaColor, pub playhead: RgbaColor, pub wipe_line: RgbaColor, pub wipe_handle_bg: RgbaColor, pub wipe_handle_fg: RgbaColor, pub badge_bg: RgbaColor, pub badge_fg: RgbaColor }`
  - `impl ThemeTokens { pub fn spectrogram_overlay(&self, light_plot: bool) -> SpectrogramOverlayTokens }`
  - `pub fn spectrogram_palette_rgb(palette: SpectrogramPaletteChoice, norm: f32, light_theme: bool) -> [u8; 3]`
  - `pub fn spectrogram_diff_rgb(delta_norm: f32) -> [u8; 3]`

- [ ] **Step 1: Write failing unit tests in `crates/mm-core/src/tokens.rs`**

Add unit tests covering:
- `spectrogram_palette_choice_defaults_to_spek_and_round_trips_camel_case`
- `spectrogram_palette_rgb_endpoints_mono_inversion_and_nan_safety`: verifies `norm = 0.0 / 0.5 / 1.0 / -1.0 / 2.0 / f32::NAN` never panics; `Mono` with `light_theme = true` is bright (`>= 240`) at `0.0` and dark (`<= 25`) at `1.0`, while `light_theme = false` is dark (`<= 20`) at `0.0` and bright (`>= 240`) at `1.0`; `Spek`, `Magma`, `Viridis`, `Inferno`, `DarkScope` have strictly brighter endpoints at `1.0` than `0.0`.
- `spectrogram_diff_rgb_is_neutral_at_zero_and_diverging_at_extremes`: verifies `0.5` is neutral dark gray (`|r - g| <= 8 && |g - b| <= 12`), `1.0` is cyan/ice (`b > r`), `0.0` is warm orange (`r > b`).
- `spectrogram_overlay_tokens_provide_contrasting_crosshair_for_dark_and_light_plots`.

- [ ] **Step 2: Run `mm-core` tests to confirm failure**

Run: `CARGO_BUILD_JOBS=3 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0 cargo test -p mm-core spectrogram`
Expected: FAIL to compile (`SpectrogramPaletteChoice` not found).

- [ ] **Step 3: Implement `SpectrogramPaletteChoice`, RGB stop tables, and `SpectrogramOverlayTokens` in `crates/mm-core/src/tokens.rs`**

Implement clean multi-stop linear interpolation (`interp_stops(stops: &[(f32, [u8; 3])], norm: f32) -> [u8; 3]`, treating non-finite `norm` as `0.0` and clamping to `0.0..=1.0`) for all 6 palettes plus the diverging A−B diff ramp (`-60 dB` warm orange → `0 dB` neutral dark slate → `+60 dB` cyan/ice). Ensure `ThemeTokens::spectrogram_overlay(light_plot)` returns dark-on-light lines/labels when `light_plot == true` (`Mono` on light theme) and crisp light-on-dark overlays otherwise. Re-export from `crates/mm-core/src/lib.rs` if `tokens` uses explicit re-exports.

- [ ] **Step 4: Run `mm-core` tests and Clippy**

Run: `CARGO_BUILD_JOBS=3 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0 cargo test -p mm-core && cargo clippy -p mm-core --all-targets -- -D warnings`
Expected: PASS (0 warnings).

---

### Task 2: `mm-audio` Offline Streaming Spectrogram Engine & Atomic Seek-Play / Load-At (Stage 1 — Parallel with Task 3)

**Files:**
- Modify: `crates/mm-audio/src/analysis.rs` (add `WindowKind::Hamming`, expose `pub(crate) fn fft_in_place` and `pub(crate) fn build_window`)
- Create: `crates/mm-audio/src/spectrogram.rs`
- Modify: `crates/mm-audio/src/lib.rs`
- Modify: `crates/mm-audio/src/player/mod.rs`
- Modify: `crates/mm-audio/src/player/engine.rs`
- Modify: `crates/mm-audio/src/player/tests/mod.rs`
- Modify: `crates/mm-audio/src/player/tests/seek.rs`
- Modify: `crates/mm-audio/src/player/tests/simulated.rs`

**Interfaces:**
- Consumes: `mm_core::{SpectrogramPaletteChoice, spectrogram_palette_rgb, spectrogram_diff_rgb}`, `crate::analysis::{WindowKind, fft_in_place, build_window, linear_to_dbfs}`, `crate::decoder::{DecodeCancelToken, DecodeOptions, AudioDecodeError, AudioDecodeErrorCode, stream_audio_pcm}`, `crate::player::sources` / `rodio::Decoder`.
- Produces (exported from `mm_audio`):
  - `pub enum SpectrogramFreqScale { Linear, Log, Mel }` (`#[default] Linear`, `#[serde(rename_all = "camelCase")]`)
  - `pub enum SpectrogramChannelMode { Combined, SplitChannels, Left, Right, Mid, Side }` (`#[default] Combined`, `#[serde(rename_all = "camelCase")]`)
  - `pub enum SpectrogramTimeAlign { Seconds, Normalized }` (`#[default] Seconds`, `#[serde(rename_all = "camelCase")]`)
  - `pub struct SpectrogramRequest { pub file_path: PathBuf, pub ffmpeg_path: Option<PathBuf>, pub source_sample_rate: Option<u32>, pub source_channels: Option<u16>, pub start_ms: Option<f64>, pub duration_ms: Option<f64>, pub expected_duration_ms: Option<f64>, pub fft_size: usize, pub window: WindowKind, pub max_columns: usize }`
  - `pub struct SpectrogramStats { pub sample_rate: u32, pub channels: u16, pub total_frames: u64, pub duration_secs: f64, pub peak_dbfs: f32, pub rms_dbfs: f32, pub clipped_samples: u64, pub measured_cutoff_hz: Option<f32> }`
  - `pub struct SpectrogramData` with:
    - `pub fn stats(&self) -> &SpectrogramStats`
    - `pub fn fft_size(&self) -> usize`
    - `pub fn window(&self) -> WindowKind`
    - `pub fn columns(&self) -> usize`
    - `pub fn freq_bins(&self) -> usize`
    - `pub fn approx_bytes(&self) -> usize`
    - `pub fn lane_count(&self, mode: SpectrogramChannelMode) -> usize`
    - `pub fn lane_labels(&self, mode: SpectrogramChannelMode) -> Vec<&'static str>`
    - `pub fn sample_db(&self, mode: SpectrogramChannelMode, lane: usize, time_sec: f64, hz: f32, total_time_sec: Option<f64>, align: SpectrogramTimeAlign) -> Option<f32>` (`None` when outside this track's duration or Nyquist)
    - `pub fn y_frac_to_hz(y_frac: f32, max_hz: f32, scale: SpectrogramFreqScale) -> f32`
    - `pub fn hz_to_y_frac(hz: f32, max_hz: f32, scale: SpectrogramFreqScale) -> f32`
    - `pub fn compute_spectrogram(request: &SpectrogramRequest, cancel: &DecodeCancelToken, on_progress: impl FnMut(f32)) -> Result<SpectrogramData, AudioDecodeError>`
    - `pub fn compute_spectrogram_from_pcm(samples: &[f32], sample_rate: u32, channels: u16, fft_size: usize, window: WindowKind, max_columns: usize) -> SpectrogramData` (pure in-memory entry point; great for fast deterministic unit tests & `test-support` fixtures!)
    - `pub fn sanitize_spectrogram_fft_size(size: usize) -> usize` (clamps/snaps to `1024 | 2048 | 4096 | 8192`, default `2048`)
  - On `AudioPlayer`:
    - `pub fn load_and_play_at(&self, source: AudioTrackSource, allow_transcode_fallback: bool, start_seconds: f64) -> bool`
    - `pub fn seek_and_play_if_generation(&self, seconds: f64, expected_generation: u64) -> bool`

- [ ] **Step 1: Write failing tests in `crates/mm-audio/src/spectrogram.rs` and `crates/mm-audio/src/player/tests/seek.rs`**

Tests in `spectrogram.rs`:
- `sine_wave_peaks_at_expected_frequency_and_detects_cutoff_and_clipping`: synthesizes 2s stereo 48 kHz signal with 1 kHz + 18 kHz sines (plus 5 intentional clipped samples `>= 1.0`), verifies `sample_db` peaks at 1 kHz and 18 kHz (`> -15 dB`), attenuates above 20 kHz (`< -70 dB`), `measured_cutoff_hz` is in `17_000..=19_500`, `clipped_samples == 5`.
- `mid_and_side_are_phase_accurate`: stereo where `L == R` produces strong `Mid` and silent `Side` (`< -100 dB`); `L == -R` produces silent `Mid` and strong `Side`.
- `online_column_merge_bounds_columns_and_memory_on_long_stream`: feeds synthetic stream exceeding `max_columns * hop` without `expected_duration_ms`, verifies `columns() <= max_columns` and `approx_bytes() <= 20 * 1024 * 1024`.
- `silent_and_ultrashort_streams_produce_finite_grid_without_cutoff`: tests all-zero PCM and 20-sample PCM (`< 1 ms`), verifies finite `peak_dbfs`/`rms_dbfs`, `measured_cutoff_hz.is_none()`, `clipped_samples == 0`, `sample_db` never `NaN`.
- `diff_clamps_subfloor_dither_and_fills_missing_nyquist_with_floor`: verifies comparing 96 kHz (`-138 dB` dither floor + 30 kHz tone) vs 44.1 kHz (`-160 dB` zero) produces `0 dB` delta in sub-floor silence and positive delta at 30 kHz when clamped to `floor_db = -120.0`.
- `native_wav_decodes_without_ffmpeg_and_preserves_sample_rate`: writes a temp 44.1 kHz WAV, runs `compute_spectrogram` with `ffmpeg_path: None`, verifies `stats().sample_rate == 44_100`.
- `cancel_token_aborts_decode_cleanly`: cancels token before/during decode and verifies `Err(e)` with `e.code() == AudioDecodeErrorCode::Cancelled`.

Tests in `player/tests/seek.rs`:
- `load_and_play_at_starts_at_requested_offset`
- `seek_and_play_if_generation_resumes_paused_track_atomically_and_rejects_stale_generation`

- [ ] **Step 2: Run failing tests**

Run: `CARGO_BUILD_JOBS=3 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0 cargo test -p mm-audio spectrogram`
Expected: FAIL to compile.

- [ ] **Step 3: Implement `WindowKind::Hamming`, `crates/mm-audio/src/spectrogram.rs`, and `load_and_play_at` / `seek_and_play_if_generation`**

Key implementation details pinned by the spec:
- In `analysis.rs`: add `WindowKind::Hamming` (`0.54 - 0.46 * cos(2πk/(n-1))`), make `fft_in_place` and `build_window` `pub(crate)`.
- In `spectrogram.rs`:
  - Cap analyzed channels to `MAX_ANALYZED_CHANNELS = 8`.
  - Adaptive column cap so `approx_bytes <= 20 MB`: `let grid_count = if channels >= 2 { channels + 2 } else { 1 };` (`L..ChN` plus eager `Mid`/`Side` for `>= 2ch`), `let bins = fft_size / 2 + 1;`, `let cap_by_mem = (20 * 1024 * 1024) / (bins * grid_count * 2).max(1);`, `effective_max_cols = max_columns.clamp(64, 2048).min(cap_by_mem.max(64))`.
  - Quantize dB as `i16` (`(db.clamp(-160.0, 0.0) * 100.0).round() as i16`), decode back as `f32::from(v) * 0.01`.
  - Streaming state machine: collects frames into rolling window ring; every `hop_frames`, computes FFT for each physical channel + `Mid`/`Side` (when `channels >= 2`) and pushes a column; whenever `columns == effective_max_cols`, merges pairs `(2k, 2k+1)` taking per-bin `max` and sets `hop_frames *= 2`.
  - Hybrid decode: when `start_ms.is_none() && duration_ms.is_none()`, open file via `BufReader` + `rodio::Decoder::new(...)` (checking `cancel.is_cancelled()` every 4096 samples); if `rodio::Decoder` returns an error (or if `start_ms`/`duration_ms` is `Some`), fall back to `stream_audio_pcm` with `DecodeOptions { sample_rate: request.source_sample_rate, channels: request.source_channels, start_ms: request.start_ms, duration_ms: request.duration_ms, ffmpeg_path: request.ffmpeg_path.clone(), cancel: Some(cancel.clone()), ..Default::default() }`.
  - `measured_cutoff_hz`: aggregate 95th-percentile magnitude per frequency bin across voiced columns (columns with peak `> -75 dB`); if no voiced columns, return `None`. Compute top-5% bin median noise floor; scan downward from `bins - 1` for the first run of `>= 3` consecutive bins above `max(-85.0, noise_floor + 12.0)` (and below Nyquist if energy extends all the way, return `Some(nyquist)` when the top band itself is active).
- In `player/mod.rs` & `player/engine.rs`:
  - Add `start_seconds: f64` to `Cmd::Load` (update `PlaybackStart::LoadAt(start_seconds.max(0.0))` in `handle_cmd`, pass `0.0` in existing `call_load` and tests).
  - Add `resume: bool` to `Cmd::SeekIfGeneration` (when `resume == true`, pass `resume` into `seek_inner` so `should_play = was_playing || resume`, updating `PlayerStatus::Playing` and starting stream cleanly).

- [ ] **Step 4: Run `mm-audio` tests and Clippy**

Run: `CARGO_BUILD_JOBS=3 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0 cargo test -p mm-audio --lib && cargo clippy -p mm-audio --all-targets -- -D warnings`
Expected: PASS (0 warnings, including `assert_no_alloc` RT tests unchanged).

---

### Task 3: `mm-ui-kit` Theme Projection & `PlotCanvas` Image / Scroll / Pointer Extensions (Stage 1 — Parallel with Task 2)

**Files:**
- Modify: `crates/mm-ui-kit/src/theme.rs`
- Modify: `crates/mm-ui-kit/src/components/plot_canvas.rs`
- Modify: `crates/mm-ui-kit/src/components/mod.rs`

**Interfaces:**
- Consumes: `mm_core::SpectrogramOverlayTokens` (from Task 1), `gpui_kit::{RenderImage, Corners, ScrollWheelEvent, MouseDownEvent, MouseUpEvent, MouseMoveEvent, Modifiers}`.
- Produces (exported from `mm_ui_kit`):
  - `mm_ui_kit::theme::SpectrogramOverlayPalette` (all 13 fields projected to `Hsla`)
  - `MonoTheme::spectrogram_overlay(&self, light_plot: bool) -> SpectrogramOverlayPalette`
  - `mm_ui_kit::components::{PlotScrollEvent, PlotPointerEvent}`:
    - `pub struct PlotScrollEvent { pub point: PlotPoint, pub size: (f32, f32), pub delta_y: f32, pub shift: bool, pub secondary: bool }`
    - `pub struct PlotPointerEvent { pub point: PlotPoint, pub size: (f32, f32), pub click_count: usize, pub shift: bool, pub secondary: bool }`
  - `PlotPainter::draw_image(&mut self, clip: PlotRect, image_rect: PlotRect, image: Arc<RenderImage>)`
  - `PlotCanvas::on_scroll(self, handler: impl Fn(PlotScrollEvent, &mut Window, &mut App) + 'static) -> Self`
  - `PlotCanvas::on_mouse_down(self, handler: impl Fn(PlotPointerEvent, &mut Window, &mut App) + 'static) -> Self`
  - `PlotCanvas::on_mouse_up(self, handler: impl Fn(PlotPointerEvent, &mut Window, &mut App) + 'static) -> Self`
  - `PlotCanvas::on_hover_sized(self, handler: impl Fn(Option<(PlotPoint, (f32, f32))>, &mut Window, &mut App) + 'static) -> Self` (keeping existing `on_hover` intact so Project ② plugins require zero edits!)

- [ ] **Step 1: Write failing unit tests in `crates/mm-ui-kit/src/theme.rs` and `crates/mm-ui-kit/src/components/plot_canvas.rs`**

Tests:
- `spectrogram_overlay_palette_projects_dark_and_light_plot_tokens`
- `plot_canvas_draw_image_and_pointer_scroll_events_dispatch_local_coordinates`: mounts a `PlotCanvas` in `#[gpui_kit::test]` with a 2×2 `RenderImage`, fires scroll and mouse-down/move/up events, and asserts local `PlotPoint` & canvas `(w, h)` & `shift` / `click_count` reach the callbacks cleanly.

- [ ] **Step 2: Run `mm-ui-kit` tests to confirm failure**

Run: `CARGO_BUILD_JOBS=3 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0 cargo test -p mm-ui-kit`
Expected: FAIL to compile.

- [ ] **Step 3: Implement `SpectrogramOverlayPalette` and `PlotCanvas` extensions**

In `plot_canvas.rs`:
- `PlotPainter::draw_image`: converts `clip` and `image_rect` via `self.rect_bounds(...)`, skips zero/negative extents, and calls `let _ = self.window.paint_image(clip_bounds, img_bounds, Corners::default(), image, 0, false);` (exact signature verified identical on `gpui-fast` & `gpui-pre`).
- Convert `ScrollWheelEvent::delta` to logical `delta_y` (`event.delta.pixel_delta(px(24.)).y.as_f32()`) and `MouseDownEvent` (left button only for primary interaction) to local `PlotPointerEvent` using the stored `Rc<Cell<Bounds<Pixels>>>`.
- Ensure zero raw `px(<literal>)` or color constructors outside `theme.rs` (Rule 9).

- [ ] **Step 4: Run `mm-ui-kit` tests and Clippy (both `gpui-fast` and `gpui-pre` check later)**

Run: `CARGO_BUILD_JOBS=3 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0 cargo test -p mm-ui-kit && cargo clippy -p mm-ui-kit --all-targets -- -D warnings`
Expected: PASS (0 warnings).

---

### Task 4: `mm-app` Narrow Spectrogram Service + `128 MB` LRU Cache & `mm-plugin-api` / `WorkbenchHost` `seek_or_play_track` (Stage 2)

**Files:**
- Create: `crates/mm-app/src/spectrogram_ops.rs`
- Modify: `crates/mm-app/src/lib.rs`
- Modify: `crates/mm-app/src/service.rs`
- Modify: `crates/mm-app/src/transport.rs`
- Modify: `crates/mm-app/src/tests/narrow_api.rs`
- Modify: `crates/mm-plugin-api/src/host.rs`
- Modify: `crates/mm-plugin-api/src/tests.rs`
- Modify: `crates/mm-ui/src/state/player.rs`
- Modify: `crates/mm-ui/src/state/playback_queue.rs`
- Modify: `crates/mm-ui/src/plugins/host.rs`
- Modify: `crates/mm-ui/src/plugins/tests.rs`

**Interfaces:**
- Consumes: `mm_audio::spectrogram::*`, `mm_audio::DecodeCancelToken`, `mm_audio::analysis::WindowKind`, `mm_audio::AudioPlayer::{load_and_play_at, seek_and_play_if_generation}`, `mm_media::{resolve_ffmpeg_binary, resolve_ffprobe_binary, probe_audio_file}`.
- Produces:
  - `mm_app::PlayerTransport::{load_and_play_at, seek_and_play_if_generation}`
  - `mm_app::AppService::analyze_spectrogram(&self, track_id: i64, fft_size: usize, window: WindowKind, cancel: DecodeCancelToken, on_progress: impl FnMut(f32) + Send + 'static) -> impl Future<Output = Result<Arc<SpectrogramData>, RpcErrorPayload>>`
  - `mm_app::AppService::analyze_spectrogram_blocking(...)`
  - `#[cfg(any(test, feature = "test-support"))] mm_app::AppService::seed_spectrogram_for_test(&self, track_id: i64, fft_size: usize, window: WindowKind, data: Arc<SpectrogramData>)`
  - `mm_plugin_api::HostServices::seek_or_play_track(&self, track_id: i64, seconds: f64, cx: &mut App)`

- [ ] **Step 1: Write failing tests in `crates/mm-app/src/spectrogram_ops.rs` and `crates/mm-ui/src/plugins/tests.rs`**

Tests in `mm-app`:
- `lru_cache_invalidates_on_file_stamp_change_and_bounds_memory`: verifies second call hits cached `Arc::ptr_eq`, modifying file contents/size invalidates cache, and inserting entries exceeding `128 MB` / `12` entries evicts LRU entries cleanly.
- `cue_track_analyzes_only_subtrack_slice` (placed in `crates/mm-app/src/tests/e2e.rs` or unit test guarded with `ffmpeg` for `nextest` `media-tools` group): verifies CUE subtrack with `[start_ms = 1000, end_ms = 2500]` analyzes ~1.5s duration.
- `narrow_api.rs`: verifies `transport().load_and_play_at` and `transport().seek_and_play_if_generation` and `analyze_spectrogram` are accessible without engine handles.

Test in `crates/mm-ui/src/plugins/tests.rs`:
- `seek_or_play_track_resumes_paused_current_track_and_loads_other_track_at_offset`: verifies calling `host.services().seek_or_play_track(id, seconds, cx)` on a paused current track transitions it to `Playing` at `seconds`, and calling it for another track loads & starts that track at `seconds`.

- [ ] **Step 2: Implement `spectrogram_ops.rs`, `transport.rs`, `HostServices::seek_or_play_track`, and `WorkbenchState::{seek_and_play, play_track_at}`**

Key implementation details:
- `SPECTROGRAM_CACHE_MAX_BYTES: usize = 128 * 1024 * 1024`, `SPECTROGRAM_CACHE_MAX_ENTRIES: usize = 12`.
- Cache key: `(track_id: i64, file_size: i64, file_mtime: i64, cue_start_ms: Option<i64>, cue_end_ms: Option<i64>, fft_size: usize, window: WindowKind)`.
- For `seed_spectrogram_for_test`, also check a separate test-override map keyed by `(track_id, fft_size, window)` (or fallback `(track_id, 0, Hann)` wildcard) so UI tests can seed deterministic `SpectrogramData` without creating real audio files on disk!
- For non-CUE files with missing/stale `sample_rate` or `channels`, native `rodio` reads them directly; if FFmpeg fallback is needed (CUE or non-native codec) and `track.row.sample_rate.is_none() || track.row.channels.is_none() || file_stamp != (track.row.size, track.row.mtime)`, probe once via `mm_media::probe_audio_file` (on Tokio runtime handle) before calling `compute_spectrogram`.
- In `WorkbenchState`:
  - `seek_and_play(&mut self, seconds: f64, cx: &mut Context<Self>)`: mirrors `seek` but calls `player.seek_and_play_if_generation(seconds, expected_generation)`.
  - `play_track_at(&mut self, track_id: i64, seconds: f64, cx: &mut Context<Self>)`: mirrors `play_track` but passes `seconds.max(0.0)` into `player.load_and_play_at(...)`.
  - In `WorkbenchHost::seek_or_play_track`: if `state.player_snapshot().track_id == Some(track_id)` and `!matches!(state.player_snapshot().status, PlayerStatus::Idle | PlayerStatus::Error)` → `state.seek_and_play(seconds, cx)`, else → `state.play_track_at(track_id, seconds, cx)`.

- [ ] **Step 3: Run `mm-app`, `mm-plugin-api`, and targeted `mm-ui` tests + Clippy**

Run: `CARGO_BUILD_JOBS=3 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0 cargo test -p mm-app spectrogram narrow_api && cargo test -p mm-plugin-api && cargo test -p mm-ui --lib seek_or_play_track && cargo clippy -p mm-app -p mm-plugin-api -p mm-ui --all-targets -- -D warnings`
Expected: PASS (0 warnings).

---

### Task 5: `crates/plugins/spectrogram/` — 2-Way Parallel Implementation (Stage 3)

**Coordinator prep (before spawning Task 5A & Task 5B in parallel):**
- Add `mm-plugin-spectrogram = { path = "crates/plugins/spectrogram" }` and `cosmic-text = "0.19.0"` to root `Cargo.toml` `[workspace.dependencies]`.
- Create `crates/plugins/spectrogram/Cargo.toml` (with `[lints] workspace = true`, `test-support = ["mm-app/test-support", "mm-audio/test-support"]`, deps: `gpui-kit`, `mm-core`, `mm-i18n`, `mm-audio`, `mm-app`, `mm-ui-kit`, `mm-plugin-api`, `image`, `cosmic-text`, `rfd`, `serde`, `serde_json`, `tracing`, `tokio`).
- Create minimal stub `crates/plugins/spectrogram/src/lib.rs` so `cargo metadata` is valid before parallel workers edit disjoint files.

#### Task 5A: State, GPU Colormap Textures, Spek PNG Exporter & 10-Locale i18n Catalogs (Parallel with Task 5B)

**Files (strictly disjoint from Task 5B):**
- Create: `crates/plugins/spectrogram/src/state.rs`
- Create: `crates/plugins/spectrogram/src/colormap.rs`
- Create: `crates/plugins/spectrogram/src/export.rs`
- Create: `crates/plugins/spectrogram/messages/spectrogram.{en-US,zh-Hans,zh-Hant-HK,zh-Hant-TW,ja,ko,ar,es,fr,ru}.json` (10 locales, identical keys and placeholders)

**Interfaces (locked contract shared with Task 5B):**
- `state.rs`:
  - `pub const MAX_COMPARE_TRACKS: usize = 6;`
  - `pub enum CompareLayout { Stack, SideBySide, Wipe, Diff }` (`#[default] Stack`, `#[serde(rename_all = "camelCase")]`)
  - `pub struct SpectrogramConfig`:
    - `palette: SpectrogramPaletteChoice` (`Spek`)
    - `floor_db: i32` (`-120`, choices `-90 | -120 | -140`)
    - `ceiling_db: i32` (`0`, choices `0 | -12`)
    - `show_grid: bool` (`true`)
    - `show_cutoff_guides: bool` (`true`)
    - `show_diagnostics: bool` (`true`)
    - `freq_scale: SpectrogramFreqScale` (`Linear`)
    - `fft_size: usize` (`2048`, choices `1024 | 2048 | 4096 | 8192`)
    - `window: WindowKind` (`Hann`, choices `Hann | BlackmanHarris | Hamming`)
    - `channel_mode: SpectrogramChannelMode` (`Combined`)
    - `cap_24khz: bool` (`false` = AutoNyquist, `true` = Cap24kHz)
    - `compare_layout: CompareLayout` (`Stack`)
    - `compare_a: usize` (`0`)
    - `compare_b: usize` (`1`)
    - `time_align: SpectrogramTimeAlign` (`Seconds`)
  - `pub struct SpectrogramTabState { pub follow: bool, pub track_ids: Vec<i64>, pub config: SpectrogramConfig }` with `pub fn reset_config(&mut self)` (resets `self.config = SpectrogramConfig::default()` without touching `follow` / `track_ids`)
  - `pub struct ViewportState { pub time_zoom: f32, pub freq_zoom: f32, pub time_pan: f32, pub freq_pan: f32 }` with `zoom_time_at(norm_x, factor)`, `zoom_freq_at(norm_y, factor)`, `pan_by(dx_norm, dy_norm)`, `reset()`, `is_zoomed() -> bool`, `visible_time_range(total_sec) -> (f64, f64)`, `visible_freq_range(max_hz) -> (f32, f32)`, `screen_to_data(x_norm, y_norm, total_sec, max_hz) -> (f64, f32)`, `image_rect_for_plot(plot: PlotRect) -> PlotRect`
  - `pub fn effective_channel_mode(config: &SpectrogramConfig, track_count: usize) -> SpectrogramChannelMode` (collapses `SplitChannels` → `Combined` in `Wipe`/`Diff` when `track_count >= 2`; keeps `Left`/`Right`/`Mid`/`Side` intact)
  - `pub fn common_max_hz(tracks: &[&SpectrogramData], cap_24khz: bool) -> f32` and `pub fn common_duration_sec(tracks: &[&SpectrogramData]) -> f64`
- `colormap.rs`:
  - `pub struct TextureParams { pub width: u32, pub height: u32, pub max_hz: f32, pub total_duration_sec: Option<f64>, pub config: SpectrogramConfig, pub light_theme: bool }`
  - `pub fn build_track_textures(data: &SpectrogramData, mode: SpectrogramChannelMode, params: &TextureParams) -> Vec<Arc<RenderImage>>` (one BGRA `RenderImage` per lane)
  - `pub fn build_diff_texture(track_a: &SpectrogramData, track_b: &SpectrogramData, mode: SpectrogramChannelMode, params: &TextureParams) -> Arc<RenderImage>` (clamps both tracks to `[floor_db, ceiling_db]`, fills missing Nyquist/duration with `floor_db`, maps `[-60, +60]` via `spectrogram_diff_rgb`, BGRA swap for GPUI)
  - `pub fn render_rgba_slice(...) -> image::RgbaImage` (pure RGBA helper reused by `export.rs` with zero R/B swap!)
- `export.rs`:
  - `pub struct ExportTrackMeta { pub title: String, pub specs_line: String, pub data: Arc<SpectrogramData> }`
  - `pub fn sanitize_export_filename(base: &str) -> String` (strips path separators, Windows-illegal `<>:"/\|?*`, control chars, trims, falls back to `"spectrogram"`, appends `"_spectrogram.png"`)
  - `pub fn render_export_png_image(tracks: &[ExportTrackMeta], config: &SpectrogramConfig, viewport: &ViewportState, wipe_pos: f32, light_theme: bool, header_title: &str) -> image::RgbaImage` (WYSIWYG zoomed viewport, `1600px` wide, `900..=4096px` tall, axes, 16k/20k & Nyquist dashed lines, colorbar, `cosmic-text` Unicode/CJK/RTL text rendering)
  - `pub fn encode_png_bytes(img: &image::RgbaImage) -> Result<Vec<u8>, String>`
  - `pub fn write_png_atomic(path: &Path, bytes: &[u8]) -> Result<(), String>`

- [ ] **Step 1: Write unit tests in `state.rs`, `colormap.rs`, and `export.rs`**

Tests:
- `state.rs`: `default_config_and_tab_state_round_trip`, `reset_config_preserves_subject`, `viewport_zoom_pan_and_reset_invariants`, `effective_channel_mode_collapses_split_in_wipe_and_diff_only`.
- `colormap.rs`: `diff_texture_clamps_subfloor_and_highlights_extra_ultrasonics`, `mono_palette_inverts_between_light_and_dark_themes`.
- `export.rs`: `export_png_sanitizes_filename_renders_cjk_and_respects_zoomed_viewport` (verifies `sanitize_export_filename("a/b:c*?.flac") == "a_b_c__.flac_spectrogram.png"` or safe sanitized name, valid PNG signature `\x89PNG\r\n\x1a\n`, expected `1600×900` dimensions, non-uniform heatmap pixels, non-empty title pixels for CJK `"夜曲 · 频谱对比"`, and zoomed viewport header text).

- [ ] **Step 2: Implement `state.rs`, `colormap.rs`, `export.rs`, and all 10 locale files**

#### Task 5B: Plugin Entry, Responsive `PlotPainter` Renderer & `SpectrogramView` GPUI Entity (Parallel with Task 5A)

**Files (strictly disjoint from Task 5A):**
- Create/Edit: `crates/plugins/spectrogram/src/lib.rs`
- Create: `crates/plugins/spectrogram/src/render.rs`
- Create: `crates/plugins/spectrogram/src/view.rs`

**Interfaces:**
- Consumes: `state.rs`, `colormap.rs`, `export.rs` contracts from Task 5A, `mm_ui_kit::components::{PlotCanvas, PlotPainter, PlotRect, PlotPoint, PlotScrollEvent, PlotPointerEvent, MonoButton, AlertBanner, EmptyState, compact_select_end}`, `mm_plugin_api::realtime::{analyzer_header, analyzer_config_popover, config_row}`, `mm_plugin_api::HostServices::seek_or_play_track`, `mm_app::AppService::analyze_spectrogram`.
- Produces:
  - `pub fn plugin() -> Rc<dyn Plugin>` (id `"spectrogram"`, `PluginCategory::Analyze`, `IconName::ChartArea`, `default_zone = DockZoneId::Bottom`, `min_size = size(px(220.), px(160.))`, `new_tab_command = Some("open")`, row menu `"inspect"` in `MenuGroup::View`, `order = 20`)
  - `#[cfg(any(test, feature = "test-support"))] pub fn set_export_sink_for_test(...)` (optional thread-local/global sink so UI tests capture exported PNG bytes & default filename without opening native `rfd` dialog).

- [ ] **Step 1: Implement `lib.rs`, `render.rs`, and `view.rs`**

Key spec invariants to enforce:
- `lib.rs`: `"open"` focuses existing `follow == true` tab or opens new one with `spectrogram.tab.following`; `"inspect"` deduplicates via `track_set_key(&dedup_ids(&ids[..MAX_COMPARE_TRACKS]))`, caps at 6 tracks (pushing info toast `spectrogram.toast.maxTracks` when truncated), focuses existing or opens fixed tab; `tab_subject_changed` compares only `follow` and `track_ids`.
- `render.rs`:
  - Pure layout solver `compute_plot_layout(width, height, track_count, lanes_per_track, config)` implementing the 3 width breakpoints (`>= 360px` standard, `240..360px` compact, `< 240px` ultra-narrow hiding colorbar & thinning ticks) and `< 480px` automatic `SideBySide → Stack` fallback.
  - Paints GPU `RenderImage` via `painter.draw_image(clip, viewport.image_rect_for_plot(plot), tex)` — enabling zero-retexture 60fps zoom/pan AND A/B wipe dual-clipping!
  - Draws subtle frequency grid, 16 kHz / 20 kHz dashed reference lines, lower-track Nyquist dashed line in heterogeneous comparison, axis ticks (Linear / Log / Mel), dB colorbar (or `+60 / 0 / -60` in `Diff`), playhead triangle + vertical line when playing, draggable wipe handle, and synchronized hover crosshair.
- `view.rs`:
  - Manages `Vec<TrackSlot>` (metadata, loading progress `0.0..=1.0`, `DecodeCancelToken`, `Result<Arc<SpectrogramData>, String>`, cached `Vec<Arc<RenderImage>>`), plus optional `diff_texture: Option<Arc<RenderImage>>`.
  - Calls `cx.drop_image(old, None)` whenever replacing textures and inside cleanup / `on_release` so zero GPU atlas memory leaks!
  - Never calls `begin_long_task` / `end_long_task`; shows lightweight local progress bar inside the pane while decoding.
  - Subscribes to `HostEvent::{PlayerChanged, LibraryChanged}`; lightweight ~15 Hz playhead refresh ONLY while `status == Playing` and the playing track is displayed in this tab (zero idle ticks otherwise).
  - Full mouse state machine: wipe handle hit (`±12px`) wins over drag/click; drag `> 5px` while zoomed pans without seeking; click `<= 5px` calls `host.services().seek_or_play_track(track_id, clicked_sec, cx)` (left of wipe → A, right of wipe → B, Diff → A); double-click resets `ViewportState`; wheel zooms time (`Shift + wheel` zooms freq).
  - Top-right `⚙` popover via `analyzer_config_popover` with all config controls from spec §5.5 + Reset to Defaults button (`spectrogram-{tab_id}-reset`).
  - Keep every file well under `<= 1200` non-test lines; `.test_support()` before `.track_focus(...)`; zero raw `px(<literal>)` or color literals.

- [ ] **Step 2: Run `mm-plugin-spectrogram` tests & Clippy after both 5A and 5B finish**

Run: `CARGO_BUILD_JOBS=3 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0 cargo test -p mm-plugin-spectrogram && cargo clippy -p mm-plugin-spectrogram --all-targets -- -D warnings`
Expected: PASS (0 warnings).

---

### Task 6: Shell Wiring, Integration Tests, Offscreen Metal Probe, Playground, Docs & Full Verification (Stage 4)

**Files:**
- Modify: `crates/mm-ui/Cargo.toml`
- Modify: `crates/mm-ui/src/plugins/mod.rs`
- Modify: `crates/mm-ui/tests/plugins.rs`
- Create: `crates/mm-ui/tests/plugins/spectrogram.rs`
- Modify: `crates/mm-i18n/src/lib.rs` & `crates/mm-i18n/tests/catalog_snapshot.rs`
- Modify: `crates/mm-ui/src/plugins/tests.rs` (update expected launcher order to include `"spectrogram"` after `"oscilloscope"`)
- Modify: `crates/mm-ui/src/dock/tests.rs` (add `"empty-new-spectrogram"` to launcher list)
- Modify: `crates/mm-ui/src/layout/command_center.rs` (assert `spectrogram` command entry after `oscilloscope`)
- Modify: `crates/mm-ui/src/tests.rs` (add `"spectrogram.name"` to dock `+` keyboard navigation sequence)
- Modify: `crates/mm-ui/examples/playground.rs` (add `--scene spectrogram`)
- Modify: `crates/mm-ui/tests/rendering.rs` (add `spectrogram_renders_heatmap_diff_and_wipe_pixels`)
- Modify: `AGENTS.md` and `README.md`

- [ ] **Step 1: Register `mm-plugin-spectrogram` in `mm-ui`, update `mm-i18n` snapshot and existing 4 plugin-enumeration tests**

- [ ] **Step 2: Write comprehensive plugin UI integration tests in `crates/mm-ui/tests/plugins/spectrogram.rs`**

Tests (using `seed_spectrogram_for_test` so tests run fast, parallel, and deterministic without requiring external FFmpeg):
1. `follow_tab_deduplicates_tracks_now_playing_and_handles_empty_state`
2. `context_menu_inspect_opens_single_multi_and_caps_at_six_tracks`
3. `config_popover_switches_palettes_scales_compare_modes_persists_and_resets`
4. `zoom_pan_double_click_reset_and_click_to_audition_seek_or_play`
5. `rapid_track_change_and_config_updates_stay_consistent`
6. `responsive_layout_audits_cleanly_across_locales_and_narrow_widths` (`en-US`, `zh-Hans`, `ar`; `680px` & `220px`; `assert_no_unexpected_text_overlap` & `assert_within_viewport`)
7. `export_png_button_produces_valid_wysiwyg_png_bytes`

- [ ] **Step 3: Add `--scene spectrogram` to `playground.rs` and `spectrogram_renders_heatmap_diff_and_wipe_pixels` to `rendering.rs`**

Verify real Metal/WGPU offscreen pixels distinguish Spek heatmap vs A−B Diff cyan ultrasonic band vs Mono Light/Dark inversion.

- [ ] **Step 4: Update `AGENTS.md` & `README.md`, format, and run full verification gate**

Run:
```bash
cargo fmt --all && CARGO_BUILD_JOBS=3 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0 bash scripts/guardrails.sh --full
```
Expected: `[guardrails] Full verification suite passed.` (exit code 0, all 9 rules, 5 Clippy gates including Windows, `cargo machete`, `cargo deny`, full `nextest` workspace + `plugins` binary, 21/21 offscreen Metal pixel probes, `rustdoc`, FFmpeg scripts).

- [ ] **Step 5: Commit Project 3 cleanly (no `git push`)**

```bash
git add -A && git commit -m "feat(plugins): add offline Spek-style acoustic spectrogram analyzer plugin"
```
