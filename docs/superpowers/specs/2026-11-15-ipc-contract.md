# Rust 与 React 之间的 IPC 契约

> 日期：2026-11-15 · 状态：待 lead 审核 · 任务单元：W1-G
> 适用方：`crates/core`（`mm-core`）、`crates/media`（`mm-media`）、`crates/mcp`（`mm-mcp`）、`crates/skills`、`crates/agent`、未来的 `src-tauri` 与 `src/` React 前端。
> 依据：`docs/desktop-redesign.md`、`docs/ai-agent-plan.md`、`docs/superpowers/specs/2026-11-15-music-manage-ui-design.md`、`docs/superpowers/plans/2026-11-15-music-manage-ui-layouts.md`、`docs/superpowers/plans/2026-11-15-development-todolist.md`。
> 上游核对：tauri-specta 2.0.0-rc.29、specta 2.0.0-rc.28、specta-typescript 0.0.15、Tauri 2.12.5（`tauri::ipc::Channel`、事件系统、capabilities、CSP、自定义协议）。

本文件是 Rust 侧与 React UI 之间的绑定契约。命令名、类型名、字段名、错误码、事件名和 media 路由一旦实现，任何改动都必须先修改本文件并由 lead 审核，否则视为实现缺陷。本文件不包含实现代码；Rust 与 TypeScript 片段只描述形状。

---

## 1. 阅读方式

- 第 2 节是全局约定，适用于全部命令与类型。
- 第 3 节按领域列出每个类型的 Rust 形状与 TypeScript 形状。
- 第 4 节逐条列出命令：用途、参数、返回、错误码、实现 crate、是否通过 Channel 流式传输。
- 第 5 节列出非命令界面：media 协议、事件、capabilities、CSP 与绑定生成。
- 第 6 节给出所有权、页面依赖与第一个纵向切片。
- 第 7 节逐条对照 UI 规格 §5–§7 与设计文档 §7 的 Agent 工具，并显式列出缺口。
- 第 8 节是 lead 的决策记录：每个原始问题都附有 Decision，并已写入前文的命令、类型与映射表。

术语：**wire** 指通过 IPC 传输的 JSON 形状；**accessor** 指 tauri-specta 生成的 TypeScript 函数名；**UI 文案** 指可以显示给用户的自然语言句子。

---

## 2. 约定

### 2.1 命名

| 对象 | 规则 | 示例 |
|---|---|---|
| Rust 命令函数 | `<名词>_<动词>`，snake_case | `library_query` |
| 生成的 TypeScript accessor | camelCase（tauri-specta 默认 `function_casing`） | `commands.libraryQuery` |
| 命令参数 | IPC 上为 camelCase（Tauri 2 默认），Rust 形参 snake_case | `trackIds` ↔ `track_ids` |
| JSON 结构字段 | camelCase（`#[serde(rename_all = "camelCase")]`） | `durationMs` |
| 枚举值 | kebab-case（`#[serde(rename_all = "kebab-case")]`），带数据的枚举用 `tag = "type"` | `"needs-attention"`、`"openai-responses"` |
| 枚举变体名 | 变体中不得出现连续大写缩写；含缩写的词按普通单词大小写（`OpenaiResponses`、`Oauth`），否则 serde 的 kebab-case 会在每个大写字母前插 `-`，生成 `open-ai-responses` / `o-auth` | `OpenaiChat` → `"openai-chat"` |
| 类型名 | PascalCase，两侧一致 | `TrackRow` |
| 布尔字段 | 肯定式，禁止 `notXxx` | `writable`、`present` |
| 单位 | 写进字段名，不靠注释 | `durationMs`、`sizeBytes`、`atMs`、`bitrateKbps`、`sampleRateHz` |
| 缩写 | 只允许 `id`、`url`、`mime`、`json`、`db` | `trackId` |

命令名与 Agent 工具名不是同一组名字。Agent 工具在 `mm-core` 内直接调用服务函数，不经过 IPC；两者的对应关系见 §7.2。命令名不以 `get` 开头以避免与 accessor 的 `getX` 混淆，读取命令用 `<名词>_get` / `<名词>_list`。

### 2.2 命令形状

每个命令满足：

1. 都是 `async fn`；Tauri 在异步运行时上执行，不阻塞主线程。
2. 都返回 `Result<T, AppError>`；即使没有已知失败可能也这样写（`T` 可以是 `()`），不允许返回裸 `T`，以免日后没有错误通道。
3. `AppState`、`AppHandle`、`Webview` 等由 Tauri 注入，不出现在 IPC 参数和生成的绑定里。
4. 每个命令同时出现在 `tauri::generate_handler!` 与 `tauri_specta::collect_commands!` 中。tauri-specta 在重复注册同一命令名时会在构建 builder 时 panic（运行时，不是编译期），这是启动即失败的防线。
5. 参数类型实现 `serde::Deserialize + specta::Type`，返回类型实现 `serde::Serialize + specta::Type`。
6. 禁止在命令里做长耗时的同步 I/O；长任务必须转成 Task 或后台 run（见 §2.7）。

### 2.3 错误：`AppError`

```rust
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct AppError {
    pub code: ErrorCode,
    /// 稳定的参数名 → 字符串或数字。前端用它填充翻译模板。
    pub params: std::collections::BTreeMap<String, ParamValue>,
    /// 仅用于日志与缺陷报告，前端永不显示。
    pub debug: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(untagged)]
pub enum ParamValue {
    Text(String),
    Number(f64),
}
```

规则：

- `code` 是封闭枚举，新增码必须改本文件。
- `params` 的键是稳定标识符，不是文案；前端的 Paraglide 消息按 `code` 取模板，用 `params` 填充。
- `debug` 可以包含底层 OS / HTTP / SQLite 的原始文本，只写入前端 console 与开发者日志，界面不得渲染。
- `debug` 必须脱敏：适配层在构造 `AppError` 时移除 `Authorization`、`X-Api-Key` 等请求头的值、URL 查询串中的密钥参数，以及供应商 / MCP 响应体中的令牌字段；不得整段复制请求或响应。脱敏在 Rust 侧完成，前端不做二次清洗。
- 一个命令的“错误码”列表只描述该命令自身返回的 `AppError`。框架级失败（未知命令、参数类型错误、ACL 拒绝）由 Tauri 以自由字符串拒绝；前端适配层必须把非 `AppError` 的 reject 统一转换成 `{ code: "internal", params: { operation: "<accessor>" }, debug: <原始字符串> }`，不允许把原始字符串直接显示给用户。
- 每个命令对所有可能的失败都要给出确定的码；不得把多类失败压成 `internal`。

### 2.4 Rust 不返回界面文案

- Rust 返回数据、标识符、代码与参数，不返回自然语言句子。
- 下列 `String` 字段属于**数据**，不是文案：标题、艺术家名、专辑名、标签值、路径、文件名、模型名、skill 名称与描述、MCP 工具名与描述、技术诊断文本（`SkillDiagnostic.message`、`FileError.detail`）、从用户输入派生的会话标题。
- 下列曾是文案、现在必须改为结构化数据：编辑批次摘要（改为 `changedKeys` + 计数）、任务标签（改为 `kind` + 源数据）、工具卡片摘要（改为预览文本加计数）、空状态说明（全部在 Paraglide）。
- 枚举值、错误码、字段名不翻译；前端按 code 翻译。
- 技术诊断文本允许保持原文；界面只在“详细信息”披露区展示，且必须转义，不得作为 HTML 渲染。

### 2.5 64 位整数如何跨边界（决定）

事实：specta-typescript 0.0.15 默认拒绝导出 `i64` / `u64` / 128 位整数（导出时报 `bigint-forbidden`），因为 WebView 的 JSON 通道会把超过 2^53 的整数截断或丢失精度。可用手段只有三种：

1. `Builder::dangerously_cast_bigints_to_number()`：全局把大整数声明成 TypeScript `number`，静默接受精度损失。
2. specta 的 bigint 语义类型：TypeScript 侧为 `bigint`，需要为每个字段配置运行时转换；JSON 传输仍然要经过字符串或自定义序列化。
3. 让 64 位值以字符串或安全数值跨边界。

**决定：采用第 3 种。**

- **所有标识符以字符串跨边界。** `TrackId`、`WorklistId`、`BatchId`、`TaskId`、`ConversationId`、`MessageId`、`ProviderId`、`McpServerId` 在 Rust 侧是各自独立的 newtype，wire 上是十进制字符串。前端只把它们当作不透明主键：不做算术、不解析、不比较大小，可直接用作 React key 与 URL 段。
- **其余数值都有界。** 时长、进度、计数、token 数用 `u32`（最大约 49.7 天毫秒数、42 亿次计数，远超本应用上限）；字节数、总时长、时间戳、速率用 `f64`（2^53 字节 = 8 PiB；epoch 毫秒安全到公元 287396 年）。
- 因此任何导出类型里都不允许出现 `i64` / `u64` / `u128` / `i128`。出现时绑定导出会失败，这是自动化防线。
- 不使用 `dangerously_cast_bigints_to_number`：它会让“id 被静默改写”成为全局默认行为，而 id 恰好是唯一真正不能被改写的值。
- 不使用 bigint 语义类型：每个 id 都要额外的序列化与前端 `BigInt` 处理，且 TanStack 缓存键、路由参数、`localStorage` 都会被迫引入 bigint。

代价：Rust 数据层用 `i64` 主键，边界映射层逐字段转字符串。这是 `src-tauri` 命令层或 `mm-core` 的 DTO 映射函数，转换成本为每行一次小的字符串分配，可接受。

lead 已确认该决定（§8 Q13）：标识符一律以字符串跨边界，任何导出类型都不出现 64 位整数。

### 2.6 分页

- 列表命令统一返回 `Page<T>`：`{ items, total, offset, limit }`。
- `limit` 上限 500，默认 100；越界按上限截断而不是报错，但 `limit = 0` 报 `invalid-argument`。`offset` 上限 1,000,000。
- 排序与过滤必须下推到 SQL；前端不得一次拉取全库。`total` 是当前过滤条件下的总行数，由 SQL `COUNT(*)` 得出。
- 消息使用游标分页而不是 offset，因为消息只追加：`messages_get(conversationId, beforeMessageId, limit)` 返回 `MessagePage { items, hasMore, nextBefore }`，`items` 按时间正序。
- 不参与分页的：`tasks_list`（活动任务 + 最近 50 个已结束任务）、`presets_list`、`roots_list`、`mcp_servers_list`、`skills_list`。

### 2.7 取消

- Tauri 的 `invoke` 没有取消语义：丢弃前端的 Promise 不会停止 Rust 侧工作。因此每个长耗时操作必须有显式取消命令。
- `message_send` 通过 `cancel_agent_run(conversationId)` 取消：丢弃模型流、中断正在执行的工具、把未执行的调用标记为 `cancelled`、保留已产生的文本与历史。
- `message_send` 通过 `Channel<AgentStreamItem>` 推送事件。前端克隆全部被丢弃（窗口重载或关闭）后，JavaScript 侧回调被注销；实现必须在 `send` 返回错误时按“前端已离开”处理：终止 run、持久化部分内容、把该 run 记为 `cancelled`（此时的 `run-finished` 可能无法送达）。
- 任务通过 `task_cancel(taskId)` 取消；取消只终止任务，不删除已有输出文件，也不回滚已写入的标签（标签写入以批次为单位，见 `undo_batch`）。
- `/transcoded/{id}` 的转码不可取消：它在请求内完成并填充缓存，重复请求命中缓存。
- `mcp_start_oauth` 有 5 分钟超时，超时后返回失败的 `McpStatus`；用户可以重新发起。
- 取消是否幂等按命令区分：`cancel_agent_run` 幂等，会话没有运行中的 run 时成功返回 `void`；`task_cancel` **不**幂等，任务已在 `completed` / `failed` / `cancelled` 终态时返回 `task-not-cancellable`（`params.status` 给出实际状态），因为“取消一个已完成的任务”不是成功，前端必须据此区分。

### 2.8 幂等性

| 操作 | 语义 |
|---|---|
| 读取命令 | 幂等 |
| `settings_set` / `settings_reset` | 幂等，返回完整 `Settings` |
| `queue_set` | 幂等，整份替换；单窗口下最后写入生效 |
| `library_import_paths` / `library_rescan` | 若同种任务、同一源集合已在 `queued` / `running`，返回已有 `Task`，不再创建第二个 |
| 库写入任务之间 | 同一时刻最多一个 import 或 scan 任务处于 `queued` / `running`（两者都写曲目、计数与索引）。源集合不同时，新请求返回 `busy`，`params.id` 是正在运行的任务（见下） |
| 库结构写入（`roots_add` / `roots_remove` / `library_remove_tracks`） | import 或 scan 任务在运行时返回 `busy`，`params.id` 是该任务；任务结束后重试即可 |
| `task_retry`（import / scan 源） | 重试会创建新的库写入任务，因此与 import / scan 同一互斥：已有 import 或 scan 任务在 `queued` / `running` 时返回 `busy`，`params.id` 是正在运行的任务；transcode 任务的重试只写输出文件，不受此限 |
| `transcode_start` | 只写输出文件、不写库，因此多个任务可并行；相同（源集合, 预设, 输出目录）的任务已在运行时返回已有 `Task`。每个输出路径在创建任务时查重，已存在则单文件失败（`output-exists`） |
| `message_send` | 每个会话同时只允许一个 run；第二个请求返回 `busy` |
| `update_tags` / `set_cover` / `undo_batch` | 不自动去重：每次成功调用产生新的编辑批次；前端在请求进行中禁用提交按钮；撤销按批次 ID |
| `mcp_start_oauth` | 每个服务器同时只允许一个授权流程；第二个请求返回 `busy` |
| `app_confirm_quit` | 同一时刻只有一个待决的退出请求；`allow = true` 与 `allow = false` 都消耗请求；未知、已消耗、已超时或超过 5 分钟的请求返回 `not-found`（见 §4.10） |
| `app_set_quit_guard` | 幂等；重复设置同一值成功；`active = false` 时清除待决请求（见 §4.10） |
| `app_quit_ack` | 每个请求确认一次；重复确认同一待决请求成功；未知、已消耗或已过期的请求返回 `not-found`（见 §4.10） |

写入不做服务端去重是刻意选择：去重需要持久化请求指纹，而用户可撤销，重复提交的代价可见且可恢复。

库写入任务是唯一需要串行化的写入：它们共用一个 SQLite 写入路径与一组计数，并发会产生唯一约束失败或计数漂移。互斥在 `mm-core` 的任务调度器里实现，不靠前端禁用按钮。

### 2.9 时间

- 所有时间戳是 UTC epoch 毫秒，类型 `number`，字段名以 `At` 结尾（`createdAt`、`updatedAt`、`finishedAt`、`atMs`）。
- 所有时长是毫秒，字段名以 `Ms` 结尾，类型 `number`。
- Rust 不返回 RFC 3339 字符串、本地时间或已格式化的日期。前端用当前 locale 的 `Intl.DateTimeFormat` / `Intl.RelativeTimeFormat` / `Intl.NumberFormat` 格式化。
- 时间的唯一事实来源是 Rust（系统时钟或单调时钟）；前端只显示。

### 2.10 流式传输：Channel 与事件的分工

两种机制不能混用，原因来自 Tauri 2.12 的实现约束：

- **Channel**（`tauri::ipc::Channel<T>`）按发送顺序投递，每条消息带序号，前端乱序缓冲，适合高频流。它只能作为命令的**顶层参数或返回值**出现；放进结构体、枚举或事件负载里是无效的（tauri-specta 会拒绝嵌套的 Channel）。Channel 可以克隆并移动到其他线程，命令返回后继续推送。
- **事件系统**（`app.emit` + 前端 `listen`）面向低吞吐、多订阅者场景；它通过执行 JavaScript 投递，不适合大消息或高频更新，且不受 capabilities 的细粒度控制。

因此：

| 数据流 | 机制 | 原因 |
|---|---|---|
| Agent 文本、推理、工具生命周期、用量、压缩状态 | 命令顶层 `Channel<AgentStreamItem>` | 高频、与一次 run 强绑定、需要顺序 |
| 任务进度与状态 | 全局事件 `mm:task-event` | 任务可能由 Agent 或 MCP 启动，没有前端 Channel；低频（每 100 ms 最多一条） |
| 库数据变更通知 | 全局事件 `mm:library-changed` | 多来源（扫描、编辑、撤销、移除），只需失效缓存 |
| 设置变更通知 | 全局事件 `mm:settings-changed` | 主题/语言镜像与多面板同步 |
| MCP 连接状态 | 全局事件 `mm:mcp-status` | OAuth 可能在用户离开设置页后完成 |
| 退出确认 | 全局事件 `mm:quit-requested` | 守卫开启时由窗口关闭或自定义 Quit 菜单项（macOS `Cmd+Q`）触发，无命令上下文 |

事件负载必须带序号或完整快照，接收方必须能丢弃重复。禁止用事件传输音频、封面或大 JSON。

### 2.11 绑定生成

`src-tauri` 的入口处使用统一的 builder 配置：

```rust
let builder = tauri_specta::Builder::<tauri::Wry>::new()
    .commands(tauri_specta::collect_commands![
        // 第 4 节的全部命令
    ])
    .events(tauri_specta::collect_events![
        LibraryChanged, SettingsChanged, McpStatus, QuitRequested,
    ])
    .error_handling(tauri_specta::ErrorHandlingMode::Throw)
    .disable_serde_phases()
    .mocks();

#[cfg(debug_assertions)]
builder
    .export(specta_typescript::Typescript::default(), "../src/lib/api/bindings.ts")
    .expect("failed to export TypeScript bindings");

tauri::Builder::default()
    .invoke_handler(builder.invoke_handler())
    .setup(move |app| {
        builder.mount_events(app);
        Ok(())
    });
```

约束：

- 生成文件是 `src/lib/api/bindings.ts`（放在前端的 `src/lib/api` 目录里，Rust 侧只生成它），由 debug 构建生成，禁止手改。前端的适配层只从该文件导入 `commands`、`events` 与类型。
- `ErrorHandlingMode::Throw` 是默认模式，显式写出以固定语义：命令失败时 Promise 被拒绝，`TanStack Query` 直接进入 `error` 状态。
- `disable_serde_phases()`：边界类型不允许序列化/反序列化形状不对称（禁止 `rename(serialize = ...)`、`skip_serializing` 等），因此只导出一套别名。
- `mocks()`：前端测试通过生成的 `mockCommands` 在 IPC 边界打桩，不手写假的 `invoke`。
- 前端不得 import `@tauri-apps/api/core` 的 `invoke` 绕过生成的绑定；唯一例外是 media URL 作为 `<audio>` / `<img>` 的 `src`（由 Rust 直接给出完整 URL，前端不调用 `invoke`）。

---

## 3. 类型

约定：所有 Rust 结构体都带 `#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]` 与 `#[serde(rename_all = "camelCase")]`；带数据的枚举另加 `#[serde(tag = "type")]`。片段中省略这些派生，只保留形状。

### 3.1 标识符、分页与通用类型

#### `TrackId`
Rust: `pub struct TrackId(pub i64)`；wire 为十进制字符串（`#[serde(try_from = "String", into = "String")]`），specta 侧导出为 `string`（用自定义 `Type` 实现或 `#[specta(type = String)]`；不要对 `i64` 内层使用 specta 的 transparent 属性，它会按内层整数导出 64 位类型，违反 §2.5）。其余以 `i64` 为内层的 ID 同此形状。
TypeScript: `export type TrackId = string;`

#### `BatchId`
Rust: `pub struct BatchId(pub i64)`；wire 为十进制字符串。
TypeScript: `export type BatchId = string;`

#### `ConversationId`
Rust: `pub struct ConversationId(pub i64)`；wire 为十进制字符串。
TypeScript: `export type ConversationId = string;`

#### `MessageId`
Rust: `pub struct MessageId(pub i64)`；wire 为十进制字符串。
TypeScript: `export type MessageId = string;`

#### `ProviderId`
Rust: `pub struct ProviderId(pub i64)`；wire 为十进制字符串。
TypeScript: `export type ProviderId = string;`

#### `McpServerId`
Rust: `pub struct McpServerId(pub i64)`；wire 为十进制字符串。
TypeScript: `export type McpServerId = string;`

#### `WorklistId`
Rust: `pub struct WorklistId(pub i64)`；wire 为十进制字符串。
TypeScript: `export type WorklistId = string;`

#### `Page`
Rust:
```rust
pub struct Page<T> {
    pub items: Vec<T>,
    pub total: u32,
    pub offset: u32,
    pub limit: u32,
}
```
TypeScript:
```ts
export type Page<T> = { items: T[]; total: number; offset: number; limit: number };
```

#### `SortDirection`
Rust: `pub enum SortDirection { Asc, Desc }`，wire 值 `asc` / `desc`。
TypeScript: `export type SortDirection = "asc" | "desc";`

#### `SortSpec`
Rust:
```rust
pub struct SortSpec {
    /// 每个查询允许的键集合见对应命令；未知键报 `invalid-argument`。
    pub key: String,
    pub direction: SortDirection,
}
```
TypeScript:
```ts
export type SortSpec = { key: string; direction: SortDirection };
```

#### `LibraryView`
Rust: `pub enum LibraryView { All, NeedsAttention, Recent }`。
TypeScript: `export type LibraryView = "all" | "needs-attention" | "recent";`

#### `SearchField`
Rust: `pub enum SearchField { Title, Artist, Album, AlbumArtist, Genre, Path }`。
TypeScript: `export type SearchField = "title" | "artist" | "album" | "album-artist" | "genre" | "path";`

#### `ColumnId`
Rust:
```rust
pub enum ColumnId {
    Cover,
    Title,
    Artist,
    Album,
    Format,
    Health,
    Duration,
    Genre,
    Year,
    #[serde(rename = "trackNo")]
    TrackNo,
    #[serde(rename = "discNo")]
    DiscNo,
    #[serde(rename = "albumArtist")]
    AlbumArtist,
    #[serde(rename = "sampleSpec")]
    SampleSpec,
    Bitrate,
    Size,
    Path,
    AddedAt,
}
```
TypeScript:
```ts
export type ColumnId =
  | "cover"
  | "title"
  | "artist"
  | "album"
  | "format"
  | "health"
  | "duration"
  | "genre"
  | "year"
  | "trackNo"
  | "discNo"
  | "albumArtist"
  | "sampleSpec"
  | "bitrate"
  | "size"
  | "path"
  | "added-at";
```

#### `Locale`
Rust: `pub enum Locale { En, #[serde(rename = "zh-CN")] ZhCn }`；这是 §2.1 的 kebab-case 规则的唯一例外，因为 Paraglide 的语言代码就是 `zh-CN`。
TypeScript: `export type Locale = "en" | "zh-CN";`

#### `ThemePreference`
Rust: `pub enum ThemePreference { System, Light, Dark }`。
TypeScript: `export type ThemePreference = "system" | "light" | "dark";`

#### `SettingsKey`
Rust: `pub enum SettingsKey { Locale, Theme, Layout, Library, Playback, Startup, Diagnostics }`。
TypeScript: `export type SettingsKey = "locale" | "theme" | "layout" | "library" | "playback" | "startup" | "diagnostics";`

