# AI 对话与 Agent 实施计划

> v2 · 2026-11-15 · 关联：[desktop-redesign.md](desktop-redesign.md)
>
> 状态：已采用 rig；`crates/agent` 与 `crates/skills` 已实现，并在三种协议下实测。

## 1. 需求理解

用户在桌面应用里用聊天的方式，让 AI 调用内置工具、skill 和 MCP 工具，查询并修改本地音乐库。

| 编号 | 需求 | 设计约束 |
|---|---|---|
| R1 | 自带 Key，多供应商，像 AI SDK 一样可扩展 | 统一的模型接口；会话内容不绑定某一家协议 |
| R2 | 流式聊天 | 文本、推理摘要、工具调用过程逐步推送到界面 |
| R3 | 内置工具、skill、MCP 工具 | 三者进入同一个工具集合，由同一个循环调度 |
| R4 | 修改音乐库要可挽回 | 不做审批；每次写入生成撤销批次；不提供删除文件 |
| R5 | 对话可以很长，也可以恢复 | 会话持久化；裁剪旧工具结果；接近上下文上限时自动压缩 |
| R6 | 随时可以打断 | 取消后历史仍然合法 |
| R7 | 界面推迟，但核心要先能用 | 开发期提供命令行聊天，与将来的界面共用同一套事件 |
| R8 | 隐私 | Key 只在 Rust 内；OpenAI Responses 默认 `store: false` |

## 2. 已确认的决定

| 项目 | 决定 |
|---|---|
| 协议 | 先支持 OpenAI Responses 与 OpenAI Chat Completions 兼容；Anthropic 推迟 |
| 审批 | 不做权限模式与审批，工具直接执行；安全靠撤销 |
| 上限 | 不限制单次运行的步数与单批写入数量 |
| Skill | 支持，包含内置 skill 与用户自行添加的 skill |
| MCP | 只支持远程 HTTP（Streamable HTTP）与标准 OAuth；不支持本地进程方式 |
| TagLib | 不用自带的 tag_c，自写完整 C 包装 |
| Agent 框架 | 采用 rig 0.46，封装在 `crates/agent` |
| 开发期验证端点 | 用户提供的 OpenAI 兼容端点，模型 `gpt-6.1-sol`；Key 只存放在仓库外的临时文件中 |

## 3. 当前进度

| crate | 内容 | 验证 |
|---|---|---|
| `agent` | rig 封装、应用工具适配、skill 接入、事件流、不限轮数 | 6 个离线测试；三种协议真实端点实测 |
| `skills` | Agent Skills 的加载、目录、激活、资源读取、`/skill` 命令、安装与删除 | 9 个离线测试 |

真实端点实测（模型 gpt-6.1-sol）：

| 协议 | "给我一份音乐库报告" | `/library-report` |
|---|---|---|
| OpenAI Responses | 自行激活 skill，调用工具，按格式回答 | 注入 skill 后按格式回答 |
| Chat Completions | 同上 | 同上 |
| Anthropic Messages | 同上 | 同上 |

运行示例：

```bash
AGENT_API_KEY=... AGENT_BASE_URL=https://.../v1 AGENT_MODEL=gpt-6.1-sol AGENT_PROTOCOL=responses cargo run -p agent --example chat -- "给我一份音乐库报告"
```

Anthropic 协议的 `AGENT_BASE_URL` 不带 `/v1`。

自写的 `ai` crate（OpenAI Responses 与 Chat Completions 兼容适配器）曾在真实端点验证通过；采用 rig 后已删除，模型协议全部由 rig 提供。rig 为 DeepSeek、Moonshot 等厂商提供了各自的 dialect，具体行为在接入这些厂商时再验证。

## 4. Agent 框架：已采用 rig

### 4.1 rig 的实测与核对结果

