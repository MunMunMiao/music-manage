# 插件化 C：插件框架 + VS Code 式停靠分割 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 用“分割树 + 通用标签记录”替换 `DockTab` 与每区一列标签，建立 `mm-plugin-api` 与外壳注册表，所有入口（停靠区“＋”、空停靠区、右键菜单、⌘K、原生菜单、快捷键、标签右键菜单）从插件清单合成；外壳只向插件提供事件与查询，跟随播放、去重、单例都由插件自己实现；现有三个面板（AI Chat、转码、属性）先以 `mm-ui` 内部插件的形式接入。

**Architecture:** 先在 `mm-core` 增加纯数据的分割树与操作（C1），再建 `mm-plugin-api`（C2），然后一次性切换工作区数据模型（C3），接着引入注册表与入口合成（C4），再做分割 UI（C5）、宿主事件与查询（C6），最后把窄窗口抽屉从 AI 专用改为通用并记录决策（C7）。每个任务结束时应用可运行。面板搬进独立 crate 留给计划 D。

**Tech Stack:** Rust 2024，`gpui-kit` 0.11.0，`serde`/`serde_json`，`uuid`（仅 `mm-ui`），xtask。

**Spec:** `docs/superpowers/specs/2026-12-03-builtin-plugins-design.md`（§5、§6.0–§6.6、§6.10–§6.11、§7）。前置：计划 A、B 已完成。

## Global Constraints

- 破坏性修改，不留残留、不做兼容：不迁移旧工作区（旧 JSON 解析失败 → 默认工作区），不加版本号字段，删除被替换的类型、`MenuAction` 变体、i18n key、测试与文档段落；中间任务里的临时桥接必须在本计划内删除（C3 的插件 id `match` 在 C4 删除）。
- `mm-core` 不认识任何具体插件 id；`mm-core` 不新增依赖。
- 层级（Rule 1）：`mm-plugin-api` = 5（`mm-ui-kit` = 4，`mm-ui` = 7）。`mm-plugin-api` 允许依赖 `mm-ui-kit`、`mm-core`、`mm-i18n`、`mm-app`、`gpui-kit`、`serde`、`serde_json`、`tokio`。
- 拆分 = 移动标签；组里只剩一个标签时拆分项变灰；同轴 Split 不嵌套；没有空 Group；停靠区没有组就关闭。
- 分割条手写，拖动时 `WorkbenchState` 零通知、`AppRootView` 零重绘（决策 #5）。
- ⌘W / Ctrl+W：焦点在标签组内关闭活动标签；其他地方仍关闭窗口（`actions.rs:284-287` 的全局绑定不变）。
- 外壳不认识“跟随播放 / 指定曲目”：标签记录没有 subject，菜单与命令一律交给插件的 `run_command` 决定开新标签还是复用（spec §6.3）。
- 属性插件只从右键 / 命令打开，两个入口：“属性”（查看模式）、“编辑属性…”（编辑模式）。
- 插件没有开关。
- `mmcargo` = `nice -n 10 env CARGO_BUILD_JOBS=3 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0 cargo`；libtest `-- --test-threads=3`，nextest `-j 3`；同一时间一个编译任务；先看 `df -h .`。
- 每次提交前 `bash scripts/guardrails.sh`；任务 C5、C7 结束时跑 `bash scripts/guardrails.sh --lint`。提交信息结尾 `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`。

## Review Focus

1. 在“只剩一个标签”的组里把这个标签拖到自己组的边缘：什么都不发生，不产生空组 → C1 `place_into_own_edge_is_noop` + C5 拖放测试。
2. 把一个弹出窗口收回时原组已被关闭：标签回到该停靠区活动组；停靠区没有组时新建根组并打开停靠区 → C5 `dock_back_after_origin_group_closed_creates_group`。
3. 窄窗口（宽 ≤ 999）下右停靠区内有分割：抽屉里显示整棵树，Escape 关闭抽屉，分割条可拖 → C7 测试。
4. RTL（`ar`）下“向左拆分”在视觉上出现在左边，拖到组的视觉左边缘落在视觉左侧 → C5 `rtl_split_left_places_group_on_visual_left`。
5. 关闭带“未保存”状态的标签（属性编辑模式）仍弹出现有的关闭确认；退出应用时仍提示 → C4 `dirty_plugin_tab_still_guards_close_and_quit`。

---

### Task C1: `mm-core` 分割树与操作（纯数据）

**Files:**
- Create: `crates/mm-core/src/dock_tree.rs`、`crates/mm-core/src/dock_tree/tests.rs`
- Modify: `crates/mm-core/src/lib.rs`（`mod dock_tree;` + `pub use dock_tree::*;`）

**Interfaces:**
- Produces（serde 一律 `rename_all = "camelCase"`）：
  - `pub enum SplitAxis { Horizontal, Vertical }`（Horizontal = 子节点左右排列）
  - `pub enum DropEdge { Left, Right, Top, Bottom }`（逻辑方向，RTL 由 UI 镜像）
  - `#[serde(tag = "type")] pub enum DockNode { Split { id: String, axis: SplitAxis, children: Vec<DockNode>, weights: Vec<u32> }, Group { id: String, tab_ids: Vec<String>, active_tab_id: Option<String> } }`
  - `pub struct DockZone { pub open: bool, pub size: i64, pub root: Option<DockNode>, pub active_group_id: Option<String> }`
  - `pub struct DockZones { pub left: DockZone, pub right: DockZone, pub bottom: DockZone }`
  - `pub struct TabRecord { pub id: String, pub plugin: String, #[serde(default)] pub title: Option<String>, #[serde(default)] pub state: serde_json::Value }`
  - `pub struct TabLocation { pub zone: DockZoneId, pub group_id: String, pub index: usize }`
  - `pub enum Placement { ActiveGroup { new_group_id: String }, Into { group_id: String, index: Option<usize> }, Split { group_id: String, edge: DropEdge, new_group_id: String, new_split_id: String } }`
  - `#[derive(thiserror::Error)] pub enum DockTreeError { DuplicateNodeId(String), SplitTooFewChildren(String), WeightsMismatch(String), ZeroWeight(String), NestedSameAxis(String), EmptyGroup(String), DuplicateTab(String), InvalidActiveTab(String), InvalidActiveGroup(DockZoneId), UnknownGroup(String), UnknownSplit(String) }`
  - `impl DockZones`：
    - `pub fn zone(&self, zone: DockZoneId) -> &DockZone` / `pub fn zone_mut(&mut self, zone: DockZoneId) -> &mut DockZone`
    - `pub fn locate(&self, tab_id: &str) -> Option<TabLocation>`
    - `pub fn group_tabs(&self, group_id: &str) -> Option<&[String]>`
    - `pub fn place(&mut self, tab_id: String, zone: DockZoneId, placement: Placement) -> Result<TabLocation, DockTreeError>`（先从原位置移除再放入；放入后规范化；目标停靠区 `open = true`、`active_group_id` 指向落点组）
    - `pub fn remove(&mut self, tab_id: &str) -> Option<TabLocation>`（移除并规范化；停靠区没有组时 `open = false`、`root = None`）
    - `pub fn activate(&mut self, tab_id: &str) -> bool`
    - `pub fn reorder(&mut self, group_id: &str, from: usize, to: usize) -> bool`
    - `pub fn set_weights(&mut self, split_id: &str, weights: Vec<u32>) -> Result<(), DockTreeError>`
    - `pub fn tab_ids(&self) -> Vec<&str>`；`pub fn groups(&self, zone: DockZoneId) -> Vec<&DockNode>`（只返回 Group，深度优先、从左到上）
    - `pub fn validate(&self) -> Result<(), DockTreeError>`
  - 规范化规则：删空组 → 单子节点 Split 塌缩为子节点 → 与父同轴的 Split 拍平为兄弟（权重按父权重比例展开）→ 修正 `active_tab_id`（被删的是活动标签时取原下标 `min(len-1)`）与 `active_group_id`。`Placement::Split` 在目标组父节点轴向与边同轴时插为兄弟（新组权重 = 目标组权重的一半，目标组剩一半），否则用 `new_split_id` 包一层新 Split（权重 `[1, 1]`）。`Placement::Split` 作用于“标签所在组且该组只有这一个标签”时为无操作，返回原位置。

