# 声学频谱分析仪（Spek 式 · 项目 3/4）设计文档

> 日期：2026-12-05
> 状态：已通过独立实施者审查，待用户最终批准
> 范围：`mm-core` 频谱色阶与覆盖 token、`mm-audio::spectrogram` 混合原生/流式 STFT 引擎与定点播放/定位起播、`mm-app` 窄服务与有界 LRU 缓存、`mm-ui-kit` `PlotCanvas` 图像/缩放/拖拽扩展、`mm-plugin-api` `seek_or_play_track` 宿主服务、内置插件 `crates/plugins/spectrogram`（`mm-plugin-spectrogram`）、外壳接线与测试验证。

---

## 1. 意图与为什么做

在音乐库管理、格式整理与转码工作流中，项目 ② 的实时表（峰值计 / 光谱 / 示波器）解决的是“**此刻正在播放的瞬间动态**”，但无法回答离线全轨层面的工程问题：

1. **鉴别真假无损与编码截断**：快速查看整首音轨的高频延展，识别 16 kHz / 20 kHz 等典型有损编码砖墙截断，并辅以客观的实测声学指标（采样率、位深、码率、实测高频滚降参考点、削波采样数）。
2. **多版本 / 转码前后深度对比**：在曲库中选中 2~N 首曲目（如原版 24/96 FLAC、16/44.1 CD 抓轨与刚转出的 MP3/AAC），通过**垂直同步叠放**、**左右并排**、**A/B 拖拽卷帘**和**A−B 差值热力图**直观对照能量损失与母带差异。
3. **细节检视与即时试听**：在任意时间/频率区域缩放放大观察底噪、谐波或削波，并**点击频谱直接跳转播放**对应时间点进行耳听复核。
4. **归档与分享**：一键导出带曲目标题、技术规格、坐标轴、参考线与 dB 色阶条的完整 Spek 风格高清 PNG。

---

## 2. 目标、非目标、反目标

### 目标

1. 提供独立内置插件 `mm-plugin-spectrogram`（id `"spectrogram"`，category `PluginCategory::Analyze`，默认停靠区 `DockZoneId::Bottom`），遵循与 `cover-viewer` 相同的入口模型：
   - 停靠区 `+` / `⌘K` 打开「跟随当前播放」标签；
   - 曲库右键选中 1~N 首曲目打开「固定曲目」标签（同曲目集合自动聚焦已有标签）。
2. 在 `mm-audio::spectrogram` 实现纯 Rust 流式离线 STFT 引擎：**非 CUE 常见原生格式优先走进程内 `rodio`/Symphonia 解码**（零子进程开销、直接获取准确原生采样率与声道数，无 FFmpeg 侧车时亦可用），**CUE 分轨与非原生格式回退 `stream_audio_pcm` + 探测原生采样率/声道**（支持 `DecodeCancelToken` 随时取消），FFT 复用 `analysis::fft_in_place` 与窗函数，零新增音频依赖。
3. 支持全部 4 种多曲对比视图（垂直同步叠放、左右并排含窄屏自动回退、A/B 拖拽卷帘、A−B 差值热力图）、6 套色阶、3 种频率刻度（Linear / Log / Mel）、多声道混合或分轨叠放、双轴缩放平移、点击跳转试听、以及高清 Spek PNG 导出。
4. 沿用项目 ② 的**每标签独立 `⚙` 自治配置弹窗 + 还原默认**模式（配置随 `TabRecord.state` 持久化，不在全局 Settings 对话框中新增设置页）。
5. 所有视图在宽屏底栏到窄侧栏（`180–240px`）下均可响应式自适应降级，不重叠、不裁切文字。

### 非目标

- 实时瀑布流（rolling live spectrogram）：那是实时通道能力，本项目专注离线全轨声学分析。
- 音频波形编辑、降噪滤波或修改音频文件本身。
- 武断给出“真/假无损”主观判定标签（如“假无损 ❌”）：曲目本身可能是低频编曲或老录音，工具只展示**客观实测数据**（如实测高频滚降参考点 `~19.9 kHz`、削波采样数、峰值/RMS dBFS），把最终判断留给用户。
- 跨会话磁盘持久化频谱缓存（仅做进程内有界 LRU 内存缓存；重新打开应用时按需快速解码，避免缓存目录膨胀和与磁盘文件失步）。

### 反目标（出现任一即视为失败）

- 解析一首 10 分钟以上的高解析多声道无损或 4 首多曲对比导致内存暴涨数百 MB / OOM。
- 切换色阶、dB 上下限、频率刻度、对比布局或缩放平移时重新启动 FFmpeg 解码。
- 修改 LGPL audio-only FFmpeg 侧车白名单（决策 #7）或引入 GPL 依赖。
- 破坏任意仓库守卫规则（DAG 分层、`#![forbid(unsafe_code)]`、Rule 5 零业务 `canvas(`、Rule 9 设计 token、决策 #30 窄 `AppService` API、单文件 ≤ 1200 非测试行、10 语言 i18n 对齐）。
- 频繁切换曲目或色阶时泄露 GPUI `RenderImage` GPU 图集纹理。

---

## 3. 约束（来自仓库规则）

- **分层 DAG（AGENTS.md §2）**：
  - `mm-core`（Tier 0）不依赖 GPUI 或引擎 crate；
  - `mm-audio`（Tier 2）不搜索 `ffmpeg` 二进制、不读数据库；
  - `mm-app`（Tier 3）桥接 `mm-media::resolve_ffmpeg_binary`、`mm-db` 曲目元数据与 `mm-audio::spectrogram`，并通过窄方法暴露（决策 #30）；
  - `mm-ui-kit`（Tier 4）是唯一允许调用 `gpui_kit::canvas` 和 `paint_image` 的绘图基座（Rule 5），`crates/mm-ui-kit/src/theme.rs` 是 UI 层唯一允许从色道构造 GPUI 颜色的模块（Rule 9）；
  - `crates/plugins/spectrogram`（Tier 6）不得依赖 `mm-ui` 或其他插件 crate，声明 `#![forbid(unsafe_code)]` 与 `[lints] workspace = true`。