| 项目 | 结果 |
|---|---|
| 版本 | rig-core / rig-agent / rig-memory 0.46.0（2026-10-31），9.1k star，MIT，非常活跃 |
| 版本变动 | 2026-08-17 到 10-31 发布了 0.42 到 0.46 四个破坏性小版本 |
| 最低 Rust 版本 | 1.97.1，本机 stable 为 1.94.0，需要升级 |
| 规模 | rig-core 约 14.5 万行，rig-agent 约 3.9 万行，rig-memory 约 1 万行 |
| 最小 agent 的构建 | release 编译 68 秒，二进制 12.6 MB；对照我们的 `ai` 示例为 35 秒、7.2 MB |
| 真实端点 | Responses 与 Chat Completions 两种协议下，工具调用加最终回答的多轮流程都正常 |
| Anthropic 协议 | rig 的 Anthropic 实现经代理的 `/v1/messages` 跑通工具往返（模型 gpt-6.1-sol）；该代理上的 Claude（上游余额用尽、缺会话头）与 deepseek-flash（缺会话头）不可用，尚未用真实 Claude 或 DeepSeek 后端验证 |
| 供应商 | 内置 20 多家：OpenAI（Responses 与 Chat）、DeepSeek、Moonshot、Ollama、OpenRouter、Gemini、Anthropic、xAI、Mistral 等；自定义地址用 `OpenAIConfig::with_base_url` |
| Agent | 多轮流式运行、类型化工具与动态工具、钩子（模型调用前后、工具派发、结果）、可选轮数上限、工具并发、无效工具调用的恢复、丢弃 future 即取消、按标签路由模型、可序列化的运行状态 |
| 会话 | rig-memory：会话日志、压缩、分叉；存储接口 `AsyncStore` 可自行实现 |
| MCP | 官方 rig-rmcp 0.46.0，基于 rmcp 3.5 及以上，把 MCP 工具接成 rig 工具 |
| Skill | 没有 Agent Skills 规范的实现（源码里的 skill 只指 Anthropic 服务端容器），需要自己做 |
| SQLite 存储 | 官方 rig-sqlite 依赖 rusqlite 0.32，会与 SeaORM 的 sqlx 争同一个 SQLite 底层库，不能用；需在 SeaORM 上实现 `AsyncStore` |
| 流式事件语义 | 工具调用与结果在一批工具全部执行完后才推出；实时显示"正在执行"需要用钩子 |

### 4.2 两条路线对比

| 维度 | 采用 rig | 自研 agent |
|---|---|---|
| 供应商覆盖 | 立即获得 20 多家，含将来要做的 Anthropic | 目前两种协议，其余逐个手写 |
| Agent 功能 | 循环、钩子、取消、并发、路由、会话、压缩、分叉都现成 | 约 1,000 行循环加约 600 行会话层，需要自己写和测 |
| 已写的 `ai` crate | 不再需要，可以删除，避免两套模型层 | 继续作为模型层 |
| 维护成本 | 每两三周一个破坏性版本，需要锁版本并定期升级；最低 Rust 版本会跟着提高 | 代码少、完全掌控，但功能要自己补 |
| 可调试性 | 抽象层多（wire、transport、handler、effect），出问题时要读大量源码 | 代码量小，容易定位 |
| 会话兼容 | 官方说明跨版本的运行状态不保证兼容；会话日志有迁移机制但尚无迁移步骤 | 格式由我们自己定义 |
| 体积 | 最小 agent 比我们的示例多约 5 MB、编译多约 30 秒 | 更小 |
| 仍需自己做的 | Skill 系统、MCP OAuth 接入、SeaORM 会话存储、界面事件适配、音乐库工具 | 同左，另加 Agent 循环与会话层 |

### 4.3 结论

已采用 rig（2026-11-15），隔离在 `crates/agent` 内：
- **锁定版本**：精确锁定 rig 版本，升级单独提交，并用录制的样本做回归测试。
- **事件隔离**：界面只看到我们自己的事件类型，不直接依赖 rig 的类型。
- **存储隔离**：会话存储用我们自己的 SeaORM 实现。
- **工具链**：项目的 Rust 版本固定到 1.97.1 或更新。
- **删除 `ai` crate**：已删除，避免维护两套模型层。

理由：主人的目标是"像 AI SDK 一样支持多种供应商、内置 agent 全套功能"，rig 已经覆盖了大部分，并且在真实端点验证可用。主要代价是版本变动快，可以用锁版本加隔离层控制。


## 5. Skill 系统设计

遵循 Agent Skills 规范（agentskills.io）。

