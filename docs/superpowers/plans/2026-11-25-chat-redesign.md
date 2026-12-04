# Music Manage · AI Chat 界面与交互重设计实施计划

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 将 Music Manage 的 AI Chat 全面重构为「方案 A（Monochrome Editorial）+ 2A 单行思考/查库折叠链 + W1 紧凑写入 Diff 收据卡（含强联动定位与撤销）+ C3 `+` 聚合悬浮输入卡（含真实模型思考程度调节）+ H1 单下拉顶栏 + E2 底部固定输入与动态曲库/历史 Tips」。

**Architecture:** 在 `shared/contracts/` 建立与已安装 `@tanstack/ai-*` 1:1 对齐的推理档位契约、`agent.starterTips` 与跨窗曲目定位 RPC；后端 `AgentService` 负责真实透传 `reasoning`、累加多轮工具迭代的 Token `usage` 并落盘至助手消息 `metadata`，以及带 30 分钟 SQLite 快照缓存与静默兜底的动态 Tips 生成；前端将臃肿的 `chat-tab-pane.tsx` 拆分为 `src/components/ai/` 下的 7 个小文件，并在 `AppRoot` / `TrackTable` / Electron 主进程实现跨工作列表、清筛选与跨窗的强联动曲目定位。

**Tech Stack:** Electron 45, React 19, TypeScript 7, Tailwind CSS v4 (`tokens.css` Monochrome Pro), Base UI (`WorkbenchMenu`), Motion (`LazyMotion` + `m`), TanStack AI 1.8 (`@tanstack/ai-anthropic`, `@tanstack/ai-openai`, `@tanstack/ai-gemini`, `@tanstack/ai-ollama`, `@tanstack/ai-react`, `@tanstack/ai-client`), TanStack Query 5, Zustand 5, better-sqlite3 + Kysely, Paraglide JS 3.2, Vitest 5 (`node` / `browser` Chromium + `axe-core`).

**Spec:** `docs/superpowers/specs/2026-11-25-chat-redesign-design.md`

## Global Constraints

- **工作树说明**：当前仓库工作区包含未提交的迁移基线改动，**本计划各任务均不执行 `git commit`**，仅在完成全部任务后通过完整验证门禁。
- **零硬编码色彩**：所有新增/修改 UI 严禁硬编码 Hex，必须使用 `src/styles/tokens.css` 与 `src/styles/app.css` 语义变量（`bg-bg`, `bg-bg-panel`, `bg-bg-elev`, `bg-bg-subtle`, `bg-bg-hover`, `bg-bg-sel`, `border-border`, `border-border-strong`, `text-fg`, `text-fg-2`, `text-fg-3`, `text-accent`, `text-ok`, `bg-ok-bg`, `text-err`, `bg-err-bg`）。
- **零假开关**：`Model + ReasoningEffort` 必须 1:1 对齐 `@tanstack/ai-*` 模型能力表并真实传入 `chat({ reasoning })`；不支持思考的模型禁用档位调节；无批次写入工具（`transcode_tracks`, `import_paths`, `remove_from_worklist`）绝不渲染撤销按钮。
- **不绑定工作列表**：保持 Chat 跨列表全局非绑定（unbound），切换工作列表标签页不重置或隔离正在查看的会话。
- **核心交互与无障碍底线**：保留中文 IME `< 50ms` 防误发、生成中排队续发（`queuedMessages`）、`overscroll-contain`、450ms/Reduced Motion 动效降级、`forced-colors: active` 边框与对比度、`en` / `zh-CN` 双语零死键，以及 `axe-core` 0 critical/serious 违规。
- **容器响应性**：Chat 运行在 `.mm-dock-pane`（`container: mm-pane / inline-size`，窄栏 `240px–380px` 到独立宽窗 `640px+`），禁止使用 `container-type: size`，内容列使用 `mx-auto w-full max-w-[600px]`。

## Review Focus

1. **`openai-compatible` 网关在 `reasoningEffort` 为 `"off"` 或模型切换时的协议兼容性**：切换到一个普通网关模型时不能把 `reasoning_effort` 发给不支持该字段的端点 → 由 **Task 1 & Task 2** 的测试锁死。
2. **多轮工具调用流结束时，Token `usage` 累加与中途取消（abort）边界**：多轮 `RUN_FINISHED` 求和、流未生成助手文本即取消时不写入脏零值、切出再切回历史会话或独立窗能还原 → 由 **Task 2** 测试锁死。
3. **`agent.starterTips` 在供应商未配置、超时（8s）或模型返回非法 JSON 时不得阻塞空态**：必须静默回退到 3 条本地曲库摘要建议 → 由 **Task 3** 测试锁死。
4. **跨工作列表/过滤隐藏/超过 500 行/独立弹出窗点击 Diff `定位`**：弹出窗点击能唤醒主窗口、跨表切换 `activeWorklistId`、清空冲突过滤、或按曲目标题缩小切片后触发 `TrackTable` 虚拟滚动高亮 → 由 **Task 4 & Task 7** 测试锁死。
5. **非批次元数据工具（如 `transcode_tracks`）与已撤销历史批次（`undoneAt !== null`）在 W1 卡片中的行为一致性**：前者无撤销钮，后者显示已撤销且禁止二次撤销 → 由 **Task 6 & Task 8** 测试锁死。

