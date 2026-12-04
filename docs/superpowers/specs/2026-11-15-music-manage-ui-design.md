# Music Manage UI 设计规格

> 日期：2026-11-15  
> 状态：已确认  
> 适用范围：Tauri 2 + React 19 桌面应用的 Web UI

## 1. 设计决策

Music Manage 采用 **Index / Vermilion** 视觉方向与 **停靠式组件工作台**。应用不是固定的“音乐库页”或“聊天页”，而是由稳定的停靠区域组成；每个区域内部使用 tabs 切换组件，用户可以关闭不需要的 tab，并从面板菜单重新打开。

已确认的结构决策：

- 主工作台默认为 Library。
- 左侧为稳定导航区，中间为主内容区，右侧为工具停靠区，底部为跨区域播放器。
- 右侧工具区使用区域内 tabs：Agent、Inspector、Queue。
- 中间 Library 使用区域内 tabs：All tracks、Needs attention、Recently added。
- Library、播放控制、标签检查器、Agent 都是首批一等组件；它们的能力常驻，但不要求同时占满屏幕。
- 不采用自由拖拽画布，不允许组件在任意位置漂移。自由度集中在开关、tab 顺序和分隔线尺寸，保证长期使用时空间规则稳定。
- 首次打开时 Agent tab 默认可见，Inspector 与 Queue 可通过 tabs 访问；选中曲目不会强制打断 Agent 对话并切换 tab。

## 2. 产品对象与主要任务

### 2.1 产品对象

面向维护本地音乐收藏的桌面用户，典型场景包括：

- 管理包含数千至十万首曲目的本地音乐库。
- 从文件或文件夹导入并增量扫描。
- 搜索、筛选、排序和批量选择曲目。
- 查看或批量修正标签、封面和音频技术参数。
- 播放当前曲目并维护播放队列。
- 让 Agent 生成库报告、调用音乐库工具和执行可撤销的编辑。

### 2.2 主要任务优先级

1. 快速找到目标曲目或问题集合。
2. 在不离开当前上下文的情况下检查并编辑标签。
3. 看到播放状态与当前选择的关系。
4. 让 Agent 查询、解释和整理音乐库。
5. 清楚知道哪些操作已完成、哪些文件没有被修改，以及如何撤销。

## 3. 应用壳层与空间规则

### 3.1 默认工作台

```text
┌─────────────────────────────────────────────────────────────────────────────┐
│  ● music / manage   Library  Albums  Artists  Tasks        Local · ⌘K       │
├──────────────┬─────────────────────────────────────────────┬────────────────┤
│              │  Library / All tracks                       │  Right dock    │
│  Workspace   │  All tracks · Needs attention · Recently    │  Agent         │
│              │  added                                      │  Inspector     │
│  ▦ All tracks│  [ Search title, artist, album, or path ]   │  Queue         │
│  ◒ Missing   │                                             │                │
│  ✦ Recent   │  TRACK              ALBUM       FORMAT TIME │  conversation  │
│  ↺ History   │  ┌───────────────────────────────────────┐  │  tool events   │
│              │  │ cover  Plastic Love   Variety FLAC ... │  │  composer      │
│  Library     │  │ cover  Night Cruising Long ... MP3  .. │  │                │
│  Music       │  └───────────────────────────────────────┘  │                │
│  + Add folder│                                             │                │
├──────────────┴─────────────────────────────────────────────┴────────────────┤
│  [cover] Plastic Love · Mariya Takeuchi   ◀  ▶   ━━━━━━━━━ 01:42 / 04:55   │
└─────────────────────────────────────────────────────────────────────────────┘
```

### 3.2 区域职责

| 区域 | 默认内容 | 职责 | 允许的用户操作 |
|---|---|---|---|
| 顶部应用栏 | 一级导航与应用状态 | 在 Library、Albums、Artists、Tasks 之间切换，显示本地库连接状态 | 切换一级页面、打开命令搜索、进入设置 |
| 左侧导航区 | Workspace 与 Library roots | 提供固定视图、库目录和问题集合入口 | 切换视图、添加库目录、收起导航区 |
| 中间主区域 | Library | 承载当前页面的主要数据和选择 | 搜索、筛选、排序、选择、批量操作、调整列 |
| 右侧工具区 | Agent tab | 承载对话、工具执行、Inspector 与 Queue | 切换 tabs、调整宽度、关闭或重新打开 tab |
| 底部播放器 | 当前曲目与播放进度 | 跨页面保持播放上下文 | 播放、暂停、拖动进度、音量、打开队列 |

