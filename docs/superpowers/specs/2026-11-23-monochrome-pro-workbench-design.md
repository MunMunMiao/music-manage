# Music Manage 全模块重设计规格（Monochrome Pro · AI-Native 音乐管理 IDE）

> 日期：2026-11-23  
> 状态：已确认（2026-11-23）  
> 模式：**可破坏性重构（0 历史负担）**——直接清理历史壳层、废弃布局字段与旧视觉兼容别名，不保留无用兼容层  
> 适用范围：Tauri 2 + Rust (`crates/core`, `crates/api`, `crates/app`, `crates/skills`, `crates/tools`, `src-tauri`) + React 19 桌面应用（macOS 13+ / Windows 11）  
> 取代对象：[2026-11-21-music-manage-ui-redesign-design.md](2026-11-21-music-manage-ui-redesign-design.md)、[2026-11-22-feature-pruning-and-fixed-dock-design.md](2026-11-22-feature-pruning-and-fixed-dock-design.md)

---

## 1. 意图与背景（Why）

前版 UI（Native Sea 三栏工作台）在实际使用中暴露出五个根本性问题：

1. **UI 工艺细节粗糙**：大量默认 shadcn/Base UI 控件直出堆叠、原生态 `<input type="range">` 滑块、生硬边框与杂乱信息层级，整体缺少精品桌面软件的精致度。
2. **布局心智偏离音乐文件管理**：左侧常驻列表栏 + 52px 宽大行高 + 左侧底部夹缝播放器更像消费级 Web 应用，既浪费横向列宽，也不符合 **foobar2000 扁平高密度文件列表** 的高效管理习惯。
3. **视觉与交互不够现代化**：缺少克制统一的现代桌面设计语言，面板间割裂感强。
4. **AI 对话体验落后于现代桌面客户端**：被挤在右侧与「属性」抢 Tab 的窄栏中，消息排版简陋、输入框不支持模型切换与清晰上下文胶囊，与 Claude.app / Cursor / ChatGPT 存在明显代差。
5. **供应商 / Skills / MCP 配置极难用**：设置弹窗内再套多层新增/编辑子弹窗；供应商无法一屏直配开关与拉取勾选可用模型；Skills 无法启停、无法预览 `SKILL.md` 指令；MCP 缺少直观工具检视与 JSON 一键导入。

本次重设计确立清晰的产品心智：**对标 Cursor / Zed 的「AI-Native 音乐文件管理 IDE」**——
- **一个工作列表（Worklist） = 一个打开的代码项目目录**；
- **以纯扁平、27px 高密度的 foobar2000 文件列表为绝对主角，现代 AI Agent 侧栏同屏为辅**（不割裂成“音乐模式 / AI 模式”）；
- **摒弃一切听歌软件视角**（不做专辑分组头、专辑墙、歌手页、沉浸式大封面播放页），将试听控制极度精简并融合进底部 32px 单行 Footer；
- 采用统一、克制、永不过时的现代双主题体系 **Monochrome Pro（Light / Dark 跟随系统）**，并以 **0 历史负担的可破坏性模式** 同步清理前后端冗余契约。

---

## 2. 目标、非目标与反目标

### 2.1 目标（Goals）
- 建立统一现代桌面设计语言 **Monochrome Pro**（完整支持 `System` / `Light` / `Dark`，默认跟随系统），零彩度干扰，将色彩严格保留给语义状态（健康绿 / 警告黄 / 错误红 / CUE 紫 / 试听状态）。
- 重构全局壳层为 **「顶栏（项目下拉 + `⌘K` 全局命令 + 面板开关）+ 顶部项目多标签页 + 中央极宽 27px 高密扁平文件表 + 底部可折展横排属性面板 + 右侧专职现代 AI Agent 侧栏 + 底部 32px 单行融合 Footer」**，取消常驻左侧栏与独立播放器栏。
- 打造现代 **Claude.app / Cursor 级 AI Agent 侧栏**：独立占满右侧不与属性抢 Tab，支持项目隔离上下文与 `@已选文件` 芯片、会话历史与新建、可折叠执行步骤树、内联逐文件 Diff 写入卡片（含一键撤销）、悬浮输入框内联模型切换器、`/` 技能补全浮层与 MCP 实时状态灯，以及一键展宽模式。
- 彻底重构 **偏好设置与 AI 扩展中心（单层直配、零嵌套弹窗）**：
  - **模型供应商**：左列表（开关 + 延迟）+ 右详情（Key 钥匙串写入、Base URL、协议、测速、一键拉取模型、星标默认模型、勾选在 Chat 下拉中可见的模型；支持本地免密端点如 Ollama）。
  - **Skills 技能库**：搜索与内置/用户筛选、真实启停开关（同步影响 `/技能` 补全与 Agent 注入）、右侧 `SKILL.md` 正文实时预览、一键原生目录导入与诊断。
  - **MCP 服务器**：内联展开编辑、一键粘贴 JSON 导入（解析 `mcpServers` 配置）、实时连接状态与启停开关、OAuth/Token 鉴权、可展开工具清单（工具名 + 描述）。
- 以一致的 Monochrome Pro 工艺统一全部 5 个专业工具弹窗：**批量编辑 Diff 工作台**、**按模板整理文件**、**疑似重复曲目清理**、**转码与 CUE 分轨导出**、**`⌘K` 全局命令面板**。
- **0 历史负担清理**：移除旧 `WorklistsRail`、旧 `RightDock` 双 Tab 壳层、旧 `GlobalPlayer` 独立底栏、旧 `Native Sea` 视觉令牌与兼容别名、旧 `LayoutSettings` 废弃字段、以及未再使用的旧页面/路由代码。

### 2.2 非目标（Non-Goals）
- 不提供专辑分组视图、专辑墙页面、艺术家页面、目录自动监控（`roots` UI）、播放队列持久化、编辑历史浏览器弹窗或独立任务中心弹窗。
- 不做模拟两套独立 OS 皮肤（不强行在 WebView 里伪造 macOS AppKit 立体按钮和 Windows Fluent 底边输入框两套分叉样式），统一使用 Monochrome Pro（仅窗口标题栏安全区、快捷键文案 `⌘` vs `Ctrl` 与文件对话框保持 OS 习惯）。
- 不提供任何删除硬盘原音频文件的入口或 Agent 工具。
- 不允许 AI Agent 跨工作列表读取或修改其他项目的曲目。