- [ ] **Step 1: 写失败测试**（`dock_tree/tests.rs`）

```rust
#[test] fn place_split_right_wraps_group_in_horizontal_split()    // root Group g1[a,b]；把 b Split{g1, Right, g2, s1} → root = Split{s1,H,[g1[a],g2[b]],[1,1]}
#[test] fn place_split_same_axis_inserts_sibling_and_halves_weight() // root Split{H,[g1,g2],[2,2]}，把 g2 的标签 c 拆到 g2 Right → children [g1,g2,g3]，weights [2,1,1]
#[test] fn place_into_own_edge_is_noop()                           // g1 只有 a，Split{g1,Left,..} → Ok(原位置)，树不变
#[test] fn removing_last_tab_collapses_and_closes_zone()          // Split{[g1[a],g2[b]]}，remove(b) → root = Group g1[a]；remove(a) → root None，open false
#[test] fn moving_across_zones_opens_target_and_sets_active_group() // right g1[a]，place(a, Bottom, ActiveGroup) → bottom.open, bottom.active_group_id 为新组；right 关闭
#[test] fn validate_rejects_each_broken_invariant()                // 逐一构造：重复 id、单子 Split、权重长度不等、权重 0、同轴嵌套、空组、重复标签、活动标签不在组、active_group_id 不存在 → 对应 DockTreeError
#[test] fn serde_roundtrip_uses_camel_case_tags()                  // DockNode 用 "type":"split"/"group"；TabRecord 字段为 camelCase，缺省 title/state 可省略
```

- [ ] **Step 2: 运行确认失败**

Run: `mmcargo test -p mm-core dock_tree -- --test-threads=3`
Expected: FAIL（模块不存在）

- [ ] **Step 3: 实现** `crates/mm-core/src/dock_tree.rs`（类型与方法见 Interfaces；节点 id 由调用方提供，`mm-core` 不生成 id）。

- [ ] **Step 4: 运行确认通过**

