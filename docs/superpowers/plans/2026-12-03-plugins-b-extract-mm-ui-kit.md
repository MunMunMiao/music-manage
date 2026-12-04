# 插件化 B：抽出 `mm-ui-kit` 组件库 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 把 `crates/mm-ui/src/components/` 与 `theme.rs` 搬进新 crate `crates/mm-ui-kit`，让以后的插件 crate 能用同一套组件，且所有 UI 规则继续覆盖搬走的文件。

**Architecture:** 先在 `mm-ui` 内部切断组件对外壳状态的依赖（`CoverArt`、`ToastOverlay`），再整体搬迁并机械改写 import，最后把 Rules 3/5/7/9 的扫描范围改成“UI 源码根列表”（已包含以后的 `crates/mm-plugin-api/src` 与 `crates/plugins/*/src`）。

**Tech Stack:** Rust 2024，`gpui-kit` 0.11.0，xtask guardrails。

**Spec:** `docs/superpowers/specs/2026-12-03-builtin-plugins-design.md`（§6.0、§6.1、§6.11）。前置：计划 A 已完成。

## Global Constraints

- 破坏性修改，不留残留：不在 `mm-ui` 里留 `pub use mm_ui_kit::{components, theme}` 之类的转发，所有调用处改成新路径。
- `mm-ui-kit` 只依赖 `mm-core`、`mm-i18n`、`gpui-kit`、`url`；**不得**依赖 `mm-app` 或 `mm-ui`，不得读取 `WorkbenchState`。
- 层级（Rule 1）：`mm-ui-kit` = 4，`mm-ui` = 7（5、6 留给计划 C/D 的 `mm-plugin-api` 与插件）。
- 每个新 `lib.rs` 带 `#![forbid(unsafe_code)]`；`Cargo.toml` 带 `[lints] workspace = true`。
- 元素 id、无障碍语义、焦点行为、RTL、主题对比度不变（现有测试即证明）。
- `mmcargo` = `nice -n 10 env CARGO_BUILD_JOBS=3 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0 cargo`；libtest 加 `-- --test-threads=3`，nextest 加 `-j 3`；同一时间一个编译任务；先看 `df -h .`。
- 每次提交前 `bash scripts/guardrails.sh`；提交信息结尾 `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`。

## Review Focus

1. 搬迁后任何一个组件里的违规（原始 `px(12.)`、`rgb(`、1200 行超限、`.track_focus` 在 `.test_support()` 之前）仍被 guardrails 报出来 → Task 3 的规则自测。
2. 点击底栏 / 曲库 / 属性面板里的封面仍打开全屏灯箱，且灯箱标题、副标题与今天一致 → Task 1 Step 1 的 UI 测试。
3. 导入失败 toast 的“重试”按钮在扫描中或有模态框时仍禁用 → Task 1 Step 1 的 toast 测试。
4. 屏幕阅读器仍能收到 toast 的礼貌播报（`shell_accesskit_names_footer_results_and_announces_toasts`）→ Task 2 Step 5 运行它。
5. 两个 GPUI 后端都能编译（`gpui-fast` 默认与 `--no-default-features`）→ Task 2 Step 6。

---

### Task 1: 切断组件对外壳状态的依赖（仍在 `mm-ui` 内）

**Files:**
- Modify: `crates/mm-ui/src/components/cover_art.rs`
- Modify: `crates/mm-ui/src/components/toast.rs`、`crates/mm-ui/src/components/mod.rs`、`crates/mm-ui/src/components/focus_scope.rs`
- Create: `crates/mm-ui/src/cover.rs`（外壳侧封面拼装）、`crates/mm-ui/src/layout/toast_overlay.rs`（外壳侧 toast 视图）
- Modify: `crates/mm-ui/src/layout/unified_footer.rs:412-420`、`crates/mm-ui/src/library/cells.rs:276-277`、`crates/mm-ui/src/library/row_ghost.rs:108,140`、`crates/mm-ui/src/dock_tools/track_properties/common_view.rs:95-104`、`crates/mm-ui/src/dock_tools/multi_properties/form_view.rs:273-282`、`crates/mm-ui/src/app.rs:5,284`、`crates/mm-ui/src/dock/popout_window_view.rs:4,117`、`crates/mm-ui/src/state/models.rs`（`ToastTone`）、`crates/mm-ui/src/tests.rs:11728,11752,260-265`
- Test: `crates/mm-ui/src/components/cover_art.rs`、`crates/mm-ui/src/components/toast.rs`（各自 tests 模块）

