# 实时音频分析插件：无锁采样通道 + 峰值计 / 光谱 / 示波器（项目 2/4）

> 日期：2026-12-05
> 状态：待确认
> 范围：实时音频导出通道（`mm-audio` / `mm-app`）、纯 Rust 信号分析库、统一矢量绘图底座（`mm-ui-kit`）、三个内置分析插件（`peak-meter`、`spectrum`、`oscilloscope`）
> 前置项目：① 内置插件化与停靠区分割（已完成，见 `docs/superpowers/specs/2026-12-03-builtin-plugins-design.md`）
> 后续项目：③ 声学频谱分析仪（Spek 式，将复用本文的 `mm-audio::analysis` 与 `PlotCanvas`），④ 歌词查看器 / 编辑器

---

## 1. 为什么做

项目 ① 已经建立了内置插件框架、VS Code 式停靠区分割和 `PluginCategory::Analyze` 分类，但目前没有任何实时音频监测工具。用户在播放、调校 EQ、检查音源动态范围或相位问题时，需要能直接常驻停靠区的实时仪表：

- **峰值计（Peak Meter）**：实时监控各声道峰值、RMS 响度与削波（clipping）。
- **光谱（Spectrum）**：实时观察各频段能量分布、高频衰减或低频驻波。
- **示波器（Oscilloscope）**：实时查看时域波形、多声道分轨与立体声相位（X-Y 矢量图与相位相关性）。

同时，这三个插件需要沉淀两块可复用底座——`mm-audio` 的无锁实时采样导出与纯 Rust 信号分析函数，以及 `mm-ui-kit` 的统一矢量绘图组件——为项目 ③（Spek 式声学频谱分析仪）铺路。

---

## 2. 目标、非目标、反目标

**目标**

1. 在严格遵守实时音频回调零分配、零锁、零阻塞（决策 #25）的前提下，从 `mm-audio` 导出实时多声道 PCM 采样，同时支持音量前（Pre-fader）与音量后（Post-fader）视图。
2. 三个工具分别作为独立的 Tier 6 workspace 插件 crate（`crates/plugins/{peak-meter,spectrum,oscilloscope}`），归入 `PluginCategory::Analyze`，只随播放输出运行，不注册曲库右键菜单。
3. **高度自治与可配置**：每个插件标签拥有独立、丰富的专业配置（配色方案、频段数量、声道模式、量程、触发方式等），自带合理默认值，面板右上角通过 `⚙` 锚定弹层即时调节并支持一键**「还原默认」**；配置保存在标签自身的 `TabRecord.state` 中，支持同一插件开启多个并排标签使用不同配置（例如左侧时域示波 + 右侧 X-Y 相位图）。
4. 原生支持多声道音频设备输出（1ch 单声道、2ch 立体声、5.1 / 7.1 环绕声卡等按设备声道数自动展开，也允许合并或仅看 L/R）。
5. 在 `mm-ui-kit` 中提供统一矢量绘图组件 `PlotCanvas`，满足 Rule 5 与 Rule 9，供本项目与项目 ③ 复用。
6. 暂停/停止时平滑衰减归零；静止后自动停止动画帧调度，零空闲 CPU/GPU 占用；无活跃实时插件挂载时，音频回调跳过采样拷贝，零额外开销。

**非目标（本项目不做）**

- 离线整曲解码与静态声谱图（Spek 式，归项目 ③）。
- 歌词查看器 / 编辑器（归项目 ④）。
- 在「设置窗口」中新增全局实时分析设置页（用户选定方案 A：配置留在各面板右上角 `⚙` 弹层按标签自治）。
- 改变音频解码器向设备声道数下混的策略（例如在 2ch 耳机上播放 5.1 文件时，feeder 仍按设备输出 2ch，实时分析通道反映实际送往设备回调的声道数）。
- 引入带自定义 `build.rs` 的新第三方 FFT / DSP 依赖（遵守 `deny.toml` 的 build-script 白名单）。
- LUFS 响度计 / ITU-R BS.1770 积分响度（当前峰值计覆盖 Peak + RMS + 削波，避免把第一版范围扩大到独立响度计标准）。

**反目标（做到了也算失败）**

- `RtOutput::render` 在启用实时采样通道后出现任何堆分配、互斥锁或阻塞（必须由 `assert_no_alloc` 单元测试证明）。
- 插件 crate 直接调用 `gpui_kit::canvas(` 或构造原始颜色（`rgb`/`hsla` 等），绕过 Rule 5 或 Rule 9。
- 无任何实时插件打开时，音频回调仍做全量采样拷贝；或停止播放、仪表已归零后仍持续 60fps 刷新窗口。
- 注册三个新插件的业务接入需要改动外壳超过 `crates/mm-ui/Cargo.toml` 依赖转发与 `builtin_plugins()` 注册清单（不含修复外壳原本仅容纳 3 个插件时的 `empty_dock` 纵向溢出缺陷）。

---

## 3. 仓库约束