---

### Task 1: Shared Reasoning Capabilities & RPC Contracts

**Files:**
- Create: `shared/contracts/model-reasoning.ts`
- Modify: `shared/contracts/rpc.ts:79-90,993-1005,1068-1265`
- Modify: `shared/contracts/rpc-client.ts:34-168`
- Test: `tests/types/contracts.test-d.ts`
- Test: `tests/backend/ai-providers-skills-agent.test.ts`

**Interfaces:**
- Produces (`shared/contracts/rpc.ts`):
  - `export const ReasoningEffortSchema = z.enum(["off", "minimal", "low", "medium", "high", "xhigh", "max"]);`
  - `export type ReasoningEffort = z.infer<typeof ReasoningEffortSchema>;`
  - `StarterTipSourceSchema`, `StarterTipSchema`, `AgentStarterTipsResultSchema`
  - `DockTabSchema` (`kind: "chat"`) adds `reasoningEffort: ReasoningEffortSchema.nullable().default(null)`
  - `AgentStreamStartParamsSchema` adds `reasoningEffort: ReasoningEffortSchema.optional()`
  - `BackendEventSchema` adds `{ topic: z.literal("windows:locateTrack"), payload: z.object({ trackId: z.number().int().positive(), worklistId: z.number().int().positive().optional() }) }`
  - `RPC_CONTRACTS` adds `"agent.starterTips"`, `"library.trackWorklists"`, `"windows.locateTrack"`
- Produces (`shared/contracts/model-reasoning.ts`):
  - `export const ORDERED_REASONING_EFFORTS: readonly ReasoningEffort[]`
  - `export function resolveSupportedReasoningEfforts(kind: ProviderKind, model: string): readonly ReasoningEffort[]`
  - `export function resolveDefaultReasoningEffort(kind: ProviderKind, model: string): ReasoningEffort | undefined`
  - `export function clampReasoningEffort(supported: readonly ReasoningEffort[], requested: ReasoningEffort | null | undefined): ReasoningEffort | undefined`

- [ ] **Step 1: Write failing type assertions and reasoning capability unit tests**

In `tests/types/contracts.test-d.ts` add type checks for `"agent.starterTips"`, `"library.trackWorklists"`, `"windows.locateTrack"`, `ReasoningEffort`, and `DockTab` (`kind: "chat"`) `reasoningEffort`. In `tests/backend/ai-providers-skills-agent.test.ts` add tests verifying 1:1 parity against installed `@tanstack/ai-*` metadata:
- `resolveSupportedReasoningEfforts("anthropic", "claude-sonnet-4-6")` equals `["low", "medium", "high", "max"]` (no `"off"`).
- `resolveSupportedReasoningEfforts("anthropic", "claude-sonnet-4-5")` equals `["off", "minimal", "low", "medium", "high"]`.
- `resolveSupportedReasoningEfforts("anthropic", "claude-opus-5-5")` equals `["low", "medium", "high", "xhigh", "max"]`.
- `resolveSupportedReasoningEfforts("openai", "gpt-5.6-sol-pro")` equals `["off", "low", "medium", "high", "xhigh", "max"]` and `"gpt-4o-mini"` equals `[]`.
- `resolveSupportedReasoningEfforts("gemini", "gemini-2.5-flash")` equals `["off", "high"]` and `"gemini-2.5-pro"` equals `["minimal", "low", "medium", "high"]`.
- `resolveSupportedReasoningEfforts("ollama", "qwen3:14b")` equals `["off", "high"]`, `"llama3.2"` equals `[]`, and unlisted `"custom-think:latest"` equals `["off", "high"]`.
- `resolveDefaultReasoningEffort("openai-compatible", "deepseek-chat")` is `"off"`, while `"deepseek-reasoner"` is `"medium"`.
- `clampReasoningEffort(["off", "high"], "medium")` returns `"high"`; `clampReasoningEffort(["low", "medium", "high"], "off")` returns `"low"`.

- [ ] **Step 2: Run tests to verify they fail**

Run: `npm run test:types && npx vitest run --project node tests/backend/ai-providers-skills-agent.test.ts`
Expected: FAIL with missing `shared/contracts/model-reasoning` module and missing schema members.

- [ ] **Step 3: Implement `shared/contracts/model-reasoning.ts` and update `shared/contracts/rpc.ts` & `shared/contracts/rpc-client.ts`**

