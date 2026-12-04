# 应用装配层 `mm-app` 规格

本文是 `crates/app`（包名 `mm-app`）的约束文档，和 IPC 契约（`2026-11-15-ipc-contract.md`）、Agent 工具规格（`2026-11-15-agent-tools.md`）一起构成实现依据。契约规定命令的形状，本文规定谁来实现、怎么装配、哪些规则不能破。

## 1. 目标与边界

- `mm-app` 装配全部应用逻辑：音乐库、设置、供应商与密钥、skill、编辑与撤销、任务、转码、会话运行器、MCP。它在 Tauri 之下，**不依赖** `tauri`、`tauri-specta` 或任何窗口概念。
- Tauri 命令是它的薄封装：解包参数、调用同名方法、把返回值或 `AppError` 交给 IPC，里面没有业务逻辑。`src-tauri` 只依赖 `mm-app` 与 `mm-api`，不直接依赖其他应用 crate。
- 命令的参数与返回值就是 `mm-api` 的类型。`i64` 主键只存在于 `mm-app` 内部，进出公开方法时用 `From<i64>` / `Into<i64>` 转换；公开方法签名里不出现裸的 `i64` 标识符。
- 无窗口可测：全部行为都能在测试里用假的 `Host`、临时目录和内存密钥库运行。真实端点验收（W3-E）也是这种方式。

## 2. 依赖方向

```
src-tauri ──► mm-app ──► mm-api
                 ├──► mm-core
                 ├──► mm-session ──► mm-core, agent
                 ├──► mm-tools   ──► mm-core, mm-edit, agent
                 ├──► mm-edit    ──► mm-taglib
                 ├──► mm-media   ──► mm-taglib
                 ├──► mm-mcp     ──► agent
                 └──► skills, agent
```

只有 `mm-app` 同时依赖它们。其他 crate 之间保持现有的依赖，不新增。

## 3. 对外形状

- `App`：可克隆（内部是 `Arc`），`App::open(config: AppConfig, host: Arc<dyn Host>).await -> Result<App, AppError>`。
- `AppConfig`：`data_dir`、`ffmpeg`、`ffprobe`（sidecar 路径，由壳传入）、`secrets: Arc<dyn SecretStore>`（生产是系统钥匙串，测试是内存实现）、MCP 的测试选项（允许内网主机、额外根证书）。没有全局状态，没有环境变量读取。
- `Host`（由壳实现，测试用记录型假实现）：
  - `emit(AppEvent)`，`AppEvent` 是 `TaskEvent`、`LibraryChanged`、`SettingsChanged`、`McpStatus` 四种（契约 §5.2，退出请求不经过它）；
  - `reveal_in_file_manager(path)`；
  - `open_url(url)`（OAuth 打开浏览器）；
  - `shell_info()`（壳的版本、操作系统等 `app_info` 需要的字段）。
- 流式命令：`message_send(..., sink: Arc<dyn AgentSink>)`。`AgentSink::send(AgentStreamItem)` 返回错误表示前端已离开，实现必须按契约 §2.7 终止这次 run 并保存已有内容。
- 每条契约命令（§4）在 `App` 上有一个**同名**的 `pub async fn`，参数是契约列出的参数（去掉 Channel，换成 `sink`），返回契约列出的类型。只有三个退出命令（`app_set_quit_guard`、`app_quit_ack`、`app_confirm_quit`）属于壳，不在 `mm-app`。
- 契约面测试：解析契约 §4 的命令名，要求每个名字（除三个退出命令）在 `crates/app/src` 里有同名的 `pub async fn`。实现分单元落地，测试带一张“尚未实现”的名单，最后一个单元把它清空。
- 媒体：`App::media()` 返回解析器，按 id 解析 `/track`、`/transcoded`、`/cover`、`/task-output`，返回中立的结构（路径与类型与 ETag，或封面字节），壳把它适配成 `media:` 协议的来源。路径规范化、必须位于某个库根或任务输出目录内、符号链接逃逸一律拒绝，这些检查在 `mm-app` 里，不在壳里（契约 §5.1 的安全性条款）。

## 3.1 数据目录

| 路径（相对 `data_dir`） | 内容 |
|---|---|
| `music-manage.db`（含 `-wal`、`-shm`） | SQLite，`mm-core` 打开 |
| `covers/` | 封面缩略图与大图缓存 |
| `playback-cache/` | `mm-media` 的 FLAC 播放缓存 |
| `skills/` | 用户 skill 根目录（`skills` crate 的 `user_root`） |
| `secrets/` | `LargeValueStore` 的大值目录（OAuth 令牌等超过钥匙串上限的值） |
| `edit-snapshots/<batchId>/<trackId>.cover` | 撤销用的封面原图字节；标签快照以 JSON 存在 `edit_items` |

启动时创建缺失的目录；`mm-edit` 的 `clean_stale_temps` 对每个库根跑一次（单实例进程，安全）。

## 4. 错误映射

- 每个下游错误类型（`mm_core::Error`、`mm_edit` 的编辑错误、`mm_media::Error`、`mm_mcp::Error`、`mm_session::Error`、`skills::Error`、钥匙串错误）都有一个 `From` 或映射函数到 `AppError`，**穷尽匹配**，下游新增变体时编译失败。
- 错误码与 `params` 键完全按契约 §3.2；`debug` 放底层错误文本（含因果链），永远不用于显示。
- 映射表要有测试：每一行至少一个用例，断言码、`params` 和 `debug` 非空。找不到合适的码时用 `internal`，并在 `params.operation` 里写命令名，不要发明新码。