- **DAG 层级（Rule 1）**：`mm-core` (0) → `mm-audio` (2) → `mm-app` (3) → `mm-ui-kit` (4) → `mm-plugin-api` (5) → `mm-plugin-*` (6) → `mm-ui` (7)。插件不得依赖 `mm-ui` 或其他插件，可使用 `mm-audio` 的公开类型与纯函数，运行期数据访问经由 `AppService::transport()`（决策 #30）。
- **零 `unsafe`（Rule 2）**：所有新增 crate 与模块顶层声明 `#![forbid(unsafe_code)]`，并继承 `[lints] workspace = true`（禁止 `unwrap()`、`panic!()`、`dbg!()`、`todo!()` 等）。
- **UI 质量与体积（Rule 3）**：每个 UI 生产模块非测试行数 `<= 1200`；可交互元素必须先 `.test_support()` 再 `.track_focus(&handle)`。
- **10 语种完整（Rule 4）**：三个插件各自维护 `crates/plugins/<id>/messages/<area>.<locale>.json`，10 种语言 key 与占位符完全一致，area 全局唯一。
- **组件与 token 边界（Rule 5 / Rule 9）**：`gpui_kit::canvas(` 封装在 `crates/mm-ui-kit/src/components/` 内；所有颜色（含三套仪表色板）定义在 `crates/mm-core/src/tokens.rs` 并由 `crates/mm-ui-kit/src/theme.rs` 投影；字号与间距遵守设计 token（允许插件内命名布局常量）。
- **实时音频（决策 #25）**：`RtOutput::render` 与 `Voice::render` 严禁分配、锁、I/O；现有 `crates/mm-audio/src/player/tests/realtime.rs` 必须继续通过并补充活跃采样通道下的零分配断言。
- **测试分布（AGENTS.md §4）**：纯逻辑测试留在各自 crate（`mm-audio`、各插件 crate），UI 集成测试统一加入 `crates/mm-ui/tests/plugins.rs`（`tests/plugins/{peak_meter,spectrum,oscilloscope}.rs`），不新增独立的 GPUI 测试二进制。

---

## 4. 技术方案比较（Approaches）

| 方案 | 做法 | 优点 | 权衡 / 放弃理由 |
| :--- | :--- | :--- | :--- |
| **① 共享 200ms 原始 PCM 滚动窗 + 纯 Rust `analysis` + GPUI 原生矢量 `PlotCanvas`（已选）** | `RtOutput` 无锁写单份 `rtrb::RingBuffer<TapBlock>`；非 RT 读端排空进共享 200ms PCM 滚动窗；各插件按标签自治配置读切片、调用 `mm_audio::analysis` 纯函数，在 `PlotCanvas` 上用 `paint_quad` / `PathBuilder` / 原生文本绘制 | 完美支撑多标签独立自治（不同 FFT、时间窗、声道、音量前/后）；RT 线程单份零分配写入且无订阅零开销；HiDPI 矢量与文字极锐利；零新构建脚本依赖；项目 ③ 可直接复用 `analysis` 与 `PlotCanvas` | 每个打开的光谱标签各自跑一次 FFT（2048–8192 点纯 Rust Radix-2 每次仅 ~0.05–0.2ms，60fps 下开 4 个标签仍极轻） |
| ② 后台分析线程预计算并推送结构化结果流 | 在 `mm-audio` 起独立分析线程，固定跑一套 Peak + FFT 后经 `watch` 推结果给 UI | UI 线程不做数学计算 | 与「每个标签高度自治（不同 FFT 大小、窗函数、声道混缩、音量前/后、触发方式）」天然冲突，后端需维护复杂的按标签订阅管线 |
| ③ 离屏 CPU 位图光栅化 → GPUI `RenderImage` | 每帧在 CPU 绘制 RGBA 像素数组再上传为 GPUI 纹理 | 像素级热力图与自定义着色自由度高 | 60fps 下高分屏反复上传大纹理带宽重，且位图坐标文字不如 GPUI 原生排版清晰；该方式留给**项目 ③ 静态声谱图热力图**更合适 |

用户已确认采用 **方案 ①**。

---

## 5. 用户已决定的事项

1. **总体推进顺序**：先完成项目 ②（峰值计 / 光谱 / 示波器），再依次单独设计与实现项目 ③（声学频谱分析仪）、项目 ④（歌词查看 / 编辑）。
2. **插件高度自治、不固定视觉风格**：配色方案（Monochrome / 经典仪器色 / 深黑仪器屏）、频段数量、多声道展示等全部作为插件自身的独立配置项，不写死在全局。
3. **丰富选项 + 默认配置 + 还原默认**：每个插件提供完整的专业配置项、开箱即用的默认配置，以及一键「还原默认」能力。
4. **配置入口采用方案 A**：面板右上角极简 `⚙` 按钮展开 `AnchoredPopover` 锚定弹层即时调参（不遮挡实时画面），不新增设置窗口页面；配置存在标签自身的 `TabRecord.state`，支持同一插件开多个并排标签各自独立配置。
5. **音频采样点与停播行为**：默认采样点为**音量前（Pre-fader：经 ReplayGain + EQ + 限幅，不受主音量/静音影响）**，各插件配置内支持切换为**音量后（Post-fader）**；暂停/停止后平滑衰减归零并停止刷新。
6. **三个插件的功能与配置范围**：确认第 2–4 步交互原型中确认的峰值计、光谱、示波器各项展示模式与自治参数。
7. **技术路线**：采用方案 ①（共享 200ms PCM 滚动窗 + 纯 Rust `mm-audio::analysis` + GPUI 矢量 `PlotCanvas`）。

---

## 6. 详细设计

### 6.1 实时音频采样导出通道（`mm-audio` + `mm-app`）

#### 数据结构与零分配契约