### 2.3 反目标（Anti-Goals：即便技术跑通也视为失败）
- 出现任何“听歌模式 / AI 模式”的页面割裂，或让 AI 侧栏再次和「文件属性」共用 Tab 互相挤占。
- 在曲目主表中引入专辑分组头、超过 30px 的臃肿行高或重复冗余的大封面列。
- 保留独立占高的底部播放器栏（试听必须融合在单行 32px Footer 内）。
- 设置中心里再出现“设置弹窗里弹新增供应商弹窗 / 弹安装技能弹窗”的嵌套弹窗。
- 界面中存在“假开关”——Skills 开关必须真实启停生效，模型勾选必须真实控制 AI 输入框模型列表，Footer 停止钮必须真实停止并归零播放状态。
- 破坏既有核心底线：反果冻回弹（`overscroll-none` + macOS `WKWebView` 弹性禁用）、`WriteGate` 串行写保护、离线 3 天 JSONL 日志与诊断 ZIP 导出、WCAG 2.1 AA 对比度、键盘可达性、`en` / `zh-CN` 完整双语零死键。

---

## 3. 工程与平台约束

- **技术基线**：Tauri 2.12、Rust 1.97.1、SQLite + SeaORM 2.0.4（`schema-sync`）、`tauri-specta` 生成 TS 绑定；前端 React 19 + Vite 8 + Tailwind 4 + Base UI / shadcn + TanStack Router / Query / Table / Virtual / Form / Store + Paraglide JS 3.2（`messages/parts/*.{en,zh-CN}.json`）；检查链 `npm run check` (`tsc --noEmit` + `oxlint` + `oxfmt --check`)、`npm test`、`cargo test --workspace`、`cargo clippy --workspace --all-targets -- -D warnings`。
- **平台与窗口**：macOS 13+（`titleBarStyle: "Overlay"` + `hiddenTitle: true`，顶栏左侧预留红黄绿交通灯安全区；其余空白处 `data-tauri-drag-region`）与 Windows 11（系统原生窗口标题栏）；默认窗口 `1280×800`，最小 `900×600`。
- **破坏性升级策略**：允许破坏性更新 `settings.layout`、`settings.library`、`providers` 实体列与 IPC 契约。对存量本地 SQLite 文件，SeaORM `schema-sync` 新增列采用带默认值的非破坏加列（`enabled = true`, `is_default = false`, `visible_models = '[]'`），旧 `settings.layout` JSON 解析失败时直接静默回退到新默认值，确保开发者和用户现有 DB 仍能正常启动而无需维护历史适配逻辑。
- **数据与安全边界**：前端仅经 `Api` / `Events` 契约访问 Rust；大列表查询/排序/筛选由 SQLite 完成，前端 Virtual 仅渲染可视行；API Key / MCP Secret 仅存系统钥匙串，前端只见「已配置 + 末四位」；全部音频标签/封面/CUE/文件移动经 `WriteGate` 串行与原子临时副本回读校验；`media://` 与编辑/转码路径准入规则不变。

---

## 4. 实施路径（Approaches）

| 方案 | 内容与权衡 | 结论 |
|---|---|---|
| **方案 A：全栈协同重构（可破坏性改动 · 0 历史负担）** | 前端一次性落地 Monochrome Pro 主题与全部 7 模块；Rust/IPC 同步清理旧 `LayoutSettings` 废弃字段，补齐 Skills 正文读取与启停、Provider 启用/默认/可见模型持久化、Conversation 切换模型、以及本地回环端点免密支持。零假开关、零前端 `options` hack、零历史兼容包袱。 | **已选定** |
| **方案 B：纯前端零改 Rust 重构** | 不修改 Rust/IPC，底部属性状态仅存 `localStorage`，供应商启用与可见模型借 `Provider.options` 字符串变通，Skills 无法真实启停或预览 `SKILL.md`。交付略快但违背“彻底修好供应商/Skills 管理”的核心诉求。 | 放弃 |

---

## 5. Monochrome Pro 设计系统规格

### 5.1 主题机制
- 支持 `System`（默认，跟随 OS `prefers-color-scheme`）/ `Light` / `Dark` 三态；通过 `:root[data-theme="light" | "dark"]` 与 `light-dark()` + `prefers-color-scheme` 渐进增强解析。
- 组件禁止任何硬编码 Hex 或旧兼容别名（删除 `--review`、`--review-soft`、`--success`、`--glass-sidebar`、`--glass-player`）；统一全部使用本节定义的语义令牌。

### 5.2 语义色彩令牌（WCAG 2.1 AA 达标）

