# 插件化 D：四个插件搬成独立 crate Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 新增封面查看器插件，并把转码、属性（查看 / 编辑）、AI Chat（含它的三个设置页）从 `mm-ui` 搬进 `crates/plugins/*` 独立 crate；插件只通过 `PluginHost` 与外壳交互，自带 i18n 与测试钩子；最后删除 `dock_tools/`、`ai/` 等残留并更新文档。

**Architecture:** D1 先铺好插件 crate 所需的公共设施（面板 chrome、异步与每标签存储、文案目录、测试二进制、DAG 模式），并用最小的新插件（封面查看器）验证整条链路；之后按从小到大的顺序搬转码（D2）、属性（D3）、AI Chat 面板（D4）、AI 设置页（D5）；D6 清残留与文档。每搬一个插件，`PluginHost` 只加这个插件真正用到的方法。

**Tech Stack:** Rust 2024 workspace（`crates/plugins/*` glob 成员），`gpui-kit` 0.11.0，`mm-plugin-api`，`mm-i18n` build 脚本，nextest。

**Spec:** `docs/superpowers/specs/2026-12-03-builtin-plugins-design.md`（§6.1–§6.3、§6.5、§6.7、§6.9–§6.11、§7）。前置：计划 A、B、C 已完成。

## Global Constraints

- 插件 crate：`crates/plugins/<id>/`，包名 `mm-plugin-<id>`；可依赖 `mm-plugin-api`、`mm-ui-kit`、`mm-core`、`mm-i18n`、`mm-app`、`gpui-kit` 及 Tier 0–2 引擎 crate（**只用类型和纯函数**）；**不得**依赖 `mm-ui` 或其他插件，不得 dev-depend `mm-ui`。
- 插件 crate 提供 `test-support` 特性：在其下把面板类型与测试钩子设为 `pub`；`mm-ui` 的 `test-support` 转发到每个插件的 `test-support`。`test-support` 之外，插件对外只暴露一个 `pub fn plugin() -> Rc<dyn Plugin>`。
- 插件 UI 测试全部在 `crates/mm-ui/tests/plugins.rs`（一个测试二进制，`tests/plugins/<id>.rs` 子模块）；插件 crate 内只有纯逻辑测试。
- 插件文案在 `crates/plugins/<id>/messages/<area>.<locale>.json`，area 名全局唯一；被外壳或其他插件使用的 key 留在 / 移到主程序 area。
- 外壳不替插件跟随播放或去重：封面查看器的“＋ 跟随 / 右键指定”、属性的“一个文件一个窗口”都在插件内用 `HostEvent`、`tabs_of`、`find_tab`、`track_set_key` 实现（spec §6.3）。
- 属性：只从右键 / 命令打开；“属性”= 查看模式、“编辑属性…”= 编辑模式；不响应播放与选择事件；同一文件一个单文件窗口，同一组文件一个批量窗口。
- 破坏性修改：搬走即删除原位置；不留 `pub use` 转发、未使用的 key / 函数 / 测试钩子。
- `mmcargo` = `nice -n 10 env CARGO_BUILD_JOBS=3 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0 cargo`；libtest `-- --test-threads=3`，nextest `-j 3`；同一时间一个编译任务；每个任务开始前 `df -h .`，不足 15 GB 先清理 `target/`。
- 每次提交前 `bash scripts/guardrails.sh`；D3、D5、D6 结束时跑 `bash scripts/guardrails.sh --lint`；D6 跑 `--full`。提交信息结尾 `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`。

## Review Focus

1. 转码运行中关闭转码标签再重新打开：仍显示同一个运行中的任务，退出应用仍提示有转码在跑 → D2 `running_job_survives_tab_remount_and_guards_quit`。
2. 属性单文件窗口在编辑模式有未保存修改时，从批量标签对同一文件保存：单文件标签重新读取前不丢草稿，并提示冲突（今天的行为）→ D3 `batch_save_over_dirty_single_editor_keeps_draft`。
3. 封面查看器跟随播放时切到一首没有封面的歌：显示占位，不保留上一首的图 → D1 `follow_viewer_shows_placeholder_for_track_without_cover`。
4. AI 设置页在设置窗口里搜索“OpenAI”等供应商名仍能命中并跳转到该行 → D5 `settings_search_finds_plugin_provider_rows`。
5. RTL（`ar`）下封面查看器画廊与属性表单不重叠、不溢出 → D1 / D3 各一个 `assert_no_unexpected_text_overlap` + `assert_within_viewport` 测试。

---

### Task D1: 插件 crate 公共设施 + 封面查看器