- **双后端兼容**：所有 `gpui_kit` 调用必须同时通过默认 `gpui-fast` 与 `--no-default-features --features devtools,test-support`（`gpui-pre`）以及 `x86_64-pc-windows-gnu` Clippy 校验。
- **零新增锁文件依赖树**：PNG 编码复用工作区已有的 `image = "0.25"`，跨平台高清 PNG 文字光栅化（支持 10 种语言含中/日/韩/阿/俄）复用 `Cargo.lock` 中已编译的 `cosmic-text = "0.19.0"`（MIT/Apache-2.0，不拉入任何新传递依赖），文件保存对话框复用 `rfd = "0.18.0"`（受 `host.services().native_dialogs_enabled(cx)` 门控）。
- **测试基座**：插件 UI 集成测试统一放在 `crates/mm-ui/tests/plugins/spectrogram.rs`（注册到 `crates/mm-ui/tests/plugins.rs`），并在 `crates/mm-ui/tests/rendering.rs` 新增离屏 GPU 像素探针。

---

## 4. 技术实现方案对比（Approaches）

| 方案 | 核心机制 | 优点 | 权衡与局限 |
| :--- | :--- | :--- | :--- |
| **方案 ①（已采纳）· 流式解码（原生优先 + FFmpeg 兜底）+ 纯 Rust STFT 紧凑栅格 + GPU `RenderImage` + `PlotCanvas`** | 非 CUE 原生格式走 `rodio`/Symphonia 流式读取，CUE 与其他格式走 `stream_audio_pcm`（带原生采样率/声道参数），边解码边跑纯 Rust STFT 并丢弃原始 PCM，仅保留紧凑 `i16` 定点 `0.01 dB` 栅格与客观统计；`mm-app` `128 MB` 有界 LRU 缓存；UI 生成 BGRA `RenderImage` GPU 纹理 + `PlotCanvas` 矢量叠加 | 内存严格有界（单首立体声约 `12.6 MB`，6 首对比约 `75 MB` 稳居 `128 MB` 缓存内不抖动）；切 6 色阶 / 3 刻度 / dB 范围 / 声道合并与拆分 / 4 对比模式 / 缩放平移均 **0 重解码**，60fps 交互；零改动 FFmpeg 且常见格式无 FFmpeg 亦可用；支持全部客观指标与精确悬停 `dBFS` | 极度放大单曲时间轴（例如 >10×）时依赖栅格插值；改动 FFT 大小或窗函数需重跑一次流式解码 |
| **方案 ② · 全量 PCM 驻留内存 + 按视口实时重算 STFT** | 将完整 `f32` PCM 驻留内存，缩放平移时对可见区间重跑高密 STFT | 极限放大时局部时间精度最高；改 FFT 不需重跑 FFmpeg | 10 分钟 `96 kHz` 5.1 母带 PCM 约 `1.38 GB`，4 首多曲对比直逼数 GB 极易 OOM；缩放拖动需反复异步重算 |
| **方案 ③ · 调用 FFmpeg `showspectrumpic` 滤镜出图（排除）** | 用 FFmpeg 视频滤镜生成静态位图 | 无需自己写 STFT | **与仓库约束直接冲突**：`scripts/build-ffmpeg/` 的 LGPL audio-only 白名单仅启用 `aformat,anull,aresample,volume`，无 `showspectrumpic`；且产物为死图，无法提供悬停精确 `dBFS`、A−B 差值图、多声道瞬切和削波统计 |

**选择理由**：方案 ① 在内存安全性、多曲对比交互流畅度、功能完整度与仓库 LGPL / 零依赖膨胀约束之间达到最优平衡，且 `SpectrogramData` 抽象允许未来在必要时无痛叠加局部窗口重算优化。

---

## 5. 产品与交互设计（用户已确认）

### 5.1 入口与标签生命周期

- **插件清单（`PluginManifest`）**：
  - `id`: `"spectrogram"`
  - `name_key`: `"spectrogram.name"`（中文：「声学频谱分析仪」 / 英文：「Spectrogram」）
  - `icon`: `IconName::ChartSpline`（若 `gpui_kit::assets::IconName` 无该变体，实施者选用已有音频/图表语义图标如 `IconName::AudioWaveform` 或 `IconName::ChartArea`）
  - `category`: `PluginCategory::Analyze`
  - `new_tab_command`: `Some("open")`
  - `default_zone`: `DockZoneId::Bottom`
  - `min_size`: `size(px(220.), px(160.))`（兼容左右窄停靠区与底部分割格子，不破坏外壳停靠最小宽度）
- **命令与菜单**：
  - `"open"`（停靠区 `+` / `⌘K`）：打开「跟随当前播放」标签（`follow = true`）；若已存在 `follow == true` 的频谱标签则直接聚焦（同 `cover-viewer`）；标签标题为 `♪ 频谱`（本地化 `spectrogram.tab.following`）。
  - `"inspect"`（曲库右键菜单 `MenuGroup::View`，`order = 20`，排在 `cover-viewer` 的 `order = 10` 后；`enabled = |ctx| !ctx.track_ids.is_empty()`）：
    - 单选 1 首：打开固定单曲标签，标题为曲目标题（缺失时回退文件名或无标题文案）；
    - 多选 N 首：打开固定对比标签，标题为 `{count} 首频谱对比`（本地化 `spectrogram.tab.count`）；多曲对比单标签上限 **6 首**（超过 6 首时截断取前 6 首并弹 info Toast 提示，避免对比视图失控与缓存抖动）；
    - 使用 `track_set_key(&invocation.track_ids)` 去重，相同曲目集合已有标签则直接聚焦。
  - `tab_subject_changed`：比较 `follow` 与 `track_ids`（不含纯显示配置字段，确保调 `⚙` 参数不触发重挂载）。