| 语义令牌 | Light | Dark | 用途 |
|---|---|---|---|
| `--bg` | `#FFFFFF` | `#0C0C0C` | 主曲目表、AI 对话画布、输入控件底色 |
| `--bg-chrome` | `#F7F7F7` | `#070707` | 顶栏、项目标签条、融合 Footer、设置左侧导航 |
| `--bg-panel` | `#FAFAFA` | `#121212` | 底部属性面板、AI 侧栏底壳、弹窗分组卡片、表头 |
| `--bg-elev` | `#FFFFFF` | `#1A1A1A` | 按钮表面、分段激活态、悬浮浮层与菜单 |
| `--bg-subtle` | `#EFEFEF` | `#181818` | 分段轨道、次级标签底、键盘快捷键胶囊 |
| `--bg-hover` | `rgba(0, 0, 0, 0.04)` | `rgba(255, 255, 255, 0.05)` | 列表行与图标按钮悬停态 |
| `--bg-row-alt` | `#FAFAFA` | `rgba(255, 255, 255, 0.015)` | 27px 高密表微弱斑马纹 |
| `--bg-sel` | `rgba(0, 0, 0, 0.075)` | `rgba(255, 255, 255, 0.10)` | 表格选中行背景（配左缘 2px `--accent` 指示条） |
| `--bg-play` | `rgba(0, 0, 0, 0.04)` | `rgba(255, 255, 255, 0.05)` | 当前试听行背景 |
| `--border` | `rgba(0, 0, 0, 0.085)` | `rgba(255, 255, 255, 0.085)` | 1px 细腻结构分隔线 |
| `--border-strong` | `rgba(0, 0, 0, 0.16)` | `rgba(255, 255, 255, 0.16)` | 按钮/输入框边界、焦点与浮层轮廓 |
| `--fg` | `#111111` | `#F5F5F5` | 主文本、标题、激活项 |
| `--fg-2` | `#525252` | `#A1A1A1` | 次级列文本、标签、表单说明 |
| `--fg-3` | `#737373` | `#8A8A8A` | 占位符、表头、辅助时间戳（Light `#737373` 白底对比度 ≥ 4.7:1，Dark `#8A8A8A` 黑底 ≥ 5.5:1，均达 AA） |
| `--accent` | `#111111` | `#F5F5F5` | Monochrome Pro 主强调色（主按钮、激活标签顶线、选中指示条、试听进度条） |
| `--accent-soft` | `rgba(0, 0, 0, 0.07)` | `rgba(255, 255, 255, 0.11)` | 柔和强调底色（上下文胶囊、选中卡片） |
| `--accent-fg` | `#FFFFFF` | `#0A0A0A` | `--accent` 实底前景色 |
| `--ok` / `--ok-bg` | `#15803D` / `rgba(21,128,61,0.10)` | `#4ADE80` / `rgba(74,222,128,0.12)` | 健康正常、已连接、写入成功 Diff 新值 |
| `--warn` / `--warn-bg` | `#A16207` / `rgba(161,98,7,0.11)` | `#FBBF24` / `rgba(251,191,36,0.13)` | 缺封面 / 缺标签 / OAuth 待授权 / CUE 跳过 |
| `--err` / `--err-bg` | `#DC2626` / `rgba(220,38,38,0.10)` | `#F87171` / `rgba(248,113,113,0.14)` | 缺失文件 / 不可播 / 冲突 / 危险操作 / 显式清空 |
| `--cue` / `--cue-bg` | `#6D28D9` / `rgba(109,40,217,0.10)` | `#C084FC` / `rgba(192,132,252,0.14)` | CUE 虚拟分轨标识 |
| `--focus` | `#111111` | `#F5F5F5` | 键盘焦点 2px 外环（Windows Forced Colors 回退系统高亮） |

### 5.3 排版、圆角与密度
- **字体**：
  - `--font-ui`: `-apple-system, BlinkMacSystemFont, "SF Pro Text", "Inter", "Segoe UI Variable Text", "PingFang SC", "Microsoft YaHei UI", system-ui, sans-serif`
  - `--font-mono`: `"SF Mono", ui-monospace, SFMono-Regular, Menlo, Consolas, monospace`（所有数字、轨号、年份、码率、采样率、时长、Token 计数强制 `font-variant-numeric: tabular-nums`）
- **字号与密度**：
  - 主文件表行高固定 **`27px`**，字号 `11.5px`（次级技术参数 `10.5px` 等宽）；表头高 `25px`。
  - 工具栏按钮高 `26px`（最小点击热区通过外延/布局保证易用，关键图标按钮在移动端/触控无关的桌面高密表内保持 `24–28px` 精准桌面 IDE 密度；表单/弹窗核心控件 `28–32px`）。
  - AI 对话正文 `12.5px / 1.6`，清晰 Markdown 排版（标题、列表、代码块、内联代码与表格）。
- **圆角**：控件与按钮 `5px` (`--r-sm`)，卡片与分段轨道 `7px` (`--r-md`)，弹窗与 AI 悬浮输入框 `11px` (`--r-lg`)。
- **滚动与动效**：所有内部滚动容器强制 `overscroll-none`，严禁果冻回弹；过渡 `120–160ms ease-out`，遵循 `prefers-reduced-motion: reduce`。

---

## 6. 全局壳层与空间布局契约（方案 2 + 单行融合 Footer）

### 6.1 空间骨架

```text
┌─────────────────────────────────────────────────────────────────────────────────────────────────┐
│ [● ● ●] [📁 2026-新购无损整理 ▾]       [ 🔍 搜索文件、项目或命令… ⌘K ]        [⚙ 设置/扩展] [⬓] [◨] │  ← 38px 统一顶栏
├──────────────────────────────────────────────────────────────┬──────────────────────────────────┤
│ [📁 2026-新购无损整理 48] [📁 日系爵士 128] [📁 CUE 24] [+]     │  ✦ 统一艺术家别名与年份 ▾  [⏱][+][⤢] │  ← 31px 标签/AI头
├──────────────────────────────────────────────────────────────┤──────────────────────────────────┤
│ [🔍 过滤 ⌘F] [全部 48|待复核 4|最近] [筛选][列]  [批量][整理][去重][转码][+添加] │                                  │
├──────────────────────────────────────────────────────────────┤                                  │
│ ☐ │ # │ 标题         │ 艺术家      │ 专辑    │轨号│年 │编码/参数        │状态│时长│文件名  │      专职 AI Agent 侧栏          │
│ ──┼───┼──────────────┼─────────────┼─────────┼────┼───┼────────────────┼────┼────┼─────── │  （不与属性抢 Tab，可一键展宽）   │
│ ☐ │01 │ Workinonit   │ J Dilla     │ Donuts  │01/31│06│FLAC 24/96·2840k│正常│2:57│01-W…  │  · 项目隔离对话流                │
│ ☐ │ ▶ │ Waves        │ J Dilla     │ Donuts  │02/31│06│FLAC 24/96·2712k│正常│1:38│02-W…  │  · 可折叠执行步骤树              │
│ ☑ │03 │ Lightworks   │ Jay Dee     │ Donuts  │03/31│06│FLAC 24/96·2690k│缺封│1:55│03-L…  │  · 内联 Diff 写入卡 + 一键撤销   │
│ ... (27px 纯扁平虚拟列表，零专辑分组，支持纵向拖拽排序)       │                                  │
├──────────────────────────────────────────────────────────────┤  ┌────────────────────────────┐  │
│ 文件属性 · 02_solari.m4a   [常用标签|全部原始键|歌词|参数]   [×] │  │ [📁 项目] [@已选 3 首 ×]     │  │
│ [封面] │ 标题/艺术家/专辑 │ 年份·轨号·碟号/流派/路径 │ 参数·保存⌘S │  │ 输入指令，键入 / 调用技能…   │  │
│        (可垂直拖拽改高，⌘B 一键折叠让出主表全高)              │  │ [Claude 4 ▾] [/技能] [●MCP]↑│  │
├──────────────────────────────────────────────────────────────┴──┴───────────────────────────────┤
│ ⏮ ⏸ ⏹ ⏭ [图]Waves—J Dilla 0:54 ━━●━━ 1:38 🔊 │ FLAC 24/96·2712k·Stereo  48文件·3h18m│已选3│●AI·2MCP│  ← 32px 单行融合 Footer
└─────────────────────────────────────────────────────────────────────────────────────────────────┘
```

