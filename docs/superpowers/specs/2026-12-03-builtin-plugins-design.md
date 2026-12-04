# 内置插件化：Workspace 插件 crate + VS Code 式停靠分割（项目 1/4）

> 日期：2026-12-03
> 状态：待确认
> 范围：插件框架、停靠区分割、迁移现有 4 个工具、彻底删除“去重 / 整理”
> 后续项目（各自单独设计）：② 实时音频通道 + 峰值计 / 光谱 / 示波器，③ 声学频谱分析仪（Spek 式），④ 歌词查看器 / 编辑器

---

## 1. 为什么做

停靠区里的工具（AI 对话、转码、曲目属性、批量属性、去重/整理）今天是写死的：
`mm_core::DockTab` 是一个封闭 enum，`crates/mm-ui/src/dock/dock_tab_body.rs` 用一个 `match`
挂载面板，标题、图标、“+”菜单、⌘K、右键菜单、原生菜单各自又有一份 `match`
（盘点见附录 A）。每加一个工具都要改十几处外壳代码。

接下来要持续加一批新工具：封面查看器、歌词查看器、歌词编辑器、声学频谱分析仪、光谱、
峰值计、示波器……目标是**以后加一个新工具时，只写这个插件自己**，外壳几乎不动。

外部（第三方 / 运行时加载）插件已讨论并放弃，见 §4 与 §11 的决策记录。

## 2. 目标、非目标、反目标

**目标**

1. 每个工具是一个独立的 Cargo workspace crate（`crates/plugins/<id>/`，像 Node 的 workspace
   package），自带 `Cargo.toml`、`src/`、`messages/`、测试。
2. 插件通过一份“贡献清单”向外壳注册：面板、右键菜单项（0..N 个）、⌘K 命令、设置页。
   外壳从清单合成所有入口。
3. 左 / 右 / 底三个停靠区内部都能像 VS Code 编辑器那样上下左右分割；每个格子是一个标签组；
   标签可在任意格子、任意停靠区之间拖动；标签右键菜单也能拆分。
4. 是否跟随正在播放 / 当前选中，是**插件自己的行为**：外壳只提供事件与查询（hook），不替插件做跟随。
   用户在曲库里单选 / 多选后右键打开的标签，装着当时的曲目，由插件自己保存。
5. 迁移现有工具为插件：AI Chat、FFmpeg 转码、属性（合并曲目属性 + 批量属性，查看 / 编辑两种模式）、
   封面查看器（新增为停靠面板）。
6. 彻底删除“去重 / 整理”功能（各层）。
7. 破坏性修改，不留残留、不做兼容（§6.0）。

**非目标（本项目不做）**

- 外部插件、运行时加载、插件市场、插件开关（“插件没有开关这种说法”）。
- 实时音频通道和三个实时表（项目 ②），Spek 式频谱分析仪（项目 ③），歌词（项目 ④）。
  本项目只保证框架能容纳它们（§6.3 的播放事件、§6.2 的最小尺寸）。
- 重新设计 AI Chat / 转码 / 属性面板内部的界面，只搬家和接入新框架（例外：属性的查看模式与删除切换曲目控件，§6.7）。
- 中间曲库区域参与分割；一个弹出窗口里放多个标签。
- 右键菜单“询问 AI”（本项目不实现；i18n 里现有的未使用 key 按 §6.0 删除）。

**反目标（做到了也算失败）**

- 新增一个插件需要改外壳或 `mm-core` 超过两行：`crates/mm-ui/Cargo.toml` 一行依赖 +
  `builtin_plugins()` 一行注册（workspace members 用 glob 自动收录，DAG 规则按名字模式识别）。
- 插件能碰到 `WorkbenchState` 或外壳内部（必须由编译器挡住，而不是靠约定）。
- 拖动停靠区内的分割条时出现根视图重绘（决策 #5 的零重绘契约）。
- 为了兼容旧版本而留下的任何东西：迁移代码、旧类型、版本号、动作别名、转发函数、没人用的 i18n key 或函数。

## 3. 约束（来自仓库规则）

- AGENTS.md §2：GPUI 只能出现在 UI 层；引擎 crate 不得依赖 UI；`#![forbid(unsafe_code)]`；
  每个成员 `[lints] workspace = true`。本设计扩大 UI 层的定义（§6.1、§6.11）。
- 决策 #5：停靠分割条手写，拖动时只更新布局切片和受影响面板，零根视图重绘。
- 决策 #30：UI 只通过 `AppService` 的窄方法访问引擎；Rule 7 禁止引擎句柄。插件同样适用。
- Rule 3：UI 模块非测试行数 ≤ 1200。`dock_panel.rs` 已 1173 行，这次必须拆。
- Rule 5 / Rule 9：组件优先、设计 token。插件 crate 同样适用。
- Rule 4：10 种语言 key 与占位符一致。
- 磁盘：每个链接 GPUI 的二进制约 150 MB，`target/debug` 已 28 GB、磁盘剩约 29 GB。
  因此不为每个插件各建一个 GPUI 测试二进制（§6.10）。

## 4. 方案比较（Approaches）

| 方案 | 做法 | 取舍 |
| :--- | :--- | :--- |
| ① 注册表在 `mm-ui` 内部 | 插件是 `crates/mm-ui/src/plugins/<id>/` 模块，靠 xtask 规则禁止引用外壳内部 | 起步快；边界靠规则不靠编译器 |
| ② 保留带类型的 `DockTab` enum | 只把菜单 / 命令 / 设置做成注册表 | 存储有类型检查；但每个新插件仍要改 `mm-core` 和多处 `match`，违背目标 1 |
| **③ Workspace 插件 crate（已选）** | 每个插件一个 crate，共享 `mm-ui-kit` + `mm-plugin-api` | 编译器保证边界、依赖与测试按插件隔离；一次性代价是抽组件库、改规则、搬 AI Chat |
| 外部插件（WASM / 动态库 / MCP Apps） | 调研过 Zed、Zellij、Navidrome、Raycast、foobar2000 | 已放弃：GPUI 无法被沙箱代码直接绘制；动态库与“禁止 unsafe”和 Rust 无稳定 ABI 冲突 |
| 自动注册（`inventory` / `linkme`） | 链接期收集插件 | 不采用：显式列表只多一行，避免链接期技巧 |

