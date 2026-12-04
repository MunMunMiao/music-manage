# 插件化 A：彻底删除“去重 / 整理” Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 从所有层（UI、菜单、RPC、引擎、数据库、遥测、i18n、测试、文档）删除“去重 / 整理”功能，不留任何残留，保留“复制歌单”。

**Architecture:** 自顶向下删除：先删 UI 与菜单入口（连同 `DockTab::Dedupe` 与两个 `MenuAction`），再删 RPC、`AppService`、`mm-media` 整理器、`mm-db` 查重与路径重绑、`mm-core` 相关类型与遥测，最后清 i18n、文档和残留扫描。每个任务结束时整个 workspace 可编译、相关测试通过。

**Tech Stack:** Rust 2024 workspace，GPUI（`gpui-kit` 0.11.0），SQLite（`rusqlite`），nextest。

**Spec:** `docs/superpowers/specs/2026-12-03-builtin-plugins-design.md`（§6.0、§6.8、附录 B）

## Global Constraints

- 破坏性修改，不留残留、不做兼容：不留别名、`#[deprecated]`、转发函数、无人使用的 key / 函数 / 类型（spec §6.0）。
- 保留“复制歌单”整条链路：`MenuAction::WorklistDuplicate`（`"worklist:duplicate"`）、RPC `worklists.duplicate`、`duplicate_worklist*`、`DuplicateWorklistParams`、`MetricOp::DbDuplicateWorklist`、`shell.worklists.action.duplicate*` key 及其测试。
- 保留 `inspector.tags.duplicate`（标签编辑器的重复标签提示）、`mm-audio` 封面缓存的 `*DEDUPED*` 计数、`mm-ai/src/oauth.rs` 的单飞去重、`mm-media` 的 `GLOBAL_WRITE_GATE`（在 `metadata_edit.rs`，标签写入仍在用）。
- 在当前仓库的一个分支上工作（`git switch -c feat/builtin-plugins`），不要创建自带 `target/` 的 worktree。
- 本计划里写作 `mmcargo` 的地方一律展开为：
  `nice -n 10 env CARGO_BUILD_JOBS=3 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0 cargo`；
  libtest 加 `-- --test-threads=3`，nextest 加 `-j 3`。同一时间只运行一个编译任务；开始前看一眼 `df -h .`，剩余不足 15 GB 先按记忆里的方法清理 `target/`。
- 每次提交前运行 `bash scripts/guardrails.sh`（Rules 1–9 + fmt + actionlint）。
- 提交信息结尾加：`Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`。

## Review Focus

1. 数据库里已保存的工作区含 `"kind":"dedupe"` 标签：应用启动后回到默认工作区，不崩溃、不报错弹窗 → Task 1 Step 1 的 `mm-db` 测试。
2. 后端 / shell 钩子发来旧的 `"dialog:organize"` / `"dialog:duplicates"` 菜单动作：被当作未知动作忽略，不崩溃 → Task 1 Step 1 的 `MenuAction` 反序列化测试。
3. 转码测试在模块改名后仍在 `media-tools` 串行组里（否则会并发跑 FFmpeg）→ Task 2 Step 7 的 `nextest show-config test-groups` 检查。
4. “复制歌单”仍可用 → Task 2 Step 6 跑现有 `duplicate_worklist*` 测试。
5. 曲库右键菜单删掉两项后分隔线不出现连续两条或结尾分隔线 → Task 1 Step 1 的 UI 测试检查菜单最后一项不是分隔线。

---

### Task 1: 删除 UI、菜单入口与 `DockTab::Dedupe`