**Interfaces:**
- Produces（组件侧，之后原样搬进 kit）：
  - `CoverArt::new(track_id: i64, image: Option<Arc<RenderImage>>, size: CoverSize, theme: MonoTheme) -> CoverArt`；`.cleared(bool)`；`.label(impl Into<SharedString>)`（无预览时的无障碍名）；`.on_preview(label: impl Into<SharedString>, handler: impl Fn(&mut Window, &mut App) + 'static)`（有图且 `track_id > 0` 时才可点）。元素 id 仍由 `cover_ids(track_id, side)` 生成。
  - `pub enum ToastTone { Ok, Warn, Err, Info }`（从 `state/models.rs` 移到 `components/toast.rs`）；`pub struct ToastItem { pub id: u64, pub message: SharedString, pub tone: ToastTone, pub action: Option<ToastAction> }`；`pub struct ToastAction { pub label: SharedString, pub disabled: bool, pub on_press: Rc<dyn Fn(&mut Window, &mut App)> }`；`ToastStack::new(items: Vec<ToastItem>, close_label: SharedString, theme: MonoTheme, on_dismiss: impl Fn(u64, &mut Window, &mut App) + 'static) -> ToastStack`（`RenderOnce`，内部保留 `deferred(`、最多 3 条、`toast-{id}` / `toast-action-{id}` 等现有 id）。
  - `FocusScope` 改为 `pub` 并手写 `Debug`（`finish_non_exhaustive()`）；`dismiss_popup_menu_on_modal`、`panel::describe` 改为 `pub`。
- Produces（外壳侧）：`pub(crate) struct TrackCover { pub track_id: i64, pub cover_hash: Option<SharedString>, pub has_cover: bool, pub cleared: bool, pub size: CoverSize, pub preview: bool, pub title: Option<SharedString>, pub subtitle: Option<SharedString> }`；`pub(crate) fn track_cover(state: &Entity<WorkbenchState>, cover: TrackCover, cx: &mut App) -> CoverArt`（在 `crates/mm-ui/src/cover.rs`，负责 `cached_cover_image` / `resolve_cover_image`、本地化标签、`open_image_viewer_at`）；`ToastOverlay`（`crates/mm-ui/src/layout/toast_overlay.rs`，读状态后渲染 `ToastStack`）。

- [ ] **Step 1: 写失败测试**

`components/cover_art.rs` tests：

```rust
#[gpui_kit::test]
fn cover_art_preview_handler_runs_only_with_an_image(cx: &mut TestAppContext) {
    // 渲染两张：image = Some(sized test image)，image = None；都 .on_preview("Preview", 计数闭包)。
    // 点击有图那张：计数 == 1；无图那张没有可点击语义（snapshot.role 不是 Button / 点击后计数仍为 1）。
    // 有预览时 aria label == "Preview"；无预览时 aria label == .label(...) 给的值。
}
```

`components/toast.rs` tests：

```rust
#[gpui_kit::test]
fn toast_stack_shows_last_three_and_respects_disabled_action(cx: &mut TestAppContext) {
    // 4 条 ToastItem（第 4 条带 ToastAction { disabled: true }）。
    // 断言 toast-1 不存在，toast-2..toast-4 存在；toast-action-4 disabled == Some(true)；
    // 点击关闭按钮调用 on_dismiss(4)。
}
```

（`sized_image_source` 见 AGENTS.md §4；用 `apply_theme_to_gpui` 起主题，与组件现有测试相同。）

- [ ] **Step 2: 运行确认失败**

Run: `mmcargo test -p mm-ui --lib components:: -- --test-threads=3`
Expected: FAIL（`CoverArt::new` 签名不符、`ToastStack` 不存在）