### 3.3 停靠和 tabs 规则

- 右侧工具区默认宽度为 320px，允许在 280–440px 之间拖动分隔线。
- 左侧导航区默认宽度为 190px，允许收起为图标栏；收起状态保留在应用设置中。
- 中间主区域始终保留可用的最小宽度；当窗口不足以同时显示右侧工具区时，右侧区域进入可打开的 overlay，而不是压缩曲目表到不可读。
- 每个区域内部的 tab 顺序可调整，并通过 `View` 菜单恢复默认顺序。
- 关闭 tab 只隐藏组件，不删除数据、不终止会话、不取消任务。
- 重新打开路径统一为 `View → Panels → ...`，并提供键盘快捷键。
- 右侧 Agent、Inspector、Queue 使用同一个区域，不创建多个重叠浮窗。
- 底部播放器不参与右侧 tabs；它是全局可见组件，可在紧凑窗口中折叠为单行。

### 3.4 状态持久化

- 当前一级页面、区域尺寸、tab 顺序、已关闭 tab、左侧导航收起状态写入应用设置。
- Agent 会话、编辑批次、播放队列等业务数据仍由 Rust `core` 和 SeaORM 管理，不写入前端临时状态作为唯一来源。
- 窗口重新打开后恢复上次工作台，但若某个数据源不可用，显示可恢复的错误状态并保留布局。

### 3.5 页面布局契约

用户提供的线框定义了主内容区的固定空间关系。顶部应用栏位于线框之外；线框本身始终使用以下三块结构：

```text
┌─────────────────────────────────────────────┬──────────────────┐
│                                             │                  │
│  Page main                                  │  Right dock      │
│  当前页面的唯一主任务                        │  跨越两行          │
│                                             │  Agent / Inspector│
├─────────────────────────────────────────────┤  / Queue / Help  │
│  Global player                              │                  │
│  只占左侧，跨页面保持播放上下文              │                  │
└─────────────────────────────────────────────┴──────────────────┘
```

实现约束：

- 内容视口使用 `grid-template-columns: minmax(0, 1fr) 320px` 与 `grid-template-rows: minmax(0, 1fr) auto`；右侧 dock 使用 `grid-row: 1 / span 2`。
- `Page main` 每次只承载一个页面主任务，不在主区再放第二个并列工作流。
- `Global player` 只占左列，不复制到右侧；切换一级页面不停止播放、不清空队列。
- `Right dock` 跨越主区和播放器，宽度、关闭状态与 tab 顺序在页面之间保持；每个页面只指定首次进入时的默认 tab。
- 用户手动切换过右侧 tab 后，后续返回该页面恢复用户选择，不强制跳回页面默认 tab。
- Agent 从任意页面打开时携带当前页面、选中曲目/专辑/艺术家或任务的上下文；关闭 Agent 不清除会话。
- 窗口宽度不足时只把右侧 dock 改为 overlay；主区与播放器仍然保持同一行关系，不把播放器挪到 dock 下方。

页面映射：

| 页面 | 主区内容 | 右侧默认 tab | 右侧可切换 tabs |
|---|---|---|---|
| Library | 搜索、筛选、曲目表、批量操作 | Agent | Agent、Inspector、Queue |
| Albums | 专辑网格/列表、封面筛选、曲目入口 | Inspector | Inspector、Agent、Queue |
| Artists | 艺术家索引、写法变体、聚合统计 | Inspector | Inspector、Agent、Queue |
| Tasks | 导入、扫描、转码任务与进度 | Queue | Queue、Agent、Inspector |
| Settings | 设置分组导航与当前设置表单 | Context / Help | Context / Help、Agent |

页面间不改变 shell 的边界、播放器位置、dock 的交互方式或主题 token；只改变主区内容和右侧初始上下文。

## 4. Index / Vermilion 视觉系统

### 4.1 语义色彩令牌

Index / Vermilion 取材于唱片目录、标签校对和编辑工作台：中性底色承载高密度信息，深蓝负责主要导航与选择，朱红只表示需要复核的状态。Light 与 dark 不是反色，而是同一语义令牌的两套材料。