Run: `mmcargo test -p mm-core -- --test-threads=3`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add crates/mm-core
git commit -m "feat(core): add the dock split tree and plugin tab records"
```

---

### Task C2: `mm-plugin-api` crate

**Files:**
- Create: `crates/mm-plugin-api/Cargo.toml`、`crates/mm-plugin-api/src/lib.rs`、`src/manifest.rs`、`src/host.rs`、`src/state.rs`、`src/tests.rs`
- Modify: 根 `Cargo.toml`（members、default-members、`[workspace.dependencies]`）、`xtask/src/rules/dag.rs`（`("mm-plugin-api", 5)`、gpui 放行、自测）

**Interfaces:**
- Consumes: C1 的 `TabRecord`；计划 B 的 `mm_ui_kit::theme::MonoTheme`。
- Produces:
  - `pub trait Plugin: 'static { fn manifest(&self) -> &PluginManifest; fn create_view(&self, tab_id: SharedString, host: PluginHost, window: &mut Window, cx: &mut App) -> AnyView; fn run_command(&self, command_id: &str, invocation: Invocation, host: &PluginHost, cx: &mut App) {} fn settings_page(&self, page_id: &str, host: PluginHost, window: &mut Window, cx: &mut App) -> Option<AnyView> { None } fn settings_search_entries(&self, host: &PluginHost, cx: &App) -> Vec<SettingsSearchContribution> { Vec::new() } }`
  - `pub struct PluginManifest { pub id: &'static str, pub name_key: &'static str, pub icon: IconName, pub category: PluginCategory, pub new_tab_command: Option<&'static str>, pub default_zone: DockZoneId, pub min_size: Size<Pixels>, pub menu_items: Vec<MenuContribution>, pub commands: Vec<CommandContribution>, pub settings_pages: Vec<SettingsPageContribution> }`
  - `pub enum PluginCategory { Edit, View, Analyze, Ai, Tool }`
  - `pub struct MenuContribution { pub id: &'static str, pub group: MenuGroup, pub order: i32, pub label_key: fn(&MenuContext) -> &'static str, pub enabled: fn(&MenuContext) -> bool, pub action: MenuItemAction }`；`pub enum MenuGroup { View, Edit, Process }`；`pub enum MenuItemAction { Command(&'static str), Submenu(fn(&MenuContext, &PluginHost, &App) -> Vec<SubmenuItem>) }`；`pub struct SubmenuItem { pub id: SharedString, pub label: SharedString, pub command: &'static str, pub arg: Option<SharedString> }`；`pub struct MenuContext { pub track_ids: Vec<i64>, pub worklist_id: Option<i64>, pub row_has_cover: bool }`
  - `pub struct CommandContribution { pub id: &'static str, pub label_key: &'static str, pub keywords: &'static [&'static str], pub shortcuts: &'static [Shortcut], pub native_menu: Option<NativeMenuSlot>, pub needs_selection: bool }`；`pub struct Shortcut { pub mac: &'static str, pub other: &'static str }`；`pub enum NativeMenuSlot { Edit }`
  - `pub struct SettingsPageContribution { pub id: &'static str, pub label_key: &'static str, pub icon: IconName }`；`pub struct SettingsSearchContribution { pub page_id: &'static str, pub item_id: String, pub title: String, pub subtitle: Option<String>, pub keywords: Vec<String> }`
  - `pub struct Invocation { pub track_ids: Vec<i64>, pub worklist_id: Option<i64>, pub arg: Option<SharedString> }`
  - `pub struct NowPlaying { pub track_id: i64, pub title: String, pub artist: Option<String>, pub has_cover: bool, pub cover_hash: Option<String> }`
  - `pub enum HostEvent { PlayerChanged { now_playing: Option<NowPlaying> }, SelectionChanged, LibraryChanged { revision: u64 }, CoversChanged, TabClosed { tab_id: SharedString } }`（计划 D 按需追加变体）；`pub struct HostEventBus;`（`impl EventEmitter<HostEvent>`）
  - `pub struct NewTab { pub title: Option<String>, pub state: serde_json::Value, pub zone: Option<DockZoneId> }`（`zone` 为空时放进发起命令的组，没有则放插件 `default_zone` 的活动组）
  - `pub trait HostServices: 'static { fn app(&self, cx: &App) -> Arc<mm_app::AppService>; fn tokio(&self, cx: &App) -> tokio::runtime::Handle; fn locale(&self, cx: &App) -> Locale; fn theme(&self, cx: &App) -> MonoTheme; fn events(&self, cx: &App) -> Entity<HostEventBus>; fn tab(&self, tab_id: &str, cx: &App) -> Option<TabRecord>; fn set_tab_state(&self, tab_id: &str, state: serde_json::Value, cx: &mut App); fn set_tab_title(&self, tab_id: &str, title: Option<String>, cx: &mut App); fn set_tab_dirty(&self, tab_id: &str, dirty: bool, cx: &mut App); fn tabs_of(&self, plugin: &str, cx: &App) -> Vec<TabRecord>; fn open_tab(&self, plugin: &'static str, tab: NewTab, cx: &mut App) -> SharedString; fn focus_tab(&self, tab_id: &str, cx: &mut App); fn close_tab(&self, tab_id: &str, cx: &mut App); fn now_playing(&self, cx: &App) -> Option<NowPlaying>; fn run_plugin_command(&self, plugin: &'static str, command: &'static str, invocation: Invocation, cx: &mut App); fn push_toast(&self, message: String, tone: ToastTone, cx: &mut App); }`
  - `#[derive(Clone)] pub struct PluginHost { services: Rc<dyn HostServices>, tab_id: Option<SharedString> }`（手写 `Debug`）；`impl PluginHost { pub fn new(services: Rc<dyn HostServices>, tab_id: Option<SharedString>) -> Self; pub fn services(&self) -> &dyn HostServices; pub fn tab_id(&self) -> Option<&SharedString>; pub fn state<T: DeserializeOwned + Default>(&self, cx: &App) -> T; pub fn set_state<T: Serialize>(&self, value: &T, cx: &mut App); pub fn find_tab<T: DeserializeOwned + Default>(&self, plugin: &str, cx: &App, matches: impl Fn(&T) -> bool) -> Option<SharedString>; pub fn t(&self, key: &str, cx: &App) -> String }`（`find_tab` 解码本插件各标签的状态，返回第一个满足条件的标签 id——插件实现“已存在就聚焦”的公共辅助）
  - `state.rs`：`pub fn decode_state<T: DeserializeOwned + Default>(value: &serde_json::Value) -> T`（失败时 `tracing::warn!` 并返回默认值）；`pub fn encode_state<T: Serialize>(value: &T) -> serde_json::Value`；`pub fn track_set_key(ids: &[i64]) -> Vec<i64>`（排序去重，供插件按文件集合去重）

- [ ] **Step 1: 写失败测试**（`src/tests.rs`，纯逻辑，不开窗口）

```rust
#[test] fn decode_state_falls_back_to_default_on_bad_json()      // decode_state::<Probe>(&json!({"x":"nope"})) == Probe::default()
#[test] fn encode_then_decode_roundtrips()
#[test] fn track_set_key_ignores_order_and_duplicates()          // track_set_key(&[3,1,3]) == track_set_key(&[1,3])
```

`xtask/src/rules/dag.rs` 自测：`plugin_api_sits_between_kit_and_mm_ui`（依赖 `mm-ui-kit` 合法；依赖 `mm-ui` 报错）。

- [ ] **Step 2: 运行确认失败**

Run: `mmcargo test -p mm-plugin-api -- --test-threads=3` 与 `mmcargo test -p xtask plugin_api -- --test-threads=3`
Expected: FAIL

- [ ] **Step 3: 实现**（`lib.rs` 带 `#![forbid(unsafe_code)]`，`pub use` 各模块；所有公开类型 `Debug`；含函数指针的类型手写 `Debug` 用 `finish_non_exhaustive()`）

- [ ] **Step 4: 运行确认通过**