- [ ] **Step 3: 实现**

按 Interfaces 改 `CoverArt`（删除 `state` 字段与所有 `crate::state` / `mm_i18n::t` 读取，`url` 拼链接与 `open_image_viewer_at` 移到 `cover.rs::track_cover`）；`toast.rs` 改为纯 `ToastStack`，现有 `ToastOverlay` 的状态读取（`toasts()`、`import_dialog().scanning`、`allows_modal(Modal::Import)`、`retry_import`、`dismiss_toast`、`t("shell.close")`）搬到 `layout/toast_overlay.rs`。`polite_live_region` 的 `#[cfg(test)] crate::tests::record_toast_accesskit` 改为 `components/toast.rs` 内的 `#[cfg(any(test, feature = "test-support"))] pub mod accesskit_probe { pub fn record(id, node); pub fn take() -> Option<(ElementId, accesskit::Node)> }`；`tests.rs` 的 `TOAST_ACCESSKIT` 读取改用 `take()`，删掉 `tests.rs:260-265` 的旧钩子。五个 `.preview(...)` 调用处与两个 `row_ghost` 构造处改用 `track_cover(...)`。

- [ ] **Step 4: 确认组件已无外壳依赖**

Run: `grep -rn "crate::state\|crate::tests\|crate::actions\|crate::app\|crate::library\|crate::dock\|crate::dialogs\|crate::format" crates/mm-ui/src/components crates/mm-ui/src/theme.rs`
Expected: 无输出。

- [ ] **Step 5: 运行测试**

Run: `mmcargo nextest run -p mm-ui -j 3 -E 'not binary(=rendering)'`
Expected: PASS（含 `deterministic_sized_image_source_layout_for_markdown_and_covers`、`shell_accesskit_names_footer_results_and_announces_toasts`）

- [ ] **Step 6: Commit**

```bash
git add -A crates/mm-ui
git commit -m "refactor(ui): cut CoverArt and the toast stack loose from WorkbenchState"
```

---

### Task 2: 建 `mm-ui-kit` crate 并整体搬迁

**Files:**
- Create: `crates/mm-ui-kit/Cargo.toml`、`crates/mm-ui-kit/src/lib.rs`
- Move: `crates/mm-ui/src/components/` → `crates/mm-ui-kit/src/components/`；`crates/mm-ui/src/theme.rs` → `crates/mm-ui-kit/src/theme.rs`（用 `git mv`）
- Modify: 根 `Cargo.toml`（`members`、`default-members`、`[workspace.dependencies]` 加 `mm-ui-kit = { path = "crates/mm-ui-kit", version = "=0.1.0" }`）
- Modify: `crates/mm-ui/Cargo.toml`（加 `mm-ui-kit.workspace = true`；dev-deps 加 `mm-ui-kit = { workspace = true, features = ["test-support"] }`；`test-support` 特性转发 `mm-ui-kit/test-support`；若 `url` 只被 `cover.rs` 用则保留，否则删）
- Modify: `crates/mm-ui/src/lib.rs`（删 `pub mod components;`、`pub mod theme;`，加 `mod cover;`）
- Modify: `mm-ui` 内全部 `crate::components` / `crate::theme` / `use crate::{..., theme}` / `super::theme` 引用（约 61 + 70 个文件，另有 `state.rs:67`、`tests.rs:27`、`settings/tests.rs:34`、`library/tests.rs:29`、`ai/tests.rs:54`、`dock_tools/tests.rs:31`、`dock_tools/shared.rs:449`、`settings/chrome.rs:24`）
- Modify: `crates/mm-ui/src/main.rs:13`、`crates/mm-ui/tests/rendering.rs:50-53`、`crates/mm-ui/examples/playground.rs:44`
- Modify: `xtask/src/rules/dag.rs`（`CRATE_TIERS` 加 `("mm-ui-kit", 4)`，`mm-ui` 改 7；:87 的 gpui 检查放行 `mm-ui-kit`；`REQUIRED_NON_UI_CRATES` 与 :60 不变；自测 `valid_meta` 等同步）