| 语义令牌 | Light | Dark | 用途 |
|---|---|---|---|
| `canvas` | `#F5F3EE` | `#171B20` | 应用背景、窗口外层 |
| `surface` | `#FFFFFF` | `#20272E` | 面板、输入区、表格主体 |
| `surface-raised` | `#EDF0ED` | `#1D252B` | 选中行、浮起面板、悬停层 |
| `text-primary` | `#1D2930` | `#F4F1E9` | 主文本 |
| `text-secondary` | `#4B5A62` | `#C9D1CF` | 次要文本、专辑与艺术家 |
| `text-muted` | `#6E7A7F` | `#96A5A7` | 辅助文本、占位符 |
| `border` | `#CBD4D1` | `#3A454B` | 分隔线、输入边界、面板边界 |
| `accent` | `#1A5A73` | `#83C6D4` | 主操作、当前 tab、选中行轨迹 |
| `accent-soft` | `#DCE9EC` | `#244C5F` | 选中背景、提示区域、Agent 工具卡片 |
| `on-accent` | `#FFFFFF` | `#171B20` | 画在 `accent` 填充上的文字与图标 |
| `review` | `#A02A10` | `#FFC0AD` | 缺失封面、待复核、工具异常 |
| `review-soft` | `#F7E0D8` | `#4E2D27` | 待处理背景与错误摘要 |
| `playback` | `#B9852A` | `#E8BC64` | 播放进度、当前播放标记 |
| `success` | `#4C7A62` | `#9BC79A` | 成功、健康格式、完成状态 |
| `focus` | `#0B6C8A` | `#BCE7EE` | 键盘焦点轮廓 |

使用规则：

- `accent` 只表示主要导航、当前选择和可继续的主操作，不作为普通装饰。
- `review` 表示需要用户检查，但不等于文件已经损坏；错误文案仍必须明确说明原因。
- `review` 的取值由对比度决定，不由色相偏好决定：文字在 `surface`、`canvas`、`surface-raised` 和 `review-soft` 上都要达到 WCAG AA 的 4.5:1；对比度测试从组件实际使用的类名推导文字与背景配对，新增配对不达标时测试会失败。
- `playback` 只表示播放上下文，不与保存、Agent 或错误状态共用。
- `success` 不表示可点击；成功状态同时提供文本或图标。
- 所有状态必须有文字、图标、形状或位置上的非颜色线索。
- 主要文本达到 WCAG AA；小字号 `text-muted` 只用于辅助信息，不承载唯一信息。
- 组件只引用语义令牌，不直接引用 Hex 值；原始色值只存在于主题 token 层。

### 4.2 Light、dark 与系统主题

- `index.html` 声明 `<meta name="color-scheme" content="light dark">`，根元素声明 `color-scheme: light dark`，让原生滚动条、表单控件和画布跟随主题。
- 默认主题为 `System`，跟随操作系统的 `prefers-color-scheme`；Settings > General > Appearance 提供 `System`、`Light`、`Dark` 三态选择。
- 用户选择 `Light` 或 `Dark` 后持久化；选择 `System` 时移除固定值，不把当前系统解析结果另存为固定主题。
- 主题偏好以应用设置为事实来源，并可镜像到轻量启动缓存，以便 React 挂载前设置 meta，避免启动时闪烁；缓存不可用时仍回退到系统主题。
- 主题切换不改变当前页面、曲目选择、Agent 会话、播放队列或未保存草稿。
- 不在顶部工作台长期放置主题切换按钮；主题是低频偏好，入口放在 Settings，避免干扰 Library 与 Agent。
- CSS 优先使用语义 custom properties；`light-dark()` 作为渐进增强，针对 macOS 13 的 WebView 保留 `prefers-color-scheme` 变量回退。
- 主题不能只依赖 JavaScript 添加 `.dark` 类；即使脚本未运行，系统主题也应保持可读。
- Windows Forced Colors 模式下使用系统颜色和边框/outline 传达结构，不依赖渐变、阴影或背景图片。

### 4.3 字体与排版

