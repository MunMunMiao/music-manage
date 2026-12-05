# 歌词查看器 / 编辑器（项目 4/4）设计文档

> 日期：2026-12-05
> 状态：已按用户原则与 Builder Check 修订，待最终确认
> 范围：`mm-taglib` 安全 C++ 桥接（ID3v2 `SYLT`、MP4 freeform `UNSYNCEDLYRICS`、ASF 二进制 `WM/Lyrics_Synchronised`）、`mm-media::lyrics`（LRC/双语解析、互斥跨格式有轴/无轴标签路由、旁车 `.lrc` 原子读写与统一撤销日志集成）、`mm-app` 窄服务方法、内置双模式插件 `crates/plugins/lyrics`（`mm-plugin-lyrics`）、外壳接线与测试验证。

---

## 1. 意图与设计原则

`music-manage` 已具备完整的标签属性编辑器、封面查看器、实时音频仪表与离线声学频谱分析仪，但在日常听歌与整理曲库时仍缺少专门的歌词工作台。本插件围绕**极简心智模型**设计——本质就是**读标签、看歌词、编歌词、写标签**：

1. **一首歌只有一份歌词，有轴与无轴严格互斥**：
   - 编辑时只需在 **`有时间轴（Synced）`** 与 **`无时间轴（Unsynced）`** 两个模式间切换（不保留两份平行草稿）；
   - 不同音频容器仍严格写入各自的标准标签（如 MP3 的 `SYLT` vs `USLT`、FLAC 的 `LYRICS` vs `UNSYNCEDLYRICS`、M4A 的 `©lyr` vs freeform `UNSYNCEDLYRICS`、WMA 的 `WM/Lyrics_Synchronised` vs `WM/Lyrics`）；
   - **保存一种模式时，自动删除另一种对应的标签**，一首歌绝不残留两份互相冲突的内嵌歌词。
2. **沉浸同步跟唱与点句跳播**：随当前播放自动加载歌词、高亮并平滑跟随当前句、自然呈现双语译文，且支持**点击任意一句歌词立即跳转播放**（复用项目 ③ 已落地的 `HostServices::seek_or_play_track`）。
3. **跟播打轴与源码直编一体**：有时间轴模式提供「跟播打轴（Tap-to-Sync）」与「LRC 源码（Raw）」双子视图，无时间轴模式提供纯文本编辑器，完整纳入统一撤销日志（内嵌与 `.lrc` 均可 `⌘Z` 原子撤销）与未保存保护。

---

## 2. 目标、非目标、反目标

### 目标

1. 提供独立内置双模式插件 `mm-plugin-lyrics`（id `"lyrics"`，category `PluginCategory::View`，默认停靠区 `DockZoneId::Right`）：
   - 停靠区 `+` / `⌘K` 打开「跟随当前播放」的查看标签；
   - 曲库右键单选提供「查看歌词」与「编辑歌词」（多选时置灰不可用）；
   - 查看态右上角一键切换至编辑态（跟随标签切换编辑时自动锁定当前曲目，退出/保存后恢复跟随；离开或关闭前受未保存保护）。
2. 在 `mm-taglib` 现有安全 C++ 边界内补齐原生 ID3v2 `SYLT`（双向映射 `SYNCEDLYRICS`，保留毫秒精度且非歌词编辑零损）、MP4 freeform `UNSYNCEDLYRICS`、ASF 标准二进制 `WM/Lyrics_Synchronised`（`BytesType` UTF-16LE）读写，**零新增 C FFI 结构体、零新增外部 crate、零 SQLite 迁移**。
3. 在 `mm-media::lyrics` 提供纯 Rust LRC/双语/偏移解析器、互斥跨格式标签路由规划器、以及同目录 `<曲名>.lrc`（CUE 分轨为 `<cue_stem>.track<NN>.lrc`）原子读写（支持 UTF-8 / UTF-8 BOM / UTF-16 LE/BE BOM）。
4. 在 `mm-media::metadata_edit` 的 `TrackSnapshot` JSON 中扩展可选 `sidecar_lrc` 快照与 `SidecarLrc` 变体（零 SQLite 迁移），使内嵌标签与 `.lrc` 旁车（含 CUE 分轨）**统一享受按路径写锁、跨标签刷新与 `⌘Z` 原子撤销**。
5. 在应用设置中注册**「歌词」插件设置页**（并同步在每标签 `⚙` 弹窗中快捷暴露），明确分离 **「从哪读取」**（内嵌优先 / 旁车 `.lrc` 优先 / 仅内嵌 / 仅旁车 `.lrc`）与 **「保存到哪」**（固定保存到音频标签 / 固定保存到独立 `.lrc` / 同时保存），跨标签全局持久化在既有 SQLite `settings` 表（`"plugin.lyrics"`，零迁移）；同时支持每标签独立外观配置 + **还原默认**，宽屏到 `220px` 窄停靠区全响应式自适应。

### 非目标

- 在线歌词搜索 / 网络抓取（仅做本地双源：内嵌标签 + 同目录 `.lrc`）。
- 批量多曲歌词编辑（编辑仅针对单首曲目）。
- 逐字卡拉OK（Enhanced LRC `<mm:ss.xx>` 词级动效）：读取时剥离行内词级尖括号时间戳保证句子干净可读。
- 自动在音频目录生成 `.txt` 无轴旁车文件（无轴歌词写入对应内嵌标签；仍支持通过文件对话框手动导入 `.txt`）。
- 同首歌多槽位共存管理（不提供顶部多槽位切换胶囊或“保留另一份旧标签”选项）。

### 反目标（出现任一即视为失败）

- 保存有轴后仍残留旧无轴标签，或保存无轴后仍残留旧有轴标签（违背互斥写入原则）。
- 在非歌词编辑（如属性页修改 `TITLE`、批量规则、AI 改标签）时破坏既有 MP3/WAV/AIFF/DSF/TTA 的 `SYLT` 帧（含多语言/事件/帧级 `SYLT` 或毫秒精度）。
- 用户手动滚动翻看其他段落歌词时，播放器强行抢回滚动条。
- 在文本输入框打字时触发全局播放/删除等快捷键（忘记调用 `host.services().note_text_editing`）。
- 未保存草稿在关闭标签或退出应用时静默丢失（未接入 `Plugin::has_unsaved_changes`）。
- 破坏任意仓库守卫规则（DAG、`#![forbid(unsafe_code)]` 限于 `mm-taglib` 外、Rule 3/4/5/9、单文件 ≤ 1200 非测试行、决策 #29/#30、10 语言 i18n 完整对齐）。