**Files:**
- Modify: 根 `Cargo.toml`（`members` 加 `"crates/plugins/*"`，`default-members` 同步；`[workspace.dependencies]` 加 `mm-plugin-cover-viewer`）
- Modify: `xtask/src/rules/dag.rs`（`mm-plugin-*`（除 `mm-plugin-api`）按名字模式定为 Tier 6，GPUI 放行；禁止插件依赖 `mm-ui` 与其他插件、禁止 dev-depend `mm-ui`；自测）
- Modify: `crates/mm-i18n/build.rs`（除根 `messages/parts` 外扫描 `crates/plugins/*/messages`，主程序 area 固定列表，插件 area 从文件名发现，重名即构建失败；`rerun-if-changed`）、`xtask/src/rules/i18n.rs`（同样扫描插件目录，检查 area 唯一、10 种语言齐全、占位符一致）、`crates/mm-i18n/tests/catalog_snapshot.rs`、`messages/README.md`
- Create: `crates/mm-plugin-api/src/pane.rs`（从 `crates/mm-ui/src/dock_tools/shared.rs` 搬来：`pane_shell`、`form_grid_cols`、`grid_cell`、`preview_table`、`observed_text`、`dock_segmented_tabs`、`empty_mark`、`sync_input`、`sync_input_placeholder`、`fresh_input`）、`src/tasks.rs`、`src/tab_store.rs`
- Modify: `crates/mm-ui-kit/src/format.rs`（新建；从 `crates/mm-ui/src/format.rs` 搬来 `format_bytes`、`format_duration`、`format_compact_audio_spec`）、`crates/mm-core/src/js.rs`（加 `pub fn js_trim(s: &str) -> &str`，删 `format.rs` 与 `shared.rs` 里的两份私有副本）
- Create: `crates/mm-ui-kit/src/image_zoom.rs`（从 `dialogs/image_viewer_window.rs` 搬来纯函数 `fitted_image_box`、`anchor_zoom`、`wheel_zoom_factor` 与 `MIN_ZOOM`、`MAX_ZOOM`、`DOUBLE_CLICK_ZOOM`；灯箱改用它）
- Modify: `crates/mm-plugin-api/src/host.rs`、`crates/mm-ui/src/plugins/host.rs`（加 D1 所需宿主方法）
- Create: `crates/mm-ui/src/test_support.rs`（`#[cfg(any(test, feature = "test-support"))] pub mod test_support`：合并今天 6 处重复的 `boot`，提供 `boot(cx) -> Boot`、`boot_with(cx, BootOptions) -> Boot`、`seed_tracks`、`until`、`UI_WAIT`、`test_runtime`、`require_media_tool`）；`crates/mm-ui/tests/plugins.rs`、`crates/mm-ui/tests/plugins/cover_viewer.rs`；`crates/mm-ui/Cargo.toml`（`[[test]] name = "plugins"`，`required-features = ["test-support"]`）；`.config/nextest.toml`（默认过滤保持 `not binary(=rendering)`）
- Create: `crates/plugins/cover-viewer/{Cargo.toml,src/lib.rs,src/view.rs,src/gallery.rs,messages/coverViewer.<10 locales>.json}`
- Modify: `crates/mm-ui/src/plugins/mod.rs`（`builtin_plugins()` 加 `mm_plugin_cover_viewer::plugin()`）、`crates/mm-ui/src/library/context_menu.rs`（删主程序 `ctx-preview-cover`）、`crates/mm-ui/Cargo.toml`

**Interfaces:**
- Consumes: C2 `Plugin`、`PluginHost`、`HostEvent`、`find_tab`、`track_set_key`；C6 的 `PlayerChanged` / `now_playing`；计划 B 的 `CoverArt`。
- Produces（`mm-plugin-api`）：
  - `tasks.rs`：`pub fn spawn_task<V: 'static, T: Send + 'static>(host: &PluginHost, cx: &mut Context<V>, future: impl Future<Output = T> + Send + 'static, then: impl FnOnce(&mut V, T, &mut Context<V>) + 'static)`；`pub fn spawn_blocking<V: 'static, T: Send + 'static>(host: &PluginHost, cx: &mut Context<V>, work: impl FnOnce() -> T + Send + 'static, then: impl FnOnce(&mut V, T, &mut Context<V>) + 'static)`（替代 `spawn_pane_task` / `spawn_pane_blocking`；视图已释放时丢弃结果）。
  - `tab_store.rs`：`pub struct TabStore<T> { pub entries: HashMap<SharedString, T> }`；`pub fn tab_store<T: 'static>(host: &PluginHost, cx: &mut App) -> Entity<TabStore<T>>`（每个 `T` 一个全局，收到 `HostEvent::TabClosed` 时删对应条目）。
  - `pane.rs`：`pub fn watch_input<V: 'static>(input: &Entity<InputState>, host: &PluginHost, cx: &mut Context<V>, on_change: impl Fn(&mut V, &mut Context<V>) + 'static) -> Subscription`（聚焦 / 失焦时调用 `note_text_editing`），其余函数签名与搬来前相同。
  - `HostServices` 新增：`fn is_rtl(&self, cx: &App) -> bool; fn note_text_editing(&self, active: bool, cx: &mut App); fn pane_size(&self, tab_id: &str, window: &Window, cx: &App) -> Size<Pixels>`（由停靠区尺寸与分割权重算出；替代 `pane_width`）`; fn cover_thumbnail(&self, track_id: i64, cover_hash: Option<&str>, cx: &mut App) -> Option<Arc<RenderImage>>`（外壳封面缓存，未命中开始解码，完成后发 `CoversChanged`）`; fn cover_full(&self, track_id: i64, cover_hash: Option<&str>, cx: &mut App) -> CoverLoad`（`pub enum CoverLoad { Ready(Arc<RenderImage>), Loading, Missing }`，复用 `read_verified_cover_bytes` + `decode_cover_full_and_thumb`）`; fn open_cover_lightbox(&self, track_id: i64, title: String, subtitle: Option<String>, window: &mut Window, cx: &mut App)`。