### 5.2 顶部紧凑栏与客观声学指标

- **顶部栏（单行紧凑，复用 `mm_plugin_api::realtime` 的视觉语言）**：
  - 左侧：曲目标题（跟随模式带 `♪` 或「跟随播放」状态，多曲模式显示曲目数与对比模式快捷切换或状态）；宽屏下内联客观摘要（编码 · 位深/采样率 · 码率 · 实测高频参考点如 `~23.8 kHz` · 削波数，仅当 `clipped_samples > 0` 时高亮警告色）。
  - 右侧：
    - 若当前处于缩放状态（`time_zoom > 1.0 || freq_zoom > 1.0`），显示 `1:1` 按钮一键还原视口；
    - `导出 PNG` 按钮（极窄 `< 240px` 自动缩为纯图标按钮）；
    - `⚙` 自治配置按钮（打开 `AnchoredPopover`，带 RTL 锚点镜像与嵌套下拉防误关保护）。
- **多曲子标题条**：在垂直叠放与左右并排模式下，每首曲目画布上方自带紧凑单行标题与客观技术规格条（文件名/标题 + `FLAC 24/48 · 1624k · ~23.8 kHz` + 削波标注）；A/B 卷帘与 A−B 差值图在画布上方提供紧凑 A / B 曲目选择器（3 首及以上时可自由切换作为 A / B 的两首曲目，并支持一键互换 A ↔ B）。

### 5.3 四种多曲对比模式

当固定标签包含 2..=6 首曲目时，提供 4 种对比模式（在 `⚙` 与多曲顶部快捷区均可切换）：

1. **垂直同步叠放（默认，支持 2~6 首）**：
   - 每首占满整行宽度，共用统一时间轴和频率轴；超出容器高度时在列表内纵向滚动（每首保持最小可读高度，避免被压扁成细线）。
   - 悬停任意一首，所有曲目在同一 `(time, freq)` 位置同步绘制十字准星；底部探针栏显示当前曲目与首曲（基准 A）的 `dBFS` 及 `ΔdB`。
2. **左右并排（2 列网格，窄屏自动回退）**：
   - 容器宽度 `>= 480px` 时按 2 列并排展示（超过 2 首则每行 2 首纵向续排）；容器宽度 `< 480px` 时自动响应式回退为垂直同步叠放（不修改用户的持久化配置值，拉宽后自动恢复并排）。
3. **A/B 拖拽卷帘（Wipe Curtain）**：
   - 同一画布内左侧裁剪显示曲目 A、右侧裁剪显示曲目 B，中间带可拖拽垂直分割线与手柄；左上/右上带半透明 A/B 徽标。
   - 通过 `PlotPainter::draw_image` 双裁剪绘制实现，拖动分割线 0 纹理重建、60fps 顺滑响应。
4. **A−B 差值热力图（Difference Heatmap）**：
   - 按统一 `(time, freq)` 网格计算 `Δ = clamp(dB(A)) − clamp(dB(B))`（**先将 A、B 各自裁剪至 `[floor_db, ceiling_db]` 再相减**，避免 24-bit `-138 dB` 抖动底噪减去数字零 `-160 dB` 导致静音背景泛青；差值夹在 `[-60 dB, +60 dB]`），使用发散色阶渲染：
     - `Δ ≈ 0 dB`（两曲能量一致）→ 深中性暗灰；
     - `Δ > 0 dB`（A 更强，即 B 被有损编码切掉或超出 B 采样率的频段）→ 青蓝至冰白；
     - `Δ < 0 dB`（B 更强）→ 琥珀至橙红。
   - **跨采样率与不同时长缺失区域语义**：超过较低采样率曲目 Nyquist 或超出较短曲目时长的缺失区域按 **`floor_db`（静音）** 计，使高采样率曲目独有的超高频能量直接高亮呈现，并在较低 Nyquist 位置绘制虚线标注边界。
   - 右侧色阶条同步切为 `+60 / 0 / -60 dB`，悬停直接读出 `A dB | B dB | A−B ΔdB`（超出某曲覆盖范围时以 `—` 标注缺失侧并给出按 `floor_db` 计算的差值）。

**声道模式与对比模式交互（工程裁定）**：
- 在 `Wipe` 与 `Diff` 单画布对比模式下，若用户选择了 `SplitChannels`，视图自动折叠为 `Combined`（避免 5.1 对比立体声出现错位多行），而 `Left` / `Right` / `Mid` / `Side` 均保持有效（可直接卷帘或差值对比两曲的左声道或 Side 通道）。

**多曲坐标轴对齐规则**：
- **频率轴对齐**：当多首曲目采样率不同（如 96 kHz vs 44.1 kHz）时，若频率上限设为 `自动 (Nyquist)`，对比模式统一采用 `max(Nyquist_i)` 作为共同纵轴上限，低采样率曲目在其自身 Nyquist 之上自然留空并绘制一条细虚线标明其 Nyquist 边界；若设为 `锁定 24 kHz`，所有曲目统一映射 `0..24 kHz`。
- **时间轴对齐**：默认 `按秒对齐`（横轴取 `max(duration_i)`，较短曲目右侧自然留空，保证同曲不同编码同秒完全对齐）；可在 `⚙` 中切换为 `按比例拉伸`（各曲 0%–100% 拉齐，适合不同时长版本粗看）。