- **格式**：一个目录，必须包含 `SKILL.md`。YAML 头部要求 `name`（1–64 字符，小写字母、数字、连字符）和 `description`（1–1024 字符）；可选 `license`、`compatibility`、`metadata`、`allowed-tools`。正文是 Markdown 指令。可附带 `references/`、`assets/`、`scripts/`。
- **来源**：
  - 内置 skill：随应用打包，用 `include_str!` 编入二进制。
  - 用户 skill：应用数据目录下的 `skills/`。用户通过"导入文件夹"添加：校验 `SKILL.md` 后复制进来；删除即移除该目录。
  - 同名时用户 skill 覆盖内置 skill，并记录警告。
- **解析**：宽松校验。名称与目录不一致、名称过长只警告；缺少描述或 YAML 完全无法解析时跳过并记录诊断。对未加引号、含冒号的值做一次修正后重试。YAML 解析用 serde-saphyr 2.1。
- **渐进加载**：
  - 第一层：所有 skill 的名称和描述写进 `activate_skill` 工具的描述，并把参数限定为合法名称的枚举。没有 skill 时不注册该工具。
  - 第二层：模型调用 `activate_skill` 后，返回去掉头部的正文，用 `<skill_content name="...">` 包裹，附上资源文件清单（不读取内容）。
  - 第三层：模型用 `read_skill_file(name, path)` 按需读取资源，路径限制在该 skill 的目录内。
- **用户显式激活**：聊天输入 `/skill-name` 时，由应用直接把该 skill 的内容注入对话。
- **脚本**：应用不提供命令执行工具，`scripts/` 中的脚本不会被执行；界面上标注这一点。
- **上下文管理**：压缩与裁剪时保留已激活的 skill 内容；同一会话内重复激活时只返回简短提示。

- **实现状态**：`crates/skills` 已完成，不依赖 Agent 框架；剩下的是接入 Agent 和编写内置 skill。

### 5.1 内置 skill 清单（草案）

内置 skill 用来告诉模型"某一类工作应该按什么步骤做"。它们依赖的音乐库工具做好后再编写正文。

| skill | 指导的工作流 | 主要用到的工具 |
|---|---|---|
| `tag-conventions` | 标签书写规范：艺术家与专辑艺术家、多值分隔、音轨号与碟号格式、年份、流派、简繁体。其他 skill 修改标签前都引用它 | 无，纯规范说明 |
| `album-cleanup` | 整理一张专辑：核对曲目数，补齐音轨号和碟号，统一专辑艺术家与年份，检查封面 | `search_tracks`、`get_tracks`、`update_tags`、`set_cover` |
| `artist-normalization` | 统一艺术家写法：列出写法统计，分组确认，批量修改，汇报撤销批次 | `list_values`、`search_tracks`、`update_tags` |
| `library-health-check` | 音乐库体检：找缺失字段、缺封面、低码率、疑似重复；只出报告，不修改 | `library_overview`、`search_tracks` |
| `import-new-music` | 导入新音乐后的标准流程：导入、体检、按规范修正 | `import_paths`、`search_tracks`、`update_tags` |
| `transcode-for-device` | 为特定设备转码：选择预设，保留标签与封面，确定输出位置 | `search_tracks`、`transcode`、`list_jobs` |
| `metadata-lookup` | 借助 MCP 在线资料（如 MusicBrainz）核对和补全元数据；注明来源，不确定时先问用户 | MCP 工具、`update_tags` |

## 6. MCP 设计（只支持 HTTP 与 OAuth）

依据 MCP 规范 2026-07-28 与 rmcp 3.10。

- **传输**：Streamable HTTP。连接时用 rmcp 的生命周期自动模式：优先 2026-07-28 协议，旧服务器回退到 2025-11-25。新协议没有会话 ID，工具列表变化通过订阅接收；旧协议用会话与 SSE。
- **鉴权方式**：
  - 不需要鉴权：直接连接。
  - 静态 Token 或自定义请求头：用户手动填写，存钥匙串。
  - 标准 OAuth：收到 401 后，按受保护资源元数据（RFC 9728）和授权服务器元数据（RFC 8414）发现授权服务器；使用 PKCE S256；授权与换取 token 时都带 `resource` 参数；校验 `iss`。
- **客户端注册顺序**：
  1. 用户提供的预注册 client_id（及可选 secret）。
  2. Client ID Metadata Document：需要在一个 HTTPS 地址托管一份客户端元数据 JSON。
  3. 动态注册（规范已标为不推荐，作为兜底）。
