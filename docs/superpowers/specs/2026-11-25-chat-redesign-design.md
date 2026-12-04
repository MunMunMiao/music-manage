# Music Manage · AI Chat 界面与交互重设计规格（Monochrome Editorial）

> **日期**：2026-11-25  
> **状态**：已定稿（终稿视觉原型 + Builder Check 复核项均已确认，2026-11-25）  
> **适用范围**：Electron 45 + React 19 + Tailwind v4 + Base UI + TanStack AI 1.8（`shared/contracts/rpc.ts`, `shared/contracts/model-reasoning.ts`, `electron/backend/ai/*`, `electron/backend/db/library-repo.ts`, `electron/backend/service/backend-service.ts`, `electron/main/window-manager.ts`, `electron/main/rpc-router.ts`, `electron/main/index.ts`, `src/app/app-root.tsx`, `src/components/library/track-table.tsx`, `src/components/dock/chat-tab-pane.tsx`, `src/components/ai/*`, `src/lib/ai/agent-connection.ts`, `src/lib/api/client.ts`, `src/lib/stores/workbench-store.ts`, `src/styles/app.css`, `messages/parts/agent.{en,zh-CN}.json`）  
> **视觉定稿参考**：分步交互原型（Step 1 `方案 A` → Step 2 `2A + W1` → Step 3 `C3 + H1 + E2` → Step 4 终稿原型）

---

## 1. 意图与背景（Why）

现版 `ChatTabPane`（`src/components/dock/chat-tab-pane.tsx`）与 `ToolTraceCard` / `ReasoningDisclosure`（`src/components/ai/tool-trace-card.tsx`）在实际桌面工作台体验中存在五类明显问题：

1. **三层套框压迫感**：每条消息都包裹带边框卡片并顶着大写 `你` / `AI` 角色头，嵌套外框与连续堆叠的工具框在 380px 窄停靠栏内显得割裂、拥挤。
2. **思考与执行过程视觉噪音大**：`ReasoningDisclosure` 仅显示静态 `展开推理摘要` 灰框，既无流式状态也无摘要预览；连续多步只读查询与思考未能折叠归组。
3. **顶栏与 Dock 标签条双重堆叠**：上方已有 `DockPanel` 31px 标签条，下方 `ChatTabPane` 顶栏又横排塞了 `历史会话`、`压缩`、重命名、删除 4 个带框按钮。
4. **输入区割裂且缺少高阶能力**：固定 2 行 `<textarea>` 与原生 `<select>` 模型下拉框分家，且模型不可调节思考程度（Reasoning Effort）。
5. **后端/i18n 已有能力未接通 UI**：`edit.batchDiff` 逐文件变更对比、`agent.write.locateTrack` 曲目定位、`agent.message.copyReply` 回复复制、`agent.transcript.jump` 跳到最新消息、`agent.usage` Token 统计均已具备契约或词条，却尚未接入界面。

本次重设计参考 **Claude 2026（2026 年 9–11 月）** 的最新界面范式——去框化正文阅读（Editorial Prose）、单行低调思考摘要、一体化悬浮输入卡与内联模型/思考强度选择、单下拉收口顶栏——并将其彻底融合进本应用的 **Monochrome Pro** 黑白高密工作台设计系统。

---

## 2. 目标、非目标与反目标（Goals / Non-Goals / Anti-Goals）

### 2.1 目标（Goals）
1. **方案 A · Monochrome Editorial 视觉体系**：严格使用 `src/styles/tokens.css` 的 Monochrome Pro 浅色/深色语义令牌（零硬编码 Hex），实现无角色头、去框化正文阅读、消息与 Markdown 代码块一键复制、回底悬浮圆钮，以及宽屏居中的 `max-w-[600px]` 阅读栏宽。
2. **2A · Claude 极简单行折叠链**：将连续的 `thinking` 与只读 `tool-call` 聚合为正文上方一行无框浅灰摘要；流式阶段展示呼吸点与扫光文本，完成后收敛为单行摘要，出错时显示 `--err` 提示，点击后沿 `border-l-2` 细竖线展开推理文本与各步工具 JSON 详情。
3. **W1 · 紧凑收据卡 + 按需展开 Diff + 强联动定位**：
   - 对产生批次的写入工具（`update_tags`, `set_cover`）渲染紧凑收据卡，默认仅展示工具名、影响曲目数、摘要、`Diff ⌄` 与 `撤销`；点击 `Diff ⌄` 后按需调用 `desktopRpc["edit.batchDiff"]({ batchId })` 渲染逐文件 `旧值 → 新值` 对比、封面变更标记、曲目 `定位` 按钮（支持跨工作列表、清冲突筛选、超 500 行及从独立弹出窗跨窗聚焦主表滚动高亮）与基于 `undoneAt` 的真实撤销态。
   - 对无批次写入工具（`transcode_tracks`, `import_paths`, `remove_from_worklist`）渲染结构化计数/输出目录收据卡，**绝不显示无效的撤销按钮**。
4. **C3 · 极简 `+` 聚合悬浮输入卡 + 内联「模型 + 思考程度」统一浮层**：
   - 自动增高多行输入框（保留完整中文 IME 组合输入 `< 50ms` 保护、`Enter` 发送、`Shift+Enter` 换行、`queuedMessages` 生成中排队续发与取消）。
   - 左下单一 `+` 圆形 `WorkbenchMenu` 聚合 `/ 附加技能`、`● MCP (N) → 设置` 与 `⤓ 压缩上下文`。
   - 右下整合 **`<model> · <思考档位> ⌄`** 统一浮层，1:1 对齐已安装 `@tanstack/ai-*` 真实模型推理能力表，透传 `ReasoningLevel`（`off | minimal | low | medium | high | xhigh | max`），不支持的档位不提供选择，零假开关与静默夹紧。