Run: 同 Step 2
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add -A Cargo.toml Cargo.lock crates/mm-plugin-api xtask
git commit -m "feat(plugin-api): add the plugin trait, contribution manifest and host services"
```

---

### Task C3: 切换工作区数据模型（删除 `DockTab`）

**Files:**
- Modify: `crates/mm-core/src/workspace.rs`（`WorkspaceState { docks: DockZones, tabs: BTreeMap<String, TabRecord>, popouts, bottom_dock_popped_out_window_id, active_worklist_id, main_window_bounds }`；删除 `DockTab`、`DockZoneState`、`WorkspaceDocks`、`validate_tab`；`validate()` 改为：停靠区尺寸 140..=900、窗口尺寸、`active_worklist_id > 0`、tab key == `record.id`、`plugin` 非空、`docks.validate()`、每个标签恰在一个组或一个弹出窗口、弹出窗口规则不变（插件状态里的曲目 id 由插件自己校验）；`Default`：三个停靠区开合与尺寸同今天，`root` 全为 `None`；`WorkspaceError` 删去不再出现的变体，加 `Tree(DockTreeError)`、`EmptyPlugin(String)`；测试改写）
- Modify: `crates/mm-core/src/ids.rs`（删 `TrackPropSubTab`、`MultiPropSubTab`）、`crates/mm-core/src/settings.rs`（删 `LayoutSettings`、`AppSettings.layout`、`SettingsPatch.layout`）、`crates/mm-core/src/ids.rs` 的 `SettingsKey::Layout`、`crates/mm-core/src/lib.rs`（`defaults_match_typescript` 及 :119-124、:216-246 的断言改为新结构）
- Modify: `crates/mm-db/src/settings.rs`（删 layout 的读写与 `layout_error`；`workspace_ok` 不变）、`crates/mm-db/src/tests.rs`（:1928、:1958-1962、:2012-2016）
- Modify: `crates/mm-app/src/validate.rs`（`validate_workspace_schema` 改为只校验原始 JSON 里新结构的尺寸、窗口尺寸与正数 id，然后调用 `WorkspaceState::validate`；删除重复的 `validate_workspace`；删 :935-936 的 layout 边界）、`crates/mm-app/src/shell.rs:1192-1221`（`apply_dock_back_to_workspace(workspace: &WorkspaceState, window_id: &str, new_group_id: &str) -> WorkspaceState`，标签用 `Placement::ActiveGroup` 回到 `origin_dock`，无活动组时用 `new_group_id` 新建根组）、`crates/mm-app/src/dispatch.rs`（:516-562 跟随新结构）、`crates/mm-app/src/tests/shell.rs:402-410`
- Modify: `crates/mm-ui/src/state/docks.rs`、`crates/mm-ui/src/state.rs:283-349`、`crates/mm-ui/src/state/popouts.rs`（`PoppedTabPosition { zone: DockZoneId, group_id: String, index: usize }`）、`crates/mm-ui/src/state/preferences.rs:188-191,215-247`（删 layout 镜像）、`crates/mm-ui/src/state/settings_writes.rs:432,453`、`crates/mm-ui/src/settings/mod.rs:584`、`crates/mm-ui/src/state/dock_layout.rs`（`from_state` / `sync_from_state` 读新结构）
- Modify: 面板读写自己的状态：`crates/mm-ui/src/ai/{mod.rs,loading.rs}`、`crates/mm-ui/src/dock_tools/transcode.rs`、`crates/mm-ui/src/dock_tools/track_properties*`、`crates/mm-ui/src/dock_tools/multi_properties*`
- Modify: `crates/mm-ui/src/dock/dock_tab_body.rs`（临时：`match record.plugin.as_str() { "chat" => …, "transcode" => …, "properties" => …(按状态里的曲目数选单曲 / 批量面板) }`，C4 删除）、`crates/mm-ui/src/dock/dock_panel.rs`、`crates/mm-ui/src/layout/command_center.rs`、`crates/mm-ui/src/library/context_menu.rs`、`crates/mm-ui/examples/playground.rs`、`crates/mm-ui/tests/rendering.rs` 及所有测试中的 `DockTab` 引用
- Test: `crates/mm-core/src/workspace.rs` tests、`crates/mm-db/src/tests.rs`、`crates/mm-ui/src/tests.rs`

**Interfaces:**
- Consumes: C1。
- Produces:
  - 面板状态结构（`#[serde(rename_all = "camelCase", default)]`，`Default`），各放在面板模块里，计划 D 随面板搬走：`ChatTabState { conversation_id: Option<i64>, draft: String, provider_id: Option<i64>, model: Option<String>, reasoning_effort: Option<ReasoningEffort>, attached_skills: Vec<String> }`（`crates/mm-ui/src/ai/tab_state.rs`）；`TranscodeTabState { preset_id: TranscodePresetId, dest_dir: String, target_track_ids: Vec<i64>, worklist_id: Option<i64> }`（`dock_tools/transcode/tab_state.rs`）；`PropertiesTabState { track_ids: Vec<i64>, worklist_id: Option<i64>, mode: PropertiesMode, single_sub_tab: SingleSubTab, batch_sub_tab: BatchSubTab, draft: Option<BTreeMap<String, String>> }`，`PropertiesMode { View, Edit }`（C3 期间恒为 `Edit`，查看模式在计划 D3 实现）、`SingleSubTab { Common, AllTags, File }`、`BatchSubTab { Common, Cover, Rules }`（`dock_tools/properties_state.rs`）。标题存 `TabRecord.title`；“未保存”不再持久化，存在运行时 `WorkbenchState.dirty_tabs: HashSet<String>`（`tab_dirty` 改读它；单曲面板挂载时若 `draft.is_some()` 则置脏）。
  - 插件 id 常量（C4 起由各插件清单持有）：`"chat"`、`"transcode"`、`"properties"`。
  - `WorkbenchState`：`pub fn open_plugin_tab(&mut self, plugin: &str, zone: DockZoneId, title: Option<String>, state: serde_json::Value, cx) -> String`（新建 `TabRecord`，`Placement::ActiveGroup`，组 id 用 `Uuid::new_v4()`）；`activate_dock_tab(tab_id)`、`close_dock_tab(tab_id)`、`move_tab(tab_id, zone, placement)`、`update_tab_state(tab_id, value)`、`active_tab_in_group(group_id) -> Option<&TabRecord>` 替代旧的按停靠区 API；`active_tab(zone)` 改为“该停靠区活动组的活动标签”。
  - `sanitize_workspace`：丢弃 `plugin` 不在 `["chat","transcode","properties"]`（C4 起改为“注册表里没有”）的标签并修树；若右停靠区 `open` 且没有组，插入一个新组，放一个新的 `"chat"` 标签（默认工作区）。

- [ ] **Step 1: 写失败测试**

`crates/mm-core/src/workspace.rs` tests：

```rust
#[test] fn default_workspace_has_open_empty_right_zone()          // Default: right.open && right.root.is_none(); left/bottom 关闭；尺寸 300/360/240
#[test] fn validate_rejects_empty_plugin_id()                     // plugin == "" → EmptyPlugin
#[test] fn validate_rejects_tab_in_group_and_popout()             // 同一标签既在组里又在弹出窗口 → 错误
#[test] fn legacy_v1_json_does_not_parse()                        // 含 "tabIds" 的旧 JSON → serde 失败（不做兼容）
```

`crates/mm-db/src/tests.rs`：`stored_legacy_workspace_loads_as_default`（旧格式 JSON 经 `set_raw_json` 写入后 `get().workspace == WorkspaceState::default()`；该测试替换计划 A 的 dedupe 版本）。

`crates/mm-ui/src/tests.rs`：