在 `crates/mm-audio/src/tap.rs` 新增实时采样通道：

```rust
/// 与 `DspStage` 的 `DSP_BLOCK_SAMPLES` 对齐，确保单块固定大小、无堆分配。
pub const TAP_BLOCK_SAMPLES: usize = 1024;
/// 32 × 1024 f32 ≈ 128 KB：48kHz 立体声约 341ms，48kHz 5.1 约 113ms。
const TAP_RING_BLOCKS: usize = 32;
/// 共享历史窗按帧保留约 200ms（48kHz 下 9600 帧；96kHz 下封顶 16384 帧，覆盖 FFT 8192 与 100ms 示波窗）。
const TAP_HISTORY_MAX_FRAMES: usize = 16_384;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TapPoint {
    #[default]
    PreFader,
    PostFader,
}

#[derive(Clone, Copy)]
pub(crate) struct TapBlock {
    pub(crate) samples: [f32; TAP_BLOCK_SAMPLES],
    pub(crate) len: u16,         // 有效交错 f32 数，保证是 channels 的整数倍
    pub(crate) channels: u16,
    pub(crate) sample_rate: u32,
    pub(crate) gain: f32,        // 渲染该块时的音量/静音乘数（静音为 0.0）
    pub(crate) generation: u64,  // 流切换 / 切歌 / seek 时单调递增
}
```

#### RT 线程侧（`crates/mm-audio/src/player/render.rs` 与 `output.rs`）

- `RtOutput` 持有 `tap: Option<TapWriter>`（含 `producer: rtrb::Producer<TapBlock>`、`active_consumers: Arc<AtomicUsize>`、`signal_active: Arc<AtomicBool>`、`stream_generation: u64`）。
- 每次 `open_default_cpal_stream` 或 `Backend::Silent` 调用 `rt_output()` 新建音频流时，同时创建一对 `rtrb::RingBuffer<TapBlock>::new(TAP_RING_BLOCKS)`：
  - `Producer` 交给新 `RtOutput`；
  - `Consumer` 交给 `AudioPlayer` 持有的共享 `Arc<AudioTapHub>`，原子递增 `stream_generation` 并替换 `TapHub` 中的当前 `Consumer`（发生在 `mm-audio-output` 控制线程，从不触碰 RT 线程）。这样设备热切换、静音回退、流重启都不会断流。
- 在 `Voice::render`（`render.rs`）处理每个块时：
  1. 先查 `active_consumers.load(Ordering::Relaxed) == 0`：无实时插件挂载时直接跳过，**零拷贝、零运算**。
  2. 若有消费者且当前正在发声（非 `ended` 且非 `paused`）：把 `DspStage::pending()[..take]`（**Pre-fader**，已过 ReplayGain + EQ + 峰值限幅）按块整帧切片填入 `TapBlock`（携带当次 `gain` 与 `stream_generation ^ voice_generation` 组合的 `generation`），调用 `producer.push(block)`；队列满时静默丢弃，绝不阻塞、绝不分配；设置 `signal_active.store(true, Ordering::Release)`。
  3. 当 `Voice` 为 `None`、已结束或已暂停时：设置 `signal_active.store(false, Ordering::Release)`，不再推送零块。
- 若声道数极端大于 `TAP_BLOCK_SAMPLES`（不现实但需防御），按前 8 声道截断保证永不 panic。

#### 消费端多读者共享与租约（`AudioTap` / `AudioTapLease`）

- `AudioTap`（可廉价 `Clone`，内部 `Arc<AudioTapHub>`）提供：
  - `pub fn subscribe(&self) -> AudioTapLease`：RAII 租约，创建时 `active_consumers.fetch_add(1, Ordering::AcqRel)`，Drop 时 `fetch_sub(1, Ordering::AcqRel)`。每个实时插件视图持有一份 `AudioTapLease`。
  - `pub fn is_signal_active(&self) -> bool`：供 UI 判断是否正在输出音频。
  - `pub fn read_snapshot(&self, point: TapPoint, max_frames: usize, out: &mut AudioTapSnapshot)`：
    - 在非 RT `Mutex<TapHubInner>` 保护下，先把当前 `rtrb::Consumer<TapBlock>` 中全部新块排空进共享环形历史缓冲 `TapHistory`（同时存每块对应的 `pre` 交错样本与块 `gain`，或同步存 `pre` 与 `post` 两个小循环缓冲；当 `generation`、`channels` 或 `sample_rate` 变化时先清空 `TapHistory` 避免拼接毛刺）。
    - 将最近 `min(available_frames, max_frames)` 帧拷贝到调用者复用的 `AudioTapSnapshot { samples: Vec<f32>, channels: usize, sample_rate: u32, generation: u64, signal_active: bool, seq: u64 }`，避免 UI 每帧重复分配 `Vec`。
  - `#[cfg(any(test, feature = "test-support"))] pub fn inject_test_samples(...)`：供 UI 集成测试与 `rendering.rs` 离屏渲染测试注入确定性合成波形（正弦波、削波峰值、反相立体声、5.1 多声道），无需真声卡。
- **窄方法暴露（`crates/mm-app/src/transport.rs`）**：
  - `PlayerTransport::audio_tap(&self) -> mm_audio::AudioTap`（遵守决策 #30，不暴露 `AudioPlayer` 引擎句柄）。

---

### 6.2 纯 Rust 信号分析库（`crates/mm-audio/src/analysis.rs`）