5. **H1 · 单一标题下拉 + 右侧 `+` 新会话**：`34px` 轻量顶栏紧贴 `DockPanel` 31px 标签条（及 `PopoutWindowView` 38px 标题栏）下方，左侧标题菜单收口历史会话切换、零跳变原地重命名、上下文压缩与删除，右侧仅留一枚 `+` 新会话按钮。
6. **E2 · 底部固定 C3 输入框 + 模型动态生成 Tips**：空态将 C3 固定在底部，中央区域通过 `agent.starterTips` RPC 展示基于实时曲库体检与近期会话/编辑动态生成的 3 条可点击任务建议（带 30 分钟 SQLite 缓存、`↻ 换一批` 骨架刷新与离线/异常静默回退）；完整保留「未配置模型供应商」引导页。

### 2.2 非目标（Non-Goals）
- **不绑定工作列表**：严格保留当前 Chat 跨列表全局非绑定（unbound）行为，切换工作列表标签页不打断或隔离当前会话。
- **不重设计外围壳层**：不重设计主曲目表视觉与列结构（仅按已确认的强联动定位需求，在 `TrackTable`、`AppRoot` 与窗口 IPC 中补充跨列表/跨窗自动切换与虚拟滚动聚焦钩子）、底部试听 Footer、`DockPanel` 外层标签条（31px）与设置中心内部页面。
- **不引入独立配色与 Artifacts 分栏**：不采用暖米色/陶土色主题，不新增右侧 Artifacts 独立预览窗格。
- **`[工程裁决 · M1]` 暂不新增跨会话独立记忆表与管理弹窗**：本轮采用 **M1**（由模型基于实时曲库概览 + 最近会话标题与编辑批次动态生成 Tips），不新增 `agent_memories` 表与设置页；未来如需升级为跨会话长期记忆（M2），可在 `AgentService` 提示词组装层无缝叠接。

### 2.3 反目标（Anti-Goals：即便功能跑通也视为失败）
- **严禁假开关**：思考程度必须真实透传到底层 `@tanstack/ai` `chat({ reasoning })`；UI 仅展示当前模型真实支持的思考档位，不支持思考的模型禁用调节；无批次写入工具不可渲染可点击的撤销按钮。
- **严禁破坏核心交互与无障碍底线**：不可破坏 IME 组合输入保护、流式排队续发、`overscroll-contain` 反果冻滚动、`prefers-reduced-motion: reduce`（禁用扫光/呼吸动画）、`forced-colors: active` 边框与对比度、`en`/`zh-CN` 完整双语零死键，以及 `axe-core` 0 critical/serious 违规。

---

## 3. 工程与平台约束（Constraints）

- **技术栈基线**：Electron 45.4.1、React 19.3.1、Tailwind CSS v4、Base UI (`@base-ui/react` via `WorkbenchMenu`)、Motion (`LazyMotion` + `m`)、`@tanstack/ai` 1.8.0（`@tanstack/ai-anthropic` / `@tanstack/ai-openai` / `@tanstack/ai-gemini` / `@tanstack/ai-ollama` / `@tanstack/ai-react` / `@tanstack/ai-client`）、`@tanstack/react-query` 5、Zustand 5、better-sqlite3 + Kysely、Paraglide JS 3.2（`messages/parts/agent.{en,zh-CN}.json` → `npm run i18n:compile`）。
- **容器与布局**：Chat 运行在 `.mm-dock-pane`（`container: mm-pane / inline-size`）内，需同时适配右侧停靠栏窄宽（`240px–380px`，默认 `360px`）与展宽/独立弹出窗（`PopoutWindowView`，`640px+`）；禁止使用 `container-type: size`。
- **代码与检查门禁**：所有修改完成后须通过 `npm run check`（`tsc -b` + `oxlint` + `oxfmt --check` + exemptions/breakpoints/messages 检查）、`npm run test:types`、`npm run test:node`、`npm run test:browser`（含真实 Chromium `axe-core`）及 `npm run build`。

---

## 4. 方案对比与选型记录（Approaches）