#### `ErrorCode`
Rust: `#[serde(rename_all = "kebab-case")] pub enum ErrorCode { ... }`，变体见 §3.2 的目录。变体名是码的 PascalCase 形式且不含连续大写缩写，例如 `McpOauthFailed`（不是 `McpOAuthFailed`）、`McpAuthRequired`、`McpConnectFailed`；每个变体的 wire 值必须与目录逐字一致，含缩写的码用显式 `#[serde(rename = "mcp-oauth-failed")]` 固定。
TypeScript: `export type ErrorCode = "invalid-argument" | "not-found" | "already-exists" | "conflict" | "busy" | "permission-denied" | "io-error" | "database-error" | "network-error" | "auth-failed" | "rate-limited" | "provider-error" | "keyring-error" | "secret-missing" | "mcp-auth-required" | "mcp-connect-failed" | "mcp-oauth-failed" | "skill-invalid" | "write-failed" | "cover-invalid" | "media-unavailable" | "unplayable-format" | "timeout" | "internal";`

#### `ParamValue`
Rust: `#[serde(untagged)] pub enum ParamValue { Text(String), Number(f64) }`。
TypeScript: `export type ParamValue = string | number;`

#### `AppError`
Rust:
```rust
pub struct AppError {
    pub code: ErrorCode,
    pub params: BTreeMap<String, ParamValue>,
    pub debug: Option<String>,
}
```
TypeScript:
```ts
export type AppError = {
  code: ErrorCode;
  params: Record<string, ParamValue>;
  debug?: string | null;
};
```

### 3.2 错误码目录

`params` 的键在这张表里固定。`kind` 的取值是 `track`、`album`、`artist`、`root`、`batch`、`task`、`conversation`、`message`、`provider`、`mcp-server`、`skill`、`preset`、`request` 之一；`request` 只用于退出请求，`id` 是 `requestId`。`conflict.id` 在请求尚未产生实体时为空字符串（关闭期间的任务准入）。

| code | 何时产生 | params |
|---|---|---|
| `invalid-argument` | 参数缺失、越界、枚举值未知、`limit = 0`、`message_send` 文本为空或超过 100,000 字符 | `field`, `reason` |
| `not-found` | 请求的实体不存在，或被删除 | `kind`, `id` |
| `already-exists` | 创建时名称/路径冲突（库目录、provider 名、MCP 服务器名、skill 名） | `kind`, `name` |
| `conflict` | 当前状态与请求冲突：批次已撤销、任务源仍在运行（`task_retry`） | `kind`, `id`, `reason` |
| `busy` | 同一目标已有进行中的操作：会话 run、OAuth 流程、连接中的 MCP 服务器、写入批次、库写入任务 | `kind`, `id` |
| `permission-denied` | OS 拒绝访问文件或目录 | `operation`, `path` |
| `io-error` | 文件系统读写失败 | `operation`, `path` |
| `database-error` | SQLite 查询或写入失败 | `operation` |
| `network-error` | 访问模型端点或 MCP 服务器的传输失败 | `operation`, `providerId` 或 `serverId` |
| `auth-failed` | 模型端点返回 401/403 | `providerId`, `status` |
| `rate-limited` | 模型端点返回 429 | `providerId`, `retryAfterMs` |
| `provider-error` | 模型端点返回其它非成功状态或响应无法解析 | `providerId`, `status` |
| `keyring-error` | 系统钥匙串读写失败 | `operation` |
| `secret-missing` | 需要的密钥尚未配置 | `kind`, `id` |
| `mcp-auth-required` | MCP 服务器要求授权，需要发起 OAuth 或填写 Token | `serverId` |
| `mcp-connect-failed` | 连接或工具列表握手失败 | `serverId`, `status` |
| `mcp-oauth-failed` | 授权流程失败或被拒绝 | `serverId`, `stage` |
| `skill-invalid` | skill 名称或目录内容不符合规范 | `skill`, `reason` |
| `write-failed` | 写入批次无法建立或提交（不是单文件失败，单文件失败在 `EditResult` 里） | `stage` |
| `cover-invalid` | 封面文件过大、不是受支持的图片、无法读取 | `reason`, `sizeBytes` |
| `media-unavailable` | 曲目文件缺失、不可读或无法转码 | `trackId`, `reason` |
| `unplayable-format` | 容器没有任何可播放路径：FFmpeg 没有对应 demuxer（DSDIFF / `.dff`） | `container`, `detail` |
| `timeout` | 网络或 OAuth 流程超过期限 | `operation` |
| `internal` | 兜底：不变量破坏、适配层无法归类的失败 | `operation` |

前端对未知 `code` 的兜底文案只能使用 `internal` 的模板，并把 `debug` 写入 console。

### 3.3 音乐库类型

#### `LibraryQuery`
Rust:
```rust
pub struct LibraryQuery {
    /// 目标工作列表；`None` 表示全部受管曲目。
    pub worklist_id: Option<WorklistId>,
    /// FTS5 查询；空字符串表示不过滤。两字以下的中文由 SQL 层回退到 LIKE。
    pub search: String,
    /// 为空表示搜索全部字段。
    pub fields: Vec<SearchField>,
    pub view: LibraryView,
    pub filters: LibraryFilters,
    /// 最多 3 项；第一项为主排序，其余为稳定次序。
    pub sort: Vec<SortSpec>,
    pub offset: u32,
    pub limit: u32,
}
```
TypeScript:
```ts
export type LibraryQuery = {
  worklistId: WorklistId | null;
  search: string;
  fields: SearchField[];
  view: LibraryView;
  filters: LibraryFilters;
  sort: SortSpec[];
  offset: number;
  limit: number;
};
```

#### `LibraryFilters`
Rust:
```rust
pub struct LibraryFilters {
    /// 容器名（mp3、flac、m4a……），空数组表示不限。
    pub containers: Vec<String>,
    pub path_prefix: Option<String>,
    pub min_bitrate_kbps: Option<u32>,
    pub max_bitrate_kbps: Option<u32>,
    pub year_min: Option<u32>,
    pub year_max: Option<u32>,
    /// 标签键；返回这些键为空或缺失的曲目。
    pub missing_fields: Vec<String>,
    pub has_cover: Option<bool>,
    /// 只返回命中任一给定原因的曲目；空数组表示不限。
    pub attention: Vec<AttentionReason>,
}
```
TypeScript:
```ts
export type LibraryFilters = {
  containers: string[];
  pathPrefix: string | null;
  minBitrateKbps: number | null;
  maxBitrateKbps: number | null;
  yearMin: number | null;
  yearMax: number | null;
  missingFields: string[];
  hasCover: boolean | null;
  attention: AttentionReason[];
};
```

#### `TrackRow`
Rust:
```rust
pub struct TrackRow {
    pub id: TrackId,
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub album_artist: Option<String>,
    pub genre: Option<String>,
    pub year: Option<String>,
    pub track_no: Option<String>,
    pub track_total: Option<String>,
    pub disc_no: Option<String>,
    pub disc_total: Option<String>,
    pub duration_ms: u32,
    /// 容器与编码是数据，不是显示名；前端按 Paraglide 消息把二者组合成列标签。
    pub container: String,
    pub codec: String,
    /// 码率（kbps）。
    pub bitrate: Option<u32>,
    /// 采样率（Hz）。
    pub sample_rate: Option<u32>,
    pub bit_depth: Option<u32>,
    pub channels: Option<u32>,
    pub size_bytes: f64,
    /// 仅供显示与上下文菜单复制路径；任何命令都不接受它作为绕过 TrackId 的输入。
    pub path: String,
    pub playable: bool,
    pub is_cue: bool,
    pub cue_track_no: Option<u32>,
    pub health: TrackHealth,
    pub cover: CoverRef,
    pub added_at: f64,
}
```
TypeScript:
```ts
export type TrackRow = {
  id: TrackId;
  title: string | null;
  artist: string | null;
  album: string | null;
  albumArtist: string | null;
  genre: string | null;
  year: string | null;
  trackNo: string | null;
  trackTotal: string | null;
  discNo: string | null;
  discTotal: string | null;
  durationMs: number;
  container: string;
  codec: string;
  bitrate: number | null;
  sampleRate: number | null;
  bitDepth: number | null;
  channels: number | null;
  sizeBytes: number;
  path: string;
  playable: boolean;
  isCue: boolean;
  cueTrackNo: number | null;
  health: TrackHealth;
  cover: CoverRef;
  addedAt: number;
};
```

#### `AttentionReason`
Rust: `pub enum AttentionReason { MissingFile, Unreadable, NoCover, NoTitle, NoArtist, NoAlbum }`。
TypeScript: `export type AttentionReason = "missing-file" | "unreadable" | "no-cover" | "no-title" | "no-artist" | "no-album";`

`needs-attention` 的唯一定义：以下任意一条成立即算需要关注。

1. 文件缺失（`missing-file`）。
2. 文件无法读取，即扫描记录了 `scan_error`（`unreadable`）。
3. 没有封面（`no-cover`）。
4. 标题为空（`no-title`）。
5. 艺术家为空（`no-artist`）。
6. 专辑为空（`no-album`）。

“为空”指 `null` 或空字符串。**只读文件不计入**：它只是在 `TrackHealth.readOnly` 上显示的标志。该口径与 `crates/core` 的 `needs_attention_condition()`（`crates/core/src/library/query.rs`）逐条一致，也对应 UI 规格 §4.1 中 `review` 表示“缺失封面与待复核”。

#### `TrackHealth`
Rust:
```rust
pub struct TrackHealth {
    /// 命中 needs-attention 的原因；空数组表示健康。
    pub reasons: Vec<AttentionReason>,
    /// 文件可读但不可写。只是标志，不计入 needs-attention。
    pub read_only: bool,
}
```
TypeScript:
```ts
export type TrackHealth = { reasons: AttentionReason[]; readOnly: boolean };
```
`needs-attention` 视图、`ViewCounts.needs_attention` 与 `Overview.needs_attention` 都按“`reasons` 非空”计算；`readOnly` 不参与筛选与计数，只在 Inspector 与行内以标志显示。

#### `CoverRef`
Rust:
```rust
pub struct CoverRef {
    pub present: bool,
    /// 内容版本（大小与修改时间的稳定哈希），用于 URL 缓存失效。
    pub version: String,
    pub large_url: Option<String>,
    pub thumb_url: Option<String>,
}
```
TypeScript:
```ts
export type CoverRef = { present: boolean; version: string; largeUrl: string | null; thumbUrl: string | null };
```
`largeUrl` / `thumbUrl` 是 Rust 生成的完整 media URL（含 `v` 参数）；`present = false` 时两者为 `null`。

#### `Picture`
Rust:
```rust
pub struct Picture {
    pub mime: String,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub size_bytes: f64,
    pub large_url: String,
    pub thumb_url: String,
}
```
TypeScript:
```ts
export type Picture = { mime: string; width: number | null; height: number | null; sizeBytes: number; largeUrl: string; thumbUrl: string };
```

#### `AudioInfo`
Rust:
```rust
pub struct AudioInfo {
    pub container: String,
    pub codec: String,
    pub duration_ms: u32,
    pub bitrate_kbps: Option<u32>,
    pub sample_rate_hz: Option<u32>,
    pub channels: Option<u32>,
    pub bit_depth: Option<u32>,
    pub size_bytes: f64,
    pub lossless: bool,
}
```
TypeScript:
```ts
export type AudioInfo = {
  container: string;
  codec: string;
  durationMs: number;
  bitrateKbps: number | null;
  sampleRateHz: number | null;
  channels: number | null;
  bitDepth: number | null;
  sizeBytes: number;
  lossless: boolean;
};
```

#### `TrackDetail`
Rust:
```rust
pub struct TrackDetail {
    pub row: TrackRow,
    /// 完整的标签属性表：规范化键与任意原始键，值一律为多值数组。
    pub tags: BTreeMap<String, Vec<String>>,
    pub audio: AudioInfo,
    pub picture: Option<Picture>,
    /// 仅供显示；任何命令都不接受它作为输入。
    pub path: String,
    pub file_name: String,
    pub writable: bool,
    pub scan_error: Option<String>,
    pub updated_at: f64,
}
```
TypeScript:
```ts
export type TrackDetail = {
  row: TrackRow;
  tags: TagValues;
  audio: AudioInfo;
  picture: Picture | null;
  path: string;
  fileName: string;
  writable: boolean;
  scanError: string | null;
  updatedAt: number;
};
```
规范化键为：`title`、`artist`、`album`、`albumArtist`、`genre`、`year`、`trackNo`、`trackTotal`、`discNo`、`discTotal`、`comment`。其它键按文件里的原始键名保留，前端在 "All tags" 区域原样显示。

#### `TagValues`
Rust: `pub type TagValues = BTreeMap<String, Vec<String>>;`
TypeScript: `export type TagValues = Record<string, string[]>;`

#### `ViewCounts`
Rust:
```rust
pub struct ViewCounts {
    pub all: u32,
    /// 与 TrackHealth.reasons 同口径：任一原因成立即计数，只读文件不计入。
    pub needs_attention: u32,
    pub recent: u32,
}
```
TypeScript:
```ts
export type ViewCounts = { all: number; needsAttention: number; recent: number };
```
`recent` 定义为 `addedAt` 在最近 7 天内的曲目数。`needsAttention` 使用 `TrackHealth.reasons` 的同一口径（缺失文件、不可读、无封面、标题 / 艺术家 / 专辑为空）；只读文件不计入。

#### `Overview`
Rust:
```rust
pub struct Overview {
    pub track_count: u32,
    pub album_count: u32,
    pub artist_count: u32,
    pub total_duration_ms: f64,
    pub by_container: BTreeMap<String, u32>,
    /// 标签键 → 缺失该键的曲目数（问题集合的明细视图）。
    pub missing_fields: BTreeMap<String, u32>,
    /// 与 ViewCounts.needs_attention 同口径。
    pub needs_attention: u32,
    pub root_count: u32,
    pub last_scan_at: Option<f64>,
}
```
TypeScript:
```ts
export type Overview = {
  trackCount: number;
  albumCount: number;
  artistCount: number;
  totalDurationMs: number;
  byContainer: Record<string, number>;
  missingFields: Record<string, number>;
  needsAttention: number;
  rootCount: number;
  lastScanAt: number | null;
};
```

`needsAttention` 与 `ViewCounts.needsAttention` 同口径；`missingFields` 继续给出逐标签键的缺失计数，作为问题集合的明细视图（缺封面可由 `LibraryFilters.hasCover` 单独筛选）。

#### `WorklistSummary`
Rust:
```rust
pub struct WorklistSummary {
    pub id: WorklistId,
    pub name: String,
    pub position: u32,
    pub is_default: bool,
    pub track_count: u32,
    pub total_duration_ms: f64,
    pub needs_attention_count: u32,
}
```
TypeScript:
```ts
export type WorklistSummary = {
  id: WorklistId;
  name: string;
  position: number;
  isDefault: boolean;
  trackCount: number;
  totalDurationMs: number;
  needsAttentionCount: number;
};
```

#### `SelectionTarget`
Rust:
```rust
#[serde(tag = "type", rename_all = "kebab-case", rename_all_fields = "camelCase")]
pub enum SelectionTarget {
    TrackIds { ids: Vec<TrackId> },
    Query { query: Box<LibraryQuery> },
}
```
TypeScript:
```ts
export type SelectionTarget =
  | { type: "track-ids"; ids: TrackId[] }
  | { type: "query"; query: LibraryQuery };
```

#### `SelectionCoverKind`
Rust: `pub enum SelectionCoverKind { Same, Mixed, None }`。
TypeScript: `export type SelectionCoverKind = "same" | "mixed" | "none";`

#### `SelectionCoverSummary`
Rust:
```rust
pub struct SelectionCoverSummary {
    pub kind: SelectionCoverKind,
    pub sample_track_id: Option<TrackId>,
    pub preview_url: Option<String>,
}
```
TypeScript:
```ts
export type SelectionCoverSummary = {
  kind: SelectionCoverKind;
  sampleTrackId: TrackId | null;
  previewUrl: string | null;
};
```

#### `SelectionSharedField`
Rust:
```rust
#[serde(tag = "type", rename_all = "kebab-case", rename_all_fields = "camelCase")]
pub enum SelectionSharedField {
    Same { value: String },
    Empty,
    Mixed,
}
```
TypeScript:
```ts
export type SelectionSharedField =
  | { type: "same"; value: string }
  | { type: "empty" }
  | { type: "mixed" };
```

#### `SelectionSummary`
Rust:
```rust
pub struct SelectionSummary {
    pub count: u32,
    pub total_duration_ms: f64,
    pub by_container: BTreeMap<String, u32>,
    pub cover: SelectionCoverSummary,
    pub shared_fields: BTreeMap<String, SelectionSharedField>,
}
```
TypeScript:
```ts
export type SelectionSummary = {
  count: number;
  totalDurationMs: number;
  byContainer: Record<string, number>;
  cover: SelectionCoverSummary;
  sharedFields: Record<string, SelectionSharedField>;
};
```

#### `DuplicateGroup`
Rust:
```rust
pub struct DuplicateGroup {
    pub key: String,
    pub tracks: Vec<TrackRow>,
}
```
TypeScript:
```ts
export type DuplicateGroup = { key: string; tracks: TrackRow[] };
```

### 3.5 编辑

#### `EditRequest`
Rust:
```rust
pub struct EditRequest {
    pub track_ids: Vec<TrackId>,
    pub fields: Vec<FieldChange>,
    pub cover: Option<CoverEdit>,
    /// 未提供时默认按 `"ui-single"` 记录（Agent / MCP 工具调用在后端显式覆写）。
    pub source: Option<EditSource>,
}
```
TypeScript:
```ts
export type EditRequest = {
  trackIds: TrackId[];
  fields: FieldChange[];
  cover: CoverEdit | null;
  source?: EditSource | null;
};
```
空 `fields` 且 `cover = null` 的请求报 `invalid-argument`。一次请求最多 10,000 个曲目。

#### `FieldChange`
Rust:
```rust
pub struct FieldChange {
    /// 规范化键或任意原始键。
    pub key: String,
    pub action: FieldAction,
}
```
TypeScript:
```ts
export type FieldChange = { key: string; action: FieldAction };
```

#### `FieldAction`
Rust:
```rust
#[serde(tag = "type", rename_all = "kebab-case", rename_all_fields = "camelCase")]
pub enum FieldAction {
    Set { values: Vec<String> },
    Clear,
    Add { values: Vec<String> },
    Remove { values: Vec<String> },
}
```
TypeScript:
```ts
export type FieldAction =
  | { type: "set"; values: string[] }
  | { type: "clear" }
  | { type: "add"; values: string[] }
  | { type: "remove"; values: string[] };
```
`set` 用给定数组整体替换该键；`clear` 删除该键全部值；`add` 追加不重复的值；`remove` 删除给定值。空数组的 `set` 等价于 `clear`。

#### `CoverEdit`
Rust:
```rust
#[serde(tag = "type", rename_all = "kebab-case", rename_all_fields = "camelCase")]
pub enum CoverEdit {
    /// 用户在文件对话框中选择的图片路径；Rust 校验扩展名、大小（≤ 20 MiB）与图片可解码。
    File { path: String },
    /// 从另一个曲目的内嵌封面复制。
    CopyFrom { track_id: TrackId },
    Remove,
}
```
TypeScript:
```ts
export type CoverEdit =
  | { type: "file"; path: string }
  | { type: "copy-from"; trackId: TrackId }
  | { type: "remove" };
```

#### `CoverRequest`
Rust:
```rust
pub struct CoverRequest {
    pub track_ids: Vec<TrackId>,
    pub cover: CoverEdit,
    /// 未提供时默认按 `"ui-single"` 记录。
    pub source: Option<EditSource>,
}
```
TypeScript:
```ts
export type CoverRequest = {
  trackIds: TrackId[];
  cover: CoverEdit;
  source?: EditSource | null;
};
```

#### `EditResult`
Rust:
```rust
pub struct EditResult {
    /// 至少有一个文件发生变化时才存在。
    pub batch_id: Option<BatchId>,
    pub changed_track_count: u32,
    pub changed_field_count: u32,
    pub cover_changed: bool,
    /// 与请求中的 `trackIds` 同序；每个曲目一项。
    pub tracks: Vec<TrackEditOutcome>,
}
```
TypeScript:
```ts
export type EditResult = {
  batchId: BatchId | null;
  changedTrackCount: number;
  changedFieldCount: number;
  coverChanged: boolean;
  tracks: TrackEditOutcome[];
};
```

#### `TrackEditOutcome`
Rust:
```rust
pub struct TrackEditOutcome {
    pub track_id: TrackId,
    pub changed_keys: Vec<String>,
    pub unsaved: Vec<UnsavedField>,
    pub cover_changed: bool,
    /// 该文件的整体失败（只读、无法替换等）；不影响其它文件。
    pub error: Option<AppError>,
}
```
TypeScript:
```ts
export type TrackEditOutcome = {
  trackId: TrackId;
  changedKeys: string[];
  unsaved: UnsavedField[];
  coverChanged: boolean;
  error: AppError | null;
};
```

#### `UnsavedField`
Rust:
```rust
pub struct UnsavedField {
    pub key: String,
    pub reason: UnsavedReason,
}
```
TypeScript:
```ts
export type UnsavedField = { key: string; reason: UnsavedReason };
```

#### `UnsavedReason`
Rust: `pub enum UnsavedReason { ReadOnly, FormatUnsupported, ReadBackMismatch, ValueRejected }`。
TypeScript: `export type UnsavedReason = "read-only" | "format-unsupported" | "read-back-mismatch" | "value-rejected";`

#### `UndoResult`
Rust:
```rust
pub struct UndoResult {
    pub batch_id: BatchId,
    pub tracks: Vec<TrackUndoOutcome>,
}
```
TypeScript:
```ts
export type UndoResult = { batchId: BatchId; tracks: TrackUndoOutcome[] };
```

#### `TrackUndoOutcome`
Rust:
```rust
pub struct TrackUndoOutcome {
    pub track_id: TrackId,
    pub restored: bool,
    pub unsaved: Vec<UnsavedField>,
    pub error: Option<AppError>,
}
```
TypeScript:
```ts
export type TrackUndoOutcome = { trackId: TrackId; restored: boolean; unsaved: UnsavedField[]; error: AppError | null };
```

#### `EditSource`
Rust: `pub enum EditSource { UiSingle, UiBatch, Agent, Mcp }`。
TypeScript: `export type EditSource = "ui-single" | "ui-batch" | "agent" | "mcp";`

#### `FieldDiff`
Rust:
```rust
pub struct FieldDiff {
    pub key: String,
    pub before: Vec<String>,
    pub after: Vec<String>,
}
```
TypeScript:
```ts
export type FieldDiff = { key: string; before: string[]; after: string[] };
```

