# UI 验收矩阵（UI 规格第 11 节）

> 日期：2026-11-15
> 状态：W2-H5d 交付（独立测试缺陷修正轮）
> 依据：`docs/superpowers/specs/2026-11-15-music-manage-ui-design.md` 第 11 节、第 8 节；IPC 契约第 3–5 节与第 8 节决策
> 范围：夹具后端上的前端验收；真实 Tauri 外壳、真实 Rust 后端、真实 WebView 与真实音频输出不在本文件的自动化覆盖内

## 1. 结论

UI 规格第 11 节的十条标准全部有可执行的证明测试。缺口的测试写在新目录 `tests/acceptance/`，一条标准一个文件；已有测试继续作为证据保留，并在下面的矩阵中按文件与测试名列出。

十条标准中：

- 1、3、5、7、10 由既有测试与新增验收测试共同覆盖。
- 2、4、6、8、9 的端到端组合是新增测试的重点：切换停靠 tab 不改变曲库选择与滚动位置、保存只提交变化字段、虚拟表格向后台按页取数、语言与格式化、键盘核心路径与减少动效。
- 本轮没有发现需要修改产品代码的缺陷；新增测试在变异检查中均能失败（见第 6 节）。
- 上一轮独立测试提出的缺陷已在本轮修正：健康列断言改为定位 Format/health 列并核对文字与图标；单文件失败测试改为坏文件在前，并断言其后的两个文件都导入；新增手动停靠 tab 选择的重启回归测试；Windows 路径分隔符下的源码扫描修正。以上都是测试或文档修正，产品代码未改动。

## 2. 如何运行

```bash
npx vitest run tests/acceptance
npx vitest run
npm run check
node scripts/merge-messages.mjs --check
node scripts/gen-api-types.mjs --check
npm run build
```

`tests/acceptance/support.tsx` 给 jsdom 一个稳定的 1280×720 视口，并复用 `tests/helpers/render-app.tsx` 挂载真实外壳（`AppShell` + 真实页面 + 夹具后端 + 查询客户端 + 路由）。这与生产入口的差别只有后端：生产是 Tauri 命令，验收是 `createFixtureApi`。

挂载层级并非十个文件一致：`criterion-01` 到 `criterion-05`、`criterion-07` 到 `criterion-09` 挂载完整 `AppShell`；`criterion-06` 挂载 `LibraryPage` + 路由，不含 `AppShell`；`criterion-10` 是不渲染组件的静态源码/样式扫描。引用这些证据时不要把它当成外壳级集成。

## 3. 验收矩阵

| # | 标准摘要 | 自动化证据 | 判定 |
|---|---|---|---|
| 1 | 首次打开看到搜索、导入、曲目列表、播放控制 | `tests/acceptance/criterion-01-first-open.test.tsx`；`tests/library/library-page.test.tsx`；`tests/app-shell.test.tsx` | 通过 |
| 2 | 停靠 tab 切换不改变曲库选择与滚动位置 | `tests/acceptance/criterion-02-dock-tabs-preserve-library.test.tsx`；`tests/library/track-table.test.tsx` | 通过 |
| 3 | 关闭/重开 tab，布局、tab 顺序、面板尺寸重启后恢复 | `tests/acceptance/criterion-03-restart-restores-layout.test.tsx`（2 个测试）；`tests/adversarial/w2h5d-restart-manual-tab.test.tsx`；`tests/adversarial/shell-keyboard-and-persistence.test.tsx`；`tests/layout-state.test.ts` | 通过 |
| 4 | 检查器显示字段/技术参数/封面/全部标签，保存只提交变化字段 | `tests/acceptance/criterion-04-inspector-changed-fields.test.tsx`；`tests/inspector/inspector-single.test.tsx`；`tests/inspector/inspector-multi.test.tsx` | 通过 |
| 5 | Agent 文本流、工具状态、错误、取消、撤销批次均有可见状态 | `tests/acceptance/criterion-05-agent-visible-states.test.tsx`；`tests/agent-panel/panel.test.tsx`；`tests/agent-panel/tool-card.test.tsx`；`tests/agent-panel/message-stream.test.tsx` | 通过 |
| 6 | 大表格虚拟滚动，搜索与排序不依赖客户端持有完整曲库 | `tests/acceptance/criterion-06-virtualized-server-driven.test.tsx`；`tests/adversarial/library/virtualization.test.tsx`；`tests/library/track-table.test.tsx` | 通过 |
| 7 | 关键空/失败状态可恢复，单文件失败不阻塞批量导入 | `tests/acceptance/criterion-07-failure-isolation.test.tsx`；`tests/adversarial/w2h5d-import-isolation.test.tsx`；`tests/library/import-scan.test.tsx`；`tests/library/library-page.test.tsx` | 通过 |
| 8 | 英文默认、`zh-CN` 可切换，时间/数字/时长按语言格式化 | `tests/acceptance/criterion-08-locale-formatting.test.tsx`；`tests/locale.test.tsx`；`tests/settings/settings-page.test.tsx` | 通过 |
| 9 | 键盘可完成核心路径，焦点可见，状态不只靠颜色，尊重减少动效 | `tests/acceptance/criterion-09-keyboard-reduced-motion.test.tsx`；`tests/adversarial/w2h5d-health-text.test.tsx`；`tests/a11y/semantics.test.tsx`；`tests/a11y/focus-and-motion.test.ts`；`tests/adversarial/library/table-keyboard.test.tsx` | 通过 |
| 10 | Index / Vermilion 语义令牌，light/dark，无通用渐变卡片 | `tests/acceptance/criterion-10-index-vermilion-tokens.test.ts`；`tests/tokens/contrast.test.ts`；`tests/theme.test.ts` | 通过（真实渲染另见第 7 节） |