用户选择 ③（“类似 node 开发的 workspace”）。

## 5. 用户已决定的事项

1. 只做项目内部的插件化，不做外部插件。
2. 插件清单：AI Chat、FFmpeg 转码、属性（查看 / 编辑）、封面查看器，以及后续的歌词查看器、
   歌词编辑器、声学频谱分析仪（参考 Spek）、光谱、峰值计、示波器等。
3. “去重 / 整理”完整去掉；“复制歌单”（`worklist:duplicate`）是另一个功能，保留。
4. 查看类插件可以跟随正在播放；需要看个别歌曲时，单选 / 多选后右键“查看 xxx”。（第 15 条：跟不跟随由插件自己决定。）
5. 右键菜单里的插件项**平铺，按组分组**；菜单项由插件注册，一个插件可以注册 0 个、1 个或 N 个。
6. 插件**没有开关**。
7. 停靠区内部像 VS Code 编辑器那样左右上下分割，每个格子永远有标签条；
   标签右键菜单同样提供分割选项。
8. 采用 workspace 方案（③）。
9. 去掉“锁定”概念（自动锁定和手动锁定都不要）。
10. 可以做破坏性修改，不要有残留和兼容。
11. 编辑类插件不跟随播放：生命周期独立，是针对某个文件的编辑窗口；可以开多个不同文件的，同一文件只有一个。
12. 多选编辑打开一个批量编辑标签，管这一组文件。
13. 删掉单文件编辑器里的“上一首 / 下一首 / 切换曲目”控件（与 foobar2000 的 Properties 一致）。
14. “属性”是一个插件、两种模式：**查看**与**编辑**。不随当前播放或当前选中打开，而是用户单选 / 多选后右键打开；
    右键菜单放两个入口：“属性”打开查看模式，“编辑属性…”打开编辑模式。
15. 是否跟随播放状态联动是**插件自己的行为**；外壳只提供相应的 hook、事件让插件感知。

## 6. 设计

### 6.0 破坏性修改原则（用户决定）

可以做破坏性修改，不要有残留和兼容：

- 被替换的东西直接删除，不留别名、包装、`#[deprecated]`、转发函数或“以防万一”的旧路径。
- 不迁移旧的持久化数据（§6.6），不加版本号字段。
- 被删功能或被插件取代的 i18n key、`MenuAction` 变体、RPC 方法、遥测项、测试、文档段落一并删除。
- 实施过程中发现的、因本次改动而失去调用者的代码同样删除（例如今天已无人使用的
  `library.contextMenu.askAgent`、`library.bulk.askAgent` 等 key）。
- 每一步完成时，用 `grep` 确认旧名字（`DockTab`、`DockTool`、`dock_tools`、`TrackProp`、`MultiProp`、
  `Dedupe`、`organize` 等）在代码、测试、文档里不再出现（历史规格与计划文档 `docs/superpowers/` 除外）。

### 6.1 crate 布局与依赖层级

```
crates/
  mm-ui-kit/           Tier 4  组件库：现 crates/mm-ui/src/components/、theme.rs（含 metrics）
  mm-plugin-api/       Tier 5  Plugin trait、贡献清单类型、PluginHost、HostEvent
  plugins/
    chat/              Tier 6  package mm-plugin-chat          id "chat"
    transcode/         Tier 6  package mm-plugin-transcode     id "transcode"
    properties/        Tier 6  package mm-plugin-properties    id "properties"
    cover-viewer/      Tier 6  package mm-plugin-cover-viewer  id "cover-viewer"
  mm-ui/               Tier 7  外壳：停靠区、分割树、贡献合成、注册表、music-manage 二进制
```

- 根 `Cargo.toml`：`members` 加 `"crates/mm-ui-kit"`、`"crates/mm-plugin-api"`、`"crates/plugins/*"`；
  `default-members` 同步；`[workspace.dependencies]` 登记新 crate。
- 允许的内部依赖：
  - `mm-ui-kit`：`mm-core`、`mm-i18n`、`gpui-kit`。**不得**依赖 `mm-app` 或外壳状态。
  - `mm-plugin-api`：`mm-ui-kit`、`mm-core`、`mm-i18n`、`mm-app`、`gpui-kit`。
  - 插件：`mm-plugin-api`、`mm-ui-kit`、`mm-core`、`mm-i18n`、`mm-app`、`gpui-kit`，以及自己需要的
    第三方库；与今天的 `mm-ui` 一样，可以依赖 Tier 0–2 的引擎 crate，**但只为使用它们的类型和纯函数**
    （例如 chat 用 `mm_ai::StoredMessage`、`mcp_url_problem`；properties 用 `mm_media::validate_find_pattern`；
    transcode 用 `mm_media::TranscodeTracksRequest`、`mm_audio::PlayerStatus`——`AppService` 窄方法的签名里本来就带着这些类型）。
    引擎句柄由 Rule 7 禁止，SQL 由决策 #28 禁止，引擎能力一律走 `AppService` 窄方法（决策 #30）。
    **不得**依赖 `mm-ui` 或其他插件。
  - `mm-ui`：以上全部 + Tier 0–3（规则同今天）。
- 同层不能互相依赖（DAG 规则本来就是严格向下），所以插件之间天然隔离。插件之间需要协作时，
  经由 `PluginHost` 打开另一个插件的标签（按插件 id），不直接调用。
- GPUI 后端特性：任何用到 `cfg(feature = "gpui-fast")` 等特性的新 crate 自己声明同名特性，
  由 `mm-ui` 转发（`gpui-fast`、`devtools`、`test-support`）。
