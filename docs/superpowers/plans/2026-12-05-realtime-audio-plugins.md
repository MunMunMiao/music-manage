# 实时音频分析插件（项目 ②）Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task (parallel waves dispatched to `claude -p --model sonnet --effort xhigh` on disjoint crates, serialized Cargo verification in the shared workspace to protect disk space). Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Build the lock-free zero-allocation real-time audio tap (`mm-audio` / `mm-app`), pure-Rust signal analysis module (`mm-audio::analysis`), shared GPUI vector plotting component (`mm-ui-kit::components::PlotCanvas`), and three autonomous built-in plugins (`mm-plugin-peak-meter`, `mm-plugin-spectrum`, `mm-plugin-oscilloscope`) with per-tab `⚙` popover configuration and 10-locale catalogs.

**Architecture:** `RtOutput::render` pushes fixed-size `TapBlock`s (carrying Pre-fader PCM + per-block `gain` + `generation`) over an `rtrb` SPSC ring only when at least one `AudioTapLease` is active; `AudioTap` drains blocks under a UI-only mutex into a shared 200ms rolling buffer so any number of mounted plugin tabs independently slice Pre- or Post-fader samples and run pure-Rust DSP/FFT (`mm_audio::analysis`). Visuals render through `mm_ui_kit::components::PlotCanvas` (native `paint_quad` / `PathBuilder` / `text_system`) using `mm_core::ThemeTokens` meter palettes and VSync-driven `request_animation_frame()` that halts once settled.

**Tech Stack:** Rust 2024 (`resolver = "3"`), `rtrb` 0.3.6, `gpui-kit` 0.11.0 (`gpui-fast` & `gpui-pre`), `serde`/`serde_json`, `assert_no_alloc`, `cargo-nextest`. Zero new third-party dependencies.

**Spec:** `docs/superpowers/specs/2026-12-05-realtime-audio-plugins-design.md`

## Global Constraints