全纯函数、`#![forbid(unsafe_code)]`、无新增 crate 依赖，供项目 ② 三个插件与项目 ③ 声学频谱分析仪共同调用：

1. **基础工具与声道处理**：
   - `ChannelMode::{All, StereoLr, MonoMix, MidSide}`
   - `channel_labels(channels: usize) -> Vec<&'static str>`：
     - 1ch: `["M"]`
     - 2ch: `["L", "R"]`
     - 4ch: `["L", "R", "SL", "SR"]`
     - 6ch: `["L", "R", "C", "LFE", "SL", "SR"]`
     - 8ch: `["L", "R", "C", "LFE", "BL", "BR", "SL", "SR"]`
     - 其他声道数：`["Ch1", "Ch2", ...]`（最多展示 16 声道以防极端布局拥挤）。
   - `extract_channel_frames(interleaved: &[f32], channels: usize, mode: ChannelMode, out: &mut Vec<Vec<f32>>)`：按声道模式拆分/混缩（`Mid = (L+R)*0.5`，`Side = (L-R)*0.5`；单声道信号切 `MidSide` 时 `Side` 恒为 0）。
   - `linear_to_dbfs(linear: f32, floor_db: f32) -> f32`（`20.0 * linear.abs().log10()` 钳位到 `[floor_db, 6.0]`）。

2. **峰值计弹道算法（`PeakMeterEngine`）**：
   - 给定一帧新采样块与 `dt_secs`，按声道计算瞬时峰值（`|x|`）、窗口 RMS（`sqrt(mean(x^2))`）、削波标志（`|x| >= 1.0 - 1e-6`）。
   - 支持可配回落速度（快 `36 dB/s`、中 `20 dB/s`、慢 `10 dB/s`）、峰值保持模式（`Off` / `Hold1_5s` / `Hold3s` / `Infinite`）与手动复位 `reset_hold_and_clip()`。
   - `is_settled(floor_db)`：当信号不活跃且所有声道的峰值、RMS 与缓降保持线都已回落至 `floor_db` 时返回 `true`，通知 UI 停止重绘。

3. **实时频谱 FFT 与分箱（`SpectrumAnalyzer`）**：
   - 纯 Rust 原地基-2 Cooley-Tukey 复数 FFT（支持 `N ∈ {1024, 2048, 4096, 8192}`），预分配工作缓冲避免每帧分配。
   - 窗函数：`WindowKind::{Hann, BlackmanHarris}`（归一化相干增益，使 `0 dBFS` 满幅正弦波在对应频点读出接近 `0 dBFS`）。
   - 频率轴分箱：`FreqScale::{Log, Linear}`，频段数 `BandCount::{B16, B32, B64, B128}`，频率范围 `20 Hz .. min(20_000 Hz, sample_rate / 2)`（线性模式支持到 Nyquist 便于观察高采样率高频）；每箱取对应 FFT bins 的能量最大值（高密段插值保证低频段不出现空柱）。
   - 倾斜补偿（Tilt）：`Slope::{Flat0, Pink3, Master4_5}`（以 `1 kHz` 为枢轴，按 `slope_db * log2(f / 1000)` 补偿）。
   - 频段平滑与峰值帽缓降；`is_settled()` 同样在全部频段与峰值帽落回底噪后停止重绘。
   - `freq_to_note(hz: f32) -> Option<String>`：把悬停频率换算为标准十二平均律音名（如 `440 Hz → A4`）。

4. **示波器触发与立体声相位（`OscilloscopeAnalyzer`）**：
   - 触发模式：`TriggerMode::{Rising, Falling, FreeRun}`。过零触发在输入缓冲前半段搜索满足滞回阈值（`-0.01 → +0.01`）的过零点，优先选最接近周期主峰的交叉点使基频稳定锁定；无满足点时回退至最新窗口末尾对齐，绝不黑屏。
   - 抽取/重采样：根据 `time_window_ms`（`5 / 10 / 20 / 50 / 100 ms`）与 `sample_rate` 取对应帧数，按面板像素宽度做 min-max 包络或均匀抽样，兼顾细波形平滑与长窗口不丢尖峰。
   - 立体声相关性：`stereo_correlation(l, r) -> f32`，范围 `[-1.0, +1.0]`（静音时返回 `0.0`）。
   - 余辉拖影：`TrailLevel::{Off, Light, Heavy}` 对应保存最近 `1 / 4 / 8` 帧轨迹按递减透明度叠加绘制。

---

### 6.3 视觉色板 Token（`mm-core::tokens` + `mm-ui-kit::theme`）