- UI 字体：优先使用系统无衬线字体，macOS 为 `Avenir Next`，Windows 为 `Segoe UI Variable`，其他平台回退到 `Inter` 与系统 sans-serif。
- 数据字体：文件路径、格式、采样率、码率、时间码和快捷键使用 `ui-monospace`，仅在需要精确对齐时使用。
- 标题使用较紧的字距和中等字重，不使用大面积全大写标题。
- 表格行、控件标签、对话内容采用 sentence case，避免把内部实现名暴露给用户。
- 默认正文字号为 13–14px，表格辅助信息不低于 11px；行高保持 1.4 以上。
- 数字列使用 tabular numbers，保证时长、码率和计数稳定对齐。

### 4.4 形状、间距与图标

- 面板圆角 8px；工作台外框圆角 16px；小标签与状态胶囊使用 999px。
- 间距基准为 4px，常用间距为 8、12、16、20、24px。
- 分隔线使用低对比度实线，不用阴影替代结构。
- 图标使用线性图标，默认 16px；不能仅使用 emoji 表达功能或状态。
- 选中行使用 `surface-raised` 背景和左侧 2px `accent` 轨迹；不依赖整行高亮颜色区分选择。

### 4.5 动效

- 面板打开、关闭和 tab 切换使用 150–200ms 的 opacity 与轻微位移。
- Agent 流式文本、工具状态和播放进度是允许持续变化的状态反馈，不做装饰性循环动画。
- 导入、扫描、转码等长任务展示明确的进度或阶段文本。
- `prefers-reduced-motion: reduce` 时移除位移和循环动画，保留状态变化与焦点移动。

## 5. 页面和组件规格

### 5.1 Library 工作台

**目标**：在不离开工作台的情况下找到曲目、识别问题并交给 Agent 或 Inspector 处理。

核心组件：

- `LibraryHeader`：面包屑、曲目数量、最近扫描时间、Import、Filter、Columns。
- `LibrarySearch`：支持 title、artist、album、album artist、genre、path 的全文搜索；显示 `⌘F` 快捷键。
- `LibraryTabs`：All tracks、Needs attention、Recently added，数量变化以文本与颜色同时表达。
- `TrackTable`：使用 TanStack Table + Virtual；服务端排序、筛选和分页/虚拟窗口由 SQL 查询支持。
- `TrackRow`：封面缩略图、标题、艺术家、专辑、格式/健康状态、时长；支持单选、连续选择和多选。
- `BulkActionBar`：有选择时出现，提供 Edit tags、Set cover、Transcode、Undo last batch 等动作。

行为：

- 单击行只改变选择，不自动切换右侧 tab。
- 双击曲目开始播放；键盘 `Enter` 执行同样操作。
- `Space` 播放或暂停当前曲目；`⌘/Ctrl + A` 只在表格获得焦点时选择当前视图中的曲目。
- 排序和筛选条件显示在搜索区下方，能一键清除；搜索条件写入路由状态，便于恢复工作台。
- 大表格滚动时保留表头；虚拟列表中的行仍然提供正确的可访问名称和选中状态。

### 5.2 Inspector tab

**目标**：查看并编辑选中曲目的常用字段、封面、技术信息和全部标签。

结构：

1. 曲目摘要：封面、标题、艺术家、专辑、文件路径。
2. 常用字段：Title、Artist、Album、Album Artist、Genre、Year、Track、Disc、Comment。
3. 封面区：查看、替换、移除、从其他曲目复制。
4. 技术信息：时长、码率、采样率、声道、位深、编码、容器、文件大小。
5. All tags：可增删任意键和多值，显示原始键名但给用户可读的编辑说明。
6. 操作区：Save changes、Reset fields、Undo batch。

行为：

- 选择多个曲目时切换为批量编辑模式，只显示相同值、混合值和可批量修改的字段。
- 只有发生变化的字段进入提交批次；未变化的字段不写回文件。
- 保存前不使用阻塞式审批对话框；保存后显示编辑批次摘要和 Undo 操作。
- 对不支持多值的格式显示格式限制，并在回读比对失败时给出具体字段与恢复提示。
- Inspector tab 关闭时保留未保存草稿，并在重新打开时提示恢复或丢弃；关闭应用前使用系统级离开确认。

### 5.3 Agent tab

**目标**：用自然语言查询或整理音乐库，同时让用户能看到模型、skill 和工具实际做了什么。