- `mm-ui-kit` 里的组件不得读取外壳状态。现在读状态的组件改为接收回调，例如
  `CoverArt::preview(true)` 点击时调用 `open_image_viewer_at`，改成由调用方传入 `on_preview`。

### 6.2 插件契约（`mm-plugin-api`）

形状如下（示意，最终签名由实施者定）：

```rust
pub trait Plugin: Send + Sync + 'static {
    fn manifest(&self) -> &PluginManifest;
    /// 为一个标签页创建面板视图。
    fn create_view(&self, tab: PluginTab, host: PluginHost, window: &mut Window, cx: &mut App) -> AnyView;
    /// 菜单项或命令不是“打开标签页”时调用（如“加入转码队列”）。
    fn run_command(&self, command_id: &str, invocation: Invocation, host: &PluginHost, cx: &mut App) {}
    /// 插件注册的设置页。
    fn settings_page(&self, page_id: &str, host: PluginHost, window: &mut Window, cx: &mut App) -> Option<AnyView> { None }
}
```

`PluginManifest`（插件声明的全部静态信息）：

| 字段 | 含义 |
| :--- | :--- |
| `id` | 稳定字符串（kebab-case），写入工作区文档，永不改名 |
| `name_key`、`icon` | 显示名的 i18n key、图标（标签、“+”菜单、⌘K、设置分组共用） |
| `category` | “+”菜单分组：编辑 / 查看 / 分析 / AI / 工具 |
| `new_tab_command` | 可选：“＋”菜单与空停靠区运行的命令 id；没有的插件不出现在“＋”里（如属性，只能从右键打开） |
| `default_zone` | 首次打开时放哪个停靠区 |
| `min_size` | 面板最小宽高（用 `mm-core` 尺寸 token 或插件内命名常量），分割条据此限位 |
| `menu_items` | 曲库右键菜单贡献，0..N 个（下表） |
| `commands` | ⌘K / 原生菜单 / 快捷键命令，0..N 个 |
| `settings_pages` | 设置窗口页面，0..N 个，每个带搜索条目 |

菜单项贡献 `MenuContribution`：`id`、`group`（`View 查看 / Edit 编辑 / Process 处理`，由主程序固定）、
`order`、`label`（可按单选 / 多选给不同文案）、`shortcut`（只显示）、`enabled(&MenuContext) -> bool`、
`kind`：`Command(id)`（外壳带着当前生效曲目调用插件的 `run_command`）/ `Submenu(…)`。
外壳不替插件“打开指定曲目标签”：开不开新标签、复用哪个已有标签，都在插件的 `run_command` 里决定（§6.3）。
`MenuContext` 提供：生效的曲目 id（与今天 `effective` 规则一致：右键的行在选择里就用整个选择，否则只用这一行）、
右键那一行的摘要（如 `has_cover`）、当前歌单 id。

命令贡献 `CommandContribution`：`id`、`label_key`、`keywords`、`default_shortcut`、`native_menu`
（是否出现在原生菜单及放在哪个菜单）。

`PluginHost`（插件唯一能用的外壳能力；在 `mm-plugin-api` 里定义为 trait，由 `mm-ui` 实现）：

- 标签：列出本插件的所有标签（id + 状态）、新开标签（标题 + 初始状态，可指定停靠区）、聚焦 / 关闭标签、
  读 / 写自己的状态（带 serde 类型的辅助方法）、设置标题、设置“未保存”（接入退出确认）。
- 只读快照：选择（ids、摘要、revision）、当前歌单与歌单列表、正在播放（曲目、状态）、
  曲库 / 封面 revision、语言、主题、RTL、是否有模态框。
- 类型化事件订阅：`HostEvent::{PlayerChanged, SelectionChanged, LibraryChanged, CoversChanged,
  TabClosed, AiCatalogChanged, …}`。**插件不再 observe 整个 `WorkbenchState`**
  （今天 AI 面板这么做，见附录 A 表格）。
- 动作：打开另一个插件的命令（插件 id + 命令 id + 曲目）、打开某个设置页、定位曲目、toast、
  写入后刷新（`reload_after_write` / `reload_library`）、记录可撤销批次 id、
  开始 / 结束长任务（接入退出确认，替代 `begin/end_transcode_job`）、原生对话框是否可用、
  文本编辑中标记、`AppService` 句柄与 Tokio 句柄 / spawn。
- i18n：`t` / `t_args`。

具体方法清单由实施者按四个迁移插件的实际用法确定（附录 A 列出了今天每个面板用到的状态方法）。
原则：给出面板真正需要的最小集合，不开放“拿到整个状态”的口子。

### 6.3 播放 / 选择联动：插件自己的行为（用户决定）

外壳**不**知道“跟随播放”“指定曲目”这类概念，标签记录里也没有 subject 字段。外壳只做三件事：

1. **提供事件**：`PlayerChanged`（正在播放的曲目或状态变了，附 `NowPlaying`）、`SelectionChanged`、
   `LibraryChanged`、`CoversChanged`、`TabClosed` 等；插件视图自己订阅。
2. **提供查询**：`now_playing()`、当前选择、本插件的所有标签及其状态。
3. **把右键菜单 / 命令的上下文交给插件**：`run_command(command_id, Invocation { track_ids, worklist_id, arg })`。

插件用这些自己决定行为，例如：

- **封面查看器**：“＋”打开的标签在状态里记 `follow: true`，收到 `PlayerChanged` 就换图；右键“查看封面”打开的
  标签记 `track_ids`，不理会 `PlayerChanged`。“＋”再点一次时，它在自己的标签里找 `follow: true` 的那个并聚焦，
  所以跟随的标签只有一个——这是插件的规则，不是外壳的。
- **属性**：只从右键 / 命令打开，状态里记 `track_ids` 与模式，对播放和选择事件都不响应（§6.7）。
- **实时类插件**（项目 ②）：只订阅播放事件和音频数据，不注册右键菜单项。
- **AI Chat、转码**：不关心曲目跟随；转码只在“加入转码队列”时收到曲目。

