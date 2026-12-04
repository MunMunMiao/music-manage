# Music Manage 暂停检查点（第二次）

> 保存时间：2026-11-16 10:31:52 -0800
> 状态：主人要求“完成 d 工作流后，保存进度，暂停开发”。d 工作流已经结束，开发已暂停，没有安排自动恢复。
> 恢复条件：主人明确要求继续后，才可以恢复 agent、命令或工作流。
> 上一次暂停的记录见 [第一次暂停检查点](2026-11-16-pause-checkpoint.md)。那次的未完成项（b3b、c1）已在接力后验收。

## 1. 暂停时的实际状态

- d（W3-D，MCP 管理）的工作流已正常结束，状态为 `ok-after-fix`。runId 为 `wf_b9597dc1-5da`，共 4 个 agent：实现、独立测试、修复、复测。
- **lead 还没有审查 d**。门禁、代码阅读、变异检查和 §6 验收记录都要在恢复后做，所以 d 不能算验收通过。
- **`cargo test -p mm-app` 现在是红的，而且是有意为之。** 复测员发现修复引入了次要缺陷 D8，在 `crates/app/tests/adversarial_w3d_mcp_second_pass.rs` 留下两条故意失败的复现测试。lead 暂停前单独跑了这个测试文件：1 条通过，2 条失败，与报告一致。这两条测试是：
  - `a_failed_header_replacement_keeps_the_old_headers_usable`
  - `a_failed_header_write_does_not_list_names_that_hold_no_value`
- 暂停检查时，本项目没有 cargo、rustc、测试二进制、假服务器或其他工作流在运行。
- 没有提交、推送、暂存或重置任何代码。整个 Rust 工作区在 git 里仍是未跟踪状态。

## 2. 本次接力期间已验收的工作

详细记录以 [开发任务清单](2026-11-15-development-todolist.md) §6 为准。

| 单元 | 结论 | 要点 |
|---|---|---|
| W3-D0 b3b（转码跟进） | lead 验收通过 | 见 §6 “W3-D0 b3b、c1” 一行 |
| W3-D0 c1（会话与消息渲染、run 标记） | lead 验收通过 | 三轮测试；19 处变异抓住 17 处，存活的 2 处已判定 |
| W3-D0 c2（Agent 运行） | lead 验收通过 | 见 §6 “W3-D0 c2” 一行，摘要如下 |

c2 摘要：

- **lead 定向返工一轮**：
  - 未知工具改为把可用工具列表回给模型，run 继续；
  - 取消或失败时的部分历史按模型调用切分；
  - 所有 agent 都在阻塞线程构建，并与停止信号竞速；
  - 启动时后台预热首个 agent；
  - 关闭时所有 run 共用一个期限；
  - 补上 OpenAI Responses 协议的覆盖。
- **lead 复核中修掉的问题**：一条不稳定测试；补测后杀掉 5 处存活变异；修复 `RunSlot` 释放顺序的竞态。
- **最终门禁**：agent、mm-session、mm-app 共 774 个测试通过，0 失败，3 个忽略。
- **开发端点冒烟**：Chat 协议，以及 Responses 协议的“取消后续发”，都通过。

## 3. d 工作流的结果（未经 lead 审查）

结果都来自 worker 报告，lead 只核实了 D8 的两条失败测试。完整返回值在 `.claude/checkpoints/2026-11-16-resume/logs/d.output.json`。

**实现**

- 代码在 `crates/app/src/mcp/`，包括 commands、store、validate、manager、attempt、reconnect、oauth、status、connection、failure、secrets、tools。
- `mcp_servers` 实体增加了带默认值的列：auth_kind、registration、client_id、cimd_url、allow_insecure_http、secret_configured、header_names。
- 密钥存放位置：
  - 令牌在 `mcp/<id>/token`；
  - 客户端密钥在 `mcp/<id>/client-secret`；
  - 头部值在 `mcp/<id>/header/<小写名>`；
  - mm-mcp 自己的 OAuth 凭据键登记在 `mcp/<id>/oauth-keys`。
- 启动时在后台连接已启用的服务器。
- 重连：退避从 1 秒加倍到 60 秒，最多 10 次；另有每 60 秒一次的存活探测。OAuth 有 5 分钟期限。
- `App::mcp_tools_snapshot` 只读内存。上限为每台服务器 64 个工具、总共 100 个，描述截到 2,000 字符，超过 32 KiB 的 schema 不提供给模型。这些上限是实现者自定的，brief 没有规定。
- 契约面测试的 `NOT_IMPLEMENTED` 已清空。
- 新增依赖都是锁文件里已有的版本：
  - 正常依赖：tokio-util、url；
  - 仅测试用：axum、base64、http、rmcp `=3.10.0`、sha2。