### 6.2 尺寸约束、响应式与拖拽
- **垂直三段**：`38px` 顶部统一栏 + `minmax(0, 1fr)` 主工作区 + `32px` 单行融合 Footer。
- **主工作区水平两栏**：
  - 左区（`minmax(480px, 1fr)`）：项目多标签条（`31px`）+ 单行工具栏（`35px`）+ 27px 扁平文件表（`minmax(160px, 1fr)`）+ 底部横排属性面板（默认展开、`192px` 高，拖拽范围 `148–380px`，`⌘B` / `Ctrl+B` 折叠）。
  - 右区（专职 AI Agent 侧栏）：默认展开、`380px` 宽，拖拽范围 `320–680px`（受主区最小 `480px` 约束），支持一键 **`⤢ 展宽`** 在 `380px` 与 `min(580px, 48vw)` 之间瞬态切换，`⌘J` / `Ctrl+J` 折叠。
- **窄窗口降级（`< 1000px`，最低 `900×600`）**：右侧 AI 侧栏切换为右侧浮层抽屉（Overlay），不挤压主曲目表；按 `Esc` 关闭浮层并归还焦点。
- **窗口拖拽区**：macOS 下顶栏左侧预留 `72px` 红黄绿交通灯安全区；顶栏空白、标签条右侧空白与 AI 头空白标记 `data-tauri-drag-region`。

---

## 7. 全栈破坏性契约与后端扩展规格

### 7.1 实体与存储升级（`crates/core` & `crates/app`）
1. **`providers` 表新增 3 列**（`crates/core/src/entity/provider.rs`）：
   - `enabled: bool`（SQLite 默认 `true`）：控制该供应商是否启用；禁用后不出现在 AI 输入框模型下拉中，也不能用于创建新会话。
   - `is_default: bool`（SQLite 默认 `false`）：全局默认供应商标记；将某供应商设为默认时，同一事务清除其他行的 `is_default`。
   - `visible_models: Json`（序列化为 `Vec<String>`，默认 `[]`）：用户在供应商面板中勾选显示在 AI 输入框模型下拉框中的模型 ID 列表；为空时回退展示 `[default_model]`。
2. **Skills 禁用清单持久化**（`crates/app/src/settings.rs` 新增内部存储键 `settings.disabled_skills`，或作为 `Settings` 外的独立设置行）：
   - 持久化用户禁用的技能名集合 `BTreeSet<String>`。
   - `skills_list()` 为每个 `SkillInfo` 返回 `enabled: bool`。
   - `slash_commands_list()` 与 `agent_run` 构建系统提示/工具集时**严格过滤掉已禁用的技能**，确保界面开关 100% 真实生效。
3. **`LayoutSettings` 破坏性精简**（`crates/api/src/types.rs` & `crates/app/src/settings.rs`）：
   - 删除废弃字段：`leftRailCollapsed`, `railWidth`, `dockCollapsed`, `dockWidth`, `dockTabs`, `closedTabs`, `selectedDockTab`, `selectedDockTabByPage`, `lastPage`；删除不再使用的 `DockTabId`、`PageId` 类型（或收敛 `AgentContext` 直接携带 `worklistId / worklistName / selectedTracks`）。
   - 新结构体：
     ```rust
     pub struct LayoutSettings {
         pub ai_open: bool,           // default: true
         pub ai_width: u32,           // default: 380, range 320..=680
         pub properties_open: bool,   // default: true
         pub properties_height: u32,  // default: 192, range 148..=380
     }
     ```
4. **`LibrarySettings` 默认列更新**（匹配 27px 高密扁平文件表）：
   - 默认可见列：`["title", "artist", "album", "trackNo", "year", "format", "health", "duration", "path"]`（共 9 列，封面缩略图 `"cover"` 改为可选扩展列，默认关闭以维持 27px 紧凑密度；序号 `#` 与复选框为固定内建列）。
5. **本地回环端点免 API Key 支持**（`crates/app/src/providers/` & `crates/app/src/conversations/provider_pick.rs` & `crates/app/src/agent_run/`）：
   - 当供应商 `base_url` 主机为回环地址（`127.0.0.1` / `localhost` / `::1`，如 Ollama / LM Studio）时，`provider_test_connection`、`provider_models`、`conversation_create`、`conversation_set_model` 和 `message_send` 允许无 API Key 运行（未设 Key 时不发送 `Authorization` 头）。
   - 远端非回环端点依然严格要求钥匙串存在有效 API Key。