- Create `shared/contracts/model-reasoning.ts` mirroring the exact installed `@tanstack/ai-anthropic` (`ANTHROPIC_MODEL_REASONING`), `@tanstack/ai-openai` (`OPENAI_MODEL_REASONING`), `@tanstack/ai-gemini` (`GEMINI_MODEL_REASONING`), and `@tanstack/ai-ollama` (`OLLAMA_MODEL_REASONING` + `UNLISTED_MODEL_REASONING`) level maps (matching tagless Ollama aliases like `qwen3` / `deepseek-r1` cleanly, returning `[]` for non-reasoning Ollama families like `llama*`, `qwen2.5*`, `mistral*`, `gemma*`, `phi*`, and returning `["off", "low", "medium", "high"]` for `openai-compatible` with keyword-based `"medium"` vs `"off"` default).
- Update `shared/contracts/rpc.ts` with `ReasoningEffortSchema`, `StarterTipSchema`, `AgentStarterTipsResultSchema`, `DockTabSchema` (`reasoningEffort`), `AgentStreamStartParamsSchema` (`reasoningEffort`), `BackendEventSchema` (`windows:locateTrack`), and `RPC_CONTRACTS` entries (`"agent.starterTips"`, `"library.trackWorklists"`, `"windows.locateTrack"`).
- Bind the 3 new RPC methods in `shared/contracts/rpc-client.ts`.

- [ ] **Step 4: Run tests to verify they pass**

Run: `npm run test:types && npx vitest run --project node tests/backend/ai-providers-skills-agent.test.ts`
Expected: PASS on type checks and all reasoning capability assertions.

---

### Task 2: Backend Reasoning Forwarding & Multi-Turn Token Usage Persistence

**Files:**
- Modify: `electron/backend/ai/adapter-factory.ts:15-70`
- Modify: `electron/backend/ai/agent-service.ts:348-450`
- Modify: `src/lib/ai/agent-connection.ts:20-35,1073-1277`
- Test: `tests/backend/ai-providers-skills-agent.test.ts`
- Test: `tests/renderer/ai-workbench.test.tsx`

**Interfaces:**
- Consumes: `ReasoningEffort`, `resolveSupportedReasoningEfforts`, `resolveDefaultReasoningEffort`, `clampReasoningEffort` from Task 1.
- Produces (`electron/backend/ai/adapter-factory.ts`):
  - `export function createProviderTextAdapter(provider: ProviderSummary, apiKey: string, modelOverride?: string, reasoningEffort?: ReasoningEffort): AnyTextAdapter`
- Produces (`src/lib/ai/agent-connection.ts`):
  - `export interface ChatTurnUsage { readonly inputTokens: number; readonly outputTokens: number; readonly reasoningTokens?: number | undefined }`
  - `export interface ElectronAgentStreamContext` gains `readonly reasoningEffort?: ReasoningEffort | undefined`
  - `export function extractRowUsages(rows: readonly AgentMessageRow[]): ReadonlyMap<string, ChatTurnUsage>`
  - `export function createElectronAgentConnection(getContext: () => ElectronAgentStreamContext, options?: { readonly onRunUsage?: (conversationId: number, usage: ChatTurnUsage) => void }): ConnectionAdapter`

- [ ] **Step 1: Write failing backend & connection tests**

In `tests/backend/ai-providers-skills-agent.test.ts`:
- Test `createProviderTextAdapter` for `openai-compatible`: when `reasoningEffort` is `"medium"`, adapter exposes `reasoning_effort` capability (`"medium"`); when `"off"` or `undefined`, adapter has no `reasoning` configured (`undefined`).
- Test `AgentService.streamChat`: when a reasoning-capable provider/model is called with `reasoningEffort: "high"` across a 2-iteration tool-call run emitting two `RUN_FINISHED` chunks (`{ promptTokens: 100, completionTokens: 20, totalTokens: 120 }` + `{ promptTokens: 180, completionTokens: 45, totalTokens: 225 }`), `chat()` receives `reasoning: { level: "high", summary: true }` and the persisted final assistant row in `persistence.loadModelMessages` stores `metadata.usage` `{ inputTokens: 280, outputTokens: 65 }`. When called on a non-reasoning model (`gpt-4o-mini`), `reasoning` is omitted.
In `tests/renderer/ai-workbench.test.tsx`:
- Test `extractRowUsages` reads persisted `metadata.usage` keyed by `UIMessage.id` and `createElectronAgentConnection` accumulates multi-step `RUN_FINISHED` chunks into `onRunUsage` while passing `reasoningEffort` inside `startAgentStream`.

- [ ] **Step 2: Run tests to verify they fail**

Run: `npx vitest run --project node tests/backend/ai-providers-skills-agent.test.ts && npx vitest run --project browser tests/renderer/ai-workbench.test.tsx`
Expected: FAIL on missing `extractRowUsages`, missing `reasoningEffort` forwarding, and unpersisted `metadata.usage`.

- [ ] **Step 3: Implement adapter reasoning forwarding, backend usage accumulation/checkpointing & `extractRowUsages`**