---

## 3. 约束（来自仓库规则）

- **FFI 与安全边界（决策 #8）**：唯一允许 `unsafe` 的 crate 仍是 `crates/mm-taglib`；新增 C++ 桥接逻辑必须包在 `guarded_read` / `guarded_write`（捕获所有 C++ 异常、复用 `taglib_rw_mutex()`）内，不暴露任何 `pub unsafe fn`。
- **数据库与编辑日志边界（决策 #28、#29、#30）**：不新增 SQLite 表或迁移（`TrackSnapshot` 为 JSON 序列化扩展且带 `#[serde(default)]` 向后兼容）；编辑日志由 `mm-media` 写入（UI 编辑传空 summary 由展示层本地化，遵守决策 #29）；`mm-app` 暴露窄方法，UI/插件不触碰引擎句柄。
- **UI 组件与 Token 契约（Rule 3 / 5 / 9）**：使用 `gpui-component` `Input`（多行源码/纯文本编辑）、`MonoButton`、`AnchoredPopover`、`compact_select_end`、`MonoSegmentedTabs`、`Switch`、`AlertBanner`、`EmptyState`、`StatusBadge`；`.test_support()` 必须在 `.track_focus(&handle)` 之前；零裸 `px(<literal>)` 或原始颜色构造函数；单文件非测试行 `<= 1200`。
- **零新增锁文件依赖**：纯 Rust 实现 LRC 解析，复用工作区已有的 `rfd` 弹出导入/导出文件框（受 `native_dialogs_enabled` 门控）。

---

## 4. 技术实现方案对比（Approaches）

| 方案 | 核心机制 | 优点 | 权衡与局限 |
| :--- | :--- | :--- | :--- |
| **方案 ①（已采纳）· `mm-taglib` 轻量 C++ 桥接 + `mm-media::lyrics` + 扩展 `TrackSnapshot` 统一撤销** | 在 `mm_taglib.cpp` 内将 ID3v2 `SYLT` ↔ `SYNCEDLYRICS`、MP4 `----:com.apple.iTunes:UNSYNCEDLYRICS` ↔ `UNSYNCEDLYRICS`、ASF 二进制 `WM/Lyrics_Synchronised` ↔ `SYNCEDLYRICS` 映射进 `PropertyMap`；`mm-media::lyrics` 实现 LRC 解析、互斥路由器与 `.lrc` 原子读写；通过 `TrackSnapshot` 可选旁车字段复用既有写锁与撤销日志 | 0 新 C ABI 结构体、0 SQLite 迁移、0 新外部 crate；内嵌与 `.lrc` 全部统一进 `GLOBAL_WRITE_GATE` 与 `⌘Z` 撤销；原生合标支持 MP3 `SYLT` / FLAC `UNSYNCEDLYRICS` / M4A freeform / ASF 二进制 `WM/Lyrics_Synchronised` | 需在 `mm_taglib.cpp` 内做好 `SYLT` 差异比对与 ASF 二进制 UTF-16LE 编解码（由 `mm-taglib` 单元测试锁死） |
| **方案 ② · 独立歌词 FFI 结构体 + SQLite `track_lyrics` 表** | 扩充新 C ABI 结构与新数据库表缓存歌词 | 可在数据库层全文检索歌词 | 维护两套真相源与第二套撤销/锁逻辑，单曲直读文件仅 1–3 ms，过度设计 |
| **方案 ③ · 不改 `mm-taglib`，仅用现有 `PropertyMap` 文本键** | 跳过 C++，MP3 仅写 `USLT` / `TXXX` | 少写约 120 行 C++ | 无法读写 MP3 原生二进制 `SYLT` 或 ASF 二进制 `WM/Lyrics_Synchronised`，违背严格分标签诉求 |

**选择理由**：方案 ① 以最小改动面打通全格式原生标准标签，同时零缝隙复用仓库既有的写锁、扫描缓存与撤销日志体系。

---

## 5. 产品与交互设计

### 5.1 入口与标签生命周期

- **插件清单（`PluginManifest`）**：
  - `id`: `"lyrics"`
  - `name_key`: `"lyrics.name"`（中文：「歌词」 / 英文：「Lyrics」）
  - `icon`: `IconName::Captions`
  - `category`: `PluginCategory::View`
  - `new_tab_command`: `Some("open")`
  - `default_zone`: `DockZoneId::Right`
  - `min_size`: `size(px(220.), px(200.))`
- **命令与菜单**：
  - `"open"`（停靠区 `+` / `⌘K`）：打开「跟随当前播放」的查看标签（`follow = true, mode = View`）；若已存在 `follow == true` 的歌词标签则直接聚焦；标题为 `♪ 歌词`（`lyrics.tab.following`）。
  - `"view"`（曲库右键 `MenuGroup::View`，`order = 30`，排在 `cover-viewer` 10 和 `spectrogram` 20 后；`enabled = |ctx| ctx.track_ids.len() == 1`）：打开该单曲的固定查看标签（同 `(track_id, View)` 去重聚焦）。
  - `"edit"`（曲库右键 `MenuGroup::Edit`，`order = 20`，排在 `properties` 10 后；`enabled = |ctx| ctx.track_ids.len() == 1`）：打开该单曲的固定编辑标签（同 `(track_id, Edit)` 去重聚焦）。
- **跟随态原地编辑**：
  - 在 `follow = true` 的查看标签里点击右上角「编辑」时，若有当前播放曲目，则原地进入编辑态并**临时锁定正在编辑的 `editing_track_id`**（后台切歌不会打断或清空草稿；保存或取消退出编辑态后自动恢复跟随当前播放）。
- **`tab_subject_changed`**：比较 `follow`、`track_id` 与初始 `mode`（不含纯 `⚙` 配置字段，调字号/对齐不会重挂载视图）。

