# Music Manage 全应用设计语言统一规格（方案 B · Seamless Hairline Monochrome Pro）

> 日期：2026-11-26  
> 状态：终稿已确认（`方案 B + S1 + P1 + E1 + B1-a + B2-b + B3-a`）  
> 适用范围：Electron + React 19 桌面应用（`src/`、`tests/`、`messages/`）  
> 关联前序规格：[2026-11-23-monochrome-pro-workbench-design.md](./2026-11-23-monochrome-pro-workbench-design.md)、[2026-11-25-chat-redesign-design.md](./2026-11-25-chat-redesign-design.md)

---

## 1. 背景与目标（Why & Goals）

设置页面在按现代桌面应用结构重塑后，形成了“柔和圆角阶梯、Chrome 侧栏搜索、纯面包屑下钻、Monochrome Pro 分段胶囊与单色开关”的精致界面语言；但现有主工作台（`TopTitlebar`、`ProjectTabsBar`、`DockPanel`、Dock 工具表单、以及基于 `5px/2px` 微圆角与 `2px` 黑底线 Tab 的旧控件）与新设置弹窗之间出现了明显的视觉断层。

本次统一重设计的目标是在 **严格保留全部现有交互逻辑（尤其是左/下/右三区 Dock 的全部交互、多标签拖拽与弹出、命令中心、以及 27px 高密度曲目表操作习惯）** 的前提下，通过 **方案 B（Seamless Hairline Monochrome Pro）** 让主页与设置页共用同一套视觉语法：

1. **统一几何与质感语言**：采用一致的圆角阶梯（`--r-sm: 6px`、`--r-md: 8px`、`--r-lg: 12px`、`9999px`）、柔和底块激活态、Chrome/Canvas/Panel 层级与全应用复用原语组件（`MonochromeSwitch`、`SegmentedControl`、`HairlineSection`、`HairlineRow`、`StatusBadge`、`BreadcrumbHeader`）。
2. **完整落地选定方案组合**：
   - **整体风格（Scheme B）**：零外周缝隙正交细线骨架（`1px --border` 精细分隔），保住横向曲目表与工程效率。
   - **顶部与标尺（B1-a）**：`40px` 一体化可拖动 Chrome 顶栏块（含 `TopTitlebar` 与 `PopoutWindowView`）+ 严格齐平的 **`34px`** 工作列表标签条与左/下/右 Dock 标签栏 + **`64px`** 统一播控底栏。
   - **表格密度（B2-b）**：严格维持现行 **`27px` 曲目行高 / `25px` 表头高度**，纯扁平虚拟滚动表格。
   - **内部表单材质（B3-a）**：设置页右侧画布与 Dock 内部工具/属性表单**取消“框套框”的多层圆角卡片**，改用通栏 `bg-bg-panel border-b border-border` 分组标题条 + 边缘到边缘 `1px` 分割行，形成内外一致的精密平铺网格。
   - **设置中心（S1 + P1 + E1 + 纯面包屑）**：`min(1040px, 92vw) × min(700px, 86vh)` 全出血 `ModalFrame`（消除双顶栏），`232px` 带全局实时搜索的 Chrome 侧栏，**移除 `←` / `→` 上一步/下一步按钮、改用 `ChevronRightIcon` 纯可点击面包屑导航**；供应商 `P1`（含如实展示 `hasApiKey: boolean`）与 MCP / Skills `E1` 全栈 Master-Detail 下钻。
3. **纯 `lucide-react` 线性图标与原交互保真**：全应用零表情符号，继续沿用当前清晰的 Lucide 图标家族；顶栏右侧保持原版仅 3 枚 Dock 开关图标（`PanelLeftIcon`、`PanelBottomIcon`、`PanelRightIcon`），三区 Dock 与底部播控栏交互逻辑零改动。

---

## 2. 非目标与反目标（Non-Goals & Anti-Goals）

### 2.1 非目标（Non-Goals）
- 不修改 Electron 主进程 IPC / RPC schema 协议或数据库结构（例如 `ProviderSummarySchema` 仍仅返回 `hasApiKey: boolean`，前端据此如实文案化展示）。
- 不新增顶栏按钮（如额外放置“设置”按钮或播放列表新建按钮）、不在 `ProjectTabsBar` 添加曲目计数徽章或 `+` / `...` 按钮。
- 不改变左/下/右三区 Dock 的拖拽、弹出（Popout）、关闭、Tab 右键菜单或快捷键行为。
- 不引入专辑封面墙、专辑分组头或超过 `27px` 的表格行高。