- In `electron/backend/ai/adapter-factory.ts`: add optional `reasoningEffort?: ReasoningEffort` to `createProviderTextAdapter`; for `openai-compatible`, attach `reasoning: { levels: { low: "low", medium: "medium", high: "high" }, budget: false }` only when `reasoningEffort !== undefined && reasoningEffort !== "off"`.
- In `electron/backend/ai/agent-service.ts`:
  - Resolve `supported = resolveSupportedReasoningEfforts(provider.kind, effectiveModel)` and `effectiveEffort = params.reasoningEffort !== undefined ? clampReasoningEffort(supported, params.reasoningEffort) : resolveDefaultReasoningEffort(provider.kind, effectiveModel)`.
  - Pass `effectiveEffort` to `createProviderTextAdapter`. If `supported.length > 0 && effectiveEffort !== undefined`, pass `reasoning: effectiveEffort === "off" ? "off" : { level: effectiveEffort, summary: true }` into `chat({ ... })`.
  - Track cumulative `{ inputTokens, outputTokens, reasoningTokens }` across `EventType.RUN_FINISHED` chunks (supporting both `{ promptTokens, completionTokens }` and `SpecTokenUsage[]`); if the run finished without cancellation and total tokens > 0, merge `usage` onto the trailing assistant `ModelMessage.metadata` and call `this.persistence.saveModelMessages(...)`.
- In `src/lib/ai/agent-connection.ts`:
  - Export `ChatTurnUsage` and `extractRowUsages(rows)` matching `agentMessageRowsToUIMessages` ID resolution (`item.id ?? String(row.id)`).
  - Update `createElectronAgentConnection(getContext, options)` to forward `ctx.reasoningEffort`, accumulate `RUN_FINISHED` usage across iterations of a run, and invoke `options?.onRunUsage?.(ctx.conversationId, accumulated)` when the stream ends normally with positive token counts.

- [ ] **Step 4: Run tests to verify they pass**

Run: `npx vitest run --project node tests/backend/ai-providers-skills-agent.test.ts && npx vitest run --project browser tests/renderer/ai-workbench.test.tsx`
Expected: PASS.

---

### Task 3: Backend `agent.starterTips` Dynamic Tips Service (M1)

**Files:**
- Modify: `electron/backend/ai/agent-service.ts`
- Modify: `electron/backend/service/backend-service.ts:953-996`
- Modify: `tests/renderer/test-bridge.ts`
- Test: `tests/backend/ai-providers-skills-agent.test.ts`

**Interfaces:**
- Consumes: `AgentStarterTipsResultSchema`, `StarterTip`, `RPC_CONTRACTS["agent.starterTips"]` from Task 1.
- Produces (`electron/backend/ai/agent-service.ts`):
  - `public async generateStarterTips(params: RpcParams<"agent.starterTips">): Promise<RpcResult<"agent.starterTips">>`
- Produces (`electron/backend/service/backend-service.ts`):
  - Handles `case "agent.starterTips"` dispatching to `this.agent.generateStarterTips(req)`.

- [ ] **Step 1: Write failing tests for `AgentService.generateStarterTips`**

In `tests/backend/ai-providers-skills-agent.test.ts`:
- Test 1 (No enabled provider / offline fallback): returns 3 deterministic locale-matched fallback tips with `source: "fallback"`, `cached: false`, never throws.
- Test 2 (Snapshot cache hit & `forceRefresh`): mocks model returning valid JSON array of 3 tips; first call returns `cached: false` and persists under SQLite `settings` key `__ai_starter_tips_v1__:${locale}`; second call within 30min with unchanged library/history returns `cached: true` without re-invoking model; `forceRefresh: true` bypasses cache and requests fresh tips with previous prompts excluded.
- Test 3 (Malformed JSON / timeout fallback): if model emits non-JSON garbage or aborts, silently returns 3 library-aware fallback tips (`source: "fallback"`).

- [ ] **Step 2: Run test to verify it fails**

Run: `npx vitest run --project node tests/backend/ai-providers-skills-agent.test.ts`
Expected: FAIL with `generateStarterTips` is not a function.

- [ ] **Step 3: Implement `AgentService.generateStarterTips`, wire `backend-service.ts` & add mock in `test-bridge.ts`**

- Implement `generateStarterTips` in `electron/backend/ai/agent-service.ts`:
  - Aggregate `LibraryRepository(this.handle).overview()` (total tracks, missing cover, missing tags, format counts), latest 5 non-null conversation titles, and latest 5 non-undone `edit_batches` summaries.
  - Compute SHA-256 `snapshotHash`; check SQLite `settings` key `__ai_starter_tips_v1__:${params.locale}` (`30 * 60 * 1000` ms TTL).
  - Resolve enabled provider (`params.providerId` → default → first enabled) and non-streaming `chat({ adapter, stream: false, ... })` with `AbortSignal.timeout(8000)`; extract and validate JSON array (`StarterTipSchema` x 3) without writing to `conversations`/`messages`.
  - Catch all provider/timeout/parse failures and return localized deterministic fallback tips reflecting real `overview` counts when tracks > 0.
- Route `"agent.starterTips"` in `electron/backend/service/backend-service.ts` and implement mock handler (supporting two distinct rotatable tip batches on `forceRefresh` + inspectable failure/delay hooks) in `tests/renderer/test-bridge.ts`.

- [ ] **Step 4: Run test to verify it passes**

Run: `npx vitest run --project node tests/backend/ai-providers-skills-agent.test.ts`
Expected: PASS.

---

### Task 4: Cross-Worklist & Cross-Window Strong Track Locate