### 5.2 互斥标签读写路由（单一真相源）

#### 读取规则（单份歌词解析）
每首曲目加载时，按确定优先级解析出**唯一一份当前歌词**（顶部只展示一个轻量只读来源徽标，例如 `SYLT`、`USLT`、`LYRICS`、`UNSYNCEDLYRICS`、`.lrc`，不做多槽位切换）：

- **CUE 分轨**：**仅读取分轨旁车 `<cue_stem>.track<NN>.lrc`**（如 `Album.track01.lrc`），绝不读取整张专辑底层音频文件的内嵌标签，避免把专辑级标签误显示到每一首分轨。
  - **普通独立音频文件**：按全局插件设置 **「从哪读取（`LyricsReadSource`）」** 解析唯一一份当前歌词：
    - **`EmbeddedFirst`（默认）**：优先读音频内嵌标签，若无则回退读同目录 `<audio_stem>.lrc`；
    - **`SidecarFirst`**：优先读同目录 `<audio_stem>.lrc`，若无则回退读音频内嵌标签；
    - **`EmbeddedOnly`**：仅读音频内嵌标签（忽略 `.lrc`）；
    - **`SidecarOnly`**：仅读同目录 `<audio_stem>.lrc`（忽略内嵌标签）。
  - **内嵌来源内部优先级（宽进：覆盖全部官方标准与主流生态别名）**：若外部工具遗留同时存在有轴与无轴两个标签，自动优先读取**有轴标签**，无有轴再读无轴标签：
    - **ID3v2（MP3 / AIFF / WAV / DSF / TTA）**：有轴优先读 `SYNCEDLYRICS`（`SYLT`）及 `SYNCED LYRICS` / `SYNCHRONIZEDLYRICS` / `SYNCHRONISEDLYRICS`，其次读 `USLT`（含无描述 `LYRICS`、带描述 `LYRICS:<DESC>`、被 `PropertyMap` 丢弃的特殊描述 `USLT` 帧、FFmpeg `LYRICS-<lang>` 与字面 `USLT`，按是否含 `[mm:ss]` 自动判别有轴/无轴），最后回退 `UNSYNCEDLYRICS` / `UNSYNCED LYRICS` / `UNSYNCHRONISEDLYRICS` / `UNSYNCHRONIZEDLYRICS`。
    - **FLAC / OGG / Opus / APE / WavPack / MPC**：有轴读 `SYNCEDLYRICS` / `SYNCED LYRICS` / `SYNCHRONIZEDLYRICS` / `SYNCHRONISEDLYRICS` 或含 `[mm:ss]` 的 `LYRICS` / `LYRICS:*` / `LYRICS-*` / `USLT`；无轴读 `UNSYNCEDLYRICS` / `UNSYNCED LYRICS` / `UNSYNCHRONISEDLYRICS` / `UNSYNCHRONIZEDLYRICS` / `USLT` 或不含时间轴的 `LYRICS` / `LYRICS:*` / `LYRICS-*`。
    - **M4A / MP4 / ALAC**：有轴优先读 `SYNCEDLYRICS`（freeform `----:com.apple.iTunes:SYNCEDLYRICS` 及别名），其次含 `[mm:ss]` 的 `©lyr`（`LYRICS`）或 `USLT`；无轴优先读不含时间轴的 `©lyr`（`LYRICS`），其次 freeform `UNSYNCEDLYRICS` / `UNSYNCED LYRICS` / `UNSYNCHRONIZEDLYRICS` / `UNSYNCHRONISEDLYRICS` / `USLT`。
    - **WMA（ASF）**：有轴读 `SYNCEDLYRICS`（`WM/Lyrics_Synchronised`）或含时间轴的 `LYRICS`（`WM/Lyrics`）；无轴读不含时间轴的 `LYRICS`（`WM/Lyrics`）或 `USLT` / `UNSYNCEDLYRICS` / `UNSYNCED LYRICS`。

#### 互斥写入规则（保存一种，必删另一种）
保存时根据编辑器所选模式 **`LyricsKind::Synced`** 或 **`LyricsKind::Unsynced`**（若正文全空则为 **清除**），执行严格互斥写入：

| 格式族 | 保存 `Synced`（有时间轴） | 保存 `Unsynced`（无时间轴） | 保存空内容（清除） |
| :--- | :--- | :--- | :--- |
| **MP3 / AIFF / WAV / DSF / TTA (ID3v2)** | 写 `SYNCEDLYRICS`（原生 `SYLT`）<br>**删** `LYRICS`（`USLT`）及 `UNSYNCEDLYRICS` | 写 `LYRICS`（原生 `USLT`）<br>**删** `SYNCEDLYRICS`（`SYLT`）及 `UNSYNCEDLYRICS` | **删** `SYNCEDLYRICS` + `LYRICS` + `UNSYNCEDLYRICS` |
| **FLAC / OGG / Opus / APE / WavPack / MPC** | 写 `LYRICS`<br>**删** `UNSYNCEDLYRICS` / `UNSYNCHRONISEDLYRICS` / `SYNCEDLYRICS` | 写 `UNSYNCEDLYRICS`<br>**删** `LYRICS` / `SYNCEDLYRICS` / `UNSYNCHRONISEDLYRICS` | **删** 上述全部歌词键 |
| **M4A / MP4 / ALAC** | 写 `SYNCEDLYRICS`（freeform `----:com.apple.iTunes:SYNCEDLYRICS`）<br>**删** `LYRICS`（`©lyr`）及 `UNSYNCEDLYRICS` 与残留别名 | 写 `LYRICS`（原生 `©lyr`，兼容 Apple Music / iTunes / Poweramp）<br>**删** `SYNCEDLYRICS` 及 `UNSYNCEDLYRICS` 与残留别名 | **删** `SYNCEDLYRICS` + `LYRICS` + `UNSYNCEDLYRICS` 及残留别名 |
| **WMA (ASF)** | 写 `SYNCEDLYRICS`（二进制 `WM/Lyrics_Synchronised`）<br>**删** `LYRICS`（`WM/Lyrics`） | 写 `LYRICS`（`WM/Lyrics`）<br>**删** `SYNCEDLYRICS`（`WM/Lyrics_Synchronised`） | **删** `SYNCEDLYRICS` + `LYRICS` |
| **CUE 分轨** | 写入 `<cue_stem>.track<NN>.lrc` | 提示 CUE 仅支持有轴 `.lrc` 旁车（禁保存） | 删除 `<cue_stem>.track<NN>.lrc` |