**Files:**
- Delete: `crates/mm-ui/src/dock_tools/dedupe_organize.rs`、`crates/mm-ui/src/dock_tools/dedupe_organize/selectors.rs`、`crates/mm-ui/src/dock_tools/dedupe_organize/views.rs`
- Modify: `crates/mm-ui/src/dock_tools/mod.rs`（:1、:3、:9）
- Modify: `crates/mm-ui/src/dock/dock_tab_body.rs`（:5、:81-82）、`crates/mm-ui/src/dock/dock_panel.rs`（:730、:749-751、:924、:967-969、:1125）
- Modify: `crates/mm-ui/src/layout/command_center.rs`（:620、:704-717）
- Modify: `crates/mm-ui/src/library/context_menu.rs`（:231-232、:530-569）
- Modify: `crates/mm-ui/src/state.rs`（:75）、`crates/mm-ui/src/state/docks.rs`（:136-137、:191-230、:285-289、:315-330、:542-543、:553 等 Dedupe 分支）
- Modify: `crates/mm-ui/src/state/menu_commands.rs`（:72、:74）、`crates/mm-ui/src/actions.rs`（:29、:31、:255-256 的 cmd-r / ctrl-r、:395、:397）、`crates/mm-ui/src/ui_tree_audit.rs`（:79 `"dedupe-scroll-"`）
- Modify: `crates/mm-core/src/menu_action.rs`（`DialogOrganize`、`DialogDuplicates` 及 :189、:191、:274、:276）
- Modify: `crates/mm-core/src/workspace.rs`（`default_organize_template` :10-12、`DockTab::Dedupe` :59-70、`id()` 分支 :103、`validate_tab` 分支 :276-278、测试 :470-480、:503-504、:596-604）、`crates/mm-core/src/ids.rs`（`DedupeMode` :183-187）、`crates/mm-core/src/lib.rs`（:235-243 测试中的对应项）
- Modify: `crates/mm-i18n/src/menu_template.rs`（:232-242）、`crates/mm-i18n/src/menu_copy.rs`（字段 `organize_files`、`find_duplicates` 及 10 个语言表）
- Modify: `crates/mm-app/src/validate.rs`（:677-679 Dedupe 分支）
- Modify: `messages/parts/library.*.json`、`messages/parts/shell.*.json`、`messages/parts/settings.*.json`（10 种语言）、`crates/mm-i18n/tests/catalog_snapshot.rs`
- Test: `crates/mm-core/src/menu_action.rs`（tests 模块）、`crates/mm-db/src/tests.rs`、`crates/mm-ui/src/library/tests.rs`

**Interfaces:**
- Consumes: 无。
- Produces: `mm_core::DockTab` 只剩 `Chat | Transcode | TrackProp | MultiProp`；`mm_ui::state::DockTool` 只剩 `Chat | Transcode`；`MenuAction` 不再有 `DialogOrganize` / `DialogDuplicates`。

- [ ] **Step 1: 写失败测试**

在 `crates/mm-core/src/menu_action.rs` 的 tests 模块：

```rust
#[test]
fn removed_dedupe_organize_actions_do_not_deserialize() {
    for raw in ["\"dialog:organize\"", "\"dialog:duplicates\""] {
        assert!(serde_json::from_str::<MenuAction>(raw).is_err(), "{raw} must be unknown");
    }
    assert_eq!(MenuAction::ALL.len(), 79);
    assert!(MenuAction::ALL.iter().all(|a| !matches!(a.as_str(), "dialog:organize" | "dialog:duplicates")));
}
```

（`MenuAction::ALL` 的数组长度字面量 :172 从 81 改为 79。）

在 `crates/mm-db/src/tests.rs`：

```rust
#[test]
fn stored_workspace_with_dedupe_tab_loads_as_default() {
    let db = LibraryDatabase::open_in_memory().unwrap();
    let settings = SettingsService::new(db);
    let legacy = r#"{"docks":{"left":{"open":false,"size":300,"tabIds":[],"activeTabId":null},
        "right":{"open":true,"size":360,"tabIds":["d1"],"activeTabId":"d1"},
        "bottom":{"open":false,"size":240,"tabIds":[],"activeTabId":null}},
        "tabs":{"d1":{"kind":"dedupe","id":"d1","title":"Dupes"}},"popouts":{}}"#;
    settings.set_raw_json(&[(SettingsKey::Workspace, legacy.to_owned())]).unwrap();
    assert_eq!(settings.get().unwrap().workspace, WorkspaceState::default());
}
```

（`SettingsKey::Workspace` 用 `settings.rs:288` `settings_key_name` 对应的变体名。）

在 `crates/mm-ui/src/library/tests.rs`（复用该文件的 `boot`、`seed` 与右键流程，参照 :1630-1660）：

```rust
#[gpui_kit::test]
fn row_menu_has_no_organize_or_dedupe_entries(cx: &mut TestAppContext) {
    // 右键一行后：
    // assert!(window.try_find("track-context-menu").is_some());
    // assert!(window.try_find("ctx-organize").is_none());
    // assert!(window.try_find("ctx-dedupe").is_none());
    // assert!(window.try_find("ctx-transcode").is_some());
    // 菜单最后一个可见元素不是分隔线（用 within("track-context-menu").elements() 的最后一项判断）。
}
```

- [ ] **Step 2: 运行确认失败**

