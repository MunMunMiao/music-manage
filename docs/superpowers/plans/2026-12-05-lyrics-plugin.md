# 歌词查看器 / 编辑器（项目 4/4）实施计划

> **For agentic workers:** REQUIRED SUB-SKILL: Use `superpowers:subagent-driven-development` (parallel Claude CLI `sonnet --effort xhigh` waves) or `superpowers:executing-plans` to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 为 `music-manage` 落地内置双模式「歌词查看器 / 编辑器」插件（`mm-plugin-lyrics`），打通全格式原生有轴/无轴互斥标签读写（ID3v2 `SYLT`/`USLT`、Vorbis/APE `LYRICS`/`UNSYNCEDLYRICS`、M4A `©lyr`/freeform `UNSYNCEDLYRICS`、ASF 二进制 `WM/Lyrics_Synchronised`/`WM/Lyrics`）、旁车 `.lrc` 统一撤销日志、应用设置页 + `⚙` 快捷设置（严格解耦「从哪读取」与「保存到哪」），并通过全量守卫门禁。

**Architecture:** 在 `crates/mm-taglib/native/mm_taglib.cpp` 内通过零新 C ABI 的 `PropertyMap` 拦截映射补齐原生 ID3v2 `SYLT`（毫秒精度 + 非歌词编辑无损保护）、MP4 freeform `UNSYNCEDLYRICS` 与 ASF 二进制 `WM/Lyrics_Synchronised`；在 `crates/mm-media` 内新增 `lyrics.rs`（LRC/双语/偏移引擎、互斥路由规划器、`<= 2 MiB` 多编码 `.lrc` 原子读写）并在 `metadata_edit.rs` 的 `TrackSnapshot` JSON 中扩展旁车快照实现零 SQLite 迁移的统一撤销；在 `crates/mm-app/src/lyrics_ops.rs` 暴露窄方法与 `"plugin.lyrics"` 设置持久化；在 `crates/mm-plugin-api` 增补通用 `HostEvent::PluginSettingsChanged`；最终以 `crates/plugins/lyrics` 提供查看器、跟播打轴台、LRC/纯文本编辑器与应用设置页。

**Tech Stack:** Rust 2024 (`resolver = "3"`), TagLib 2.3.2 (C++17 FFI in `mm-taglib`), SQLite (`rusqlite` 0.43), Tokio, GPUI Kit 0.11.0 (`gpui-fast`), `serde`/`serde_json`, `rfd`.