### 2.2 反目标（Anti-Goals）
- **禁止**在设置页顶部出现“上一个 / 下一个（`← →`）”箭头按钮，或由未隐藏 `ModalFrame` 默认标题栏造成双顶栏。
- **禁止**再次出现“白盒套白盒”的多重外边距圆角大卡片包裹设置表单或 Dock 属性表单（必须遵守 **B3-a** 通栏细线分段）。
- **禁止**在文案或徽章中伪造未配置的敏感信息末四位（例如假 `····8a4f`）；必须诚实显示键是否已配置在系统钥匙串中。
- **禁止**出现表情符号或杂项 Unicode 图标替代 `lucide-react` 矢量图标。
- **禁止**破坏 WCAG 2.1 AA（`axe-core` Light & Dark 0 critical/serious 违规）、`en` / `zh-CN` 完整双语同步或窄屏 `< 1000px` Dock 浮层行为。

---

## 3. Scheme B 统一设计令牌与标尺（Design Tokens & Primitives）

### 3.1 色彩与圆角令牌（`src/styles/tokens.css`）
- **色彩**：完整保留现有 Monochrome Pro Light & Dark 全部语义变量（`--bg`, `--bg-chrome`, `--bg-panel`, `--bg-elev`, `--bg-subtle`, `--bg-hover`, `--bg-row-alt`, `--bg-sel`, `--bg-play`, `--border`, `--border-strong`, `--fg`, `--fg-2`, `--fg-3`, `--accent`, `--accent-soft`, `--accent-fg`, `--ok`, `--warn`, `--err`, `--cue`, `--focus`）。
- **圆角更新**：
  - `--r-sm: 6px`（原 `5px` — 按钮、输入框、胶囊 Tab、`CommandCenter` 触发条、徽章微粒）
  - `--r-md: 8px`（原 `7px` — 分段轨道 `SegmentedControl`、下拉菜单容器、预设卡、`44×44` / `96×96` 封面图）
  - `--r-lg: 12px`（原 `11px` — 弹窗 `ModalFrame`、悬浮 `ChatComposer`）
  - 正圆 `rounded-full`：`MonochromeSwitch`、状态胶囊 `StatusBadge`、底栏中心主播放/暂停钮。

### 3.2 布局标尺常量（`src/components/layout/layout-metrics.ts` & CSS）
| 常量 / 区域 | 旧值 | Scheme B (`B1-a + B2-b`) 新值 | 说明 |
|---|---:|---:|---|
| `TOP_BAR_HEIGHT` | `38` | **`40`** | `TopTitlebar` & `PopoutWindowView` 顶栏高度 |
| `TABS_BAR_HEIGHT` | `31` | **`34`** | `ProjectTabsBar` & `DockPanel` 标签栏齐平高度 |
| `FOOTER_HEIGHT` | `66` | **`64`** | `UnifiedFooter` 统一三区播放底栏高度 |
| `TRACK_HEADER_HEIGHT` | `25` | **`25`** | 保持不变（`B2-b`） |
| `TRACK_ROW_HEIGHT` | `27` | **`27`** | 保持不变（`B2-b`） |
| 居中表格+底 Dock 计算公式 | `calc(100vh - 285px)` | **`calc(100vh - 288px)`** | `40 + 34 + 64 + 150 = 288`（`computeMaxPropertiesHeight(600) === 312`） |

同步更新 `src/styles/workspace-grid.css`、`src/styles/shell-overlay.css`（`inset-block-start: 40px; inset-block-end: 64px`）并通过 `node scripts/gen-breakpoints.mjs` 重新生成 `src/styles/breakpoints.generated.css`。