### 3.1 标准 1：首次打开

证明测试：

- `tests/acceptance/criterion-01-first-open.test.tsx` :: `shows search, import, tracks and playback controls together`：在真实外壳中同时断言搜索框、`Import` 按钮、`grid` 数据行和 `Global player` 区域的 `Play` 按钮。
- `tests/library/library-page.test.tsx` :: `renders header facts and view counts from the fixture API`、`offers the import guide instead of an empty table when no root exists`、`focuses the search field with the platform shortcut`。
- `tests/app-shell.test.tsx` :: `keeps the dock across both rows and keeps the player in the left column`。
- `tests/player/global-player.test.tsx` :: `shows the real position and duration and keeps the controls working`。

测试不能证明：真实 Tauri 窗口的菜单栏、原生文件夹选择器、真实文件系统与真实音频设备；夹具曲目与音频都是合成的。

仍需人工检查：在打包应用中扫描一个真实目录，确认曲目行、导入入口和底部播放器同时可用，并能播放一首真实文件。

### 3.2 标准 2：停靠 tab 不改变曲库状态

证明测试：

- `tests/acceptance/criterion-02-dock-tabs-preserve-library.test.tsx` :: `keeps the selected track and the scroll offset across Agent, Inspector and Queue`：选择一行、把表格滚动到 128px，再依次切到 Inspector、Queue、Agent；断言选择 id、同一个滚动元素和 `scrollTop` 都不变。
- 同一文件 :: `selecting a row does not switch the dock away from the page default`。
- `tests/library/track-table.test.tsx` :: `selects on click without asking the shell to change dock tabs`：反向证明选择不会请求切换 tab。

测试不能证明：真实 WebView 的原生滚动回弹、惯性滚动和布局重排；jsdom 里的 `scrollTop` 是直接赋值的属性。

仍需人工检查：在打包应用中选中一行并滚动到中部，切换三个停靠 tab，确认选择高亮和滚动位置都保持。

### 3.3 标准 3：重启恢复布局

证明测试：

- `tests/acceptance/criterion-03-restart-restores-layout.test.tsx` :: `restores the collapsed rail, width, tab order and closed tab after a remount`：折叠侧栏、用键盘把停靠宽度设到 440、Alt+方向键调整 tab 顺序、选择并关闭 Inspector；卸载整个应用后在同一份 `localStorage` 设置上重新挂载，断言侧栏仍折叠、宽度仍为 440、顺序与关闭状态恢复；再从 `View → Panels` 重开 Inspector，断言顺序恢复。重开一步本身会写入手动选择，因此这条测试不证明手动选择的持久化。
- 同一文件 :: `restores the manual dock tab choice without reopening the tab`：切到 Inspector 后直接卸载/重挂，断言仍为 Inspector；Library 页默认是 Agent，所以该断言只能来自持久化的手动选择。
- `tests/adversarial/w2h5d-restart-manual-tab.test.tsx` :: `restores the user's page tab choice without reopening it`（独立测试补充）：同样的手动选择路径，tab 保持打开。
- `tests/adversarial/shell-keyboard-and-persistence.test.tsx` :: `restores width, tab order, closed tabs and the manual tab choice after a remount`、`resets width, order, closed tabs and selection from the View menu`。
- `tests/app-shell.test.tsx` :: `closes the active tab and reopens it from the View menu`。
- `tests/layout-state.test.ts` :: `round-trips the full state through the settings adapter`、`repairs invalid stored values instead of failing`、`falls back to defaults for unreadable storage`。

测试不能证明：真实进程退出与重启、Tauri 设置存储替身、操作系统窗口几何；目前持久化通过 `localStorage` 适配器完成，生产替换为 Tauri 设置后需要再跑一次同样的路径。