**Files:**
- Modify: `electron/backend/db/library-repo.ts`
- Modify: `electron/backend/service/backend-service.ts`
- Modify: `electron/main/window-manager.ts:24-30,156-175`
- Modify: `electron/main/rpc-router.ts:35-48,146-177`
- Modify: `electron/main/index.ts:550-605,717-745`
- Modify: `src/lib/api/client.ts:201-241`
- Modify: `src/lib/stores/workbench-store.ts`
- Modify: `src/app/app-root.tsx`
- Modify: `src/components/library/track-table.tsx`
- Modify: `tests/renderer/test-bridge.ts`
- Test: `tests/backend/library-db.test.ts`
- Test: `tests/renderer/workbench.test.tsx`

**Interfaces:**
- Consumes: `"library.trackWorklists"`, `"windows.locateTrack"`, `"windows:locateTrack"` from Task 1.
- Produces (`electron/backend/db/library-repo.ts`):
  - `public listTrackWorklistIds(trackId: number): number[]`
- Produces (`src/lib/stores/workbench-store.ts`):
  - `readonly pendingLocateTrack: { readonly trackId: number; readonly worklistId?: number | undefined; readonly nonce: number } | null`
  - `readonly requestLocateTrack: (trackId: number, worklistId?: number) => void`
  - `readonly clearPendingLocateTrack: () => void`
- Produces (`src/lib/ai/locate-track.ts` — small pure helper or inline shared utility for Chat Diff `定位`):
  - `export async function locateTrackAcrossWorkspaces(trackId: number): Promise<"located-main" | "dispatched-popout" | "not-in-worklist">`

- [ ] **Step 1: Write failing backend & renderer strong-locate tests**

- In `tests/backend/library-db.test.ts`: test `listTrackWorklistIds(trackId)` returns worklists owning the track in ascending order and `[]` for unattached/missing tracks.
- In `tests/renderer/workbench.test.tsx`:
  - Test `requestLocateTrack(trackId, targetWorklistId)` when `activeWorklistId` is on a different playlist and `formatFilter` / `searchText` hides `trackId`: `AppRoot` switches `activeWorklistId` to `targetWorklistId`, clears conflicting filters, selects & sets `focusedTrackId` to `trackId`, invokes virtualizer `scrollToIndex`, and clears `pendingLocateTrack`.
  - Test receiving `"windows:locateTrack"` backend event in main window triggers `requestLocateTrack`, while in a popout window (`windowId !== "main"`) it does NOT hijack popout state and instead `locateTrackAcrossWorkspaces` calls `"windows.locateTrack"`.

- [ ] **Step 2: Run tests to verify they fail**

Run: `npx vitest run --project node tests/backend/library-db.test.ts && npx vitest run --project browser tests/renderer/workbench.test.tsx`
Expected: FAIL with missing `listTrackWorklistIds`, `requestLocateTrack`, and `"windows.locateTrack"`.

- [ ] **Step 3: Implement DB query, Main-process window focus/broadcast, store state, `AppRoot` state machine & `TrackTable` scroll sync**

- Add `listTrackWorklistIds(trackId)` in `electron/backend/db/library-repo.ts` and `"library.trackWorklists"` handler in `electron/backend/service/backend-service.ts`.
- Add `locateTrack` to `PopoutWindowManager`, `MainRpcRouterDeps.windows`, `electron/main/rpc-router.ts`, and `electron/main/index.ts` (focuses `mainWindowRef` if open & not destroyed, restores if minimized, and broadcasts `{ topic: "windows:locateTrack", payload: { trackId, worklistId } }`).
- Handle `"windows:locateTrack"` in `src/lib/api/client.ts` (only when `useWorkbenchStore.getState().windowId === "main"`).
- Add `pendingLocateTrack`, `requestLocateTrack`, `clearPendingLocateTrack` in `src/lib/stores/workbench-store.ts`.
- In `src/app/app-root.tsx`: add a clean `useEffect` observing `pendingLocateTrack`, `activeWorklistId`, `rows`, `total`, `libraryQuery.isFetching`, `searchText`, `formatFilter`, `hasCoverFilter`:
  1. Switch `activeWorklistId` to `pending.worklistId` if needed;
  2. When `!libraryQuery.isFetching` on the target worklist: if `rows.some(r => r.id === pending.trackId)`, call `selectTrack(pending.trackId, "single", rows.map(r => r.id))` (leaving `TrackTable` to scroll + clear `pendingLocateTrack`); else if filters are active, call `clearFilters()`; else if `total > rows.length`, fetch `desktopRpc["library.tracksGet"]({ ids: [pending.trackId] })` and set `searchText` to track title (or basename) once (guarded by ref per `pending.nonce` to prevent loops); else clear `pendingLocateTrack` and toast `agent.write.locateMissing`.
- In `src/components/library/track-table.tsx`: add a `useEffect` watching `pendingLocateTrack` and `rows` that finds `rowIndex` for `pendingLocateTrack.trackId`, calls `virtualizerRef.current?.scrollToIndex(rowIndex, { align: "center" })`, clears `pendingLocateTrack`, and focuses/scrolls cleanly.
- Update `tests/renderer/test-bridge.ts` with `"library.trackWorklists"` & `"windows.locateTrack"` handlers.