#### `EditBatchTrackDiff`
Rust:
```rust
pub struct EditBatchTrackDiff {
    pub track_id: TrackId,
    pub file_name: String,
    pub title: Option<String>,
    pub diffs: Vec<FieldDiff>,
    pub cover_changed: bool,
}
```
TypeScript:
```ts
export type EditBatchTrackDiff = {
  trackId: TrackId;
  fileName: string;
  title: string | null;
  diffs: FieldDiff[];
  coverChanged: boolean;
};
```

#### `EditBatchDiff`
Rust:
```rust
pub struct EditBatchDiff {
    pub batch_id: BatchId,
    pub tracks: Vec<EditBatchTrackDiff>,
}
```
TypeScript:
```ts
export type EditBatchDiff = { batchId: BatchId; tracks: EditBatchTrackDiff[] };
```

#### `BatchCaseMode`
Rust: `pub enum BatchCaseMode { Title, Upper, Lower }`。
TypeScript: `export type BatchCaseMode = "title" | "upper" | "lower";`

#### `BatchRule`
Rust:
```rust
#[serde(tag = "type", rename_all = "kebab-case", rename_all_fields = "camelCase")]
pub enum BatchRule {
    AutoNumber {
        start: u32,
        pad_width: u32,
        write_total: bool,
        reset_per_disc: bool,
    },
    FindReplace {
        fields: Vec<String>,
        pattern: String,
        replacement: String,
        regex: bool,
        case_sensitive: bool,
    },
    TextClean {
        fields: Vec<String>,
        trim: bool,
        case_mode: Option<BatchCaseMode>,
    },
    FilenameToTags {
        template: String,
    },
}
```
TypeScript:
```ts
export type BatchRule =
  | { type: "auto-number"; start: number; padWidth: number; writeTotal: boolean; resetPerDisc: boolean }
  | { type: "find-replace"; fields: string[]; pattern: string; replacement: string; regex: boolean; caseSensitive: boolean }
  | { type: "text-clean"; fields: string[]; trim: boolean; caseMode: BatchCaseMode | null }
  | { type: "filename-to-tags"; template: string };
```

#### `BatchEditRequest`
Rust:
```rust
pub struct BatchEditRequest {
    pub worklist_id: WorklistId,
    pub track_ids: Vec<TrackId>,
    pub fields: Vec<FieldChange>,
    pub cover: Option<CoverEdit>,
    pub rules: Vec<BatchRule>,
}
```
TypeScript:
```ts
export type BatchEditRequest = {
  worklistId: WorklistId;
  trackIds: TrackId[];
  fields: FieldChange[];
  cover: CoverEdit | null;
  rules: BatchRule[];
};
```

#### `BatchEditWarningKind`
Rust: `pub enum BatchEditWarningKind { ReadOnly, Missing, WmaMultiValue, CueCoverUnsupported, FilenameNoMatch }`。
TypeScript: `export type BatchEditWarningKind = "read-only" | "missing" | "wma-multi-value" | "cue-cover-unsupported" | "filename-no-match";`

#### `BatchEditWarning`
Rust:
```rust
pub struct BatchEditWarning {
    pub track_id: TrackId,
    pub kind: BatchEditWarningKind,
    pub field: Option<String>,
}
```
TypeScript:
```ts
export type BatchEditWarning = {
  trackId: TrackId;
  kind: BatchEditWarningKind;
  field: string | null;
};
```

#### `BatchEditTrackPreview`
Rust:
```rust
pub struct BatchEditTrackPreview {
    pub track_id: TrackId,
    pub title: Option<String>,
    pub file_name: String,
    pub diffs: Vec<FieldDiff>,
    pub cover_changed: bool,
    pub changed: bool,
    pub warnings: Vec<BatchEditWarningKind>,
}
```
TypeScript:
```ts
export type BatchEditTrackPreview = {
  trackId: TrackId;
  title: string | null;
  fileName: string;
  diffs: FieldDiff[];
  coverChanged: boolean;
  changed: boolean;
  warnings: BatchEditWarningKind[];
};
```

#### `BatchEditPreview`
Rust:
```rust
pub struct BatchEditPreview {
    pub total_count: u32,
    pub changed_count: u32,
    pub tracks: Vec<BatchEditTrackPreview>,
    pub warnings: Vec<BatchEditWarning>,
}
```
TypeScript:
```ts
export type BatchEditPreview = {
  totalCount: number;
  changedCount: number;
  tracks: BatchEditTrackPreview[];
  warnings: BatchEditWarning[];
};
```

#### `OrganizeRequest`
Rust:
```rust
pub struct OrganizeRequest {
    pub track_ids: Vec<TrackId>,
    pub base_dir: String,
    pub template: String,
    pub illegal_char_replacement: String,
}
```
TypeScript:
```ts
export type OrganizeRequest = {
  trackIds: TrackId[];
  baseDir: string;
  template: string;
  illegalCharReplacement: string;
};
```

#### `OrganizeItemStatus`
Rust: `pub enum OrganizeItemStatus { Ready, Unchanged, Collision, Traversal, Missing, ReadOnly, SkippedCue }`。
TypeScript: `export type OrganizeItemStatus = "ready" | "unchanged" | "collision" | "traversal" | "missing" | "read-only" | "skipped-cue";`

#### `OrganizePreviewItem`
Rust:
```rust
pub struct OrganizePreviewItem {
    pub track_id: TrackId,
    pub title: Option<String>,
    pub before_path: String,
    pub after_path: Option<String>,
    pub status: OrganizeItemStatus,
}
```
TypeScript:
```ts
export type OrganizePreviewItem = {
  trackId: TrackId;
  title: string | null;
  beforePath: string;
  afterPath: string | null;
  status: OrganizeItemStatus;
};
```

#### `OrganizePreview`
Rust:
```rust
pub struct OrganizePreview {
    pub items: Vec<OrganizePreviewItem>,
    pub ready_count: u32,
    pub unchanged_count: u32,
    pub conflict_count: u32,
    pub skipped_count: u32,
    pub has_blocking_errors: bool,
}
```
TypeScript:
```ts
export type OrganizePreview = {
  items: OrganizePreviewItem[];
  readyCount: number;
  unchangedCount: number;
  conflictCount: number;
  skippedCount: number;
  hasBlockingErrors: boolean;
};
```

### 3.6 播放

#### `PlayableInfo`
Rust:
```rust
pub struct PlayableInfo {
    pub track_id: TrackId,
    pub container: String,
    pub codec: String,
    /// 容器的浏览器 MIME；无法映射时为 `None`。
    pub mime: Option<String>,
    /// 直接播放的 media URL；不可直接播放时为 `None`。
    pub direct_url: Option<String>,
    /// 播放缓存的 media URL；`unplayable` 非空时为 `None`。
    pub transcode_url: Option<String>,
    pub duration_ms: u32,
    /// 任何路径都无法播放的原因；`None` 表示至少有一条路径可用。
    pub unplayable: Option<AppError>,
}
```
TypeScript:
```ts
export type PlayableInfo = {
  trackId: TrackId;
  container: string;
  codec: string;
  mime: string | null;
  directUrl: string | null;
  transcodeUrl: string | null;
  durationMs: number;
  unplayable: AppError | null;
};
```
`unplayable = null` 时的前端选择逻辑：`mime` 非空且 `HTMLAudioElement.canPlayType(mime)` 非空时用 `directUrl`；否则用 `transcodeUrl`。`directUrl` 播放报错时回退到 `transcodeUrl`。`unplayable` 非空时两个 URL 都为 `null`，界面直接显示不可播放状态，不再尝试加载：

- 文件缺失或不可读：`media-unavailable`，`params.reason` 为 `missing` 或 `unreadable`。
- 容器没有任何可播放路径：`unplayable-format`。FFmpeg 9.0.2 没有 DSDIFF demuxer，`.dff` 只能由 TagLib 读出标签与音频属性，永远不能转码或经 ffmpeg 回退播放。

随包 FFmpeg 9.0.2 含 TTA 与 Shorten 解码器，这两种容器仍按普通曲目经 `/transcoded` 播放，不属于 `unplayable-format`。本类型不包含任何文件系统路径。

#### `Preset`
Rust:
```rust
pub struct Preset {
    pub id: String,
    pub container: String,
    pub codec: String,
    pub extension: String,
    pub bitrate_kbps: Option<u32>,
    pub variable_bitrate: bool,
    pub lossless: bool,
}
```
TypeScript:
```ts
export type Preset = {
  id: string;
  container: string;
  codec: string;
  extension: string;
  bitrateKbps: number | null;
  variableBitrate: boolean;
  lossless: boolean;
};
```
预设 ID 固定为七个，与 `mm-media` 的 `Preset::id()` 和 Agent 工具的 `transcode` 完全一致：`mp3-cbr-320`、`mp3-vbr-0`、`aac-256`、`alac`、`flac`、`opus-160`、`wav`。`wav` 保持源文件的位深（16 或 24 位，绝不向上转换到更高位深），所以没有按位深拆成两个预设。显示名由 Paraglide 按 ID 给出。预设描述的字段取值：`wav` 的容器是 `wav`，编码是 `pcm`，`bitrateKbps` 为空，`variableBitrate` 为假，`lossless` 为真；`opus-160` 的容器是 `ogg`，编码是 `opus`，扩展名是 `opus`（与 `mm-media` 的 `Preset::extension()` 一致）；其余预设的扩展名与 `mm-media` 一致。

#### `TranscodeRequest`
Rust:
```rust
pub struct TranscodeRequest {
    pub track_ids: Vec<TrackId>,
    /// `Preset::id` 之一。
    pub preset_id: String,
    /// 用户选择的输出目录；`None` 表示源文件同级的 `transcoded/<preset>/`。
    pub output_dir: Option<String>,
}
```
TypeScript:
```ts
export type TranscodeRequest = { trackIds: TrackId[]; presetId: string; outputDir: string | null };
```
输出文件已存在时该文件失败（`FileErrorCode::OutputExists`），绝不覆盖。

#### `CacheStatus`
Rust:
```rust
pub struct CacheStatus {
    pub bytes: f64,
    pub files: u32,
    pub limit_bytes: Option<f64>,
}
```
TypeScript:
```ts
export type CacheStatus = { bytes: number; files: number; limitBytes: number | null };
```

### 3.7 导入、整理与转码结果

#### `FileErrorCode`
Rust: `pub enum FileErrorCode { Unreadable, UnsupportedFormat, WriteFailed, ReadBackMismatch, FfprobeFailed, OutputExists, TranscodeFailed, PermissionDenied, Missing }`。
TypeScript: `export type FileErrorCode = "unreadable" | "unsupported-format" | "write-failed" | "read-back-mismatch" | "ffprobe-failed" | "output-exists" | "transcode-failed" | "permission-denied" | "missing";`

#### `FileError`
Rust:
```rust
pub struct FileError {
    pub path: String,
    pub code: FileErrorCode,
    /// 底层技术原文，只在“详细信息”披露区显示。
    pub detail: Option<String>,
}
```
TypeScript:
```ts
export type FileError = { path: string; code: FileErrorCode; detail: string | null };
```

#### `ImportResult`
Rust:
```rust
pub struct ImportResult {
    pub added: u32,
    pub updated: u32,
    pub skipped: u32,
    pub missing: u32,
    pub failed: u32,
    /// 最多返回 100 条。
    pub errors: Vec<FileError>,
}
```
TypeScript:
```ts
export type ImportResult = {
  added: number;
  updated: number;
  skipped: number;
  missing: number;
  failed: number;
  errors: FileError[];
};
```

#### `OrganizeResult`
Rust:
```rust
pub struct OrganizeResult {
    pub moved: u32,
    pub skipped: u32,
    pub failed: u32,
    /// 最多返回 100 条。
    pub errors: Vec<FileError>,
}
```
TypeScript:
```ts
export type OrganizeResult = {
  moved: number;
  skipped: number;
  failed: number;
  errors: FileError[];
};
```

#### `TranscodeResult`
Rust:
```rust
pub struct TranscodeResult {
    pub succeeded: u32,
    pub failed: u32,
    pub output_dir: Option<String>,
    /// 最多返回 1000 条。
    pub outputs: Vec<String>,
    /// 最多返回 100 条。
    pub errors: Vec<FileError>,
}
```
TypeScript:
```ts
export type TranscodeResult = {
  succeeded: number;
  failed: number;
  outputDir: string | null;
  outputs: string[];
  errors: FileError[];
};
```

### 3.8 设置

#### `LayoutSettings`
Rust:
```rust
pub struct LayoutSettings {
    pub ai_open: bool,
    /// 320–680 之间（默认 380）；越界时钳制。
    pub ai_width: u32,
    pub properties_open: bool,
    /// 148–380 之间（默认 192）；越界时钳制。
    pub properties_height: u32,
}
```
TypeScript:
```ts
export type LayoutSettings = {
  aiOpen: boolean;
  aiWidth: number;
  propertiesOpen: boolean;
  propertiesHeight: number;
};
```
`aiWidth`（320–680）与 `propertiesHeight`（148–380）的钳制在 Rust 与前端两侧都做，以 Rust 返回值为准。

#### `LibrarySettings`
Rust:
```rust
pub struct LibrarySettings {
    pub columns: Vec<ColumnId>,
    pub column_widths: BTreeMap<ColumnId, u32>,
}
```
TypeScript:
```ts
export type LibrarySettings = {
  columns: ColumnId[];
  columnWidths: Partial<Record<ColumnId, number>>;
};
```
设置里保存可见列顺序与列宽；列宽在 Rust 侧按 `[80, 640]` 钳制。

#### `PlaybackSettings`
Rust:
```rust
pub struct PlaybackSettings {
    /// 0.0–1.0。
    pub volume: f64,
    /// 直接播放失败时是否自动使用 `/transcoded/{id}`。
    pub transcode_fallback: bool,
    pub cache_limit_bytes: Option<f64>,
}
```
TypeScript:
```ts
export type PlaybackSettings = { volume: number; transcodeFallback: boolean; cacheLimitBytes: number | null };
```

#### `StartupSettings`
Rust:
```rust
pub struct StartupSettings {
    pub restore_workspace: bool,
}
```
TypeScript:
```ts
export type StartupSettings = { restoreWorkspace: boolean };
```

#### `LogLevel`
Rust:
```rust
#[derive(Default)]
pub enum LogLevel {
    #[default]
    Info,
    Debug,
}
```
TypeScript: `export type LogLevel = "info" | "debug";`

#### `DiagnosticSettings`
Rust:
```rust
#[derive(Default)]
pub struct DiagnosticSettings {
    pub log_level: LogLevel,
}
```
TypeScript:
```ts
export type DiagnosticSettings = { logLevel: LogLevel };
```

#### `Settings`
Rust:
```rust
pub struct Settings {
    pub locale: Locale,
    pub theme: ThemePreference,
    pub layout: LayoutSettings,
    pub library: LibrarySettings,
    pub playback: PlaybackSettings,
    pub startup: StartupSettings,
    #[serde(default)]
    pub diagnostics: DiagnosticSettings,
}
```
TypeScript:
```ts
export type Settings = {
  locale: Locale;
  theme: ThemePreference;
  layout: LayoutSettings;
  library: LibrarySettings;
  playback: PlaybackSettings;
  startup: StartupSettings;
  diagnostics?: DiagnosticSettings;
};
```
禁用技能列表与播放队列一样属于内部设置行，不属于本公开 DTO。

#### `SettingsPatch`
Rust:
```rust
pub struct SettingsPatch {
    pub locale: Option<Locale>,
    pub theme: Option<ThemePreference>,
    pub layout: Option<LayoutSettings>,
    pub library: Option<LibrarySettings>,
    pub playback: Option<PlaybackSettings>,
    pub startup: Option<StartupSettings>,
    pub diagnostics: Option<DiagnosticSettings>,
}
```
TypeScript:
```ts
export type SettingsPatch = {
  locale?: Locale | null;
  theme?: ThemePreference | null;
  layout?: LayoutSettings | null;
  library?: LibrarySettings | null;
  playback?: PlaybackSettings | null;
  startup?: StartupSettings | null;
  diagnostics?: DiagnosticSettings | null;
};
```

### 3.9 供应商与模型

#### `ProviderProtocol`
Rust: `pub enum ProviderProtocol { OpenaiResponses, OpenaiChat, Anthropic }`；变体名按 §2.1 的缩写规则写，serde 的 kebab-case 才会给出 `openai-*`（`OpenAiResponses` 会变成 `open-ai-responses`）。
TypeScript: `export type ProviderProtocol = "openai-responses" | "openai-chat" | "anthropic";`

#### `Provider`
Rust:
```rust
pub struct Provider {
    pub id: ProviderId,
    pub name: String,
    pub protocol: ProviderProtocol,
    /// OpenAI 协议包含 `/v1`；Anthropic 不含。必须为 https，只有回环地址允许 http。
    pub base_url: Option<String>,
    pub default_model: String,
    pub options: BTreeMap<String, String>,
    pub key_configured: bool,
    /// 密钥末四位；未配置时为 `None`。永远不返回完整密钥。
    pub key_last4: Option<String>,
    pub created_at: f64,
    pub enabled: bool,
    pub is_default: bool,
    pub visible_models: Vec<String>,
    /// 本地回环端点（127.0.0.1 / localhost / [::1]）可免密运行，此时为 `false`。
    pub requires_key: bool,
}
```
TypeScript:
```ts
export type Provider = {
  id: ProviderId;
  name: string;
  protocol: ProviderProtocol;
  baseUrl: string | null;
  defaultModel: string;
  options: Record<string, string>;
  keyConfigured: boolean;
  keyLast4: string | null;
  createdAt: number;
  enabled: boolean;
  isDefault: boolean;
  visibleModels: string[];
  requiresKey: boolean;
};
```

#### `ProviderInput`
Rust:
```rust
pub struct ProviderInput {
    /// `None` 表示新建。
    pub id: Option<ProviderId>,
    pub name: String,
    pub protocol: ProviderProtocol,
    pub base_url: Option<String>,
    pub default_model: String,
    pub options: BTreeMap<String, String>,
    pub enabled: bool,
    pub is_default: bool,
    pub visible_models: Vec<String>,
}
```
TypeScript:
```ts
export type ProviderInput = {
  id: ProviderId | null;
  name: string;
  protocol: ProviderProtocol;
  baseUrl: string | null;
  defaultModel: string;
  options: Record<string, string>;
  enabled: boolean;
  isDefault: boolean;
  visibleModels: string[];
};
```

#### `ConnectionTest`
Rust:
```rust
pub struct ConnectionTest {
    pub ok: bool,
    pub latency_ms: Option<u32>,
    /// 失败原因；`ok = true` 时为 `None`。
    pub error: Option<AppError>,
}
```
TypeScript:
```ts
export type ConnectionTest = { ok: boolean; latencyMs: number | null; error: AppError | null };
```
连接测试失败是预期结果，不是命令错误；只有 provider 不存在或未配置密钥才让命令失败。

#### `ModelOption`
Rust:
```rust
pub struct ModelOption {
    pub id: String,
    pub name: Option<String>,
}
```
TypeScript:
```ts
export type ModelOption = { id: string; name: string | null };
```

#### `ModelList`
Rust:
```rust
pub struct ModelList {
    /// 来源端是否提供模型列表端点。
    pub supported: bool,
    pub models: Vec<ModelOption>,
}
```
TypeScript:
```ts
export type ModelList = { supported: boolean; models: ModelOption[] };
```

#### `ProviderPreset`
Rust:
```rust
pub struct ProviderPreset {
    pub id: String,
    pub name: String,
    pub protocol: ProviderProtocol,
    pub base_url: Option<String>,
    pub default_model: String,
    pub description: String,
}
```
TypeScript:
```ts
export type ProviderPreset = {
  id: string;
  name: string;
  protocol: ProviderProtocol;
  baseUrl: string | null;
  defaultModel: string;
  description: string;
};
```

### 3.10 Agent 与会话

#### `Conversation`
Rust:
```rust
pub struct Conversation {
    pub id: ConversationId,
    /// 首次发送用户消息前为 `None`；前端显示自己的“新会话”文案。
    pub title: Option<String>,
    pub provider_id: ProviderId,
    /// 读取时从 providers 表联查的显示名；供应商已删除时为 `None`。
    pub provider_name: Option<String>,
    pub model: String,
    /// 关联的默认或最近上下文工作列表；未绑定时为 `None`。
    pub worklist_id: Option<WorklistId>,
    pub created_at: f64,
    pub updated_at: f64,
    pub message_count: u32,
}
```
TypeScript:
```ts
export type Conversation = {
  id: ConversationId;
  title: string | null;
  providerId: ProviderId;
  providerName: string | null;
  model: string;
  worklistId: WorklistId | null;
  createdAt: number;
  updatedAt: number;
  messageCount: number;
};
```
`provider_name` 只在读取时联查，不落库；因此供应商改名后会话头部显示新名字，删除后显示“供应商已删除”的 Paraglide 文案（`null`）。Agent 头部因此不需要再调用 `providers_list` 才能渲染。

#### `CompactionState`
Rust: `pub enum CompactionState { Idle, Running, Completed, Failed }`。
TypeScript: `export type CompactionState = "idle" | "running" | "completed" | "failed";`

#### `CompactionStatus`
Rust:
```rust
pub struct CompactionStatus {
    pub state: CompactionState,
    pub context_tokens: Option<u32>,
    pub context_limit: Option<u32>,
    pub summarized_messages: Option<u32>,
    pub error: Option<AppError>,
}
```
TypeScript:
```ts
export type CompactionStatus = {
  state: CompactionState;
  contextTokens: number | null;
  contextLimit: number | null;
  summarizedMessages: number | null;
  error: AppError | null;
};
```
未知模型上下文上限时 `contextTokens` / `contextLimit` 为 `null`，前端只显示状态，不显示百分比。

#### `ConversationStatus`
Rust:
```rust
pub struct ConversationStatus {
    pub running: bool,
    pub run_id: Option<String>,
    pub compaction: CompactionStatus,
    pub message_count: u32,
}
```
TypeScript:
```ts
export type ConversationStatus = { running: boolean; runId: string | null; compaction: CompactionStatus; messageCount: number };
```

#### `ToolStatus`
Rust: `pub enum ToolStatus { Queued, Running, Completed, Failed, Cancelled }`。
TypeScript: `export type ToolStatus = "queued" | "running" | "completed" | "failed" | "cancelled";`

#### `ToolResultView`
Rust:
```rust
pub struct ToolResultView {
    pub is_error: bool,
    /// 结果文本的前 8,000 字符；不是界面文案。
    pub preview: String,
    pub truncated: bool,
    /// 原始结果字节数。
    pub bytes: u32,
    /// 适配层在结果 JSON 里发现 `total` 或 `count` 时的值；否则为 `None`。
    pub count: Option<u32>,
}
```
TypeScript:
```ts
export type ToolResultView = { isError: boolean; preview: string; truncated: boolean; bytes: number; count: number | null };
```