Run: `mmcargo test -p mm-core removed_dedupe_organize_actions -- --test-threads=3`
Expected: FAIL（`dialog:organize` 仍可反序列化）
Run: `mmcargo test -p mm-ui --lib row_menu_has_no_organize_or_dedupe_entries -- --test-threads=3`
Expected: FAIL（`ctx-organize` 存在）

- [ ] **Step 3: 删除**

按 Files 列表删除去重 / 整理的全部 UI 与入口：工具面板三个文件；`DockTool::Dedupe` / `DedupeOrganize` 及 `open_or_focus_dedupe_mode`、`find_dedupe_tab`、`make_tool_tab` 的对应分支；`add_menu` 与空停靠区按钮里的 Dedupe 项；`tab_icon` / `tool_icon` / 命令中心 `tab_icon` 的 Dedupe 分支；命令中心 `DialogDuplicates`、`DialogOrganize` 两行；右键 `ctx-organize`、`ctx-dedupe` 两项（同时删掉因此多余的分隔线）；`apply_menu_action` 的两个分支；`actions.rs` 里两个动作类型、cmd-r / ctrl-r 绑定；`ui_tree_audit.rs` 的 `"dedupe-scroll-"`；`MenuAction` 两个变体；`DockTab::Dedupe`、`DedupeMode`、`default_organize_template`；`mm-app` 校验分支；原生菜单模板与 `menu_copy` 的两个字段。

- [ ] **Step 4: 删除引用这些项的测试**

Run: `grep -rn "Dedupe\|dedupe_organize\|DialogOrganize\|DialogDuplicates\|ctx-organize\|ctx-dedupe\|organize_files\|find_duplicates" crates/mm-ui crates/mm-core crates/mm-i18n crates/mm-app/src/validate.rs`
对每个命中的测试：只测去重 / 整理的整段删除（已知 `dock_tools/tests.rs` :128、:212、:3098、:3383、:5343；`library/tests.rs` :3208、:5122、:5327；`src/tests.rs` :733、:972、:1087、:3212、:3281、:4734、:8413 等约 15 个；`tests/rendering.rs:748`）；混合测试（`dock_tools/tests.rs` :5466、:5610）只删去重 / 整理那部分断言。
Expected: 上面的 grep 不再有输出（`mm-audio` 封面缓存的 `DEDUPED` 不在扫描目录里）。

- [ ] **Step 5: 删除 i18n key**

从 10 种语言的 `messages/parts/*.json` 删除：`library.organize.*`、`library.duplicates.*`、`library.dedupeOrganize.*`、`library.contextMenu.organize`、`library.bulk.organize`、`library.header.duplicates`、`library.header.organize`、`shell.dock.dedupeOrganize`、`shell.command.findDuplicates`、`shell.command.organizeFiles`、`shell.command.organizeShortcutMac`、`shell.command.organizeShortcutPc`、`settings.shortcuts.organizeFiles`、`settings.shortcuts.organizeFilesKeys`。更新 `catalog_snapshot.rs` 的 `library` / `shell` / `settings` 计数为删除后的实际数（运行一次 `mmcargo insta test -p mm-i18n --accept` 或手改内联快照）。
Run: `grep -rn "\"library\.organize\.\|\"library\.duplicates\.\|dedupeOrganize\|organizeFiles\|findDuplicates\|organizeShortcut" messages crates`
Expected: 无输出。

- [ ] **Step 6: 运行测试**

Run: `mmcargo test -p mm-core -p mm-i18n -p mm-db -- --test-threads=3`
Expected: PASS（含 Step 1 的两个新测试）
Run: `mmcargo nextest run -p mm-ui -p mm-app -j 3 -E 'not binary(=rendering)'`
Expected: PASS
Run: `bash scripts/guardrails.sh`
Expected: 全部通过

- [ ] **Step 7: Commit**

```bash
git add -A crates messages
git commit -m "refactor!: remove the dedupe/organize dock tool and its menu entry points"
```

---

### Task 2: 删除 RPC、`AppService`、引擎与遥测