**Interfaces:**
- Consumes: Task 1 的组件 API。
- Produces: `mm_ui_kit::components::*`（与原 `crate::components::*` 同名同签名）、`mm_ui_kit::theme::*`（含 `metrics`、`MonoTheme`、`apply_theme_to_gpui`）、`mm_ui_kit::components::toast::accesskit_probe`（`test-support` 特性）。

- [ ] **Step 1: 写失败测试**

`xtask/src/rules/dag.rs` tests：

```rust
#[test]
fn ui_kit_may_use_gpui_and_sits_below_mm_ui() {
    // 在 valid_meta 基础上加 mm-ui-kit（依赖 gpui-kit、mm-core、mm-i18n），mm-ui 依赖 mm-ui-kit。
    // 断言 check(meta) 无错误。
    // 再构造 mm-ui-kit 依赖 mm-ui：断言报“向上依赖”错误。
}
```

- [ ] **Step 2: 运行确认失败**

Run: `mmcargo test -p xtask ui_kit_may_use_gpui -- --test-threads=3`
Expected: FAIL（`mm-ui-kit` 没有层级 / gpui 依赖被拒）

- [ ] **Step 3: 改 DAG 规则使测试通过**

Run: `mmcargo test -p xtask -- --test-threads=3`
Expected: PASS

- [ ] **Step 4: 建 crate、搬文件、改 import**

`crates/mm-ui-kit/src/lib.rs`：`#![forbid(unsafe_code)]`、crate 文档一行、`pub mod components; pub mod theme;`。`Cargo.toml` features：`test-support = ["gpui-kit/test-support"]`；dev-deps `gpui-kit = { workspace = true, features = ["test-support"] }`。组件内部的 `crate::components::…` / `crate::theme::…` 路径在 kit 里仍然成立，不改。`mm-ui` 侧用 `sed` 把 `crate::components` → `mm_ui_kit::components`、`crate::theme` → `mm_ui_kit::theme`，再处理 `use crate::{…, theme, …}` 这类分组导入。
Run: `grep -rn "crate::components\|crate::theme\|mm_ui::components\|mm_ui::theme" crates/mm-ui`
Expected: 无输出。

- [ ] **Step 5: 运行测试**

Run: `mmcargo test -p mm-ui-kit -- --test-threads=3`
Expected: PASS（31 个组件测试 + 3 个主题测试 + Task 1 两个新测试）
Run: `mmcargo nextest run -p mm-ui -j 3 -E 'not binary(=rendering)'`
Expected: PASS

- [ ] **Step 6: 两个后端都编译**

Run: `mmcargo check -p mm-ui --all-targets --features test-support`
Run: `mmcargo check -p mm-ui --all-targets --no-default-features --features test-support`
Expected: 都成功。

- [ ] **Step 7: Commit**

```bash
git add -A Cargo.toml Cargo.lock crates xtask
git commit -m "refactor(ui)!: move components and theme into the mm-ui-kit crate"
```

---

### Task 3: 让 UI 规则覆盖 `mm-ui-kit`（及以后的插件 crate）

**Files:**
- Create: `xtask/src/rules/ui_roots.rs`
- Modify: `xtask/src/rules/mod.rs`（注册模块；自测 :53、:89、:138、:184-199 里的 `crates/mm-ui/src/components/...` 路径改为 kit 路径）
- Modify: `xtask/src/rules/ui_drift.rs`（:168、:173、:187）、`xtask/src/rules/component.rs`（:9-48 与 :509-560 的提示文案、:66 `SCRIM_OWNERS`、:187-210 `host_path_len`、:518-533 扫描与组件豁免、自测 :611、:706-728、:830、:908-917、:1015-1056）、`xtask/src/rules/design_tokens.rs`（:12、:26、:47-53、:237-255、:303、自测 :329、:436-458、:578-599）、`xtask/src/rules/process.rs`（:146、:151、自测 :271-273）
- Modify: `AGENTS.md`（:51、:55、:154、:163、:169、:172、:234、:238）、`docs/project-decisions.md`（决策 #4 :58 的路径）