- **二进制帧 `[offset:]` 自动烘焙**：写入 ID3v2 `SYLT` 或 ASF `WM/Lyrics_Synchronised` 时，因二进制同步帧不支持 LRC 头部的 `[offset:+/-ms]`，`plan_lyrics_write` **自动将 `[offset:]` 烘焙到每一行时间戳**（截断 `>= 0 ms`）后再写入，保证同步不偏移。
- **读取源与保存目标严格独立（严格遵守「保存到哪」插件设置，绝不暗中覆写）**：
  - 插件设置 **「保存到哪（`LyricsSaveTarget`）」** 决定保存去向，与当前歌词是从哪里读取的完全解耦（例如：可设置为「从旁车 `.lrc` 读取，固定保存到音频标签」用于一键归档进 Tag，也可设置为「从音频标签读取，固定保存到独立 `.lrc`」）：
    - **`EmbeddedOnly`（默认：固定保存到音频标签）**：无论当前歌词来自内嵌还是 `.lrc`，保存时始终只写入音频内嵌标签（执行上表有轴/无轴互斥写入），绝不修改或误删磁盘上的 `.lrc`；
    - **`SidecarOnly`（固定保存到独立 `.lrc`）**：保存有轴歌词时原子写入 `<audio_stem>.lrc`、保存空白时删除 `<audio_stem>.lrc`（绝不修改音频内嵌标签）；若当前处于「无时间轴」模式，则禁用保存并清晰提示「独立 `.lrc` 仅支持有时间轴歌词，请打轴或将保存到哪切换为音频标签」；
    - **`EmbeddedAndSidecar`（同时保存到音频标签与独立 `.lrc`）**：保存有轴时同时写内嵌有轴标签（删旧无轴标签）并写 `<audio_stem>.lrc`；保存无轴时仅写内嵌无轴标签（删旧有轴标签，不生成 `.lrc`）；保存空白时同时清理内嵌歌词标签与 `.lrc`。
  - **CUE 分轨特例**：因 CUE 整轨无单曲内嵌标签，CUE 曲目始终读取与保存 `<cue_stem>.track<NN>.lrc`（并在保存栏明确标注目标为 `→ <cue_stem>.track<NN>.lrc`）。

### 5.3 查看模式（Viewer）

- **顶部紧凑栏**：
  - 左侧：曲目标题（跟随态带 `♪`）+ 轻量只读来源徽标（如 `SYLT`、`USLT`、`LYRICS`、`UNSYNCEDLYRICS`、`.lrc`）；
  - 右侧：编辑按钮（`编辑` / 窄屏图标 `✎`，仅存在有效曲目时可用）+ `⚙` 自治配置按钮。
- **有轴歌词正文**：
  - 逐行渲染；若同一时间戳连续出现 2 行（如日/中或英/中双语）且开启「显示双语译文」，自动合并为同一可点击块（主行 + 柔和副行）；
  - 当前播放句高亮背景 + 粗体，前置/后续句使用 `theme.fg_2` / `theme.fg_3`；
  - **点击任意一句**：调用 `host.services().seek_or_play_track(track_id, effective_line_secs, cx)`（扣除当前预览偏移 `offset_ms`，实现“点哪句唱哪句”，暂停态原子恢复播放）；
  - **智能自动滚动**：仅当 `auto_scroll == true` 且当前句变化且用户近 5 秒未手动滚轮滚动时，平滑定位当前句至视口偏中上方；用户手动滚轮浏览其他段落时暂停跟滚 5 秒并在右下角浮现小胶囊 **`↺ 回到当前句`**，点击立即跳回并恢复跟滚。
- **无轴歌词正文**：清爽多行阅读排版（遵守字号与对齐设置，自然折行）。
- **空态**：
  - 跟随模式无播放曲目：引导开始播放或从曲库右键打开歌词；
  - 当前曲目无歌词：显示 `EmptyState` 并附快捷按钮「开始编辑歌词」与「导入 `.lrc`」。
- **播放进度轻量同步**：仅当 `app.transport().state().status == PlayerStatus::Playing` 且当前查看/打轴的是正在播放的曲目时，以 ~15 Hz（`66 ms`）轻量刷新当前句索引；其余状态 **0 后台定时器**。

### 5.4 编辑模式（Editor，仅单曲）

顶部提供清晰的一级模式切换（`MonoSegmentedTabs`）：**`有时间轴`** | **`无时间轴`**。
- 从 **`有时间轴` → `无时间轴`**：自动剥离全部时间戳转为干净纯文本（不保留旧时间轴）。
- 从 **`无时间轴` → `有时间轴`**：将当前纯文本逐行载入有时间轴工作台，准备打时间戳或直接编辑 LRC。

#### A. 有时间轴模式（Synced）
提供轻量二级切换：**`跟播打轴（Tap）`** | **`LRC 源码（Raw）`**（共享同一内存 `LyricsDraft`，实时同步）：
- **跟播打轴（`editor_tap.rs`）**：
  - 紧凑工具条：`⏱ 打轴 (Space)`（将当前播放时间写入选中行并跳至下一行）、`▶ / ⏸`、`↺ -3s`、`-100ms` / `+100ms`、`清除行时间`、`烘焙偏移`（有非零偏移时显示）；
  - 逐行列表：等宽时间戳 `[mm:ss.xx]`（未打轴 `[--:--.--]`）+ 歌词正文；单击选中、双击时间戳跳播试听；焦点在打轴列表时支持 `↑/↓` 与 `Space` 快速打轴。
- **LRC 源码（`editor_raw.rs`）**：
  - 工具行：`导入 .lrc / .txt`、`导出 .lrc`、`按时间排序`；
  - 多行 `gpui-component` `Input`（获焦时自动上报 `host.services().note_text_editing(true, cx)`，失焦/退出/销毁恢复 `false`）。