- Produces（封面查看器）：`pub fn plugin() -> Rc<dyn Plugin>`；清单：id `"cover-viewer"`，`View`，`new_tab_command: Some("open")`，右，`min_size` 宽 `metrics::SPACE_32 * 6`、高 `metrics::SPACE_32 * 5`（插件内命名常量）；菜单 `view`（`View`，order 10，`coverViewer.menu.view`，`row_has_cover` 时可用，`Command("view")`）；命令 `open`（`coverViewer.command.open`）。状态 `CoverViewerState { follow: bool, track_ids: Vec<i64>, zoom: f32, pan: (f32, f32) }`。`run_command("open")`：`find_tab` 找 `follow == true` 的标签，有就聚焦，没有就新开（跟随标签只有一个——插件规则）；`run_command("view", inv)`：按 `track_set_key(inv.track_ids)` 找已有 `follow == false` 的同集合标签，有就聚焦，没有就新开。视图订阅 `PlayerChanged`：只有 `follow` 标签据此换图并把标题设为 `coverViewer.tab.following`（“♪ 封面”）；指定曲目标签标题为曲名或 `coverViewer.tab.count`（`{count}` 首）。单首 = 适应面板的大封面，滚轮 / 双击缩放、拖动平移（`mm_ui_kit::image_zoom`，以面板中心为锚）；多首 = 网格画廊（格子边长常量 `TILE: Pixels = metrics::SPACE_32 * 3`），点击格子在面板内放大，Escape 回到画廊；无封面显示 `cover_placeholder`。元素 id：`cover-viewer-{tab_id}`、`cover-viewer-{tab_id}-image`、`cover-viewer-{tab_id}-tile-{track_id}`。

- [ ] **Step 1: 写失败测试**

`xtask/src/rules/dag.rs`：`plugin_crates_are_tier_six_and_isolated`（`mm-plugin-foo` 依赖 `mm-plugin-api`、`mm-ui-kit`、`mm-media` 合法；依赖 `mm-ui`、`mm-plugin-bar`、dev-depend `mm-ui` 各报一个错误）。
`xtask/src/rules/i18n.rs`：`plugin_message_areas_are_checked`（`crates/plugins/demo/messages/demo.en-US.json` 缺 `ja` → 报错；area 与主程序 `library` 重名 → 报错）。
`crates/mm-core/src/js.rs`：`js_trim_matches_ecmascript_whitespace`（`"\u{feff} a \u{3000}"` → `"a"`）。
`crates/mm-ui/tests/plugins/cover_viewer.rs`：

```rust
#[gpui_kit::test] fn row_menu_view_cover_opens_viewer_for_selection(cx)          // 选 1 首有封面 → ctx-cover-viewer-view → 出现 cover-viewer-{tab}-image；无封面的行该项 disabled
#[gpui_kit::test] fn multi_selection_opens_gallery_and_dedupes_by_set(cx)        // 选 3 首 → 3 个 tile；再对同一组（不同顺序）打开 → 仍 1 个标签
#[gpui_kit::test] fn follow_viewer_updates_on_track_change(cx)                   // “＋ 封面查看器”后播放 A → A 的图；播放 B → B 的图；再点“＋”只聚焦，不新开
#[gpui_kit::test] fn follow_viewer_shows_placeholder_for_track_without_cover(cx)
#[gpui_kit::test] fn wheel_zoom_and_escape_back_to_gallery(cx)
#[gpui_kit::test] fn gallery_layout_holds_in_rtl_and_narrow_pane(cx)             // locale ar、窄面板：assert_no_unexpected_text_overlap + assert_within_viewport
```

- [ ] **Step 2: 运行确认失败**

Run: `mmcargo test -p xtask -- --test-threads=3`、`mmcargo test -p mm-core js_trim -- --test-threads=3`
Run: `mmcargo test -p mm-ui --features test-support --test plugins -- --test-threads=3`
Expected: 新测试 FAIL（`plugins` 测试目标尚不存在时为编译失败）

- [ ] **Step 3: 实现公共设施**（DAG 模式、i18n 扫描、`pane.rs` / `tasks.rs` / `tab_store.rs`、`format` 与 `js_trim` 去重、`image_zoom` 搬迁、宿主新方法、`test_support` 与 `plugins` 测试目标）。`mm-ui` 里仍在原位的转码 / 编辑器 / Chat 改为从 `mm_plugin_api::pane` 与 `mm_ui_kit::format` 导入；`dock_tools/shared.rs` 只剩依赖 `WorkbenchState` 的 `TabStore`、`spawn_pane_*`、`watch_input`、`pane_width`、`read_cover_file`、`encode_cover`、`play_or_toggle_track_by_id`（后者移到 `crates/mm-ui/src/library/playback.rs`，它只被曲库使用）。

- [ ] **Step 4: 实现封面查看器**并注册；删除主程序 `ctx-preview-cover`。

- [ ] **Step 5: 运行测试**

Run: `mmcargo test -p xtask -p mm-core -p mm-i18n -p mm-plugin-api -p mm-plugin-cover-viewer -- --test-threads=3`
Run: `mmcargo nextest run -p mm-ui -j 3 --features test-support -E 'not binary(=rendering)'`
Expected: PASS（含 `plugins` 二进制）

- [ ] **Step 6: Commit**

```bash
git add -A Cargo.toml Cargo.lock crates xtask messages .config
git commit -m "feat(plugins): plugin crate infrastructure and the cover viewer plugin"
```

---

### Task D2: 转码插件 crate