| 维度 | 备选方案 | 权衡结论 |
|---|---|---|
| **Step 1 · 整体风格** | **方案 A：Monochrome Editorial** / 方案 B：Warm Studio Paper / 方案 C：Compact Agent Studio | **选定 方案 A**：与主曲目表 Monochrome Pro 零割裂，同时吸收 Claude 2026 去框化排版与浮卡输入体验 |
| **Step 2 · 思考与查库** | **2A：极简单行折叠链** / 2B：轻胶囊抽屉 / 2C：逐行自然平铺 | **选定 2A**：最贴近 Claude 2026 的安静阅读感，0 多余边框干扰 |
| **Step 2 · 写入与 Diff** | **W1：紧凑收据卡 + 按需 Diff** / W2：默认直出 Diff / W3：极简横条 | **选定 W1**：默认紧凑不炸屏，需要复核时可一键展开逐文件 Diff、曲目定位与撤销 |
| **Step 3 · 输入框** | C1：极简一体化浮卡 / C2：双区功能工具条 / **C3：极简 `+` 聚合浮卡** | **选定 C3（增强版）**：左下单一 `+` 永不挤占窄栏空间，右下集成「模型 + 思考程度」浮层 |
| **Step 3 · 顶栏** | **H1：单一标题下拉 + 右侧 `+`** / H2：标题下拉 + 3 枚轻图标 | **选定 H1**：消除与 `DockPanel` 31px 标签条的双重工具栏压迫感 |
| **Step 3 · 空态** | E1：居中聚焦 / **E2：底部固定输入 + 引导示例** / E3：极简画布 | **选定 E2（增强版）**：保持输入框肌肉记忆位置不变，示例任务由模型动态生成 |
| **后端记忆策略** | **M1：基于实时曲库 + 近期会话/编辑缓存动态生成（`[工程裁决]`）** / M2：新建 `agent_memories` 长期记忆表 | **选定 M1**：零数据库表结构破坏性改动，即可让 E2 Tips 贴合用户曲库现状与最近操作脉络；后续可平滑升级为 M2 |
| **Builder Check · Diff 定位** | 方案 1：仅当前可见视图内滚动 / **方案 2：跨列表/清筛选/跨窗强联动定位（已由用户确认）** | **选定 方案 2**：全局聊天或独立弹出窗中点击 `定位` 始终精准跳转并滚动聚焦到主曲目表目标曲目 |

---

## 5. 全栈契约与后端扩展规格（Contracts & Backend）

### 5.1 `ReasoningEffort` 与全供应商透传（`[工程裁决]` 1:1 对齐已安装 `@tanstack/ai-*` 元数据）

1. **共享类型与模型能力解析（`shared/contracts/rpc.ts` & `shared/contracts/model-reasoning.ts`）**：
   - 在 `shared/contracts/rpc.ts` 新增并导出（精确对齐 `@tanstack/ai` `REASONING_LEVELS`）：
     ```ts
     export const ReasoningEffortSchema = z.enum(["off", "minimal", "low", "medium", "high", "xhigh", "max"]);
     export type ReasoningEffort = z.infer<typeof ReasoningEffortSchema>;
     ```
   - 新增纯函数模块 `shared/contracts/model-reasoning.ts`，供浏览器与 Node 双端调用，**1:1 镜像已安装 `@tanstack/ai-*` 1.8.0 各自的 `*_MODEL_REASONING` 元数据表**（零虚构档位、零与 `adapter-factory.ts` 白名单冲突的旧模型）：
     - `resolveSupportedReasoningEfforts(kind: ProviderKind, model: string): readonly ReasoningEffort[]`：
       - `anthropic`：镜像 `@tanstack/ai-anthropic` `ANTHROPIC_MODEL_REASONING`：
         - `claude-opus-4-6`, `claude-sonnet-4-6` → `["low", "medium", "high", "max"]`（注意：此两款无 `"off"`）；
         - `claude-opus-4-5` → `["low", "medium", "high"]`；
         - `claude-sonnet-4-5`, `claude-haiku-4-5` → `["off", "minimal", "low", "medium", "high"]`；
         - `claude-opus-4-7`, `claude-opus-4-8`, `claude-fable-5`, `claude-opus-5`, `claude-fable-5-1`, `claude-opus-5-5`, `claude-sonnet-5-5` → `["low", "medium", "high", "xhigh", "max"]`；
         - `claude-sonnet-5`, `claude-haiku-5-5` → `["off", "low", "medium", "high", "xhigh", "max"]`；
         - 其余模型返回 `[]`（同时保留 `adapter-factory.ts` 对 `ANTHROPIC_MODELS` 的严格校验不变）。
       - `openai`：镜像 `@tanstack/ai-openai` `OPENAI_MODEL_REASONING`：
         - `gpt-5`, `gpt-5-mini`, `gpt-5-nano` → `["minimal", "low", "medium", "high"]`；
         - `gpt-5-pro` → `["high"]`；
         - `gpt-5.2-chat-latest` → `["medium"]`；
         - `gpt-5.2-pro`, `gpt-5.5-pro` → `["medium", "high", "xhigh"]`；
         - `gpt-5.1` → `["off", "low", "medium", "high"]`；
         - `gpt-5.2`, `gpt-5.4-mini`, `gpt-5.4-nano`, `gpt-5.4-image-2`, `gpt-5.5` → `["off", "low", "medium", "high", "xhigh"]`；
         - `gpt-5.6-sol`, `gpt-5.6-terra`, `gpt-5.6-luna`, `gpt-5.6-sol-pro`, `gpt-5.6-terra-pro`, `gpt-5.6-luna-pro`, `gpt-6-sol`, `gpt-6-sol-pro`, `gpt-6-luna`, `gpt-6-luna-pro` → `["off", "low", "medium", "high", "xhigh", "max"]`；
         - `gpt-6-astra`, `gpt-6-astra-pro`, `gpt-6.1-sol`, `gpt-6.1-sol-pro` → `["low", "medium", "high", "xhigh", "max"]`；
         - `o1`, `o1-pro`, `o3`, `o3-mini`, `o3-pro`, `o4-mini`, `gpt-5-codex`, `gpt-5.1-codex`, `gpt-5.1-codex-mini`, `gpt-chat-latest` → `["low", "medium", "high"]`；
         - 非推理模型（`gpt-4o*`, `gpt-4.1*` 等）返回 `[]`。
       - `gemini`：镜像 `@tanstack/ai-gemini` `GEMINI_MODEL_REASONING`：
         - `gemini-2.5-flash`, `gemini-2.5-flash-lite` → `["off", "high"]`；
         - `gemini-2.5-pro`, `gemini-3-flash-preview`, `gemini-3.1-flash-lite`, `gemini-3.1-flash-lite-preview`, `gemini-3.5-flash`, `gemini-3.5-flash-lite`, `gemini-3.6-flash` → `["minimal", "low", "medium", "high"]`；
         - `gemini-3.1-pro-preview`, `gemini-3.7-flash`, `gemini-3.8-flash` → `["low", "medium", "high"]`；
         - 其余返回 `[]`。
       - `ollama`：镜像 `@tanstack/ai-ollama` `OLLAMA_MODEL_REASONING` 与 `UNLISTED_MODEL_REASONING`：
         - `gpt-oss:*` → `["low", "medium", "high"]`；
         - `qwen3:*`, `deepseek-r1:*`, `deepseek-v3.1:*`（含未带 tag 的简写前缀如 `qwen3`, `deepseek-r1`）→ `["off", "high"]`；
         - 已知非思考家族（`llama*`, `qwen2.5*`, `qwen2*`, `mistral*`, `mixtral*`, `gemma*`, `phi*`, `codellama*`, `command-r*`, `qwq*` 等 `OLLAMA_TEXT_MODELS` 中 `reasoning === false` 家族）→ `[]`；
         - 未在表中的自定义 Ollama 模型（对齐 `@tanstack/ai-ollama` 的 `UNLISTED_MODEL_REASONING`）→ `["off", "high"]`。
       - `openai-compatible`：返回 `["off", "low", "medium", "high"]`（代理网关能力未知，以显式 `"off"` 为安全兜底）。
     - `resolveDefaultReasoningEffort(kind: ProviderKind, model: string): ReasoningEffort | undefined`：
       - 若 `supported.length === 0` 返回 `undefined`；
       - `openai-compatible`：仅当模型名命中 `reasoner|r1|thinking|o1|o3|o4|gpt-5|gpt-6|claude-.*-[45]|qwen3|gemini-2\.5|gemini-3` 时默认 `"medium"`，否则默认 `"off"`；
       - 其余支持推理的模型：优先 `"medium"`，否则用 `clampReasoningEffort(supported, "medium")`（例如仅支持 `["off", "high"]` 的 `qwen3`/`deepseek-r1`/`gemini-2.5-flash` 会顺滑落在 `"high"`）。
     - `clampReasoningEffort(supported: readonly ReasoningEffort[], requested: ReasoningEffort | null | undefined): ReasoningEffort | undefined`：
       - 若 `supported.length === 0` 返回 `undefined`；若 `requested` 在 `supported` 中直接返回；否则沿 `["off", "minimal", "low", "medium", "high", "xhigh", "max"]` 先向上找最近支持档，再向下找最近支持档。