### 5.4 鼠标与键盘交互契约（用户已确认方案 A）

- **悬停（Hover）**：显示柔和虚线十字准星，底部单行探针栏实时输出 `时间 · 频率 · dBFS`（多曲时附带 `A/B ΔdB`），光标离开画布时清除准星，恢复静态提示。
- **滚轮缩放（Wheel Zoom）**：
  - 普通滚轮：以鼠标 X 坐标为锚点缩放**时间轴**（`1.0× .. 16.0×`）；
  - `Shift + 滚轮`：以鼠标 Y 坐标为锚点缩放**频率轴**（`1.0× .. 8.0×`）；
  - 缩放倍率变化时仅重算 `image_bounds` 与坐标轴刻度，**不重新生成 GPU 纹理**。
- **拖拽平移 vs 单击跳播放**：
  - **A/B 卷帘手柄优先**：在卷帘模式下，若按下位置落在分割线 `±12px` 命中带内，拖拽直接移动卷帘位置，绝不触发平移或跳播放。
  - **放大后拖拽平移**：当 `time_zoom > 1.0 || freq_zoom > 1.0` 且按下后指针移动超过 `5px` 阈值时，进入平移拖拽（更新视口偏移），松开时不触发点击播放。
  - **单击跳转试听（统一“点哪听哪”手感，同步供项目 ④ 歌词使用）**：未触发卷帘拖拽且指针位移 `<= 5px` 的轻点，立即调用 `host.services().seek_or_play_track(track_id, clicked_seconds, cx)`：
    - 若点击的曲目就是当前已加载曲目且非 `Idle`/`Error` 状态：原子定位到 `clicked_seconds` 并**确保处于播放态**（即使原本暂停也立即起播，使用 `seek_and_play_if_generation`）；
    - 若点击的是对比中的另一首曲目或当前处于 `Idle`/`Error` 状态：加载该曲目并直接从 `clicked_seconds` 起播（使用 `PlaybackStart::LoadAt(clicked_seconds)`，避免先从 0 秒闪播再跳）。
    - 在 A/B 卷帘模式下，点分割线左侧播放曲目 A，点右侧播放曲目 B；在 A−B 差值图下默认播放曲目 A。
  - **双击画布**：一键还原 1:1 视口（`time_zoom = 1.0, freq_zoom = 1.0, pan = (0, 0)`）。
- **播放头联动**：当画布中任一曲目与当前播放器正在播放的曲目一致时，在画布对应时间位置绘制醒目的垂直播放头线与顶部小三角；仅当 `status == Playing` 且该曲目可见时以 ~15 Hz 轻量刷新播放头位置，暂停/停止或非当前播放曲目时 **0 后台定时刷新**。

### 5.5 每标签独立 `⚙` 自治配置（含还原默认）

所有配置项序列化保存在 `TabRecord.state` 中（`#[serde(default)]` 兼容缺省字段），弹窗底部固定提供 **还原默认（Reset to Defaults）** 按钮（仅重置视图/分析配置，保留 `follow` 与 `track_ids` 主题）：

| 分组 | 字段名 | 可选值（加粗为默认） | 变更是否重跑 STFT |
| :--- | :--- | :--- | :---: |
| **显示** | `palette` | **`Spek`** / `Magma` / `Viridis` / `Inferno` / `Mono`（明暗自适应反转） / `DarkScope` | 否（毫秒重着色） |
| **显示** | `floor_db` | `-90` / **`-120`** / `-140` dB | 否 |
| **显示** | `ceiling_db` | **`0`** / `-12` dB | 否 |
| **显示** | `show_grid` | **`true`** / `false` | 否 |
| **显示** | `show_cutoff_guides` | **`true`** / `false`（16 kHz / 20 kHz 虚线参考线） | 否 |
| **显示** | `show_diagnostics` | **`true`** / `false`（客观带宽 & 削波摘要） | 否 |
| **分析** | `freq_scale` | **`Linear`** / `Log` / `Mel` | 否（重采样纵轴纹理） |
| **分析** | `fft_size` | `1024` / **`2048`** / `4096` / `8192` | **是**（走 LRU 缓存） |
| **分析** | `window` | **`Hann`** / `BlackmanHarris` / `Hamming` | **是**（走 LRU 缓存） |
| **分析** | `channel_mode` | **`Combined`**（RMS 合并单图）/ `SplitChannels`（按声道叠放，支持立体声/5.1/7.1）/ `Left` / `Right` / `Mid` / `Side` | 否（原始栅格按声道缓存） |
| **分析** | `max_freq_mode` | **`AutoNyquist`** / `Cap24kHz` | 否 |
| **对比**（仅 `N >= 2`） | `compare_layout` | **`Stack`** / `SideBySide` / `Wipe` / `Diff` | 否 |
| **对比**（仅 `N >= 3`） | `compare_a` / `compare_b` | 曲目索引（默认 `0` 与 `1`） | 否 |
| **对比**（仅 `N >= 2`） | `time_align` | **`Seconds`** / `Normalized` | 否 |

### 5.6 响应式降级断点