#### `ToolCallView`
Rust:
```rust
pub struct ToolCallView {
    /// 模型开始流式生成参数时可能还没有调用 ID。
    pub tool_call_id: Option<String>,
    pub name: String,
    pub status: ToolStatus,
    /// 入参 JSON 的前 2,000 字符。
    pub input_preview: Option<String>,
    pub result: Option<ToolResultView>,
    pub started_at: Option<f64>,
    pub duration_ms: Option<u32>,
    /// 写工具结果里带批次 ID 时填充。
    pub undo_batch_id: Option<BatchId>,
}
```
TypeScript:
```ts
export type ToolCallView = {
  toolCallId: string | null;
  name: string;
  status: ToolStatus;
  inputPreview: string | null;
  result: ToolResultView | null;
  startedAt: number | null;
  durationMs: number | null;
  undoBatchId: BatchId | null;
};
```

#### `Usage`
Rust:
```rust
pub struct Usage {
    pub input_tokens: Option<u32>,
    pub output_tokens: Option<u32>,
}
```
TypeScript:
```ts
export type Usage = { inputTokens: number | null; outputTokens: number | null };
```

#### `RunOutcome`
Rust: `pub enum RunOutcome { Completed, Cancelled, Failed }`。
TypeScript: `export type RunOutcome = "completed" | "cancelled" | "failed";`

#### `MessageRole`
Rust: `pub enum MessageRole { User, Assistant }`。
TypeScript: `export type MessageRole = "user" | "assistant";`

#### `MessageStatus`
Rust: `pub enum MessageStatus { Complete, Cancelled, Failed }`。
TypeScript: `export type MessageStatus = "complete" | "cancelled" | "failed";`

#### `StoredMessage`
Rust:
```rust
pub struct StoredMessage {
    pub id: MessageId,
    pub conversation_id: ConversationId,
    pub role: MessageRole,
    pub created_at: f64,
    /// 助手消息的可见文本；用户消息为原文。
    pub text: String,
    pub reasoning: Option<String>,
    pub tools: Vec<ToolCallView>,
    pub usage: Option<Usage>,
    pub status: MessageStatus,
    pub error: Option<AppError>,
}
```
TypeScript:
```ts
export type StoredMessage = {
  id: MessageId;
  conversationId: ConversationId;
  role: MessageRole;
  createdAt: number;
  text: string;
  reasoning: string | null;
  tools: ToolCallView[];
  usage: Usage | null;
  status: MessageStatus;
  error: AppError | null;
};
```
这是渲染模型，不是 rig 的 `Message` 存储格式；由 `mm-core` 的会话层从 rig 消息派生。

#### `MessagePage`
Rust:
```rust
pub struct MessagePage {
    /// 按时间正序。
    pub items: Vec<StoredMessage>,
    pub has_more: bool,
    pub next_before: Option<MessageId>,
}
```
TypeScript:
```ts
export type MessagePage = { items: StoredMessage[]; hasMore: boolean; nextBefore: MessageId | null };
```

#### `SendReceipt`
Rust:
```rust
pub struct SendReceipt {
    pub run_id: String,
    pub conversation_id: ConversationId,
    pub user_message: StoredMessage,
}
```
TypeScript:
```ts
export type SendReceipt = { runId: string; conversationId: ConversationId; userMessage: StoredMessage };
```

#### `SelectedTracks`
Rust:
```rust
pub struct SelectedTracks {
    /// 选中曲目的 id，按选择顺序，最多 200 个；超出的部分被截掉。
    pub ids: Vec<TrackId>,
    /// 选中曲目的总数。大于 `ids` 的长度时说明 `ids` 被截断，Agent 不得假设它列出了全部。
    pub total: u32,
}
```
TypeScript:
```ts
export type SelectedTracks = { ids: TrackId[]; total: number };
```
曲目选择（单选、多选或“选中全部匹配”）统一通过 `selectedTracks` 传递：前 200 个 id 加上总数。

#### `AgentContext`
Rust:
```rust
pub struct AgentContext {
    pub worklist_id: Option<WorklistId>,
    pub worklist_name: Option<String>,
    pub selected_tracks: Option<SelectedTracks>,
}
```
TypeScript:
```ts
export type AgentContext = {
  worklistId: WorklistId | null;
  worklistName: string | null;
  selectedTracks: SelectedTracks | null;
};
```
`message_send` 在 `ids` 超过 200 个、含重复，或 `total` 小于 `ids` 的长度时返回 `invalid-argument`（`field` 为 `context.selectedTracks`）。

#### `SlashCommand`
Rust:
```rust
pub struct SlashCommand {
    pub name: String,
    /// skill 的 description 原文。
    pub description: String,
    pub source: SkillSource,
}
```
TypeScript:
```ts
export type SlashCommand = { name: string; description: string; source: SkillSource };
```

#### `AgentStreamKind`
Rust:
```rust
#[serde(tag = "type", rename_all = "kebab-case", rename_all_fields = "camelCase")]
pub enum AgentStreamKind {
    RunStarted { assistant_message_id: MessageId },
    TextDelta { text: String },
    ReasoningDelta { text: String },
    Tool { tool: ToolCallView },
    Usage { usage: Usage },
    Compaction { status: CompactionStatus },
    Error { error: AppError },
    RunFinished { outcome: RunOutcome, assistant_message: StoredMessage },
}
```
TypeScript:
```ts
export type AgentStreamKind =
  | { type: "run-started"; assistantMessageId: MessageId }
  | { type: "text-delta"; text: string }
  | { type: "reasoning-delta"; text: string }
  | { type: "tool"; tool: ToolCallView }
  | { type: "usage"; usage: Usage }
  | { type: "compaction"; status: CompactionStatus }
  | { type: "error"; error: AppError }
  | { type: "run-finished"; outcome: RunOutcome; assistantMessage: StoredMessage };
```

#### `AgentStreamItem`
Rust:
```rust
pub struct AgentStreamItem {
    pub run_id: String,
    /// 每个 run 内单调递增，从 0 开始。
    pub seq: u32,
    pub kind: AgentStreamKind,
}
```
TypeScript:
```ts
export type AgentStreamItem = { runId: string; seq: number; kind: AgentStreamKind };
```

#### `AgentEvent`
Frontend-only: 这是前端 reducer 的展示模型，不是 wire 类型；Rust 不导出它。
Rust: 无。由 `AgentStreamItem` 与 `StoredMessage` 归约得到。
TypeScript:
```ts
export type AgentEvent =
  | { type: "text"; id: string; content: string; streaming: boolean }
  | { type: "reasoning"; id: string; content: string }
  | AgentToolEvent
  | { type: "usage"; usage: Usage }
  | { type: "compaction"; status: CompactionStatus }
  | { type: "error"; id: string; error: AppError }
  | { type: "run-finished"; outcome: RunOutcome };
```
`run-started` 不产生可见的 `AgentEvent` 成员；reducer 用它建立消息容器并记住 `assistantMessageId`。

#### `AgentToolEvent`
Frontend-only: 工具卡片的展示模型。
Rust: 无。由 `ToolCallView` 映射得到。
TypeScript:
```ts
export type AgentToolEvent = {
  type: "tool";
  id: string;
  toolCallId: string | null;
  name: string;
  status: ToolStatus;
  inputPreview: string | null;
  result: ToolResultView | null;
  durationMs: number | null;
  undoBatchId: BatchId | null;
};
```

**从 `crates/agent::AgentEvent` 派生的规则（必须逐条实现）：**

| crates/agent 事件 | wire 动作 | 前端 `AgentEvent` | 说明 |
|---|---|---|---|
| （命令接受） | `run-started` | 新建助手消息项，`streaming = true` | 携带 `assistantMessageId` |
| `TextDelta { text }` | `text-delta` | 追加到当前 `text` 项 | 同一 run 内只有一个助手文本项 |
| `ReasoningDelta { text }` | `reasoning-delta` | 追加到 `reasoning` 项 | 协议不提供推理时整场缺失 |
| `ToolCallStarted { name }` | `tool`，`status = "running"`，`toolCallId = null`，`startedAt` = 收到时刻 | 新建 `AgentToolEvent` | 这是唯一在**执行前**到达的工具事件（参数仍在流式生成），因此 running 状态与开始时间都由它建立 |
| `ToolCall { id, name, input }` | `tool`，保持 `status = "running"`，填 `toolCallId` 与 `inputPreview` | 按 `(name, 到达顺序)` FIFO 匹配尚未有 `toolCallId` 的项；找不到时新建一项 | 它**不是**开始信号：`crates/agent` 在一轮工具全部执行完、结果之前才发它（见 crates/agent 的 `ToolCall` 注释），只用来补 ID 与入参 |
| `ToolResult { id, name, output, isError }` | `tool`，`status = "completed"` / `"failed"`，填 `result`、`durationMs`、`undoBatchId` | 按 `toolCallId` 更新同一项 | `durationMs` = 收到 `ToolResult` 的单调时钟 − 该项 `startedAt`（即从 `ToolCallStarted` 起算），包含真实执行时间 |
| `Usage { inputTokens, outputTokens }` | `usage` | 更新当前消息的用量 | 一轮模型调用一条 |
| （压缩开始/结束） | `compaction` | 更新压缩状态 | 由会话层产生 |
| （run 终止且仍有未完成的工具项） | 对每个未完成项发送 `tool`，`status = "cancelled"` | 标记取消 | 在 `run-finished` 之前逐条发送 |
| （run 终止） | `run-finished` | 关闭 `streaming`，写入最终 `StoredMessage` | `outcome`：`completed` / `cancelled` / `failed` |
| （provider / 网络 / 内部错误） | `error` | 新建错误项 | 随后仍有 `run-finished` |

补充规则：

- 未带 `toolCallId` 的项按 `(name, 到达顺序)` 的 FIFO 与 `ToolCall` 配对；同一轮两个同名并发调用也能正确配对。run 结束时仍未配对或仍未完成的项标记为 `cancelled`。
- rig 在整批工具执行完之后才输出 `ToolCall` 与 `ToolResult`（两者几乎同时到达），所以界面在工具执行期间看到的是由 `ToolCallStarted` 建立的 `running` 项；参数摘要在执行结束后才补齐。`queued` 保留给“模型已宣告调用、适配层尚未收到 `ToolCallStarted`”的窗口，现有 `crates/agent` 每个调用都发 `ToolCallStarted`，因此 MVP 中不会出现该状态；接入 rig 的工具执行钩子后才会真正区分排队与执行。
- run 被取消时，已经产生的文本与工具历史必须保留，不得补一条假的最终答案；`StoredMessage.status = "cancelled"`。
- 前端 reducer 以 `seq` 去重；`tool` 事件按 `toolCallId`（或排队项序号）upsert，不得重复插入卡片。
- `AgentToolEvent.id` 由 reducer 在卡片创建时生成（`<runId>:<序号>`），在卡片生命周期内不变；`toolCallId` 是独立字段，排队项升级时只填该字段，不改变 `id`。
- `run-finished` 到达时，reducer 用其 `assistantMessage` 替换同一 `assistantMessageId` 的流式项，把 `streaming` 置为 `false`，并丢弃该 run 之后到达的迟到事件。
- `undoBatchId` 从工具结果 JSON 的 `batchId` 字段提取；没有该字段的工具（只读工具）为 `null`。前端只在非空时显示撤销入口。

### 3.11 Skill

#### `SkillSource`
Rust: `pub enum SkillSource { Builtin, User }`。
TypeScript: `export type SkillSource = "builtin" | "user";`

#### `SkillSeverity`
Rust: `pub enum SkillSeverity { Warning, Error }`。
TypeScript: `export type SkillSeverity = "warning" | "error";`

#### `SkillDiagnostic`
Rust:
```rust
pub struct SkillDiagnostic {
    /// skill 目录名；目录级问题为路径。
    pub skill: String,
    pub severity: SkillSeverity,
    /// 加载器给出的技术原文，不翻译。
    pub message: String,
}
```
TypeScript:
```ts
export type SkillDiagnostic = { skill: string; severity: SkillSeverity; message: string };
```

#### `SkillInfo`
Rust:
```rust
pub struct SkillInfo {
    pub name: String,
    pub description: String,
    pub source: SkillSource,
    pub license: Option<String>,
    pub compatibility: Option<String>,
    pub allowed_tools: Option<String>,
    /// 相对 skill 目录的资源文件路径；不含 SKILL.md。
    pub resources: Vec<String>,
    /// 同名用户 skill 覆盖了内置 skill。
    pub overrides_builtin: bool,
    /// 与该 skill 相关的诊断。
    pub diagnostics: Vec<SkillDiagnostic>,
    pub enabled: bool,
}
```
TypeScript:
```ts
export type SkillInfo = {
  name: string;
  description: string;
  source: SkillSource;
  license: string | null;
  compatibility: string | null;
  allowedTools: string | null;
  resources: string[];
  overridesBuiltin: boolean;
  diagnostics: SkillDiagnostic[];
  enabled: boolean;
};
```

#### `SkillContent`
Rust:
```rust
pub struct SkillContent {
    pub name: String,
    pub source: SkillSource,
    pub body: String,
    pub raw_markdown: String,
    pub resources: Vec<String>,
    pub dir_path: Option<String>,
}
```
TypeScript:
```ts
export type SkillContent = {
  name: string;
  source: SkillSource;
  body: string;
  rawMarkdown: string;
  resources: string[];
  dirPath: string | null;
};
```

#### `SkillsView`
Rust:
```rust
pub struct SkillsView {
    pub skills: Vec<SkillInfo>,
    pub diagnostics: Vec<SkillDiagnostic>,
}
```
TypeScript:
```ts
export type SkillsView = { skills: SkillInfo[]; diagnostics: SkillDiagnostic[] };
```

### 3.12 MCP

#### `McpAuthKind`
Rust: `pub enum McpAuthKind { None, Token, Oauth }`；变体写作 `Oauth`（§2.1 的缩写规则），否则 kebab 会给出 `o-auth`。
TypeScript: `export type McpAuthKind = "none" | "token" | "oauth";`

#### `McpRegistration`
Rust: `pub enum McpRegistration { PreRegistered, Cimd, Dynamic }`。
TypeScript: `export type McpRegistration = "pre-registered" | "cimd" | "dynamic";`
OAuth 客户端注册方式，顺序与 ai-agent-plan §6 一致：用户预注册的 `client_id`（及可选 secret）优先，其次 Client ID Metadata Document，最后动态注册。非 OAuth 服务器忽略该字段。

#### `McpServer`
Rust:
```rust
pub struct McpServer {
    pub id: McpServerId,
    pub name: String,
    pub url: String,
    pub auth: McpAuthKind,
    /// OAuth 客户端注册方式。
    pub registration: McpRegistration,
    /// OAuth 的预注册 client_id；没有则为 `None`。
    pub client_id: Option<String>,
    /// CIMD 的元数据地址；只在 `registration = cimd` 时有值。
    pub cimd_url: Option<String>,
    pub enabled: bool,
    /// 是否已保存 Token、自定义请求头或 OAuth client secret。
    pub secret_configured: bool,
    /// 自定义请求头的名字（只有名字，没有值）。
    pub header_names: Vec<String>,
}
```
TypeScript:
```ts
export type McpServer = {
  id: McpServerId;
  name: string;
  url: string;
  auth: McpAuthKind;
  registration: McpRegistration;
  clientId: string | null;
  cimdUrl: string | null;
  enabled: boolean;
  secretConfigured: boolean;
  headerNames: string[];
};
```

#### `McpServerInput`
Rust:
```rust
pub struct McpServerInput {
    /// `None` 表示新建。
    pub id: Option<McpServerId>,
    pub name: String,
    /// 必须是 https 的 Streamable HTTP 端点；只有回环地址（localhost / 127.0.0.1 / [::1]）允许 http。不支持本地进程。
    pub url: String,
    pub auth: McpAuthKind,
    pub registration: McpRegistration,
    pub client_id: Option<String>,
    pub cimd_url: Option<String>,
    pub enabled: bool,
}
```
TypeScript:
```ts
export type McpServerInput = {
  id: McpServerId | null;
  name: string;
  url: string;
  auth: McpAuthKind;
  registration: McpRegistration;
  clientId: string | null;
  cimdUrl: string | null;
  enabled: boolean;
};
```
非回环的 `http://` 端点报 `invalid-argument`：Token、OAuth 授权码与请求头会以明文经过网络。`registration = pre-registered` 时 `client_id` 必填；`cimd` 时 `cimd_url` 必填且必须是 https。

#### `McpSecretInput`
Rust:
```rust
pub struct McpSecretInput {
    /// 静态 Bearer Token。
    pub token: Option<String>,
    /// 自定义请求头。
    pub headers: BTreeMap<String, String>,
    /// OAuth 预注册客户端的 secret（机密客户端才需要）；与 `token` 互斥。
    pub client_secret: Option<String>,
}
```
TypeScript:
```ts
export type McpSecretInput = {
  token: string | null;
  headers: Record<string, string>;
  clientSecret: string | null;
};
```
只写不读：返回值永远不带这些值；`token`、`headers`、`client_secret` 三者至少要有一项非空。

#### `McpState`
Rust: `pub enum McpState { Disconnected, Connecting, Connected, AuthRequired, Error }`。
TypeScript: `export type McpState = "disconnected" | "connecting" | "connected" | "auth-required" | "error";`

#### `McpOAuthState`
Rust: `pub enum McpOAuthState { Idle, AwaitingBrowser, Exchanging, Connected, Failed }`。
TypeScript: `export type McpOAuthState = "idle" | "awaiting-browser" | "exchanging" | "connected" | "failed";`

#### `McpStatus`
Rust:
```rust
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type, tauri_specta::Event)]
#[tauri_specta(event_name = "mm:mcp-status")]
#[serde(rename_all = "camelCase")]
pub struct McpStatus {
    pub server_id: McpServerId,
    pub state: McpState,
    pub error: Option<AppError>,
    pub tool_count: u32,
    pub last_connected_at: Option<f64>,
    pub oauth: Option<McpOAuthState>,
}
```
TypeScript:
```ts
export type McpStatus = {
  serverId: McpServerId;
  state: McpState;
  error: AppError | null;
  toolCount: number;
  lastConnectedAt: number | null;
  oauth: McpOAuthState | null;
};
```

#### `McpToolInfo`
Rust:
```rust
pub struct McpToolInfo {
    pub name: String,
    /// 服务器给出的工具描述（模型侧数据）。
    pub description: String,
}
```
TypeScript:
```ts
export type McpToolInfo = { name: string; description: string };
```

### 3.13 应用、事件与变更通知

#### `LicenseInfo`
Rust:
```rust
pub struct LicenseInfo {
    pub name: String,
    pub version: String,
    pub license: String,
    pub url: String,
}
```
TypeScript:
```ts
export type LicenseInfo = { name: string; version: string; license: string; url: string };
```

#### `AppInfo`
Rust:
```rust
pub struct AppInfo {
    pub app_version: String,
    pub tauri_version: String,
    pub taglib_version: String,
    pub ffmpeg_version: Option<String>,
    pub ffprobe_version: Option<String>,
    pub os: String,
    pub arch: String,
    pub licenses: Vec<LicenseInfo>,
}
```
TypeScript:
```ts
export type AppInfo = {
  appVersion: string;
  tauriVersion: string;
  taglibVersion: string;
  ffmpegVersion: string | null;
  ffprobeVersion: string | null;
  os: string;
  arch: string;
  licenses: LicenseInfo[];
};
```

#### `FrontendLogLevel`
Rust: `pub enum FrontendLogLevel { Info, Warn, Error }`。
TypeScript: `export type FrontendLogLevel = "info" | "warn" | "error";`

#### `FrontendLogEntry`
Rust:
```rust
pub struct FrontendLogEntry {
    pub level: FrontendLogLevel,
    pub source: String,
    pub message: String,
    pub detail: Option<String>,
}
```
TypeScript:
```ts
export type FrontendLogEntry = {
  level: FrontendLogLevel;
  source: string;
  message: string;
  detail: string | null;
};
```

#### `LogsStatus`
Rust:
```rust
pub struct LogsStatus {
    pub dir: String,
    pub retention_days: u32,
    pub file_count: u32,
    pub total_bytes: f64,
    pub log_level: LogLevel,
}
```
TypeScript:
```ts
export type LogsStatus = {
  dir: string;
  retentionDays: number;
  fileCount: number;
  totalBytes: number;
  logLevel: LogLevel;
};
```

#### `DiagnosticsExport`
Rust:
```rust
pub struct DiagnosticsExport {
    pub path: String,
    pub size_bytes: f64,
    pub log_file_count: u32,
}
```
TypeScript:
```ts
export type DiagnosticsExport = {
  path: string;
  sizeBytes: number;
  logFileCount: number;
};
```

#### `LibraryChangeReason`
Rust: `pub enum LibraryChangeReason { Scan, Import, Edit, Undo, Remove, Roots, Worklists, Organize }`。
TypeScript: `export type LibraryChangeReason = "scan" | "import" | "edit" | "undo" | "remove" | "roots" | "worklists" | "organize";`

#### `LibraryChanged`
Rust:
```rust
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type, tauri_specta::Event)]
#[tauri_specta(event_name = "mm:library-changed")]
#[serde(rename_all = "camelCase")]
pub struct LibraryChanged {
    pub reason: LibraryChangeReason,
    /// 受影响的曲目；空数组表示“无法枚举，全部失效”。
    pub track_ids: Vec<TrackId>,
}
```
TypeScript:
```ts
export type LibraryChanged = { reason: LibraryChangeReason; trackIds: TrackId[] };
```

#### `SettingsChanged`
Rust:
```rust
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type, tauri_specta::Event)]
#[tauri_specta(event_name = "mm:settings-changed")]
#[serde(rename_all = "camelCase")]
pub struct SettingsChanged {
    pub keys: Vec<SettingsKey>,
}
```
TypeScript:
```ts
export type SettingsChanged = { keys: SettingsKey[] };
```

#### `QuitRequested`
Rust:
```rust
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type, tauri_specta::Event)]
#[tauri_specta(event_name = "mm:quit-requested")]
#[serde(rename_all = "camelCase")]
pub struct QuitRequested {
    pub request_id: String,
}
```
TypeScript:
```ts
export type QuitRequested = { requestId: string };
```

---

## 4. 命令

通用要求见 §2.2。每条命令的 “Crate” 指实现所在层；`src-tauri` 只做参数解包、事件发送与 DTO 映射，业务逻辑在 `mm-core`、`mm-media`、`mm-mcp`、`crates/skills`、`crates/agent`。

实际分工以应用装配层 `mm-app`（`crates/app`）为准：命令的业务逻辑在 `mm-app`，它组合 `mm-core`、`mm-session`、`mm-edit`、`mm-media`、`mm-mcp`、`mm-tools`、`crates/skills` 与 `crates/agent`，每条命令在 `mm-app` 里有一个同名方法。下面各命令的 “Crate” 行记录的是最初的归属；其中 `mm-core` 之下的 `session`、`providers`、`skills`、`edit`、`catalog` 等名字只是功能名，不是模块路径。分工与约束见 `docs/superpowers/specs/2026-11-15-app-services.md`。

`Streams: yes` 表示命令通过顶层 Channel 参数流式传输；其余命令一次性返回，进度通过 `mm:task-event` 事件推送。

任务书与设计文档里的名字不是最终命令名，对照如下（便于复核时检索）：