2. **RPC 与状态持久化字段扩展**：
   - `DockTabSchema`（`kind: "chat"`）新增 `reasoningEffort: ReasoningEffortSchema.nullable().default(null)`（`null` 表示跟随当前模型默认档位，显式选择后持久化到 workspace tab 状态并在多窗口间同步）。
   - `AgentStreamStartParamsSchema` 新增 `reasoningEffort: ReasoningEffortSchema.optional()`。
   - `ElectronAgentStreamContext`（`src/lib/ai/agent-connection.ts`）同步新增 `readonly reasoningEffort?: ReasoningEffort | undefined`。

3. **后端适配与透传（`electron/backend/ai/adapter-factory.ts` & `electron/backend/ai/agent-service.ts`）**：
   - `createProviderTextAdapter(provider, apiKey, modelOverride, reasoningEffort)`：
     - 对 `openai-compatible` 协议：仅当传入的 `reasoningEffort !== undefined && reasoningEffort !== "off"` 时，通过 `openaiCompatibleText(model, { ..., reasoning: { levels: { low: "low", medium: "medium", high: "high" }, budget: false } })` 启用 `reasoning_effort` 映射；当为 `"off"` 或 `undefined` 时**不注入 `reasoning` 配置**，确保普通 OpenAI-compatible 接口零兼容风险。
     - 其余 4 类原生适配器（`openai`, `anthropic`, `gemini`, `ollama`）已内置各自模型的 `reasoning` 元数据。
   - `AgentService.streamChat`：
     - 根据 `(provider.kind, effectiveModel)` 调用 `resolveSupportedReasoningEfforts` 与 `clampReasoningEffort`（或 `resolveDefaultReasoningEffort`）。
     - 若模型支持推理且存在有效 `resolvedEffort`，在调用 `chat({ ... })` 时传入 `reasoning: resolvedEffort === "off" ? "off" : { level: resolvedEffort, summary: true }`；若模型不支持推理则完全不传 `reasoning`。

### 5.2 `agent.starterTips` 动态任务建议 RPC（M1）

1. **契约定义（`shared/contracts/rpc.ts` & `shared/contracts/rpc-client.ts`）**：
   ```ts
   export const StarterTipSourceSchema = z.enum(["library", "history", "fallback"]);
   export const StarterTipSchema = z.object({
     id: z.string().min(1),
     prompt: z.string().min(1),
     tag: z.string().min(1),
     source: StarterTipSourceSchema,
   });
   export const AgentStarterTipsResultSchema = z.object({
     tips: z.array(StarterTipSchema).min(1).max(6),
     generatedAt: z.string(),
     cached: z.boolean(),
   });
   ```
   - 新增 RPC 方法 `"agent.starterTips"`：
     - `req`: `z.object({ providerId: z.number().int().positive().optional(), model: z.string().min(1).optional(), locale: LocaleSchema, forceRefresh: z.boolean().optional() })`
     - `res`: `AgentStarterTipsResultSchema`
   - 在 `electron/backend/service/backend-service.ts` 路由该 RPC 至 `this.agent.generateStarterTips(req)`，并在 `tests/renderer/test-bridge.ts` 提供对应 mock 实现。