```rust
#[gpui_kit::test] fn fresh_start_seeds_chat_in_right_zone(cx)       // 默认工作区启动 → 右停靠区一个组，内有一个 plugin == "chat" 的标签，元素 "chat-tab-pane" 可见
#[gpui_kit::test] fn properties_tab_persists_sub_tab_and_draft(cx)   // 打开单曲编辑、切到 AllTags、改一个字段 → workspace.tabs[id].state 含 "singleSubTab":"allTags" 与 draft；dirty_tabs 含该 id
```

- [ ] **Step 2: 运行确认失败**

Run: `mmcargo test -p mm-core workspace -- --test-threads=3`
Expected: FAIL

- [ ] **Step 3: 实现 `mm-core` / `mm-db` / `mm-app` 部分**，删除 `LayoutSettings` 全链路。
Run: `mmcargo test -p mm-core -p mm-db -p mm-app -- --test-threads=3`
Expected: PASS

- [ ] **Step 4: 实现 `mm-ui` 部分**（状态 API、面板状态结构、临时挂载 `match`、所有 `DockTab` 调用处与测试）
Run: `grep -rn "DockTab\b\|DockTab::\|DockZoneState\|WorkspaceDocks\|TrackPropSubTab\|MultiPropSubTab\|LayoutSettings\|ai_open\|ai_width\|properties_open\|properties_height" crates --include='*.rs'`
Expected: 无输出。

- [ ] **Step 5: 运行测试**

Run: `mmcargo nextest run --workspace -j 3 -E 'not binary(=rendering)'`
Expected: PASS
Run: `mmcargo test -p mm-ui --features test-support --test rendering -- --test-threads=3`
Expected: PASS

- [ ] **Step 6: Commit**

```bash
git add -A crates
git commit -m "refactor!: store dock tabs as plugin tab records in per-zone split trees"
```

---

### Task C4: 注册表、宿主实现与入口合成

**Files:**
- Create: `crates/mm-ui/src/plugins/mod.rs`（`PluginRegistry` 全局、`builtin_plugins()`）、`crates/mm-ui/src/plugins/host.rs`（`WorkbenchHost`）、`crates/mm-ui/src/plugins/chat.rs`、`crates/mm-ui/src/plugins/transcode.rs`、`crates/mm-ui/src/plugins/properties.rs`（`mm-ui` 内部插件，计划 D 搬走）、`crates/mm-ui/src/plugins/tests.rs`
- Modify: `crates/mm-ui/src/dock/dock_tab_body.rs`（删临时 `match`，改为 `registry.get(&record.plugin)?.create_view(...)`）、`crates/mm-ui/src/dock/dock_panel.rs`（`add_menu`、`empty_dock`、`tab_icon`）、`crates/mm-ui/src/layout/command_center.rs`（删 `NewChat`、第二份 `tab_icon`，加 `EntryKind::PluginCommand { plugin: &'static str, command: &'static str }`）、`crates/mm-ui/src/library/context_menu.rs`（删 `ctx-properties`、`ctx-transcode`，插入插件分组；`ctx-preview-cover` 移进“查看”组，D1 删除）、`crates/mm-ui/src/library/keyboard.rs:99`（⌘I 改为对当前选择运行 `properties` 的 `view` 命令）、`crates/mm-ui/src/state/docks.rs`（删 `DockTool`、`open_new_tab`、`open_track_properties_tab`、`open_multi_properties_tab`、`open_or_focus_tool_tab`、`open_or_focus_transcode_with_tracks`、`find_*`、`make_tool_tab`、`tab_kind_label`；`localized_tab_title` 改为 `record.title` 或清单 `name_key`）、`crates/mm-ui/src/state/menu_commands.rs`、`crates/mm-ui/src/actions.rs`（删 `DialogBatchEdit`、`DialogTranscode`、`ViewToggleAi`、`ViewToggleProperties` 及 cmd/ctrl-e、cmd/ctrl-t 绑定；加数据动作；按清单绑定快捷键）、`crates/mm-ui/src/menu.rs`（插件命令进“编辑”菜单，“视图”加“插件 ▸”）、`crates/mm-core/src/menu_action.rs`（删四个变体，`ALL` 长度 79 → 75）、`crates/mm-i18n/src/menu_template.rs`、`crates/mm-i18n/src/menu_copy.rs`（删对应字段，加 `plugins` 字段 10 种语言）、`crates/mm-app/src/tests/shell.rs:281`（删发送 `ViewToggleAi` 的测试段）、`crates/mm-ui/src/lib.rs`（`mod plugins;`）、`crates/mm-ui/Cargo.toml`（依赖 `mm-plugin-api`）
- Modify: `messages/parts/library.*.json`（加 `library.contextMenu.group.view`、`.edit`、`.process`，10 种语言）、`catalog_snapshot.rs`。`library.contextMenu.properties` / `batchEdit` / `addToTranscode`、`shell.dock.newChat` 继续由内部插件使用，计划 D 随插件搬走。`ctx-preview-cover` 暂时保留为主程序菜单项（放在“查看”组），计划 D1 由封面查看器的“查看封面”取代并删除。