### 3.3 全应用共享原语（`src/components/ui/scheme-b-primitives.tsx`）
为消除设置页与 Dock 面板的样式分叉与重复实现，抽离以下极简原语组件：
1. **`MonochromeSwitch`**：无障碍原生 `<button type="button" role="switch" aria-checked={checked}>`，34×18px 轨道、14px 滑块、Monochrome `--accent` 激活底色与焦点环。
2. **`SegmentedControl<T>`**：`<div role="radiogroup">` 包裹 `<button type="button" role="radio" aria-checked={selected}>`，`--r-md` 轨道与 `--r-sm` 激活滑块，支持水平方向键 `ArrowLeft` / `ArrowRight`。
3. **`HairlineSection`**：落实 **B3-a** 的通栏分组块——`px-6 py-2 border-b border-border bg-bg-panel text-xs font-medium text-fg-2` 标题条（可选右侧槽位）+ 子项 `divide-y divide-border`。
4. **`HairlineRow`**：统一键值对/开关/跳转行，支持可选点击下钻悬停态与无障碍按钮语义。
5. **`StatusBadge`**：带 6px 语义状态点（`ok | warn | err | cue | neutral`）的 `rounded-full` 徽章，色彩严格恪守 `--ok / --warn / --err / --cue`。
6. **`BreadcrumbHeader`**：`40px` 纯面包屑顶栏，可点击父级历史项 + `ChevronRightIcon` 分隔符 + 右侧操作槽，不含任何 `←` / `→` 箭头钮。

---

## 4. 主页工作台与 3-Dock 统一设计（只改 UI，交互零改动）

| 模块 | 文件路径 | UI 升级细节（保持原有全部事件、快捷键、DnD、右键菜单与测试钩子） |
|---|---|---|
| **顶栏** | `src/components/layout/top-titlebar.tsx` | 高度 `40px`（`workbench-titlebar`），居中 `CommandCenter` 与右侧 3 枚原生 Lucide 按钮（`PanelLeftIcon`, `PanelBottomIcon`, `PanelRightIcon`, `size-7 rounded-[var(--r-sm)]`），激活态采用清晰 `bg-bg-sel text-fg`。 |
| **命令中心** | `src/components/layout/command-center.tsx` | 触发按钮升级为 `h-[28px] rounded-[var(--r-sm)] border-border bg-bg hover:border-border-strong`；弹出列表项采用 `h-8 rounded-[var(--r-sm)]`，保持全部搜索与 `>` 命令模式不变。 |
| **工作列表标签** | `src/components/layout/project-tabs-bar.tsx` | 高度 `34px`（`workbench-tabs`），取消激活条下方硬黑 `after:h-[2px]` 下划线，改用紧凑柔和胶囊选中态 `h-[26px] rounded-[var(--r-sm)] bg-bg-sel font-medium text-fg`；严格不增加曲目计数与多余按钮。 |
| **三区 Dock 壳层** | `src/components/dock/dock-panel.tsx` | 标签条统一为 `h-[34px] border-b border-border bg-bg-chrome px-1.5` 与工作列表栏完全齐平；Tab 改为 `h-[26px] rounded-[var(--r-sm)]` 胶囊选中态（`bg-bg font-medium text-fg shadow-xs ring-1 ring-border-strong`）；完整保留 Tab 关闭、`[+] [▾] [↗]` 与拖拽移动。 |
| **弹出窗口** | `src/components/dock/popout-window-view.tsx` | 顶栏同步改为 `h-[40px]`，保留原版 `ArrowDownLeftIcon` 收回主窗口按钮。 |
| **曲目主表** | `src/components/library/track-table.tsx` | 严格保持 `25px` 表头 + `27px` 行高（`B2-b`），行选中改为精致左缘 `shadow-[inset_2px_0_0_var(--accent)]` 与柔和 `bg-bg-sel`，健康列与等宽技术参数排版与全端字体色彩一致，图标保持 Lucide `PlayIcon` / `PauseIcon` / `CheckIcon` / `AlertTriangleIcon`。 |
| **底部播控栏** | `src/components/layout/unified-footer.tsx` | 高度 `64px`；`44×44` 封面圆角升至 `rounded-[var(--r-md)]`（`8px`）；中心 5 按钮（`SkipBack`, `Play/Pause`, `Square`, `SkipForward`, 模式图标）严格保留，**主播放/暂停钮强化为实体圆形 `size-7 rounded-full bg-accent text-accent-fg`（禁用状态降透），打造明确视觉焦点**；右侧音量静音与进度条保持 `mm-footer-slider`。 |
| **Dock 工具面板** | `track-properties-tab-pane.tsx`、`multi-properties-tab-pane.tsx`、`transcode-tab-pane.tsx`、`dedupe-organize-tab-pane.tsx` | 工具栏改用 `SegmentedControl`（如属性 `common | allTags | file`、批量编辑、整理/查重模式）；正文内部表单全面采用 **B3-a `HairlineSection` + `HairlineRow` + `MonochromeSwitch`**，消除零散边框；保持全部 `data-testid`、label 与交互流。 |
| **AI 对话栏** | `chat-header.tsx`、`chat-composer.tsx` | `ChatHeader` 与内部操作钮圆角对齐 `--r-sm (6px)`；`ChatComposer` 外框使用 `rounded-[var(--r-lg)] (12px)` 与设置弹窗统一。 |
| **全局弹窗框** | `src/components/dialogs/modal-frame.tsx` | 保持默认带标题样式兼容其它小弹窗，同时新增 `hideHeader?: boolean` 与 `flushBody?: boolean`：当 `hideHeader=true` 时仅渲染 `sr-only` 的 `<Dialog.Title>` / `<Dialog.Description>` 保持 ARIA `aria-labelledby`/`aria-describedby` 完整、同时让内部内容直抵弹窗四边（消除 Settings 双重顶栏）。 |