2. **`AgentService.generateStarterTips` 实现规则（`electron/backend/ai/agent-service.ts`）**：
   - **上下文聚合（零全库扫描开销）**：
     1. 查询全库健康统计（复用 `LibraryRepository.overview()`：总曲目数、缺封面数、缺标签数、音频容器分布）；
     2. 查询最近 5 条非空标题的历史会话（`conversations.title`）；
     3. 查询最近 5 条未撤销的编辑批次摘要（`edit_batches.summary WHERE undone_at IS NULL`）。
   - **快照指纹与 30 分钟缓存**：
     - 由 `{ totalTracks, missingCover, missingTags, topFormats, recentTitles, recentBatchSummaries }` 生成稳定 SHA-256 指纹 `snapshotHash`。
     - 读取 SQLite `settings` 键 `__ai_starter_tips_v1__:${locale}`：若 `!forceRefresh` 且缓存的 `snapshotHash` 相同且距离 `generatedAt` 小于 30 分钟，直接返回 `{ tips, generatedAt, cached: true }`。
   - **模型生成与超时兜底**：
     - 查找目标已启用供应商（`params.providerId` 优先，其次默认/可用已启用供应商）；使用 `chat({ adapter, stream: false, messages: [...], systemPrompts: [...], abortController })`（附 `8000ms` 超时保护，不写库不污染会话表），要求输出严格 JSON 数组（3 条 `{ prompt, tag, source }`，语种匹配 `locale`，紧扣音乐库实际数据与近期脉络）。
     - 若 `forceRefresh === true`，在提示词中附带最近展示过的提示文本并要求给出不同切入角度。
     - **零阻塞回退**：若无可用供应商、曲库为空、模型超时或 JSON 解析失败，静默生成 3 条结合真实统计数字或默认场景的本地回退建议（`source: "fallback"`），永不向前端抛出报错阻断空态渲染。

### 5.3 强联动逐文件 Diff 曲目定位（已确认：方案 2 全自动跨列表/清筛选/跨窗跳转）

1. **Diff 加载与撤销同步**：
   - `WriteReceiptCard` 仅在用户点击 `Diff ⌄` 时通过 React Query（`queryKeys.editBatchDiff(batchId)`）按需请求 `desktopRpc["edit.batchDiff"]({ batchId })`。
   - `undoneAt !== null` 或用户刚执行过 `edit.undoBatch` 时，卡片同步标记为「已撤销」并禁用重复撤销。

2. **新增查询与跨窗通信契约**：
   - `shared/contracts/rpc.ts` & `shared/contracts/rpc-client.ts`：
     - 新增 RPC `"library.trackWorklists"`：`req: z.object({ trackId: z.number().int().positive() })`，`res: z.object({ worklistIds: z.array(z.number().int().positive()) })`。在 `LibraryRepository.listTrackWorklistIds(trackId)` 查询 `worklist_tracks`（按 `worklist_id ASC` 返回）。
     - 新增 RPC `"windows.locateTrack"`：`req: z.object({ trackId: z.number().int().positive(), worklistId: z.number().int().positive().optional() })`，`res: OkResultSchema`。
     - `BackendEventSchema` 新增 `{ topic: "windows:locateTrack", payload: { trackId: number, worklistId?: number } }`。
   - `electron/main/window-manager.ts`、`electron/main/rpc-router.ts`、`electron/main/index.ts`：
     - 主进程处理 `"windows.locateTrack"`：聚焦主窗口（`mainWin.focus()`，若最小化可恢复）并广播 `"windows:locateTrack"` 事件至所有窗口。
   - `src/lib/api/client.ts`：
     - `handleBackendEvent` 收到 `"windows:locateTrack"` 时，仅当 `useWorkbenchStore.getState().windowId === "main"` 调用 `useWorkbenchStore.getState().requestLocateTrack(event.payload.trackId, event.payload.worklistId)`。