**Spec:** [docs/superpowers/specs/2026-12-05-lyrics-plugin-design.md](file:///Users/munmunmiao/Documents/web/music-manage/docs/superpowers/specs/2026-12-05-lyrics-plugin-design.md)

## Global Constraints

- 严格遵守工作区 Crate 依赖 DAG：`mm-taglib`（Tier 0）→ `mm-media`（Tier 2）→ `mm-app`（Tier 3）→ `mm-plugin-api`（Tier 5）→ `mm-plugin-lyrics`（Tier 6）→ `mm-ui`（Tier 7）；`mm-media`/`mm-audio`/`mm-ai` 不得互依。
- 除 `crates/mm-taglib` 外所有 crate 根文件必须声明 `#![forbid(unsafe_code)]`，`Cargo.toml` 必须声明 `[lints] workspace = true`；零 `pub unsafe fn`；零新增锁文件依赖；零 SQLite 迁移。
- 严守 `mm-taglib` 安全约束：所有 C++ 读写位于 `guarded_read`/`guarded_write` 与 `taglib_rw_mutex()` 内，绝不给 `FLAC::File` 创建 ID3v2 标签。
- 严守决策 #29（UI 编辑传空 summary 由展示层本地化）与决策 #30（UI/插件仅调用 `AppService` 窄方法，不碰引擎句柄）。
- 严守 UI 契约：`.test_support()` 必须在 `.track_focus(&handle)` 之前（Rule 3）；禁止裸 `px(<literal>)` / 原始颜色构造（Rule 9）；使用 `gpui-kit` / `mm-ui-kit` 标准组件（Rule 5）；单文件非测试行 `<= 1200`；10 语言目录键集合 100% 对齐；`Cargo.toml` 零未使用依赖（`cargo machete`）。
- 所有 `cargo` 命令统一附加 `CARGO_BUILD_JOBS=3 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0`。

## Review Focus

以下 5 类最容易在线上踩坑的输入与边界条件已全部绑定到对应任务的必过测试中：

1. **非歌词编辑（如属性页改 `TITLE`）误损 MP3 既有 `SYLT`（毫秒精度、描述、次要语言/事件帧）**：编辑无关字段后，原有 `SYLT` 毫秒戳（如 `1583ms`）与次要 `SYLT` 帧必须逐字节无损保留 → 绑定 **Task 0A**。
2. **WMA（ASF）文件读写与撤销出现 `unsaved_fields`**：读写二进制 `WM/Lyrics_Synchronised` 后 `unsaved_fields` 必须为空，且 `undo_edit_batch` 完整还原不报错 → 绑定 **Task 0A** 与 **Task 1**。
3. **带 `[offset:+500]` 的 LRC 写入二进制同步帧（MP3 `SYLT` / WMA `WM/Lyrics_Synchronised`）**：写入前自动将偏移烘焙进各行毫秒戳（截断 `>= 0 ms`），不因二进制帧不支持 LRC header 导致播放错拍 → 绑定 **Task 1**。
4. **读取源与保存目标交叉解耦（例如「从 `.lrc` 读取 + 固定保存到音频标签」或「从音频标签读取 + 固定保存到 `.lrc`」）**：保存严格服从全局 `save_target` 绝不暗中覆写，同时内嵌写入严格互斥删除对立标签、不误删未目标化的 `.lrc` → 绑定 **Task 1** 与 **Task 3**。
5. **跟播切换编辑 + 文本输入焦点隔离 + 关闭前未保存保护**：在跟随标签进入编辑时后台切歌不冲掉草稿，在多行 `Input` 打字时 `note_text_editing(true)` 屏蔽全局快捷键，未保存草稿触亮 `has_unsaved_changes`，退出编辑或关闭时恢复 → 绑定 **Task 2B** 与 **Task 3**。

---

## 并行执行波次总览

- **Stage 0（2 路并行，跨 crate 零冲突）**：Task 0A（`mm-taglib` C++ 桥接与真文件测试）∥ Task 0B（`mm-plugin-api` + `mm-ui/src/plugins/host.rs` `PluginSettingsChanged` 事件）
- **Stage 1（单路引擎层）**：Task 1（`mm-media/src/{lyrics.rs, metadata_edit.rs}` + `mm-app/src/lyrics_ops.rs` + 统一撤销与路由测试）
- **Stage 2（协调者先建 `Cargo.toml` + `src/lib.rs` 骨架，再 2 路并行）**：Task 2A（`state.rs`, `viewer.rs`, `settings_page.rs`, 10 语种 `messages/`）∥ Task 2B（`lib.rs`, `editor_tap.rs`, `editor_raw.rs`, `view.rs`）
- **Stage 3（外壳集成、全套测试与守卫门禁）**：Task 3（`Cargo.toml`, `mm-ui`, `mm-i18n`, 8 项 UI 集成测试, 第 22 项 Metal 像素探针, `playground.rs`, 文档）+ `bash scripts/guardrails.sh --full`

---

### Task 0A: `mm-taglib` 原生 ID3v2 `SYLT`、MP4 freeform `UNSYNCEDLYRICS`、ASF 二进制 `WM/Lyrics_Synchronised` 桥接（Stage 0 并行）

**Files:**
- Modify: `crates/mm-taglib/native/mm_taglib.cpp`
- Test: `crates/mm-taglib/src/lib.rs`

**Interfaces:**
- Consumes: 现有 C FFI `mm_taglib_read*` / `mm_taglib_set_properties` / `mm_taglib_save` 与 `taglib_rw_mutex()`（零新 C 结构体）。
- Produces:
  - ID3v2 容器（`MPEG::File`, `RIFF::WAV::File`, `RIFF::AIFF::File`, `DSF::File`, `TrueAudio::File`）透明支持规范属性键 `SYNCEDLYRICS` ↔ 原生主 `SYLT` 帧（`Type::Lyrics` + `AbsoluteMilliseconds`，毫秒精度 `[mm:ss.xxx]`）；
  - `MP4::File` 透明支持 `UNSYNCEDLYRICS` ↔ `----:com.apple.iTunes:UNSYNCEDLYRICS`；
  - `ASF::File` 透明支持 `SYNCEDLYRICS` ↔ 标准二进制 `BytesType` `WM/Lyrics_Synchronised`（UTF-16LE `WM_SYNCHRONISED_LYRICS`）；
  - 向 ID3v2/ASF `SYNCEDLYRICS` 写入非空但含 0 条合法时间戳的文本时，不破坏现有帧并将 `SYNCEDLYRICS` 记入 `unsaved_fields`。

- [ ] **Step 1: 在 `crates/mm-taglib/src/lib.rs` 添加失败的跨格式真文件测试**
  - `mp3_sylt_and_uslt_round_trip_millisecond_precision_and_title_edit_preservation`：FFmpeg 生成 MP3，写入含 `1583ms` 与双语 UTF-8 的 `SYNCEDLYRICS` 和 `LYRICS` 验证往返毫秒精度；随后只改 `TITLE`（保留相同 `SYNCEDLYRICS`）验证主 `SYLT` 精度无损且次要帧不被破坏；再测试写入无时间戳纯文本到 `SYNCEDLYRICS` 返回 `unsaved_fields == ["SYNCEDLYRICS"]` 且原 `SYLT` 完好；最后删除 `SYNCEDLYRICS` 并写入 `LYRICS` 验证互斥清理。
  - `flac_m4a_wma_synced_and_unsynced_lyrics_round_trip`：验证 FLAC（`LYRICS` / `UNSYNCEDLYRICS`）、M4A（`LYRICS` / `UNSYNCEDLYRICS` freeform）、WMA（拷贝 `taglib/tests/data/real_example.wma`，验证二进制 `WM/Lyrics_Synchronised` ↔ `SYNCEDLYRICS` 与 `WM/Lyrics` ↔ `LYRICS`，且 `unsaved_fields.is_empty()`）。
- [ ] **Step 2: 运行测试确认失败**
  - Run: `CARGO_BUILD_JOBS=3 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0 cargo test -p mm-taglib lyrics`
  - Expected: FAIL（`SYNCEDLYRICS` / MP4 `UNSYNCEDLYRICS` / ASF `SYNCEDLYRICS` 尚未桥接）。
- [ ] **Step 3: 在 `crates/mm-taglib/native/mm_taglib.cpp` 实现安全 C++ 桥接**
  - 引入 `<taglib/synchronizedlyricsframe.h>`、`<taglib/unsynchronizedlyricsframe.h>`、`<taglib/asffile.h>`、`<taglib/asftag.h>`、`<taglib/asfattribute.h>`（复用已包含的容器头）。
  - 实现 `find_id3v2_tag(File* raw, bool create)`（绝不碰 `FLAC::File`）。
  - 实现毫秒精度 `format_synched_entries_to_lrc`（`[mm:ss.xxx]<text>`）与 `parse_lrc_to_synched_entries`（支持 `.xxx`/`.xx`/无小数，过滤控制字符与空行外纯元标签）。
  - 实现 ASF 二进制 `WM_SYNCHRONISED_LYRICS` 编解码（`decode_asf_synced_lyrics` 支持标准 `BytesType` UTF-16LE 及容错 `UnicodeType`；`encode_asf_synced_lyrics` 编码标准 `BytesType`：`bTimeStampFormat = 2`, `bContentType = 1`, 空 UTF-16LE 描述 + 每条 UTF-16LE NUL 结尾文本 + 小端 `u32` 毫秒戳）。
  - 在 `read_from_handle` 注入 ID3v2 `SYNCEDLYRICS`（主 `SYLT` 覆盖同名 `TXXX`）、MP4 `UNSYNCEDLYRICS`、ASF `SYNCEDLYRICS`。
  - 在 `mm_taglib_set_properties` 中：调用 `file->ref.setProperties(map)` 前提取并移除上述桥接键；ID3v2 与 ASF 先与现存值逐字符比对，**未变更则零操作**；空/缺失时仅删主帧；非空合法时仅替换主帧（沿用原 3 字节语言码与 description，新建默认 `"eng"` / `""` / `String::UTF8`）；非空但 0 条时间戳时保持原帧不动并推入 `unsaved`。
- [ ] **Step 4: 运行 `mm-taglib` 全量测试与 Clippy 验证通过**
  - Run: `CARGO_BUILD_JOBS=3 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0 cargo test -p mm-taglib && cargo clippy -p mm-taglib --all-targets -- -D warnings`
  - Expected: PASS，0 warnings。

---

### Task 0B: `mm-plugin-api` 与 `mm-ui` 宿主 `PluginSettingsChanged` 事件通道（Stage 0 并行）

**Files:**
- Modify: `crates/mm-plugin-api/src/host.rs`
- Modify: `crates/mm-ui/src/plugins/host.rs`
- Test: `crates/mm-ui/src/plugins/tests.rs`

**Interfaces:**
- Consumes: 现有 `HostEvent`、`HostEventBus`、`HostServices`、`WorkbenchHost`。
- Produces:
  - `HostEvent::PluginSettingsChanged { plugin: &'static str }`
  - `HostServices::notify_plugin_settings_changed(&self, plugin: &'static str, cx: &mut App)`（默认在 `WorkbenchHost` 发射 `HostEvent::PluginSettingsChanged { plugin }`）

- [ ] **Step 1: 在 `crates/mm-plugin-api/src/host.rs` 与 `crates/mm-ui/src/plugins/host.rs` 增补事件与服务方法**
  - 检查工作区中所有实现 `HostServices` 的结构体（含测试 stub），一并实现 `notify_plugin_settings_changed`。
- [ ] **Step 2: 在 `crates/mm-ui/src/plugins/tests.rs` 新增单元测试验证事件广播**
  - 验证调用 `host.services().notify_plugin_settings_changed("lyrics", cx)` 后订阅者收到 `HostEvent::PluginSettingsChanged { plugin: "lyrics" }`。
- [ ] **Step 3: 编译与测试验证**
  - Run: `CARGO_BUILD_JOBS=3 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0 cargo test -p mm-plugin-api && cargo clippy -p mm-plugin-api --all-targets -- -D warnings`
  - Expected: PASS。

---

### Task 1: `mm-media` 歌词引擎 + 统一旁车撤销 + `mm-app` 窄服务与全局插件设置（Stage 1）

**Files:**
- Create: `crates/mm-media/src/lyrics.rs`
- Modify: `crates/mm-media/src/lib.rs`
- Modify: `crates/mm-media/src/metadata_edit.rs`
- Create: `crates/mm-app/src/lyrics_ops.rs`
- Modify: `crates/mm-app/src/lib.rs`
- Test: `crates/mm-media/src/lyrics.rs` (inline tests) & `crates/mm-app/src/tests/`

**Interfaces:**
- Consumes: Task 0A 的 `mm-taglib` `SYNCEDLYRICS`/`UNSYNCEDLYRICS`/`LYRICS` 桥接、`mm-db::LibraryRepository::{get_setting, set_setting}`、`metadata_edit::GLOBAL_WRITE_GATE` / `undo_edit_batch`。
- Produces (`mm-media` re-exports in `mm_media::lyrics` & root):
  - `pub enum LyricsKind { Synced, Unsynced }`
  - `pub enum LyricsSourceKind { Embedded, SidecarLrc }`
  - `pub enum LyricsReadSource { EmbeddedFirst, SidecarFirst, EmbeddedOnly, SidecarOnly }`
  - `pub enum LyricsSaveTarget { EmbeddedOnly, SidecarOnly, EmbeddedAndSidecar }`
  - `pub struct LyricsPluginSettings { pub read_source: LyricsReadSource, pub save_target: LyricsSaveTarget }`
  - `pub struct LrcLine { pub time_ms: Option<i64>, pub text: String }`
  - `pub struct LrcDisplayGroup { pub time_ms: Option<i64>, pub primary: String, pub translation: Option<String> }`
  - `pub struct LrcDocument { pub meta_tags: Vec<(String, String)>, pub offset_ms: i64, pub lines: Vec<LrcLine> }`
  - `pub struct LoadedLyrics { pub source: LyricsSourceKind, pub kind: LyricsKind, pub tag_label: String, pub text: String }`
  - `pub struct TrackLyricsSnapshot { pub track_id: i64, pub container: String, pub codec: String, pub is_cue: bool, pub sidecar_path: Option<PathBuf>, pub embedded: Option<LoadedLyrics>, pub sidecar: Option<LoadedLyrics> }` + `pub fn resolve(&self, read_source: LyricsReadSource) -> Option<&LoadedLyrics>`
  - `pub enum LyricsSaveBlockReason { MissingTimestamps, SidecarRequiresSynced, CueRequiresSynced }`
  - `pub enum SidecarWriteOp { Unchanged, Write(String), Delete }`
  - `pub struct LyricsWritePlan { pub embedded_fields: BTreeMap<String, FieldAction>, pub sidecar_op: SidecarWriteOp, pub target_badge: String, pub can_save: bool, pub block_reason: Option<LyricsSaveBlockReason> }`
  - `pub struct SaveLyricsResult { pub edit_batch_id: i64, pub target_badge: String, pub updated_embedded: bool, pub updated_sidecar: bool }`
  - `pub fn parse_lyrics(raw: &str) -> LrcDocument`, `pub fn has_valid_timestamps(raw: &str) -> bool`, `pub fn format_lrc(doc: &LrcDocument) -> String`, `pub fn format_plain_text(doc: &LrcDocument) -> String`, `pub fn bake_offset_ms(doc: &mut LrcDocument, extra_offset_ms: i64)`, `pub fn sort_lines_by_time(doc: &mut LrcDocument)`, `pub fn strip_timestamps(doc: &mut LrcDocument)`, `pub fn build_display_groups(doc: &LrcDocument, show_bilingual: bool) -> Vec<LrcDisplayGroup>`, `pub fn active_line_index(groups: &[LrcDisplayGroup], play_ms: i64, offset_ms: i64) -> Option<usize>`
  - `pub fn sidecar_lrc_path(audio_path: &Path, cue_path: Option<&Path>, cue_track_number: Option<i64>) -> PathBuf`
  - `pub fn decode_lyrics_bytes(bytes: &[u8]) -> Result<String, LyricsError>`
  - `pub fn plan_lyrics_write(snapshot: &TrackLyricsSnapshot, kind: LyricsKind, raw_text: &str, save_target: LyricsSaveTarget) -> LyricsWritePlan`
  - `pub async fn load_track_lyrics(handle: &LibraryDatabase, track_id: i64) -> Result<TrackLyricsSnapshot, LyricsError>`
  - `pub async fn save_track_lyrics(handle: &LibraryDatabase, data_dir: &Path, track_id: i64, kind: LyricsKind, raw_text: &str, save_target: LyricsSaveTarget) -> Result<SaveLyricsResult, LyricsError>`
- Produces (`mm-app::AppService` narrow methods):
  - `pub async fn load_track_lyrics(&self, track_id: i64) -> Result<TrackLyricsSnapshot, RpcErrorPayload>` + `load_track_lyrics_blocking`
  - `pub async fn save_track_lyrics(&self, track_id: i64, kind: LyricsKind, raw_text: String, save_target: LyricsSaveTarget) -> Result<SaveLyricsResult, RpcErrorPayload>` + `save_track_lyrics_blocking`
  - `pub fn get_lyrics_settings(&self) -> Result<LyricsPluginSettings, RpcErrorPayload>`
  - `pub fn set_lyrics_settings(&self, settings: LyricsPluginSettings) -> Result<LyricsPluginSettings, RpcErrorPayload>`

- [ ] **Step 1: 在 `crates/mm-media/src/metadata_edit.rs` 扩展统一旁车撤销**
  - 向后兼容添加 `SidecarLrcSnapshot { path, raw_base64, preview_text }`、`TrackSnapshot::File { ..., #[serde(default, skip_serializing_if = "Option::is_none", rename = "sidecarLrc")] sidecar_lrc }` 与 `TrackSnapshot::SidecarLrc { path, raw_base64, preview_text }`。
  - 在 `undo_edit_batch` 中收集音频与 `.lrc` 全部路径加锁 `GLOBAL_WRITE_GATE`，原子恢复/删除 `.lrc` 并同步目录。
  - 在 `get_edit_batch_diff` 中将 `sidecar_lrc` 差异输出为虚拟键 `SIDECAR_LRC`。
  - 暴露 `pub(crate) async fn apply_single_track_lyrics_edit(...)` 复用同一写锁、事务记录（空 summary，决策 #29）与文件恢复逻辑。
- [ ] **Step 2: 实现 `crates/mm-media/src/lyrics.rs` 并在 `lib.rs` 导出**
  - 完整实现 LRC 解析（多时间戳展开、`[offset:]`、剥离 `<mm:ss.xx>`）、双语分组、UTF-8/UTF-8 BOM/UTF-16 LE/BE BOM 解码（限制 `<= 2 MiB`）、原子 `.lrc` 写/删。
  - 实现 `plan_lyrics_write`：严格遵守 `save_target` 与 CUE 分轨规则；所有内嵌格式执行有轴/无轴严格互斥删除；目标为 ID3v2 `SYNCEDLYRICS` 或 ASF `SYNCEDLYRICS` 时自动将 `[offset:]` 烘焙到时间戳（截断 `>= 0 ms`）。
  - 实现 `load_track_lyrics`（普通文件用 `read_audio_summary` 避开封面字节；CUE 跳过 TagLib 仅读 `<cue_stem>.track<NN>.lrc`）与 `save_track_lyrics`。
- [ ] **Step 3: 实现 `crates/mm-app/src/lyrics_ops.rs` 并在 `lib.rs` 注册**
  - 读写 SQLite `settings` 键 `"plugin.lyrics"`（损坏 JSON 回退默认值）；`save_track_lyrics` 成功后统一发射 `LibraryChanged` 事件（无论内嵌、`.lrc` 还是 CUE）。
- [ ] **Step 4: 编写并运行全套单元测试（覆盖 Review Focus #2, #3, #4）**
  - LRC 边界测试（多时间戳、双语、`[offset:]` 自动烘焙、`<mm:ss.xx>` 剥离、超大时间戳防溢出、`> 2 MiB` 拒绝、UTF-16 LE/BE BOM）。
  - `plan_lyrics_write` 完整矩阵（MP3/FLAC/M4A/WMA/CUE × Synced/Unsynced/Empty × 3 种 `save_target`）。
  - 真文件端到端保存 + `undo_edit_batch` 撤销测试：MP3 `SYLT`↔`USLT` 互斥切换后撤销还原、WMA 撤销零 `unsaved_fields`、纯 `.lrc` 创建/修改/删除撤销、`EmbeddedAndSidecar` 双写原子撤销、「从 `.lrc` 读但固定保存到音频标签」及反向解耦测试、CUE 分轨仅读写 `<cue_stem>.track<NN>.lrc` 测试、`get_lyrics_settings`/`set_lyrics_settings` 持久化与损坏 JSON 回退测试。
  - Run: `CARGO_BUILD_JOBS=3 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0 cargo test -p mm-media lyrics && cargo test -p mm-app lyrics && cargo clippy -p mm-media -p mm-app --all-targets -- -D warnings`
  - Expected: PASS，0 warnings。

---

### Task 2A: `crates/plugins/lyrics` 状态层、查看器、应用设置页与 10 语种目录（Stage 2 并行）

*(协调者在派发 Task 2A/2B 前先预建 `crates/plugins/lyrics/Cargo.toml`、`crates/plugins/lyrics/src/lib.rs` 最小模块声明及空文件桩，保证两路 worker 写入完全不相交的文件！)*

**Files:**
- Create: `crates/plugins/lyrics/src/state.rs`
- Create: `crates/plugins/lyrics/src/viewer.rs`
- Create: `crates/plugins/lyrics/src/settings_page.rs`
- Create: `crates/plugins/lyrics/messages/lyrics.{en-US,zh-Hans,zh-Hant-HK,zh-Hant-TW,ja,ko,ar,es,fr,ru}.json`

**Interfaces:**
- Consumes: `mm_media::lyrics::*`, `mm_app::AppService::{get_lyrics_settings, set_lyrics_settings}`, `mm_plugin_api::{PluginHost, HostServices, HostEvent, tab_store::TabStore, settings::*}`, `mm_ui_kit::components::*`, `mm_ui_kit::theme::metrics::*`.
- Produces (consumed by Task 2B):
  - `state.rs`: `pub const LYRICS_PLUGIN: &str = "lyrics";`, `LyricsMode { View, Edit }`, `SyncedEditorSubTab { Tap, Raw }`, `LyricsFontSize { Sm, Md, Lg, Xl }`, `LyricsAlign { Center, Left }`, `LyricsConfig`（含 `Default`、`sanitized()`）, `LyricsTabState`（`follow`, `track_id`, `mode`, `config`）, `LyricsDraft`（`kind: LyricsKind`, `original_kind: LyricsKind`, `original_text: String`, `text: String`, `lines: Vec<LrcLine>`, `selected_line: usize`, `is_dirty()`, `switch_kind(LyricsKind)`）, `LyricsDirtyStore`（基于 `TabStore<bool>`，供 `has_unsaved_changes` 与 `reconcile_replaced_tab` 查询）。
  - `viewer.rs`: `pub(crate) fn render_viewer(...) -> AnyElement`（支持同步高亮、双语合并、点击任一句触发 `seek_or_play_track`、5 秒手动滚轮暂缓 + 悬浮 `↺ 回到当前句` 胶囊、无轴阅读、空态引导按钮「开始编辑歌词」「导入 .lrc」）。
  - `settings_page.rs`: `pub(crate) struct LyricsSettingsPage`（GPUI 实体，实现 `Render`，包含「从哪读取」4 档选择器、「保存到哪」3 档选择器与「还原默认」，修改后即时调用 `app.set_lyrics_settings` + `host.services().notify_plugin_settings_changed("lyrics", cx)`；另导出 `pub(crate) fn settings_search_entries(locale: Locale) -> Vec<SettingsSearchContribution>`）。
  - 10 份完整对称 `messages/lyrics.<locale>.json`（全部使用 `lyrics.*` 前缀，键集合完全一致）。

- [ ] **Step 1: 实现 `state.rs` 及纯状态单元测试**
  - 覆盖 `LyricsTabState` JSON 往返兼容、`LyricsDraft::switch_kind`（有轴→无轴剥离时间戳、无轴→有轴载入行、脏状态判定）、`LyricsConfig::sanitized()`（偏移限制 `-5000..=5000`）。
- [ ] **Step 2: 实现 `viewer.rs`**
  - 严守 `.test_support()` 在 `.track_focus()` 之前，零裸 `px(<literal>)` 或原始颜色；固定稳定元素 ID（如 `lyrics-viewer-list`, `lyrics-line-{i}`, `lyrics-return-active`, `lyrics-empty-edit`, `lyrics-empty-import`）。
- [ ] **Step 3: 实现 `settings_page.rs`**
  - 使用 `mm_ui_kit::components::{SectionHeader, FieldRow, compact_select_end, MonoButton}` 与 `mm_plugin_api::settings` 规范，提供清晰说明文案与稳定 ID（`lyrics-settings-read-source`, `lyrics-settings-save-target`, `lyrics-settings-reset`）。
- [ ] **Step 4: 编写 10 语言 `messages/lyrics.<locale>.json`**
  - 用脚本或单测验证 10 份 JSON 的键集合与占位符 100% 一致，含阿拉伯语 RTL 文案。

---

### Task 2B: `crates/plugins/lyrics` 插件入口、打轴台、源码/纯文本编辑器与主视图（Stage 2 并行）

**Files:**
- Modify: `crates/plugins/lyrics/src/lib.rs`
- Create: `crates/plugins/lyrics/src/editor_tap.rs`
- Create: `crates/plugins/lyrics/src/editor_raw.rs`
- Create: `crates/plugins/lyrics/src/view.rs`

**Interfaces:**
- Consumes: Task 2A 的 `state::*`, `viewer::*`, `settings_page::*` 与 `messages/lyrics.*.json` 键名；Task 1 的 `AppService::{load_track_lyrics, save_track_lyrics, get_lyrics_settings, set_lyrics_settings}`；Task 0B 的 `HostEvent::PluginSettingsChanged`。
- Produces (consumed by Task 3):
  - `pub fn plugin() -> Rc<dyn Plugin>`
  - `#[cfg(any(test, feature = "test-support"))] pub mod test_support`（暴露 `LyricsView`、`seed_import_file_for_test` / `take_exported_file_for_test` 等确定性文件框测试钩子，避免测试弹原生 OS 文件框）。

- [ ] **Step 1: 实现 `editor_tap.rs`**
  - 顶部 `flex_wrap` 打轴工具条（`⏱ 打轴 (Space)`, `▶/⏸`, `↺ -3s`, `-100ms`, `+100ms`, `清除行时间`, 非零偏移时显示 `烘焙偏移`）。
  - 逐行列表（稳定 ID `lyrics-tap-row-{i}`, `lyrics-tap-time-{i}`），单击选中、双击时间戳调用 `seek_or_play_track` 试听；焦点在打轴列表时响应 `↑`/`↓`/`Space`（绝不吞掉文本框输入）。
- [ ] **Step 2: 实现 `editor_raw.rs`**
  - 统一渲染有轴 LRC 源码工具栏（`导入 .lrc/.txt`, `导出 .lrc`, `按时间排序`）与无轴纯文本工具栏（`导入 .txt`, `清空`）；
  - 多行 `gpui-component` `Input`（获焦调用 `note_text_editing(true)`，失焦/退编辑/销毁调用 `note_text_editing(false)`）；
  - 底部极简保存栏：左侧渲染 `plan_lyrics_write` 生成的实时目标徽标（`lyrics-target-badge`）及禁用原因提示（如无时间戳/CUE/仅 `.lrc` 无轴提示），右侧渲染 `还原`、`退出编辑`、`保存`（`lyrics-save-btn`）。
- [ ] **Step 3: 实现 `view.rs`**
  - `LyricsView`：顶部栏（曲目标题 + 来源只读徽标 `lyrics-source-badge` + 编辑切换按钮 `lyrics-edit-toggle` + `⚙` 弹窗按钮 `lyrics-config-btn`）；编辑态一级 `MonoSegmentedTabs` 切换 `有时间轴 | 无时间轴`（`lyrics-kind-synced` / `lyrics-kind-unsynced`），有轴态下切换 `跟播打轴 | LRC 源码`（`lyrics-subtab-tap` / `lyrics-subtab-raw`）。
  - `⚙` 快捷弹窗：顶部直连全局 `从哪读取`、`保存到哪`（修改立即持久化并广播 `PluginSettingsChanged`）；下方本标签外观项（字号、对齐、双语、时间戳、自动跟滚、预览偏移 `±100ms`）+ 底部「还原默认」。
  - 跟随态原地编辑锁定 `editing_track_id`（后台切歌不清空草稿，保存/取消后恢复跟随）。
  - 订阅 `HostEvent::{PlayerChanged, LibraryChanged, PluginSettingsChanged}`；仅在播放当前曲目时启动 66 ms 轻量跟播计时器。
  - 严守文件行数 `<= 1200` 非测试行与 Rule 3/5/9。
- [ ] **Step 4: 实现 `lib.rs`**
  - `PluginManifest`：`id = "lyrics"`, `icon = IconName::Captions`, `category = PluginCategory::View`, `new_tab_command = Some("open")`, `default_zone = DockZoneId::Right`, `min_size = size(px(220.), px(200.))`, 菜单 `"view"` (`MenuGroup::View`, order `30`, single-track only) 与 `"edit"` (`MenuGroup::Edit`, order `20`, single-track only)，命令 `"open"`, `settings_pages = [SettingsPageContribution { id: "general", ... }]`。
  - 实现 `has_unsaved_changes`、`reconcile_replaced_tab`、`tab_subject_changed`、`settings_page`、`settings_search_entries`。
- [ ] **Step 5: 编译与插件单元测试验证**
  - Run: `CARGO_BUILD_JOBS=3 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0 cargo test -p mm-plugin-lyrics --all-features && cargo clippy -p mm-plugin-lyrics --all-targets --all-features -- -D warnings`
  - Expected: PASS，0 warnings，所有源文件 `<= 1200` 非测试行。

---

### Task 3: 外壳接线、`mm-i18n`、8 项 UI 集成测试、第 22 项 Metal 渲染探针、Playground、文档与全量门禁（Stage 3）

**Files:**
- Modify: `Cargo.toml`
- Modify: `crates/mm-ui/Cargo.toml`
- Modify: `crates/mm-ui/src/plugins/mod.rs`
- Modify: `crates/mm-ui/src/library/context_menu.rs`（检查 `ROW_MENU_MAX_H` 在新增 2 项右键菜单后是否需调高，例如 `720.` → `780.`）
- Modify: `crates/mm-i18n/src/lib.rs`, `crates/mm-i18n/tests/catalog_snapshot.rs`
- Modify: `crates/mm-ui/src/plugins/tests.rs`, `crates/mm-ui/src/dock/tests.rs`, `crates/mm-ui/src/layout/command_center.rs`, `crates/mm-ui/src/tests.rs`（更新内置插件数量 / 启动器高度断言）
- Create: `crates/mm-ui/tests/plugins/lyrics.rs`
- Modify: `crates/mm-ui/tests/plugins.rs`
- Modify: `crates/mm-ui/tests/rendering.rs`
- Modify: `crates/mm-ui/examples/playground.rs`
- Modify: `AGENTS.md`, `README.md`

**Interfaces:**
- Consumes: Task 2A/2B 的 `mm_plugin_lyrics::{plugin, test_support}`。
- Produces: 完整注册至 `music-manage` 工作台并通过全量守卫门禁的「歌词」内置插件。

- [ ] **Step 1: 工作区注册与 `mm-i18n` 目录快照更新**
  - 在根 `Cargo.toml`、`crates/mm-ui/Cargo.toml`（含 `test-support` 透传）、`crates/mm-ui/src/plugins/mod.rs` 注册 `mm-plugin-lyrics`。
  - 更新 `crates/mm-i18n/src/lib.rs` 键数断言与 `crates/mm-i18n/tests/catalog_snapshot.rs` 快照。
  - 更新 4 处插件枚举测试与 `ROW_MENU_MAX_H`（如需要）。
- [ ] **Step 2: 编写 `crates/mm-ui/tests/plugins/lyrics.rs`（8 项端到端 UI 集成测试）并注册至 `tests/plugins.rs`**
  1. `lyrics_follow_mode_opens_updates_on_track_change_dedups_and_shows_empty_state`
  2. `lyrics_row_context_menu_view_and_edit_enabled_only_for_single_selection`
  3. `lyrics_viewer_renders_bilingual_lines_and_click_seeks_track`
  4. `lyrics_editor_kind_switch_tap_to_sync_raw_sync_and_missing_timestamp_guard`
  5. `lyrics_editor_dirty_guard_follow_lock_save_mutual_exclusion_and_undo`（覆盖 Review Focus #4 & #5）
  6. `lyrics_settings_page_and_gear_popover_sync_read_source_and_save_target_across_tabs`（验证应用设置页与 `⚙` 联动 + 跨标签刷新 + 还原默认）
  7. `lyrics_read_from_lrc_and_save_to_embedded_decoupling_in_ui`（覆盖 Review Focus #4）
  8. `lyrics_responsive_layout_audit_ltr_cjk_rtl_wide_and_narrow`（`en-US`/`zh-Hans`/`ar`，`560px` 与 `220px`，使用 `texts(window)` 与几何零重叠/零裁切审计）
- [ ] **Step 3: 新增第 22 项离屏 Metal 像素探针与 Playground 场景**
  - 在 `crates/mm-ui/tests/rendering.rs` 新增 `lyrics_viewer_and_editor_paint_readable_active_line_and_badges`（明暗双主题像素可读性与高亮对比度验证）。
  - 在 `crates/mm-ui/examples/playground.rs` 新增 `--scene lyrics` 离线预览场景。
  - 更新 `AGENTS.md`（内置插件列表）与 `README.md`。
- [ ] **Step 4: 格式化与全量守卫门禁验收**
  - Run:
    ```bash
    cargo fmt --all
    CARGO_BUILD_JOBS=3 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0 bash scripts/guardrails.sh --full
    ```
  - Expected: 全部 9 项守卫规则（0 violations, 0 raw literals）、5 项 Clippy（含 `x86_64-pc-windows-gnu`）、`cargo machete`、`cargo deny`、全工作区 + `plugins` `nextest`、22/22 Metal 离屏探针、`rustdoc -D warnings`、FFmpeg 脚本检查 100% 通过（exit 0）。
- [ ] **Step 5: 提交（绝不 `git push`）**
  - `git status` 检查无临时/日志污染文件后提交：
    `git commit -m "feat(plugins): add dual-mode lyrics viewer and LRC tap-to-sync editor plugin"`