**Files:**
- Move: `crates/mm-ui/src/dock_tools/transcode.rs`、`transcode/{results.rs,runner.rs,tab_state.rs}` → `crates/plugins/transcode/src/{view.rs,results.rs,runner.rs,state.rs}`；`crates/mm-ui/src/plugins/transcode.rs`（清单）→ `crates/plugins/transcode/src/lib.rs`
- Create: `crates/plugins/transcode/Cargo.toml`、`crates/plugins/transcode/messages/transcode.<10 locales>.json`
- Modify: `messages/parts/library.*.json`（移出 31 个只属于转码的 `library.transcode.*` key，改名为 `transcode.*` 放进插件；删除从未使用的 9 个：`chooseFolderFailed`、`presetUnknown`、`presetsError`、`presetsLoading`、`resultOutputDir`、`summaryDestination`、`summaryFormat`、`summaryHeading`、`summarySafety`；`addSelected`、`chooseFolder` 留在 `library`）
- Move tests: `crates/mm-ui/src/dock_tools/tests.rs` 里 7 个转码 GPUI 测试与 `transcode/runner.rs:236` 的 tokio 测试 → `crates/mm-ui/tests/plugins/transcode.rs`
- Modify: `.config/nextest.toml`（`media-tools` 覆盖改为 `binary(=plugins) & test(/^(transcode|properties)::/)`）、`crates/mm-ui/src/tests.rs:44-141`（自测改为扫描 `tests/plugins/*.rs`，测试名前缀为文件名模块，至少 5 个，必须全部匹配新过滤）
- Modify: `crates/mm-ui/src/plugins/host.rs`、`crates/mm-plugin-api/src/host.rs`、`crates/mm-ui/src/state/modal_stack.rs:163-183`（删 `begin_transcode_job` / `end_transcode_job` / `set_active_transcode_jobs`，改为通用长任务计数）

**Interfaces:**
- Produces（宿主新增）：`fn begin_long_task(&self, tab_id: &str, cx: &mut App); fn end_long_task(&self, tab_id: &str, cx: &mut App)`（计数进退出确认，退出对话框文案沿用今天的转码文案，因为目前只有转码使用）`; fn worklists(&self, cx: &App) -> Vec<WorklistSummary>; fn active_worklist_id(&self, cx: &App) -> Option<i64>; fn selected_track_ids(&self, cx: &App) -> Arc<[i64]>; fn import_paths_to_worklist(&self, paths: Vec<String>, worklist_id: Option<i64>, cx: &mut App); fn reload_library(&self, cx: &mut App); fn native_dialogs_enabled(&self, cx: &App) -> bool`。
- Produces（转码插件）：`pub fn plugin() -> Rc<dyn Plugin>`；清单同 C4，另加菜单 `transcode-as`（`Process`，order 20，`transcode.menu.transcodeAs`，`track_ids` 非空可用，`Submenu`：每个预设一项 `{ id: preset.id, label: 预设名, command: "add", arg: Some(preset.id) }`）。`run_command("add", inv)`：合并 `inv.track_ids` 进单例转码标签；`inv.arg` 有值且没有运行中的任务时同时选中该预设；运行中不改目标与预设（判断在插件内用自己的 `tab_store::<Job>`，外壳不再调用 `tab_running`）。`test-support` 下公开 `TranscodeView` 与 `cancel_after_publish`、`pause_before_track`、`report`、`preset_group`、`set_dest`、`set_preset`；`runner.rs` 的测试分支从 `#[cfg(test)]` 改为 `#[cfg(any(test, feature = "test-support"))]`。

- [ ] **Step 1: 写失败测试**（`tests/plugins/transcode.rs`；先把 7 个旧测试原样搬入并改用 `test_support::boot`）

```rust
#[gpui_kit::test] fn transcode_as_submenu_lists_presets_and_preselects(cx)  // 右键 ctx-transcode-transcode-as-flac → 转码标签 preset == Flac，目标含所选曲目
#[gpui_kit::test] fn transcode_as_does_not_change_preset_while_running(cx)
#[gpui_kit::test] fn running_job_survives_tab_remount_and_guards_quit(cx)  // 运行中切到别的标签再切回 → 仍显示运行中；退出请求出现确认
```

- [ ] **Step 2: 运行确认失败**

Run: `mmcargo test -p mm-ui --features test-support --test plugins transcode -- --test-threads=3`
Expected: 新增 3 个 FAIL

- [ ] **Step 3: 搬迁并实现**（面板只用 `PluginHost`、`AppService`、`mm_plugin_api::{pane,tasks,tab_store}`、`mm_ui_kit`；`grep -n "WorkbenchState\|crate::state" crates/plugins/transcode` 无输出）

- [ ] **Step 4: 运行测试**

Run: `mmcargo nextest run -p mm-ui -p mm-plugin-transcode -j 3 --features test-support -E 'not binary(=rendering)'`
Expected: PASS（含 `nextest_media_tools_filter_covers_every_ffmpeg_dock_tool_test` 新版本）
Run: `mmcargo nextest show-config test-groups -p mm-ui --features test-support`
Expected: `media-tools` 组包含 `plugins` 二进制里的 `transcode::` 测试。

- [ ] **Step 5: Commit**

```bash
git add -A crates messages .config
git commit -m "refactor(plugins)!: move the transcode queue into the mm-plugin-transcode crate"
```

---

### Task D3: 属性插件 crate（查看 / 编辑两种模式）