- Crate DAG (Rule 1): `mm-core` (0) → `mm-audio` (2) → `mm-app` (3) → `mm-ui-kit` (4) → `mm-plugin-api` (5) → `mm-plugin-*` (6) → `mm-ui` (7). Plugins never depend on `mm-ui` or each other, and never dev-depend on `mm-ui`.
- Zero `unsafe` (Rule 2): every new crate `src/lib.rs` declares `#![forbid(unsafe_code)]`; every `Cargo.toml` inherits `[lints] workspace = true` (no `unwrap()`, `panic!()`, `dbg!()`, `todo!()`, `print_stdout`, missing `Debug`, or unreachable `pub`).
- UI hygiene (Rule 3): every production UI module stays `<= 1200` non-test lines; interactive elements call `.test_support()` BEFORE `.track_focus(&handle)`.
- i18n parity (Rule 4): 10 locales (`en-US`, `zh-Hans`, `zh-Hant-HK`, `zh-Hant-TW`, `ja`, `ko`, `ar`, `es`, `fr`, `ru`) with identical keys and placeholders; unique area names (`peakMeter`, `spectrum`, `oscilloscope`).
- Components & tokens (Rules 5 & 9): `gpui_kit::canvas(` lives ONLY inside `crates/mm-ui-kit/src/components/plot_canvas.rs`; raw colour constructors (`rgb`/`rgba`/`hsla`/etc.) live ONLY in `crates/mm-ui-kit/src/theme.rs`; sizes use `mm_ui_kit::theme::metrics::*` or named module `const`s (except `px(0.)` and `±1px` hairlines).
- Real-time audio (Decision #25): `RtOutput::render` / `Voice::render` must perform ZERO heap allocations, ZERO mutex locks, and ZERO blocking, verified by `assert_no_alloc`.
- Build & disk hygiene: always prefix Cargo commands with `CARGO_BUILD_JOBS=3 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0`; run only ONE Cargo invocation at a time in the shared workspace (41 GiB free disk — do NOT spawn separate worktree `target/` dirs).
- Plugin UI tests live in the single `crates/mm-ui/tests/plugins.rs` binary (`tests/plugins/{peak_meter,spectrum,oscilloscope}.rs`); plugin crates expose `test-support` feature forwarded by `mm-ui`.

## Review Focus

1. **Stream reopen / Silent↔CPAL switch** (`Task 2`): rebuilding `RtOutput` replaces the active `rtrb::Consumer` inside `AudioTapHub` so mounted `AudioTapLease` holders keep receiving blocks without losing signal → `tap_survives_stream_replacement_and_clears_stale_history`.
2. **Pre-fader vs Post-fader on mute & seek discontinuity** (`Task 2`): muting (`gain = 0.0`) silences `PostFader` while `PreFader` keeps signal; seeking bumps `generation` and flushes `TapHistory` instead of splicing old and new audio → `pre_and_post_fader_diverge_on_mute_and_seek_resets_history`.
3. **Mono & multi-channel edge cases** (`Task 2`, `Task 4–6`): 1ch mono fed into `MidSide` or `XyVector` yields finite zeros (`Side = 0`, `corr = 0`, zero NaN/panic); 6ch 5.1 inside a narrow `128px` / `240px` pane scales bar widths and lanes with zero overlap → `mono_mid_side_and_xy_never_nan_or_panic`, `six_channel_meter_fits_narrow_pane_without_overlap`.
4. **Corrupted / partial persisted `TabRecord.state`** (`Task 4–6`): malformed or partial JSON falls back cleanly to defaults without panic, and `Reset to Defaults` restores exact defaults → `corrupted_state_json_falls_back_to_defaults`.
5. **Empty Bottom dock vertical overflow with 6 plugins** (`Task 3` & `Task 7`): once `new_tab_entries()` grows from 3 to 6, `empty_dock` in `crates/mm-ui/src/dock/group_view.rs` stays scrollable and unclipped at `240px` and `148px` height → `empty_bottom_dock_scrolls_and_keeps_launchers_accessible`.

## Parallel Execution Schedule

- **Stage 0 (Sequential):** Task 1 (`mm-core` tokens — tiny prerequisite for both audio/UI).
- **Stage 1 (2-way Parallel via Claude CLI `sonnet --effort xhigh`):**
  - Worker 1A: Task 2 (`mm-audio` + `mm-app`)
  - Worker 1B: Task 3 (`mm-ui-kit` + `mm-plugin-api` + `mm-ui/src/dock/group_view.rs`)
  - Coordinator runs Cargo verification & commits after both finish.
- **Stage 2 (3-way Parallel via Claude CLI `sonnet --effort xhigh`):**
  - Worker 2A: Task 4 (`crates/plugins/peak-meter/**` + `crates/mm-ui/tests/plugins/peak_meter.rs`)
  - Worker 2B: Task 5 (`crates/plugins/spectrum/**` + `crates/mm-ui/tests/plugins/spectrum.rs`)
  - Worker 2C: Task 6 (`crates/plugins/oscilloscope/**` + `crates/mm-ui/tests/plugins/oscilloscope.rs`)
- **Stage 3 (Sequential Coordinator Integration):** Task 7 (root/ui `Cargo.toml`, `builtin_plugins()`, `tests/plugins.rs`, `catalog_snapshot.rs`, `playground.rs`, `rendering.rs`, full `scripts/guardrails.sh --full`).

---

### Task 1: `mm-core` Meter Palette Tokens

**Files:**
- Modify: `crates/mm-core/src/tokens.rs`
- Modify: `crates/mm-core/src/lib.rs` (re-export `MeterPaletteChoice`, `MeterPaletteTokens`)

**Interfaces:**
- Consumes: existing `RgbaColor`, `ThemeTokens::{light, dark}` in `crates/mm-core/src/tokens.rs`.
- Produces (exported from `mm_core`):
  - `#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)] #[serde(rename_all = "camelCase")] pub enum MeterPaletteChoice { #[default] Monochrome, Classic, DarkScope }`
  - `#[derive(Debug, Clone, Copy, PartialEq)] pub struct MeterPaletteTokens { pub bg: RgbaColor, pub track: RgbaColor, pub grid: RgbaColor, pub axis: RgbaColor, pub label: RgbaColor, pub level_low: RgbaColor, pub level_mid: RgbaColor, pub level_warn: RgbaColor, pub level_clip: RgbaColor, pub rms_marker: RgbaColor, pub peak_cap: RgbaColor, pub series: [RgbaColor; 6] }`
  - Fields on `ThemeTokens`: `pub meter_mono: MeterPaletteTokens`, `pub meter_classic: MeterPaletteTokens`, `pub meter_dark_scope: MeterPaletteTokens`.
  - Method: `pub const fn meter_palette(&self, choice: MeterPaletteChoice) -> MeterPaletteTokens`.

- [ ] **Step 1: Write failing unit tests in `crates/mm-core/src/tokens.rs`**
  - `meter_palette_tokens_match_theme_and_keep_dark_scope_constant`: asserts `light().meter_palette(Monochrome).bg != dark().meter_palette(Monochrome).bg`, `light().meter_palette(DarkScope) == dark().meter_palette(DarkScope)`, `DarkScope.bg == VIEWER_BACKDROP`, and `MeterPaletteChoice` round-trips camelCase JSON (`"monochrome"`, `"classic"`, `"darkScope"`).
- [ ] **Step 2: Run test to verify failure**
  - Run: `CARGO_BUILD_JOBS=3 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0 cargo test -p mm-core meter_palette`
  - Expected: compile error (`MeterPaletteChoice` not found).
- [ ] **Step 3: Implement `MeterPaletteChoice`, `MeterPaletteTokens`, and `ThemeTokens` fields in `crates/mm-core/src/tokens.rs` and re-export in `crates/mm-core/src/lib.rs`**
  - Keep `Monochrome` high-contrast neutral gray scale with semantic `warn`/`err`, `Classic` green→amber→red + distinct 6-channel series, `DarkScope` fixed `#08090c` backdrop with vivid cyan/green/amber/violet/pink/teal series.
- [ ] **Step 4: Run verification**
  - Run: `CARGO_BUILD_JOBS=3 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0 cargo test -p mm-core && cargo clippy -p mm-core --all-targets -- -D warnings`
  - Expected: PASS, zero warnings.
- [ ] **Step 5: Commit**
  - `git add crates/mm-core && git commit -m "feat(core): add meter palette design tokens for real-time audio plugins"`

---

### Task 2: Real-Time Lock-Free `AudioTap`, `mm-audio::analysis`, and `PlayerTransport::audio_tap()`

**Files:**
- Create: `crates/mm-audio/src/tap.rs`
- Create: `crates/mm-audio/src/analysis.rs`
- Modify: `crates/mm-audio/Cargo.toml` (add `[features] test-support = []`)
- Modify: `crates/mm-audio/src/lib.rs` (export `analysis` and `tap` public types)
- Modify: `crates/mm-audio/src/player/render.rs`, `output.rs`, `engine.rs`, `mod.rs`
- Modify: `crates/mm-audio/src/player/tests/realtime.rs`
- Modify: `crates/mm-app/Cargo.toml` (`test-support = ["mm-audio/test-support"]`)
- Modify: `crates/mm-app/src/transport.rs`, `crates/mm-app/src/tests/narrow_api.rs`

**Interfaces:**
- Consumes: `rtrb`, `RtOutput`, `Voice::render`, `DspStage::pending()`, `PlayerTransport`.
- Produces (`mm_audio::tap` re-exported at `mm_audio::*`):
  - `pub const TAP_BLOCK_SAMPLES: usize = 1024;`
  - `#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)] #[serde(rename_all = "camelCase")] pub enum TapPoint { #[default] PreFader, PostFader }`
  - `#[derive(Debug, Clone, Default)] pub struct AudioTapSnapshot { pub samples: Vec<f32>, pub channels: usize, pub sample_rate: u32, pub generation: u64, pub signal_active: bool, pub seq: u64 }`
  - `#[derive(Debug, Clone)] pub struct AudioTap` with:
    - `pub fn subscribe(&self) -> AudioTapLease` (RAII `AtomicUsize` increment/decrement)
    - `pub fn is_signal_active(&self) -> bool`
    - `pub fn read_snapshot(&self, point: TapPoint, max_frames: usize, out: &mut AudioTapSnapshot)`
    - `#[cfg(any(test, feature = "test-support"))] pub fn inject_test_samples(&self, samples: &[f32], channels: usize, sample_rate: u32, gain: f32, generation: u64, signal_active: bool)`
  - `#[derive(Debug)] pub struct AudioTapLease` (Drop decrements active consumer count)
  - `AudioPlayer::audio_tap(&self) -> AudioTap` and `mm_app::PlayerTransport::audio_tap(&self) -> mm_audio::AudioTap`.
- Produces (`mm_audio::analysis`):
  - `#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)] #[serde(rename_all = "camelCase")] pub enum ChannelMode { #[default] All, StereoLr, MonoMix, MidSide }`
  - `pub fn channel_labels(channels: usize, mode: ChannelMode) -> Vec<&'static str>`
  - `pub fn extract_channel_frames(interleaved: &[f32], channels: usize, mode: ChannelMode, out: &mut Vec<Vec<f32>>)`
  - `pub fn linear_to_dbfs(linear: f32, floor_db: f32) -> f32`
  - `pub fn freq_to_note(hz: f32) -> Option<String>`
  - `pub fn stereo_correlation(left: &[f32], right: &[f32]) -> f32`
  - `PeakMeterEngine` (`#[derive(Debug)]`): `PeakHoldMode::{Off, Hold1_5s, Hold3s, Infinite}`, `FalloffSpeed::{Fast, Medium, Slow}`, `PeakChannelState { pub peak_db: f32, pub rms_db: f32, pub hold_db: f32, pub clipped: bool }`, methods `update(&mut self, channels: &[Vec<f32>], active: bool, dt_secs: f32, floor_db: f32, hold: PeakHoldMode, falloff: FalloffSpeed)`, `reset_hold_and_clip(&mut self)`, `channels(&self) -> &[PeakChannelState]`, `is_settled(&self, active: bool, floor_db: f32) -> bool`.
  - `SpectrumAnalyzer` (`#[derive(Debug)]`): `WindowKind::{Hann, BlackmanHarris}`, `FreqScale::{Log, Linear}`, `SpectrumSlope::{Flat0, Pink3, Master4_5}`, `SpectrumPeakMode::{Off, Decay, Infinite}`, `SpectrumConfig { pub fft_size: usize, pub bands: usize, pub window: WindowKind, pub scale: FreqScale, pub floor_db: f32, pub slope: SpectrumSlope, pub smoothing: FalloffSpeed, pub peak_mode: SpectrumPeakMode }`, `SpectrumSeries { pub levels: Vec<f32>, pub caps: Vec<f32> }` (normalized `0.0..=1.0`), methods `update(&mut self, channels: &[Vec<f32>], sample_rate: u32, active: bool, dt_secs: f32, cfg: SpectrumConfig)`, `series(&self) -> &[SpectrumSeries]`, `reset_peaks(&mut self)`, `is_settled(&self, active: bool) -> bool`, `bin_norm_to_freq(norm: f32, sample_rate: u32, scale: FreqScale) -> f32`, `freq_to_norm(hz: f32, sample_rate: u32, scale: FreqScale) -> f32`.
  - `OscilloscopeAnalyzer` (`#[derive(Debug)]`): `TriggerMode::{Rising, Falling, FreeRun}`, `TrailLevel::{Off, Light, Heavy}`, `OscilloscopeFrame { pub channels: Vec<Vec<f32>>, pub correlation: f32 }`, methods `update(&mut self, channels: &[Vec<f32>], sample_rate: u32, time_window_ms: u32, trigger: TriggerMode, trail: TrailLevel, max_points: usize, active: bool)`, `trails(&self) -> &[OscilloscopeFrame]`, `latest_correlation(&self) -> f32`, `clear(&mut self)`, `is_settled(&self, active: bool) -> bool`.

- [ ] **Step 1: Write failing tests in `crates/mm-audio/src/tap.rs`, `analysis.rs`, `player/tests/realtime.rs`, and `crates/mm-app/src/tests/narrow_api.rs`**
  - `tap_skips_when_no_consumers_and_delivers_when_subscribed`
  - `pre_and_post_fader_diverge_on_mute_and_seek_resets_history`
  - `tap_survives_stream_replacement_and_clears_stale_history`
  - `realtime.rs`: `active_audio_tap_performs_zero_allocations_in_rt_render` (inside `assert_no_alloc`, drive playback, volume change, EQ update, seek, and silence with a live `AudioTapLease` held)
  - `analysis.rs`: `fft_detects_1khz_sine_peak_and_hann_amplitude`, `mono_mid_side_and_xy_never_nan_or_panic`, `stereo_correlation_in_phase_out_of_phase_and_orthogonal`, `peak_meter_ballistics_clip_reset_and_settle`, `oscilloscope_rising_trigger_stabilizes_sine_phase`, `freq_to_note_maps_a4_and_c4`
  - `narrow_api.rs`: `transport_exposes_audio_tap_without_engine_handle`
- [ ] **Step 2: Implement `crates/mm-audio/src/tap.rs` and wire into `player/{render,output,engine,mod}.rs`**
  - `AudioTapHub` owns `active_consumers: Arc<AtomicUsize>`, `signal_active: Arc<AtomicBool>`, `stream_seq: AtomicU64`, and non-RT `Mutex<TapHubState>` storing active `Option<rtrb::Consumer<TapBlock>>` + 200ms rolling `VecDeque`/ring history (capped at `16_384` frames) for both Pre-fader and Post-fader samples.
  - `rt_output(tap_hub: Option<&Arc<AudioTapHub>>)` (or `rt_output_with_tap`) constructs `rtrb::RingBuffer::new(32)` and installs `Consumer` into `TapHubState`, passing `TapWriter` into `RtOutput`.
  - In `Voice::render`: when `active_consumers.load(Relaxed) > 0`, pack `DspStage::pending()[..take]` into `TapBlock`s (whole frames, clamping channels > 8 only if exceeding block size) with current `gain` and `(stream_seq << 32) ^ voice_gen`, calling `producer.push(block)` (ignore `PushError::Full`). Set `signal_active` false when paused/ended/empty voice.
- [ ] **Step 3: Implement `crates/mm-audio/src/analysis.rs`**
  - Pure-Rust in-place iterative radix-2 Cooley-Tukey FFT (`#![forbid(unsafe_code)]`, bit-reversal permutation + twiddle loop; pre-allocated scratch buffers inside `SpectrumAnalyzer`).
  - Full implementations of `PeakMeterEngine`, `SpectrumAnalyzer`, `OscilloscopeAnalyzer`, `extract_channel_frames`, `channel_labels`, `stereo_correlation`, `freq_to_note`, `linear_to_dbfs`.
- [ ] **Step 4: Wire `mm-app::PlayerTransport::audio_tap()` & `test-support` feature forwarding**
- [ ] **Step 5: Run verification**
  - Run: `CARGO_BUILD_JOBS=3 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0 cargo test -p mm-audio -p mm-app --features mm-app/test-support -- --test-threads=3`
  - Run: `CARGO_BUILD_JOBS=3 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0 cargo clippy -p mm-audio -p mm-app --all-targets -- -D warnings`
  - Expected: PASS (including `assert_no_alloc` realtime test).

---

### Task 3: `mm-ui-kit` `PlotCanvas` & Theme Projection + `mm-plugin-api::realtime` + `empty_dock` Fix

**Files:**
- Modify: `crates/mm-ui-kit/src/theme.rs` (project `MeterPaletteTokens` → `MeterPalette` with `Hsla` fields + `MonoTheme::meter_palette`)
- Create: `crates/mm-ui-kit/src/components/plot_canvas.rs`
- Modify: `crates/mm-ui-kit/src/components/mod.rs` (export `PlotCanvas`, `PlotPainter`, `PlotTextAlign`, `PlotRect`, `PlotPoint`)
- Create: `crates/mm-plugin-api/src/realtime.rs`
- Modify: `crates/mm-plugin-api/src/lib.rs` (export `pub mod realtime;`)
- Modify: `crates/mm-ui/src/dock/group_view.rs:785-865` (make `empty_dock` scrollable / compact so 6+ plugins never clip)
- Modify: `crates/mm-ui/src/dock/tests.rs` (add `empty_bottom_dock_scrolls_and_keeps_launchers_accessible`)

**Interfaces:**
- Consumes: Task 1 (`mm_core::MeterPaletteChoice`, `MeterPaletteTokens`, `ThemeTokens::meter_palette`), `AnchoredPopover`, `MonoButton`, `compact_select`, `gpui_kit::canvas`, `PathBuilder`, `window.paint_quad`, `window.paint_path`, `window.text_system()`.
- Produces (`mm_ui_kit::theme`):
  - `#[derive(Debug, Clone, Copy)] pub struct MeterPalette { pub bg: Hsla, pub track: Hsla, pub grid: Hsla, pub axis: Hsla, pub label: Hsla, pub level_low: Hsla, pub level_mid: Hsla, pub level_warn: Hsla, pub level_clip: Hsla, pub rms_marker: Hsla, pub peak_cap: Hsla, pub series: [Hsla; 6] }`
  - `MonoTheme::meter_palette(&self, choice: MeterPaletteChoice) -> MeterPalette`
- Produces (`mm_ui_kit::components::plot_canvas`):
  - `#[derive(Debug, Clone, Copy)] pub struct PlotPoint { pub x: f32, pub y: f32 }`
  - `#[derive(Debug, Clone, Copy)] pub struct PlotRect { pub x: f32, pub y: f32, pub w: f32, pub h: f32 }`
  - `#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum PlotTextAlign { Left, Center, Right }`
  - `pub struct PlotPainter<'a>` wrapping `(Bounds<Pixels>, &'a mut Window, &'a mut App)` with:
    - `pub fn size(&self) -> (f32, f32)`
    - `pub fn fill_rect(&mut self, rect: PlotRect, color: Hsla)`
    - `pub fn fill_vertical_gradient(&mut self, rect: PlotRect, bottom: Hsla, top: Hsla)` and `pub fn fill_horizontal_gradient(&mut self, rect: PlotRect, left: Hsla, right: Hsla)` (segmented or GPUI `linear_gradient` quads)
    - `pub fn stroke_line(&mut self, a: PlotPoint, b: PlotPoint, width: f32, color: Hsla)`
    - `pub fn stroke_dashed_line(&mut self, a: PlotPoint, b: PlotPoint, width: f32, dash: f32, gap: f32, color: Hsla)`
    - `pub fn stroke_polyline(&mut self, points: &[PlotPoint], width: f32, color: Hsla)`
    - `pub fn fill_polygon(&mut self, points: &[PlotPoint], color: Hsla)`
    - `pub fn stroke_circle(&mut self, center: PlotPoint, radius: f32, width: f32, color: Hsla)`
    - `pub fn draw_text(&mut self, pos: PlotPoint, text: &str, font_size: Pixels, color: Hsla, align: PlotTextAlign)`
  - `pub struct PlotCanvas` builder: `PlotCanvas::new(id, paint_fn)` + `.a11y_label(SharedString)` + `.on_click(cb)` + `.on_hover(cb: impl Fn(Option<PlotPoint>, &mut Window, &mut App))` + `.bg(Hsla)` + `IntoElement` (strictly calls `.test_support()` before any focus tracking, clips inside `with_content_mask`).
- Produces (`mm_plugin_api::realtime`):
  - `pub fn analyzer_header(id: impl Into<ElementId>, readout: impl Into<SharedString>, readout_id: impl Into<ElementId>, trailing: Option<AnyElement>, config_btn_id: impl Into<ElementId>, config_label: impl Into<SharedString>, config_open: bool, on_toggle_config: impl Fn(&mut Window, &mut App) + 'static, theme: &MonoTheme, cx: &App) -> Div`
  - `pub fn analyzer_config_popover(popover_id: impl Into<ElementId>, anchor_id: impl Into<ElementId>, title: impl Into<SharedString>, reset_id: impl Into<ElementId>, reset_label: impl Into<SharedString>, on_reset: impl Fn(&mut Window, &mut App) + 'static, on_close: impl Fn(&mut Window, &mut App) + 'static, rows: Vec<AnyElement>, theme: &MonoTheme, cx: &App) -> AnyElement`
  - `pub fn config_row(label: impl Into<SharedString>, control: impl IntoElement, theme: &MonoTheme, cx: &App) -> AnyElement`
  - `pub fn schedule_realtime_frame(keep_animating: bool, window: &mut Window)`: calls `window.request_animation_frame()` only when `keep_animating` is true.

- [ ] **Step 1: Write failing tests**
  - `crates/mm-ui-kit/src/components/plot_canvas.rs`: unit tests for coordinate clamping, dashed-line segment count, and `MonoTheme::meter_palette` projection.
  - `crates/mm-ui/src/dock/tests.rs`: `empty_bottom_dock_scrolls_and_keeps_launchers_accessible` (asserts bottom dock at `148px` & `240px` keeps empty container scrollable and no text overlap).
- [ ] **Step 2: Implement `MeterPalette` in `crates/mm-ui-kit/src/theme.rs` and `PlotCanvas` in `crates/mm-ui-kit/src/components/plot_canvas.rs`**
  - Verify `PlotCanvas` obeys Rule 5 (lives in `crates/mm-ui-kit/src/components/`) and Rule 9 (zero raw color constructors, zero raw `px(<literal>)` outside named consts/hairlines).
- [ ] **Step 3: Implement `crates/mm-plugin-api/src/realtime.rs`**
  - Reuse `AnchoredPopover`, `MonoButton`, `metrics::*`, `MonoTheme`. Handle RTL cleanly (`flex_row_dir(cx)`, `text_start(cx)`).
- [ ] **Step 4: Fix `empty_dock` in `crates/mm-ui/src/dock/group_view.rs`**
  - Wrap the launcher stack in a vertical scroll container (`overflow_y_scroll()` with `justify_start()` when overflowing or `min_h_full()` flex wrapper so small lists stay visually centered while 6+ entries scroll cleanly without clipping top/bottom buttons).
- [ ] **Step 5: Run verification**
  - Run: `CARGO_BUILD_JOBS=3 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0 cargo test -p mm-ui-kit -p mm-plugin-api -- --test-threads=3`
  - Run: `CARGO_BUILD_JOBS=3 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0 cargo test -p mm-ui --lib empty_bottom_dock -- --test-threads=3`
  - Run: `bash scripts/guardrails.sh`
  - Expected: PASS, Rules 1–9 green.

---

### Task 4: Peak Meter Plugin Crate (`mm-plugin-peak-meter`)

**Files:**
- Create: `crates/plugins/peak-meter/Cargo.toml` (`[lints] workspace = true`, `[features] test-support = []`)
- Create: `crates/plugins/peak-meter/src/{lib.rs,state.rs,view.rs,render.rs}`
- Create: `crates/plugins/peak-meter/messages/peakMeter.{en-US,zh-Hans,zh-Hant-HK,zh-Hant-TW,ja,ko,ar,es,fr,ru}.json`
- Create: `crates/mm-ui/tests/plugins/peak_meter.rs`

**Interfaces:**
- Consumes: Task 1–3 (`AudioTap`, `AudioTapLease`, `TapPoint`, `PeakMeterEngine`, `ChannelMode`, `MeterPaletteChoice`, `PlotCanvas`, `analyzer_header`, `analyzer_config_popover`, `schedule_realtime_frame`).
- Produces:
  - `pub fn plugin() -> Rc<dyn Plugin>` (id `"peak-meter"`, `name_key: "peakMeter.name"`, `icon: IconName::ChartNoAxesColumn`, `category: PluginCategory::Analyze`, `new_tab_command: Some("open")`, `default_zone: DockZoneId::Right`, `min_size: (SPACE_32 * 4., SPACE_32 * 5.)`, `menu_items: vec![]`, `commands: [open]`, `settings_pages: vec![]`).
  - `PeakMeterState` (`#[serde(default)]`): `palette`, `tap_point`, `bar_style: MeterBarStyle::{Smooth, SegmentedLed}`, `range_db: i32` (`48|60|72|90`, default `60`), `channel_mode`, `peak_hold`, `falloff`, `orientation: MeterOrientation::{Auto, Vertical, Horizontal}`, `show_rms: bool` (`true`), `show_ticks: bool` (`true`).
  - Multi-instance `run_command("open")`: always opens a fresh tab with `PeakMeterState::default()`.
  - Responsive `render.rs`: scales bar width/gap continuously by `(avail_dim, channel_count)` down to min `6px` bar / `2px` gap; switches horizontal when `Auto` & `w > h * 1.15`; hides tick numerals when tight; displays subtle idle hint on zero baseline when `!active && settled`; clicking canvas or `peak-meter-{tab_id}-clip` resets peak hold & clip latch.
  - Stable IDs: `peak-meter-{tab_id}`, `peak-meter-{tab_id}-canvas`, `peak-meter-{tab_id}-readout`, `peak-meter-{tab_id}-clip`, `peak-meter-{tab_id}-config-btn`, `peak-meter-{tab_id}-config-popover`, `peak-meter-{tab_id}-reset`.
  - Under `#[cfg(any(test, feature = "test-support"))]`: expose `pub mod test_support` with `PeakMeterView` and `step_for_test(&mut self, dt_secs: f32, cx: &mut Context<Self>) -> bool` (returns `keep_animating`) + `is_clipped(&self) -> bool`.

- [ ] **Step 1: Write pure unit tests in `crates/plugins/peak-meter/src/state.rs` & UI tests in `crates/mm-ui/tests/plugins/peak_meter.rs`**
  - Pure tests: `corrupted_state_json_falls_back_to_defaults`, `reset_matches_default_state`, `responsive_bar_geometry_never_overflows_128px_for_6ch`.
  - UI tests: `opens_multiple_independent_peak_meter_tabs_and_absent_from_row_menu`, `config_popover_updates_tab_state_and_reset_restores_defaults`, `injected_clip_signal_latches_and_click_resets_and_settles_to_idle`, `six_channel_meter_fits_narrow_pane_without_overlap` (en-US + ar RTL).
- [ ] **Step 2: Implement `crates/plugins/peak-meter/` (`lib.rs`, `state.rs`, `view.rs`, `render.rs`) and all 10 `messages/peakMeter.*.json` catalogs**
  - Ensure `#![forbid(unsafe_code)]`, every module `<= 1200` lines, `.test_support()` before `.track_focus()`, zero raw colors/sizes.
- [ ] **Step 3: Leave Cargo/shell wiring to Task 7** (or run pure `cargo test -p mm-plugin-peak-meter` once workspace dependency is registered).

---

### Task 5: Spectrum Plugin Crate (`mm-plugin-spectrum`)

**Files:**
- Create: `crates/plugins/spectrum/Cargo.toml` (`[lints] workspace = true`, `[features] test-support = []`)
- Create: `crates/plugins/spectrum/src/{lib.rs,state.rs,view.rs,render.rs}`
- Create: `crates/plugins/spectrum/messages/spectrum.{en-US,zh-Hans,zh-Hant-HK,zh-Hant-TW,ja,ko,ar,es,fr,ru}.json`
- Create: `crates/mm-ui/tests/plugins/spectrum.rs`

**Interfaces:**
- Consumes: Task 1–3 (`AudioTap`, `AudioTapLease`, `TapPoint`, `SpectrumAnalyzer`, `ChannelMode`, `FreqScale`, `WindowKind`, `SpectrumSlope`, `SpectrumPeakMode`, `FalloffSpeed`, `freq_to_note`, `MeterPaletteChoice`, `PlotCanvas`, `analyzer_header`, `analyzer_config_popover`, `schedule_realtime_frame`).
- Produces:
  - `pub fn plugin() -> Rc<dyn Plugin>` (id `"spectrum"`, `name_key: "spectrum.name"`, `icon: IconName::AudioLines`, `category: PluginCategory::Analyze`, `new_tab_command: Some("open")`, `default_zone: DockZoneId::Bottom`, `min_size: (SPACE_32 * 6., SPACE_32 * 4.)`, `menu_items: vec![]`, `commands: [open]`, `settings_pages: vec![]`).
  - `SpectrumState` (`#[serde(default)]`): `palette`, `tap_point`, `display_mode: SpectrumDisplayMode::{Bars, Curve, SegmentedLed}`, `band_count: u16` (`16|32|64|128`, default `64`), `channel_mode` (default `MonoMix`), `freq_scale` (`Log` default), `fft_size: u16` (`1024|2048|4096|8192`, default `2048`), `window_kind` (`Hann`), `range_db: i32` (`60|72|90|120`, default `90`), `slope` (`Flat0`), `smoothing` (`Medium`), `peak_hold` (`Decay`), `show_grid: bool` (`true`).
  - Multi-instance `run_command("open")`: always opens a fresh tab with `SpectrumState::default()`.
  - Responsive `render.rs`: bar/gap width auto-scales to `(plot_width, band_count)` (drops gap when `bw < 3px`); frequency axis always left-low to right-high even in RTL; sparse Hz/dB tick labels when pane is small; hover crosshair updates `spectrum-{tab_id}-readout` with `Hz · Note · dB`!
  - Stable IDs: `spectrum-{tab_id}`, `spectrum-{tab_id}-canvas`, `spectrum-{tab_id}-readout`, `spectrum-{tab_id}-config-btn`, `spectrum-{tab_id}-config-popover`, `spectrum-{tab_id}-reset`.
  - Under `#[cfg(any(test, feature = "test-support"))]`: expose `pub mod test_support` with `SpectrumView` and `step_for_test(&mut self, dt_secs: f32, cx: &mut Context<Self>) -> bool` + `peak_band_index(&self) -> Option<usize>`.

- [ ] **Step 1: Write pure unit tests in `crates/plugins/spectrum/src/state.rs` & UI tests in `crates/mm-ui/tests/plugins/spectrum.rs`**
  - Pure tests: `corrupted_state_json_falls_back_to_defaults`, `band_and_fft_clamping_sanitizes_invalid_numbers`.
  - UI tests: `opens_multiple_spectrum_tabs_with_independent_band_counts_and_modes`, `config_popover_updates_state_and_reset_restores_defaults`, `injected_1khz_sine_lights_spectrum_and_settles_on_stop`, `spectrum_layout_holds_in_rtl_and_narrow_pane`.
- [ ] **Step 2: Implement `crates/plugins/spectrum/` (`lib.rs`, `state.rs`, `view.rs`, `render.rs`) and all 10 `messages/spectrum.*.json` catalogs**
  - Ensure `#![forbid(unsafe_code)]`, every module `<= 1200` lines, `.test_support()` before `.track_focus()`, zero raw colors/sizes.

---

### Task 6: Oscilloscope Plugin Crate (`mm-plugin-oscilloscope`)

**Files:**
- Create: `crates/plugins/oscilloscope/Cargo.toml` (`[lints] workspace = true`, `[features] test-support = []`)
- Create: `crates/plugins/oscilloscope/src/{lib.rs,state.rs,view.rs,render.rs}`
- Create: `crates/plugins/oscilloscope/messages/oscilloscope.{en-US,zh-Hans,zh-Hant-HK,zh-Hant-TW,ja,ko,ar,es,fr,ru}.json`
- Create: `crates/mm-ui/tests/plugins/oscilloscope.rs`

**Interfaces:**
- Consumes: Task 1–3 (`AudioTap`, `AudioTapLease`, `TapPoint`, `OscilloscopeAnalyzer`, `ChannelMode`, `TriggerMode`, `TrailLevel`, `MeterPaletteChoice`, `PlotCanvas`, `analyzer_header`, `analyzer_config_popover`, `schedule_realtime_frame`).
- Produces:
  - `pub fn plugin() -> Rc<dyn Plugin>` (id `"oscilloscope"`, `name_key: "oscilloscope.name"`, `icon: IconName::Activity`, `category: PluginCategory::Analyze`, `new_tab_command: Some("open")`, `default_zone: DockZoneId::Bottom`, `min_size: (SPACE_32 * 6., SPACE_32 * 4.)`, `menu_items: vec![]`, `commands: [open]`, `settings_pages: vec![]`).
  - `OscilloscopeState` (`#[serde(default)]`): `palette`, `tap_point`, `view_mode: ScopeViewMode::{Overlay, Split, XyVector}`, `channel_mode` (`All`), `trigger` (`Rising`), `time_window_ms: u32` (`5|10|20|50|100`, default `20`), `vertical_gain: u8` (`1|2|4`, default `1`), `line_width: ScopeLineWidth::{Thin, Medium, Thick}` (`Medium`), `trail` (`Light`), `show_grid: bool` (`true`).
  - Multi-instance `run_command("open")`: always opens a fresh tab with `OscilloscopeState::default()`.
  - Responsive `render.rs`: Overlay draws all selected channels on shared time axis (always left-to-right even in RTL); Split divides vertical space cleanly across active channels (supports 1ch/2ch/6ch/8ch); `XyVector` draws 45°-rotated Mid/Side Lissajous circle sized by `min(w, h)` plus bottom `-1..+1` stereo correlation bar (red when `< 0`); persistence trails fade alpha smoothly across stored frames.
  - Stable IDs: `oscilloscope-{tab_id}`, `oscilloscope-{tab_id}-canvas`, `oscilloscope-{tab_id}-readout`, `oscilloscope-{tab_id}-config-btn`, `oscilloscope-{tab_id}-config-popover`, `oscilloscope-{tab_id}-reset`.
  - Under `#[cfg(any(test, feature = "test-support"))]`: expose `pub mod test_support` with `OscilloscopeView` and `step_for_test(&mut self, cx: &mut Context<Self>) -> bool` + `latest_correlation(&self) -> f32`.

- [ ] **Step 1: Write pure unit tests in `crates/plugins/oscilloscope/src/state.rs` & UI tests in `crates/mm-ui/tests/plugins/oscilloscope.rs`**
  - Pure tests: `corrupted_state_json_falls_back_to_defaults`, `time_window_and_gain_clamping`.
  - UI tests: `opens_overlay_and_xy_tabs_side_by_side_independently`, `config_popover_updates_state_and_reset_restores_defaults`, `xy_mode_reports_out_of_phase_correlation_and_handles_mono`, `oscilloscope_split_six_channel_fits_rtl_and_narrow_pane`.
- [ ] **Step 2: Implement `crates/plugins/oscilloscope/` (`lib.rs`, `state.rs`, `view.rs`, `render.rs`) and all 10 `messages/oscilloscope.*.json` catalogs**
  - Ensure `#![forbid(unsafe_code)]`, every module `<= 1200` lines, `.test_support()` before `.track_focus()`, zero raw colors/sizes.

---

### Task 7: Shell Wiring, i18n Snapshot, Offscreen Pixel Probe & Full Guardrails

**Files:**
- Modify: `Cargo.toml` (`[workspace.dependencies]` add `mm-plugin-peak-meter`, `mm-plugin-spectrum`, `mm-plugin-oscilloscope`)
- Modify: `crates/mm-ui/Cargo.toml` (dependencies + `test-support` forwarding)
- Modify: `crates/mm-ui/src/plugins/mod.rs` (`builtin_plugins()` add 3 entries)
- Modify: `crates/mm-ui/tests/plugins.rs` (add `peak_meter`, `spectrum`, `oscilloscope` modules)
- Modify: `crates/mm-i18n/tests/catalog_snapshot.rs` (update expected snapshot with `oscilloscope`, `peakMeter`, `spectrum` counts)
- Modify: `crates/mm-ui/examples/playground.rs` (add `realtime-analyzers` scene showing all 3 plugins with seeded synthetic signal)
- Modify: `crates/mm-ui/tests/rendering.rs` (add offscreen Metal/WGPU pixel probe asserting `PlotCanvas` renders visible meter/spectrum/scope pixels in both light/dark & `DarkScope`)
- Modify: `AGENTS.md`, `README.md` (briefly mention the 3 new compiled-in analysis plugins alongside the existing 4)

**Interfaces:**
- Consumes: Tasks 1–6.
- Produces: complete compiled-in registration and green full CI gate.

- [ ] **Step 1: Wire the three plugin crates into `Cargo.toml`, `crates/mm-ui/Cargo.toml`, `builtin_plugins()`, and `crates/mm-ui/tests/plugins.rs`**
- [ ] **Step 2: Update `crates/mm-i18n/tests/catalog_snapshot.rs` and run i18n + plugin unit tests**
  - Run: `CARGO_BUILD_JOBS=3 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0 cargo test -p mm-i18n -p mm-plugin-peak-meter -p mm-plugin-spectrum -p mm-plugin-oscilloscope -- --test-threads=3`
  - Expected: PASS.
- [ ] **Step 3: Run shared `plugins` integration test binary**
  - Run: `CARGO_BUILD_JOBS=3 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0 cargo nextest run -p mm-ui -j 3 --features test-support -E 'binary(=plugins)'`
  - Expected: PASS (all existing + new `peak_meter::`, `spectrum::`, `oscilloscope::` tests).
- [ ] **Step 4: Add `playground.rs` scene + `rendering.rs` offscreen pixel probe and run rendering tests**
  - Run: `CARGO_BUILD_JOBS=3 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0 cargo test -p mm-ui --features test-support --test rendering`
  - Expected: PASS.
- [ ] **Step 5: Run full guardrails gate**
  - Run: `CARGO_BUILD_JOBS=3 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0 bash scripts/guardrails.sh --full`
  - Expected: PASS (Rules 1–9, rustfmt, actionlint, Clippy across all profiles & Windows target, cargo machete, cargo deny, nextest, plugins binary, rendering, rustdoc, FFmpeg scripts).
- [ ] **Step 6: Final commit**
  - `git add -A Cargo.toml Cargo.lock crates messages docs AGENTS.md README.md`
  - `git commit -m "feat(plugins): add real-time audio tap and peak-meter, spectrum, oscilloscope plugins"`