---

## 5. 设置页重构规格（`S1 + P1 + E1 + B3-a + 纯面包屑`）

### 5.1 窗口尺度与左侧 Chrome 导航（`src/components/dialogs/settings-dialog.tsx`）
- **S1 尺寸不变性**：使用 `<ModalFrame hideHeader flushBody sizeClass="w-[min(1040px,92vw)] h-[min(700px,86vh)]" ...>`，跨任意分区与下钻子视图外框尺寸漂移 `< 1px`。
- **左侧 `232px` Chrome 导航栏（`bg-bg-chrome border-r border-border`）**：
  - 顶部全局搜索框（`src/components/settings/settings-search-index.ts`）：输入关键字实时筛选 6 大分区及具体设置项、已配置供应商、技能与 MCP 服务器，点击命中项直达对应分区或详情视图并清空搜索；输入框内按 `Escape` 优先清空搜索而非关闭弹窗。
  - 下方保留两分组与 6 枚带 Lucide 图标的 `role="tab"`（`id="settings-tab-${id}"`，`ArrowDown/ArrowUp/Home/End` 键盘导航无损）。切换一级导航 tab 时自动重置对应子页面的下钻栈回到列表根视图，防止旧面包屑残留。

### 5.2 40px 纯面包屑顶栏与 `SettingsHeaderContext`
- 通过轻量的 `SettingsHeaderContext` 让右侧子页面（`ProvidersSettingsTab`、`SkillsSettingsTab`、`McpSettingsTab`）动态向 `40px` 顶栏声明：
  - `breadcrumbs: readonly BreadcrumbItem[]`（纯可点击路径 + `ChevronRightIcon` 分隔，**无任何 `←` / `→` 按钮**）
  - `actions?: ReactNode`（如列表视图的 `+ Add provider` / `Paste JSON Import` / `+ Install from folder`、详情视图的 `Set as default` 等）
- 顶栏右侧紧随 `<Dialog.Close>` `XIcon` 关闭按钮。

### 5.3 应用偏好 3 分区（`B3-a` 无缝细线排版）
- **通用 (`general`)**：`SegmentedControl` 切换外观（`system | light | dark`，带 `id="settings-theme"`）与语言（`en | zh-CN`，带 `id="settings-locale"`），`MonochromeSwitch` 切换「启动时恢复工作台」。
- **播放与缓存 (`playback`)**：`SegmentedControl` 播放顺序（保留 `data-testid="settings-playback-mode"`），`mm-footer-slider` 音量滑块，`MonochromeSwitch` 转码兜底；缓存区呈现可视化用量条（`bytes / limitBytes` + 文件数）+ `<select id="settings-cache-limit">` 上限 + `Clear cache` 清理确认/操作。
- **关于与诊断 (`about`)**：顶部应用标识条（版本、平台、打开数据目录）+ `B3-a` 9 行组件版本清单 + `SegmentedControl` 日志级别（`info | debug`）、日志文件统计与「导出诊断包 (.zip)」按钮（保留 `data-testid="diagnostics-export-status"` 等）。