为严格遵守 Rule 9（零硬编码颜色），在 `crates/mm-core/src/tokens.rs` 新增可复用的仪表色板结构，并在 `ThemeTokens` 中挂载：

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MeterPaletteChoice {
    #[default]
    Monochrome,
    Classic,
    DarkScope,
}
```

在 `ThemeTokens` 中增加三套色板定义（`meter_mono`、`meter_classic`、`meter_dark_scope`），每套包含统一字段 `MeterPaletteTokens`：
- `bg`（画布底色）、`track`（未填充槽底）、`grid`（辅助网格线）、`axis`（零基线/主坐标轴）、`label`（刻度文字）
- `level_low`、`level_mid`、`level_warn`（`-6 dBFS`）、`level_clip`（`0 dBFS` / 削波灯）
- `rms_marker`（RMS 叠线）、`peak_cap`（峰值保持帽）
- `series: [RgbaColor; 6]`（多声道/双声道/频谱主辅色循环表）

`mm_ui_kit::theme::MonoTheme` 投影为 `MeterPalette`（全部 `Hsla`），提供 `theme.meter_palette(choice: MeterPaletteChoice) -> MeterPalette`：
- `Monochrome`：随 Light / Dark 主题变化，灰阶主体 + 语义 `warn` / `err` 警示，与工作台浑然一体；
- `Classic`：随 Light / Dark 主题变化，经典绿 → 黄 → 红电平分段与清晰多声道色；
- `DarkScope`：参考 `viewer_backdrop`（`#08090c`）的恒定深黑仪器屏 + 高对比荧光青/绿/琥珀/红，在深浅主题下均保持一致硬件感。

---

### 6.4 统一矢量绘图底座（`mm-ui-kit::components::PlotCanvas`）

新建 `crates/mm-ui-kit/src/components/plot_canvas.rs`（位于 Rule 5 豁免的组件目录内，唯一封装 `gpui_kit::canvas(`）：

- **职责**：
  1. 封装 GPUI 原生 `canvas` 的 prepaint（布局边界获取 + 字体排版准备）与 paint（`with_content_mask` 裁剪 + GPU 硬件加速绘制）。
  2. 提供简洁安全的 `PlotPainter` API 供插件绘制：
     - `fill_rect(rect, color)` / `fill_gradient_rect(rect, linear_gradient)`（底层 `window.paint_quad`）
     - `stroke_polyline(points, width, color)` / `fill_polygon(points, color)` / `stroke_circle(center, radius, width, color)`（底层 `PathBuilder` + `window.paint_path`）
     - `draw_text(origin, text, font_size, color, align)`（底层 `window.text_system().shape_line` + `paint`，确保 Retina 锐利且遵循设计字号 token）
  3. **响应式布局与缩放契约（全部三款插件）**：
     - 画布随容器实际宽高连续自适应，永不硬编码固定柱宽或写死坐标密度：
       - **峰值计**：柱宽与柱间距按可用宽（竖向）或可用高（横向）以及声道数（1ch / 2ch / 5.1 / 7.1）等比缩放（例如窄面板或 6–8 声道时柱宽自动收窄至最小值 `6px`、间距收缩至 `2px`）；宽度低于阈值时渐进隐藏次要刻度数字、顶条读数自动压缩为精简峰值 + 削波灯。
       - **光谱**：频段柱宽与间隔随容器宽度和频段数（16..128）连续等比计算，过密时自动去间隔；宽高偏小时自动稀疏化 Hz / dB 刻度标签，避免重叠。
       - **示波器**：分轨模式按声道数均分高度，X-Y 模式按 `min(width, height)` 自适应圆盘半径与底部相关性条宽度，极窄/极矮时精简辅助标尺。
  4. **交互集成**：
     - 外部包裹带 `.id(...)`、`.test_support()` 的交互容器，支持点击事件（如峰值计清零削波）、`on_mouse_move` / 鼠标离开（转换为相对画布坐标 `(f32, f32)` 供光谱十字准星使用）。
     - 暴露无障碍语义标签（`a11y_label`，如当前峰值 dB 或运行状态），便于测试与读屏读取。
- **帧调度驱动（`crates/mm-plugin-api/src/realtime.rs`）**：
  - 提供轻量的 `RealtimeFrameDriver` 辅助：视图订阅 `HostEvent::PlayerChanged`；当播放状态进入 `Playing`（或收到新音频块、`!is_settled`）时，在 `render` 中调用 `window.request_animation_frame()`（自动对齐屏幕 VSync，通常 60Hz）；当停播且仪表衰减归零（`is_settled == true`）时不再请求下一帧，彻底零空闲重绘。
  - 遵循 `gpui-kit` 测试契约：在 `TestAppContext` 无动画循环环境下，提供测试钩子/手动单步推进刷新，确保 UI 测试 100% 确定性不依赖墙钟。

---

### 6.5 三个内置插件规格（Tier 6）

#### 共用插件壳（`crates/mm-plugin-api/src/realtime.rs`）

为避免三个插件重复编写顶条与 `⚙` 弹层代码，在 `mm-plugin-api` 中提供共享辅助：
- `analyzer_pane_header(id, title_or_readout, trailing_badges, config_button, theme)`：单行紧凑顶条（高度 `CONTROL_H_MD`），左侧显示实时简明读数（如 `L -4.2  R -5.1 dBFS` / `64 段 · Log` / 悬停频点），右侧放 `⚙` 图标按钮（`MonoButton::icon_only`）触发 `AnchoredPopover`。
- `analyzer_config_popover(id, anchor_id, open, on_close, on_reset, rows, theme, cx)`：标准化的自治配置弹层，顶部固定标题 + **「还原默认」**按钮，主体为紧凑选项行（复用 `compact_select`、`Checkbox`、`MonoSegmentedTabs`），Esc 或点击外部关闭并恢复焦点至 `⚙` 触发按钮。
- **多实例规则**：三个插件均支持同时打开多个标签（每次点“＋”或从 ⌘K / 视图▸插件 运行命令时新建一个标签，默认使用出厂默认配置，支持各自独立修改并随 `TabRecord.state` 持久化）。
- **无曲库右键菜单、无设置页**：`menu_items: vec![]`、`settings_pages: vec![]`。
- **空态表现**：未播放且已归零时，画布仍保留当前配色的坐标网格/零基线，中央叠加一行柔和低对比提示（如“等待播放…”），不破坏停靠区布局几何。