3. **强联动跳转状态机（`workbench-store.ts` + `AppRoot` + `TrackTable`）**：
   - `workbench-store.ts` 新增状态 `pendingLocateTrack: { readonly trackId: number; readonly worklistId?: number | undefined; readonly nonce: number } | null` 与动作 `requestLocateTrack(trackId, worklistId?)`、`clearPendingLocateTrack()`。
   - `WriteReceiptCard` 点击某条 Diff 行的 `定位` 按钮时：
     1. 请求 `desktopRpc["library.trackWorklists"]({ trackId })`；若 `worklistIds.length === 0`，直接 Toast 提示「该曲目已不在任何工作列表中」。
     2. 决定目标列表：`targetWorklistId = activeWorklistId !== null && worklistIds.includes(activeWorklistId) ? activeWorklistId : worklistIds[0]`。
     3. 若当前 `windowId !== "main"`（在独立弹出窗内）：调用 `desktopRpc["windows.locateTrack"]({ trackId, worklistId: targetWorklistId })` 并 Toast 提示「已在主窗口定位该曲目」；若为主窗口：直接调用 `requestLocateTrack(trackId, targetWorklistId)`。
   - `AppRoot` 监听 `pendingLocateTrack` 与当前 `activeWorklistId` / `libraryQuery.data` / 过滤条件：
     1. 若 `pending.worklistId !== undefined && pending.worklistId !== activeWorklistId`：调用 `setActiveWorklistId(pending.worklistId)` 切换工作列表。
     2. 当目标工作列表的 `libraryQuery` 加载完成后检查 `rows` 是否包含 `pending.trackId`：
        - **命中**：调用 `selectTrack(pending.trackId, "single", rows.map(r => r.id))`（同步设置 `focusedTrackId`）并交由 `TrackTable` 响应 `pendingLocateTrack` 触发 `virtualizerRef.current?.scrollToIndex(rowIndex, { align: "center" })` 并清理 `pendingLocateTrack`（主窗口展示定位成功 Toast）。
        - **未命中且存在过滤条件**（`searchText !== ""` / `formatFilter !== null` / `hasCoverFilter !== null`）：调用 `clearFilters()` 自动清除冲突筛选，等待下一轮 `libraryQuery` 完成。
        - **未命中且无过滤但 `total > rows.length`（超出单页 500 行上限）**：调用 `desktopRpc["library.tracksGet"]({ ids: [pending.trackId] })` 取出曲目 `title`（若空则取路径文件名末段），写入 `setSearchText(...)` 缩小切片使其进入 `rows` 并滚动定位。
        - **仍未命中（并发被删除等）**：`clearPendingLocateTrack()` 并弹出友好的未找到提示。

### 5.4 多轮累加与持久化 Token 用量采集（`[工程裁决]` 持久化至 `ModelMessage.metadata`）

- **前端类型与工具函数（`src/lib/ai/agent-connection.ts`）**：
  - 新增并导出：
    ```ts
    export interface ChatTurnUsage {
      readonly inputTokens: number;
      readonly outputTokens: number;
      readonly reasoningTokens?: number | undefined;
    }
    ```
  - 导出 `extractRowUsages(rows: readonly AgentMessageRow[]): ReadonlyMap<string, ChatTurnUsage>`：读取持久化助手行 `message.metadata.usage`，映射到与 `agentMessageRowsToUIMessages` 相同的消息 `id`（`item.id ?? String(row.id)`），从而在切换会话、重开标签、弹出独立窗口或重启应用后完整回显历史 Token 用量。
  - 在 `createElectronAgentConnection(getContext, options?: { readonly onRunUsage?: (usage: ChatTurnUsage) => void })` 中，累加同一次运行期间每轮 `EventType.RUN_FINISHED` 的 `usage`（对多次工具调用迭代求和 `inputTokens` 与 `outputTokens` 及可选 `reasoningTokens`），在流正常结束时回调 `onRunUsage` 供 `ChatSessionBody` 立即关联到当前助手回复。
- **后端累加落盘（`electron/backend/ai/agent-service.ts`）**：
  - 在 `AgentService.streamChat` 消费 `for await (const chunk of stream)` 时，同样累加该次 run 中每轮 `EventType.RUN_FINISHED` 携带的 `usage`。
  - 当总用量 > 0 且流结束后，读取最新落盘的 `ModelMessage[]`，将 `{ usage: accumulatedUsage }` 合并写入最后一条 `role === "assistant"` 消息的 `metadata` 并调用 `this.persistence.saveModelMessages(...)` 持久化进 SQLite（无用量上报的供应商/已取消空消息不写入占位零值，界面静默隐藏）。

---

## 6. 前端组件架构与详细 UI 规格（Frontend Design）

> 目录拆分原则：将现有 1092 行的 `src/components/dock/chat-tab-pane.tsx` 拆分为职责清晰的聚焦模块，所有样式严格使用 `tokens.css` 语义变量（`bg-bg`, `bg-bg-panel`, `bg-bg-elev`, `bg-bg-subtle`, `bg-bg-hover`, `bg-bg-sel`, `border-border`, `border-border-strong`, `text-fg`, `text-fg-2`, `text-fg-3`, `text-accent`, `text-ok`, `bg-ok-bg`, `text-err`, `bg-err-bg`）。

| 文件路径 | 职责 | 对应定稿方案 |
|---|---|---|
| `src/components/dock/chat-tab-pane.tsx` | 协调 Tab 状态、Provider/Skill/MCP/Conversation 查询、重命名状态与三大区域切换 | 整体容器 |
| `src/components/ai/message-parts.ts` | 纯函数：区分只读/写入工具、`groupMessageParts`（合并连续思考与只读工具）、推导 2A 摘要与解析 W1 批次输出 | 纯逻辑层 |
| `src/components/ai/chat-header.tsx` | 34px 极简会话头：标题下拉菜单（切换历史/重命名/压缩/删除）+ 原地重命名表单 + 右侧 `+` 新会话 | **H1** |
| `src/components/ai/chat-empty-state.tsx` | 未配置供应商引导 + E2 空态（居中问候语 + `为你推荐` 动态 Tips 列表 + `↻ 换一批` 骨架态）+ 底部固定 C3 | **E2** |
| `src/components/ai/chat-message-list.tsx` | `role="log"` 滚动流、消息分段渲染、无框正文 + 代码块复制、消息操作栏（复制 + Token 用量）、智能回底浮钮 `↓`、错误横幅 | **方案 A** |
| `src/components/ai/thinking-trace-group.tsx` | 连续 `thinking` + 只读工具聚合为单行折叠摘要（流式呼吸/扫光、完成收口、报错标红、展开细竖线与 JSON 详情） | **2A** |
| `src/components/ai/write-receipt-card.tsx` | 写入收据卡：`update_tags`/`set_cover` 懒加载 `edit.batchDiff`、逐文件对比、跨表跨窗曲目 `定位`、一键 `撤销`；无批次工具结构化结果 | **W1** |
| `src/components/ai/chat-composer.tsx` | 排队待发列表、悬浮白/黑圆角输入卡、自适应高度 textarea（IME 保护）、`/` 技能弹层、左下 `+` 聚合菜单、右下「模型 + 思考程度」统一浮层、发送/入队/停止 | **C3 + 思考程度** |
| `src/components/ai/tool-trace-card.tsx` | 薄兼容重导出或收敛封装，确保外部/既有引用不失效 | 兼容层 |