- **校验防护**：在有时间轴模式下，若正文非空但尚无任何合法 `[mm:ss]` 时间戳，底部提示「请先打时间戳，或切到无时间轴模式保存」并禁用保存按钮（避免误将纯文本当有轴写入）。

#### B. 无时间轴模式（Unsynced）
- 工具行：`导入 .txt`、`清空`；
- 多行 `gpui-component` `Input` 纯文本编辑区（同样受 `note_text_editing` 焦点保护）。

#### 统一底部保存栏（极简零负担）
- 左侧：**实时目标标签徽标**（由纯函数 `plan_lyrics_write` 生成，例如 `→ SYLT`、`→ USLT`、`→ UNSYNCEDLYRICS`、`→ LYRICS + .lrc`、`→ 清空歌词`），一目了然、所见即所写；
- 右侧：`还原`、`退出编辑`、`保存`（有变更且合法时主色高亮；保存成功写入统一撤销批次并调用 `host.services().set_last_edit_batch_id(Some(batch_id), cx)` + `reload_after_write(cx)` + `ToastTone::Ok`）。
- **未保存保护**：编辑态有改动时同步脏标记至插件 `TabStore` 并调用 `host.services().drafts_changed(cx)`；`Plugin::has_unsaved_changes` 返回 `true`，标签标题自动显示未保存圆点，关闭标签或退出应用时触发外壳内置未保存确认弹窗。

### 5.5 插件全局设置 + 每标签 `⚙` 快捷设置（含还原默认）

#### A. 全局插件设置（应用设置 →「歌词」设置页，同时在 `⚙` 弹窗顶部快捷同步）
持久化存储在既有 SQLite `settings` 表（键 `"plugin.lyrics"`，零迁移），所有已打开与新建的歌词标签即时生效（修改时发射 `HostEvent::PluginSettingsChanged { plugin: "lyrics" }`）；支持在设置页搜索、右键停靠标签「插件设置」直达及 `⌘K` 跳转：

| 设置项 | 字段名 | 可选值（加粗为默认） |
| :--- | :--- | :--- |
| **从哪读取** | `read_source` | **`EmbeddedFirst`**（优先音频标签，无则 `.lrc`） / `SidecarFirst`（优先 `.lrc`，无则音频标签） / `EmbeddedOnly`（仅音频标签） / `SidecarOnly`（仅独立 `.lrc`） |
| **保存到哪** | `save_target` | **`EmbeddedOnly`**（固定保存到音频标签） / `SidecarOnly`（固定保存到独立 `.lrc`） / `EmbeddedAndSidecar`（同时保存到音频标签和 `.lrc`） |

#### B. 每标签独立显示设置（`⚙` 弹窗，随 `TabRecord.state` 持久化）
`⚙` 弹窗包含上述「从哪读取 / 保存到哪」快捷切换（直连全局插件设置）以及本标签外观设置，底部固定提供 **还原默认（Reset to Defaults）**（仅重置配置，保留 `follow`/`track_id`/`mode` 与草稿）：

| 分组 | 字段名 | 可选值（加粗为默认） |
| :--- | :--- | :--- |
| **显示** | `font_size` | `Sm` (12) / **`Md`** (14) / `Lg` (16) / `Xl` (18) |
| **显示** | `align` | **`Center`** / `Left` |
| **显示** | `show_bilingual` | **`true`** / `false` |
| **显示** | `show_timestamps` | **`false`** / `true` |
| **显示** | `auto_scroll` | **`true`** / `false` |
| **显示** | `offset_ms` | 整数毫秒（默认 **`0`**，`-5000 ..= 5000`，步进 `100ms`） |

### 5.6 响应式降级

- **标准宽度（`>= 300px`）**：完整显示曲目标题、来源徽标、`编辑` 文字按钮与横向工具条。
- **窄停靠区（`220px .. 300px`）**：徽标精简为短标签名（`SYLT` / `USLT` / `.lrc`），`编辑` 按钮缩为图标，歌词正文自然折行零横向溢出，工具条自动 `flex_wrap` 折行不重叠。
- **RTL 支持**：阿拉伯语下顶部栏、操作按钮、`⚙` 弹窗锚点与对齐随 `LayoutDirection` 镜像；等宽时间码 `[00:15.80]` 保持标准数字顺序。

---

## 6. 系统架构与跨层契约

### 6.1 Tier 0 · `crates/mm-taglib`