**Files:**
- Modify: `crates/mm-app/src/dispatch.rs`（导入 :13、:26-27；`find_duplicates` :288-293；`organize_preview` :413-420；`organize_apply` :422-447；分发分支 `"worklists.findDuplicates"` :1114-1118、`"organize.preview"` :1143-1146、`"organize.apply"` :1147-1150）
- Modify: `crates/mm-app/src/validate.rs`（`organize()` :496-505、导入 :10）、`crates/mm-app/src/error.rs`（:14、:26、:58 `Organize`）、`crates/mm-app/src/media_ops.rs`（:32、:71 `MediaOperation::Organize`）、`crates/mm-app/src/service.rs`（:897）
- Modify: `crates/mm-app/src/tests/coverage.rs`（:28 及 :36-38、:88、:246、:273、:311-318）、`crates/mm-app/src/tests/e2e.rs`（:434-458、:1026-1037）、`crates/mm-app/src/tests/errors.rs`（:6、:69-80）、`crates/mm-app/src/tests/shell.rs`（:105）
- Modify: `crates/mm-core/src/rpc.rs`（:31、:38-39）、`crates/mm-core/src/edit.rs`（:274-311 及 :1 文档行）、`crates/mm-core/src/library.rs`（:324 `DuplicateGroup`）、`crates/mm-core/src/ids.rs`（:226 `LibraryChangeReason::Organize`、:359 `OrganizePreviewStatus`）、`crates/mm-core/src/telemetry.rs`（`DbFindWorklistDuplicates`、`MediaOrganize`、`DbRebindTrackPath` 及其 `ALL` / 名称分支，`COUNT` 60 → 57）
- Modify: `crates/mm-db/src/library_repo.rs`（`find_worklist_duplicates` :626-632、`FIND_WORKLIST_DUPLICATES_SQL` :2765、`find_worklist_duplicates_on_conn` :2776+、导入 :25；`rebind_track_path` :413-420、`rebind_track_paths` :422-428、`rebind_track_paths_in_tx` :1904+、`rebind_track_path_on_conn`）
- Modify: `crates/mm-db/src/tests.rs`（:1210-1229 段、:1386、:1539、:2206 整个测试、:2267 段、:2686 整个测试）、`crates/mm-db/tests/perf_benchmarks.rs`（:447）
- Delete: `crates/mm-media/src/organizer.rs`、`crates/mm-media/tests/organizer_snapshot.rs`
- Modify: `crates/mm-media/src/lib.rs`（:1 文档、:10、:40-45）、`crates/mm-media/src/tests/perf_bench.rs`（:856-945 `organize_preview_and_apply_500_tracks_benchmark`）
- Rename: `crates/mm-media/src/tests/organize_transcode.rs` → `crates/mm-media/src/tests/transcode.rs`（删整理测试 :44、:137、:182、:222、:284、:349-373、:464、:499 及仅它们用的辅助函数；保留 :425、:792、:827 的转码测试）；`crates/mm-media/src/tests/mod.rs:5`
- Modify: `.config/nextest.toml:29`（`organize_transcode` → `transcode`）
- Test: `crates/mm-app/src/tests/coverage.rs`、`crates/mm-core/src/telemetry.rs` tests

**Interfaces:**
- Consumes: Task 1 已删的 `DockTab::Dedupe`、`MenuAction` 变体。
- Produces: `mm_core::rpc::RPC_METHODS.len() == 89`；`MetricOp::COUNT == 57`；`mm_media` 不再导出任何 organize 项；`LibraryRepository` 不再有 `find_worklist_duplicates`、`rebind_track_path(s)`。

- [ ] **Step 1: 写失败测试**

`crates/mm-app/src/tests/coverage.rs`：把 :28 改为 `assert_eq!(RPC_METHODS.len(), 89);`，并新增：

```rust
#[test]
fn removed_dedupe_organize_methods_are_unknown() {
    for m in ["worklists.findDuplicates", "organize.preview", "organize.apply"] {
        assert!(!RPC_METHODS.contains(&m), "{m} must be gone");
    }
}
```

另在 `coverage.rs` 用该文件已有的分发测试方式调用 `"organize.preview"`，断言返回“未知方法”错误码（与文件里其他未知方法用例相同的错误码）。

`crates/mm-core/src/telemetry.rs` tests：

```rust
#[test]
fn metric_ops_exclude_removed_organize_and_rebind_ops() {
    assert_eq!(MetricOp::COUNT, 57);
    let names: Vec<_> = MetricOp::ALL.iter().map(|op| op.name()).collect();
    for gone in ["db.find_worklist_duplicates", "media_op.organize", "db.rebind_track_path"] {
        assert!(!names.contains(&gone), "{gone} must be gone");
    }
}
```

- [ ] **Step 2: 运行确认失败**

Run: `mmcargo test -p mm-app removed_dedupe_organize_methods -- --test-threads=3`
Expected: FAIL
Run: `mmcargo test -p mm-core metric_ops_exclude -- --test-threads=3`
Expected: FAIL（`COUNT` 仍为 60）

- [ ] **Step 3: 确认路径重绑在生产代码里只被整理器使用**