仍需人工检查：在打包应用中调整布局后完全退出并重新启动，确认 rail、宽度、tab 顺序、关闭的 tab 和上次页面都恢复。

### 3.4 标准 4：检查器只提交变化字段

证明测试：

- `tests/acceptance/criterion-04-inspector-changed-fields.test.tsx` :: `shows every section and submits just the edited title`：在真实曲库中点选一行、切到 Inspector，确认 Fields、Cover、Technical information、All tags 四个分区都在；只改 Title 后保存，断言 `updateTags` 的请求恰好是 `{trackIds:[id], fields:[{key:"title",...}], cover:null}`。
- `tests/inspector/inspector-single.test.tsx` :: `shows the summary and submits only the field the user changed`、`does not rewrite a field that already holds the typed value`、`shows the restored values after undoing its own batch`、`disables Save and explains why when the file is read-only`。
- `tests/inspector/inspector-multi.test.tsx` :: `shows Mixed for differing values and submits only the edited field`、`loads a large selection in contract-sized chunks`、`keeps fields typed while a batch save is in flight`。
- `tests/inspector/inspector-contexts.test.tsx`、`tests/inspector/inspector-drafts.test.tsx`：专辑/艺术家/任务上下文、草稿与离开守卫。

测试不能证明：四个分区都渲染了具体内容——验收测试只断言四个标题存在，某个分区渲染为空也能通过；字段值、技术参数值、封面和标签值由 `tests/inspector/*` 的单元测试与夹具覆盖。真实 `mm-edit` 的临时副本、回读比对、原子替换与撤销；真实 ffprobe 技术参数和真实封面编解码；夹具模拟了这些语义。

仍需人工检查：对一首真实文件只改一个标签并保存，确认文件里其他标签与音频流逐字节不变，再撤销并确认恢复。

### 3.5 标准 5：Agent 可见状态

证明测试：

- `tests/acceptance/criterion-05-agent-visible-states.test.tsx` :: `streams the answer, shows tool states and offers the batch undo`、`shows a stopped run with its partial history kept`：在真实外壳的停靠区发送消息，推进夹具时钟，断言助手文本、两个工具的 Completed 状态、Undo batch、完成公告和取消公告。
- `tests/agent-panel/panel.test.tsx` :: `shows the user message immediately, streams the answer and announces completion once`、`stops a run, keeps what was produced and announces the cancellation`、`points to Settings Providers when no provider is configured`、`shows a provider failure with a working retry`、`shows a conversation-load failure with a working retry`、`reports an unreadable run status with a retry that clears it`。
- `tests/agent-panel/tool-card.test.tsx` :: `labels each tool status in text, not colour alone`、`offers undo for a write result and reports success`、`reports a failed undo with a readable reason`。
- `tests/agent-panel/message-stream.test.tsx` :: `shows a streaming indicator and a cancellation notice`、`shows tool cards and errors inside the assistant turn`。

测试不能证明：逐段流式与一次性送达的区别——验收测试只推进一次夹具时钟并断言最终文本，增量流式由 `tests/agent-panel/message-stream.test.tsx` 覆盖。真实模型/供应商的流式协议、rig 事件顺序与真实取消时延；夹具按脚本发出事件。真实网络错误与限流也没有覆盖。

仍需人工检查：配置真实 provider，发送一条会调用工具的消息，中途点击 Stop，再撤销写入批次，确认文本、工具卡、错误与撤销链接都符合预期。

### 3.6 标准 6：虚拟滚动与服务端搜索排序

证明测试：

- `tests/acceptance/criterion-06-virtualized-server-driven.test.tsx` :: `mounts a window and asks the backend for pages, not the whole library`：1000 首夹具下，挂载行数大于 0 且小于 60；首次 `libraryQuery` 是 `offset: 0, limit: 100`；所有请求的 `limit` 不超过 100；请求 limit 之和小于 1000；搜索和排序分别改变请求的 `search` 与 `sort`，表格仍只挂载窗口。
- `tests/adversarial/library/virtualization.test.tsx` :: `holds only a window of DOM rows for a 100,000 track library and pages on scroll`、`keeps an explicit selection while the next page loads`。
- `tests/library/track-table.test.tsx` :: `renders real table semantics for the virtual window`、`writes sorting to the route and exposes aria-sort on the header`。
- `tests/library/search-params.test.ts` :: `maps state onto the server query without loading rows locally`。
- `tests/library/search-debounce.test.tsx` :: `shows every keystroke at once but applies the query after 250 ms of quiet`、`applies the typed value immediately on Enter`。

测试不能证明：完整外壳下的联动——该文件挂载 `LibraryPage` + 路由而不是 `AppShell`，停靠区、播放器与虚拟表格的交互不在范围内。真实 SQLite/FTS5 查询计划、真实索引命中与 10 万首的耗时；真实 WebView 的滚动帧率和内存曲线；夹具仍是内存数组。