- **C++ 桥接（`crates/mm-taglib/native/mm_taglib.cpp`）**：
  - 新增 `#include <taglib/synchronizedlyricsframe.h>` 与 `#include <taglib/unsynchronizedlyricsframe.h>`。
  - **辅助函数 `find_id3v2_tag(File* raw, bool create)`**：仅对原生 ID3v2 容器返回 `ID3v2::Tag*`（`MPEG::File`、`RIFF::WAV::File`、`RIFF::AIFF::File`、`DSF::File`、`TrueAudio::File`——绝不给 `FLAC::File` 创建 ID3v2 标签）。
  - **毫秒级规范格式化与解析（C++ 辅助）**：
    - `format_sylt_to_lrc(frame)`：将 `AbsoluteMilliseconds` 的 `SYLT` 帧格式化为完整毫秒精度 `[mm:ss.xxx]<text>`（绝不把 `1583ms` 截断为 `1580ms`）；
    - `parse_lrc_to_synched_list(lrc)`：解析 `[mm:ss.xxx]` / `[mm:ss.xx]` / `[mm:ss]` 毫秒时间戳与文本，返回解析出的条目列表及是否存在有效时间戳。
  - **ASF 二进制 `WM_SYNCHRONISED_LYRICS` 编解码（C++ 辅助）**：
    - 解码标准 `ASF::Attribute::BytesType`：`bTimeStampFormat`（1 字节，2 = ms）+ `bContentType`（1 字节，1 = lyrics）+ UTF-16LE NUL 结尾描述串 + 重复条目（UTF-16LE NUL 结尾文本 + 小端 4 字节 `DWORD` 毫秒时间戳）；若遇到非标 `UnicodeType` 也容错可读；
    - 编码为标准 `BytesType` 写入 `WM/Lyrics_Synchronised`，保持与 Windows Media Player / Kid3 / Mutagen 互通。
  - **读取增强（`read_from_handle`）**：
    1. **ID3v2**：查找主 `SYLT` 帧（`Type::Lyrics` 且 `AbsoluteMilliseconds`）；若存在，将 `format_sylt_to_lrc` 结果注入 `PropertyMap` 的 **`SYNCEDLYRICS`**（覆盖可能残留的同名 `TXXX:SYNCEDLYRICS`，确保原生 `SYLT` 权威优先）。
    2. **MP4**：若 `mp4->tag()->contains("----:com.apple.iTunes:UNSYNCEDLYRICS")`，将其字符串列表注入 **`UNSYNCEDLYRICS`**。
    3. **ASF**：若 `asf->tag()->contains("WM/Lyrics_Synchronised")`，解码并注入 **`SYNCEDLYRICS`**。
  - **写入增强（`mm_taglib_set_properties`）**：
    1. **ID3v2 差异无损保护**：
       - 在调用 `file->ref.setProperties(map)` 前，从 `map` 中提取并移除 `SYNCEDLYRICS`（防止 TagLib 写出多余的 `TXXX:SYNCEDLYRICS`）；
       - 找出当前主 `SYLT` 帧（`Type::Lyrics` + `AbsoluteMilliseconds`）并格式化为 `existing_lrc`；
       - **若传入值与 `existing_lrc` 完全一致（或双方均不存在）**：**零操作！** 绝不触碰任何 `SYLT` 帧（彻底保护多语言/事件/帧级 `SYLT` 帧和原始描述字段，使 `TITLE` 等无关标签编辑 100% 无损）；
       - **若传入值为空 / 键缺失（且原主帧存在）**：仅移除该主 `SYLT` 帧（保留其他非主 `SYLT` 帧）；
       - **若传入非空新值**：解析时间戳，若解析出 **0 条合法时间轴**（例如属性页/AI 误传入纯文本），不破坏现有 `SYLT` 并将 `SYNCEDLYRICS` 记入 `unsaved` 返回；若合法，仅替换主 `SYLT` 帧（沿用原主帧 3 字节语言码与 description，新建时默认 `language = "eng"`, description = `""`, UTF-8）。
    2. **MP4**：从 `map` 提取并移除 `UNSYNCEDLYRICS`；非空则 `setItem("----:com.apple.iTunes:UNSYNCEDLYRICS", MP4::Item(values))`，空/缺失则 `removeItem(...)`（不进 `ignoredProps`）。
    3. **ASF**：从 `map` 提取并移除 `SYNCEDLYRICS`；对比原值无变化则跳过，空/缺失则 `removeItem("WM/Lyrics_Synchronised")`，非空合法则编码为二进制 `BytesType` 写入（0 条合法时间轴时记入 `unsaved`），`ignoredProps` 保持为空，**绝不破坏 WMA 撤销**。
  - **安全与测试**：全部位于 `guarded_read` / `guarded_write` 与 `taglib_rw_mutex()` 内，零新 FFI 结构体；在 `crates/mm-taglib/src/lib.rs` 中用 FFmpeg 生成临时 MP3、FLAC、M4A、WMA 文件，完整测试 `SYLT` 毫秒往返、修改 `TITLE` 时非主 `SYLT` 与精度零损、无时间戳写入 `SYNCEDLYRICS` 被拒进 `unsaved_fields`、FLAC/M4A/WMA 互斥读写往返。

### 6.2 Tier 2 · `crates/mm-media`

#### A. 新建 `crates/mm-media/src/lyrics.rs`（导出于 `crates/mm-media/src/lib.rs`）
- **LRC 与纯文本引擎**：
  - `LyricsKind { Synced, Unsynced }`、`LyricsSourceKind { Embedded, SidecarLrc }`
  - `LrcLine { pub time_ms: Option<i64>, pub text: String }`
  - `LrcDisplayGroup { pub time_ms: Option<i64>, pub primary: String, pub translation: Option<String> }`
  - `LrcDocument { pub meta_tags: Vec<(String, String)>, pub offset_ms: i64, pub lines: Vec<LrcLine> }`
  - `parse_lyrics(raw: &str) -> LrcDocument`（支持 `[mm:ss.xxx]`/`[mm:ss.xx]`/`[mm:ss]`、多时间戳展开排序、`[offset:+/-ms]`/`[ti:]`/`[ar:]`/`[al:]`、剥离词级 `<mm:ss.xx>`）
  - `has_valid_timestamps(raw: &str) -> bool`、`format_lrc`、`format_plain_text`、`bake_offset_ms`、`sort_lines_by_time`、`strip_timestamps`、`build_display_groups`、`active_line_index`。
- **旁车 `.lrc` 读写**：
  - `sidecar_lrc_path(audio_path: &Path, cue_path: Option<&Path>, cue_track_number: Option<i64>) -> PathBuf`（普通文件 `<audio_stem>.lrc`，CUE 分轨 `<cue_stem>.track<NN>.lrc`）
  - `decode_lyrics_bytes(bytes: &[u8]) -> Result<String, LyricsError>`（UTF-8 / UTF-8 BOM / UTF-16 LE/BE BOM，单文件上限 `2 MiB`）
  - `read_sidecar_lrc(path: &Path) -> Result<Option<Vec<u8>>, LyricsError>`
  - `write_sidecar_lrc_atomic(path: &Path, bytes: Option<&[u8]>) -> Result<(), LyricsError>`（`Some` 原子同目录临时文件 + `fsync` + `rename`；`None` 安全删除）。