**Files:**
- Move: `crates/mm-ui/src/dock_tools/track_properties*` → `crates/plugins/properties/src/single/`；`crates/mm-ui/src/dock_tools/multi_properties*` → `crates/plugins/properties/src/batch/`；`crates/mm-ui/src/dock_tools/properties_state.rs` → `src/state.rs`；`crates/mm-ui/src/plugins/properties.rs` → `src/lib.rs`
- Create: `crates/plugins/properties/Cargo.toml`、`src/view_mode.rs`（查看模式的只读呈现）、`messages/`（`inspector.<locale>.json` 整个 area 移入；`library.batchEdit.*`、`library.properties.*` 移入并改名为 `properties.batch.*`、`properties.single.*`；新增 `properties.menu.view`（“属性”）、`properties.menu.edit`（“编辑属性…”）、`properties.command.view`、`properties.command.edit`，10 种语言；原 `library.contextMenu.properties` / `library.contextMenu.batchEdit` 删除）
- Modify: 外壳仍在用的 `inspector.*` key 先改名进主程序 area：`library/inline_edit.rs` 用的 `inspector.cue.fieldReadOnly`、`inspector.missingNotice`、`inspector.readOnlyNotice`、`inspector.toast.saved`、`inspector.unreadableNotice`、`inspector.unsaved.readBackMismatch`、`inspector.unsaved.valueRejected` → `library.inlineEdit.*`；`layout/unified_footer.rs` 用的 `inspector.unit.kbps`、`inspector.unit.kilohertz` → `player.unit.*`；转码插件用的 `inspector.action.revealMac`、`inspector.action.revealOther`、`inspector.file.revealError` → 转码插件自己的 area；`inspector.untitled` 已无人使用，删除
- Move tests: `dock_tools/tests.rs` 里曲目属性与批量属性的 23 个 GPUI 测试与 5 个纯测试 → `crates/mm-ui/tests/plugins/properties.rs`（纯测试 `compute_fields_delta` 等放回插件 crate 的 `src/tests.rs`）
- Modify: `crates/mm-ui/src/plugins/host.rs`、`crates/mm-plugin-api/src/host.rs`

**Interfaces:**
- Produces（宿主新增）：`fn last_edit_batch_id(&self, cx: &App) -> Option<i64>; fn set_last_edit_batch_id(&self, id: Option<i64>, cx: &mut App); fn reload_after_write(&self, cx: &mut App); fn modal_open(&self, cx: &App) -> bool`（面板用 `HostEvent::LibraryChanged { revision }` 代替今天的 `library_revision()` 轮询）。
- Produces（插件）：`pub fn plugin() -> Rc<dyn Plugin>`；清单：id `"properties"`，`Edit`，`new_tab_command: None`，底；菜单 `view`（`View`，order 10，`properties.menu.view`，始终可用，`Command("view")`）与 `edit`（`Edit`，order 10，`properties.menu.edit`，始终可用，`Command("edit")`）；命令 `view`（⌘I 由曲库键盘调用；`needs_selection: true`）与 `edit`（快捷键 `cmd-e` / `ctrl-e`，`native_menu: Some(Edit)`，`needs_selection: true`）。`run_command("view"|"edit", inv)`：`track_set_key(inv.track_ids)` + `find_tab` 找同一文件（1 首）或同一组（多首）的标签；找到就聚焦并设模式（请求 `view` 而该标签在编辑模式且有未保存修改时保持编辑模式）；没有就 `open_tab`，状态 `PropertiesTabState { track_ids, worklist_id, mode, … }`。`create_view`：`track_ids` 长度 1 → `SingleView`，> 1 → `BatchView`；两者按 `mode` 渲染：`View` = `view_mode.rs` 的只读呈现（字段为文字，无输入框、无保存 / 重置 / 替换封面 / 移除封面 / 规则控件，封面点击仍打开灯箱），`Edit` = 今天的编辑界面。两个视图只读自己状态里的 `track_ids`，不订阅播放与选择事件，删除今天“没有绑定标签时退回到当前选择”的分支（`track_properties.rs:330-333`、`multi_properties/inputs.rs:56-64`）。**删除单文件编辑器里的“上一首 / 下一首 / 切换曲目”控件**（`track-switcher-{tab_id}` 与 `switch_track`、`candidate_ids`），因为编辑标签只属于一个文件。`test-support` 下公开 `SingleView`、`BatchView` 及 `save`、`set_field`、`set_cover_text`、`use_cover_path`、`add_custom_tag`、`save_pending`、`compute_fields_delta`、`write_exported_cover`、`FieldMode`、`RuleDraft`、`PREVIEW_DEBOUNCE`、`rule_error`、`add_rule`、`apply_edits`、`request`、`debounce_previews_for_test`、`preview_requests_for_test`、`disable_rules_for_test`、`input_subscription_counts`、`decoded_cover_preview`、`set_field_text`、`set_mode`、`set_rule_text`。

- [ ] **Step 1: 写失败测试**（`tests/plugins/properties.rs`；旧测试原样搬入、改为通过“编辑属性…”打开后加）

```rust
#[gpui_kit::test] fn single_editor_has_no_track_switcher(cx)                  // try_find("track-switcher-{tab}") is_none
#[gpui_kit::test] fn row_menu_has_properties_and_edit_properties(cx)          // 右键：ctx-properties-view 在“查看”组，ctx-properties-edit 在“编辑”组；多选时两项都可用
#[gpui_kit::test] fn properties_opens_read_only_view(cx)                       // “属性”→ 无输入框（within(tab).find_all_by_role(TextInput) 为空），无 save 按钮，标题字段文字可见
#[gpui_kit::test] fn edit_properties_on_open_view_tab_switches_mode(cx)       // 先“属性”再对同一首“编辑属性…” → 仍 1 个标签，变为编辑模式
#[gpui_kit::test] fn view_request_keeps_dirty_edit_mode(cx)                   // 编辑模式改字段未保存 → 再“属性” → 仍编辑模式，草稿在
#[gpui_kit::test] fn properties_ignore_track_change_and_selection_change(cx)  // 打开 A → 播放 B、选中 C → 标签仍是 A
#[gpui_kit::test] fn cmd_i_opens_view_and_cmd_e_opens_edit(cx)
#[gpui_kit::test] fn batch_save_over_dirty_single_editor_keeps_draft(cx)     // A 单文件标签改 title 未保存；批量标签对 {A,B} 保存 artist → A 标签 draft.title 仍在
#[gpui_kit::test] fn batch_form_layout_holds_in_rtl_and_narrow_pane(cx)
```