仍需人工检查：导入 10 万首真实曲目，滚动到底部、连续搜索和排序，记录内存、帧率与查询延迟。

### 3.7 标准 7：空/失败状态与单文件失败隔离

证明测试：

- `tests/acceptance/criterion-07-failure-isolation.test.tsx` :: `reports one bad file and still imports the files after it`：一次导入一个 `.xyz` 坏文件和其后的两个好文件，坏文件放在最前，避免“失败前已导入的文件”掩盖提前中止；报告列出坏文件与 `Unsupported format`，`Added` 恰为 2；Retry 后对话框关闭并重新出现扫描状态。:: `offers the import guide when the library has no root`、`recovers from a failed library query with Retry`。
- `tests/adversarial/w2h5d-import-isolation.test.tsx` :: `imports the files that follow a failed one`（独立测试补充）：坏文件在前的同一场景，`Added` 恰为 2。
- `tests/library/import-scan.test.tsx` :: `reports one failed file without blocking the successful import`、`shows live folder and counters for a running import and cancels it`、`registers a folder from the import guide and starts the import`、`runs a rescan, reports progress and cancels it`。
- `tests/library/library-page.test.tsx` :: `keeps the last rows visible and retries after a backend failure`、`offers the import guide instead of an empty table when no root exists`、`explains an empty view and offers a way back`、`announces offline and online transitions`。
- `tests/a11y/states.test.tsx`：空状态、错误状态和紧凑音量面板在 light/dark × en/zh-CN 矩阵下无 axe 违规。

测试不能证明：真实文件系统的权限拒绝、损坏标签、文件消失与锁冲突；夹具按扩展名和脚本模拟失败。真实扫描的取消时序与部分写入也没有覆盖。

仍需人工检查：导入一个含损坏文件、只读文件和无权限目录的真实文件夹，确认报告、Retry 和取消都不阻塞其余文件。

### 3.8 标准 8：语言与格式化

证明测试：

- `tests/acceptance/criterion-08-locale-formatting.test.tsx` :: `starts in English, switches to zh-CN and keeps the formatting locale-aware`：显式设为 `en` 后 `lang=en`、英文标签与 `Search library` 生效；切到 `zh-CN` 后 `lang`、`专辑`、`曲库`、`搜索曲库` 生效；`formatDuration(65_000)` 英文是 `1 min 5 sec`、中文是 `1分钟 5秒`；`formatNumber`/`formatCount` 使用分组；`formatTimestamp` 中文含 `2026年` 且与英文不同。
- `tests/locale.test.tsx` :: `prefers the stored preference`、`uses a system language starting with zh`、`falls back to English`、`persists a language change and re-renders translated labels`。
- `tests/settings/settings-page.test.tsx` :: `switches the interface language at once and stores it`。
- `tests/messages.test.ts`、`tests/messages/part-files.test.ts`：en 与 zh-CN 键集合完全一致。
- `tests/a11y/pages.test.tsx`：五个页面在 `zh-CN` 与 `dark + zh-CN` 下无 axe 违规。

时长格式化有两条约定：任务 ETA 使用 `src/components/tasks/task-format.ts` 的 locale 感知 `formatDuration`（`1 min 5 sec` / `1分钟 5秒`），曲库、检查器和队列使用 `src/components/library/format.ts` 与 `src/components/dock/inspector/model.ts` 的固定 `m:ss`（见 `docs/desktop-redesign.md` 的展示约定）。验收测试覆盖的是前者；后者按设计不随 locale 变化，不在“时长使用当前 locale 的 Intl 格式化”的字面范围内。

验收测试在渲染前显式调用 `setLocale("en")`，因此它本身不能证明英文是默认；默认英文由 `tests/locale.test.tsx` 覆盖（把 `detectSystemLocale` 改成恒返回 `zh-CN` 时该测试失败）。

测试不能证明：真实 Tauri/WebView 的 ICU 数据与 Node 的 ICU 可能有细微差异；操作系统语言变化事件；相对时间（“3 天前”）没有产品文案，因此未覆盖。

仍需人工检查：在打包应用里切换语言，确认时间戳、计数、剩余时间和任务报告都按当前语言显示。

### 3.9 标准 9：键盘、焦点、非颜色状态与减少动效

证明测试：