去重、单例这些“开新标签还是复用已有标签”的规则同样由插件在 `run_command` 里实现（外壳提供“列出我的标签”“聚焦标签”）。
标签标题由插件设置，例如封面查看器跟随时把标题设为“♪ 封面”，指定曲目时设为曲名或“N 首曲目”。

### 6.4 停靠区分割树

**数据（`mm-core`）**

```rust
struct DockZone { open: bool, size: i64, root: Option<DockNode>, active_group_id: Option<String> }
enum DockNode {
    Split { id: String, axis: SplitAxis /* Horizontal | Vertical */, children: Vec<DockNode>, weights: Vec<u32> },
    Group { id: String, tab_ids: Vec<String>, active_tab_id: Option<String> },
}
```

- 不变量（`WorkspaceState::validate` 检查）：所有 node id 唯一；每个 Split 至少 2 个子节点，
  `weights` 与子节点等长且都 > 0；同轴的 Split 不直接嵌套（插入时拍平为兄弟）；
  没有空 Group；每个标签恰好在一个 Group 或一个弹出窗口里；active id 都存在。
- 纯数据的树操作（拆分、移动、关闭、塌缩、规范化）放在 `mm-core`，无 GPUI，单元测试覆盖。

**交互**

- 拖动标签：落在某格子标签条上 = 插入到该位置；落在格子主体中央 = 加入该组；
  落在主体上 / 下 / 左 / 右边缘带 = 在该方向拆出新格子，出现半透明蓝色预览（`theme` 颜色，不手写颜色）。
  跨停靠区同样适用。
- 标签右键菜单（VS Code 式）：关闭 ⌘W、关闭其他、关闭右侧、向右 / 向下 / 向左 / 向上拆分、
  移到停靠区 ▸（左 / 右 / 底，跳过当前）、弹出为独立窗口；然后是 host 按插件能力生成的项：
  “插件设置…”（插件有设置页时）。
- **拆分 = 移动**：把该标签移到新格子（VS Code 是复制一份；外壳不复制插件标签，复制意味着替插件决定实例规则）。
  组里只剩这一个标签时拆分项变灰。
- 组里最后一个标签关闭或移走 → 组删除 → 只剩一个子节点的 Split 塌缩；停靠区没有组 → 停靠区关闭（同今天）。
- “移到停靠区 ▸”和 `move-left/right/bottom` 命令：放进目标停靠区的活动组；目标为空则新建根组。
- 每个标签组标签条右端都有“＋”，按 `category` 分组列出声明了 `new_tab_command` 的插件；点击即在本组上下文里
  运行该命令（插件决定新开还是聚焦已有）。没有 `new_tab_command` 的插件（属性）不进“＋”，
  只从右键菜单、快捷键、⌘K 命令（使用当前选择，没有选择时不可用）打开。空停靠区的大按钮列表同样由注册表生成。
- 分割条：沿用 `PanelResizeHandle` 的手写方式（决策 #5），拖动只更新布局切片；比例写回 `weights`；
  按插件 `min_size` 限位；键盘方向键步进与现有一致；RTL 下左右镜像。
- 弹出窗口：`Tab` 型仍是一个窗口一个标签；`BottomDock` 型带走整棵底部树。
  `PoppedTabPosition` 改为记录 `zone + group_id + index`；收回时若原组已不存在，放进该停靠区活动组。
- “当前格子”概念：每个停靠区有活动组；全局有一个“焦点组”，标签右键菜单之外的“关闭其他”等命令作用于它。
- ⌘W / Ctrl+W：**键盘焦点在某个标签组内**时关闭该组的活动标签（在标签组的 key context 里绑定）；
  焦点在曲库等其他地方时仍是今天的关闭窗口（`actions.rs:284` 的全局绑定不变，`src/tests.rs:7014` 的断言保持成立）。
- 窄窗口：今天“右侧活动标签是 Chat 时以覆盖层显示”（`right_chat_open` / `ai_overlay_open`）
  改为“窄窗口下右侧停靠区整体以覆盖抽屉显示”，不再特判 Chat（我的决定，见 §7）。

**代码拆分**：`dock_panel.rs` 拆成“停靠区容器（树布局 + 分割条）”与“标签组视图（标签条 + 主体 +
右键菜单 + 拖放目标）”。`DockTabBody` 改为按 `(group_id 或 pinned tab)` 挂载，用注册表的
`create_view` 代替 `match`。`DockTabDragPayload` 增加来源 `group_id`。

### 6.5 外壳合成各个入口

| 入口 | 合成方式 |
| :--- | :--- |
| 曲库右键菜单 | 顺序：播放 / 暂停 → 分隔 → **查看** → **编辑** → **处理**（每组带小标题，空组隐藏，组内按 `order`）→ 分隔 → 现有剪贴板组 → 现有歌单组 → 撤销。主程序自己的项不变 |
| 标签右键菜单 | §6.4 |
| “＋”菜单、空停靠区 | 按 `category` 列出声明了 `new_tab_command` 的插件（§6.4） |
| ⌘K | 插件 `commands` 加入命令列表（与现有命令同组规则）；“全部标签”分组照旧列出打开的标签 |
| 快捷键 | 插件命令的 `default_shortcut` 由 host 绑定；库内 ⌘I 绑到属性的“属性”（查看）命令，全局 ⌘E 绑到“编辑属性…”命令 |
| 原生菜单栏 | 编辑菜单里原有的“批量编辑 ⌘E”“转码 ⌘T”改为来自插件命令（“编辑属性…”“转码队列”）；视图菜单新增“插件 ▸”子菜单，列出所有声明了 `new_tab_command` 的插件。删掉“整理 ⌘R”“查重” |
| 设置窗口 | 侧边栏：“应用偏好”（通用 / 播放 / 关于与诊断，主程序）在前；之后每个有设置页的插件一个分组（组名 = 插件名），如 AI Chat：供应商 / 技能 / MCP。设置搜索纳入插件页的搜索条目。标签右键“插件设置…”跳转到该插件的第一页 |