## 5. 写入互斥

- 库写入任务（import、scan）同一时刻最多一个；`roots_add`、`roots_remove`、`library_remove_tracks` 在它们运行时返回 `busy`，`params.id` 是该任务（契约 §2.8）。
- `mm-tools` 的写工具已经持有进程级写锁 `ToolContext::lock_writes`。注入给工具的服务实现**不得**再取这把锁，它不可重入。
- 界面发起的编辑与 Agent 工具发起的编辑走同一个编辑引擎，文件级串行靠 `mm-edit` 的按文件锁，批次落库是一个事务。
- `TranscodePreset`（`mm-tools`）与 `mm_media::Preset` 之间用穷尽匹配互转，并有一个测试比对七个标识符。

## 6. 任务

- 一个任务注册表统一 import、scan、transcode：分配 `TaskId`（进程内递增）、状态机（契约 §3.7）、`seq` 单调递增的 `TaskEvent`、取消、重试、报告。每个任务的进度事件最多每 100 ms 一条（契约 §2.10），终态事件一定发送。
- 已结束的任务保留在内存里，最多 500 个，不持久化（MVP）。
- 取消只终止任务，不删除已有输出，不回滚已写入的标签。

## 7. 密钥

- 密钥库是 `LargeValueStore` 包着系统钥匙串。供应商密钥的键是 `provider/<id>/api-key`，MCP 的键是 `mcp/<serverId>/<name>`。
- 前端永远拿不到密钥：`provider_set_key` 只写，`Provider` 只带“是否已配置”与契约规定的提示字段。删除供应商同时删除密钥。
- 测试用内存实现；碰真实钥匙串的测试带 `#[ignore]`，测试前后检查钥匙串里没有残留条目。

## 8. 会话运行器

- 每个会话同时一个 run，其他会话并行。`message_send` 校验文本长度与 `AgentContext`（`selectedTracks` 的规则见契约 §3.10），检查供应商与密钥（缺失返回 `secret-missing`），经 `SessionStore::begin_run` 存下用户消息后**立即**返回 `SendReceipt`，run 在后台任务里跑。
- 每次 run 新建一个 `agent::Agent`：`mm-tools` 的全部工具、已连接 MCP 服务器的工具、skill 集合。`agent::AgentEvent` 到 `AgentStreamKind` 的映射按契约 §3.10 的派生表逐条实现，做成纯函数加表驱动测试；工具状态、耗时、`undoBatchId` 在这里合成。
- `AgentContext` 只进入**这一次 run 的系统提示后缀**，不写进消息表，历史回放时模型看不到旧的上下文。这样存下的用户消息始终是用户原文。
- 取消：`cancel_agent_run` 中断模型流与进行中的工具，未执行的调用标记为已取消，已产生的文本保留，调用 `cancel_run`。前端离开（`sink` 报错）按同样方式处理。
- 自动压缩：按 `ContextPolicy` 在 run 之前判断；摘要器用同一个供应商和模型，指令用 `COMPACTION_INSTRUCTION`；压缩状态经流推给前端，失败不改变任何内容。
- 历史展示：`messages_get` 隐藏 `StoredMessage::is_skill_expansion()` 为真的行。

## 9. MCP

- 配置持久化在 `mcp_servers` 表。现有实体只有 stdio 时代的列，没有认证、`allow_insecure_http` 等字段；实现 MCP 的单元可以修改该实体文件（只加列，不改已有列的含义）并补测试。
- 服务器名清理后必须唯一，用 `tool_name_prefix` 检测冲突，冲突时拒绝保存（`already-exists`）。
- 连接、断线重连、状态事件（每次迁移一条）、OAuth（`Host::open_url` 打开浏览器，每个服务器同时一个流程，5 分钟超时）。一次 run 开始时取已连接服务器的工具快照，run 中途的连接变化不影响这次 run。

## 10. 测试

- 默认测试不碰网络：供应商的连接测试与模型列表用本地 HTTP 假服务器；MCP 用本地假服务器。
- 真实端点测试带 `#[ignore]`，只读环境变量 `MM_DEV_BASE_URL` 与 `MM_DEV_API_KEY`，不写入任何文件。
- 每个单元带：按它负责的命令分组的服务测试、错误映射测试、契约面测试的名单更新。

## 11. 单元划分

| 单元 | 内容 |
|---|---|
| a1 | crate 骨架：`App`、`AppConfig`、`Host`、`AgentSink`，数据目录，错误映射，标识符转换，设置（取、写、重置与事件），音乐库读取与聚合（查询、计数、概览、曲目详情、专辑、艺术家），库根（列表、添加、移除，不含扫描任务），`library_remove_tracks`，契约面测试 |
| a2 | 供应商（保存、删除、写密钥、连接测试、模型列表），skill 命令（列表、安装、移除、诊断、斜杠命令），队列读写，预设列表与播放缓存状态，`playable_info`，媒体解析器，`app_info`，`app_reveal_data_dir` |
| b | 编辑引擎（`update_tags`、`set_cover`、`undo_batch`、批次读取，实现 `mm-tools` 的三个服务 trait），任务注册表，导入、扫描、重扫、转码任务与重试，`roots_add` 之后的首次扫描 |
| c | 会话与会话运行器、`AgentContext`、流式映射、取消、自动压缩、`ToolContext` 装配 |
| d | MCP 管理 |