### 6.1 空间宽度与阅读列宽适配
- 内部内容容器统一使用 `mx-auto w-full max-w-[600px]`：
  - 在默认 `360px–380px` 停靠侧栏中自然撑满并保留 `12px–16px` 呼吸边距；
  - 在 `⤢` 展宽或 `PopoutWindowView`（`640px+`）中自动居中为最佳阅读宽度，避免单行过长影响可读性。

### 6.2 各组件关键交互细则
1. **ChatHeader（H1）**：
   - 保留 `data-testid="chat-history-menu"` 与无障碍标签，触发器按钮显示当前会话标题 + `ChevronDownIcon`。
   - 菜单含 `历史会话`（当前项带选中指示）、分隔线、`重命名会话…`、`压缩上下文`、`删除会话…`（`variant="destructive"`）；流式运行中禁用 `压缩上下文` 或给出明确状态反馈。
   - 点击 `重命名会话…` 后，顶栏在原 34px 高度内原地切换为 `<form>`（`<input>` + `保存` + `取消`），`Esc` 取消并还原焦点。
2. **ThinkingTraceGroup（2A）**：
   - 定义只读工具集合（`list_worklists`, `library_overview`, `search_tracks`, `get_tracks`, `list_albums`, `album_tracks`, `list_values`, `list_artist_variants`, `load_skill`, `read_skill_resource`, `undo_edit` 及所有前缀 `mcp_` 工具），与写入工具（`update_tags`, `set_cover`, `transcode_tracks`, `import_paths`, `remove_from_worklist`）严格区分。
   - 仅当某个工具仍在执行、包含有效推理文本或有只读工具时渲染单行折叠头；展开后以 `border-l-2 border-border-strong pl-3` 垂直排列思考正文与每步工具行（支持再点开查看 JSON `参数`/`结果`）。
3. **WriteReceiptCard（W1）**：
   - 保留 `data-testid={`tool-card-${part.name}`}`。
   - `update_tags` / `set_cover` 解析 `{ batchId, updatedTrackIds }`：主行呈现状态点 + 本地化工具名 + 影响首数 + `Diff` 展开钮 + `撤销` 钮；次行显示摘要文案（来自 tool args `summary` 或 `batchDiff.summary`）。展开 `Diff` 后展示加载状态/错误重试/空状态或逐文件 `before → after` 差异及强联动 `定位` 按钮。
4. **ChatMessageList（方案 A）**：
   - 用户气泡（`data-testid="agent-message-user"`）：`ml-auto max-w-[88%] rounded-2xl rounded-br-[5px] bg-bg-sel px-3.5 py-2.5 text-[13px] leading-[1.55] text-fg`，**无边框、无 `你` 角色头**。
   - 助手回复（`data-testid="agent-message-assistant"`）：**无外框、无底色卡片、无 `AI` 角色头**；Markdown 正文 `text-[13.5px] leading-[1.65]`（对应更新 `src/styles/app.css` 中 `.mm-markdown` 字号与代码块样式），自定义 `pre` 渲染器在右上角提供 `复制` 按钮；整条回复底部提供 `复制回复` 按钮与可选 `输入 X tokens · 输出 Y tokens` 读数。
   - 滚动容器监听 `scrollTop + clientHeight` 与 `scrollHeight` 距离：距底部超过 `80px` 时浮现居中的圆形 `↓` 按钮，点击平滑滚动到底部。
5. **ChatComposer（C3 + 思考程度）**：
   - 当 `draft` 以 `/` 开头或用户通过 `+ → 附加技能` 触发时，在输入框上方弹出带键盘上下键（`ArrowUp`/`ArrowDown`/`Enter`/`Escape`）与点击选中的技能补全列表。
   - 左下 `+` `WorkbenchMenu` 包含：`/ 附加技能`（附带当前已启用技能数）、`MCP (N)`（附带绿点/灰点，点击 `openSettings("mcp")`）、以及在 `activeConversation !== null` 时的 `压缩上下文`（带运行中禁用态）。
   - 右下 **`Model + Thinking Effort`** 统一触发器：
     - 展示 `<modelShortName> · <effortShort>`（模型支持思考时）或 `<modelShortName>`（模型不支持思考时）；流式运行中禁用并带 `title={messages["agent.composer.modelLockedWhileRunning"]()}`。
     - 浮层顶部动态渲染当前模型**真实支持的思考档位**分段单选按钮（例如 `qwen3` / `gemini-2.5-flash` 展示 `关 | 高`；`claude-sonnet-4-6` 展示 `低 | 中 | 高 | 极高`；`claude-opus-5-5` 展示 `低 | 中 | 高 | 超高 | 极高`）；不支持思考的模型在顶部展示紧凑说明 `当前模型不支持思考深度调节`，零假档位。
     - 浮层中部按已启用供应商分组展示 `visibleModels` 单选列表，支持思考的模型附 `推理` 微标；底部为 `配置模型供应商…`（`openSettings("providers")`）。