`MenuAction` 里 `DialogBatchEdit`、`DialogTranscode`、`DialogOrganize`、`DialogDuplicates`、
`ViewToggleAi`、`ViewToggleProperties` 删除（前两个由插件命令接替；后两个今天只是“切换右 / 底停靠区”的别名，
保留 `ViewToggle{Left,Right,Bottom}Dock`）。不留别名、不做映射：后端 / shell 钩子里发送这些动作的代码和测试
一并删除（已知：`mm-app/src/tests/shell.rs:281` 通过 shell 钩子发送 `ViewToggleAi`）。
原生菜单需要带参数的 GPUI 动作（如 `RunPluginCommand { id }`）来承载插件命令。

### 6.6 工作区持久化（破坏性，不迁移）

**新格式**

```rust
struct WorkspaceState {
    docks: DockZones,                              // 每个停靠区一棵树（§6.4）
    tabs: BTreeMap<String, TabRecord>,
    popouts: BTreeMap<String, PopoutWindowState>,
    bottom_dock_popped_out_window_id: Option<String>,
    active_worklist_id: Option<i64>,
    main_window_bounds: Option<WindowBounds>,
}
struct TabRecord {
    id: String, plugin: String,
    title: Option<String>, state: serde_json::Value,   // 曲目、跟随与否、模式等全在插件自己的 state 里
}
```

`mm-core` 不再认识任何具体插件（`DockTab`、`DockTool`、`DedupeMode`、`TrackPropSubTab`、
`MultiPropSubTab` 等删除；插件需要的子标签枚举在插件里重新定义）。

**不迁移旧数据**

- 不写旧格式到新格式的迁移，不留旧类型，不加版本号字段。数据库里旧的 `workspace` 设置解析失败时，
  按今天已有的行为回退到默认工作区（`decode_field` / `parse_workspace_setting` 的 `unwrap_or_default`），
  下次保存写入新格式。用户升级后看到的是默认停靠布局。
- 默认工作区：右侧一个组放 AI Chat；左、底关闭（与今天 `Default` 的开合与尺寸一致）。
- 插件状态也不做版本管理：`state` 反序列化失败时插件用默认状态，记一条 `tracing::warn!`。
- 出现未注册的插件 id：`mm-core` 只校验结构，不认识插件；`mm-ui` 的 `sanitize_workspace` 丢弃这些标签并修正树。
- `mm-app` 的 `validate_workspace_schema`（`windows.syncWorkspace` / `settings.set`）改为校验新结构，
  不再逐个匹配插件。
- `workspace_patch()` 今天把右 / 底停靠区镜像到 `layout.ai_open/ai_width/properties_open/properties_height`。
  这些字段以 AI / 属性命名，在插件化后失去意义：删除这些字段及镜像，读取它们的地方改读停靠区状态。

### 6.7 首批四个插件

“联动”“实例规则”两列是插件自己在 `run_command` 与视图里实现的行为，外壳不知道（§6.3）。

| 插件 | 联动（插件自己实现） | 实例规则（插件自己实现） | 默认停靠区 | “＋” | 右键菜单 | 命令 | 设置页 |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| `chat` | 无 | 每次新对话一个标签 | 右 | 新对话 | 无 | 新对话 | 供应商、技能、MCP |
| `transcode` | 无 | 全局一个 | 右 | 打开转码队列 | 处理·加入转码队列；处理·转码为 ▸ ＜各预设＞ | 打开转码队列 ⌘T | 无 |
| `properties` | 不跟随播放、不跟随选中 | 单文件：每个文件一个；批量：每组文件一个 | 底 | 无 | 查看·属性；编辑·编辑属性… | 属性 ⌘I；编辑属性… ⌘E | 无 |
| `cover-viewer` | “＋”打开的标签跟随播放；右键打开的不跟随 | 跟随标签一个；指定曲目按排序后的集合各一个 | 右 | 封面查看器（跟随） | 查看·查看封面（右键行有封面时可用） | 打开封面查看器 | 无 |

- **chat**：搬 `crates/mm-ui/src/ai/`（约 700 KB 源码）与 `settings/{providers,skills,mcp}*`。
  6 个文件直接用 `WorkbenchState`，改为 `PluginHost` + 类型化事件。`app.rs` 里经由向下转型拿
  `right_chat_pane` 的用法改为插件命令。
- **transcode**：搬 `dock_tools/transcode*`。“加入转码队列”合并进已存在的转码标签（今天
  `open_or_focus_transcode_with_tracks` 的语义，包括运行中不改目标的判断）。“转码为 ▸”打开同一个标签并预选预设，
  仍需用户点开始。`begin/end_transcode_job` 改走 host 长任务接口。
- **properties（属性）**：合并 `dock_tools/track_properties*`（单曲：常规 / 全部原始标签 / 技术规格）与
  `dock_tools/multi_properties*`（批量：常规 / 封面 / 规则）。1 首 = 单曲窗口，多首 = 批量窗口。
  - **两种模式（用户决定）**：右键“属性”打开**查看模式**，右键“编辑属性…”打开**编辑模式**；模式存在标签状态里。
    查看模式：所有字段以只读文字显示，没有输入框、没有“保存 / 重置 / 替换封面 / 移除封面 / 规则”等改动控件。
    编辑模式：就是今天的编辑界面。只读、CUE、文件缺失的曲目在编辑模式下仍按今天的方式禁用字段并显示提示。
  - **不跟随播放、不跟随选中**：只从右键菜单、⌘I（属性）/ ⌘E（编辑属性…）/ ⌘K 打开，打开后固定在那几个文件上。
  - **一个文件一个窗口**：对同一个文件再次“属性”或“编辑属性…”，聚焦已有的单文件标签，并把它切到这次请求的模式
    （查看模式切到编辑模式直接切；编辑模式有未保存修改时再选“属性”，保持编辑模式不丢草稿）。批量窗口按排序后的
    文件集合去重，规则相同。同一文件可以同时出现在一个单文件窗口和若干批量窗口里；批量保存后，开着的单文件窗口
    按今天的方式（写入后刷新）重新读取。
  - **删除切换曲目控件（用户决定）**：单文件窗口顶部的“⌃ 1 / 2 ⌄”（`track-switcher-{tab_id}`、`switch_track`、
    `candidate_ids`）删除。今天“没有绑定标签时退回到当前选择”的分支一并删除。
  - 编辑模式的未保存状态接入退出确认。