Run: `grep -rn "rebind_track_path" crates --include='*.rs' | grep -v "/tests\|tests.rs\|perf_bench\|organizer.rs\|fn rebind_track_path"`
Expected: 无输出（核对时 `rebind_track_path` 单数版本也只有测试在用，`mm-app` 没有调用者）。若出现生产调用者，保留单数版本与 `DbRebindTrackPath`，把测试里的 `COUNT` 改为 58、`gone` 去掉 `"db.rebind_track_path"`。

- [ ] **Step 4: 删除**

按 Files 列表删除：三个 RPC 方法名与分发分支、`AppService` 的三个方法与 `validate::organize`、`AppError::Organize`、`MediaOperation::Organize`、`LibraryChangeReason::Organize`、`OrganizePreviewStatus`、`OrganizeRequest` / `OrganizePreviewItem` / `OrganizePreview` / `OrganizeResult`、`DuplicateGroup`、三个 `MetricOp`、`mm-media::organizer`（含 `sanitize_path_component`）、`mm-db` 查重与路径重绑函数及 SQL。`GLOBAL_WRITE_GATE` 保留在 `metadata_edit.rs`。

- [ ] **Step 5: 清理测试与模块名**

删除 / 修剪 Files 列表中的测试与基准；把 `organize_transcode.rs` 改名为 `transcode.rs`，只保留转码测试；`tests/mod.rs` 与 `.config/nextest.toml:29` 同步改名。
Run: `grep -rn "organiz\|find_worklist_duplicates\|DuplicateGroup\|rebind_track_path\|MediaOrganize\|OrganizePreview" crates .config --include='*.rs' --include='*.toml'`
Expected: 无输出（若 Step 3 保留了单数 `rebind_track_path`，它和它的测试除外）。

- [ ] **Step 6: 运行测试**

Run: `mmcargo test -p mm-core -p mm-db -- --test-threads=3`
Expected: PASS（含 `duplicate_worklist_rejects_blank_name_before_missing_source`）
Run: `mmcargo nextest run -p mm-media -p mm-app -p mm-ui -j 3 -E 'not binary(=rendering)'`
Expected: PASS

- [ ] **Step 7: 确认转码测试仍在串行组**

Run: `mmcargo nextest show-config test-groups -p mm-media`
Expected: `media-tools` 组列出 `tests::transcode::` 下的转码测试，且没有 `organize_transcode`。

- [ ] **Step 8: Commit**

```bash
git add -A crates .config
git commit -m "refactor!: remove organize/duplicate RPCs, the organizer engine and their telemetry"
```

---

### Task 3: 文档与残留扫描

**Files:**
- Modify: `README.md`（:17、:34）、`AGENTS.md`（:47 的整理器描述）、`CLAUDE.md`（若提及）
- Modify: `crates/mm-ai/src/compaction.rs:2426`（测试提示词里的 “Organize …” 仅是示例文本：改成不涉及整理功能的句子，例如 “Fix missing genres across my lossless albums.”）

**Interfaces:**
- Consumes: Task 1–2。
- Produces: 仓库（除 `docs/superpowers/` 历史规格与计划）不再提及去重 / 整理功能。

- [ ] **Step 1: 残留扫描（作为失败检查）**

Run: `grep -rniE "organi[sz]e|dedupe|find.?duplicates|duplicates\.title" --include='*.rs' --include='*.json' --include='*.md' --include='*.toml' . | grep -v "^./target\|^./docs/superpowers/\|^./taglib/\|cover_cache\|DEDUPED\|oauth.rs\|inspector.tags.duplicate\|duplicate_worklist\|worklist:duplicate\|worklists.duplicate\|DuplicateWorklist"`
Expected（修改前）：列出 README / AGENTS.md / compaction.rs 等残留。

- [ ] **Step 2: 修改文档与示例文本**

删除 README 与 AGENTS.md 中描述去重 / 整理的句子（AGENTS.md §2 `mm-media` 一行里的 “organizer” 去掉）；改写 `compaction.rs:2426` 的示例句。

- [ ] **Step 3: 再次扫描**

Run: 同 Step 1
Expected: 无输出。

- [ ] **Step 4: 全量门禁**

Run: `bash scripts/guardrails.sh --lint`
Expected: 全部通过（含 `cargo machete`：若 `mm-media` 因删除整理器而有依赖不再使用，从 `Cargo.toml` 删除该依赖）。

- [ ] **Step 5: Commit**

```bash
git add -A README.md AGENTS.md CLAUDE.md crates
git commit -m "docs: drop dedupe/organize from README and AGENTS.md"
```