- **标准宽屏（`width >= 360px`）**：显示完整顶部标题 + 客观规格摘要 + `PNG` 文字按钮 + `⚙` + 完整 Y/X 刻度 + 右侧 dB 色阶条；多曲 `width >= 480px` 时允许左右并排生效。
- **紧凑宽度（`240px <= width < 360px`）**：折叠顶部规格摘要（保留在悬停探针或单曲副行）；保留色阶条、适当减少 X/Y 轴刻度密度避免文字重叠；左右并排自动回退为垂直叠放。
- **极窄宽度（`width < 240px`）**：隐藏右侧 dB 色阶条让出画布主体，仅保留 3 个关键 Y 轴刻度与起止时间，`PNG` 按钮收缩为纯图标按钮。
- **RTL 布局**：在阿拉伯语等 RTL 环境下，顶部操作区、`⚙` 弹窗锚点与文本标签跟随 `LayoutDirection`，但**声学频谱时间轴（左→右）与频率轴（下→上）保持国际声学/工程标准方向不镜像**（与项目 ② 的频率/时间图规范一致）。

### 5.7 高清 Spek 风格 PNG 导出

- 点击顶部 `导出 PNG` 按钮：
  - 若 `host.services().native_dialogs_enabled(cx)` 为真，通过 `rfd::FileDialog::new().add_filter("PNG", &["png"]).set_file_name(&default_name).save_file()` 在后台阻塞线程弹出系统保存框（默认文件名由曲目标题/对比名清洗非法路径字符后加 `_spectrogram.png`）。
  - **导出范围（所见即所得 · WYSIWYG）**：未缩放（1:1）时导出完整全曲；当用户已放大视口（`time_zoom > 1.0 || freq_zoom > 1.0`）时，直接导出**当前放大视口**，坐标轴同步渲染裁剪后的局部时间/频率刻度并在标题规格栏标注当前可见区间（如 `[1:00–2:10 · 14.0–24.0 kHz]`）。
  - 合成完整高清光栅图（基础宽度 `1600px`；单曲 / 卷帘 / 差值图高度 `900px`；多曲叠放与分声道按行数自适应增加高度，上限 `4096px`），包含：
    1. 顶部标题与完整技术规格条（曲目名、编码、位深/采样率、声道数、码率、时长、FFT/窗函数、实测高频参考点、削波数，以及缩放时的可见范围标注）；
    2. 当前视口热力图（遵循当前色阶、刻度、dB 上下限、对比模式与卷帘位置）；
    3. 矢量级清晰的坐标轴边框、网格线、16k/20k 参考线与右侧 dB 色阶条；
    4. 使用 `cosmic-text` 渲染的抗锯齿 Unicode/CJK/RTL 文字标签（不依赖平台图形上下文，macOS/Linux/Windows 输出一致）。
  - 使用 `image::ImageFormat::Png` 写入磁盘（先写同目录临时文件再原子重命名，避免写入中断留坏文件），完成后弹出 `ToastTone::Ok` 或 `ToastTone::Err` 提示。
  - 在 `test-support` 模式下提供测试钩子将 PNG 字节输出到内存/指定路径，以便集成测试验证 PNG 魔数、分辨率与像素内容而不弹系统窗口。

---

## 6. 系统架构与跨层契约

### 6.1 Tier 0 · `crates/mm-core/src/tokens.rs`

- 新增纯数据枚举与色表定义（无任何 GPUI 类型，遵守 Rule 8 与 Rule 9）：
  - `SpectrogramPaletteChoice`：`Spek`（默认）、`Magma`、`Viridis`、`Inferno`、`Mono`、`DarkScope`
  - `pub fn spectrogram_palette_rgb(palette: SpectrogramPaletteChoice, norm: f32, light_theme: bool) -> [u8; 3]`（纯函数，支持 `0.0..=1.0` 插值；`Mono` 在浅色主题下使用白底墨黑反转色阶）
  - `pub fn spectrogram_diff_rgb(delta_norm: f32) -> [u8; 3]`（`0.0` 对应 `-60 dB` 橙红、`0.5` 对应 `0 dB` 深中性灰、`1.0` 对应 `+60 dB` 青蓝至冰白）
  - `SpectrogramOverlayTokens` 挂载到 `ThemeTokens`（画布底色、坐标轴线、参考虚线、十字准星、播放头指示、卷帘手柄、徽标背板与文字色），由 `MonoTheme::spectrogram_overlay()` 投影为 `Hsla`，确保插件 UI 零原始颜色字面量。

### 6.2 Tier 2 · `crates/mm-audio`