- `tests/acceptance/criterion-09-keyboard-reduced-motion.test.tsx` :: `navigates, extends, selects and clears the track table from the keyboard`（方向键、Shift 扩展、Cmd/Ctrl+A、Escape）；:: `moves dock tabs, resizes the dock and closes the command palette from the keyboard`（方向键切 tab、分隔条 Home/End、Ctrl+K 打开/Escape 关闭）；:: `paints a focus ring, collapses motion, and states health in text`（共享 focus-visible 规则、`prefers-reduced-motion` 规则；按表头定位 Format/health 列，断言前五行该列的健康文字与图标）。
- `tests/adversarial/w2h5d-health-text.test.tsx` :: `labels a track without health reasons in words and an icon`（独立测试补充）：Healthy 文案必须带图标。
- `tests/a11y/semantics.test.tsx` :: `moves Library view tabs with Arrow keys and jumps with Home and End`、`moves Album filter tabs with Arrow keys and jumps with Home and End`、`keeps the dock tablist a single tab stop with an accessible panel`、`keeps the sidebar items named while collapsed`、`gives every button on every page an accessible name`、`traps focus in the dialog, closes on Escape and restores the trigger`。
- `tests/a11y/focus-and-motion.test.ts` :: `draws an outline through the shared primitive selector list`、`collapses animation and transition durations`。
- `tests/adversarial/library/table-keyboard.test.tsx` :: `moves the active row with Page Down and Page Up`、`jumps to the first and last loaded row with Home and End`、`extends a contiguous selection with Shift and Arrow keys`、`clears the selection with Escape and returns focus to the row`、`keeps keyboard focus on the active track row after the query is refetched`、`gives every rendered row an accessible name from its cells`、`plays a track on Enter without changing the dock tab`。
- `tests/panel-tabs.test.tsx`：方向键回绕、Home/End、Alt+方向键重排。
- `tests/shell-focus.test.tsx`：浮层打开时把焦点移入停靠区、关闭时回到触发控件。
- `tests/adversarial/shell-keyboard-and-persistence.test.tsx`：分隔条键盘调整与边界。

测试不能证明：真实 WebView 的 Tab 顺序与焦点陷阱、屏幕阅读器的朗读顺序、真实绘制的焦点环、操作系统 `prefers-reduced-motion` 的传播、Windows Forced Colors。jsdom 不绘制像素。

仍需人工检查：只用键盘走完“搜索 → 选择 → 打开检查器 → 编辑 → 保存 → 撤销”和“打开命令面板 → 切 tab → 关闭浮层”，并开启系统减少动效与屏幕阅读器复测。

### 3.10 标准 10：Index / Vermilion 视觉与主题

证明测试：

- `tests/acceptance/criterion-10-index-vermilion-tokens.test.ts` :: `keeps the paper, ink and action roles on their documented values`（canvas、surface、text-primary、accent、review 在 light/dark 的取值；playback 在两个主题都有定义且与 review/accent 区分）；:: `keeps components on semantic tokens and off generic gradient cards`（组件源码没有裸 Hex，也没有 gradient）；:: `applies the light and dark themes through the root data attribute`。
- `tests/tokens/contrast.test.ts` :: `meets 4.5:1 for every pair the components use in the light theme`、`...in the dark theme`、`binds every app.css colour utility to the token of its own name`、`maps every shadcn colour binding onto the semantic token it stands for`、`uses no semantic text token in src that the matrix does not know`。
- `tests/theme.test.ts` :: 主题偏好解析、持久化与 `applyTheme`。
- `tests/a11y/pages.test.tsx`：五个页面在 light/dark × en/zh-CN 下无 axe 违规。
- 视觉单元 W2-H5c 在真实 Chromium 中注入 axe 并开启颜色对比度，页面、停靠页和十五个对话框在浅色/深色、1280/1024 宽下零违规（记录于开发 todolist §6）。本轮另用打包前的开发服务器截取 1280×900 的浅色与深色工作台（`/tmp/w2h5d-light.png`、`/tmp/w2h5d-dark.png`），确认纸张/墨色层级、深蓝主操作、朱红复核、金色播放标记和卡片层级。

该文件是不渲染组件的静态源码/样式扫描；主题切换只验证根 `data-theme` 属性，不验证像素。

测试不能证明：jsdom 不计算颜色，对比度是令牌推导而不是屏幕像素；真实 WebView 的色彩管理、Forced Colors、显示器差异；截图只覆盖一个视口和一套数据。

仍需人工检查：在打包应用的 1280 与 1024 宽、浅色与深色下逐页查看，确认没有渐变卡片回退、对比度和层级符合规格。

## 4. 新增验收测试文件