| 任务书 / Agent 工具里的名字 | 本契约命令 |
|---|---|
| `update_tags` | `update_tags` |
| `set_cover` | `set_cover` |
| `undo_edit` / `undo_batch` | `undo_batch` |
| `list_batches` | `batches_list` |
| `transcode` / `start_transcode` | `transcode_start` |
| `send_message` | `message_send` |
| `cancel`（Agent） | `cancel_agent_run` |
| `get_messages` | `messages_get` |
| `list`（tasks） | `tasks_list` |
| `list`（conversations） | `conversations_list` |
| `create` / `rename` / `delete`（会话） | `conversation_create` / `conversation_rename` / `conversation_delete` |
| `set_key` | `provider_set_key` |
| `list models` | `provider_models` |
| `start_oauth` | `mcp_start_oauth` |
| `install`（skill） | `skill_install` |
| `reveal data dir` | `app_reveal_data_dir` |

### 4.1 音乐库

#### `library_query`
- Purpose: 按搜索、视图、过滤、排序分页查询曲目；`all` / `needs-attention` / `recent` 三个视图共用。
- Args: `query: LibraryQuery`
- Returns: `Page<TrackRow>`
- Errors: `invalid-argument`（未知排序键、`limit = 0`、`pathPrefix` 过长）、`database-error`
- Crate: `mm-core`（`library::query`）
- Streams: no
- 排序键白名单：`title`、`artist`、`album`、`albumArtist`、`year`、`durationMs`、`addedAt`、`path`。`sort` 为空时：`worklistId` 为 `null` 时按 `artist`、`album`、`discNo`、`trackNo` 的稳定次序；指定 `worklistId` 时按工作列表曲目位置（`worklist_tracks.position` 升序）排序。

#### `library_counts`
- Purpose: 三个 Library 视图的曲目数，供 tab 计数与左侧栏徽标；传 `worklistId` 时仅统计该工作列表内曲目。
- Args: `worklistId: WorklistId | null`
- Returns: `ViewCounts`
- Errors: `not-found`、`database-error`
- Crate: `mm-core`（`library::counts`）
- Streams: no

#### `library_overview`
- Purpose: 库总览：曲目/专辑/艺术家数、格式分布、缺失字段统计、最近扫描时间。LibraryHeader 与 Agent 的库报告共用。
- Args: none
- Returns: `Overview`
- Errors: `database-error`
- Crate: `mm-core`（`library::overview`）
- Streams: no

#### `tracks_get`
- Purpose: 按 ID 批量取完整详情（Inspector、队列解析、Agent 上下文预取）。
- Args: `ids: TrackId[]`
- Returns: `TrackDetail[]`
- Errors: `invalid-argument`（超过 500 个 ID）、`database-error`
- Crate: `mm-core`（`library::get_tracks`）
- Streams: no
- 只返回仍然存在的曲目，顺序与 `ids` 一致；调用方按 `id` 对齐，不假设下标。
- 多选 Inspector 的聚合（相同值 / 混合值）由前端从这些详情计算：选择超过 500 行时按 500 一批、最多两个请求并发地分块调用，最后合并；选择上限与 `EditRequest` 一致（10,000 行）。超过 10,000 行时前端把“全选”截断到 10,000 并提示，不把更大的集合发给 Rust。

#### `track_reveal`
- Purpose: 在系统文件管理器中显示受管音频文件（对 CUE 虚拟分轨优先定位其 `.cue` 文件，若不存在则回退到底层音频文件）。
- Args: `id: TrackId`
- Returns: `void`
- Errors: `not-found`（曲目不存在或磁盘关联文件均缺失）、`io-error`、`permission-denied`、`database-error`
- Crate: `mm-app`（`library`）
- Streams: no

#### `worklists_list`
- Purpose: 列出所有工作列表及曲目数、总时长、待关注曲目数（按 `position` 升序）。
- Args: none
- Returns: `WorklistSummary[]`
- Errors: `database-error`
- Crate: `mm-core`（`library::worklists`）
- Streams: no

#### `worklist_create`
- Purpose: 创建一个新工作列表。
- Args: `name: string`
- Returns: `WorklistSummary`
- Errors: `invalid-argument`、`database-error`
- Crate: `mm-core`（`library::worklists`）
- Streams: no

#### `worklist_rename`
- Purpose: 重命名工作列表。
- Args: `id: WorklistId, name: string`
- Returns: `WorklistSummary`
- Errors: `invalid-argument`、`not-found`、`database-error`
- Crate: `mm-core`（`library::worklists`）
- Streams: no

#### `worklist_reorder`
- Purpose: 按给定 ID 顺序重排全部工作列表。
- Args: `orderedIds: WorklistId[]`
- Returns: `WorklistSummary[]`
- Errors: `invalid-argument`、`not-found`、`database-error`
- Crate: `mm-core`（`library::worklists`）
- Streams: no

#### `worklist_duplicate`
- Purpose: 复制工作列表并引用相同曲目。
- Args: `id: WorklistId, name: string`
- Returns: `WorklistSummary`
- Errors: `invalid-argument`、`not-found`、`database-error`
- Crate: `mm-core`（`library::worklists`）
- Streams: no

#### `worklist_clear`
- Purpose: 清空工作列表内的全部曲目引用；绝不删除或修改磁盘文件。
- Args: `id: WorklistId`
- Returns: `void`
- Errors: `not-found`、`database-error`
- Crate: `mm-core`（`library::worklists`）
- Streams: no

#### `worklist_delete`
- Purpose: 删除工作列表及其引用；绝不删除磁盘文件，仅剩最后一个列表时拒绝删除。
- Args: `id: WorklistId`
- Returns: `void`
- Errors: `invalid-argument`、`not-found`、`busy`（该工作列表下的会话有运行中的 run 或压缩）、`database-error`
- Crate: `mm-core`（`library::worklists`）
- Streams: no

#### `worklist_add_paths`
- Purpose: 将用户选择的音频文件、文件夹或 `.cue` 文件导入受管曲库并加入目标工作列表，直接返回结果。
- Args: `worklistId: WorklistId, paths: string[]`
- Returns: `ImportResult`
- Errors: `invalid-argument`（空数组、超过 10,000 项、含非绝对路径）、`not-found`、`busy`（库写入操作互斥）、`io-error`、`permission-denied`、`database-error`、`conflict`（`reason = shutting-down`）
- Crate: `mm-app`（`worklists`）调用 `mm-core` / `mm-taglib` / `mm-media`
- Streams: no

#### `worklist_add_tracks`
- Purpose: 将已有受管曲目加入目标工作列表，返回新增条数。
- Args: `worklistId: WorklistId, trackIds: TrackId[]`
- Returns: `number`
- Errors: `invalid-argument`（超过 10,000 个 ID）、`not-found`、`database-error`
- Crate: `mm-core`（`library::worklists`）
- Streams: no

#### `worklist_move_tracks`
- Purpose: 在同一事务内把指定曲目从源工作列表移动到目标工作列表，返回受影响条数；不触碰磁盘文件。
- Args: `fromId: WorklistId, toId: WorklistId, trackIds: TrackId[]`
- Returns: `number`
- Errors: `invalid-argument`（`fromId === toId` 或超过 10,000 个 ID）、`not-found`、`database-error`
- Crate: `mm-core`（`library::worklists`）
- Streams: no

#### `worklist_remove_tracks`
- Purpose: 从目标工作列表移出曲目引用（保留其他工作列表中的引用；绝不删除磁盘文件），返回移除条数。
- Args: `worklistId: WorklistId, trackIds: TrackId[]`
- Returns: `number`
- Errors: `invalid-argument`（超过 10,000 个 ID）、`not-found`、`database-error`
- Crate: `mm-core`（`library::worklists`）
- Streams: no

#### `worklist_reorder_tracks`
- Purpose: 在同一事务内把目标工作列表内的指定曲目移动到 `targetIndex` 位置并重写 `position = 0, 1, 2, ...`；不触碰磁盘文件。
- Args: `worklistId: WorklistId, trackIds: TrackId[], targetIndex: number`
- Returns: `void`
- Errors: `invalid-argument`（空数组或超过 10,000 个 ID）、`not-found`、`database-error`
- Crate: `mm-core`（`library::worklists`）
- Streams: no

#### `selection_summary`
- Purpose: 汇总大选区（最多 10,000 首）的共同/混合标签、格式分布、总时长与精确 `cover_hash` 封面一致性。
- Args: `worklistId: WorklistId, selection: SelectionTarget`
- Returns: `SelectionSummary`
- Errors: `invalid-argument`、`not-found`、`database-error`
- Crate: `mm-core`（`library::worklists`）
- Streams: no

#### `worklist_find_duplicates`
- Purpose: 在目标工作列表内按规范化折叠标题、折叠艺术家与 ±3 秒时长检测疑似重复曲目组。
- Args: `worklistId: WorklistId`
- Returns: `DuplicateGroup[]`
- Errors: `not-found`、`database-error`
- Crate: `mm-core`（`library::worklists`）
- Streams: no

### 4.2 编辑

**受管文件边界与符号链接逃逸。** 系统不再以 `library_roots` 作为写入与流媒体前置条件，而是以“用户主动经 `worklist_add_paths` 导入并在 `tracks` 表记录的受管常规文件”为唯一安全边界：`update_tags`、`batch_edit_apply`、`set_cover`、`undo_batch`、`transcode_start`、`file_organize_apply` 在访问每个曲目文件前先经过规范化受管校验（拒绝 `..` / `.` 越界段、拒绝路径链路中除 macOS 系统根目录 `/var`/`/tmp`/`/etc` 外的符号链接、校验规范化常规文件及文件句柄 `(dev, ino)` 一致性；对 CUE 分轨额外校验 `.cue` 所引用音频底文件规范化路径严格位于 `.cue` 规范化父目录内）。若任意目标或引用路径为符号链接逃逸或越界，对应操作按单个文件拒绝，错误码 `permission-denied`，`detail` 不泄露受管目录之外的目标路径，其他曲目照常处理。每次写入只在检验后的规范化路径上复制到同目录临时文件、原子替换并清理。

#### `update_tags`
- Purpose: 批量设置、清除、追加或移除标签值，可同时替换封面；一次调用生成一个撤销批次。
- Args: `request: EditRequest`
- Returns: `EditResult`
- Errors: `invalid-argument`、`not-found`、`busy`（已有写入批次在运行）、`write-failed`、`database-error`
- Crate: `mm-core`（`edit::tags`）调用 `mm-taglib`
- Streams: no
- 单文件的写入失败、只读、回读不一致、格式不支持都在 `EditResult.tracks` 中报告，不让整次调用失败。批次只在至少一个文件发生变化时创建。符号链接逃逸按 §4.2 开头的规则逐文件拒绝。

#### `set_cover`
- Purpose: 设置、替换、移除封面，或从另一个曲目复制封面；生成撤销批次。
- Args: `request: CoverRequest`
- Returns: `EditResult`
- Errors: `invalid-argument`、`not-found`、`cover-invalid`、`busy`、`write-failed`、`database-error`
- Crate: `mm-core`（`edit::cover`）
- Streams: no
- 文件来源的封面先复制到应用数据目录，再按 §6.2 的安全写入流程写回；原封面另存以支持撤销。目标曲目若为符号链接逃逸，按 §4.2 开头的规则逐文件拒绝，封面来源曲目同样适用该规则。

#### `undo_batch`
- Purpose: 撤销一个编辑批次，把每个受影响文件恢复到写入前状态。
- Args: `batchId: BatchId`
- Returns: `UndoResult`
- Errors: `not-found`、`conflict`（批次已撤销）、`busy`、`write-failed`、`database-error`
- Crate: `mm-core`（`edit::undo`）
- Streams: no
- 逐文件恢复；单个文件失败不阻止其它文件，结果在 `tracks` 中报告。某一项若为符号链接逃逸，按 §4.2 开头的规则拒绝，该文件保持原样且不产生写入。

#### `edit_batch_diff`
- Purpose: 只读查询单个编辑批次的逐文件标签字段差异与封面变更，供 AI 写入卡按需呈现。
- Args: `batchId: BatchId`
- Returns: `EditBatchDiff`
- Errors: `not-found`、`database-error`
- Crate: `mm-app`（`edit::batches`）
- Streams: no

#### `batch_edit_preview`
- Purpose: 纯只读预览批量字段修改与进阶规则（自动编号、查找替换/正则、去空格大小写、文件名解析标签）的逐曲前后差异与告警。
- Args: `request: BatchEditRequest`
- Returns: `BatchEditPreview`
- Errors: `invalid-argument`（超过 10,000 首、无效正则或模板）、`not-found`、`database-error`
- Crate: `mm-app`（`edit::batch_rules`）
- Streams: no

#### `batch_edit_apply`
- Purpose: 执行批量字段修改与进阶规则并原子写盘（包含 CUE 文本分轨的 `.cue` 更新），以 `source = "ui-batch"` 生成单个可撤销批次。
- Args: `request: BatchEditRequest`
- Returns: `EditResult`
- Errors: `invalid-argument`、`not-found`、`cover-invalid`、`busy`、`write-failed`、`database-error`
- Crate: `mm-app`（`edit::batch_rules`）
- Streams: no

#### `file_organize_preview`
- Purpose: 纯只读预览按标签模板重命名/移动受管文件到目标根目录的逐曲前后路径、文件名清洗、冲突与越界检查。
- Args: `worklistId: WorklistId, request: OrganizeRequest`
- Returns: `OrganizePreview`
- Errors: `invalid-argument`（非法模板或目标目录非绝对路径）、`not-found`、`database-error`
- Crate: `mm-app`（`organize`）
- Streams: no

#### `file_organize_apply`
- Purpose: 按模板移动/重命名无阻塞曲目文件，并在同一数据库事务中原地重绑 `tracks.path` 与 `track_key`（保持 `track_id` 不变），直接返回结果。
- Args: `worklistId: WorklistId, request: OrganizeRequest`
- Returns: `OrganizeResult`
- Errors: `invalid-argument`、`not-found`、`busy`、`io-error`、`permission-denied`、`database-error`、`conflict`（`reason = shutting-down`）
- Crate: `mm-app`（`organize`）
- Streams: no

### 4.3 播放支持

#### `playable_info`
- Purpose: 判断某曲目可以直接播放还是需要转码，并给出可用的 media URL。
- Args: `trackId: TrackId`
- Returns: `PlayableInfo`
- Errors: `not-found`
- Crate: `mm-core`（MIME 与文件状态）+ `mm-media`（播放缓存状态），组合在 `src-tauri`
- Streams: no
- 曲目记录存在但文件缺失或不可读时返回 `unplayable`（`media-unavailable`，`params.reason` 为 `missing` / `unreadable`），两个 URL 都为 `null`，这是正常状态而不是命令错误；DSDIFF `.dff` 返回 `unplayable`（`unplayable-format`）。媒体元素加载失败由前端映射为 `media-unavailable` 的界面状态。
- 不返回文件系统路径。

#### `cache_status`
- Purpose: 播放缓存占用与上限（Settings > Playback）。
- Args: none
- Returns: `CacheStatus`
- Errors: `io-error`
- Crate: `mm-media`
- Streams: no

#### `cache_clear`
- Purpose: 清空播放缓存；正在被读取的文件跳过，不视为失败。
- Args: none
- Returns: `CacheStatus`
- Errors: `io-error`
- Crate: `mm-media`
- Streams: no
- 不删除转码任务输出，也不删除任何曲目文件。

### 4.4 转码

#### `transcode_start`
- Purpose: 按预设批量转码并直接返回结果；只生成新文件，绝不覆盖源文件或已有输出。
- Args: `request: TranscodeRequest`
- Returns: `TranscodeResult`
- Errors: `invalid-argument`（未知预设、空曲目、非目录的 outputDir）、`not-found`、`io-error`、`permission-denied`、`database-error`、`conflict`（`reason = shutting-down`：应用正在关闭，不再接受新操作）
- Crate: `mm-media`（进程与预设）+ `mm-core`（曲目解析）
- Streams: no
- 源文件为符号链接逃逸（存储路径在受管边界外）时，该文件以 `permission-denied` 失败且不产生输出，规则见 §4.2 开头；其他文件照常转码。

#### `presets_list`
- Purpose: 转码预设清单，供转码对话框。
- Args: none
- Returns: `Preset[]`
- Errors: none
- Crate: `mm-media`
- Streams: no

### 4.5 设置

#### `settings_get`
- Purpose: 读取全部界面与播放设置（启动引导、主题镜像、Settings 页面）。
- Args: none
- Returns: `Settings`
- Errors: `database-error`
- Crate: `mm-core`（`settings`）
- Streams: no
- 缺失或损坏的设置行回退到默认值并在 `debug` 日志中记录，不让命令失败。

#### `settings_set`
- Purpose: 部分更新设置；只写给出的字段，返回更新后的完整设置。
- Args: `patch: SettingsPatch`
- Returns: `Settings`
- Errors: `invalid-argument`（卷音量越界、语言未知）、`database-error`
- Crate: `mm-core`（`settings`）
- Streams: no
- `layout.aiWidth` 越界时钳制到 320–680、`layout.propertiesHeight` 越界时钳制到 148–380 并写入钳制后的值，不报错；返回值即前端应采用的尺寸。
- 成功后发送 `mm:settings-changed`，`keys` 列出实际变化的设置分组。

#### `settings_reset`
- Purpose: 把指定分组（或全部）恢复默认值。
- Args: `keys: SettingsKey[]`
- Returns: `Settings`
- Errors: `invalid-argument`、`database-error`
- Crate: `mm-core`（`settings`）
- Streams: no
- 空数组表示全部重置。不重置播放队列（它是独立内部行，用 `queue_set` 管理）。

### 4.6 供应商

#### `providers_list`
- Purpose: 供应商配置列表；只含密钥状态与末四位。
- Args: none
- Returns: `Provider[]`
- Errors: `database-error`
- Crate: `mm-core`（`providers`）+ keyring
- Streams: no

#### `provider_save`
- Purpose: 新建或更新供应商（不含密钥）。
- Args: `input: ProviderInput`
- Returns: `Provider`
- Errors: `invalid-argument`（名称为空、`baseUrl` 不是 https 且不是回环地址）、`not-found`、`already-exists`（名称重复）、`database-error`
- Crate: `mm-core`（`providers`）
- Streams: no
- 非回环的 `http://` 端点报 `invalid-argument`：API Key 会以明文经过网络。回环（localhost / 127.0.0.1 / [::1]）允许 http，用于本地模型服务。

#### `provider_delete`
- Purpose: 删除供应商及其钥匙串条目。引用它的会话保留，发送时返回 `not-found` 或 `secret-missing`，由 UI 引导重新选择。
- Args: `id: ProviderId`
- Returns: `void`
- Errors: `not-found`、`keyring-error`、`database-error`
- Crate: `mm-core`（`providers`）+ keyring
- Streams: no

#### `provider_set_key`
- Purpose: 写入供应商 API Key（只写）。返回值只带 `keyConfigured` 与 `keyLast4`。
- Args: `id: ProviderId, key: string`
- Returns: `Provider`
- Errors: `invalid-argument`（空串）、`not-found`、`keyring-error`
- Crate: `mm-core`（`providers`）+ keyring
- Streams: no
- 密钥不得进入日志、错误 `debug`、事件或设置表。

#### `provider_test_connection`
- Purpose: 用已保存的密钥（本地回环端点可免密）做一次最小请求，返回延迟与失败原因。
- Args: `id: ProviderId`
- Returns: `ConnectionTest`
- Errors: `not-found`、`secret-missing`（非回环端点未配置密钥时）
- Crate: `mm-core`（`providers`）
- Streams: no
- 网络、鉴权与限流失败放在 `ConnectionTest.error` 中（`network-error` / `auth-failed` / `rate-limited` / `provider-error`），不作为命令错误。

#### `provider_models`
- Purpose: 列出供应商可用模型（协议支持时；本地回环端点可免密）。
- Args: `id: ProviderId`
- Returns: `ModelList`
- Errors: `not-found`、`secret-missing`、`network-error`、`auth-failed`、`provider-error`
- Crate: `mm-core`（`providers`）
- Streams: no
- 端点不存在或该协议没有模型列表时返回 `supported = false`，不报错。三种协议都按 `GET {base_url}/models`（Anthropic 为 `GET {base_url}/v1/models`）实现，404 视为不支持。
- 只在用户显式操作（刷新模型列表）时调用；设置页打开时不自动拉取（§8 Q7）。

#### `provider_presets`
- Purpose: 返回内置主流 Chat Completions / Messages 供应商预设列表（OpenAI、Anthropic、DeepSeek、通义千问、Ollama、OpenRouter）。
- Args: none
- Returns: `ProviderPreset[]`
- Errors: none
- Crate: `mm-app`（`providers::presets`）
- Streams: no

### 4.7 会话与 Agent

#### `conversations_list`
- Purpose: 按工作列表分页返回会话列表，最近更新在前。
- Args: `worklistId: WorklistId, limit: number, offset: number`
- Returns: `Page<Conversation>`
- Errors: `not-found`、`invalid-argument`、`database-error`
- Crate: `mm-core`（`session`）
- Streams: no

#### `conversation_get`
- Purpose: 单个会话的头部信息（重新打开会话、恢复 Agent 面板时用）。
- Args: `id: ConversationId`
- Returns: `Conversation`
- Errors: `not-found`、`database-error`
- Crate: `mm-core`（`session`）
- Streams: no

#### `conversation_create`
- Purpose: 在指定工作列表下新建会话；`providerId = null` 时优先选用已启用且标为默认的供应商，其次选最近活跃且启用的供应商，最后回退到唯一启用的供应商；`model` 为 `null` 时使用该供应商的 `defaultModel`。
- Args: `worklistId: WorklistId, providerId: ProviderId | null, model: string | null`
- Returns: `Conversation`
- Errors: `invalid-argument`、`not-found`、`conflict`（`reason = provider-disabled`）、`secret-missing`、`database-error`
- Crate: `mm-core`（`session`）
- Streams: no
- 标题为空，等第一条用户消息后由 Rust 取前 60 个字符（数据，不是文案）。

#### `conversation_set_model`
- Purpose: 在会话空闲时跨供应商或同供应商切换模型，持久化更新 `providerId` 与 `model`（支持跨协议切换及本地回环免密端点）。
- Args: `id: ConversationId, providerId: ProviderId, model: string`
- Returns: `Conversation`
- Errors: `invalid-argument`（`model` 为空）、`not-found`、`busy`（会话有运行中的 run）、`conflict`（`reason = provider-disabled`）、`secret-missing`、`database-error`
- Crate: `mm-app`（`conversations`）
- Streams: no

#### `conversation_rename`
- Purpose: 修改会话标题。
- Args: `id: ConversationId, title: string`
- Returns: `Conversation`
- Errors: `invalid-argument`（空或超过 200 字符）、`not-found`、`database-error`
- Crate: `mm-core`（`session`）
- Streams: no

#### `conversation_delete`
- Purpose: 删除会话及其消息。
- Args: `id: ConversationId`
- Returns: `void`
- Errors: `not-found`、`busy`（该会话有运行中的 run）、`database-error`
- Crate: `mm-core`（`session`）
- Streams: no