1. **新增 `crates/mm-audio/src/spectrogram.rs`**（并在 `lib.rs` 导出）：
   - `SpectrogramWindow`：复用 `analysis::WindowKind`（并新增 `Hamming` 变体，保持向后兼容默认 `Hann`）。
   - `SpectrogramRequest`：
     - `file_path: PathBuf`
     - `ffmpeg_path: Option<PathBuf>`
     - `source_sample_rate: Option<u32>`、`source_channels: Option<u16>`（仅在回退 FFmpeg `stream_audio_pcm` 时用于保持原生采样率/声道，不强制 48k 重采样）
     - `start_ms: Option<f64>`、`duration_ms: Option<f64>`（CUE 分轨切片）
     - `expected_duration_ms: Option<f64>`（用于流式步进估算列步长与进度百分比）
     - `fft_size: usize`（白名单 `1024 | 2048 | 4096 | 8192`，非法值收敛到 `2048`）
     - `window: WindowKind`
     - `max_columns: usize`（默认 `1536`，上限 `2048`）
   - **混合解码 + 流式定列 STFT 算法（工程裁定：原生优先 + FFmpeg 探测兜底）**：
     - **解码通道选择**：
       1. 当 `start_ms.is_none() && duration_ms.is_none()`（非 CUE 切片）时，优先尝试进程内 `rodio::Decoder`（Symphonia，与 `player/sources.rs` 同源）：直接获取精确的原生 `sample_rate()` 与 `channels()`，按块抽取 `f32` 样本喂入 STFT，零子进程开销，且未安装 FFmpeg 时也能分析所有 FLAC/WAV/MP3/OGG/AAC/ALAC 曲目；
       2. 若为 CUE 分轨切片或原生解码器不支持该容器/编码（APE/TTA/WavPack/WMA/Opus/Shorten 等），回退到 `stream_audio_pcm`，显式传入 `source_sample_rate` 与 `source_channels`（由 `mm-app` 优先从库字段读取，缺失或文件戳变化时调用 `mm-media::probe_audio_file` 探测；探测仍无结果时兜底 `48_000 / 2`）。
     - 声道上限 `MAX_ANALYZED_CHANNELS = 8`（覆盖至 7.1）。
     - 若已知 `expected_duration_ms`（曲库中绝大多数音轨均已知）：预算出目标步长 `hop_frames = max(fft_size / 4, total_est_frames / max_columns)`，流式滑动收集每帧窗口、运行 `fft_in_place`（复用 `analysis.rs`），把每列幅值转为 `dBFS` 并量化为 `i16`（单位 `0.01 dB`，范围 `-160.00 dB .. 0.00 dB`），写入每声道列缓冲。
     - 若流实际帧数超过预期导致列数即将超过 `max_columns`（或 `expected_duration_ms` 缺失）：自动执行 **2:1 在线列合并（取相邻两列峰值 max dB）** 并倍增步长 `hop_frames *= 2`——这样**无论音轨是 3 秒还是 3 小时、无论时长元数据是否准确，内存峰值永远严格不超过 `max_columns × (fft_size/2 + 1) × grid_count × 2 bytes`**！
     - **声道与 Mid/Side 内存预算（工程裁定）**：在单遍流式 STFT 中，每首曲目保留：① 各物理声道（`1..=8`）的 `i16` dB 栅格；② 当 `channels >= 2` 时，同步在时域计算 `Mid = (L+R)*0.5` 与 `Side = (L-R)*0.5` 的 STFT 栅格（确保 Mid/Side 声学相位精确无误差、切换 0 重解码）。列上限按 `(channels, fft_size)` 自适应：`1–2ch` 在 `fft=2048` 时取 `1536` 列（含 M/S 共 4 栅格 ≈ `12.6 MB`）；`3–8ch` 或高 `fft_size`（4096/8192）按预算收缩列数使单曲总栅格恒 `<= 20 MB`。
     - 单遍同时统计 `SpectrogramStats`：
       - `sample_rate: u32`、`channels: u16`、`total_frames: u64`、`duration_secs: f64`
       - `peak_dbfs: f32`、`rms_dbfs: f32`、`clipped_samples: u64`（`|sample| >= 1.0 - 1e-6`）
       - `measured_cutoff_hz: Option<f32>`：客观实测有效高频截止估计——先按帧聚合全曲高百分位（95th percentile）频谱包络，从 Nyquist 向下扫描首个持续超过噪声底阈值（例如高于全曲有效频带下界 `-85 dB` 且显著高于顶层噪声地板）的频率点；静音曲目返回 `None`。
     - 支持 `DecodeCancelToken`（每个音频块检查取消，立即中止原生循环或 FFmpeg 子进程）与进度回调 `Fn(f32)`（`0.0..=1.0`，限频发射避免通道风暴）。
   - 纯函数查询接口：`SpectrogramData::sample_db(channel_mode, lane, time_norm, hz) -> f32`、`SpectrogramData::render_rgba(...)`（按 `FreqScale`、`floor_db`、`ceiling_db`、`max_hz`、`palette`、时间对齐参数生成 RGBA/BGRA 像素缓冲，供 GPU 纹理与 PNG 导出共同复用）。
2. **定点起播与定位恢复扩展（`crates/mm-audio/src/player/`）**：
   - `Cmd::Load` 新增 `start_seconds: f64` 字段，透传给已有的 `PlaybackStart::LoadAt(start_seconds)`；新增 `AudioPlayer::load_and_play_at(source, allow_fallback, start_seconds)`（原有 `load_and_play` 传 `0.0`，零破坏现有测试）。
   - `Cmd::Seek` 新增 `resume: bool` 字段，当 `resume == true` 时在 `OutputEngine::seek_inner` 中原子恢复播放（无两次重启、无代际竞态）；新增 `AudioPlayer::seek_and_play_if_generation(seconds, expected_generation)`（原有 `seek_if_generation` 传 `resume: false`，保持进度条拖动原有行为）。

### 6.3 Tier 3 · `crates/mm-app`

- **`PlayerTransport::load_and_play_at` & `seek_and_play_if_generation`**（`crates/mm-app/src/transport.rs`）：转发 `AudioPlayer` 对应方法。
- **`AppService` 窄方法与有界 LRU 缓存**（新建 `crates/mm-app/src/spectrogram_ops.rs`，遵守决策 #30）：
  - `SpectrogramCache`（`Mutex<Lru>`，**工程裁定总字节上限 `128 MB`、最多 `12` 份 `Arc<SpectrogramData>`**——足以完整容纳 6 首立体声对比 `~75.6 MB` 及切歌余量，避免活跃标签缓存抖动）：键为 `(track_id, file_size, file_mtime, cue_start_ms, cue_end_ms, fft_size, window)`，文件变更自动失效。
  - `AppService::analyze_spectrogram(&self, track_id: i64, fft_size: usize, window: WindowKind, cancel: DecodeCancelToken, on_progress: impl Fn(f32) + Send + 'static) -> impl Future<Output = Result<Arc<SpectrogramData>, RpcErrorPayload>>`（以及对应 `_blocking` 形式）：
    - 查曲目详情（`track_detail`）、检查文件可读与文件戳、解析 CUE `start_ms` / `duration_ms`、命中缓存立即返回 `Arc`；
    - 未命中时，在 Tokio blocking 池执行 `mm_audio::spectrogram::compute_spectrogram`：非 CUE 格式先走进程内原生解码；若需回退 FFmpeg 且库中 `sample_rate`/`channels` 缺失或文件戳已变，则先通过 `mm_media::probe_audio_file` 探测真实原生采样率/声道，再传入 `mm_media::resolve_ffmpeg_binary()`（无 FFmpeg 且原生解码失败时返回清晰 `MediaUnavailable` 错误），成功后写入 LRU 缓存。
  - 提供 `#[cfg(any(test, feature = "test-support"))]` 辅助方法 `seed_spectrogram_for_test(track_id, Arc<SpectrogramData>)`，让 UI 集成测试与 Metal 像素探针无需调用外部 FFmpeg 即可确定性测试全部 4 种对比模式、色阶、缩放、准星和 PNG 导出！