6. **ChatEmptyState（E2 + 动态 Tips）**：
   - 进入新对话或空态时，通过 React Query 请求 `desktopRpc["agent.starterTips"]({ providerId, model, locale })`；加载中先显示 3 行轻量骨架占位；展示 3 条完整可读的一键启动卡片（标题文案 + 小标签来源 + 右箭头 `→`）；右上角提供 `↻ 换一批` 按钮（调用 `forceRefresh: true`）。点击任意 Tip 卡立即新建会话并发送该 prompt。

---

## 7. 国际化、无障碍与测试契约（i18n, A11y & Tests）

### 7.1 i18n 词条（`messages/parts/agent.en.json` & `messages/parts/agent.zh-CN.json`）
- **复用存量词条**：`agent.message.copyReply` / `agent.message.copied` / `agent.transcript.jump` / `agent.usage` / `agent.write.diffLoading` / `agent.write.diffError` / `agent.write.diffRetry` / `agent.write.diffEmpty` / `agent.write.locateTrack` / `agent.write.locateTrackAria` / `agent.write.coverChanged` / `agent.write.emptyValue` / `agent.write.transcodeSummary` / `agent.write.importSummary` / `agent.write.removeSummaryOne` / `agent.write.removeSummaryMany` / `agent.errorRow.*`。
- **新增词条（双语对称补齐并运行 `npm run i18n:compile`）**：
  - 思考程度：`agent.effort.label`、`agent.effort.off|minimal|low|medium|high|xhigh|max`（关/极低/低/中/高/超高/极高）、对应简短说明 `agent.effort.desc.*`、`agent.effort.unsupported`、`agent.effort.reasoningBadge`、`agent.effort.triggerAria`。
  - 2A 摘要：`agent.trace.thinkingRunning`、`agent.trace.thinkingDone`、`agent.trace.thinkingWithSteps`、`agent.trace.failedSummary`。
  - C3 `+` 菜单与代码复制：`agent.composer.plusAria`、`agent.composer.attachSkill`、`agent.code.copy`、`agent.code.copied`。
  - E2 动态 Tips：`agent.empty.tipsHeading`、`agent.empty.tipsRefresh`、`agent.empty.tipSource.*`。
  - 强定位提示：`agent.write.locateToast`、`agent.write.locateToastPopout`、`agent.write.locateMissing`。

### 7.2 无障碍与动效约束
- 所有新建 `WorkbenchMenu`、技能 `role="listbox"`、分段思考档位按钮均支持完整键盘可达性与 `focus-visible` 2px 清晰外环。
- 思考状态扫光与呼吸动画在 `@media (prefers-reduced-motion: reduce)` 下自动静默；`@media (forced-colors: active)` 下保留边框与当前选区轮廓。
- 通过 `tests/renderer/ai-workbench.test.tsx` 中的真实 Chromium `axe-core` 扫描（0 critical/serious 违规）。

### 7.3 自动化测试覆盖规划
1. **`tests/types/contracts.test-d.ts`**：校验 `ReasoningEffortSchema`、`agent.starterTips`、`library.trackWorklists`、`windows.locateTrack` 请求/响应类型推导。
2. **`tests/backend/ai-providers-skills-agent.test.ts` & `tests/backend/library-db.test.ts`**：
   - `resolveSupportedReasoningEfforts` 与 `clampReasoningEffort` 各供应商/模型 1:1 元数据对齐测试（含 `claude-sonnet-4-6` 无 `off`、`qwen3` 仅 `off/high`、`openai-compatible` 默认与透传开关校验）。
   - `AgentService.streamChat` 正确向 `chat()` 传递 `reasoning` 并在多轮工具流结束后将累加 `usage` 持久化到助手消息 `metadata`。
   - `AgentService.generateStarterTips` 快照缓存命中、30 分钟过期、`forceRefresh` 刷新与异常静默回退测试。
   - `LibraryRepository.listTrackWorklistIds` 跨列表归属查询测试。
3. **`tests/renderer/test-bridge.ts` & `tests/renderer/ai-workbench.test.tsx` & `tests/renderer/workbench.test.tsx`**：
   - 覆盖 H1（标题下拉历史/重命名/压缩/删除）、2A（流式与完成态折叠/展开 JSON）、W1（`edit.batchDiff` 懒加载、跨列表/清筛选/超页/弹出窗 `定位`、`撤销`、转码无撤销按钮）、C3（`+` 菜单、`/` 键盘选技能、`Model + Effort` 动态档位与不支持模型禁用、IME 保护、队列续发）、E2（动态 Tips 渲染、刷新、点击发起对话）、Token 用量持久化回显与 `axe-core` 扫描。

---

## 8. 留给实施者的裁量空间（Left to the Builder）

- Lucide 线性图标具体选型（如 `PlusIcon`, `ArrowUpIcon`, `ArrowDownIcon`, `CopyIcon`, `CheckIcon`, `RefreshCwIcon`, `CrosshairIcon`, `SlidersHorizontalIcon` 等）与微调像素间距。
- E2 Tips 骨架屏占位的微动画时长及 30 分钟缓存 TTL 常量组织位置。
- `ChatMessageList` 内部滚动阈值像素与消息分组纯函数的内部拆分细节。