#### `messages_get`
- Purpose: 读取会话历史（游标分页，正序返回）。
- Args: `conversationId: ConversationId, beforeMessageId: MessageId | null, limit: number`
- Returns: `MessagePage`
- Errors: `not-found`、`invalid-argument`
- Crate: `mm-core`（`session`）
- Streams: no

#### `message_send`
- Purpose: 追加用户消息并启动一次 Agent run；立刻返回回执，事件通过 Channel 推送。
- Args: `conversationId: ConversationId, text: string, context: AgentContext | null, onEvent: Channel<AgentStreamItem>`
- Returns: `SendReceipt`
- Errors: `invalid-argument`（空文本、超过 100,000 字符）、`not-found`（会话/供应商）、`busy`（已有 run）、`secret-missing`、`conflict`（`reason = provider-disabled`：绑定供应商已禁用；或 `reason = shutting-down`：关闭已经开始，run 准入已关闭，不插入 run；或 `reason = page-departed`：本次发送在页面加载信号之前进入，且该会话没有进行中的 run）
- Crate: `mm-core`（`session` + `agent_run`）调用 `crates/agent`
- Streams: yes
- 命令在用户消息持久化并接受 run 后立即返回，不等模型完成。后续事件：`run-started` → 增量 → `tool` → `usage` / `compaction` / `error` → `run-finished`。
- 前端必须在调用前设置 `onEvent.onmessage`；信道断开按 §2.7 处理。
- `text` 以 `/skill-name` 开头时由 `crates/agent` 注入该 skill（现有行为，不改）。

#### `cancel_agent_run`
- Purpose: 取消会话当前的 run。
- Args: `conversationId: ConversationId`
- Returns: `void`
- Errors: `not-found`
- Crate: `mm-core`（`agent_run`）
- Streams: no
- 没有运行中的 run 时成功返回（幂等）。

#### `conversation_status`
- Purpose: 会话当前运行状态与压缩状态（Agent 头部、重新进入页面后的恢复）。
- Args: `conversationId: ConversationId`
- Returns: `ConversationStatus`
- Errors: `not-found`
- Crate: `mm-core`（`session`）
- Streams: no

#### `slash_commands_list`
- Purpose: Composer 的 `/` 补全列表，来自内置与用户 skill（仅包含已启用的技能）。
- Args: none
- Returns: `SlashCommand[]`
- Errors: none
- Crate: `mm-core`（`skills`）读取 `crates/skills`
- Streams: no

### 4.8 Skill

#### `skills_list`
- Purpose: Settings > Skills：内置与用户 skill、覆盖关系、启停状态及每个 skill 的诊断。
- Args: none
- Returns: `SkillsView`
- Errors: none（加载问题以诊断返回）
- Crate: `mm-core`（`skills`）读取 `crates/skills`
- Streams: no

#### `skill_get_content`
- Purpose: 读取内置或用户技能的完整 `SKILL.md` 正文、原始 Markdown、资源清单与目录路径（用户技能）。
- Args: `name: string`
- Returns: `SkillContent`
- Errors: `not-found`、`skill-invalid`、`io-error`
- Crate: `mm-app`（`skills`）
- Streams: no

#### `skill_set_enabled`
- Purpose: 启停指定技能并持久化禁用集合，同步影响 `slash_commands_list` 与 Agent 运行时注入的技能集。
- Args: `name: string, enabled: boolean`
- Returns: `SkillInfo`
- Errors: `not-found`、`database-error`
- Crate: `mm-app`（`skills`）
- Streams: no

#### `skill_reveal_dir`
- Purpose: 在系统文件管理器中打开用户技能目录（内置技能拒绝）。
- Args: `name: string`
- Returns: `void`
- Errors: `invalid-argument`（内置技能）、`not-found`、`io-error`、`permission-denied`
- Crate: `mm-app`（`skills`）
- Streams: no

#### `skill_install`
- Purpose: 从用户选择的目录导入一个 skill：校验 `SKILL.md`，复制到应用数据目录的 `skills/<name>`。
- Args: `sourceDir: string`
- Returns: `SkillInfo`
- Errors: `invalid-argument`（路径非法）、`already-exists`、`skill-invalid`、`io-error`、`permission-denied`
- Crate: `mm-core`（`skills`）调用 `crates/skills::install`
- Streams: no
- 安装后对下一次 Agent run 生效；进行中的 run 保持原工具集。

#### `skill_remove`
- Purpose: 删除一个用户 skill 目录。
- Args: `name: string`
- Returns: `void`
- Errors: `not-found`、`skill-invalid`（名称非法）、`io-error`
- Crate: `mm-core`（`skills`）调用 `crates/skills::remove`
- Streams: no
- 只允许删除用户 skill；内置 skill 报 `not-found`。

#### `skills_diagnostics`
- Purpose: 单独刷新诊断列表（安装/删除后或设置页重试）。
- Args: none
- Returns: `SkillDiagnostic[]`
- Errors: none
- Crate: `mm-core`（`skills`）
- Streams: no

### 4.9 MCP

#### `mcp_servers_list`
- Purpose: MCP 服务器配置列表；只含密钥状态与请求头名字。
- Args: none
- Returns: `McpServer[]`
- Errors: `database-error`
- Crate: `mm-mcp`（持久化）
- Streams: no

#### `mcp_server_save`
- Purpose: 新建或更新 MCP 服务器（不含秘密值）。
- Args: `input: McpServerInput`
- Returns: `McpServer`
- Errors: `invalid-argument`（URL 不是 https 且不是回环地址、名称为空、注册方式与 `clientId` / `cimdUrl` 不匹配）、`not-found`、`already-exists`、`busy`（已连接，需先断开）、`database-error`
- Crate: `mm-mcp`
- Streams: no

#### `mcp_server_delete`
- Purpose: 删除服务器、钥匙串条目与缓存状态。
- Args: `id: McpServerId`
- Returns: `void`
- Errors: `not-found`、`busy`（已连接）、`keyring-error`、`database-error`
- Crate: `mm-mcp`
- Streams: no

#### `mcp_connect`
- Purpose: 连接服务器并完成工具列表握手。成功或失败都返回状态。
- Args: `id: McpServerId`
- Returns: `McpStatus`
- Errors: `not-found`
- Crate: `mm-mcp`
- Streams: no
- 连接失败是预期结果：返回 `McpStatus`。凭据缺失或被拒绝时 `state = "auth-required"`、`error.code = mcp-auth-required`（前端据此提示授权或填写 Token）；其他失败 `state = "error"`，`error.code` 为 `mcp-connect-failed`、`network-error` 或 `timeout`。只有服务器不存在才让命令失败。
- 每次状态迁移都发送 `mm:mcp-status`：`connecting`、`connected`、`auth-required`、`error` 各一条，包括失败。事件表里的“状态变化”不是“仅成功”。

#### `mcp_disconnect`
- Purpose: 断开连接并清理会话。
- Args: `id: McpServerId`
- Returns: `McpStatus`
- Errors: `not-found`
- Crate: `mm-mcp`
- Streams: no
- 断开后发送 `mm:mcp-status`（`state = "disconnected"`）。对已断开的服务器调用是幂等的。

#### `mcp_statuses`
- Purpose: 所有服务器的当前连接与授权状态。
- Args: none
- Returns: `McpStatus[]`
- Errors: none
- Crate: `mm-mcp`
- Streams: no

#### `mcp_start_oauth`
- Purpose: 启动标准 OAuth：Rust 打开系统浏览器，监听本机回环回调，完成 PKCE 交换；命令在授权完成或失败时返回。
- Args: `id: McpServerId`
- Returns: `McpStatus`
- Errors: `not-found`、`busy`
- Crate: `mm-mcp`
- Streams: no
- 前端不接触授权码、token 或回调 URL。授权被拒绝、交换失败或超时时，`McpStatus.state = "error"`、`oauth = "failed"`，`error.code` 为 `mcp-oauth-failed` 或 `timeout`；只有流程无法启动（例如服务器不存在）才让命令失败。
- 授权流程的每个阶段（`oauth` 为 `awaiting-browser`、`exchanging`、`connected`、`failed`）都发送 `mm:mcp-status`，让用户离开设置页后仍能看到结果。

#### `mcp_set_secret`
- Purpose: 写入静态 Token、自定义请求头，或 OAuth 预注册客户端的 secret（只写）。返回值只带 `secretConfigured` 与 `headerNames`。
- Args: `id: McpServerId, secret: McpSecretInput`
- Returns: `McpServer`
- Errors: `invalid-argument`（三项全空、非法头名、`clientSecret` 与 `token` 同时给出、服务器未使用预注册 OAuth）、`not-found`、`keyring-error`
- Crate: `mm-mcp`
- Streams: no

#### `mcp_tools`
- Purpose: 列出已连接服务器暴露的工具（设置页展示与排错）。
- Args: `id: McpServerId`
- Returns: `McpToolInfo[]`
- Errors: `not-found`、`mcp-connect-failed`
- Crate: `mm-mcp`
- Streams: no

### 4.10 应用

#### `app_info`
- Purpose: About 页：应用、Tauri、TagLib、ffmpeg/ffprobe 版本与许可证清单。
- Args: none
- Returns: `AppInfo`
- Errors: none
- Crate: `src-tauri`
- Streams: no

#### `app_reveal_data_dir`
- Purpose: 在系统文件管理器中打开应用数据目录。前端不获得路径参数，也不获得 shell 插件权限。
- Args: none
- Returns: `void`
- Errors: `io-error`、`permission-denied`
- Crate: `src-tauri`
- Streams: no

#### `app_log_frontend`
- Purpose: 将前端未捕获错误、Promise rejection 或边界异常经过脱敏、长度上限与限流后写入本地离线 3 天滚动日志。
- Args: `entry: FrontendLogEntry`
- Returns: `void`
- Errors: `invalid-argument`（`source` 或 `message` 为空）、`io-error`
- Crate: `mm-app`（`diagnostics`）
- Streams: no

#### `app_logs_status`
- Purpose: 先清理超过 3 天保留期的过期日志，再返回当前本地日志目录、保留天数（3）、有效日志文件数、总字节数与当前日志级别。
- Args: none
- Returns: `LogsStatus`
- Errors: `io-error`、`permission-denied`
- Crate: `mm-app`（`diagnostics`）
- Streams: no

#### `app_reveal_logs_dir`
- Purpose: 确保日志目录存在并在系统文件管理器中显示该目录。前端不获得路径参数或 shell 权限。
- Args: none
- Returns: `void`
- Errors: `io-error`、`permission-denied`
- Crate: `mm-app`（`diagnostics`）
- Streams: no

#### `app_export_diagnostics`
- Purpose: 清理过期日志与导出包后，打包当前 3 天保留日志与完全脱敏的摘要（应用版本、日志状态、工作列表与曲目计数、设置、脱敏供应商元信息，绝不含密钥或曲目路径）到 `<logs_dir>/exports/music-manage-diagnostics-*.zip`，并尝试在文件管理器中定位该压缩包。
- Args: none
- Returns: `DiagnosticsExport`
- Errors: `io-error`、`permission-denied`、`database-error`
- Crate: `mm-app`（`diagnostics`）
- Streams: no

#### `app_set_quit_guard`
- Purpose: 声明前端当前是否存在未保存的 Inspector 草稿。`active = true` 时窗口关闭与 Quit 菜单项先询问前端；`false` 时关闭与退出立即通过，不产生任何 IPC 往返。
- Args: `active: boolean`
- Returns: `void`
- Errors: none
- Crate: `src-tauri`
- Streams: no
- 幂等，只写内存标志，不落库。`active = false` 时同时清除待决的退出请求与请求记录。
- 前端规则：Inspector 出现未保存草稿时立即设 `true`；保存、撤销或丢弃全部草稿后设 `false`。应用启动时默认为 `false`。

#### `app_quit_ack`
- Purpose: 前端收到 `mm:quit-requested` 后立即确认“界面还活着，正在询问用户”，用来区分“用户还在读确认框”与“界面已卡死”。
- Args: `requestId: string`
- Returns: `void`
- Errors: `not-found`（请求 ID 未知、已被回答、已超时或已过期）
- Crate: `src-tauri`
- Streams: no
- 语义：Rust 发出 `mm:quit-requested` 的同时开始 3 秒计时。收到匹配的 `app_quit_ack` 就取消计时，此后等待用户回答，**不再有任何超时**（用户可以慢慢读）。3 秒内没有确认，视为界面无响应：清除守卫、待决状态与请求记录，并继续这一次关闭或退出（经 `confirm_and_exit()`，见 §4.11）。这样界面卡死时用户不会被困住；此时草稿本来也无法再保存。
- 前端规则：事件处理函数的第一行就调用本命令，先于任何渲染或判断。

#### `app_confirm_quit`
- Purpose: 回答一次退出确认请求。守卫开启时，Rust 先阻止这一次关闭或退出，再发送 `mm:quit-requested`；前端检查未保存草稿后调用本命令（拦截点见 §4.11）。
- Args: `requestId: string, allow: boolean`
- Returns: `void`
- Errors: `not-found`（请求 ID 未知、已被回答、已被 `app_quit_ack` 超时处理或已超过 5 分钟）
- Crate: `src-tauri`
- Streams: no
- 语义：
  - `allow = true`：只接受仍待决的请求。经 `confirm_and_exit()`：先把 Rust 侧的 `quit_confirmed` 置为 true，再清除待决状态与请求记录并调用 `AppHandle::exit(0)`（即 `app.exit(0)`）；`ExitRequested` 回调看到该标志后直接放行。前端不需要 `core:window:allow-close`，也不需要再触发一次关闭。
  - `allow = false`：清除待决状态并删除请求记录（**消耗请求**），窗口与应用保持打开；之后用同一 `requestId` 回答任何值都返回 `not-found`，下一次关闭会生成新的请求 ID。因此取消之后迟到的 `allow = true` 不可能触发退出。
  - 同一时刻只有一个待决请求。待决期间再次关闭窗口或再次按 `Cmd+Q` 不会生成新 ID，而是重发同一个 `mm:quit-requested`，并且每次都重新阻止那一次关闭或退出。
  - 请求 5 分钟后过期：过期时同时清除待决状态与请求记录，下一次关闭生成新 ID；之后的回答返回 `not-found`。用户已经打开确认框并通过 `app_quit_ack` 确认过界面存活后，Rust 不会自动放行；Rust 只在界面 3 秒内没有 `app_quit_ack` 时替用户决定。
  - 守卫关闭时窗口关闭与 `Cmd+Q` 直接进行，不发送事件；只有前端声明了未保存草稿才进入确认流程。
  - 主窗口销毁（`WindowEvent::Destroyed`）时清除守卫与待决请求；此后任何退出请求都直接放行，避免进程无法关闭。
- 前端规则：收到事件后第一件事调用 `app_quit_ack`；没有未保存草稿就直接 `allow = true`。有草稿则打开应用内“离开 / 取消”确认，等用户选择后再回答；不得等待窗口自行关闭。

### 4.11 退出钩子

退出确认的实现位于 `src-tauri`：应用级 `RunEvent` 回调（`Builder::build(...)` 之后的 `App::run`）、一个自定义的 macOS 菜单和一个窗口事件回调。它不注册任何 JS 侧 `tauri://close-requested` 监听，也不依赖 `core:window:allow-close`。

**关键事实（已用源码核实）**：macOS 的 `Cmd+Q`、应用菜单里的 Quit 与 Dock 菜单里的 Quit 都**不会**产生 `RunEvent::ExitRequested`，所以只靠 `ExitRequested` 拦截会让 `Cmd+Q` 直接退出并丢掉草稿。tao 0.37.0 的应用委托只实现了 `applicationWillTerminate:`（`src/platform_impl/macos/app_delegate.rs:63`、`131-135`），整个 crate 没有 `applicationShouldTerminate:`；终止路径是 `terminate:` → `applicationWillTerminate:` → `AppState::exit()`（`app_state.rs:272-283`）→ `Event::LoopDestroyed`，运行时随后只回调 `RunEvent::Exit`（`tauri-runtime-wry` 2.12.3 `src/lib.rs:4131-4133`，由验证者读取，lead 只复核了 tao 一侧）。Tauri 在 macOS 上自动安装默认菜单（`tauri-2.12.5/src/app.rs:2409-2414`），其 Quit 是预定义项 `PredefinedMenuItem::quit`（`src/menu/menu.rs:194`、`src/menu/predefined.rs:262-274`），目标是 `terminate:`。Windows 不安装默认菜单，预定义 Quit 发 `PostQuitMessage`，同样只到 `RunEvent::Exit`；本应用在 Windows 上不安装菜单栏，退出入口只有窗口关闭按钮与 `Alt+F4`，它们走 `CloseRequested`。

因此 macOS 用 `Builder::menu`（`src/app.rs:2089`）安装自己的菜单取代默认菜单，用 `Builder::on_menu_event`（`src/app.rs:2112`）处理它：应用菜单（About、Hide、Hide Others、Show All 用预定义项；**Quit 用自定义 `MenuItem`，id 为 `quit`，加速键 `CmdOrCtrl+Q`，不得使用 `PredefinedMenuItem::quit`**）、Edit（Undo、Redo、Cut、Copy、Paste、Select All 预定义；缺少它们 WebView 里的文本框收不到 `Cmd+C`、`Cmd+V`）、Window（Minimize、Zoom、Close Window 预定义，`Cmd+W` 因此走 `CloseRequested`）。

| 被拦截的入口 | 触发方式 | 处理 |
|---|---|---|
| `RunEvent::WindowEvent { event: WindowEvent::CloseRequested { api } }` | 窗口关闭按钮、macOS 红绿灯、`Alt+F4`、`Cmd+W`、`Window::close()` | 守卫开启且 `quit_confirmed` 为 false 时调用 `api.prevent_close()`，然后发起退出请求 |
| 自定义 Quit 菜单项（`on_menu_event`，id `quit`，仅 macOS） | macOS `Cmd+Q`、应用菜单 Quit | 守卫关闭：`confirm_and_exit()`；守卫开启：发起退出请求，不退出 |
| `RunEvent::ExitRequested { code: None, api }` | 最后一个窗口销毁后运行时发出的退出请求（`Destroyed` 已先清除守卫，因此实际放行） | 守卫开启且未确认时调用 `api.prevent_exit()` 并发起退出请求；这是防御性路径 |
| `RunEvent::ExitRequested { code: Some(0), .. }` | 只来自 `confirm_and_exit()` 中的 `AppHandle::exit(0)` | `quit_confirmed` 已为 true，直接放行，不调用 `prevent_exit` |
| `RunEvent::WindowEvent { event: WindowEvent::Destroyed }` | 主窗口销毁 | 清除守卫、待决请求与请求记录 |
| `Builder::on_web_content_process_terminate`（`src/app.rs:1910`，macOS） | WebView 进程崩溃 | 清除守卫与待决请求：草稿已无法保存，不能让用户被困 |

“发起退出请求”的流程：已有待决请求则重发同一个 `mm:quit-requested`（同一 `requestId`），不叠加；否则生成新的 `requestId`，记录 5 分钟有效期，置为待决，发送事件并启动 3 秒的 `app_quit_ack` 计时。

`confirm_and_exit()` 是全应用唯一调用 `AppHandle::exit(0)` 的函数：先把 `quit_confirmed` 置为 true，再清除守卫、待决请求与记录，最后调用 `AppHandle::exit(0)`。它有三个调用者：`app_confirm_quit(allow = true)`、守卫关闭时的 Quit 菜单项、`app_quit_ack` 超时。

为什么不会再次进入（D1 的根因）：

- `AppHandle::exit` 会触发 `RunEvent::ExitRequested`（`tauri-2.12.5/src/app.rs:574-587`），程序化退出携带 `code = Some(0)`（同文件 `221-231` 的文档注释：`None` 表示用户交互，`Some` 表示 `exit` 或 `restart`）。回调看到 `quit_confirmed` 就不再调用 `api.prevent_exit()`，因此程序化退出不会被第二次拦截。
- `prevent_exit()` 只对当前这一次 `ExitRequested` 生效：`ExitRequestApi` 把 `Prevent` 发回运行时通道（`src/app.rs:79-94`）。阻止后应用不会自行重发 `ExitRequested`，只有用户的新动作才会再发。
- 本钩子不在 `ExitRequested` 回调里递归调用 `exit`，也不依赖前端 `tauri://close-requested` 事件（`src/manager/window.rs:177-182` 的 JS 监听逻辑与这里无关）。
- `prevent_close()` 只取消那一次窗口关闭：`CloseRequestApi` 把 `true` 发回窗口的关闭信号通道（`src/app.rs:97-107`、`177-182`）。

不会困住用户：

- `allow = false` 只是关闭确认框，窗口保持可用，下一次关闭会重新询问；守卫关闭时所有关闭与退出都直接通过。
- 前端卡死：3 秒内没有 `app_quit_ack` 就清除守卫并退出（用户已经表达了退出意图，卡死的界面本来也无法再保存）。
- WebView 进程崩溃：`on_web_content_process_terminate` 清除守卫。
- 主窗口销毁时守卫被清除。守卫只调用 `prevent_close()` / `prevent_exit()`，不阻塞进程本身，操作系统的强制退出仍然有效。

无法拦截的路径（已知限制）：Dock 图标菜单里的 Quit、系统注销或关机、`kill`。这些路径直接终止进程，守卫没有机会询问。缓解措施属于前端（P1，不涉及本契约的类型）：对 Inspector 草稿做防抖持久化，下次启动时提示恢复。

以上代码坐标来自 tauri 2.12.5 crate tarball（sha256 `5fb0244332cfb9cee7e2a568bf5da29a36ed8fdbd717f6f47a66b6b7b358c072`）与 tao 0.37.0 crate tarball（sha256 `5d12c8607b01516c5d4a37e471a9cfb40b4a25cebce8fecbc6a559e125e51b6b`），两者都已对 crates.io 的 checksum 校验。以上均为源码级结论，尚未在真实应用里复现。

---

## 5. 非命令界面

### 5.1 media 协议

协议在 `src-tauri` 中用 `register_asynchronous_uri_scheme_protocol("media", ...)` 注册。Tauri 2.12 的 URI 形状随平台不同：

| 平台 | 源 | 示例 |
|---|---|---|
| macOS / iOS / Linux | `media://localhost/<path>` | `media://localhost/track/42` |
| Windows / Android | `http://media.localhost/<path>` | `http://media.localhost/track/42` |

Rust 在所有 DTO 中返回完整 URL（按目标平台拼接），前端不自行拼接，也不解析。

路由：

| 路由 | 内容 | 方法 | 说明 |
|---|---|---|---|
| `/track/{trackId}` | 原始音频字节 | GET, HEAD | 曲目存在且文件可读；`Content-Type` 按容器映射；支持 Range（CUE 虚拟分轨返回 404，由 `/transcoded/{trackId}` 按起止毫秒切片输出） |
| `/cover/{trackId}?size=thumb\|large&v={version}` | 封面图片 | GET, HEAD | 无封面 404；`size` 缺省 `large`；`v` 为 `CoverRef.version`，用于缓存失效 |
| `/transcoded/{trackId}` | 播放缓存（FLAC） | GET, HEAD | 首次请求时按需转码（CUE 虚拟分轨按 `cue_start_ms..cue_end_ms` 切片）并缓存，完成后以 Range 提供；`Content-Type: audio/flac`；FFmpeg 无 demuxer 的容器（DSDIFF `.dff`）返回 404 |
| `/task-output/{taskId}/{index}` | 转码任务的输出文件 | GET, HEAD | 只解析任务记录里的输出，不按路径查找 |