### 6.4 Tier 4 · `crates/mm-ui-kit`

- **`theme.rs`**：新增 `SpectrogramOverlayPalette` 与 `MonoTheme::spectrogram_overlay(&self) -> SpectrogramOverlayPalette`。
- **`components/plot_canvas.rs`**（唯一允许 `canvas(` 的 Layer-2 组件，遵守 Rule 5）：
  - `PlotPainter::draw_image(&mut self, clip: PlotRect, image_rect: PlotRect, image: Arc<RenderImage>)`：内部封装 `window.paint_image(...)`（`gpui-fast` / `gpui-pre` 签名完全一致），支持 GPU 硬件零拷贝裁剪与缩放（直接支撑 60fps 缩放平移与 A/B 卷帘！）。
  - `PlotCanvas` 交互扩展（按需链式挂接，不破坏项目 ② 三个实时插件的现有调用）：
    - `.on_scroll(impl Fn(PlotScrollEvent, &mut Window, &mut App) + 'static)`（提供局部 `PlotPoint`、滚轮 `delta_y`、`shift` / `secondary` 修饰键）；
    - `.on_mouse_down(impl Fn(PlotMouseEvent, &mut Window, &mut App) + 'static)`（局部 `PlotPoint`、`click_count` 供双击 1:1、`modifiers`）；
    - `.on_mouse_up(impl Fn(PlotMouseEvent, &mut Window, &mut App) + 'static)`（局部 `PlotPoint`）；
    - 现有 `.on_hover(...)` 保持不变，新增局部坐标边界信息使拖拽与悬停都能获取当前画布尺寸 `(w, h)`。

### 6.5 Tier 5 & 7 · `mm-plugin-api` 与外壳接线

- **`HostServices`（`crates/mm-plugin-api/src/host.rs`）**新增 1 个通用方法（项目 ③ 频谱点击试听 & 项目 ④ 歌词点击跳转共用）：
  - `fn seek_or_play_track(&self, track_id: i64, seconds: f64, cx: &mut App);`
- **`WorkbenchState` & `WorkbenchHost`（`crates/mm-ui`）**：
  - 若 `player_snapshot.track_id == Some(track_id)` 且 `player_snapshot.status != PlayerStatus::Error` 且 `player_snapshot.status != PlayerStatus::Idle`：调用 `WorkbenchState::seek_and_play(seconds, cx)`（内部经 `PlayerTransport::seek_and_play_if_generation` 原子定位并恢复播放）；
  - 否则调用 `WorkbenchState::play_track_at(track_id, seconds, cx)`（复用 `play_track` 队列投影与 `PlaybackClock`，内部调用 `transport().load_and_play_at(source, fallback, seconds)`）。
- **插件注册**（遵守 AGENTS.md §2 的 2 行接入契约）：
  - `Cargo.toml` `[workspace.dependencies]` 新增 `mm-plugin-spectrogram` 与 `cosmic-text = "0.19.0"`；
  - `crates/mm-ui/Cargo.toml` 新增依赖并转发 `test-support`；
  - `crates/mm-ui/src/plugins/mod.rs` 的 `builtin_plugins()` 新增 `mm_plugin_spectrogram::plugin()`（紧跟在 `oscilloscope` 之后，`PluginCategory::Analyze` 组内）。

### 6.6 Tier 6 · `crates/plugins/spectrogram/` 模块划分

为严守单文件 `<= 1200` 非测试行规则，拆分为职责清晰的 6 个模块：

- `src/lib.rs`：插件定义、`PluginManifest`、`run_command`（`open` / `inspect`）、`tab_subject_changed`、测试钩子导出。
- `src/state.rs`：`SpectrogramTabState`（`follow`, `track_ids`, 全部配置字段与默认值 + `reset_defaults()`）、视口缩放/平移状态 `ViewportState`、拖拽状态机（卷帘 / 平移 / 轻点判别）。
- `src/colormap.rs`：从 `Arc<SpectrogramData>` 生成 BGRA `Arc<RenderImage>` GPU 纹理（含单曲、分声道、A−B 差值纹理）及像素重采样函数（Linear / Log / Mel，时间对齐与混合采样率对齐）。
- `src/render.rs`：响应式布局计算器（单曲 / 分声道 / 叠放 / 并排含 `< 480px` 自动回退 / 卷帘 / 差值）与纯 `PlotPainter` 绘制函数（图像、网格、16k/20k 参考线、Nyquist 边界、刻度、色阶条、播放头、卷帘手柄、同步准星）。
- `src/view.rs`：`SpectrogramView` GPUI 实体、异步解码任务与 `DecodeCancelToken` 管理、面板内局部加载进度条（**工程裁定：不调用 `begin_long_task`/`end_long_task`**，避免只读分析触发退出拦截弹窗并误报“转码队列”）、GPU 纹理生命周期管理（每次替换纹理与视图关闭时调用 `cx.drop_image` 释放旧纹理）、`⚙` 配置弹窗、`HostEvent::{PlayerChanged, LibraryChanged}` 订阅与播放头轻量同步。
- `src/export.rs`：高清 Spek 风格 PNG 合成器（复用 `colormap.rs` 像素渲染 + `image::RgbaImage` + `cosmic-text` 全 Unicode/CJK/RTL 字体光栅化 + 原子写盘）。
- `messages/spectrogram.<locale>.json`（10 种完整语言目录，与 `mm-i18n` 校验对齐）。