- [ ] **Step 4: Run tests to verify they pass**

Run: `npx vitest run --project node tests/backend/library-db.test.ts && npx vitest run --project browser tests/renderer/workbench.test.tsx`
Expected: PASS.

---

### Task 5: Symmetrical i18n Catalog & Monochrome Editorial Markdown/Motion Styles

**Files:**
- Modify: `messages/parts/agent.en.json`
- Modify: `messages/parts/agent.zh-CN.json`
- Modify: `src/styles/app.css:203-215,445-562`

**Interfaces:**
- Produces: compiled Paraglide message functions in `src/paraglide/messages` (`npm run i18n:compile`) for all effort levels, 2A trace summaries, C3 `+` menu & code copy, E2 dynamic tips, and strong-locate toasts.
- Produces: CSS rules in `src/styles/app.css` for `.mm-markdown` (`13.5px / 1.65`), `.mm-markdown-pre` code-block wrapper, and `@keyframes mm-thinking-shimmer` / `.mm-thinking-shimmer` (automatically disabled under `@media (prefers-reduced-motion: reduce)`).

- [ ] **Step 1: Add symmetrical `en` and `zh-CN` keys in `messages/parts/agent.{en,zh-CN}.json`**

Add identical key sets to both `messages/parts/agent.en.json` and `messages/parts/agent.zh-CN.json`:
- `agent.effort.label`, `agent.effort.triggerAria`, `agent.effort.reasoningBadge`, `agent.effort.unsupported`, `agent.effort.off|minimal|low|medium|high|xhigh|max`, `agent.effort.desc.off|minimal|low|medium|high|xhigh|max`
- `agent.trace.thinkingRunning`, `agent.trace.thinkingDone`, `agent.trace.thinkingWithSteps`, `agent.trace.failedSummary`, `agent.trace.thinkingLabel`
- `agent.composer.plusAria`, `agent.composer.attachSkill`, `agent.code.copy`, `agent.code.copied`, `agent.code.blockFallback`
- `agent.empty.tipsHeading`, `agent.empty.tipsRefresh`, `agent.empty.tipSource.library`, `agent.empty.tipSource.history`, `agent.empty.tipSource.fallback`
- `agent.write.locateToast`, `agent.write.locateToastPopout`, `agent.write.locateMissing`

- [ ] **Step 2: Run i18n merge & compile check**

Run: `npm run i18n:compile && node scripts/merge-messages.mjs --check`
Expected: PASS with zero missing keys or drift between `en` and `zh-CN`.

- [ ] **Step 3: Update `src/styles/app.css`**

- Refine `.mm-markdown` to match Monochrome Editorial typography (`font-size: 13.5px; line-height: 1.65;`) with crisp spacing for headings, inline code, tables, lists, blockquotes, and `.mm-markdown-pre` container styling using `tokens.css` variables.
- Add `.mm-thinking-shimmer` / `.mm-thinking-pulse` keyframe classes and ensure `@media (prefers-reduced-motion: reduce)` stops all animations cleanly.

- [ ] **Step 4: Verify CSS & TypeScript compilation**

Run: `npm run check`
Expected: PASS (0 errors).

---

### Task 6: Modular Chat UI Sub-Components (`src/components/ai/*`)

**Files:**
- Create: `src/components/ai/message-parts.ts`
- Create: `src/components/ai/chat-header.tsx`
- Create: `src/components/ai/thinking-trace-group.tsx`
- Create: `src/components/ai/write-receipt-card.tsx`
- Create: `src/components/ai/chat-composer.tsx`
- Create: `src/components/ai/chat-empty-state.tsx`
- Create: `src/components/ai/chat-message-list.tsx`
- Modify: `src/components/ai/tool-trace-card.tsx` (re-export `WriteReceiptCard` / keep compatibility wrapper if needed)

**Interfaces:**
- Consumes: `ReasoningEffort`, `StarterTip`, `ProviderSummary`, `SkillSummary`, `ConversationSummary`, `resolveSupportedReasoningEfforts`, `resolveDefaultReasoningEffort`, `clampReasoningEffort`, `ChatTurnUsage`, `WorkbenchMenu*`.
- Produces:
  - `groupMessageParts(parts: UIMessage["parts"]): MessageSegment[]` (`"activity-group" | "write-card" | "text"`) and `extractPlainAssistantText(parts: UIMessage["parts"]): string` in `message-parts.ts`.
  - `<ChatHeader />` (H1), `<ThinkingTraceGroup />` (2A), `<WriteReceiptCard />` (W1), `<ChatComposer />` (C3 + Model/Effort), `<ChatEmptyState />` (E2), `<ChatMessageList />` (方案 A).

- [ ] **Step 1: Write unit test coverage for `message-parts.ts` grouping & pure segment helpers**