- **cover-viewer**（新面板）：单首 = 适应面板大小的大封面，可缩放 / 平移（复用现在图片查看器的缩放逻辑）；
  多首 = 网格画廊，点一张在面板内放大。取代右键“预览专辑封面”。点击缩略图（底栏、曲库封面列、编辑器）
  打开的全屏灯箱 `ImageViewerWindow` 保留在外壳（我的决定，见 §7）。

### 6.8 彻底删除“去重 / 整理”

按附录 B 的清单逐层删除：UI 工具、右键菜单项、⌘K 项、原生菜单项与快捷键 ⌘R、`MenuAction` 两个变体、
RPC `worklists.findDuplicates` / `organize.preview` / `organize.apply`、`AppService` 对应方法与校验、
`mm-media::organizer`、`mm-db::find_worklist_duplicates`、相关 `mm-core` 类型、遥测 `MetricOp` 变体、
`menu_copy` 字段、i18n key、测试与基准、README / AGENTS.md 提及处。
保留“复制歌单”整条链路。

### 6.9 i18n：插件自带文案

- 每个插件把文案放在 `crates/plugins/<id>/messages/<area>.<locale>.json`，格式与根
  `messages/parts` 相同；插件 area 名全局唯一，不能与主程序 area 重名。
- `mm-i18n/build.rs` 除根 `messages/parts` 外，再扫描 `crates/plugins/*/messages`，合并进同一份目录
  （运行时 `t("area.key")` 不变），并为这些目录加 `rerun-if-changed`。主程序 area 仍是固定列表；
  插件 area 从目录发现。
- 迁移：`agent`、`providers`、`skills`、`mcp` 四个 area 文件整体移入 `chat`；`inspector` 移入 `properties`；
  key 名不变。其中仍被外壳或其他插件使用的 key（如外壳或转码用到的 `agent.*`、`inspector.*`）先移到主程序 area，
  因为插件之间不能共享文案。转码相关、只属于转码的 key 从主程序 area 迁到 `transcode` 插件的新 area（改前缀，同步改调用处）。
  封面查看器的新 key 放在它自己的 area。
- 被插件取代的外壳 key（如 `library.contextMenu.properties`、`batchEdit`、`previewCover`、`addToTranscode`、
  `transcode`）随旧菜单项一起删除，新文案只在插件目录里。
- Rule 4 同步扫描插件目录；`catalog_snapshot.rs` 的计数更新；`messages/README.md` 说明插件目录。
- 原生菜单文案（`menu_copy.rs`）里插件相关的项改为读插件 i18n key。

### 6.10 测试

- **纯逻辑**：`mm-core` 树操作与不变量、旧格式 JSON 解析失败回退默认；插件 crate 内的状态 serde、
  菜单可用条件函数。这些都不开窗口。
- **UI 测试集中在一个二进制**：`crates/mm-ui/tests/plugins.rs`（`required-features = ["test-support"]`），
  按插件分模块（`tests/plugins/chat.rs` 等）。插件 crate 不 dev-depend `mm-ui`（避免 dev 依赖环导致同一 crate 编出两份）。
- **保留现有白盒测试，不重写**：今天 `ai/tests.rs`（43 个 GPUI 测试，6724 行）、`ai/scroller_tests.rs`、
  `dock_tools/tests.rs`（41 个，6286 行）、`settings/tests.rs` 里大量读取面板内部（如 `chat.conversation_id`、
  `test_draft()`、`RuleDraft`、`FieldMode`、`compute_fields_delta`、`StreamReducer`）。每个插件 crate 提供
  `test-support` 特性，在其下把面板类型与这些测试钩子设为 `pub`（供向下转型和读取内部状态）；
  `mm-ui` 的 `test-support` 特性转发到各插件的 `test-support`。这些测试基本按原样搬进 `tests/plugins/`，
  只改路径和 boot 方式。`test-support` 之外，插件对外仍只暴露 `Plugin` 实现。
- `mm-ui` 新增公开的 `test_support` 模块（`test-support` 特性下）：统一今天散落在 6 处的 `boot`，
  加上 `seed_tracks`、`until`、`UI_WAIT`、`test_runtime`。
- 框架测试（外壳）：拖到四边拆分、标签右键拆分、关闭塌缩、跨停靠区移动、弹出与收回、
  分割条 60 步拖动零根重绘（照抄现有停靠分割条测试）、右键菜单分组顺序与变灰、⌘K 与“＋”由注册表生成、
  `PlayerChanged` 事件随切歌发出、属性标签不随切歌或选择变化且同一文件只开一个、属性查看 / 编辑模式切换、未知插件 id 被丢弃、旧格式工作区回退默认布局。按 AGENTS.md §4 覆盖
  `en-US` / `zh-Hans` / `ar`（RTL）与窄 / 标准视口。
- nextest：`media-tools` 分组的名字过滤从 `package(=mm-ui) & test(/^dock_tools::tests::…/)` 改为匹配
  `binary(=plugins)` 里的转码与保存标签测试；`nextest_media_tools_filter_covers_every_ffmpeg_dock_tool_test`
  改为扫描新位置。`mm-media` 里 `organize_transcode` 模块删掉整理测试后改名，并同步 override 1。
- `tests/rendering.rs` 与 `examples/playground.rs` 的场景（`track-properties`、`transcode`、`ai-chat`）改为挂载插件。

### 6.11 规则与文档更新