- **回调**：本机回环地址 `http://127.0.0.1:{端口}/callback`，每次授权临时开一个监听，带超时，收到第一个合法回调后关闭；用系统浏览器打开授权页面。
- **Token 存储**：实现 rmcp 的 `CredentialStore`，存系统钥匙串，按（服务器地址, issuer）区分。Windows 凭据管理器单条上限 2560 字节，超出时把数据加密存文件、只把密钥放进钥匙串。
- **刷新**：rmcp 在到期前 30 秒自动刷新；收到 401 会静默刷新重试一次。并发刷新需要串行化。
- **权限不足**：收到 403 `insufficient_scope` 时 rmcp 不会自动处理，由应用发起一次增加 scope 的重新授权。
- **企业内网**：rmcp 默认拒绝解析到私网地址的元数据主机，内网授权服务器需要显式放开。
- **接入 Agent**：采用 rig 时用 rig-rmcp 把 MCP 工具转成 rig 工具；自研时自己转换。工具名映射为 `mcp__{server}__{tool}`。MCP 服务器提供的工具名、描述和输入 schema 是不可信数据，不是指令；系统提示第 2 条写明这一点。

## 7. 实施阶段

| 阶段 | 内容 | 状态 |
|---|---|---|
| A | 模型层：Responses 与 Chat Completions 兼容 | 已完成，真实端点验证 |
| B | Agent 框架：采用 rig，`crates/agent` | 已完成，三种协议实测 |
| C | `taglib` crate（自写 C 包装）与最小音乐库（SeaORM、导入、查询、写入、撤销） | 待开始 |
| D | 内置工具 + 命令行聊天：第一个端到端里程碑 | 待开始 |
| E | Skill 系统：内置与用户 skill、`activate_skill`、`read_skill_file`、`/skill` 激活 | 已接入 Agent 并实测；待编写内置 skill |
| F | 会话层：SeaORM 存储、恢复、裁剪与压缩 | 待开始 |
| G | MCP：HTTP、OAuth、钥匙串、工具合并 | 待开始 |
| H | Anthropic 原生协议 | 由 rig 提供，协议链路已实测；真实 Claude 后端待验证 |
| I | Tauri 外壳与聊天界面 | 推迟 |

## 8. 验收用的对话场景

| 场景 | 期望 |
|---|---|
| "把《范特西》的音轨号按文件名顺序补齐" | 查询后写入，返回撤销批次 |
| "库里哪些专辑没有封面？" | 只读查询，分页返回 |
| "把'周杰倫'统一成'周杰伦'" | 先列出各种写法的数量，再批量修改 |
| "/tag-conventions 按规范整理这张专辑" | 注入该 skill，按其中的规则修改 |
| "用 MusicBrainz 查这张专辑的发行年份并写入" | 调用已授权的 MCP 工具查询，再用内置工具写入 |
| 运行中点停止 | 立即停止；历史合法，可以继续对话 |
| "撤销刚才的修改" | 调用 `undo_edit`，文件恢复原样 |

## 9. 待确认

1. 是否需要为 MCP 的 Client ID Metadata Document 准备一个 HTTPS 托管地址；没有的话，对不支持动态注册的服务器只能让用户填写 client_id。
2. 内置 skill 清单（§5.1）是否覆盖了想要的工作流。
3. 用于验证真实 Claude 或 DeepSeek 后端的直连 Key（当前代理上这两类模型不可用）。

## 附录：推迟的 Anthropic 原生协议要点

调研时记录，实现时以 Anthropic 当时的文档为准：

- 请求头 `anthropic-version: 2026-10-21`；不发送 `temperature` / `top_p` / `top_k`。
- 推理用 `thinking: {type: "adaptive"}`，用 `output_config.effort` 调节深度；要显示推理摘要时设 `display: "summarized"`。
- `tool_choice` 只用 `auto`，较新的模型对强制工具调用返回 400。
- 助手消息里的 thinking 块要原样保存、原样回传，历史只追加。
- 流式请求时给工具设置 `eager_input_streaming: true`，执行前校验入参；`stop_reason` 为 `max_tokens` 或 `refusal` 时不执行该轮工具。
- 同一轮的多个工具结果放在同一条 user 消息里返回，失败的用 `is_error: true`。
- 走 OpenAI 兼容接口会丢失推理内容和提示缓存，所以 Claude 必须走原生协议。