### 7.2 IPC 新增与破坏性变更清单（`crates/api`, `crates/app`, `src-tauri`, `src/lib/api/`）
- **Providers 扩展**：
  - `Provider` 与 `ProviderInput` 增加 `enabled: bool`, `isDefault: bool`, `visibleModels: Vec<String>`（`Provider` 另增 `requiresKey: bool` 供前端准确标识本地免密状态）。
  - `provider_pick` 优先选用 `enabled && is_default` 的供应商，其次选最近活跃且启用的供应商，最后回退到唯一启用的供应商。
  - `[工程裁决]` **已禁用供应商与现有会话边界**：当某供应商被设为 `enabled = false` 时，绑定该供应商的既有会话仍可浏览历史消息，但调用 `message_send` 会被后端拒绝（返回 `conflict` 附 `reason: "provider-disabled"`），前端在 Composer 上方展示轻量提示并引导通过内联模型下拉一键切换到已启用的供应商/模型后继续对话。
- **Conversations 模型切换**：
  - `conversation_create(worklistId, providerId, model: Option<String>)`：支持直接指定模型创建会话（不再强制只能用 `provider.default_model`）。
  - 新增 `conversation_set_model(id: ConversationId, providerId: ProviderId, model: String) -> Result<Conversation, AppError>`：
    - `[工程裁决]` 允许在会话空闲（非运行中）时跨供应商/跨协议（`Anthropic` ↔ `OpenAI Responses` ↔ `OpenAI Chat`）切换至任意已启用供应商（远端端点须已配置 Key，本地回环免密）和任意非空 `model` 字符串（后端以协议无关的 `rig_core::message::Message` 持久化与回放历史轮次）；运行中切换返回 `busy`。
- **AI 写入卡逐文件 Diff 查询 `[工程裁决]`**：
  - 新增只读单批次查询 `edit_batch_diff(batchId: BatchId) -> Result<EditBatchDiff, AppError>`（返回 `{ batchId, tracks: Vec<{ trackId, fileName, title, diffs: Vec<FieldDiff>, coverChanged }> }`，直接读取 SQLite `edit_items` 存量记录，**不恢复已删的编辑历史列表 UI 或 `batches_list`**）。
  - 这样 `update_tags` / `set_cover` 写入卡可在不增加 LLM 工具上下文 Token 负担的前提下，按需加载真实逐文件 `旧值 → 新值` 对比、支持点击定位曲目并执行 `undo_batch`；而未生成 `edit_batch` 的写入工具（`import_paths`、`remove_from_worklist`、`transcode`）渲染为结构化结果摘要卡（展示成功/跳过/失败数、输出路径与错误明细，不显示无效的撤销按钮）。
- **在系统文件管理器中显示音频文件 `[工程裁决]`**：
  - 新增 `track_reveal(id: TrackId) -> Result<(), AppError>`（复用 `Host::reveal_in_file_manager`），经 `tracks` 路径准入与磁盘存在性校验后在 Finder / 资源管理器中高亮文件（消除旧版前端 `(api as { trackReveal?: ... })` 占位错误）；对 CUE 虚拟分轨优先定位其 `.cue` 文件，若不存在则回退到底层音频文件。
- **Skills 正文读取与启停**：
  - `SkillInfo` 新增 `enabled: bool`。
  - 新增 `skill_get_content(name: String) -> Result<SkillContent, AppError>`（返回 `{ name, source, body, rawMarkdown, resources, dirPath }`，从 `SkillSet` 直接读取内置或用户技能的完整 `SKILL.md` 文本）。
  - 新增 `skill_set_enabled(name: String, enabled: bool) -> Result<SkillInfo, AppError>`（更新禁用集并通知缓存刷新）。
  - 新增 `skill_reveal_dir(name: String) -> Result<(), AppError>`（仅对用户技能在 Finder / 资源管理器中打开目录）。
- **MCP 实时状态与 `busy` 写锁编排 `[工程裁决]`**：
  - 保留后端 `mcp_server_save` 在服务器处于 `Connected / Connecting / Authorizing` 状态时返回 `busy` 的安全锁（不破坏既有 MCP 生命周期对抗测试）；前端在开关关闭、内联保存编辑或 JSON 导入覆盖已连接服务器时自动串行编排 `mcp_disconnect → mcp_server_save`，开关开启时编排 `mcp_server_save(enabled: true) → mcp_connect`。
- **死代码与废弃契约彻底清理（0 历史负担） `[工程裁决]`**：
  - 同步在 `2026-11-15-ipc-contract.md`、`crates/api`、`crates/app`、`src-tauri`、`src/lib/api/*` 端到端移除 10 个前端已彻底不再使用的历史 IPC 命令及其专属 DTO：
    - 移除命令：`albums_list`, `album_get`, `artists_list`, `artist_get`, `roots_list`, `roots_add`, `roots_remove`, `library_rescan`, `library_import_paths`, `library_remove_tracks`；
    - 移除废弃 DTO：`AlbumId`, `AlbumQuery`, `AlbumSummary`, `AlbumDetail`, `ArtistId`, `ArtistQuery`, `ArtistSummary`, `ArtistDetail`, `RootId`, `LibraryRoot`, `RemoveResult`, `InspectorContext`, `PageId`, `DockTabId`；
    - **保留** `library_overview`（供 `FilterMenu` 获取容器格式列表）与 `crates/core` / `crates/tools` 中 AI Agent 在工作列表内使用的全部工具（`search_tracks`, `library_overview`, `list_artist_variants`, `list_values`, `list_albums`, `album_tracks`, `get_tracks`, `update_tags`, `set_cover`, `import_paths`, `remove_from_worklist`, `transcode`, `undo_edit`），确保 AI 能力零退化。
  - `AgentContext` 同步收敛为 `{ worklistId: WorklistId | null, worklistName: string | null, selectedTracks: SelectedTracks | null }`（彻底移除 `page` 与 `selection: InspectorContext`）。
  - 前端删除废弃组件与旧主题资产：`WorklistsRail`、`PanelTabs`、`DockEmptyState`、`WorkspaceGrid` 旧三栏壳层、`GlobalPlayer` 独立底栏、`ProviderFormDialog`、`InstallSkillDialog`、`McpFormDialog`、`Native Sea` 旧 CSS 变量与兼容别名。

---

## 8. 全部 7 大模块详细界面与交互规格

### 8.1 模块 1：主工作台（顶栏 + 项目标签 + 27px 高密表 + 底部横排属性 + 32px 单行 Footer）