**Interfaces:**
- Produces: `pub(crate) fn ui_source_roots(sources: &Sources) -> Vec<String>`，返回 `["crates/mm-ui/src", "crates/mm-ui-kit/src"]`，加上存在时的 `"crates/mm-plugin-api/src"`，再加上每个存在的 `crates/plugins/<name>/src`（按名字排序）；`pub(crate) const KIT_COMPONENTS_DIR: &str = "crates/mm-ui-kit/src/components";`；`pub(crate) const THEME_FILE: &str = "crates/mm-ui-kit/src/theme.rs";`。计划 C/D 不再需要改这四条规则的扫描范围。

- [ ] **Step 1: 写失败测试**

在各规则的 tests 模块（沿用各自的 `report_for` 辅助，路径改为 kit / 插件）：

```rust
// ui_drift.rs
#[test] fn ceiling_applies_to_kit_and_plugin_sources() {
    // crates/mm-ui-kit/src/components/huge.rs 1201 行非测试代码 → 报错；
    // crates/plugins/demo/src/lib.rs 同样 → 报错。
}
// design_tokens.rs
#[test] fn raw_pixel_literal_in_plugin_source_is_rejected() {
    // crates/plugins/demo/src/view.rs 含 `.px(px(12.))` → 1 个错误；
    // crates/mm-ui-kit/src/theme.rs 含 rgb( → 不报（主题文件豁免）。
}
// component.rs
#[test] fn plugin_source_cannot_hand_roll_deferred_but_kit_components_can() {
    // crates/plugins/demo/src/view.rs 含 `deferred(` → 报错；
    // crates/mm-ui-kit/src/components/x.rs 含 `deferred(` → 不报；
    // 插件里 `mm_ui_kit::components::ModalDialog::new(..).role(..)` → 不报（host_path_len 接受 mm_ui_kit:: 前缀）。
}
// process.rs
#[test] fn plugin_source_cannot_spawn_processes() {
    // crates/plugins/demo/src/lib.rs 含 std::process::Command::new → 报错。
}
```

- [ ] **Step 2: 运行确认失败**

Run: `mmcargo test -p xtask -- --test-threads=3`
Expected: 新增 4 个测试 FAIL，其余 PASS。

- [ ] **Step 3: 实现 `ui_roots.rs` 并让四条规则改用它**

各规则把硬编码的 `"crates/mm-ui/src"` 换成遍历 `ui_source_roots(sources)`；Rule 5 的组件豁免改为 `KIT_COMPONENTS_DIR`，`SCRIM_OWNERS` 与 Rule 9 的主题文件改为 `THEME_FILE`；Rule 9 的汇总过滤（:303）改为匹配任一 UI 根；提示文案里的 `crate::components` / `crate::theme` 改为 `mm_ui_kit::components` / `mm_ui_kit::theme`。

- [ ] **Step 4: 运行测试与门禁**

Run: `mmcargo test -p xtask -- --test-threads=3`
Expected: PASS
Run: `bash scripts/guardrails.sh --selftest`
Expected: 全部通过，且 Rule 9 的计数输出包含 `crates/mm-ui-kit/src` 的文件。

- [ ] **Step 5: 更新文档**

AGENTS.md：§2 层级表加 `mm-ui-kit`（Tier 4，组件与主题，只依赖 `mm-core`、`mm-i18n`、`gpui-kit`），`mm-ui` 改为 Tier 7；GPUI 限定不变量改为“只有 UI 层 crate（`mm-ui-kit`、`mm-ui`，以及以后的 `mm-plugin-api` 与 `crates/plugins/*`）可以依赖 `gpui*`”；§4 组件目录改为 `crates/mm-ui-kit/src/components/`，`crate::theme::metrics` 改为 `mm_ui_kit::theme::metrics`，“outside `theme.rs`” 改为 “outside `crates/mm-ui-kit/src/theme.rs`”；§7 Rule 5 / Rule 9 描述同步。`docs/project-decisions.md` 决策 #4 的路径同步。

- [ ] **Step 6: Commit**

```bash
git add -A xtask AGENTS.md docs/project-decisions.md
git commit -m "build(xtask): scan mm-ui-kit and future plugin crates in UI rules"
```