- **互斥路由规划与读写服务**：
  - `LyricsReadSource { EmbeddedFirst, SidecarFirst, EmbeddedOnly, SidecarOnly }`、`LyricsSaveTarget { EmbeddedOnly, SidecarOnly, EmbeddedAndSidecar }`、`LyricsPluginSettings { pub read_source: LyricsReadSource, pub save_target: LyricsSaveTarget }`
  - `LoadedLyrics { pub source: LyricsSourceKind, pub kind: LyricsKind, pub tag_label: String, pub text: String }`
  - `TrackLyricsSnapshot { pub track_id: i64, pub container: String, pub codec: String, pub is_cue: bool, pub sidecar_path: Option<PathBuf>, pub embedded: Option<LoadedLyrics>, pub sidecar: Option<LoadedLyrics> }`（带 `resolve(&self, read_source: LyricsReadSource) -> Option<&LoadedLyrics>`）
  - `SidecarWriteOp { Unchanged, Write(String), Delete }`
  - `LyricsWritePlan { pub embedded_fields: BTreeMap<String, FieldAction>, pub sidecar_op: SidecarWriteOp, pub target_badge: String, pub can_save: bool, pub block_reason: Option<LyricsSaveBlockReason> }`
  - `plan_lyrics_write(snapshot: &TrackLyricsSnapshot, kind: LyricsKind, raw_text: &str, save_target: LyricsSaveTarget) -> LyricsWritePlan`：
    - 纯函数，UI 保存栏实时调用渲染目标徽标与禁用提示，保存执行复用同一计划保证**所见即所写**；
    - 严格遵守 `save_target`（与 `read_source` 完全解耦）、§5.2 互斥删除规则与二进制帧 `[offset:]` 自动烘焙。
  - `load_track_lyrics(db: &LibraryDatabase, track_id: i64) -> Result<TrackLyricsSnapshot, LyricsError>`（普通文件走 `read_audio_summary` 极速 1–3 ms 读属性 + 读旁车 `.lrc`；CUE 分轨跳过 TagLib 只读分轨 `.lrc`）。
  - `save_track_lyrics(db: &LibraryDatabase, data_dir: &Path, track_id: i64, kind: LyricsKind, raw_text: &str, save_target: LyricsSaveTarget) -> Result<SaveLyricsResult, LyricsError>`（统一经 `metadata_edit` 写锁与撤销日志提交，返回 `edit_batch_id: i64`）。

#### B. 统一旁车撤销扩展（`crates/mm-media/src/metadata_edit.rs`）
- 零 SQLite 迁移，仅在 `TrackSnapshot` JSON 结构中增加向后兼容扩展：
  - 新增 `SidecarLrcSnapshot { pub path: String, pub raw_base64: Option<String>, pub preview_text: Option<String> }`；
  - `TrackSnapshot::File` 增加 `#[serde(default, skip_serializing_if = "Option::is_none", rename = "sidecarLrc")] sidecar_lrc: Option<SidecarLrcSnapshot>`；
  - 新增 `TrackSnapshot::SidecarLrc { path: String, #[serde(rename = "rawBase64")] raw_base64: Option<String>, #[serde(rename = "previewText")] preview_text: Option<String> }`（用于纯 `.lrc` 或 CUE 分轨编辑）；
  - `GLOBAL_WRITE_GATE` 同时锁定音频路径与 `.lrc` 路径；
  - `undo_edit_batch` 原子恢复（若 `before.raw_base64` 为 `Some` 则原字节还原，若为 `None` 则删除新生成的 `.lrc`）；
  - `get_edit_batch_diff` 将 `sidecar_lrc` 变更映射为虚拟 diff 键 `SIDECAR_LRC`，编辑历史弹窗开箱可见。

### 6.3 Tier 3 & 5 · `crates/mm-app/src/lyrics_ops.rs` 与 `mm-plugin-api`

- 遵守决策 #30，在 `AppService` 暴露窄方法（异步 + `_blocking`）：
  - `AppService::load_track_lyrics(&self, track_id: i64)`
  - `AppService::save_track_lyrics(&self, track_id: i64, kind: LyricsKind, raw_text: String, save_target: LyricsSaveTarget)`
  - `AppService::get_lyrics_settings(&self)` / `AppService::set_lyrics_settings(&self, settings: LyricsPluginSettings)`（读写 SQLite `settings` 表键 `"plugin.lyrics"`，损坏 JSON 安全回退默认值）
- 在 `crates/mm-plugin-api/src/host.rs` 新增通用 `HostEvent::PluginSettingsChanged { plugin: &'static str }` 与 `HostServices::notify_plugin_settings_changed(&self, plugin: &'static str, cx: &mut App)`（在 `crates/mm-ui/src/plugins/host.rs` 实现），确保设置页或任意标签 `⚙` 修改「从哪读取 / 保存到哪」时，所有已打开的歌词标签即时刷新。
- 每次保存成功（无论改内嵌还是改 `.lrc` / CUE）均发射 `LibraryChanged`，让曲库、属性页与所有打开的歌词标签实时刷新。

### 6.4 Tier 6 & 7 · `crates/plugins/lyrics/` 与外壳接线

- **模块划分**（单文件严守 `<= 1200` 非测试行）：
  - `src/lib.rs`：插件清单（含 `SettingsPageContribution { id: "general", icon: IconName::Captions, ... }`）、`run_command`（`open` / `view` / `edit`）、`settings_page`、`settings_search_entries`、`has_unsaved_changes`、`reconcile_replaced_tab`、`tab_subject_changed`、`test_support`。
  - `src/settings_page.rs`：应用设置 →「歌词」设置页（`从哪读取`、`保存到哪` 与 `还原默认`，即时持久化并广播 `PluginSettingsChanged`）。
  - `src/state.rs`：`LyricsMode { View, Edit }`、`SyncedEditorSubTab { Tap, Raw }`、`LyricsFontSize`、`LyricsAlign`、`LyricsConfig`、`LyricsTabState`、`LyricsDraft`（包含 `kind: LyricsKind`、文本、解析行与脏判别）与插件 `TabStore`。
  - `src/viewer.rs`：查看模式（同步高亮行、双语合并、点击跳播、5s 手动滚轮暂缓 +「回到当前句」悬浮胶囊、无轴阅读、空态）。
  - `src/editor_tap.rs`：跟播打轴工作台（工具条、`Space` 打轴、播放/暂停、`-3s`、`±100ms`、清行时间、烘焙偏移、双击跳播）。
  - `src/editor_raw.rs`：有轴 LRC 源码编辑器 + 无轴纯文本编辑器（多行 `Input` + `note_text_editing` 保护、导入/导出 `.lrc`/`.txt`、排序）与极简底部保存栏（实时目标标签徽标 + 还原/退出/保存）。
  - `src/view.rs`：`LyricsView` 主实体、异步加载/保存与代际竞态保护、`HostEvent::{PlayerChanged, LibraryChanged, PluginSettingsChanged}` 订阅、66 ms 跟播刷新、`⚙` 快捷配置弹窗（含全局读取/保存源与本标签显示项）与顶部栏。
  - `messages/lyrics.<locale>.json`（10 种完整语言目录）。