| 规则 / 文档 | 改动 |
| :--- | :--- |
| Rule 1 `dag.rs` | 层级：`mm-ui-kit`=4、`mm-plugin-api`=5、`mm-plugin-*`（名字模式，排除 `-api`）=6、`mm-ui`=7。GPUI 检查放行 UI 层这几类 crate。新增：插件不得依赖 `mm-ui` 或其他插件（同层本来就禁止）。更新测试 fixture |
| Rule 3 `ui_drift.rs` | 1200 行与 `.test_support()` 顺序检查扩到 `mm-ui-kit`、`mm-plugin-api`、`crates/plugins/*` |
| Rule 5 `component.rs` | 扫描范围同上；组件目录改为 `crates/mm-ui-kit/src/components/`；`SCRIM_OWNERS` 与提示文案改路径 |
| Rule 7 `process.rs` | 引擎句柄与 `std::process::Command` 禁令扩到插件 crate |
| Rule 9 `design_tokens.rs` | `THEME_FILE` 改到 `mm-ui-kit`；扫描范围同 Rule 3 |
| Rule 4 `i18n.rs` | 扫描插件 `messages/` 目录，area 唯一性检查 |
| Rule 2 | 每个新 `lib.rs` 带 `#![forbid(unsafe_code)]`（规则本身按 metadata 自动生效） |
| `guardrails.sh --lint` / CI | Clippy 矩阵从 `-p mm-ui` 扩到所有 UI 层 crate，两种后端都跑 |
| AGENTS.md | §1 架构、§2 层级表与不变量（GPUI 限定为 UI 层；插件隔离不变量）、§4 组件目录路径与规则适用范围、§7 规则说明 |
| `docs/project-decisions.md` | 新增决策：“停靠工具是编译期内置的 workspace 插件 crate；不做外部 / 运行时插件”（含 WASM / 动态库 / MCP Apps 的放弃理由）；更新 #5 的证据路径（若分割条文件移动） |
| README / CLAUDE.md | 删去去重 / 整理；补充插件目录与新增插件步骤 |

## 7. 我替用户做的决定（请检查）

1. 曲目属性与批量属性合并为一个“属性”插件（`properties`）；单文件与批量窗口的编辑界面不改，查看模式是新加的只读呈现。
2. `PlayerChanged` 在暂停时仍带当前曲目；停止且无曲目时 `now_playing()` 为空（封面查看器据此显示空状态）。
3. 属性不出现在“＋”菜单和空停靠区，只从右键菜单、⌘I（属性）、⌘E（编辑属性…）、⌘K 打开；对同一文件再次打开会聚焦已有窗口并切到请求的模式（编辑中有未保存修改时不切回查看）。
4. 拆分 = 移动标签（不复制）；组里只剩一个标签时拆分项变灰。
5. 窄窗口下右侧停靠区整体以覆盖抽屉显示，不再只针对 AI Chat。
6. 原生菜单删去“切换 AI”“切换属性”两个别名项；新增“视图 ▸ 插件 ▸”。
7. 封面查看器插件取代右键“预览专辑封面”；点击缩略图打开的全屏灯箱保留在外壳。
8. 转码提供两个菜单项（加入转码队列、转码为 ▸ 预设），用来验证“一个插件 N 个菜单项 + 子菜单”。
9. AI Chat 本项目不注册右键菜单项（“询问 AI”留给以后）。
10. 插件文案放在插件自己的 `messages/` 目录；迁移的插件整块搬走它独占的 area，key 名不变。
11. 插件 UI 测试集中在 `mm-ui` 的一个 `plugins` 测试二进制里，插件 crate 只放纯逻辑测试（为省磁盘、避开 dev 依赖环）；
    现有白盒测试通过各插件的 `test-support` 特性原样保留，不重写。
12. 插件可直接依赖 `mm-app` 调用 `AppService` 窄方法；`PluginHost` 只提供外壳能力。
13. 默认停靠区沿用今天的行为（AI Chat / 转码在右，编辑器在底），封面查看器默认在右。
14. 插件可以像今天的 `mm-ui` 一样依赖引擎 crate，但只用类型和纯函数；引擎句柄和 SQL 仍被禁止。
15. 外壳不渲染“正在播放 / 指定曲目”主题栏，标签标题由插件设置（封面查看器跟随时为“♪ 封面”）。
16. ⌘W 只在键盘焦点位于某个标签组内时关闭标签，其他时候仍是关闭窗口。

## 8. 留给实施者

- `Plugin` / `PluginHost` / 贡献类型的确切签名与 `HostEvent` 清单（按 §6.2 原则与附录 A 的实际用法）。
- 拖放边缘带的具体宽度、预览样式（用现有 token 与 `theme` 颜色）。
- “＋”菜单和设置侧边栏里各分组的显示文案。
- 转码相关 key 的具体迁移清单。
- 建议的推进顺序（每步应用都可运行）：
  1. 删除去重 / 整理（独立，先缩小面积）；
  2. 抽出 `mm-ui-kit`（机械搬迁 + 去掉组件对外壳状态的依赖）；
  3. `mm-core` 新工作区模型 + 树操作 + `mm-app` 校验（无 UI，不迁移旧数据）；
  4. `mm-plugin-api` + 外壳注册表 + 分割树停靠 UI，先用 `mm-ui` 内部适配器把四个面板挂成插件；
  5. 逐个搬进插件 crate：`cover-viewer`（新，最小）→ `transcode` → `properties`（合并）→ `chat`（最大）；
  6. i18n 目录、规则与文档在各步顺手更新，最后跑 `bash scripts/guardrails.sh --full`。
- 遵守内存记忆中的构建负载限制：同一时间只有一个编译任务，`CARGO_BUILD_JOBS=4`，并按 AGENTS.md §3 关闭调试信息。

## 9. 后续项目的接口预留