#### 1. 顶部统一栏（`38px`）
- 左：macOS 红黄绿安全区（Windows 为系统标题栏）+ **项目切换管理按钮**（`📁 当前项目名 ▾`，点击弹出项目菜单：列出全部项目与曲目数、新建项目 `⌘N`、原地重命名、复制项目、清空当前列表[不删磁盘文件]、删除当前列表[仅剩最后一个时禁用]）。
- 中：居中 **`⌘K` 全局命令框**（点击或按 `⌘K` 打开命令面板）。
- 右：**`设置 / 扩展`** 按钮（`⌘,`）、**底部属性面板开关**（`⌘B`）、**右侧 AI 侧栏开关**（`⌘J`）。

#### 2. 顶部项目标签条（`31px`，foobar2000 Playlist Tabs）
- 横向列出所有工作列表标签：显示项目图标、列表名、等宽曲目数与待复核小黄点；激活标签顶部带 `2px` `--accent` 指示线并与主表无缝连通。
- 交互：单击切换项目（自动清空选区并切换右侧 AI 会话上下文）；双击标签原地重命名；支持拖拽重排标签顺序（持久化调用 `worklist_reorder`）；右键标签弹出项目管理菜单；**外部音频文件/文件夹/CUE 拖至任意标签上方即高亮提示「添加到该列表」，松手立即导入**；末尾 `+` 按钮点击原地创建新项目标签。

#### 3. 单行文件管理工具条（`35px`）
- 左：圆角过滤框（`⌘F` 聚焦，300ms 防抖搜标题/艺术家/专辑/流派/路径，一键清空）+ 分段筛选 `全部 (N) | 待复核 (N) | 最近` + `筛选` 弹出面板（带激活计数）+ `列` 配置面板（自由勾选可见列、恢复默认列宽）。
- 右：紧凑工具钮 `批量编辑`、`整理`、`去重`、`转码` + 实底主按钮 **`+ 添加文件 ▾`**（主点击直接调系统原生文件选择框，下拉支持「添加文件夹…[直开原生目录选择器]」与「添加 .cue 分轨文件…」）。
- 存在高级筛选条件时，工具条下方展开一行可逐项移除的紧凑筛选胶囊条。

#### 4. 27px 高密度扁平文件表（TanStack Table + Virtual）
- **纯扁平文件列表，严禁专辑分组头**。固定行高 `27px`，表头高 `25px`（支持点击列头排序、列边拖拽调宽、右键表头恢复默认宽度）。
- 默认可见列：`[复选框]`、`[# / 试听指示]`、`标题`、`艺术家`、`专辑`、`轨号`、`年份`、`编码 / 参数`（单行等宽紧凑格式如 `FLAC 24/96 · 2840k` / `CUE·FLAC 16/44.1`）、`状态`（语义微胶囊：`正常` / `缺封面` / `缺标签` / `CUE` / `不可播` / `缺失`）、`时长`（右对齐等宽）、`文件名`（等宽路径末段，Tooltip 展示完整路径）。
- **交互契约**：
  - 单击选中行（同步联动底部属性面板）；`⌘/Ctrl+点击` 增减选；`Shift+点击` 连续选；`⌘A` 全选（超虚拟缓冲窗口时出现「选中全部 N 个匹配文件」横条）。
  - **双击任意行直接试听**（延续无表内行内直编契约）。
  - 在默认手动排序且无过滤时，保留**列表内纯纵向指针拖拽排序**（X 轴锁定 0、不越出表容器）及 `Alt + ↑/↓` 键盘重排。
  - **多选（≥ 2 项）时**在表格底部浮现轻量操作胶囊：`已选 N 项 · 批量编辑… · 交给 AI · 整理 · 转码 · 移出 · 清除`。
  - **完整右键上下文菜单**：单选/多选自适应（批量编辑 / 交给 AI / 试听 / 按模板整理 / 转码 / 复制到项目列表 ▸ / 移动到项目列表 ▸ / 在访达或资源管理器中显示 / 复制路径 / 移出当前列表）。
  - 空列表展示极简拖拽引导区（明确标示「原地引用，绝不复制或删除磁盘原文件」）；非空拖入外部文件时泛起虚线描边提示。

#### 5. 底部可折展横排「文件属性面板」（默认高 `192px`）
- 顶部 `30px` 标题条：左显当前文件名（或多选数）+ 单选 4 段切页 `常用标签 | 全部原始键 | 内嵌歌词 | 技术参数`；右显关闭折叠钮（`⌘B`）；顶缘内置隐形拖拽条支持垂直调高（`148–380px`）。
- **单选态**：
  - **`常用标签`**（横向 4 列免滚动直编）：列 1 封面缩略图（`68×68px`，支持拖入图片替换 / 替换 / 移除 / 看大图 + 分辨率体积）与曲目摘要；列 2 标题 / 艺术家 / 专辑；列 3 年份·音轨·碟号三联格 / 流派 / 只读文件路径；列 4 编码·体积·健康诊断卡 + `重置` / `保存 ⌘S`（有未保存改动时亮标并受退出保护）。
  - **`全部原始键`**：双列紧凑 TagLib 原始键值对表，支持新增/修改/删除多值键与格式只读说明。
  - **`内嵌歌词`**：左侧等宽歌词编辑器（试听当前曲目时高亮匹配时间轴行），右侧 `导入 .lrc` / `清空` / `保存 ⌘S`。
  - **`技术参数`**：3 张并排卡片展示音频流参数（编码/容器/位深/采样率/码率/声道）、文件完整性（精确时长/体积/可写性/CUE 关联）与磁盘路径操作（复制路径 / 在系统文件管理器显示）。
- **多选态（≥ 2 项）**：自动切为 4 列多选摘要：列 1 选中数 + 格式分布 + 基于 `cover_hash` 的封面一致性 + 主按钮 **`打开批量编辑工作台…`**；列 2–3 常用字段快捷三态输入框（保持原值 / 覆写）；列 4 快捷进入整理、转码与一键应用。