行为：

- **Range**：只处理单段范围，三条音频路由（`/track`、`/transcoded`、`/task-output`）行为一致。
  - 每个响应（200 与 206）都带 `Accept-Ranges: bytes`；只有 206 带 `Content-Range: bytes a-b/len`，200 不带 `Content-Range`。
  - `bytes=a-b`：返回 `a..min(b, len-1)`，206 + 精确 `Content-Length`；`b` 超过文件长度时按文件末尾钳制，不是错误。
  - `bytes=a-`：**开放式范围按 8 MiB 分块**。返回 `a..min(a + 8 MiB - 1, len-1)`，206，`Content-Length` 是这一块的字节数；客户端按 `Content-Range` 继续请求下一块。这是 desktop-redesign §3.3 的要求：WKWebView 遇到一次性返回整段剩余内容的显式 Range 会放弃解析 MP4。
  - `bytes=-n`：后缀范围，返回最后 `n` 字节（206）；`n > 8 MiB` 时按 8 MiB 截断，与开放式范围同一上限。
  - 不可满足（`a >= len`，或 `bytes=-0`）：416，带 `Content-Range: bytes */len`。
  - 多段（逗号分隔）或语法错误：忽略 Range 头，返回 200 全量。不实现 multipart/byteranges。
- **Range 与 `Accept-Ranges`**：不在 200 响应里伪造 `Content-Range`，也不对 HEAD 请求省略这些头；HEAD 与 GET 的头完全一致。
- **HEAD**：返回与 GET 相同的头，无响应体。
- **方法**：非 GET/HEAD 返回 405，带 `Allow: GET, HEAD`。
- **缓存**：
  - `/cover/...`：`Cache-Control: public, max-age=31536000, immutable`（因为 URL 带 `v`），并返回 `ETag`，支持 `If-None-Match` → 304。
  - `/track/...`：`ETag` 由（trackId, size, mtime）派生；支持 `If-None-Match` → 304；不带 `Cache-Control`。
  - `/transcoded/...`：缓存文件完成前不返回；完成后同上。
- **`size` 语义**：`thumb` 目标 256 px、`large` 目标 1024 px，由 `mm-media` 生成一次并缓存到数据目录；生成失败时直接返回原图字节（同一 URL，前端无需分支）。不提供任意尺寸。
- **安全性**：路由只接受数字 ID 或受控索引；音频/封面路由仅信任 `tracks` 表中已由用户主动导入（如 `worklist_add_paths`）并在受管常规文件安全边界内通过校验的路径——经 `checked_managed_file` 校验无 `..` / `.` 越界段、路径链路中无除 macOS 系统根目录（`/var`、`/tmp`、`/etc`）外的符号链接、规范化为常规文件且文件句柄 `(dev, ino)` 与路径一致；对 CUE 分轨额外经 `checked_cue_backing` 校验 `.cue` 所引用的底层音频文件规范化路径严格位于 `.cue` 规范化父目录内。`/task-output` 仅解析任务记录中输出目录内且通过同构校验的常规文件。符号链接逃逸、越界路径与缺失文件一律 404。协议**不接受**任何路径参数。
- **不提供的**：目录列表、标签/元数据 JSON、写方法、任意文件访问、未受管路径或符号链接逃逸目标、已删除曲目的内容、任务记录之外的输出、任何需要密钥或授权的内容。
- **无法解码的容器**：FFmpeg 9.0.2 没有 DSDIFF demuxer，`.dff` 永远不能经 `/transcoded` 播放；`playable_info` 已用 `unplayable-format` 标为不可播放，前端不应发起请求。TTA 与 Shorten 有解码器，按普通曲目转码。
- **CORS**：不发送 `Access-Control-Allow-Origin`。封面与音频只通过 `<img>` / `<audio>` 消费；前端不得对这些 URL 使用 `fetch`。
- **错误**：只返回 HTTP 状态（400、404、405、416、500），没有 JSON 错误体；前端在媒体元素 `error` 时映射为 `media-unavailable` 的界面状态。
- **转码阻塞**：`/transcoded/{id}` 在转码完成前不响应，首个请求可能等待数秒。这是 Tauri 异步 responder 只能响应一次的限制；缓存命中后无延迟。

### 5.2 事件

所有事件用 `tauri_specta::Event` 派生，并在 `collect_events!` 与 `builder.mount_events(app)` 注册。事件名用 `#[tauri_specta(event_name = "...")]` 固定，生成的 accessor 名由事件名转成驼峰得到（tauri-specta 2.0.0-rc.29 的行为，`src-tauri` 的导出测试已验证），例如 `mm:task-event` 对应 `events.mmTaskEvent`。

| 事件名 | 负载类型 | accessor | Api 方法 | 何时发送 |
|---|---|---|---|---|
| `mm:library-changed` | `LibraryChanged` | `events.mmLibraryChanged` | `onLibraryChanged` | 导入/扫描/编辑/撤销/移除/根变更之后 |
| `mm:settings-changed` | `SettingsChanged` | `events.mmSettingsChanged` | `onSettingsChanged` | 设置保存或重置之后 |
| `mm:mcp-status` | `McpStatus` | `events.mmMcpStatus` | `onMcpStatus` | MCP 连接或授权状态每次迁移：`connecting`、`connected`、`auth-required`、`error`、`disconnected`，以及 OAuth 的每个阶段（含失败） |
| `mm:quit-requested` | `QuitRequested` | `events.mmQuitRequested` | `onQuitRequested` | 守卫开启时，窗口关闭或 Quit 菜单项的请求被阻止一次，等待前端确认；前端须立即调用 `app_quit_ack`；待决期间重复请求重发同一事件 |

“accessor” 列是 tauri-specta 生成的 `events.*`，“Api 方法” 列是前端 `Api` 接口上的订阅方法：前端的 Tauri 适配层把前者的 `listen` 包装成后者，页面只使用 `Api` 方法，不直接接触生成的 accessor；夹具实现同样暴露这些方法。

事件名只含字母、数字与 `-`、`/`、`:`、`_`（Tauri 2 的校验规则）；本表的名字满足该约束。

接收方规则：

- `TaskEvent` 与 `LibraryChanged` 必须处理“事件先于命令返回到达”的情况：先监听，再调用命令。
- `mm:task-event` 的 `seq` 按任务从 1 开始连续递增；丢弃不大于已见值的事件。
- `mm:library-changed` 只用于缓存失效，不携带行数据；前端按 `reason` 与 `trackIds` 失效 Query，不直接用事件内容渲染表格。
- `mm:settings-changed` 的 `keys` 是实际变化的分组；前端重新拉取 `settings_get`，不从事件里读设置值。
- 事件不用于传输音频、封面或大 JSON（见 §2.10）。

### 5.3 Tauri capabilities

`src-tauri/capabilities/default.json`：

```json
{
  "$schema": "../gen/schemas/desktop-schema.json",
  "identifier": "default",
  "description": "Main window: core events, overlay titlebar dragging/maximize, and the open dialog only.",
  "windows": ["main"],
  "permissions": [
    "core:event:default",
    "core:window:allow-start-dragging",
    "core:window:allow-internal-toggle-maximize",
    "dialog:allow-open"
  ]
}
```

`src-tauri/tauri.conf.json` 的 `app.security.capabilities` 只引用这一个 capability。

约束与理由：

- 前端只需要 `@tauri-apps/api/event` 的 `listen`（`core:event:default`）、Overlay 标题栏 `data-tauri-drag-region` 所需的窗口拖拽/双击缩放（`core:window:allow-start-dragging`、`core:window:allow-internal-toggle-maximize`）与 dialog 插件的 `open`（`dialog:allow-open`）。不授予 `fs`、`shell`、`http`、`process`、`opener`、`os` 或任何其他 `window` 权限。
- 应用自定义命令不受 capability 约束：Tauri 2.12 只在三种情况下对命令做 ACL 检查——`plugin:` 前缀的命令、应用定义了自己的 ACL manifest、请求来自非本地源。本应用不创建 `src-tauri/permissions/`，窗口只加载本地资源，因此自定义命令天然可用。**不要**为了让自定义命令工作而添加 `permissions/` 目录；一旦添加，所有命令都必须逐条列进 capability，反而扩大维护面。
- dialog 只开放 `open`；不使用 `save`、`message`、`ask`、`confirm`，因为错误与确认都在应用内呈现。
- 文件路径只来自 dialog 的返回值或拖放事件；前端把它们交给 `roots_add`、`library_import_paths`、`skill_install`、`CoverEdit.file`、`TranscodeRequest.outputDir`。Rust 对每个路径重新校验。
- 拖放不是插件权限：WebView 通过核心事件系统投递 `tauri://drag-enter` / `tauri://drag-over` / `tauri://drag-drop` / `tauri://drag-leave`，前端用 `getCurrentWebview().onDragDropEvent` 订阅，负载是 `{ paths: string[], position: { x, y } }`。`core:event:default` 已覆盖订阅，不需要额外 capability；`app.windows[].dragDropEnabled` 保持默认 `true`。拖放路径与 dialog 返回值同等不可信。
- 单实例插件 `tauri-plugin-single-instance` 只在 Rust 侧注册，不授予前端权限。

### 5.4 CSP

`app.security.csp`：

```json
{
  "default-src": "'self'",
  "script-src": "'self'",
  "style-src": "'self' 'unsafe-inline'",
  "img-src": "'self' media: http://media.localhost data:",
  "media-src": "media: http://media.localhost",
  "font-src": "'self'",
  "connect-src": "'self' ipc: http://ipc.localhost",
  "object-src": "'none'",
  "base-uri": "'self'",
  "frame-ancestors": "'none'"
}
```

等价的实际下发给 WebView 的 CSP 字符串：

```text
default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' media: http://media.localhost data:; media-src media: http://media.localhost; font-src 'self'; connect-src 'self' ipc: http://ipc.localhost; object-src 'none'; base-uri 'self'; frame-ancestors 'none'
```

逐项理由：

- `script-src 'self'`：不含 `'unsafe-inline'` / `'unsafe-eval'`；Tauri 会为打包后的脚本追加 nonce/hash。
- `style-src 'unsafe-inline'`：React 的行内 `style` 属性（例如 dock 宽度的 CSS 变量）受 `style-src` 约束，没有它会被浏览器丢弃。这是生产 CSP 唯一的放宽，不接受把 `<style>` 注入当作替代方案。
- `img-src` / `media-src` 同时写 `media:` 与 `http://media.localhost`：macOS/Linux 使用前者，Windows 使用后者（Tauri 2.12 的协议源规则）。
- `data:` 只给 `img-src`，用于内联占位图；不给 `media-src`。
- `connect-src ipc: http://ipc.localhost`：Tauri 的 IPC 在 Windows 上走 `http://ipc.localhost`，macOS 走 `ipc:` 与自定义协议；两者都写以覆盖平台差异。
- `frame-ancestors 'none'`、`object-src 'none'`：应用不嵌入任何内容，也不允许被嵌入。

`app.security.devCsp` 是独立策略，不与 `csp` 合并；开发模式下它整体替换生产 CSP。开发页面从 Vite 服务器加载，因此 `'self'` 就是 `http://localhost:5173`；必要的差异是 `connect-src` 增加 HMR 的 WebSocket、`script-src` 增加 `'unsafe-inline'`（原因见下）：

```json
{
  "default-src": "'self'",
  "script-src": "'self' 'unsafe-inline'",
  "style-src": "'self' 'unsafe-inline'",
  "img-src": "'self' media: http://media.localhost data:",
  "media-src": "media: http://media.localhost",
  "font-src": "'self'",
  "connect-src": "'self' ipc: http://ipc.localhost ws://localhost:5173",
  "object-src": "'none'",
  "base-uri": "'self'",
  "frame-ancestors": "'none'"
}
```

端口 5173 是 Vite 的默认端口（`vite.config.ts` 没有显式设置端口）；改动端口必须同步这里与 `tauri.conf.json` 的 `devUrl`。

开发 CSP 的 `script-src` 必须含 `'unsafe-inline'`：开发页面由 Vite 自己提供 HTML，`@vitejs/plugin-react` 会在 `index.html` 里注入内联的 React Refresh preamble，Tauri 无法给 Vite 返回的 HTML 追加 nonce/hash。生产 CSP 不受影响，仍是 `script-src 'self'`；`devCsp` 只在 `tauri dev` 生效。

### 5.5 前端消费方式

- `src/lib/api/bindings.ts` 是唯一 IPC 入口；Query 钩子包装 `commands.*`，不直接调用 `invoke`。
- 媒体 URL 来自 DTO（`CoverRef`、`Picture`、`PlayableInfo`、`TaskOutput`），直接赋给 `<img src>` / `<audio src>`。
- 事件监听在应用挂载时注册一次（`events.mmTaskEvent.listen` 等），在卸载时调用返回的 unlisten；React 的 effect 必须在 cleanup 中 `unlisten.then(fn => fn())`，不能在 Promise 解析前调用。
- 不被 `AppError` 覆盖的 reject（框架级失败）在 Query 的全局 `onError` 中转换成 `AppError`，见 §2.3。

---

## 6. 所有权、页面依赖与纵向切片

### 6.1 所有权

| 层 / crate | 拥有 |
|---|---|
| `crates/taglib`（`mm-taglib`） | 标签读写、封面、回读比对；只被 `mm-core` 调用 |
| `crates/core`（`mm-core`） | 库查询、目录与聚合、导入/扫描编排、编辑与撤销批次、设置、供应商、会话持久化、Skill 注册、MCP 编排、内置工具 |
| `crates/media`（`mm-media`） | ffmpeg/ffprobe 进程、转码预设、任务管理、播放缓存、封面缩略图 |
| `crates/mcp`（`mm-mcp`） | Streamable HTTP 客户端、OAuth、钥匙串、工具适配 |
| `crates/skills` | SKILL.md 加载、诊断、安装/删除、`/skill` 解析 |
| `crates/agent` | rig 封装、AgentEvent、工具适配、run 生命周期 |
| `src-tauri` | 命令层与 DTO 映射、`media` 协议、事件发送、capabilities、CSP、单实例、窗口关闭钩子、绑定导出 |
| `src/` | 全部界面状态、文案、翻译、Query 缓存、虚拟滚动；不持有业务事实 |

每个命令的 Crate 字段是最终归属。`src-tauri` 不得直接调用 `crates/taglib` 或写 SQL；`mm-core` 不得依赖 Tauri。

### 6.2 页面到命令

页面与 UI 规格章节的对应：Library §5.1、Inspector §5.2、Agent §5.3、Queue 与 Tasks §5.4、Albums 与 Artists §5.5、导入与扫描状态 §5.6、Settings §5.7。

| 页面 / 面板 | 需要的命令 | 需要的事件 / 协议 |
|---|---|---|
| Library | `library_query`、`library_counts`、`library_overview`、`roots_list`、`roots_add`、`roots_remove`、`library_import_paths`、`library_rescan`、`tracks_get`、`update_tags`、`set_cover`、`batches_list`、`batch_get`、`undo_batch`、`transcode_start`、`presets_list`、`library_remove_tracks`、`playable_info`、`queue_get`、`queue_set` | `mm:task-event`、`mm:library-changed`、`/track`、`/cover`、`/transcoded` |
| Inspector tab | `tracks_get`、`album_get`、`artist_get`、`update_tags`、`set_cover`、`undo_batch` | `mm:library-changed`、`/cover` |
| History 对话框（左侧栏 History、Inspector 保存后、Agent 撤销链接、命令面板） | `batches_list`、`batch_get`、`undo_batch` | `mm:library-changed` |
| Agent tab | `conversation_create`、`conversations_list`、`conversation_get`、`conversation_rename`、`conversation_delete`、`messages_get`、`message_send`、`cancel_agent_run`、`conversation_status`、`slash_commands_list`、`providers_list`、`undo_batch` | Channel；`mm:settings-changed`（供应商变化） |
| Queue tab | `queue_get`、`queue_set`、`tracks_get`、`playable_info` | `/track`、`/transcoded`、`/cover` |
| Albums | `albums_list`、`album_get`、`tracks_get`、`queue_set` | `/cover`、`/track` |
| Artists | `artists_list`、`artist_get`、`album_get`、`tracks_get` | `/cover`、`/track` |
| Tasks | `tasks_list`、`task_get`、`task_cancel`、`task_retry`、`task_reveal_output`、`transcode_start`、`presets_list`、`library_import_paths` | `mm:task-event`；`/task-output` |
| Settings > General | `settings_get`、`settings_set`、`settings_reset` | `mm:settings-changed` |
| Settings > Providers | `providers_list`、`provider_save`、`provider_delete`、`provider_set_key`、`provider_test_connection`、`provider_models` | `mm:settings-changed` |
| Settings > Skills | `skills_list`、`skill_install`、`skill_remove`、`skills_diagnostics` | — |
| Settings > MCP | `mcp_servers_list`、`mcp_server_save`、`mcp_server_delete`、`mcp_connect`、`mcp_disconnect`、`mcp_statuses`、`mcp_start_oauth`、`mcp_set_secret`、`mcp_tools` | `mm:mcp-status` |
| Settings > Playback | `settings_get`、`settings_set`、`cache_status`、`cache_clear` | `mm:settings-changed` |
| Settings > About | `app_info`、`settings_get`、`settings_set`、`app_logs_status`、`app_reveal_logs_dir`、`app_export_diagnostics` | `mm:settings-changed` |
| 应用壳层（启动 / 退出） | `settings_get`、`app_info`、`app_reveal_data_dir`、`app_set_quit_guard`、`app_quit_ack`、`app_confirm_quit` | `mm:quit-requested` |

### 6.3 第一个纵向切片

整合阶段（W5）先实现一条能证明“所有层接通”的最小路径，再按页面扩展：

**目标：Library 从空库到可播放。** 验收时能在真实应用里：添加目录 → 导入 → 看到曲目表与计数 → 双击播放 → 封面显示 → 重启后布局与队列恢复。

需要的命令（12 个）：`app_info`、`settings_get`、`settings_set`、`roots_list`、`roots_add`、`library_import_paths`、`library_query`、`library_counts`、`tracks_get`、`playable_info`、`queue_get`、`queue_set`。

需要的事件与协议：`mm:task-event`、`mm:library-changed`、`/track/{id}`、`/cover/{id}`。

前端替换范围：`src/lib/fixtures.ts` 中的 `TrackFixture`、`LibraryQuery` 假数据改为 Query 钩子；Agent / Inspector / Queue 面板继续用夹具，直到各自的切片完成。

切片完成的判据：

1. 导入 1,000 个样本文件期间，Tasks 视图显示阶段与计数，表格在导入完成后显示真实行。
2. `TrackRow` 的封面、格式、健康状态、时长与数据库一致。
3. 双击任一曲目，`<audio>` 通过 `/track/{id}` 播放；不支持的格式回退到 `/transcoded/{id}`。
4. 关闭并重开应用，`LayoutSettings` 与 `QueueState` 与关闭前一致。
5. 前端不出现任何来自 Rust 的界面文案；所有错误按 `code` 翻译。

后续切片的顺序建议：编辑与撤销 → Tasks/转码 → Agent 流 → 供应商 / Skill / MCP 设置。

---

## 7. 逐条对照与缺口

### 7.1 UI 规格 §5–§7