In `tests/renderer/ai-workbench.test.tsx`, add assertions verifying `groupMessageParts` merges adjacent `thinking` + read-only `tool-call` parts (`search_tracks`, `list_artist_variants`, `mcp_*`) into a single `"activity-group"`, isolates write tools (`update_tags`, `set_cover`, `transcode_tracks`, `import_paths`, `remove_from_worklist`) into `"write-card"` segments, and ignores empty text parts.

- [ ] **Step 2: Run browser test to verify failure**

Run: `npx vitest run --project browser tests/renderer/ai-workbench.test.tsx`
Expected: FAIL because `@/components/ai/message-parts` does not exist yet.

- [ ] **Step 3: Implement `message-parts.ts` and the 6 focused Chat UI components**

Build each component cleanly under `src/components/ai/` (all <= 250–300 lines, zero duplicated logic, strictly using `tokens.css` variables and `WorkbenchMenu`):
- **`message-parts.ts`**: `isWriteToolName`, `resolveToolLabel`, `parseToolOutputCandidate`, `groupMessageParts`, `extractPlainAssistantText`, `formatStructuredWriteSummary` (`transcode_tracks`, `import_paths`, `remove_from_worklist`).
- **`chat-header.tsx` (H1)**: `34px` header (`bg-bg border-b border-border`), left title `WorkbenchMenu` trigger (`data-testid="chat-history-menu"`, conversations radio/list + separator + Rename/Compact/Delete actions) with inline zero-jump `<form>` rename swap (`Esc` cancels), right single `+` new-conversation button.
- **`thinking-trace-group.tsx` (2A)**: single borderless clickable summary line (streaming dot + `.mm-thinking-shimmer` while active, collapsed single-line summary when complete, `--err` summary when failed), expanding to `border-l-2 border-border-strong pl-3` reasoning text + clickable read-only tool rows with nested JSON args/result disclosure.
- **`write-receipt-card.tsx` (W1)**: compact receipt (`rounded-[10px] border border-border bg-bg-panel p-2.5`, `data-testid={`tool-card-${part.name}`}`). Batch writes lazily query `desktopRpc["edit.batchDiff"]({ batchId })` when `Diff` is expanded, sync `undoneAt !== null`, wire `撤销` to `edit.undoBatch`, and wire `定位` to `locateTrackAcrossWorkspaces` (from Task 4). Non-batch writes render summary counts and output paths/errors with **zero Undo button**.
- **`chat-composer.tsx` (C3 + Model + Effort)**: queued follow-up tray above card (`data-testid="agent-queued-list"`), elevated floating card (`rounded-[15px] border border-border-strong bg-bg-elev p-2.5 shadow-sm`), attached `/skill` chips, auto-resizing `<textarea>` (with IME `isComposing` + `< 50ms` `compositionend` guard and `/` keyboard-navigable `role="listbox"` popover), bottom-left single `+` `WorkbenchMenu` (`/ 附加技能`, `MCP (N)`, `压缩上下文`), bottom-right unified `Model + ReasoningEffort` `WorkbenchMenu` (dynamically rendering only `resolveSupportedReasoningEfforts(kind, model)` buttons + provider-grouped `visibleModels` + `配置模型供应商…`; locked when `isLoading`), and circular send/enqueue/stop buttons.
- **`chat-empty-state.tsx` (E2)**: no-provider CTA card, or ready empty state with centered `✦` heading + subtitle + `为你推荐` (`agent.starterTips` query + 3-row skeleton shimmer + `↻ 换一批` refresh + 3 clickable tip buttons) above bottom-pinned `<ChatComposer />`.
- **`chat-message-list.tsx` (方案 A)**: `role="log"`, right-aligned borderless user bubbles (`data-testid="agent-message-user"`), unboxed assistant prose (`data-testid="agent-message-assistant"`), custom `<pre>` Markdown renderer with language header + `复制` button, reply `复制回复` + `agent.usage` token readout, dismissible error banner with `技术详情`/`复制详情`, and floating circular `↓` jump-to-bottom button when `scrollHeight - scrollTop - clientHeight > 80`.
- Update `src/components/ai/tool-trace-card.tsx` to preserve `ReasoningDisclosure` & `ToolTraceCard` named exports (delegating to `ThinkingTraceGroup` / `WriteReceiptCard`) so existing imports stay backwards-compatible during Task 7 transition.

- [ ] **Step 4: Run browser test on `message-parts` & typecheck**

Run: `npm run typecheck && npx vitest run --project browser tests/renderer/ai-workbench.test.tsx`
Expected: `message-parts` unit tests pass (existing `ChatTabPane` integration test may still reference old layout until Task 7/8).

---

### Task 7: Wire Redesigned `ChatTabPane` & React Query Keys

**Files:**
- Modify: `src/lib/api/client.ts:41-66` (add `editBatchDiff` and `agentStarterTips` queryKeys)
- Modify: `src/components/dock/chat-tab-pane.tsx`