**首轮独立测试判失败**，报了 2 处主要缺陷和 5 处次要缺陷：

- 主要缺陷 D1：保存或删除被拒时，已经停掉了正在等待的重试。
- 主要缺陷 D2：用户断开连接时，可能被排在配置锁后面的重试抢先。
- 其余次要缺陷：头部写入失败后留下孤儿密钥、关闭时各阶段各自计时、前缀冲突的报错没有说明原因、URL 查询串可能携带密钥、改动超出了自己负责的路径。

**修复一轮后复测判通过**：

- D1 到 D5 已修复并核实。D6 只在 README 里写明，代码未改。
- 新增次要缺陷 D8：`mcp_set_secret` 会先把头部名写进行，再逐个写入值。中途写入失败时，行里会留下从未写入值的名字。
  - 后果一：`mcp_servers_list` 会报出一个其实没有值的头部名。
  - 后果二：原本能用的服务器会连不上，报 keyring-error。
  - 再成功执行一次 `mcp_set_secret` 就能恢复。
  - 修复思路：先写入所有值，成功后再记录名字；失败时只删掉本次写入的键，或者把行里的名字恢复原样。
- 新增次要缺陷 D9：`crates/app/README.md` 第 456 行附近还写着“任务注册表有自己的期限”，与改成共用期限后的实现矛盾。

**worker 报告的门禁**（复测员在加入 D8 测试之前跑的）：

- mm-core：218 个测试通过，4 个忽略。
- mm-app：770 个测试通过，3 个忽略，0 失败。
- fmt、clippy 通过。

## 4. 等 lead 或主人决定的事项

1. **D7**：`crates/core/tests/adversarial_storage.rs` 第 636 行附近加了一行 `..Default::default()`。没有这一行，新增的实体列无法编译。需要决定这一改动保留在哪个单元名下。lead 倾向直接保留并在 §6 记录。
2. **D6**：MCP URL 带查询串时，查询串会明文保存，也可能出现在网络错误里。现状是接受并在 README 写明。是否改为拒绝，需要决定。
3. **契约 4.9 与规格不一致**：`mcp_connect` 认证失败时，契约写的状态是 `error`，规格的状态表写的是 `auth-required`。实现用的是 `auth-required`，改动只需一处。需要确认前端以哪个为准。
4. **机密 OAuth 客户端暂不可用**：客户端密钥已经保存，但 mm-mcp 的 `McpAuth::OAuth` 没有 client secret 字段，发不出去。需要给 mm-mcp 增加一个可选字段。
5. **保存时会打断连接**：保存一个已启用的现有服务器时，会停掉它的重试并发出 `disconnected`。这一点没有测试，也没有判定是否符合预期。
6. **外壳的事件发送不能回调**：状态事件是在每台服务器的锁里发出的。外壳的 `Host::emit` 如果回调 App 的 MCP 命令会死锁，Tauri 适配层只能转发事件。这条要写进 W4-A 的 brief。
7. **根目录 `Cargo.toml` 的建议**：可以设 `[profile.dev] split-debuginfo = "packed"`，避免 `target/debug/deps` 再积起陈旧目标文件。这个文件是主人的，lead 没有改。

## 5. 恢复顺序

1. 派一个小单元修 D8 和 D9。修完后 `adversarial_w3d_mcp_second_pass.rs` 的两条测试应该转绿，不能删除或削弱。
2. lead 审查 d：
   - 门禁：`workflows/lead-gates.sh <log> mm-core mm-app`，再加 mm-session 和 agent，确认没有回归。
   - 阅读 `crates/app/src/mcp/` 的代码。
   - 写一份 d 的变异脚本，参考 `lead-mutate-c2.py`；每处变异后写回原始字节并刷新修改时间。
   - 处理 §4 的第 1、2、3、5 项，在 §6 写验收记录。
3. d 验收后，执行 W4-A 外壳接线。脚本在 `.claude/checkpoints/2026-11-16-pause/workflows/shell-a.js`，用 `workflows/gen.js` 生成，补充约束要包含 §4 第 6 项。之后依次是 W4-B、W5、W3-E、W6 和 W7 的其余部分。
4. 跑冒烟测试前，要在 shell 里给开发端点的 base URL 补上 `/v1`。方法见接力材料的 README。

## 6. 接力材料

全部在 `.claude/checkpoints/2026-11-16-resume/` 目录，说明见其中的 README。

- `workflows/`：生成器、各单元的工作流脚本、门禁和变异脚本。
- `notes/`：c2、c2 返工和 d 的补充约束。
- `logs/`：各工作流的返回值，其中 `d.output.json` 是 d 的完整结果；以及门禁与变异日志。