**Interfaces:**
- Consumes: C2 的全部 API；C3 的 `WorkbenchState` 标签 API 与面板状态结构。
- Produces:
  - `pub(crate) struct PluginRegistry { plugins: Vec<Rc<dyn Plugin>> }`（`impl Global`）；`pub(crate) fn builtin_plugins() -> Vec<Rc<dyn Plugin>>`（顺序：chat、transcode、properties）；`impl PluginRegistry { pub(crate) fn install(cx: &mut App, plugins: Vec<Rc<dyn Plugin>>); pub(crate) fn global(cx: &App) -> &Self; pub(crate) fn get(&self, id: &str) -> Option<&Rc<dyn Plugin>>; pub(crate) fn new_tab_entries(&self) -> Vec<(&'static str, &'static str)>（插件 id + `new_tab_command`，按 `category` 分组排序）; pub(crate) fn menu_items(&self, ctx: &MenuContext) -> Vec<(&'static str, &MenuContribution)>（按 group、order 排序）; pub(crate) fn commands(&self) -> Vec<(&'static str, &CommandContribution)> }`。测试可在启动时 `install` 额外的探针插件。
  - `pub(crate) struct WorkbenchHost { state: WeakEntity<WorkbenchState>, events: Entity<HostEventBus> }`（`impl HostServices`）；`WorkbenchState::plugin_host(&self, tab_id: Option<SharedString>) -> PluginHost`。
  - 数据动作（`actions.rs`）：`#[derive(Clone, PartialEq, Eq, Deserialize, gpui_kit::Action)] #[action(namespace = mm_ui, no_json)] pub struct RunPluginCommand { pub plugin: String, pub command: String }`、`pub struct OpenPlugin { pub plugin: String }`（形状参照 `gpui-base-0.11.0/src/actions.rs:6-11`）。
  - `WorkbenchState::run_plugin_command(&mut self, plugin: &str, command: &str, invocation: Invocation, origin_group: Option<String>, cx)`：总是调用 `Plugin::run_command`（`origin_group` 让 `open_tab` 默认落在发起命令的组）；“＋”、空停靠区与 `OpenPlugin` 动作运行清单的 `new_tab_command`。外壳没有任何去重或单例逻辑。
  - 内部插件清单：
    - `chat`：`Ai`，`new_tab_command: Some("new-chat")`，右；命令 `new-chat`（`shell.dock.newChat`，每次新开一个对话标签）；无菜单项。
    - `transcode`：`Tool`，`new_tab_command: Some("open")`，右；`open` 与 `add` 都先用 `find_tab` 找已有转码标签，找到就聚焦 / 合并，否则新开（全局一个由插件保证）；菜单 `add`（`Process`，order 10，`library.contextMenu.addToTranscode`，`track_ids` 非空可用，`Command("add")`，合并进已有转码标签，运行中不改目标）；命令 `open`（标签沿用今天命令中心 `DialogTranscode` 行的 key，`command_center.rs:697-703`；快捷键 mac `cmd-t` / other `ctrl-t`，`native_menu: Some(Edit)`）。
    - `properties`：`Edit`，`new_tab_command: None`，底；菜单 `edit`（`Edit`，order 10，单选 `library.contextMenu.properties` / 多选 `library.contextMenu.batchEdit`，始终可用，`Command("edit")`）；命令 `edit`（标签沿用今天 `DialogBatchEdit` 行的 key，`command_center.rs:718-724`；`needs_selection: true`，快捷键 `cmd-e` / `ctrl-e`，`native_menu: Some(Edit)`）与 `view`（C4 期间行为同 `edit`，供 ⌘I 使用；查看模式与“属性”菜单项在计划 D3 加入）。`run_command`：用 `track_set_key` + `find_tab` 找已有标签（1 首按该文件、多首按集合），找到就聚焦，否则 `open_tab`。
  - 右键菜单元素 id：分组标题 `ctx-group-{view|edit|process}`，插件项 `ctx-{plugin}-{item}`，子菜单项 `ctx-{plugin}-{item}-{sub_id}`。

- [ ] **Step 1: 写失败测试**（`crates/mm-ui/src/plugins/tests.rs`，探针插件 `probe`：一个 `View` 组菜单项 `look`、一个 `Edit` 组单选项 `fix`、一个命令 `ping`，记录调用）

```rust
#[gpui_kit::test] fn row_menu_groups_plugin_items_by_group_and_order(cx)   // 右键：ctx-group-view 在 ctx-group-edit 之前；ctx-probe-look 在 view 组；ctx-properties-edit 在 edit 组；ctx-transcode-add 在 process 组；空组无标题
#[gpui_kit::test] fn single_only_item_is_disabled_for_multi_selection(cx) // 选 2 首右键：ctx-probe-fix disabled == Some(true)
#[gpui_kit::test] fn add_menu_lists_only_plugins_with_new_tab_command(cx) // dock-right-add 菜单含 chat、transcode，不含 properties
#[gpui_kit::test] fn command_center_runs_plugin_command(cx)              // ⌘K 搜 "ping" → 回车 → 探针记录 ("ping", Invocation)
#[gpui_kit::test] fn transcode_add_merges_into_singleton_tab(cx)         // 两次 ctx-transcode-add（不同曲目）→ 只有一个 transcode 标签，target_track_ids 为并集
#[gpui_kit::test] fn properties_opens_one_tab_per_file_and_one_per_set(cx) // 对同一首两次 edit → 1 个标签；对 {a,b} 与 {b,a} 两次 → 1 个批量标签；单曲与批量可并存
#[gpui_kit::test] fn dirty_plugin_tab_still_guards_close_and_quit(cx)    // 单曲编辑改字段 → 点关闭出现确认框；退出请求出现确认
#[gpui_kit::test] fn removed_menu_actions_are_gone(cx)                    // MenuAction::ALL.len() == 75；原生“编辑”菜单含 “转码队列” 与 “批量编辑”，来自插件命令
```

- [ ] **Step 2: 运行确认失败**

Run: `mmcargo test -p mm-ui --lib plugins:: -- --test-threads=3`
Expected: FAIL（`plugins` 模块不存在）

- [ ] **Step 3: 实现**（见 Files 与 Interfaces；`AppRootView` 启动时 `PluginRegistry::install(cx, builtin_plugins())`；`sanitize_workspace` 的插件过滤改用注册表）

- [ ] **Step 4: 残留检查**

Run: `grep -rn "DockTool\|NewChat\|DialogBatchEdit\|DialogTranscode\|ViewToggleAi\|ViewToggleProperties\|open_track_properties_tab\|open_multi_properties_tab\|open_or_focus_transcode_with_tracks\|tab_kind_label\|\"chat\" =>\|\"properties\" =>" crates --include='*.rs'`
Expected: 无输出。

- [ ] **Step 5: 运行测试**

Run: `mmcargo nextest run --workspace -j 3 -E 'not binary(=rendering)'`
Expected: PASS
Run: `mmcargo test -p mm-ui --features test-support --test rendering -- --test-threads=3`
Expected: PASS

- [ ] **Step 6: Commit**

```bash
git add -A crates messages
git commit -m "feat(ui): register dock tools as plugins and compose menus, palette and shortcuts from manifests"
```

---

### Task C5: 分割 UI