- **外壳接线**：
  - `Cargo.toml` 新增 `mm-plugin-lyrics`；
  - `crates/mm-ui/Cargo.toml` 添加依赖并转发 `test-support`；
  - `crates/mm-ui/src/plugins/mod.rs` 的 `builtin_plugins()` 新增 `mm_plugin_lyrics::plugin()`。

---

## 7. 边界情况与错误处理

1. **外部工具遗留同时带 `SYLT` + `USLT` 的旧 MP3**：读取时优先展示 `SYLT`；用户编辑并保存为有轴时自动删掉 `USLT`，切换无轴保存时自动写 `USLT` 并删掉 `SYLT`，一键归整干净。
2. **非歌词标签编辑（属性页改 `TITLE` / 批量规则 / AI）**：`mm_taglib_set_properties` 对比 `SYNCEDLYRICS` 未变化时完全不触碰任何 `SYLT` 或 `WM/Lyrics_Synchronised` 帧，保留原有毫秒精度、语言码、描述及非主 `SYLT` 帧。
3. **MP3 仅含 ID3v1**：写入 `SYLT`/`USLT` 时 `find_id3v2_tag(raw, true)` 自动创建 ID3v2.4 标签保存。
4. **只读文件 / 文件缺失**：内嵌不可读但 `.lrc` 存在时降级展示 `.lrc`；保存失败时保留用户草稿不清空并弹 `ToastTone::Err`。
5. **CUE 分轨**：仅读/写 `<cue_stem>.track<NN>.lrc`；在无轴模式下禁用保存并清晰提示 CUE 仅支持保存有轴 `.lrc`。
6. **编码与大文件防护**：`.lrc` 限制 `<= 2 MiB`，支持 UTF-8 / UTF-8 BOM / UTF-16 LE/BE BOM，无法解码时返回明确错误；异常时间戳安全收敛不溢出 `i64`。
7. **快捷键隔离**：多行 `Input` 获焦调用 `note_text_editing(true)`，失焦/退编辑/销毁恢复 `false`；打轴 `Space` 仅在打轴列表获焦时消费。

---

## 8. 测试与验收标准

1. **`mm-taglib` 跨格式真文件测试**：
   - MP3 `SYLT` 毫秒精度（如 `1583ms`）往返 + 写入 `SYLT` 删除 `USLT` 与反向互斥验证；
   - MP3 修改无关标签 `TITLE` 时，`SYLT` 毫秒精度与次要 `SYLT` 帧 100% 无损；
   - 向 `SYNCEDLYRICS` 写入无时间戳纯文本时被安全拒绝入 `unsaved_fields`；
   - FLAC（`LYRICS` ↔ `UNSYNCEDLYRICS`）、M4A（`©lyr` ↔ freeform `UNSYNCEDLYRICS`）、WMA（二进制 `WM/Lyrics_Synchronised` ↔ `WM/Lyrics`）读写往返与撤销零 `unsaved_fields`。
2. **`mm-media::lyrics` 与 `metadata_edit` 单元测试**：
   - LRC 多时间戳展开、双语合并、词级 `<mm:ss.xx>` 剥离、`[offset:]` 自动烘焙、排序与去时间戳；
   - UTF-8 / UTF-16 LE/BE BOM `.lrc` 读写与原子删除；
   - 全格式（MP3 / FLAC / M4A / WMA / CUE）`plan_lyrics_write` 互斥删除矩阵与目标徽标断言；
   - `save_track_lyrics` → `undo_edit_batch` 完整撤销还原（覆盖 MP3 `SYLT`↔`USLT`、FLAC、纯 `.lrc`、双写 `EmbeddedAndSidecar` 与 CUE 分轨！）；
   - 「从 `.lrc` 读取但固定保存到音频标签」及「从音频标签读取但固定保存到 `.lrc`」的独立读写解耦验证。
3. **插件 UI 集成测试（`crates/mm-ui/tests/plugins/lyrics.rs`）**：
   - `+` 跟随打开、切歌自动更新、再次 `+` 去重聚焦、无歌词空态；
   - 右键「查看歌词」与「编辑歌词」单选生效、多选置灰；
   - 有轴查看与点击歌词调用 `seek_or_play_track`；
   - 编辑一级切换（`有时间轴` ↔ `无时间轴`）、跟播打轴（打轴写入时间戳、`±100ms`、切源码同步）、无时间戳保存禁用提示、目标标签徽标实时更新；
   - 未保存草稿触亮 `has_unsaved_changes`，保存后清除脏状态并接入统一撤销历史；
   - 插件设置页（应用设置 → 歌词）与 `⚙` 快捷弹窗联动修改「从哪读取」（4 档）、「保存到哪」（3 档）并跨标签同步生效、外观配置持久化 + 还原默认；
   - 响应式几何审计（`en-US` / `zh-Hans` / `ar`，宽屏 `560px` 与窄屏 `220px`，零重叠、零裁切）。
4. **离屏 GPU 渲染像素探针（`crates/mm-ui/tests/rendering.rs`）**：
   - 新增第 22 项探针 `lyrics_viewer_and_editor_paint_readable_active_line_and_badges`，验证明暗主题下高亮当前句、双语译文与编辑保存栏目标徽标清晰可读。
5. **全量守卫门禁**：
   - `bash scripts/guardrails.sh --full` 100% 通过。

---

## 9. 留给实施者（What's Left to the Builder）

- `SYLT` 帧默认 3 字节语言码（`"eng"`）与异常行容错实现细节。
- 查看态滚动列表具体实现与 `ScrollHandle` 定位偏移公式。
- 导入/导出 `.lrc`/`.txt` 文件框在 `test-support` 下的测试注入钩子签名。
- `crates/mm-ui/examples/playground.rs` 新增 `--scene lyrics`、`mm-i18n` 快照更新、现有插件枚举测试、右键菜单高度 `ROW_MENU_MAX_H` 校验与 `AGENTS.md` / `README.md` 文档更新。