### 5.4 AI 与扩展 3 分区（`P1` + `E1` + `B3-a`）
- **供应商 (`providers` — `P1` 全栈 Master-Detail)**：
  - **列表视图 (`list`)**：显示「默认供应商」与「其他已配置供应商」清单行（`data-testid="provider-row-${id}"`，点击下钻详情）+ 5 项快捷预设条（OpenAI / Anthropic / Gemini / DeepSeek / Ollama）+ 空状态卡；顶部按钮 `+ Add provider`。
  - **详情视图 (`detail`)**：面包屑 `Providers › <Name>`；按 `B3-a` 划分状态开关 & `Test connection`、协议/`Base URL`/`apiDialect`/`Allow insecure HTTP`、系统钥匙串凭据（诚实显示 `Key configured` / `No key configured`，**修正文案移除不存在的“末四位 / last four characters”描述**）、默认模型 + `Fetch models` + `visibleModels` 独立开关 + 自定义模型 ID 添加、`Set as default` 与 `Delete` 确认。
  - **添加视图 (`add`)**：面包屑 `Providers › Add provider`；预设一键填充 + 完整 Zod/URL 校验表单；保存成功返回列表（或进入新详情）。
- **技能 (`skills` — `E1` Master-Detail)**：
  - **列表视图 (`list`)**：搜索框 + `All | Built-in | User` 分段筛选 + 顶部按钮展开/收起「安装本地目录 (`Install from folder`)」条 + 技能行（`data-testid="skill-row-${source}-${name}"`：`Builtin/User`、`Override`、警告提示、独立启用 `Switch`、仅用户技能可点的 `Remove`、点击下钻）。
  - **详情视图 (`detail`)**：面包屑 `Skills › <name>` + `data-testid="skill-preview-panel"`，呈现开关、警告横幅、元信息行（`License`、`Compatibility`、`Allowed tools`、`Directory`、`Resources`）与 `SKILL.md` 正文。
- **MCP 服务器 (`mcp` — `E1` Master-Detail)**：
  - **列表视图 (`list`)**：顶部 `Paste JSON Import` + `Add server`；服务器行（`data-testid="mcp-server-row-${id}"`，状态徽章 `Connected / Needs authorization / Failed / Disabled`、鉴权徽章、`Switch`、点击下钻）。
  - **详情视图 (`detail`)**：面包屑 `MCP › <name>`；连接状态 & 错误横幅 + `Connect/Disconnect` + `Authorize/Cancel`（OAuth）+ 连接与鉴权字段 + 可折叠 `Tools (N)` 逐工具 `toolPolicy` 开关 + 删除确认。
  - **新增 (`add`) & JSON 导入 (`import-json`)**：面包屑 `MCP › Add MCP server` / `MCP › Import MCP servers from JSON`，完整支持预览、覆盖开关（`jsonOverwrite`）及 skipped 明细（`stdio` / `invalid-url` / `invalid-config` / `prefix-collision`）。

---

## 6. 无障碍、国际化与验证矩阵（A11y, i18n & Verification）

- **Paraglide i18n (`messages/parts/*.json`)**：新增面包屑、设置搜索占位/空结果、方案 B 偏好分段标签文案，并同步修正 `providers.{en,zh-CN}.json` 中关于 API Key 末四位的不实表述；每次修改后运行 `npm run i18n:compile` 并由 `node scripts/merge-messages.mjs --check` 护航。
- **断点 CSS 生成**：每次修改 `layout-metrics.ts` 或 `shell-overlay.css` 后运行 `node scripts/gen-breakpoints.mjs` 并经 `--check` 校验。
- **受影响测试预期同步升级**：
  - `tests/backend/phase0-foundation.test.ts`：`computeMaxPropertiesHeight(600)` 断言由 `315` 更新为 `312`。
  - `tests/renderer/app-root.test.tsx`、`tests/renderer/workbench.test.tsx`、`tests/renderer/dialogs.test.tsx`、`tests/e2e/electron-phase0.spec.ts`：通用/播放/关于中由 `<select>` / `<checkbox>` 升级为 `SegmentedControl (role="radio")` / `MonochromeSwitch (role="switch")` 的控件同步更新测试交互方式，保持所有业务断言、i18n 切换与 `axe-core`（Light + Dark 0 严重违规）完整覆盖。
  - `tests/renderer/ai-workbench.test.tsx`：Providers (`P1`) 与 Skills/MCP (`E1`) 测试步骤适配列表 → 下钻详情 / 独立新增 & 导入页交互，完整保留全部校验、RPC 错误处理、OAuth 流程、工具授权切换与 `axe-core` 扫描。
- **最终验收命令**：`npm run check`、`npm run test:types`、`npm run test:node`、`npm run test:browser`。