#### 1. 峰值计插件：`mm-plugin-peak-meter`

- **路径 / 包名 / ID**：`crates/plugins/peak-meter` / `mm-plugin-peak-meter` / `"peak-meter"`
- **i18n area**：`peakMeter`（10 语种）
- **清单**：`category: PluginCategory::Analyze`、`new_tab_command: Some("open")`、`default_zone: DockZoneId::Right`、`min_size: (SPACE_32 * 4, SPACE_32 * 5)`（`128 × 160`，在停靠区内部并排分割时可缩成窄竖条；外层停靠区保持现有 `mm-core::layout` 的 `220/240px` 最小宽契约不变）、推荐图标 `IconName::ChartNoAxesColumn`
- **命令**：`open`（⌘K 关键词 `["peak", "meter", "vu", "db", "level", "clip"]`）
- **交互**：
  - 顶条显示实时声道峰值 dBFS 与可点击的 `0.0 dB` / `CLIP!` 锁存徽标；
  - 点击画布或 `CLIP!` 徽标立即复位所有声道的峰值保持线与削波锁存。
- **自治配置（`PeakMeterState`，均带 `#[serde(default)]`）**：
  | 字段 | 可选值 | 默认值 |
  | :--- | :--- | :--- |
  | `palette` | `Monochrome` / `Classic` / `DarkScope` | `Monochrome` |
  | `tap_point` | `PreFader` / `PostFader` | `PreFader` |
  | `bar_style` | `Smooth`（连续平滑条）/ `SegmentedLed`（分段 LED 格块） | `Smooth` |
  | `range_db` | `48` / `60` / `72` / `90`（即 `-N ~ 0 dBFS`） | `60` |
  | `channel_mode` | `All`（自动全部设备声道）/ `StereoLr` / `MonoMix` | `All` |
  | `peak_hold` | `Off` / `Hold1_5s` / `Hold3s` / `Infinite` | `Hold1_5s` |
  | `falloff` | `Fast` / `Medium` / `Slow` | `Medium` |
  | `orientation` | `Auto`（宽 > 高 × 1.15 时横排，否则竖排）/ `Vertical` / `Horizontal` | `Auto` |
  | `show_rms` | `bool`（叠加 RMS 响度指示线） | `true` |
  | `show_ticks` | `bool`（显示 dB 刻度与声道标签） | `true` |
- **稳定元素 ID**：`peak-meter-{tab_id}`、`peak-meter-{tab_id}-canvas`、`peak-meter-{tab_id}-clip`、`peak-meter-{tab_id}-config-btn`、`peak-meter-{tab_id}-config-popover`、`peak-meter-{tab_id}-reset`。

#### 2. 光谱插件：`mm-plugin-spectrum`

- **路径 / 包名 / ID**：`crates/plugins/spectrum` / `mm-plugin-spectrum` / `"spectrum"`
- **i18n area**：`spectrum`（10 语种）
- **清单**：`category: PluginCategory::Analyze`、`new_tab_command: Some("open")`、`default_zone: DockZoneId::Bottom`、`min_size: (SPACE_32 * 6, SPACE_32 * 4)`、推荐图标 `IconName::AudioLines`
- **命令**：`open`（⌘K 关键词 `["spectrum", "fft", "frequency", "eq", "analyzer"]`）
- **交互**：
  - 鼠标悬停在画布上时显示虚线十字准星，顶条右侧实时读出光标处的 `频率 (Hz/kHz) · 音名 (如 A4) · 电平 (dB)`；移出画布恢复当前配置摘要（如 `64 段 · Log · FFT 2048`）。
- **自治配置（`SpectrumState`，均带 `#[serde(default)]`）**：
  | 字段 | 可选值 | 默认值 |
  | :--- | :--- | :--- |
  | `palette` | `Monochrome` / `Classic` / `DarkScope` | `Monochrome` |
  | `tap_point` | `PreFader` / `PostFader` | `PreFader` |
  | `display_mode` | `Bars`（平滑频段柱）/ `Curve`（连续曲线面积）/ `SegmentedLed`（分段 LED 柱） | `Bars` |
  | `band_count` | `16` / `32` / `64` / `128` | `64` |
  | `channel_mode` | `MonoMix`（全部合并）/ `StereoLr`（L/R 叠放）/ `MidSide`（中/侧叠放）/ `All`（多声道叠放） | `MonoMix` |
  | `freq_scale` | `Log`（20Hz–20kHz）/ `Linear`（0–Nyquist） | `Log` |
  | `fft_size` | `1024` / `2048` / `4096` / `8192` | `2048` |
  | `window_kind` | `Hann` / `BlackmanHarris` | `Hann` |
  | `range_db` | `60` / `72` / `90` / `120` | `90` |
  | `slope` | `Flat0`（0 dB/oct）/ `Pink3`（+3 dB/oct）/ `Master4_5`（+4.5 dB/oct） | `Flat0` |
  | `smoothing` | `Fast` / `Medium` / `Slow` | `Medium` |
  | `peak_hold` | `Off` / `Decay` / `Infinite` | `Decay` |
  | `show_grid` | `bool`（Hz 与 dB 网格与标尺） | `true` |