| 规格条目 | 覆盖方式 | 状态 |
|---|---|---|
| §5.1 LibraryHeader：面包屑、曲目数、最近扫描、Import、Filter、Columns | `library_counts`、`library_overview`、`library_import_paths`；过滤与列状态由前端持有，列设置经 `settings_get` / `settings_set` | 覆盖 |
| §5.1 搜索 title/artist/album/album artist/genre/path、`⌘F` | `library_query` 的 `search` + `fields` | 覆盖 |
| §5.1 LibraryTabs 计数 | `library_counts`；`needsAttention` 与 `TrackHealth.reasons` 同口径 | 覆盖 |
| §5.1 服务端排序、筛选、分页/虚拟窗口 | `library_query`、`Page` | 覆盖 |
| §5.1 TrackRow：封面、标题、艺术家、专辑、格式/健康、时长 | `TrackRow`、`TrackHealth.reasons`（问题原因）、`CoverRef`、`/cover` | 覆盖 |
| §5.1 BulkActionBar：Edit tags、Set cover、Transcode、Undo last batch | `update_tags`、`set_cover`、`transcode_start`、`batches_list`（`createdAt` 倒序，首条即最近批次）+ `undo_batch` | 覆盖 |
| §5.1 单击只改选择、不切 tab；双击/Enter 播放；Space；`⌘/Ctrl + A` | 前端行为；播放走 `playable_info` + `queue_set` | 覆盖（前端） |
| §5.1 排序与筛选写入路由状态 | 前端路由；无命令 | 覆盖（前端） |
| §5.2 Inspector 曲目摘要（含文件路径） | `tracks_get` → `TrackDetail.path`、`Picture` | 覆盖 |
| §5.2 常用字段 | `TrackDetail.tags` 的规范化键 | 覆盖 |
| §5.2 封面查看/替换/移除/从其它曲目复制 | `set_cover` + `CoverEdit` | 覆盖 |
| §5.2 技术信息 | `AudioInfo` | 覆盖 |
| §5.2 All tags：任意键、多值 | `TagValues` + `FieldAction` | 覆盖 |
| §5.2 Save / Reset / Undo | `update_tags`、`undo_batch`；Reset 为前端重置草稿 | 覆盖 |
| §5.2 多选批量编辑、混合值、只提交变化字段 | `tracks_get` 分块（每批 ≤ 500，最多 10,000 行）后前端计算共同值/混合值；`EditRequest.fields` 只含变化项；`EditResult.unsaved` 如实返回 | 覆盖（分块规则见 §4.1） |
| §5.2 无阻塞审批、保存后显示批次摘要与 Undo | `EditResult` + `ToolCallView.undoBatchId`；无审批命令 | 覆盖 |
| §5.2 格式限制与回读失败提示 | `UnsavedField.reason` | 覆盖 |
| §5.2 关闭 tab 保留草稿、退出前确认 | 前端草稿；`app_set_quit_guard` 声明草稿状态，`mm:quit-requested` + `app_confirm_quit` 完成确认（窗口关闭与 macOS 自定义 Quit 菜单项都被拦截；守卫关闭时无 IPC 往返；Dock 菜单退出与系统关机无法拦截，见 §4.11） | 覆盖 |
| §3.5 Agent 从任意页面携带页面与选中项（曲目/专辑/艺术家/任务） | `AgentContext` + `InspectorContext`（含 `task` 变体） | 覆盖 |
| §5.3 会话头：标题、provider/model、Stop、更多 | `Conversation.providerName`、`conversation_get`、`conversation_status`、`cancel_agent_run`；provider/model 选择用 `providers_list` | 覆盖 |
| §5.3 消息流：文本、推理、工具、错误 | `AgentStreamItem` → `AgentEvent` | 覆盖 |
| §5.3 工具卡片：名称、参数摘要、状态、耗时、结果计数 | `ToolCallView` | 覆盖（计数为启发式，见 §7.3 G10） |
| §5.3 Composer、`/skill-name` | `message_send`、`slash_commands_list`；“附件/上下文提示”按 `AgentContext` 上下文胶囊实现 | 覆盖，文件附件见 G15 |
| §5.3 空状态示例问题 | 前端静态文案 | 覆盖（前端） |
| §5.3 Stop、取消后保留历史 | `cancel_agent_run`、`run-finished.outcome = cancelled`、`StoredMessage.status` | 覆盖 |
| §5.3 工具直接执行、写入后撤销链接 | `ToolCallView.undoBatchId` + `undo_batch` | 覆盖 |
| §5.3 工具与错误可读化、内部名在次级信息 | 前端按已知工具名映射 Paraglide；未知名原样显示 | 覆盖（前端） |
| §5.3 长会话压缩状态 | `CompactionStatus` + `compaction` 事件 | 覆盖 |
| §5.4 Queue：排序、移除、清空、最近播放 | `queue_get` / `queue_set`、`recentTrackIds` | 覆盖 |
| §5.4 Tasks：类型、阶段、进度、速度/剩余时间 | `TaskSummary`（列表）、`Task`（详情）、`TaskEventKind` | 覆盖 |
| §5.4 单文件错误与批量错误分开 | `FileError[]` vs `Task.error` | 覆盖 |
| §5.4 取消不删除原文件 | `task_cancel` 语义 | 覆盖 |
| §5.4 预设、目标目录、不覆盖原文件 | `Preset`、`TranscodeRequest`、`FileErrorCode.output-exists` | 覆盖 |
| §5.4 Open folder / Play output / View report | `task_reveal_output`（按任务类型解析目录，无单一目录时报 `invalid-argument`）、`TaskOutput.playUrl` + `/task-output`、`task_get` | 覆盖 |
| §5.5 Albums / Artists：网格/列表、索引、变体、聚合 | `albums_list`、`album_get`、`artists_list`、`artist_get` | 覆盖（页面为 P1，命令已定义） |
| §5.5 选中后 Inspector 显示聚合与曲目 | `AlbumDetail.tracks`、`ArtistDetail.tracks`（≤ 500 行，超出时逐个 `album_get`） | 覆盖 |
| §5.6 无库目录的导入引导 | `roots_list` 为空 + 前端空状态 | 覆盖 |
| §5.6 Add folder / 拖入文件或文件夹 | dialog + `roots_add`；`library_import_paths`；拖放经 `onDragDropEvent`（`core:event:default`，§5.3） | 覆盖 |
| §5.6 扫描中的目录、已处理、跳过、错误 | `ScanEvent` | 覆盖 |
| §5.6 扫描报告 added/updated/missing/failed | `TaskReport` | 覆盖 |
| §5.6 单文件失败不阻塞、失败列表与 Retry | `FileError`、`task_retry` | 覆盖 |
| §5.7 General：语言、恢复工作台、快捷键 | `Locale`、`StartupSettings`；快捷键为只读参考清单，没有设置键 | 覆盖（MVP 只读；重映射刻意延后到 P1，见 G7） |
| §5.7 Providers：provider、base URL、model、Key 状态与末四位 | `providers_list`、`provider_save`、`provider_set_key`、`Provider.keyLast4` | 覆盖 |
| §5.7 Skills：内置、用户、覆盖警告、导入/移除 | `skills_list`、`skill_install`、`skill_remove` | 覆盖 |
| §5.7 MCP：HTTP、连接状态、OAuth/Token | MCP 命令组、`McpStatus`、`McpRegistration`、`mcp_set_secret`（Token / 请求头 / client secret 只写） | 覆盖 |
| §5.7 Playback：默认音量、转码兜底、缓存 | `PlaybackSettings`、`cache_status`、`cache_clear` | 覆盖 |
| §5.7 About：版本与许可证 | `app_info`、`LicenseInfo` | 覆盖 |
| §5.7 敏感值只显示已配置与末四位 | `Provider.keyLast4`、`McpServer.secretConfigured`、`mcp_set_secret` 只写 | 覆盖 |
| §6.1 六种数据状态（loading/empty/ready/stale/error/offline） | 前端 Query 状态；`media-unavailable` 支持 offline/stale | 覆盖（前端） |
| §6.2 空状态文案 | 全部在 Paraglide | 覆盖（前端） |
| §6.3 错误文案与下一步 | `AppError` 目录 + Paraglide | 覆盖 |
| §6.3 Undo 的三个入口（toast / Inspector / Edit history） | toast 与 Inspector 由 `EditResult` 提供；Edit history 是模态对话框，命令为 `batches_list` / `batch_get` / `undo_batch`，入口见 §6.2 | 覆盖（§8 Q1） |
| §6.3 不提供删除文件的操作 | 没有任何删除文件的命令或工具 | 覆盖（有意） |
| §7 通过命令、Channel、生成绑定访问 core | 本文档全部命令 | 覆盖 |
| §7 曲目、编辑批次与消息实体是事实来源 | 所有读取都来自命令，前端缓存仅镜像 | 覆盖 |
| §7 Agent 事件映射到前端模型 | §3.10 派生表 | 覆盖 |
| §7 搜索/排序/筛选下推数据库，不在客户端持全量 | `LibraryQuery` + `Page` | 覆盖 |
| §7 所有界面文案在 Paraglide | §2.4 | 覆盖 |

### 7.2 设计文档 §7 的 Agent 工具

| 工具 | 阶段 | IPC 对应 | 说明 |
|---|---|---|---|
| `library_overview` | MVP | `library_overview` | 同一服务函数 |
| `search_tracks` | MVP | `library_query` | 工具是 `mm-core` 内部服务，UI 用同一查询 |
| `get_tracks` | MVP | `tracks_get` | — |
| `list_values` | MVP | 无直接命令 | 艺术家的写法变体并入 `artists_list` / `artist_get`；UI 没有通用“字段取值浏览”需求（G8） |
| `list_jobs` | MVP | `tasks_list` | — |
| `import_paths` | MVP | `library_import_paths` | 同一任务管理器 |
| `remove_from_library` | MVP | `library_remove_tracks` | — |
| `update_tags` | MVP | `update_tags` | 同一编辑服务；来源记为 `agent` |
| `set_cover` | MVP | `set_cover` | 同上 |
| `undo_edit` | MVP | `undo_batch` | — |
| `transcode` | MVP | `transcode_start` | — |
| `activate_skill` | MVP | 无命令 | Agent 内部工具；UI 只展示 `slash_commands_list`（G8） |
| `read_skill_file` | MVP | 无命令 | Agent 内部工具；前端不可读 skill 文件 |
| `find_duplicates` | P1 | 无命令 | G4 |
| `rename_files` | P1 | 无命令 | G5 |
| `play` | P1 | 无命令 / 无事件 | G6 |

工具名与命令名不同是刻意的：命令是 UI API，工具是模型 API；两者的数据来源相同（§6.1）。写工具生成的批次 `source` 分别是 `agent` / `mcp` / `ui`，撤销路径一致。

### 7.3 显式缺口

| 编号 | 缺口 | 影响 | 建议归属 |
|---|---|---|---|
| G1 | 左侧栏 History 视图的归属（已关闭） | 不新增第六个页面与路由，`PageId` 保持五个值；编辑历史是模态对话框，从左侧栏 History、保存后的 Inspector、Agent 撤销链接与命令面板打开 | 已决策，见 §8 Q1 |
| G2 | Library 列定义（标题、宽度、可排序性）只是前端常量，Rust 不提供列元数据 | 无功能性影响；列 ID 与 `ColumnId` 必须保持一致 | W1-E / W2-D |
| G3 | 艺术家写法“规范化”动作没有命令（UI 计划要求先暴露边界） | Artists 页的变体操作只能禁用或走 `update_tags` 手选 | P1：新增一个合并艺术家写法的命令，或复用 `update_tags` 由用户手选（W2-E 需与 lead 确认） |
| G4 | `find_duplicates` 没有命令 | P1 页面无法显示疑似重复 | W3-A 之后新增 |
| G5 | `rename_files` 没有命令 | P1 批量重命名不可用 | W3-A 之后新增 |
| G6 | Agent 的 `play` 工具没有命令或事件，无法让界面开始播放 | P1；MVP 不承诺 Agent 触发播放 | 需要一条 `mm:play-requested` 事件（P1） |
| G7 | Settings > General 的快捷键重映射（刻意延后） | MVP 只显示只读快捷键清单；重映射属 P1，本契约不预留设置键 | 刻意延后（§8 Q10），不属于缺陷 |
| G8 | `list_values`、`activate_skill`、`read_skill_file` 没有 UI 命令 | 无 UI 需求；Agent 内部使用 | 不需要 |
| G9 | 扫描/导入没有“剩余目录列表”这样的细粒度进度字段，只有当前路径与计数 | 界面无法显示排队中的目录 | 可接受；如需，扩展 `ScanEvent` |
| G10 | 工具卡片的“结果计数”是启发式的：适配层只在结果 JSON 中存在 `total` / `count` 时提取 | 某些工具卡片不显示计数 | 可接受；工具输出约定以 `total` / `count` 表达数量 |
| G11 | `/transcoded/{id}` 的首次请求会被完整转码阻塞，无法在请求内取消 | 长曲目首次播放有等待；界面需显示缓冲状态 | `mm-media` 可后续增加预热命令，非 MVP |
| G12 | 没有 Windows 机器，protocol 源、CSP、凭据管理器 2560 字节上限均未验证 | 只能标为未验证 | CI / W7 |
| G13 | 编辑历史只保存标签变化与封面，不保存文件重命名/移动 | P1 的 `rename_files` 若实现，需要自己的撤销记录 | W3 之后 |
| G14 | `McpServer.toolPolicy`（设计文档数据模型里的 `tool_policy`）没有暴露 | MVP 不提供按工具授权/禁用 | 等 MCP 工具策略需求明确后再加 |
| G15 | Composer 的“附件”没有命令：`message_send` 只接受文本与 `AgentContext` | MVP 不支持把文件作为对话附件；上下文提示以胶囊形式传递当前页面与选中项 | 若需要文件附件，先定义上传/引用语义（不能把任意路径交给模型） |
| G16 | 设计文档 §2.2 的 P1“监听库目录”（刻意延后） | 库目录监听不在本次重写的 MVP 内：没有 watcher 的启停命令、设置键或事件，`LibraryChangeReason` 也没有 `watch` 值 | 刻意延后（§8 Q11）；P1 再新增 `LibrarySettings.watchEnabled`、`watch` 变更原因与节流规则，并定义与 scan 任务的互斥（§2.8） |

G7 与 G16 是 lead 决定的刻意延后，不是遗漏；保留编号以便追踪。G1 已由决策关闭。

### 7.4 UI 计划夹具到契约类型的映射

| UI 计划中的夹具 | 契约类型 | 变化 |
|---|---|---|
| `TrackFixture` | `TrackRow` | `id` 为字符串；`format` 拆成 `container` + `codec`；新增 `health`、`cover`、`albumArtist`、`year`、`trackNo`、`discNo`、`addedAt` |
| `LibraryQuery` | `LibraryQuery` | 增加 `fields`、`filters`、多键 `sort`、`offset` / `limit`；`view` 值改为 kebab-case |
| `AlbumSummary` | `AlbumSummary` | 增加 `id`、`durationMs`、`cover`；`artist` 改为 `albumArtist` |
| `ArtistSummary` | `ArtistSummary` | 增加 `id`；`variants` 保留 |
| `TaskFixture` | `Task` | 删除 `label`；增加 `progress`、`errors`、`outputs`、`report`、`presetId`、`outputDir` |
| `AgentEvent` | `AgentEvent` | 扩展为七种成员；`tool` 成员为 `AgentToolEvent`，状态与结果字段更完整 |
| `InspectorContext` | `InspectorContext` | 新增 `task` 变体（`{ kind: "task", id: TaskId }`），供 Agent 携带当前选中的任务（UI 规格 §3.5）；`null` 表示无选择 |
| `LayoutState` | `LayoutSettings` | 增加 `lastPage`；`dockWidth` 为数字（Rust 侧钳制） |

---

## 8. lead 决策记录

本节保留原始问题与 lead 的结论，作为追溯记录。所有结论已经写进上文的命令、类型、页面映射与缺口表；实现按 Decision 执行，不再按问题原文里的备选方案猜测。

1. **History 视图归属（G1）**：是在 Library 路由下新增一个子路由，还是在页面注册表中新增第六个页面？本契约的 `PageId` 目前只有五个值，新增页面会改 `LayoutSettings` 与 dock 默认值。
   - Decision：不新增第六个页面，也不新增路由。编辑历史是模态对话框，只用 `batches_list`、`batch_get`、`undo_batch`；入口是左侧栏的 History 项、保存后的 Inspector、Agent 工具卡片里的撤销链接以及命令面板。`PageId` 保持五个值，`LayoutSettings` 不变。G1 关闭。

2. **`TrackDetail.path` 的展示**：UI 规格 §5.2 要求 Inspector 显示文件路径，但设计文档 §8 的原则是前端只按 ID 访问文件。本契约按“只显示、不作为输入”实现（所有路径输入只来自 dialog/拖放），请确认这一解读。
   - Decision：接受。`TrackDetail.path` 只用于显示；任何命令都不接受它作为输入，文件访问仍只按 ID 经 media 路由完成。

3. **`needs-attention` 的口径**：问题集合只按文件状态判断，还是把缺封面与缺标签也计入？`ViewCounts` 与索引都取决于这个定义。
   - Decision：改为宽口径，与 `crates/core` 的实现一致。文件缺失、文件不可读（扫描记录的 `scanError` 字段）、没有封面、标题 / 艺术家 / 专辑为空，任意一条成立即算需要关注；只读文件只作为标志显示，不计入。`TrackHealth` 因此改为 `{ reasons, readOnly }`，原因用封闭枚举 `AttentionReason` 表达；`ViewCounts.needs_attention` 与 `Overview.needs_attention` 同口径，`Overview` 继续保留逐字段缺失计数。该口径也对应 UI 规格 §4.1 中 `review` 表示“缺失封面与待复核”。

4. **任务重试的范围（`task_retry`）**：只重试 `errors` 里的失败项，还是整个任务重跑？本契约选择前者。
   - Decision：只重试失败项。import / scan 的重试会创建新的库写入任务，因此受 §2.8 的库写入互斥约束：已有 import 或 scan 任务运行时返回 `busy`。

5. **`queue_set` 的粒度**：整份覆盖（本契约）还是增量操作（append/remove/move）？整份覆盖在 5,000 项时每次写 JSON 约几十 KB，可接受。
   - Decision：整份覆盖。增量操作留给播放器内部状态，不进入契约。

6. **模型上下文上限的来源**：`CompactionStatus.contextLimit` 需要一个模型→窗口大小的表；是否接受“未知时为 `null`、不显示百分比”，还是要求维护一张内置表？
   - Decision：未知时为 `null`，前端只在 `contextTokens` 与 `contextLimit` 都有值时显示百分比，否则只显示压缩状态。MVP 不维护内置模型表。

7. **`provider_models` 是否允许真实网络请求**：设置页打开时自动拉取会在无网络时产生延迟与噪声；本契约只在用户显式点击时调用。请确认 UI 不需要自动拉取。
   - Decision：只在用户显式操作（点击“刷新模型列表”）时调用；打开设置页不自动拉取。

8. **`/task-output` 路由**：为了让“Play output”不暴露路径，本契约新增了第四条 media 路由。若 lead 希望把输出文件加入音乐库再由 `/track` 提供，需改 `transcode_start` 的语义（不推荐：会污染库）。
   - Decision：接受第四条 media 路由 `/task-output/{taskId}/{index}`，转码输出不进入音乐库。

9. **Windows 结论的验收方式（G12）**：protocol 源、CSP 的 `http://media.localhost`、凭据管理器上限都只能在 CI 或真机验证；本契约把它们标为未验证。
   - Decision：在 CI 或真实 Windows 硬件上验证；本契约保留 G12 的未验证标记，不把未验证的结论写成事实。

10. **快捷键重映射（G7）**：MVP 是否提供？提供的话需要在 `Settings` 里新增一个键值映射类型，并定义冲突校验。
    - Decision：MVP 只在 Settings > General 显示只读的快捷键参考清单，不提供重映射；重映射是 P1，本契约不预留设置键。这是刻意延后，不是缺口。

11. **库目录监听（G16）**：P1 的 watcher 是否在本次重写中实现？若实现，需要确定节流窗口、与扫描任务的互斥，以及文件被外部删除时是标记缺失还是移除记录。
    - Decision：目录监听属 P1，不在本次重写的 MVP 内。本契约不提供 watcher 命令、设置键或事件，也不定义 `watch` 变更原因；这是刻意延后，P1 再单独设计节流、互斥与外部删除的处理。

12. **DSDIFF（`.dff`）的可播放性**：TagLib 能读出标签与音频属性，但 FFmpeg 9.0.2 没有 DSDIFF demuxer，因此它既不能播放也不能转码。
    - Decision：`playable_info` 对 `.dff` 返回不可播放结果，原因码使用新增的 `unplayable-format`（已加入 §3.2 目录），两个 media URL 都为 `null`；界面把它显示为不可播放。随包 sidecar 含 TTA 与 Shorten 解码器，这两种容器不受影响。

13. **标识符与数值的跨边界类型**：是否改用 bigint 或 `dangerously_cast_bigints_to_number` 来简化导出？
    - Decision：保持 §2.5 的决定。所有标识符以字符串跨边界，其余数值使用有界 `u32` / `f64`；任何导出类型都不出现 64 位整数。

14. **Agent 能看到多选的曲目**：原来的 `AgentContext` 只带一个 `InspectorContext`，多选的曲目发不出去。
    - Decision：`AgentContext` 增加可选的 `selectedTracks`（`SelectedTracks { ids, total }`）：`ids` 按选择顺序最多 200 个，`total` 是选中总数，大于 `ids` 的长度表示被截断（“选中全部匹配”也走这里：前 200 个加总数）。单选仍用 `selection`；多选时 `selection` 为 `null`。`message_send` 在 `ids` 超过 200 个、含重复或 `total` 小于 `ids` 的长度时返回 `invalid-argument`（`field` 为 `context.selectedTracks`）。Agent 拿到被截断的选择时必须向用户确认范围，不得假设 `ids` 就是全部。

15. **退出请求的 `not-found`**：`app_quit_ack` 与 `app_confirm_quit` 对未知请求 ID 返回 `not-found`，但 §3.2 的 `kind` 集合里没有合适的值。
    - Decision：新增 `kind = request`，`id` 是 `requestId`。

16. **实现后与依赖版本对齐的四处修正**：capability 文件按 Tauri 惯例是 `capabilities/default.json`（标识符 `default`）；tauri-specta 2.0.0-rc.29 生成的事件 accessor 由事件名转成驼峰（`events.mmQuitRequested`），不是由 Rust 类型名得到；开发 CSP 与 `devUrl` 用 Vite 的默认端口 5173；生成的绑定文件放在前端的 `src/lib/api/bindings.ts`。
    - Decision：以上均已写入 §2.11、§5.2、§5.3、§5.4。

17. **专辑与艺术家标识的来源**：实现 `mm-app` 时发现，契约要求的“对规范化后的名字取 BLAKE3”与 `mm-core` 已有的分组规则重复，而且核心的分组键并不是十六进制。
    - Decision：分组规则只在 `mm-core` 里有一份；`AlbumId` 与 `ArtistId` 是“带版本的域前缀 + NUL + 核心分组键”的 BLAKE3 前 16 字节，32 个小写十六进制字符，对前端不透明，前端不得解析。哈希用密码学哈希而不是 FNV，因为分组键来自不可信的标签文字，可以被刻意制造碰撞。`ArtistSummary.albumCount` 是该艺术家全部曲目所属的不同专辑分组的个数，与 `ArtistDetail.albums` 的长度永远相等。`LibraryRoot.lastScanAt` 与 `Overview.lastScanAt` 由核心在扫描正常结束时写入，从未扫描过为 `null`。核心提供契约允许的全部查询（多键排序及默认次序、多容器、按原因的需要关注、任意标签键缺失、搜索字段限制），应用层不复制查询引擎，也不拒绝契约允许的查询。

18. **转码预设标识符的唯一来源**：契约原来写八个标识符（`mp3-320`、`mp3-v0`、`wav-16`、`wav-24` 等），`mm-media` 与 Agent 工具里是七个（`mp3-cbr-320`、`mp3-vbr-0`、`wav` 等），`wav` 会跟随源文件位深。
    - Decision：以 `mm-media` 的七个为准，契约、`mm-media`、`mm-tools`、前端夹具与 Paraglide 文案都用这一套。前端夹具与文案的改名等第二波页面任务全部验收后做一次（W2-I），避免打断正在进行的页面工作。

19. **`provider_delete` 与缓存命令的错误码**：`cache_status`、`cache_clear` 在设置行读取失败时返回 `database-error`（契约原来只列了 `io-error`），`provider_delete` 在行已删除、密钥也已清除之后第二次清密钥失败时仍返回 `keyring-error`（用户重试会得到 `not-found`）。
    - Decision：接受。三条命令的错误列表补上对应的码。

20. **任务事件与任务命令的几处边界**：任务事件的 `seq` 从 0 还是 1 开始，空的根集合算不算全库，没有失败项的任务能不能重试。
    - Decision：`seq` 每个任务从 1 开始连续递增，0 是“还没见过任何事件”的哨兵，前端夹具与消费者按此；`library_rescan` 的空数组是 `invalid-argument`，只有 `null` 表示全部根；`task_retry` 在源任务没有失败项时返回 `invalid-argument`（`field = taskId`，`reason = no-failed-items`）。多个根的一次重扫，`processed` 跨根累计、不倒退，`total` 随每个根遍历完成而增加（因此可能在任务中途变大）。

21. **转码默认输出会被扫描器重新导入**：`transcode_start` 在没有给出输出目录时写到源文件旁的 `transcoded/<预设>/`，这个位置在库根目录里面，下一次扫描会把转出的文件当作新曲目导入，库里出现重复（决策 8 明确说过要避免污染库）。
    - Decision：目录遍历（库扫描、对文件夹的导入）不进入名字恰好是七个预设标识符之一、且父目录名恰好是 `transcoded` 的目录（两个名字都按 ASCII 不区分大小写比较，因为 macOS 的默认文件系统不区分大小写）；预设标识符取自 `mm-media`，不再另存一份。用户明确指定的库根或导入路径从不被跳过，即使它位于这样的目录里；名字是 `transcoded` 但里面是别的内容的目录，或者叫预设名但父目录不叫 `transcoded` 的目录，照常扫描。规则生效之前已经被导入的这类文件，在下一次重扫时会变成“缺失”，由用户移除。

以上决定均已生效。唯一仍待外部验证的是 G12 的 Windows 结论（CI / 真机），它不改变任何命令或类型。