- [ ] **Step 2: 运行确认失败**

Run: `mmcargo test -p mm-ui --features test-support --test plugins properties -- --test-threads=3`
Expected: 新增测试 FAIL（`single_editor_has_no_track_switcher` 等）

- [ ] **Step 3: 搬迁并实现**（面板改用 `PluginHost`；`CoverArt` 的图片来自 `host.cover_thumbnail`，预览点击调用 `host.open_cover_lightbox`）
Run: `grep -rn "WorkbenchState\|crate::state\|crate::dock_tools" crates/plugins/properties`
Expected: 无输出。

- [ ] **Step 4: 运行测试与门禁**

Run: `mmcargo nextest run -p mm-ui -p mm-plugin-properties -j 3 --features test-support -E 'not binary(=rendering)'`
Expected: PASS
Run: `bash scripts/guardrails.sh --lint`
Expected: 通过

- [ ] **Step 5: Commit**

```bash
git add -A crates messages
git commit -m "refactor(plugins)!: properties plugin with view and edit modes in mm-plugin-properties"
```

---

### Task D4: AI Chat 面板 crate

**Files:**
- Move: `crates/mm-ui/src/ai/` 全部（约 11.2k 生产行，含 `tab_state.rs`）→ `crates/plugins/chat/src/`；`crates/mm-ui/src/plugins/chat.rs` → `src/lib.rs`
- Create: `crates/plugins/chat/Cargo.toml`（依赖含 `mm-ai`，只用类型与纯函数）、`messages/agent.<10 locales>.json`（`agent` area 整体移入）
- Modify: 外壳仍在用的 `agent.*` key 先改名进主程序 area：`agent.code.copy`（`settings/about.rs`）→ `settings.about.copy`；`agent.retry`（`mm-ui-kit` 的 `components/button.rs`）→ `shell.retry`；`agent.write.importSummary`（`dialogs/import_path_dialog.rs`）→ `library.import.summary`；`agent.write.locateMissing`（`state/track_reload.rs`）→ `library.locate.missing`；`agent.tool.status.{cancelled,completed,failed}` 被转码使用 → 复制为转码插件 area 的 `transcode.status.*`（各自所有，不共享）
- Move tests: `ai/tests.rs`（43 GPUI + 3）、`ai/scroller_tests.rs`（3）、`crates/mm-ui/src/tests.rs` 中使用 Chat 内部的测试（约 6919–14106 行范围内调用 `attach_selected_tracks`、`locating_track_id`、`rename_open`、`filtered_skills`、`selected_track_count`、`test_draft`、`test_skills`、`reload_for_test`、`select_conversation`、`locate_written_track`、`set_markdown_image_source` 的测试）→ `crates/mm-ui/tests/plugins/chat.rs`、`chat_scroller.rs`
- Modify: `crates/mm-ui/tests/rendering.rs`、`crates/mm-ui/examples/playground.rs`（经由 `mm_plugin_chat::test_support` 使用 `ChatView::new`、`seed_catalog_sync`、`inject_wire`）
- Modify: `xtask/src/rules/component.rs:71`（canvas 例外路径改为 `crates/plugins/chat/src/composer.rs`）、`xtask/src/rules/ui_drift.rs:394-397`（自测路径）
- Modify: `crates/mm-ui/src/plugins/host.rs`、`crates/mm-plugin-api/src/host.rs`

**Interfaces:**
- Produces（宿主新增）：`fn tracks_loading(&self, cx: &App) -> bool; fn dialog_open(&self, cx: &App) -> bool; fn locate_track(&self, track_id: i64, worklist_id: Option<i64>, cx: &mut App); fn open_settings_page(&self, plugin: &'static str, page: &'static str, cx: &mut App)`（C4 之前 Chat 调 `open_settings(SettingsTab::Providers…)`；D5 之前该方法暂时把 `"providers"|"skills"|"mcp"` 映射到旧 `SettingsTab`，D5 删除映射）`; fn active_track_id(&self, cx: &App) -> Option<i64>`；`HostEvent` 新增 `AiCatalogChanged`、`AgentStatus { running_conversation_ids: Vec<i64> }`、`LocateFinished { track_id: i64 }`。Chat 不再 observe 整个外壳状态，只订阅这些事件与选择变化。
- Produces（插件）：`pub fn plugin() -> Rc<dyn Plugin>`；清单同 C4。`test-support` 下公开 `ChatView`（原 `ChatTabPane`）及 `ai/tests.rs` 用到的内部项（`message_parts::*`、`model_effort::clamped_effort`、`context_checkpoint::{source_hash,resolve_strategy}`、`ConversationView`、`QueuedPrompt` 等，以及 `test_*` / `*_for_test` 方法）；生产代码里引用测试模块的地方（`composer.rs:288,845` 的 `SLASH_*_ACCESSKIT`、`conversation_view.rs:117` 与 `transcript_scroller.rs:138` 的 `TranscriptPerfStats`）改为 `#[cfg(any(test, feature = "test-support"))]` 的插件内 `test_support` 模块。