结构：

- 会话头部：会话标题、当前 provider/model、停止按钮、更多操作。
- 消息流：用户消息、助手文本增量、推理摘要（如果协议提供）、工具调用、工具结果、错误。
- 工具卡片：工具名称、参数摘要、运行状态、耗时、结果计数；默认折叠冗长 JSON。
- Composer：输入框、当前激活 skill、附件/上下文提示、Send；支持 `/skill-name`。
- 空状态：说明 Agent 能做什么，并给出三个与本地库相关的示例问题。

行为：

- 发送后立即显示用户消息和运行状态；模型文本按事件流逐步出现。
- 工具状态至少区分 queued、running、completed、failed、cancelled。
- 运行中的消息提供 Stop；取消后保留已经产生的历史，不伪造最终答案。
- 工具直接执行，不显示审批模式；任何写入工具完成后显示可撤销批次链接。
- Agent 的工具和错误文案可读化；内部工具名仅在工具卡片的次级信息中显示。
- 长会话接近上下文限制时显示压缩状态，不打断用户输入；压缩失败显示可恢复错误。

### 5.4 Queue tab 与 Tasks 页面

**Queue tab**显示当前播放队列与最近播放，支持排序、移除和清空。播放队列不与转码任务混用。

**Tasks 页面**显示导入、扫描和转码任务：

- 任务类型、当前阶段、进度、速度或剩余时间。
- 单文件错误与可继续的批量错误分开显示。
- 取消只取消任务，不删除原文件。
- 转码任务明确显示输出预设、目标目录和“不会覆盖原文件”。
- 任务完成后提供 Open folder、Play output、View report 等动作。

### 5.5 Albums 与 Artists 页面

属于 P1，但沿用同一工作台壳层：

- 主区域使用卡片/列表视图切换，不引入另一套视觉语言。
- 选中专辑或艺术家后，右侧 Inspector 显示聚合字段和曲目列表。
- Agent 与 Queue 仍在右侧工具区 tabs 中可用。

### 5.6 Import 与扫描状态

首次没有库目录时，Library 主区显示导入引导，而不是空白表格：

- `Add folder` 为主操作，支持拖入文件或文件夹。
- 明确说明默认原地引用，不复制或改动用户原文件。
- 扫描进行中显示当前目录、已处理数量、跳过数量和错误数量。
- 扫描结束显示报告：added、updated、missing、failed。
- 单个文件解析失败不阻塞其他文件；失败列表提供路径、原因和 Retry。

### 5.7 Settings

Settings 使用左侧分组导航，沿用 Index / Vermilion 但减少数据密度：

- General：语言、启动时恢复工作台、快捷键。
- Providers：provider、base URL、默认 model、Key 已配置状态与末四位。
- Skills：内置 skill、用户导入 skill、覆盖警告、导入/移除。
- MCP：远程 HTTP 服务器、连接状态、OAuth/Token 配置入口。
- Playback：默认音量、转码兜底、缓存。
- About：版本、TagLib、FFmpeg 与许可证信息。

敏感值只显示已配置和末四位，前端不接触完整 API Key；设置文案使用前端多语言资源，不由 Rust 返回界面文案。

## 6. 通用状态和错误设计

### 6.1 状态分类

每个数据区域至少定义 loading、empty、ready、stale、error、offline 六种状态。状态必须说明：发生了什么、用户能做什么、是否影响已有数据。

### 6.2 空状态

- 没有音乐库：`Add a folder to start building your library.`
- 没有搜索结果：显示当前搜索词与 Clear search，不使用“暂无数据”作为唯一说明。
- 没有 Agent 会话：显示三个真实可执行的库问题示例。
- 没有播放队列：说明如何从曲目表加入队列。

### 6.3 错误和撤销

- 错误消息使用具体动词和下一步，例如 `12 files could not be read. Review the report or retry those files.`
- 不使用无上下文的“Something went wrong”。
- 编辑批次完成后通过 toast、Inspector 状态和 Edit history 三处之一提供 Undo；toast 不作为唯一入口。
- UI 不提供删除文件的 Agent 工具；涉及不可逆文件操作的按钮不出现在 MVP。

## 7. 数据与前端边界