**Files:**
- Create: `crates/mm-ui/src/dock/zone_view.rs`（`DockZoneView`：按树布局一个停靠区、放分割条）、`crates/mm-ui/src/dock/group_view.rs`（`DockGroupView`：标签条、“＋”/溢出/弹出按钮、主体、拖放目标、标签右键菜单、key context `DockGroup`）、`crates/mm-ui/src/dock/split_handle.rs`（`SplitResizeHandle`）、`crates/mm-ui/src/dock/drop_zone.rs`（纯函数）
- Delete/Split: `crates/mm-ui/src/dock/dock_panel.rs`（内容分到 `zone_view.rs` 与 `group_view.rs`；每个文件 ≤ 1200 非测试行）
- Modify: `crates/mm-ui/src/dock/mod.rs`（`DockTabDragPayload { tab_id: String, from_group_id: String }`）、`crates/mm-ui/src/dock/dock_tab_body.rs`（按 `group_id` 或弹出窗口的 `tab_id` 挂载）、`crates/mm-ui/src/dock/popout_window_view.rs`、`crates/mm-ui/src/app.rs`（三个停靠区改为 `DockZoneView`）、`crates/mm-ui/src/state/dock_layout.rs`（加 `SplitDrag { split_id: String, handle_index: usize, start_cursor: f32, start_sizes: Vec<f32> }` 与实时权重预览）、`crates/mm-ui/src/state/docks.rs`（`focused_group_id`、`close_tabs_to_right(group_id, tab_id)`、`split_tab(tab_id, edge)`）、`crates/mm-ui/src/state/menu_commands.rs`（`move-*`、`close-other-tabs` 作用于组）、`crates/mm-ui/src/actions.rs`（`CloseActiveTab` 动作；`KeyBinding::new("cmd-w", CloseActiveTab, Some("DockGroup"))` 与 `ctrl-w`）、`messages/parts/shell.*.json`（`shell.dock.splitRight/Down/Left/Up`、`shell.dock.closeRight`、`shell.dock.moveTo`）
- Test: `crates/mm-ui/src/dock/tests.rs`（新建）、`crates/mm-ui/src/tests.rs`

**Interfaces:**
- Consumes: C1 的 `DockZones::place/remove/reorder/set_weights`；C4 的注册表与 `open_plugin`。
- Produces:
  - `pub(crate) enum DropZone { Center, Edge(DropEdge), Strip { index: usize } }`；`pub(crate) fn drop_zone(bounds: Bounds<Pixels>, point: Point<Pixels>, rtl: bool) -> DropZone`（边缘带宽 = 组宽 / 高的 25%，夹在 `metrics::SPACE_32` 与 `metrics::SPACE_32 * 4` 之间；RTL 下 Left/Right 互换；标签条区域由调用方先判断，不在此函数内）
  - `pub(crate) fn split_handle_sizes(start: &[f32], handle_index: usize, delta: f32, mins: &[f32]) -> Vec<f32>`（纯函数：只在相邻两格之间转移尺寸，各自不低于最小值）
  - 元素 id：组 `dock-group-{group_id}`，组标签条 `dock-group-{group_id}-tabs`，组“＋” `dock-group-{group_id}-add`，分割条 `dock-split-{split_id}-{index}`，拖放预览 `dock-group-{group_id}-drop-preview`；标签右键菜单新增 `dock-menu-split-right|down|left|up`、`dock-menu-close-right`、`dock-menu-move-to`（子菜单，项沿用 `dock-menu-move-left|right|bottom`）。
  - 左停靠区最上方、靠窗口左上角的组保留红绿灯内边距（今天 `header(traffic: true)` 的行为）；侧停靠区顶行的组保留拖动窗口区域。

- [ ] **Step 1: 写失败测试**（`crates/mm-ui/src/dock/tests.rs`）

```rust
#[test] fn drop_zone_edges_and_center()                     // 400×300 组：(10,150) → Edge(Left)；(200,150) → Center；(390,150) → Edge(Right)；rtl 下 (10,150) → Edge(Right)
#[test] fn split_handle_sizes_respects_minimums()            // [200,200,200]，handle 0，delta +150，mins [100,100,100] → [300,100,200]
#[gpui_kit::test] fn tab_menu_split_right_creates_group_to_the_right(cx)
#[gpui_kit::test] fn split_items_disabled_when_group_has_one_tab(cx)
#[gpui_kit::test] fn dragging_tab_to_group_edge_splits_and_shows_preview(cx)
#[gpui_kit::test] fn place_into_own_edge_is_noop_in_ui(cx)
#[gpui_kit::test] fn closing_last_tab_collapses_group_then_closes_zone(cx)
#[gpui_kit::test] fn dock_back_after_origin_group_closed_creates_group(cx)
#[gpui_kit::test] fn rtl_split_left_places_group_on_visual_left(cx)     // locale ar
#[gpui_kit::test] fn cmd_w_closes_tab_only_inside_a_group(cx)          // 焦点在组内按 cmd-w → 标签关闭、窗口仍在；焦点在曲库 → 触发 CloseWindow（与 tests.rs:7014 相同断言）
#[gpui_kit::test] fn split_drag_60_steps_emits_zero_workbench_notifies_and_skips_root_renders(cx)
// 照抄 tests.rs:13284 的计数方法：state_notifies == 0，root 渲染增量 == 0，footer 渲染增量 == 0，dock_layout 通知 >= 60，松开后 weights 写回工作区
```

- [ ] **Step 2: 运行确认失败**

Run: `mmcargo test -p mm-ui --lib dock::tests -- --test-threads=3`
Expected: FAIL

- [ ] **Step 3: 实现**（见 Files 与 Interfaces）

- [ ] **Step 4: 运行测试与门禁**

Run: `mmcargo nextest run -p mm-ui -j 3 -E 'not binary(=rendering)'`
Expected: PASS（含原有 `dock_resize_drag_60_steps_emits_zero_workbench_notifies_and_skips_root_renders`）
Run: `mmcargo test -p mm-ui --features test-support --test rendering -- --test-threads=3`
Expected: PASS
Run: `bash scripts/guardrails.sh --lint`
Expected: 通过（含两个后端的 Clippy 与 1200 行上限）

- [ ] **Step 5: Commit**

```bash
git add -A crates messages
git commit -m "feat(ui): VS Code-style split tab groups inside each dock zone"
```

---

### Task C6: 宿主事件与查询（播放、选择、曲库、封面）

**Files:**
- Modify: `crates/mm-ui/src/plugins/host.rs`（`now_playing`；`WorkbenchHost::emit`；播放曲目或状态变化发 `PlayerChanged`，选择 / 曲库 / 封面变化发对应事件，标签关闭发 `TabClosed`）
- Modify: `crates/mm-ui/src/state/player.rs`、`crates/mm-ui/src/state/selection_slice.rs`、`crates/mm-ui/src/state/track_reload.rs`、`crates/mm-ui/src/state/cover_images.rs`、`crates/mm-ui/src/state/docks.rs`（各事件的发出点）
- Test: `crates/mm-ui/src/plugins/tests.rs`