---

## 7. 边界情况与错误处理

1. **空态（跟随模式且当前无播放曲目）**：显示清爽 `EmptyState`（引导开始播放一首曲目，或在曲库右键选择曲目分析），0 后台任务、0 动画帧。
2. **文件缺失 / 损坏 / FFmpeg 侧车不可用**：在对应曲目卡片内展示紧凑 `AlertBanner`（`AlertTone::Err`）并提供「重试」按钮；多曲对比时单首失败不影响其他曲目正常渲染。
3. **快速切换曲目 / 修改 FFT 参数 / 关闭标签**：立即触发旧任务的 `DecodeCancelToken::cancel()` 并递增 `load_generation`，静默丢弃过期结果，不闪烁旧图、不遗留僵尸 FFmpeg 进程（复用 `mm-audio` 现有 `GLOBAL_FFMPEG_REAPED` 保障）。
4. **CUE 整轨分轨**：严格传入 `cue_start_ms` 与 `cue_end_ms - cue_start_ms`，只解码当前分轨区间，时长与时间轴从 `0:00` 起算至分轨时长；点击试听传入分轨相对秒数（与 `AudioPlayer` 契约一致）。
5. **静音 / 极短音轨（`< 100 ms`）**：除零与空帧保护，稳定产出 0 能量栅格，`measured_cutoff_hz = None`，`clipped_samples = 0`，不发生 `NaN` / `Infinity` 坐标或 panic。
6. **大声道数（5.1 / 7.1）**：`SplitChannels` 模式下每声道按固定最小高度纵向叠放并允许容器滚动，声道标签复用 `mm_audio::analysis::channel_labels`（`L, R, C, LFE, SL, SR, BL, BR`）。
7. **曲库重载（`HostEvent::LibraryChanged`）**：若曲目文件时间戳（mtime/size）变化或标签标题修改，自动刷新规格与缓存（未变化时直接命中 LRU，不重跑解码）。

---

## 8. 测试与验收标准

1. **引擎与缓存单元测试（`mm-audio` & `mm-app`）**：
   - 纯正弦波合成测试（如 1 kHz + 18 kHz 正弦）：验证 `compute_spectrogram` 峰值频率位置准确、18 kHz 上方衰减正确、`measured_cutoff_hz` 落入合理误差带、削波计数精确。
   - 超长流自适应 2:1 列合并测试：验证列数永不超过 `max_columns`，无 OOM。
   - 取消测试：`DecodeCancelToken` 触发后返回 `Cancelled` 且无活跃 FFmpeg 残留。
   - CUE 切片解码测试（归入 `nextest` `media-tools` 串行组）。
   - `AppService` LRU 缓存命中/容量驱逐/文件戳失效测试、`load_and_play_at` 虚拟时钟起播位置测试。
2. **插件 UI 集成测试（`crates/mm-ui/tests/plugins/spectrogram.rs`）**：
   - `+` 打开跟随标签、切歌自动更新、再次 `+` 去重聚焦；
   - 曲库右键单选与多选（含 `> 6` 首上限保护与去重聚焦）；
   - `⚙` 自治配置切换（6 色阶、3 刻度、dB 范围、声道模式、4 种对比模式）+ `TabRecord.state` 持久化 + 还原默认；
   - 滚轮缩放（时间/频率）+ 拖拽平移 + 双击 1:1 + 轻点调用 `seek_or_play_track`；
   - 响应式布局几何审计（`en-US` / `zh-Hans` / `ar`，宽屏 `680px` 与窄屏 `220px`，零文本重叠、零越界裁切）；
   - 高清 PNG 导出测试（验证合法 PNG 头、预期分辨率、非纯色热力像素与标题区域已绘制，不弹系统窗口）。
3. **离屏 GPU 渲染像素探针（`crates/mm-ui/tests/rendering.rs`）**：
   - 新增 `spectrogram_renders_heatmap_diff_and_wipe_pixels`，在真实 Metal/WGPU 离屏渲染器下验证 `Spek` 热力图、`A−B` 差值图与 `Mono` 浅色/深色主题像素差异与可读性。
4. **全量守卫门禁**：
   - `bash scripts/guardrails.sh --full` 100% 通过（含全部 9 条规则、5 组 Clippy、Windows 交叉目标、`cargo machete`、`cargo deny`、全部 `nextest` 与 `rendering`、`rustdoc`）。

---

## 9. 留给实施者（What's Left to the Builder）

- `PlotCanvas` 指针/滚轮事件结构体的精确字段命名与事件冒泡细节。
- `measured_cutoff_hz` 95th-percentile 包络噪声底与连续频点判定常量的具体微调（需通过 16 kHz / 20 kHz 截断与全频带合成信号单元测试校准）。
- `cosmic-text` 字体族回退顺序与导出 PNG 的精确边距/字号排版常量。
- `crates/mm-ui/examples/playground.rs` 新增 `--scene spectrogram` 离线预览场景与 `AGENTS.md` / `README.md` / `mm-i18n` 快照测试更新（同步检查受新增插件影响的 `mm-ui` 菜单/空停靠区/命令面板测试）。