| 文件 | 测试数 | 证明内容 |
|---|---|---|
| `tests/acceptance/support.tsx` | — | 视口、虚拟表格滚动元素、真实外壳挂载与停靠区辅助 |
| `tests/acceptance/criterion-01-first-open.test.tsx` | 1 | 首次打开同时有搜索、导入、曲目与播放控制 |
| `tests/acceptance/criterion-02-dock-tabs-preserve-library.test.tsx` | 2 | 停靠 tab 切换保持选择与滚动；选择不切换 tab |
| `tests/acceptance/criterion-03-restart-restores-layout.test.tsx` | 2 | 卸载/重挂后 rail、宽度、tab 顺序、关闭状态恢复；手动 tab 选择在 tab 保持打开时恢复 |
| `tests/acceptance/criterion-04-inspector-changed-fields.test.tsx` | 1 | 检查器四个分区可见，只提交改动的字段 |
| `tests/acceptance/criterion-05-agent-visible-states.test.tsx` | 2 | 流式文本、工具状态、撤销链接、取消与公告 |
| `tests/acceptance/criterion-06-virtualized-server-driven.test.tsx` | 1 | DOM 窗口、100 条分页、搜索排序只改请求 |
| `tests/acceptance/criterion-07-failure-isolation.test.tsx` | 3 | 坏文件之后的文件仍导入、空状态导入引导、查询失败重试 |
| `tests/acceptance/criterion-08-locale-formatting.test.tsx` | 1 | 英文默认、中文切换、时间/数字/时长按语言格式化 |
| `tests/acceptance/criterion-09-keyboard-reduced-motion.test.tsx` | 3 | 键盘核心路径、焦点环、减少动效、Format/health 列的文字与图标 |
| `tests/acceptance/criterion-10-index-vermilion-tokens.test.ts` | 3 | 语义令牌取值、无裸 Hex/渐变、主题切换 |

验收测试合计 19 个。`criterion-06` 以 `LibraryPage` + 路由挂载，`criterion-10` 不渲染组件；其余验收文件挂载真实 `AppShell`。

## 5. UI 规格第 8 节可访问性审计表

下表保留上一轮可访问性单元的每一条缺口，并把 32px 行更新为视觉单元 W2-H5c 实际达到的结果。

| 第 8 节条目 | 证明测试 | 缺口 |
|---|---|---|
| 按钮、tabs、表格选择、关闭面板、拖动分隔线均可用键盘操作 | `tests/panel-tabs.test.tsx`；`tests/a11y/semantics.test.tsx`；`tests/adversarial/library/table-keyboard.test.tsx`；`tests/adversarial/shell-keyboard-and-persistence.test.tsx`；`tests/shell-focus.test.tsx` | 真实 WebView 的 Tab 顺序与焦点陷阱未验证；拖动分隔条的真实指针/键盘混合操作未在打包应用中复测 |
| tabs 使用 tablist/tab/tabpanel 语义，方向键与 Home/End | `tests/a11y/semantics.test.tsx` :: 三个 tablist 测试；`tests/panel-tabs.test.tsx` | 屏幕阅读器对 tab 切换与面板的朗读未在真实 WebView 中验证 |
| 侧栏收起后保留可访问名称；图标按钮有 tooltip 或 aria-label | `tests/a11y/semantics.test.tsx` :: `keeps the sidebar items named while collapsed`、`gives every button on every page an accessible name` | 自定义 `role=button` 控件不在标签与名称一致性检查范围内（W2-H5b2 记录）；真实 tooltip 的朗读未验证 |
| 对话流新增内容不强制夺取焦点，用户可选择跟随最新消息 | `tests/agent-panel/message-stream.test.tsx` :: `offers Jump to latest only when the reader scrolled away, and keeps the key path`、`makes the transcript keyboard-focusable` | 真实流式朗读与“跟随最新消息”在屏幕阅读器下的行为未验证；W2-H5b 的动态流式扫描只覆盖一个 tick |
| 输入框、选中行、运行中任务、错误状态有可见焦点环 | `tests/a11y/focus-and-motion.test.ts` :: `draws an outline through the shared primitive selector list`；`tests/shell-focus.test.tsx`；`tests/adversarial/library/table-keyboard.test.tsx` | jsdom 不绘制像素，焦点环的实际可见性与 `--focus` 在真实屏幕上的对比度未测量；运行中任务与错误状态的焦点环只由共享选择器保证 |
| 颜色对比度、非颜色状态提示、`prefers-reduced-motion` 达到 WCAG 2.1 AA | `tests/tokens/contrast.test.ts` :: 两个主题的 4.5:1 测试与令牌映射；`tests/a11y/focus-and-motion.test.ts` :: `collapses animation and transition durations`；`tests/agent-panel/tool-card.test.tsx` :: 状态文字；`tests/a11y/pages.test.tsx`、`states.test.tsx`、`dialogs.test.tsx`、`dock.test.tsx`、`settings-sections.test.tsx` 的 axe 扫描 | jsdom 无法计算颜色，深色对比度仍只由令牌测试保证；Windows Forced Colors 未在真实 WebView 验证；axe 扫描对动态 Agent 状态只覆盖一个 tick |
| 桌面控件最小 32×32；紧密表格仍有不依赖精确点击的键盘路径 | `tests/a11y/target-size.test.ts` :: 各 size 变体与消费者；`tests/adversarial/target-size-consumers.test.tsx`；`tests/adversarial/dock-separator/dock-separator.test.tsx`；`tests/adversarial/dock-separator/dock-separator-name-guards.test.tsx`；`tests/adversarial/agent-disclosure-target-size.test.tsx`；`tests/adversarial/library/table-keyboard.test.tsx` | W2-H5c 已把共享控件族（顶栏链接、各类标签页、播放器按钮与三种滑块、选择、开关、菜单项、检查器输入框等）的命中高度提高到 32px，并加了共享尺寸类与消费者测试；盒解析已抽到 `tests/a11y/target-size-box.ts` 供新测试复用。设计结论（W2-H6a）：保留 32×32 的焦点 WAI-ARIA separator 作为命中目标，旁边 8px 宽的拖动条只提供鼠标拖动，满足 WCAG 2.2 2.5.8；1280 宽时该柄与一行表格的 Duration 单元重叠 25×32，已接受。`tests/adversarial/dock-separator/dock-separator.test.tsx` 从渲染的真实元素解析 class 断言 32×32、可由 Tab 到达、aria-valuemin/max/now 存在且方向键/Home/End 在边界内改值。W2-H6a 变异把 `h-8 w-8` 改成 `h-4 w-4` 后该测试失败；W2-H6b 补充 `tests/adversarial/dock-separator/dock-separator-guards.test.tsx`：断言 separator 报告 `aria-orientation="vertical"`；用 `tests/a11y/target-size-box.ts` 新增的 `verticalPlacement` 从 class 解析 `top-1/2` 与 `-translate-y-1/2`，证明柄在分隔线垂直居中，同一测试还断言 `aria-hidden` 拖动条以 `inset-y-0` 覆盖整条边且宽度为 8px；并在 en 与 zh-CN 两种语言下按 `dock.resizeHandle` 的可访问名称找到该 separator。W2-H6b 的五个手写变异（删除 `aria-orientation`、柄改为 `top-0`、拖动条改 `inset-y-1`、宽度改 `w-1`、`aria-label` 写死英文）分别使对应断言失败，文件按原字节恢复后 SHA-256 一致；W2-H5c 变异检查仍有两处存活（设置页标签与播放器进度条把共享类换成小字面量后测试仍绿，因为一致性测试只检查文字包含类名而不是测量真实元素）；真实 WebView 中控件命中区域未测量。独立测试 W2-H6b 补充 `tests/adversarial/dock-separator/dock-separator-name-guards.test.tsx`：要求 en 与 zh-CN 的 `dock.resizeHandle` 名称都非空（把 zh-CN 目录清空后原来的名称测试仍然通过，因为空名称让 `getByRole` 的名称过滤失效），并要求覆盖整条边的拖动条不得再声明固定高度（`inset-y-0` 再加 `h-8 top-0` 会让原拖动条测试仍绿）；两处都用手写变异证明新测试会失败 |