#### 6. 底部 32px 单行融合式 Footer（试听 + 技术状态 + 统计 + AI 状态）
- 彻底取消独立播放器栏，整条底栏严格高 `32px`、分为左右两段：
  - **左段（紧凑试听 + foobar2000 实时参数）**：
    - 4 枚微播控钮：`上一首`、`播放/暂停`、`停止`（`playerStore.stop()` 真正停止播放并切回空闲态）、`下一首`；
    - 试听中：微型 `18×18px` 封面 + 曲名/艺术家定位钮（点击在主表选中并滚动定位）+ 紧凑进度条（`0:54 ━━●━━ 1:38`，可拖拽跳转）+ 音量图标（点击弹出紧凑音量滑块浮层与静音）+ 细竖线 + **等宽音频参数读数**（如 `FLAC 24/96 · 2,712k · Stereo`，转码试听时附「转码试听」标，播放报错时在此区展示可关闭错误提示）；
    - 空闲态：播控右侧低调提示「试听空闲 · 双击任意文件开始试听」。
  - **右段（项目统计 + AI/MCP 状态）**：
    - 当前项目文件数与总时长（`48 文件 · 3h 18m`）；有选中时高亮 `已选 N 项`；
    - 末尾状态点按钮（`● Claude Sonnet 4 · 2 MCP`，点击直达设置中心模型/MCP 页）。

---

### 8.2 模块 2：专职右侧 AI Agent 侧栏（Claude.app / Cursor 级体验）

严格按当前激活工作列表隔离会话列表与全部工具视野，独立占据右侧不与属性共享 Tab：

- **顶部会话栏（`31px`）**：左侧「当前会话标题 ▾」下拉切换（仅列出当前工作列表下的会话，支持重命名与删除）；右侧 `历史会话`、`+ 新会话`、`⤢ 展宽/还原`（在常规宽度与宽屏阅读态间切换）。
- **空会话 / 未配置态**：
  - 未配置可用供应商时给出直达「设置 → 模型供应商」主按钮。
  - 空会话居中展示当前项目隔离说明（「仅在当前列表 N 个文件内读写，绝不触碰其他列表或删除磁盘原文件」）+ 3 条针对当前列表的一键 starter 按钮（附对应 `/skill` 标签）。
- **现代对话消息流**：
  - **用户消息**：右对齐柔和圆角气泡，顶部展示本轮上下文徽章（项目名与从消息解析的 `/skill` 持久化可见；`[工程裁决]` `@已选 N 首` 仅在当次实时会话流内瞬态展示，不扩展 `crates/session` 消息落盘结构）。
  - **AI 助手消息**：左对齐纯净正文（完整 Markdown 渲染：标题、表格、列表、代码块与复制）；
    - **可折叠执行步骤树**：将连续推理摘要与只读查询工具聚合为一条可点击展开的步骤卡片（显示步骤数、总耗时、状态徽章，展开后逐行查看每个工具名、参数摘要、耗时与结果预览）；
    - **内联写入卡片**：对产生 `edit_batch` 的写入工具（`update_tags`, `set_cover`），通过 `edit_batch_diff(batchId)` 展示影响文件数、逐文件 `旧值 → 新值` 对比、曲目定位与一键 **`撤销本次修改`**（`undo_batch`）；对无批次的写入工具（`import_paths`, `remove_from_worklist`, `transcode`）展示结构化结果摘要卡（成功/跳过/失败数与输出明细）；
    - **底部微工具行**：悬停或常驻轻显示 `复制回复` 与等宽 Token 统计（`1,620 in · 340 out`）；流式生成与上下文压缩（`compaction`）以精炼状态行呈现；错误块支持折叠查看脱敏技术诊断与一键复制。
- **底部悬浮输入框（Composer）**：
  - 顶部上下文胶囊行：锁定展示 `📁 当前项目名` + 可点 `×` 移除的 `@已选 N 首` 芯片 + 已激活的 `/技能` 芯片。
  - 自适应高度多行输入框（`Enter` 发送、`Shift+Enter` 换行、完整 IME 组合输入保护）。
  - 底部控制行：
    - 左侧：**内联模型切换下拉**（按已启用供应商分组列出 `visibleModels`，支持直接切换当前空闲会话或新会话的模型）、**`/ 技能` 触发钮**（点击或输入 `/` 在输入框正上方弹出带搜索与键盘上下选中的已启用技能浮层）、**`● MCP (N)` 状态药丸**（点击直达 MCP 管理页）；
    - 右侧：发送钮（运行中切为停止钮）。

---

### 8.3 模块 3–5：偏好设置与 AI 扩展中心（`⌘,` · 单层直配、零嵌套弹窗）

宽 `min(1020px, 94vw)`、高 `min(640px, 88vh)`，左窄分类栏（`184px`，分「AI 与扩展」与「应用偏好」两组）+ 右侧单层主工作区：

1. **模型供应商（模块 3 · 单层主从直配）**：
   - 左列（`224px`）：列出所有已配置供应商 + 未启用的内置主流预设（OpenAI / Anthropic / DeepSeek / 通义千问 / Ollama / OpenRouter）+ 顶部 `+ 自定义`；每项显示名称、协议/测速延迟与**直接开关（`enabled`）**。
   - 右详情区：选中任意供应商即原地编辑名称、协议（`OpenAI Responses / OpenAI Chat / Anthropic`）、API Key（钥匙串加密写入，本地回环端点标示「免密」）、Base URL、顶部 **`测速连通`**（即时展示 `214 ms` 或清晰错误）与 **`保存`** / **`删除`**；
   - 下方 **模型列表区**：一键 **`拉取可用模型`**（也支持手动输入添加自定义模型 ID），以 2 列紧凑卡片展示模型，点击星标设为 `defaultModel`（同时自动将该供应商标为 `isDefault` 的快捷开关），右侧 Toggle 控制是否加入 `visibleModels` 出现在 AI 输入框下拉中。**全程零嵌套子弹窗**。