- 项目 ②（实时表）：插件订阅 `PlayerChanged` 与音频数据，不注册右键菜单；需要 `mm-audio` 在渲染回调里用无锁环形缓冲
  导出采样（决策 #25），以及 `mm-ui-kit` 里的统一绘图组件（Rule 5 不允许业务模块新增 `canvas(`）。
- 项目 ③（Spek 式频谱分析仪）：与封面查看器同样的“＋ 跟随 / 右键指定”行为（插件自己实现），离线解码 + FFT，多首叠放对比。
- 项目 ④（歌词）：歌词来源（内嵌标签、`.lrc`、在线）待定；编辑器只接受单首。

---

## 附录 A：今天写死的工具位置（迁移时要替换）

- `mm-core/src/workspace.rs`：`DockTab` 定义、`id()`、`validate_tab`。
- `mm-app/src/validate.rs:660-680`、`mm-app/src/shell.rs:1193-1221`（`apply_dock_back_to_workspace`）。
- `mm-ui/src/state/docks.rs`：`right_chat_open`、`open_new_tab`、`open_track_properties_tab`、
  `open_multi_properties_tab`、`open_or_focus_tool_tab`、`open_or_focus_transcode_with_tracks`（调用
  `TranscodeTabPane::tab_running`）、`open_or_focus_dedupe_mode`、`find_*`、`make_tool_tab`、
  `update_chat_draft_quiet`、`DockTool`、`tab_title` / `localized_tab_title` / `tab_dirty` / `tab_kind_label`。
- `mm-ui/src/state.rs:325-341`、`dock/dock_tab_body.rs:56-90`（面板工厂）、
  `dock/dock_panel.rs`（`tab_icon`、`add_menu`、`tool_icon`、空停靠区按钮）、
  `layout/command_center.rs`（`NewChat`、自己的一份 `tab_icon`、`command_rows`）、
  `library/context_menu.rs`（属性 / 预览封面 / 转码 / 整理 / 查重）、`state/menu_commands.rs:71-74`、
  `state/popouts.rs`、`dock/popout_window_view.rs`、退出确认（`state.rs:306`、`state/events.rs:310`、
  `state/close_confirm.rs:38`）、`library/mod.rs:56`（`play_or_toggle_track_by_id`）、`app.rs:489`。

各面板今天与外壳的耦合（≈ 用到的 `WorkbenchState` 方法数）：AI Chat 29（并 observe 整个状态）、
曲目属性 21、批量属性 23、转码 21。面板都只用 `Entity<WorkbenchState>` 构造，通过
`mounting_tab_id()` 找到自己的标签，用 `update_dock_tab` 写回；每标签临时状态放在全局 `TabStore<T>`
（`dock_tools/shared.rs:269-290`）。

## 附录 B：去重 / 整理删除清单

- **mm-core**：`ids.rs` 的 `DedupeMode`、`LibraryChangeReason::Organize`、`OrganizePreviewStatus`；
  `edit.rs:274-311` 整理请求 / 预览 / 结果类型；`library.rs:324` `DuplicateGroup`；
  `workspace.rs` 的 `default_organize_template` 与 `DockTab::Dedupe`；`rpc.rs` 三个方法名；
  `menu_action.rs` 的 `DialogOrganize` / `DialogDuplicates`；`telemetry.rs` 的 `DbFindWorklistDuplicates`、
  `MediaOrganize`（`COUNT` 60 → 58）；`lib.rs` 测试里的对应项。
- **mm-db**：`find_worklist_duplicates*` 与 SQL、相关测试与 10k 基准；`rebind_track_paths*` 只被整理使用，
  确认无其他调用后删除（`MetricOp::DbRebindTrackPath` 仍被 `rebind_track_path` 使用，保留）。
- **mm-media**：`organizer.rs`、`tests/organizer_snapshot.rs`、`tests/organize_transcode.rs` 中的整理测试
  （保留转码测试，模块改名并同步 nextest）、`perf_bench.rs` 的整理基准；删除前确认 `GLOBAL_WRITE_GATE`、
  `sanitize_path_component` 的其他使用者。
- **mm-app**：`dispatch.rs` 的 `find_duplicates`、`organize_preview`、`organize_apply` 与三个分发分支；
  `validate.rs` 的 `organize()` 与 Dedupe 分支；`error.rs` 的 `Organize`；`media_ops.rs` 的 `MediaOperation::Organize`；
  `service.rs:897`；测试（`coverage.rs` 里 `RPC_METHODS.len()` 92 → 89 等、`e2e.rs`、`errors.rs`、`tests/shell.rs`）。
- **mm-i18n**：`menu_copy.rs` 的 `organize_files`、`find_duplicates` 字段与 10 个语言表；`menu_template.rs:232-242`。
- **mm-ui**：`dock_tools/dedupe_organize*`（约 2000 行）及所有引用（§附录 A 的位置）、`actions.rs` 的 ⌘R 绑定、
  `ui_tree_audit.rs:79`、相关测试（`dock_tools/tests.rs`、`library/tests.rs`、`src/tests.rs` 约 15 个、`tests/rendering.rs:748`）。
- **i18n key**（10 种语言）：`library.organize.*`、`library.duplicates.*`、`library.dedupeOrganize.*`、
  `library.contextMenu.organize`、`shell.dock.dedupeOrganize`、`shell.command.findDuplicates`、
  `shell.command.organizeFiles`，以及已无人使用的 `library.bulk.organize`、`library.header.duplicates`、
  `library.header.organize`、`shell.command.organizeShortcutMac/Pc`、`settings.shortcuts.organizeFiles(Keys)`。
  保留 `inspector.tags.duplicate`（标签编辑器的重复标签提示）。
- **文档**：`README.md:17,34`、`AGENTS.md:47`、`.config/nextest.toml` 的 `organize_transcode`。
- **保留**：“复制歌单”整条链路（`MenuAction::WorklistDuplicate`、RPC `worklists.duplicate`、
  `duplicate_worklist*`、`DuplicateWorklistParams`、`MetricOp::DbDuplicateWorklist`、相关 i18n 与测试）。