## 6. 变异检查

为证明新增验收测试不是永真断言，以下变异都让对应测试失败，随后把文件逐字节恢复（`cmp` 通过）：

| 变异 | 文件 | 被抓住的测试 |
|---|---|---|
| 布局变化不再持久化 | `src/app/layout-store.ts` | `criterion-03-restart-restores-layout.test.tsx` |
| 检查器把所有字段都当作变化 | `src/components/dock/inspector/model.ts` | `criterion-04-inspector-changed-fields.test.tsx` |
| 曲库分页从 100 改成 1000 | `src/lib/api/hooks.ts` | `criterion-06-virtualized-server-driven.test.tsx` |
| 主区按停靠 tab 重新挂载 | `src/app/app-shell.tsx` | `criterion-02-dock-tabs-preserve-library.test.tsx` |
| 任务时长格式忽略 locale | `src/components/tasks/task-format.ts` | `criterion-08-locale-formatting.test.tsx` |
| 共享焦点环被移除 | `src/styles/app.css` | `criterion-09-keyboard-reduced-motion.test.tsx` |
| 组件引入渐变 | `src/components/library/library-header.tsx` | `criterion-10-index-vermilion-tokens.test.ts` |
| 健康单元格整体不渲染（`HealthCell` 返回 null） | `src/components/library/health-cell.tsx` | `criterion-09-keyboard-reduced-motion.test.tsx` 第三测试；`tests/adversarial/w2h5d-health-text.test.tsx` |
| 导入在第一个失败文件处中止（`break`） | `src/lib/api/fixture/tasks.ts` | `criterion-07-failure-isolation.test.tsx` 第一测试；`tests/adversarial/w2h5d-import-isolation.test.tsx` |
| 手动停靠 tab 选择不再持久化 | `src/app/layout-state.ts` | `criterion-03-restart-restores-layout.test.tsx` 第二测试；`tests/adversarial/w2h5d-restart-manual-tab.test.tsx` |
| 停靠分隔柄从 32×32 缩小到 16×16（`h-8 w-8` → `h-4 w-4`） | `src/components/layout/right-dock.tsx` | `tests/adversarial/dock-separator/dock-separator.test.tsx` |
| 停靠分隔柄移除 `aria-orientation="vertical"` | `src/components/layout/right-dock.tsx` | `tests/adversarial/dock-separator/dock-separator-guards.test.tsx` 第一测试 |
| 停靠分隔柄从垂直中点移到顶部（`top-1/2` + `-translate-y-1/2` → `top-0`） | `src/components/layout/right-dock.tsx` | `tests/adversarial/dock-separator/dock-separator-guards.test.tsx` 第二测试 |
| 拖动条不再覆盖整条边（`inset-y-0` → `inset-y-1`） | `src/components/layout/right-dock.tsx` | `tests/adversarial/dock-separator/dock-separator-guards.test.tsx` 第二测试 |
| 拖动条宽度从 8px 缩到 4px（`w-2` → `w-1`） | `src/components/layout/right-dock.tsx` | `tests/adversarial/dock-separator/dock-separator-guards.test.tsx` 第二测试 |
| 分隔柄 `aria-label` 写死英文，不再取 `dock.resizeHandle` | `src/components/layout/right-dock.tsx` | `tests/adversarial/dock-separator/dock-separator-guards.test.tsx` 第三测试 |
| 分隔柄 `aria-orientation` 改成 `horizontal` | `src/components/layout/right-dock.tsx` | `tests/adversarial/dock-separator/dock-separator-guards.test.tsx` 第一测试 |
| 分隔柄的位移换成 `-translate-y-1/3` 或改放 `top-full` | `src/components/layout/right-dock.tsx` | `tests/adversarial/dock-separator/dock-separator-guards.test.tsx` 第二测试 |
| 拖动条直接去掉 `inset-y-0` | `src/components/layout/right-dock.tsx` | `tests/adversarial/dock-separator/dock-separator-guards.test.tsx` 第二测试 |
| zh-CN 目录里的 `dock.resizeHandle` 清空 | `messages/zh-CN.json` | `tests/adversarial/dock-separator/dock-separator-name-guards.test.tsx` 第一测试（原来的 guards 名称测试在空名称下仍然通过） |
| 拖动条保留 `inset-y-0` 但在顶部再加固定高度（`h-8 top-0`） | `src/components/layout/right-dock.tsx` | `tests/adversarial/dock-separator/dock-separator-name-guards.test.tsx` 第二测试（原来的 guards 尺寸测试仍然通过） |