2. **Skills 技能库（模块 4 · 启停 + `SKILL.md` 实时预览）**：
   - 左列：搜索框 + `全部 / 内置 / 用户` 分段过滤 + **`+ 导入目录`**（Tauri 下直开系统原生目录选择框并直接安装，无中间路径弹窗）；每张技能卡片显示 `/技能名`、来源徽章、描述、诊断告警点与**真实启停开关（`skill_set_enabled`）**。
   - 右预览栏（`310px`）：实时调用 `skill_get_content` 展示选中技能的完整 **`SKILL.md` 正文**、资源文件列表与诊断详情；用户技能提供「在文件管理器打开目录」与「卸载（内联确认）」。
3. **MCP 服务器（模块 5 · 工具检视 + JSON 一键导入）**：
   - 顶栏提供 **`{ } 粘贴 JSON 导入`**（展开内联 JSON 粘贴区，解析标准 `{ "mcpServers": { ... } }` 格式批量创建/更新 Streamable HTTP 服务器及 Token/Headers 密钥）与 **`+ 添加服务器`**（在页面顶部原地展开编辑表单，零嵌套弹窗）。
   - 服务器卡片：展示名称、实时状态胶囊（已连接 + 工具数 / 连接中 / 需 OAuth / 报错 / 已禁用）、鉴权类型、URL、`连接 / 重连 / 发起 OAuth`、`编辑` 与 `启停开关`；连接后下方直接可展开 **2 列工具清单卡片**（等宽工具名 + 描述）。
4. **应用偏好（通用与外观 / 试听与缓存 / 关于与诊断日志）**：
   - `通用与外观`：外观（跟随系统 / 浅色 / 深色）、语言（English / 简体中文）、启动恢复布局、核心快捷键一览。
   - `试听与缓存`：非常规格式自动转码试听开关、临时缓存占用与容量上限设置、一键清理缓存。
   - `关于与诊断日志`：应用/TagLib/FFmpeg 版本与开源许可、打开应用数据目录、日志级别（Info / Debug）、打开日志目录与一键 **`导出诊断 ZIP`**。

---

### 8.4 模块 6–7：专业管理工具弹窗与全局命令面板

全部沿用 Monochrome Pro 令牌、统一顶栏/底栏高度、零嵌套弹窗与直接异步结果反馈（沿用 2026-11-22 精简后的直接结果语义，不恢复旧任务中心/队列/编辑历史弹窗）：

1. **批量编辑工作台（`BatchEditDialog` · `⌘E`）**：左 `340px` 三段切换（`常用三态`：保持原值 / 统一覆写 / 显式清空；`批量封面`：基于 `cover_hash` 精确展示一致/混合/无，支持拖图应用、从首曲复制、统一移除；`进阶规则`：自动递增编号、查找/正则替换与大小写清洗、从文件名解析标签）+ 右宽幅虚拟滚动逐文件 `Before → After` Diff 预览表（支持「仅看有变更的行」与只读/WMA/CUE 告警）。
2. **按模板整理文件（`OrganizeFilesDialog` · `⌘R`）**：左配目标根目录（直开原生目录选择器）、路径模板与变量胶囊、非法字符替换策略；右实时展示逐文件 `原路径 → 新路径` 与 `就绪 / 冲突 / CUE 跳过 / 越界` 状态汇总；执行后原地重绑数据库路径，引用零断链。
3. **疑似重复曲目清理（`DuplicatesDialog`）**：按折叠标题 + 艺术家 + ±3s 时长归组，并排呈现格式、位深/采样率、码率、体积、封面与路径；提供一键 **`保留最高品质，勾选其余移出`**，醒目明示「仅移出当前列表，绝不删除磁盘原文件」。
4. **转码与 CUE 分轨导出（`TranscodeDialog`）**：`[工程裁决]` 动态渲染后端 `presets_list()` 提供的全部 7 个内置预设卡片（FLAC / ALAC / MP3 320k CBR / MP3 VBR V0 / AAC 256k / Opus 160k / WAV，不破坏 `crates/media` 与 AI `transcode` 工具预设契约）+ 输出目录（原生选择器）+ 右侧导出摘要，支持 CUE 按轨导出与永不覆盖原文件保证。
5. **全局命令面板（`CommandPalette` · `⌘K`）**：居中磨砂 Spotlight 浮层，4 组模糊检索——当前列表动作（添加文件/批量编辑/模板整理/重复检测/转码）、切换项目列表、AI 与设置（切换供应商/Skills/MCP/折展面板/新会话）、当前列表曲目快搜定位。

---

## 9. 全局快捷键与状态契约

- **核心快捷键**（macOS `⌘` / Windows `Ctrl`）：`⌘K` 命令面板、`⌘F` 列表过滤、`⌘,` 设置与扩展中心、`⌘B` 折展底部属性面板、`⌘J` 折展/聚焦右侧 AI 侧栏、`⌘N` 新建项目列表、`⌘E` 批量编辑、`⌘R` 模板整理、`⌘S` 保存属性面板改动、`Space`（非输入焦点）试听播停、`Esc` 关闭浮层/弹窗并归还焦点。
- **状态完备性**：所有数据区域覆盖 `loading / empty / ready / error / offline` 态；所有写入操作完成后经 Toast（及 AI 写入卡片）提供单步 `撤销`（`undo_batch`）。

---

## 10. 留给实施者的裁量空间（Left to the Builder）

- Lucide 线性图标具体选型、列默认初始宽度像素微调及 `27px` 表格内复选框/状态胶囊的内边距微调（需保持 1px 网格对齐与清晰点击目标）。
- 底部属性面板与右侧 AI 侧栏的拖拽分割线隐形热区宽度与键盘微调步长（需保留 WAI-ARIA `role="separator"` 键盘可达性）。
- MCP JSON 导入解析器对主流变体字段（如 `url` / `serverUrl`、`headers` / `authorization`）的宽松兼容细节，以及不支持 `stdio` 本地命令行 MCP 时的清晰友好提示文案。
- 实施计划拆分的子阶段顺序与自动化 TDD 约束测试的组织方式（保持与现有 `tests/` 与 `src-tauri/tests/` 体系一致）。