- **稳定元素 ID**：`spectrum-{tab_id}`、`spectrum-{tab_id}-canvas`、`spectrum-{tab_id}-readout`、`spectrum-{tab_id}-config-btn`、`spectrum-{tab_id}-config-popover`、`spectrum-{tab_id}-reset`。

#### 3. 示波器插件：`mm-plugin-oscilloscope`

- **路径 / 包名 / ID**：`crates/plugins/oscilloscope` / `mm-plugin-oscilloscope` / `"oscilloscope"`
- **i18n area**：`oscilloscope`（10 语种）
- **清单**：`category: PluginCategory::Analyze`、`new_tab_command: Some("open")`、`default_zone: DockZoneId::Bottom`、`min_size: (SPACE_32 * 6, SPACE_32 * 4)`、推荐图标 `IconName::Activity`
- **命令**：`open`（⌘K 关键词 `["oscilloscope", "scope", "waveform", "phase", "vectorscope", "xy"]`）
- **交互**：
  - 在 `X-Y 立体声相位图` 模式下，画布下方附带实时相位相关性条（`-1 ~ 0 ~ +1`，反相 `< 0` 用 `err` 警示色标出），顶条显示精确相关性数值；单声道输出时退化为垂直中线并正常提示 `1ch`。
- **自治配置（`OscilloscopeState`，均带 `#[serde(default)]`）**：
  | 字段 | 可选值 | 默认值 |
  | :--- | :--- | :--- |
  | `palette` | `Monochrome` / `Classic` / `DarkScope` | `Monochrome` |
  | `tap_point` | `PreFader` / `PostFader` | `PreFader` |
  | `view_mode` | `Overlay`（时域叠加）/ `Split`（多声道分轨）/ `XyVector`（45° 旋转 X-Y 相位图 + 相关性条） | `Overlay` |
  | `channel_mode` | `All`（自动全部设备声道）/ `StereoLr` / `MonoMix` / `MidSide` | `All` |
  | `trigger` | `Rising`（上升沿过零稳像）/ `Falling`（下降沿稳像）/ `FreeRun`（自由滚动） | `Rising` |
  | `time_window_ms` | `5` / `10` / `20` / `50` / `100` | `20` |
  | `vertical_gain` | `1` / `2` / `4`（`1× / 2× / 4×`） | `1` |
  | `line_width` | `Thin`（1px）/ `Medium`（1.5px）/ `Thick`（2px） | `Medium` |
  | `trail` | `Off` / `Light` / `Heavy` | `Light` |
  | `show_grid` | `bool`（时间/幅值/极坐标网格与标尺） | `true` |
- **稳定元素 ID**：`oscilloscope-{tab_id}`、`oscilloscope-{tab_id}-canvas`、`oscilloscope-{tab_id}-readout`、`oscilloscope-{tab_id}-config-btn`、`oscilloscope-{tab_id}-config-popover`、`oscilloscope-{tab_id}-reset`。

---

### 6.6 外壳集成、i18n 与测试

1. **外壳登记与空停靠区溢出修复（按 AGENTS.md §2 清单）**：
   - 根 `Cargo.toml`：`[workspace.dependencies]` 增加 `mm-plugin-peak-meter`、`mm-plugin-spectrum`、`mm-plugin-oscilloscope`（`members` 的 `"crates/plugins/*"` 自动收录）。
   - `crates/mm-ui/Cargo.toml`：引入三个依赖并在 `test-support` 特性下转发 `mm-plugin-*/test-support`（同时在 `mm-audio` / `mm-app` 透传 `test-support` 给测试注入使用）。
   - `crates/mm-ui/src/plugins/mod.rs`：`builtin_plugins()` 追加 3 行。
   - **顺带修复外壳 `empty_dock` 裁剪缺陷（`crates/mm-ui/src/dock/group_view.rs`）**：`new_tab_entries()` 从 3 个增至 6 个后，原有非滚动居中列在默认 `240px`（及最小 `148px`）底部停靠区会纵向溢出裁剪；改为支持纵向滚动（或自适应紧凑排布）并补底部空停靠区布局回归测试。
2. **i18n**：
   - 三个插件各自新增 10 语种 JSON（`en-US`、`zh-Hans`、`zh-Hant-HK`、`zh-Hant-TW`、`ja`、`ko`、`ar`、`es`、`fr`、`ru`），更新 `crates/mm-i18n/tests/catalog_snapshot.rs`。
   - 检查主程序“＋”菜单的 `PluginCategory::Analyze` 分类标签在 10 语种下是否已有文案（若无则同步补齐）。