Windows 路径缺陷（H5D-T4）不是产品代码变异，用 `node -e` 以 `win32.join` 复现：修正前 `src\styles\tokens.css` 不满足 POSIX 排除条件（`oldHexExcluded: false`，31 个裸 Hex 进入扫描），修正后按 `win32.sep` 归一化再排除（`newHexExcluded: true`）。该缺陷只在 Windows 检出时触发，本轮在 macOS 上无法用 vitest 复现。

## 7. 未验证与人工检查

自动化无法替代的部分：

- 真实 Tauri 外壳：窗口菜单、原生文件选择器、系统级离开确认、进程重启后的设置来源。
- 真实 Rust 后端：SQLite/FTS5 查询、TagLib 读写与回读、ffprobe 技术参数、ffmpeg 转码与取消、真实扫描错误。
- 真实 WebView：焦点陷阱、Tab 顺序、屏幕阅读器、原生滚动、真实绘制的颜色/焦点环、Forced Colors、`prefers-reduced-motion` 传播。
- 真实音频设备与媒体协议播放。
- 真实 10 万首性能与内存曲线；夹具是内存数组。
- 视觉验收：W2-H5c 已在真实 Chromium 中完成页面、停靠页与对话框的浅深色扫描；本轮截图见第 3.10 节。打包应用的最终视觉仍需人工复核。

## 8. 门禁记录（2026-11-16 实跑）

| 命令 | 结果 |
|---|---|
| `npm run check` | 退出码 0；`tsc --noEmit`、oxlint、oxfmt 全通过（491 个文件格式正确） |
| `npx vitest run` | 退出码 0；234 个测试文件、1666 个测试全部通过（W2-H6b 新增 2 个对抗测试文件、5 个测试） |
| `node scripts/merge-messages.mjs --check` | `generated catalogs are up to date` |
| `node scripts/gen-api-types.mjs --check` | `types.ts matches the contract (133 types)` |
| `npm run build` | 退出码 0；4246 个模块，`dist/assets/index-*.js` 1,343.86 kB（gzip 391.96 kB）；只有既有的 500 kB chunk 体积提示，不是构建失败 |