- [ ] **Step 1: 写失败测试**（旧测试原样搬入并改用 `test_support::boot` + 打开 `chat` 插件；新增）

```rust
#[gpui_kit::test] fn chat_reloads_catalog_on_ai_catalog_changed_event(cx)
#[gpui_kit::test] fn chat_does_not_rerender_on_unrelated_shell_changes(cx)   // 切换主题以外的无关状态（如曲库滚动）→ ChatView 渲染计数不变
```

- [ ] **Step 2: 运行确认失败**

Run: `mmcargo test -p mm-ui --features test-support --test plugins chat -- --test-threads=3`
Expected: 新增 2 个 FAIL

- [ ] **Step 3: 搬迁并实现**
Run: `grep -rn "WorkbenchState\|crate::state\|crate::settings" crates/plugins/chat`
Expected: 无输出。

- [ ] **Step 4: 运行测试**

Run: `mmcargo nextest run -p mm-ui -p mm-plugin-chat -j 3 --features test-support -E 'not binary(=rendering)'`
Run: `mmcargo test -p mm-ui --features test-support --test rendering -- --test-threads=3`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add -A crates messages xtask
git commit -m "refactor(plugins)!: move the AI chat pane into the mm-plugin-chat crate"
```

---

### Task D5: AI 设置页成为插件设置页

**Files:**
- Move: `crates/mm-ui/src/settings/{providers.rs,providers/,skills.rs,skills/,mcp.rs,mcp/,mcp_helpers.rs,provider_helpers.rs}` → `crates/plugins/chat/src/settings/`；`providers`、`skills`、`mcp` 三个 area 的文案文件移入 `crates/plugins/chat/messages/`
- Create: `crates/mm-plugin-api/src/settings.rs`（设置页 chrome：从 `crates/mm-ui/src/settings/chrome.rs` 搬来 `EntityRow`、`entity_id_suffix`、`retry_banner`、`segmented_choices`、`segmented_tabs_control`、`settings_empty_state`、`settings_entity_row`、`settings_loading_row`，以及 `settings_list_intro`；`operations::blocking` 由 `tasks::spawn_blocking` 取代）
- Modify: `crates/mm-ui/src/state/models.rs`（`SettingsTab` 改为 `enum SettingsTab { General, Playback, About, Plugin { plugin: &'static str, page: &'static str } }`）、`crates/mm-ui/src/settings/mod.rs`（删 `providers`/`skills`/`mcp` 字段、:113-115、:181-281、:337-339、:395-461、:474-504、:686-690、:713-733、:756-857、:886-888 中对三页的特殊处理；改为通用托管 `Entity` 设置页视图：会话开始时为每个插件页 `settings_page(...)` 建一次视图，关闭对话框时丢弃以清除敏感输入）、`settings/sidebar.rs`（分组：“应用偏好” + 每个有设置页的插件一个分组，组名为插件名）、`settings/search_index.rs`（删 `SearchTarget::{Provider,Skill,Mcp}`，改为 `SearchTarget::Plugin { plugin: &'static str, page: &'static str, item_id: String }`，条目来自 `Plugin::settings_search_entries`）、`settings/header.rs:88-209`、`settings/keyboard.rs:31-51`、`settings/search_results.rs:10-12`（页面相关的添加 / 导入按钮、删除确认焦点改由页面视图自己渲染与处理）
- Modify: `crates/mm-core/src/menu_action.rs`（删 `SettingsProviders`、`SettingsSkills`、`SettingsMcp`；`ALL` 75 → 72）、`crates/mm-i18n/src/menu_template.rs:144-157,194-201`、`crates/mm-i18n/src/menu_copy.rs`、`crates/mm-ui/src/actions.rs`（`each_menu_action!`）、`crates/mm-ui/src/state/menu_commands.rs:25-30`
- Modify: `crates/mm-ui/src/plugins/host.rs`（删 D4 的临时 `SettingsTab` 映射，`open_settings_page` 打开 `SettingsTab::Plugin`）、`crates/mm-plugin-api/src/host.rs`（新增 `fn bump_ai_catalog(&self, cx: &mut App)`；`HostEvent::McpStatusChanged`）
- Move tests: `settings/tests.rs` 中 10 个供应商、11 个 MCP、4 个技能测试及触及三页的混合测试 → `crates/mm-ui/tests/plugins/chat_settings.rs`

**Interfaces:**
- Consumes: C2 `SettingsPageContribution`、`settings_page`、`settings_search_entries`。
- Produces（Chat 清单）：`settings_pages = [providers(icon 同今天), skills, mcp]`，label 用今天的 `settings.section.{providers,skills,mcp}` 移入插件后的 key；`ProvidersPage`、`SkillsPage`、`McpPage` 为独立 `Entity` 视图（原 `ProviderPane`/`SkillsPane`/`McpPane` 状态成为各自视图的字段），`test-support` 下公开今天 `settings/tests.rs` 用到的内部项（`parse_claude_cursor_mcp_json`、`validate_mcp_url_input`、`ApiDialect`、`PROVIDER_PRESETS`、`UrlProblem`、`base_url_problem`、`reasoning_preview`、`validate_base_url_input`、`base_url_placeholder`、`status_of`、`reload`、`SkillFilter`、`focus_skill`、`hold_finished_oauth_for_test`）。

- [ ] **Step 1: 写失败测试**（旧测试搬入后加）

```rust
#[gpui_kit::test] fn settings_sidebar_groups_chat_pages_under_plugin_name(cx)   // 侧边栏：应用偏好(通用/播放/关于) + “AI Chat”(供应商/技能/MCP)
#[gpui_kit::test] fn settings_search_finds_plugin_provider_rows(cx)              // 搜索已存在的供应商名 → 命中 → 回车跳到供应商页并高亮该行
#[gpui_kit::test] fn closing_settings_clears_plugin_page_secret_inputs(cx)       // 在供应商页输入 API key → 关闭再打开 → 输入框为空
#[gpui_kit::test] fn tab_menu_plugin_settings_opens_first_page(cx)              // Chat 标签右键 “插件设置…” → 设置窗口打开在供应商页
```

- [ ] **Step 2: 运行确认失败**

Run: `mmcargo test -p mm-ui --features test-support --test plugins chat_settings -- --test-threads=3`
Expected: 新增 4 个 FAIL

- [ ] **Step 3: 搬迁并实现**
Run: `grep -rn "providers::\|skills::\|mcp::\|SettingsProviders\|SettingsSkills\|SettingsMcp\|SearchTarget::Provider\|SearchTarget::Skill\|SearchTarget::Mcp" crates/mm-ui crates/mm-core crates/mm-i18n --include='*.rs'`
Expected: 无输出。

- [ ] **Step 4: 运行测试与门禁**

Run: `mmcargo nextest run -p mm-ui -p mm-plugin-chat -j 3 --features test-support -E 'not binary(=rendering)'`
Expected: PASS
Run: `bash scripts/guardrails.sh --lint`
Expected: 通过

- [ ] **Step 5: Commit**

```bash
git add -A crates messages
git commit -m "refactor(plugins)!: AI provider, skill and MCP settings become chat plugin settings pages"
```

---

### Task D6: 清理残留、文档、全量门禁

**Files:**
- Delete: `crates/mm-ui/src/dock_tools/`（含 `shared.rs`、`tests.rs` 剩余部分；仍需要的外壳测试移到 `crates/mm-ui/src/tests.rs` 或 `dock/tests.rs`）、`crates/mm-ui/src/plugins/{chat.rs,transcode.rs,properties.rs}`（若 D2–D4 未删）
- Modify: `crates/mm-ui/src/lib.rs`（删 `pub mod ai;`、`pub mod dock_tools;` 及过时的 crate 文档“Phase 4 panes live in …”）
- Modify: `AGENTS.md`（§1 架构：插件层与 `crates/plugins/*`；§2 层级表加 `mm-plugin-api`(5)、`mm-plugin-*`(6)，不变量加“插件不得依赖 `mm-ui` 或其他插件”；§4 测试：插件 UI 测试在 `crates/mm-ui/tests/plugins.rs`，插件 `test-support` 特性；nextest `media-tools` 选择规则；§5 i18n：主程序 9 个 area + 插件目录；§7 Rule 1 / Rule 4 描述）、`CLAUDE.md`（常用命令加 `cargo test -p mm-ui --features test-support --test plugins`，新增插件的步骤一行）、`README.md`、`messages/README.md`
- Modify: `docs/project-decisions.md` 决策 #33 的 Evidence 补上 `crates/plugins/` 与 `crates/mm-plugin-api/`

**Interfaces:**
- Consumes: D1–D5。
- Produces: 新增插件的固定步骤（写进 AGENTS.md §2）：建 `crates/plugins/<id>/`（`Cargo.toml` 带 `[lints] workspace = true` 与 `test-support` 特性、`src/lib.rs` 带 `#![forbid(unsafe_code)]` 与 `pub fn plugin()`、`messages/`）→ `crates/mm-ui/Cargo.toml` 加一行依赖（并在 `test-support` 转发）→ `builtin_plugins()` 加一行 → `crates/mm-ui/tests/plugins/<id>.rs`。

- [ ] **Step 1: 残留扫描（作为失败检查）**

Run: `grep -rnE "dock_tools|ChatTabPane|TrackPropertiesTabPane|MultiPropertiesTabPane|TranscodeTabPane|DockTab\b|DockTool|crate::ai::|tab_running|begin_transcode_job|spawn_pane_|pane_width\(|right_chat" crates xtask .config --include='*.rs' --include='*.toml'`
Expected（修改前）：可能仍有命中。

- [ ] **Step 2: 删除残留并更新文档**

- [ ] **Step 3: 再次扫描**

Run: 同 Step 1
Expected: 无输出。
Run: `for f in crates/plugins/*/Cargo.toml; do grep -q 'workspace = true' "$f" && grep -q 'test-support' "$f" || echo "missing in $f"; done`
Expected: 无输出。

- [ ] **Step 4: 全量门禁**

Run: `bash scripts/guardrails.sh --full`
Expected: 全部通过（Rules 1–9、fmt、actionlint、所有 Clippy 配置含 Windows 目标、`cargo machete`、`cargo deny`、nextest、doctest、rendering、rustdoc、FFmpeg 脚本检查）。
Run: `df -h . && du -sh target`
Expected: 记录数字；若 `target` 比计划 A 开始时多出 10 GB 以上，按记忆里的方法清理过期单元。

- [ ] **Step 5: Commit**

```bash
git add -A crates xtask AGENTS.md CLAUDE.md README.md messages docs/project-decisions.md
git commit -m "chore: remove dock_tools leftovers and document the plugin workspace"
```