- UI 通过 Tauri 命令、Channel 事件和生成的 `tauri-specta` TypeScript 绑定访问 Rust `core`，不直接读取文件系统或 SQLite。
- `tracks`、`edit_batches`、`messages` 等实体是服务端事实来源；Query 缓存只负责界面读取与失效。
- Agent 事件在前端映射为自己的 `AgentEvent` 展示模型，不让组件依赖 rig 类型。
- 搜索、排序和筛选交给数据库；前端 Virtual 只负责可视窗口，不在客户端加载十万首曲目的完整数组。
- 所有界面文案进入 Paraglide 消息文件，默认英文，支持 `zh-CN`；日期、数字、时长使用当前 locale 的 `Intl` 格式化。

## 8. 可访问性与键盘操作

- 所有按钮、tabs、表格选择、关闭面板和拖动分隔线都能通过键盘操作。
- tabs 使用正确的 tablist、tab、tabpanel 语义，支持方向键切换与 Home/End。
- 侧栏收起后保留可访问名称；图标按钮必须有 tooltip 或 aria-label。
- 对话流新增内容不能强制夺取焦点；用户可选择“跟随最新消息”。
- 输入框、选中行、运行中任务和错误状态都有可见 focus ring。
- 颜色对比度、非颜色状态提示和 `prefers-reduced-motion` 按 WCAG 2.1 AA 实现。
- 最小目标触控尺寸按 32px 桌面控件处理；紧密表格仍提供不依赖精确点击的键盘路径。

## 9. 响应式边界

应用是桌面产品，不做移动端布局，但需要支持以下窗口范围：

- 1280px 以上：显示完整左栏、Library、右侧工具区和底部播放器。
- 1024–1279px：左栏可收起；右侧工具区保持最小宽度，必要时切换为 overlay。
- 小于 1024px：默认收起左栏，主区域和右侧工具区通过 tabs/overlay 轮换；不能让表格出现无法水平滚动的截断。

## 10. 实现分期

### 第一阶段：壳层与 Library

- Tauri + Vite + React 路由壳层。
- Index / Vermilion tokens、应用栏、左侧导航、区域 tabs、底部播放器占位。
- Library header、搜索、表格、选择和空/加载/错误状态。
- 右侧 Agent 的静态消息流与 Inspector/Queue tabs 占位。

### 第二阶段：真实数据与编辑

- 连接 `core` 查询命令和事件流。
- Inspector 单曲与批量编辑、封面状态、保存批次和撤销。
- Import/scan report、Tasks 页面、Queue tab。

### 第三阶段：Agent 与配置

- 流式 Agent 事件、工具卡片、skill 激活、会话恢复和取消。
- Providers、Skills、MCP、Playback、语言设置。
- 多语言资源、快捷键、可访问性和长列表性能验证。

## 11. 验收标准

1. 首次打开后，用户能在 Library 中看到搜索、导入入口、曲目列表和播放控制。
2. 右侧 Agent、Inspector、Queue 可以通过同一区域 tabs 切换，切换不会改变 Library 的选择和滚动位置。
3. 用户可以关闭和重新打开 tab，布局、tab 顺序和面板尺寸在重启后恢复。
4. 选中曲目后可以查看常用字段、技术参数、封面和全部标签；保存只提交实际变化字段。
5. Agent 的文本流、工具执行状态、错误、取消和撤销批次均有明确可见状态。
6. 大表格使用虚拟滚动，搜索和排序不会依赖客户端持有完整音乐库。
7. 关键空状态、失败状态和恢复路径都可操作，单文件失败不会阻塞批量导入。
8. 英文默认可用，`zh-CN` 可切换；时间、数字、时长按当前语言格式化。
9. 键盘可完成核心路径，焦点可见，状态不只用颜色表达，并尊重减少动效设置。
10. 视觉上保持 Index / Vermilion 的中性纸张与墨色层级、深蓝主操作、朱红复核和金色播放标记；light/dark 使用对应语义令牌，不回退为通用渐变卡片布局。

## 12. 明确不做

- 任意位置拖拽的自由画布式布局。
- 移动端页面和云同步。
- Agent 权限审批模式或删除文件工具。
- 让前端直接读取本地文件、SQLite 或系统钥匙串。
- 用一套通用圆角卡片替代曲目表、工具卡片和编辑表单之间的层级差异。