**Interfaces:**
- Consumes: Task 6 components (`ChatHeader`, `ChatEmptyState`, `ChatMessageList`, `ChatComposer`), `createElectronAgentConnection` + `extractRowUsages` (Task 2), `resolveSupportedReasoningEfforts` + `clampReasoningEffort` + `resolveDefaultReasoningEffort` (Task 1), `workbench-store` (`updateTab`, `openSettings`).
- Produces: streamlined `ChatTabPane` (`~250-350` lines) preserving `pendingPromptsByConv`, `streamContextRegistry`, auto-title derivation, `agent.messagesList` pagination (`Load earlier messages`), `agent.compact`, `agent.cancel`, `reasoningEffort` persistence on tab, and live/persisted `ChatTurnUsage` correlation.

- [ ] **Step 1: Add `editBatchDiff` and `agentStarterTips` query keys to `src/lib/api/client.ts`**

Add `editBatchDiff: (batchId: number) => ["edit", "batchDiff", batchId] as const` and `agentStarterTips: (providerId: number | null, model: string, locale: Locale) => ["agent", "starterTips", providerId ?? 0, model, locale] as const` in `queryKeys`.

- [ ] **Step 2: Refactor `src/components/dock/chat-tab-pane.tsx` to compose the redesigned modular components**

- Compute `supportedEfforts = activeProvider ? resolveSupportedReasoningEfforts(activeProvider.kind, effectiveModel) : []` and `effectiveEffort = clampReasoningEffort(supportedEfforts, tab.reasoningEffort) ?? (activeProvider ? resolveDefaultReasoningEffort(activeProvider.kind, effectiveModel) : undefined)`.
- Include `reasoningEffort: effectiveEffort` inside `ElectronAgentStreamContext`.
- Pass `onRunUsage` into `createElectronAgentConnection` and merge live turn usages with `extractRowUsages(loadedRows)` so `ChatMessageList` displays cumulative usage for both live and restored assistant messages.
- Compose `<ChatHeader />`, `<ChatEmptyState />` (when `activeConversation === null`), and `<ChatSessionBody />` (`<ChatMessageList />` + `<ChatComposer />`) inside `.mm-dock-pane` with `mx-auto w-full max-w-[600px]` reading discipline.

- [ ] **Step 3: Run typecheck & lint**

Run: `npm run check`
Expected: PASS (0 TS/oxlint/oxfmt errors).

---

### Task 8: Full Test Suite, `axe-core` A11y Audit & Final Verification Gate

**Files:**
- Modify: `tests/renderer/ai-workbench.test.tsx`
- Modify: `tests/renderer/test-bridge.ts`

**Interfaces:**
- Exercises end-to-end flows across `AppRoot`, `ChatTabPane`, `PopoutWindowView`, `TrackTable`, `AgentService`, `LibraryRepository`, and `axe-core`.

- [ ] **Step 1: Update & expand `tests/renderer/ai-workbench.test.tsx` to verify all redesigned Chat features**

Update existing assertions that targeted the old split `<select>` / 4-button header / old `ToolTraceCard` DOM and add real interactive Chromium assertions for:
1. **H1 Header**: `Session history` (`chat-history-menu`) dropdown opens, switches conversations, triggers inline rename (`Save` / `Esc`), runs `Compact`, and deletes conversation; `+` button starts a new conversation.
2. **E2 Dynamic Tips**: empty state fetches `agent.starterTips`, renders 3 dynamic tip cards, `Refresh` (`forceRefresh: true`) rotates tips, clicking a tip creates a conversation and streams the response.
3. **C3 Composer & Thinking Effort**:
   - `+` menu opens `/ Skill`, `MCP (N)`, and `Compact`;
   - typing `/` or clicking `/ Skill` opens keyboard-navigable `role="listbox"` (`ArrowDown` + `Enter` attaches skill);
   - unified `Model + Effort` popover disables unsupported effort stops (e.g., `off` disabled on `claude-sonnet-4-6`; `qwen3:14b` shows only `off` & `high`; `gpt-4o-mini` hides/disables effort stops) and forwards chosen `reasoningEffort` in `startAgentStream`;
   - IME composition guard (`compositionend` + `<50ms` `Enter`) does not submit;
   - queued follow-up messages during streaming & `Stop` cancellation work.
4. **2A + W1 + 方案 A Message Flow**:
   - `2A` collapses consecutive `thinking` + read-only tool calls into one summary line, expands `border-l-2` reasoning & tool JSON;
   - `W1` renders compact receipt card, lazily fetches `edit.batchDiff` on `Diff` click, renders `before → after`, disables undo on already-undone or non-batch (`transcode_tracks`) tools, triggers cross-worklist/filter-clearing `Locate`, and executes `Undo`;
   - Message reply copy, code-block copy, cumulative token usage display (`extractRowUsages` + live `onRunUsage`), and scroll-to-bottom floating `↓` button visibility.
5. **Accessibility**: `axe.run(document.body)` passes with **0 critical or serious violations** in both Light and Dark themes.

- [ ] **Step 2: Run full project verification gate**

Run: `npm run check && npm run test:types && npm run test:node && npm run test:browser && npm run build`
Expected: ALL checks, type tests, Node backend tests, Chromium browser + `axe-core` tests, and production Electron-Vite build PASS cleanly.