**Interfaces:**
- Consumes: C2 `HostEvent`、`NowPlaying`、`HostServices::{tabs_of,open_tab,focus_tab}`；C4 注册表与探针插件。
- Produces: `WorkbenchHost::emit(&self, event: HostEvent, cx: &mut App)`。`PlayerChanged` 在暂停时仍带当前曲目；停止且无曲目时 `now_playing` 为 `None`。外壳不渲染“正在播放 / 指定曲目”主题栏，不给标签加 ♪——标题由插件 `set_tab_title` 决定。

- [ ] **Step 1: 写失败测试**（探针插件自己实现“＋ 跟随、右键指定”：`new_tab_command` 用 `find_tab` 找 `follow: true` 的标签，有就聚焦，没有就 `open_tab`；菜单 `look` 打开 `track_ids` 标签；视图订阅 `PlayerChanged`，只有 `follow: true` 的标签据此更新显示的曲目，并把标题设为 “♪ probe”）

```rust
#[gpui_kit::test] fn player_changed_reaches_plugin_views(cx)                // 播放 A → “＋ probe” → 显示 A；播放 B → 收到 PlayerChanged，显示 B
#[gpui_kit::test] fn plugin_decides_single_follow_tab(cx)                   // 两次“＋ probe” → tabs_of("probe") 只有一个 follow 标签（规则在探针里，外壳无去重）
#[gpui_kit::test] fn explicit_tab_ignores_player_changed(cx)                // 右键 look 打开的标签切歌后显示不变
#[gpui_kit::test] fn now_playing_is_none_after_stop_and_kept_while_paused(cx)
#[gpui_kit::test] fn tab_closed_event_fires_once(cx)
```

- [ ] **Step 2: 运行确认失败**

Run: `mmcargo test -p mm-ui --lib plugins::tests -- --test-threads=3`
Expected: 新增 5 个 FAIL

- [ ] **Step 3: 实现**

- [ ] **Step 4: 运行确认通过**

Run: `mmcargo nextest run -p mm-ui -j 3 -E 'not binary(=rendering)'`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add -A crates
git commit -m "feat(ui): player, selection, library and cover events for plugins"
```

---

### Task C7: 窄窗口抽屉通用化 + 决策记录

**Files:**
- Modify: `crates/mm-ui/src/state/docks.rs:10-20`（删 `right_chat_open`；`ai_overlay_open` 改名 `right_drawer_open()` = 视口宽 ≤ `AI_OVERLAY_MAX_WIDTH` 且右停靠区打开）、`crates/mm-ui/src/state/dock_layout.rs`（删 `right_chat_open` 字段与参数，`ai_overlay_open` → `right_drawer_open`）、`crates/mm-ui/src/state.rs:325-341`、`crates/mm-ui/src/app.rs:28-56,369,488-495,512-513,589-640,724`（`AiOverlayView` → `RightDrawerView`，元素 id `ai-overlay` → `right-drawer`，key context `AiOverlay` → `RightDrawer`；删 `right_chat_pane`，测试改用 `AppRootView::mounted_view_for_test(tab_id: &str) -> Option<AnyView>` 后向下转型）、`crates/mm-ui/src/state/{menu_commands.rs:63,modal_stack.rs:69,player.rs:287}`、`crates/mm-ui/src/layout/top_titlebar.rs:80`、`crates/mm-core/src/layout.rs`（`AI_OVERLAY_MAX_WIDTH` 改名 `RIGHT_DRAWER_MAX_WIDTH`）、`crates/mm-ui/tests/rendering.rs`（:1105、:1250、:1465、:1577、:1779、:2085、:2300）、`crates/mm-ui/examples/playground.rs:1066`
- Modify: `docs/project-decisions.md`（新增决策 #33）、`AGENTS.md`（§1、§2：`mm-plugin-api` Tier 5、插件契约与注册表位置；§5 删除 `Modal` 之外关于 AI 覆盖层的描述若有）

**Interfaces:**
- Consumes: C5 的停靠区视图。
- Produces: `WorkbenchState::right_drawer_open(&self) -> bool`；`DockLayoutSlice::right_drawer_open(&self) -> bool`；`AppRootView::mounted_view_for_test`。

- [ ] **Step 1: 写失败测试**（`crates/mm-ui/src/tests.rs`）

```rust
#[gpui_kit::test] fn narrow_window_shows_right_zone_as_drawer_for_any_plugin(cx)
// 视口 900×700，右停靠区只有 transcode 标签且已分割成两组 → "right-drawer" 存在，两组都在抽屉里；Escape → 右停靠区关闭
#[gpui_kit::test] fn narrow_right_drawer_drag_60_steps_keeps_root_and_stage_renders_at_zero(cx)
// 由现有 narrow_ai_overlay_drag_60_steps_keeps_root_and_stage_renders_at_zero（:13466）改名改 id 而来
```

- [ ] **Step 2: 运行确认失败**

Run: `mmcargo test -p mm-ui --lib narrow_ -- --test-threads=3`
Expected: FAIL

- [ ] **Step 3: 实现**，并写决策 #33：

```markdown
## 33. Dock tools are compiled-in workspace plugin crates

- **Date recorded:** <提交当天>.
- **Decision:** Dock tools are plugins: each implements `mm_plugin_api::Plugin`, registers a contribution
  manifest (panel, row-menu items, commands, settings pages) and is listed in `builtin_plugins()`.
  Plugins are compiled in; there is no runtime, external or third-party plugin loading and no plugin
  on/off switch. Each dock zone is a split tree of tab groups.
- **Why:** New tools must not edit the shell. External loading was researched and rejected: a sandboxed
  WASM guest cannot draw GPUI, so it would need a second, declarative UI vocabulary (Zed, Zellij,
  Raycast); native dynamic libraries need `unsafe` outside `mm-taglib` (decision #8) and Rust has no
  stable ABI; MCP Apps render HTML in an iframe, which GPUI cannot host.
- **Revisit only if:** the product needs third-party plugins.
- **Evidence:** `docs/superpowers/specs/2026-12-03-builtin-plugins-design.md`.
```

- [ ] **Step 4: 残留检查与门禁**

Run: `grep -rn "right_chat_open\|ai_overlay_open\|AiOverlay\|ai-overlay\|right_chat_pane\|AI_OVERLAY_MAX_WIDTH" crates --include='*.rs'`
Expected: 无输出。
Run: `bash scripts/guardrails.sh --lint`
Expected: 通过

- [ ] **Step 5: Commit**

```bash
git add -A crates AGENTS.md docs/project-decisions.md
git commit -m "refactor(ui)!: make the narrow-window right drawer plugin-agnostic; record the plugin decision"
```