3. **测试矩阵**：
   - **`mm-audio`（并行单元测试）**：
     - `realtime.rs` 扩展：`assert_no_alloc` 验证挂着活跃 `AudioTapLease` 的 `RtOutput::render` 播放、调音量、EQ 切换、seek、切歌全程 **0 次堆分配**。
     - `tap.rs`：无消费者时跳过推送；多消费者同读不互斥丢块；Pre-fader vs Post-fader（含静音 `gain == 0.0`）精确区分；流重建/切换声道数/seek 刷新 `generation` 并清空旧历史。
     - `analysis.rs`：已知频率正弦波（如 `1000 Hz` @ `48 kHz`）FFT 峰值 bin 准确命中；`Hann`/`BlackmanHarris` 幅度归一化；对数/线性分箱与倾斜补偿；过零触发锁相；立体声同相 `+1.0` / 反相 `-1.0` / 正交 `0.0` 相关性验证；峰值计回落与 `is_settled()` 收敛。
   - **各插件 crate（纯逻辑单元测试）**：
     - `State` 缺省字段 / 损坏 JSON 容错反序列化回默认配置；「还原默认」等价性；状态到标签标题/摘要文本映射。
   - **共享 UI 插件集成测试（`crates/mm-ui/tests/plugins/{peak_meter,spectrum,oscilloscope}.rs`）**：
     - 从“＋”菜单与 ⌘K 打开三个插件；确认曲库右键菜单中不出现三者。
     - 打开同一插件的两个标签，分别修改配置（如示波器一开叠加、一开 X-Y；光谱一开 16 段、一开 128 段），验证彼此隔离且持久化到 `TabRecord.state`。
     - 打开 `⚙` 弹层改多个选项后点击「还原默认」，验证全部回到默认值且焦点/Esc 行为符合 `AnchoredPopover` 契约。
     - 注入测试音频信号（正常 / 削波 / 5.1 多声道 / 反相立体声），验证读数更新、削波锁存与点击清零、停播归零后停止动画帧调度。
     - 覆盖 `en-US` / `zh-Hans` / `ar`（RTL）与窄停靠视口下的 `assert_no_unexpected_text_overlap` 与 `assert_within_viewport`。
   - **离屏渲染与 Playground**：
     - `crates/mm-ui/examples/playground.rs` 增加实时分析场景便于本地快速调优视觉；`crates/mm-ui/tests/rendering.rs` 增加至少 1 个像素级探针验证 `PlotCanvas` 在深/浅主题与 `DarkScope` 色板下正确着色。

---

## 7. 我替用户做的默认决定（请审阅）

1. **多实例打开策略**：每次从“＋”菜单或 ⌘K 打开实时插件时**新建一个标签**（而不是聚焦已有标签），以充分发挥按标签自治与并排对比（如时域 + X-Y 并排）的优势。
2. **停靠区尺寸与响应式策略**：外层左/右停靠区保持现有 `mm-core::layout` 最小宽契约（`220 / 240px`，窄视口 `180px`），不改动外框缩放规则；峰值计 `min_size = 128 × 160` 用于停靠区内部并排分割；光谱与示波器默认底部停靠（`min_size = 192 × 128`）。三款插件内部绘制与顶条读数全部按容器宽高做连续响应式缩放（柱宽、间距、刻度密度自适应收缩，永不裁剪或重叠）。
3. **外壳 `empty_dock` 溢出修复**：因为新增 3 个入口使空停靠区按钮增至 6 个，将在 `group_view.rs` 顺带修复底部空停靠区的纵向裁剪问题。
4. **默认配色**：三款插件出厂默认均为 `Monochrome`（随浅/深主题自动切换），贴合 Monochrome Pro 整体视觉；用户可随时在 `⚙` 弹层切换 `Classic` 或 `DarkScope`。
5. **默认分析参数**：峰值计量程 `-60..0 dBFS` / 1.5s 峰值保持 / 自动横竖向；光谱 64 段 / 对数 20Hz–20kHz / FFT 2048 / Hann / `-90..0 dBFS` / 平直斜率；示波器时域叠加 / 20ms / 上升沿稳像 / 1× / 轻度余辉。
6. **共享历史窗容量**：200ms 封顶 16,384 帧，足以在 48kHz / 96kHz 下覆盖 FFT 8192 与 100ms 示波时间窗，同时保持极低内存占用。
7. **X-Y 相位图坐标习惯**：采用音频工程标准的 45° 旋转（垂直为单声道 Mid，水平为立体声 Side，左上 45° 为 L，右上 45° 为 R）并附底部 `-1 ~ +1` 相关性条。
8. **频率轴方向**：在阿拉伯语（RTL）界面下，顶条工具栏与弹层遵守 RTL 镜像，但频谱频率轴（低频在左、高频在右）与示波器时间轴（左旧右新）保持国际工程惯例不镜像。

---

## 8. 留给实施者

- `PlotPainter`、`AudioTap` 与 `mm_audio::analysis` 的具体 Rust 方法签名与内部缓冲复用策略。
- 三个插件的最终 Lucide 图标选择（已在 `gpui-kit-assets` 确认可用：`ChartNoAxesColumn`、`AudioLines`、`Activity`）。
- 顶条读数与画布坐标文字在超窄停靠区下的自适应省略/隐藏阈值（保证不重叠、不溢出）。
- `MeterPaletteTokens` 中 6 声道色值在 Light / Dark 下的具体 WCAG 对比度微调。
- 实施推进顺序（每步保持可编译可测）：
  1. `mm-core` 色板 token + `mm-audio` 实时 `AudioTap`（含 `assert_no_alloc`）与 `analysis` 纯函数；
  2. `mm-app` `PlayerTransport::audio_tap()` + `mm-ui-kit` `PlotCanvas` + `mm-plugin-api::realtime` 共享顶条/弹层/帧驱动；
  3. 逐个落地三个插件 crate（`peak-meter` → `spectrum` → `oscilloscope`）+ 10 语种文案 + 集成测试；
  4. 离屏像素探针 + 全量门禁 `bash scripts/guardrails.sh --full`。
