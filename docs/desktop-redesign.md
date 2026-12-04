# Music Manage 桌面版重新设计

> 版本：v2（2026-11-15）· 状态：草案 · 范围：Windows / macOS 桌面应用，替代现有 Go Web 服务
>
> v2 变更：标签库改为内嵌 TagLib 子模块；模型层改为自研的 AI SDK 风格 `ai` crate（已实现 OpenAI Responses）；Agent 核心自研；数据库改用 SeaORM；Web UI 推迟实现，界面默认英文、支持简体中文。
>
> v2.1 变更：Chat Completions 兼容与 Anthropic 协议均手写；Agent 加入会话层与上下文压缩；新增 `core` crate；TagLib 建议改为自写 C 包装（待确认）。AI 对话链路的实施计划见 [ai-agent-plan.md](ai-agent-plan.md)。
>
> v2.2 变更：协议先支持 Responses 与 Chat Completions 兼容（均已实现并在真实端点验证），Anthropic 推迟；不做审批与权限模式，不设运行步数和单批写入上限；新增 Skill 系统（内置与用户添加）；MCP 只支持远程 HTTP 与标准 OAuth；TagLib 确认自写 C 包装；Agent 框架在 rig 与自研之间待定。
>
> v2.3 变更：`crates/skills` 已实现（Agent Skills 规范，内置与用户 skill）；rig 的 Anthropic 协议链路已实测打通；新增内置工作流 skill 清单草案。
>
> v2.4 变更：Agent 框架采用 rig 0.46，封装在 `crates/agent`；仓库固定 Rust 1.97.1；三种协议（Responses、Chat Completions、Anthropic）下实测工具调用与 skill 激活。
>
> v2.5 变更：删除自写的 `ai` crate，模型协议全部由 rig 提供。

## 0. 决策摘要

| 领域 | 决策 | 关键理由 |
|---|---|---|
| 桌面壳 | Tauri 2.12 | 指定 Rust 原生 + Web GUI；使用系统 WebView，安装包小 |
| 标签读写 | 内嵌 TagLib 2.3.2（git 子模块），cmake 静态编译，经自写的 C 包装做 FFI | 已实测 10 种格式读写全部正确；自写包装补上毫秒时长、位深、编码名和 ID3v2 版本选择 |
| 模型层 | 由 rig 提供：OpenAI Responses、Chat Completions、Anthropic Messages 已接入并实测 | Rust 没有官方 OpenAI / Anthropic SDK |
| Agent 框架 | 采用 rig 0.46（精确锁定），封装在 `crates/agent` 内，对外只暴露自己的类型 | 三种协议下已实测工具与 skill；代价是版本变动快、最低 Rust 1.97.1 |
| 审批与上限 | 不做审批，工具直接执行；不限制运行步数和单批写入数量 | 安全靠撤销批次；不提供删除文件的工具 |
| Skill | 遵循 Agent Skills 规范，支持内置 skill 与用户添加的 skill | 渐进加载，需要时才注入完整说明 |
| MCP | 只支持远程 Streamable HTTP 与标准 OAuth（rmcp 3.10）；不支持本地进程 | 产品决定 |
| 存储 | SQLite + SeaORM 2.0.4（实体优先，自动同步表结构） | 不手写 SQL；只有 FTS5 全文索引需要几条原始语句 |
| 播放 | WebView `<audio>` + 自定义 `media:` 协议（支持 Range）+ ffmpeg 转 FLAC 兜底 | 两个 WebView 都能播 FLAC |
| ffmpeg | sidecar；自编 LGPL 纯音频精简版（ffmpeg + ffprobe），按架构分别打包 | macOS 没有可信的 LGPL 预编译版 |
| 账号方式 | 仅 API Key（可自定义 Base URL），密钥存系统钥匙串（keyring 4） | Anthropic 明确禁止第三方应用使用 Claude 订阅登录 |
| 前端 | React 19 + Vite 8 + Tailwind 4 + shadcn 4 + TanStack Router / Form / Query / Virtual / Table；Paraglide JS（纯 ESM，默认英文，支持简体中文） | 指定技术栈；推迟实现 |
| 工具 | 内置工具、skill 工具、MCP 工具进入同一个工具集合，由同一个 Agent 调度 | 一处定义 |

## 1. 从旧代码反推的需求

旧项目是 Go + Echo 的 HTTP 服务（`main.go`），通过 cgo 静态链接 TagLib 读取上传音频的标签，内嵌一个单页 HTML（`web/index.html`）。

| 旧实现的事实 | 反推出的需求 | 新版处理 |
|---|---|---|
| `MusicTag` 返回 title / artist / album / comment / genre / year / track | 常用字段是一等公民 | 数据库列 + 编辑表单的固定字段 |
| `Properties map[string][]string` 读取 TagLib 的全部属性，支持多值 | 需要看到并保留"全部标签"，字段可多值 | 每首曲目保存完整属性表（JSON）；详情页提供可编辑的"全部标签"视图 |
| duration / bitrate / samplerate / channels | 需要音频技术参数 | 同上，另加位深、编码、容器、文件大小 |
| 时长显示为 m:ss，码率 kbps，采样率 kHz，声道显示名称，空值显示"未设置" | 展示约定 | 前端沿用同样的格式化规则（文案进入多语言资源） |
| 拖拽或点选上传；扩展名白名单 mp3 / flac / ogg / m4a / wav / aiff | 拖入即解析，支持多种格式 | 拖入文件或文件夹即导入，白名单扩展（见 §6.1） |
| 单文件失败时返回明确错误 | 错误要可读，且不影响其他文件 | 导入按文件记录错误，结束时给出导入报告 |
| 上传后写临时文件，解析完删除 | 不改动用户文件 | 默认"原地引用"，只读不复制 |
| cgo 静态链接 TagLib 子模块，无运行时依赖 | 开箱即用；沿用 TagLib | 继续以子模块形式内嵌 TagLib 并静态链接；安装包内置 ffmpeg / ffprobe |
| `/health`、CORS、Docker、Linux 静态构建 | 服务端部署诉求 | 不再需要 |

旧版的缺口：只能读不能写，一次只能看一个文件，没有封面、播放和持久化。

## 2. 需求清单

### 2.1 MVP

1. **音乐库**：拖入或选择文件/文件夹导入；扫描库目录；增量重扫；文件消失时标记"缺失"；曲目表支持虚拟滚动（目标 10 万行）、排序、全文搜索、筛选、多选；详情面板显示常用字段、技术参数、封面、全部标签。
2. **标签编辑**：单曲与批量编辑（批量只提交改动过的字段）；任意键的增删改；封面查看、替换、移除、从其他曲目复制；每次编辑可撤销。
3. **播放**：播放/暂停、拖动进度、音量、播放队列；WebView 不支持的格式自动转码后播放。
4. **转码**：预设 MP3 / AAC / ALAC / FLAC / Opus / WAV；批量任务队列、进度、取消；保留标签与封面；从不覆盖原文件。
5. **AI Agent**：用户自带 API Key；支持 OpenAI Responses 与 Chat Completions 兼容端点；流式对话，显示推理摘要与工具调用；内置工具见 §7，直接执行，所有写入可撤销；会话保存在本地。
6. **Skill**：内置 skill 与用户导入的 skill；模型按需激活，用户也可以输入 `/skill-name` 手动激活。
7. **MCP**：添加远程 HTTP 服务器，支持标准 OAuth、静态 Token 和自定义请求头；其工具并入 Agent。
8. **多语言**：界面默认英文，支持简体中文，可在设置中切换。

### 2.2 P1

专辑/艺术家视图、监听库目录、疑似重复检测、按模板重命名/移动文件（先预览）、Agent 控制播放、撤销历史页、转码缓存容量上限、Chat Completions 厂商预设（DeepSeek、通义千问、Ollama 等）。

### 2.3 P2

把内置工具作为 MCP 服务暴露给外部客户端；CUE 分轨与 LRC 歌词；播放列表；自动更新；更多供应商（Gemini 原生等）。

### 2.4 非目标

Linux 版、移动端、云同步、内置账号体系、Claude.ai 订阅登录、删除文件的 Agent 工具、权限审批模式、本地进程方式的 MCP 服务器。

## 3. 技术选型与调研结论

### 3.1 版本基线（2026-11-15 查询 crates.io 与 npm）

Rust：

| crate | 版本 | 用途 | 状态 |
|---|---|---|---|
| reqwest | 0.13.5（rustls） | HTTP | rig 内部使用；MCP 接入时直接使用 |
| serde / serde_json | 1.0.229 / 1.0.154 | 序列化 | `agent`、`skills` 已使用 |
| futures | 0.3 | 流 | `agent` 已使用 |
| thiserror | 2.0.21 | 错误类型 | `agent`、`skills` 已使用 |
| tokio | 1.54.1 | 异步运行时 | `agent` 测试与示例已使用 |
| cmake | 0.1.58 | 构建 TagLib | 已在实验中验证 |
| sea-orm | 2.0.4（`sqlx-sqlite`、`runtime-tokio`、`schema-sync`、`entity-registry`） | ORM | 待接入 |
| tauri / tauri-build | 2.12.7 / 2.7.6 | 桌面壳 | 待接入 |
| tauri-plugin-dialog / tauri-plugin-shell / tauri-plugin-single-instance | 2.8.4 / 2.6.0 / 2.5.5 | 对话框、sidecar、单实例 | 待接入 |
| tauri-specta / specta / specta-typescript | 2.0.0-rc.29 / 2.0.0-rc.28 / 0.0.15 | 生成 TS 绑定（RC 版，精确锁定） | 待接入 |
| rmcp | 3.10.0 | MCP 客户端（精确锁定） | 待接入 |
| keyring | 4.2.0 | 系统钥匙串 | 待接入 |
| jsonschema / schemars | 0.61.2 / 1.2.3 | 工具入参校验与 Schema 生成 | 待接入 |
| tokio-util | — | `CancellationToken`（Agent 取消） | 待接入 |
| serde-saphyr | 2.1.1 | 解析 SKILL.md 的 YAML 头部 | `skills` 已使用 |
| rig-core / rig-agent | 0.46.0（精确锁定） | Agent 框架（最低 Rust 1.97.1） | `agent` 已使用；rig-memory、rig-rmcp 待接入 |

前端（推迟实现，版本供届时参考）：

| 包 | 版本 |
|---|---|
| react / react-dom | 19.3.1 |
| vite / @vitejs/plugin-react | 8.3.8 / 6.3.0 |
| typescript | 7.0.2（原生编译器；7.0 不再提供 JavaScript 编译器接口，所以 ESLint 加 typescript-eslint 无法在它上面运行，前端不使用它们） |
| oxlint / oxlint-tsgolint / oxfmt | 1.94.0 / 7.0.2007 / 0.79.0（检查含类型感知规则，格式化含导入排序与 Tailwind 类名排序；不使用 ESLint 与 Prettier） |
| tailwindcss / @tailwindcss/vite | 4.3.5 |
| shadcn（CLI） | 4.23.0 |
| @tanstack/react-router / @tanstack/router-plugin | 1.170.46 / 1.169.0 |
| @tanstack/react-form / react-query / react-virtual / react-table / react-store | 1.33.5 / 5.108.1 / 3.14.26 / 9.3.1 / 0.11.2 |
| @tauri-apps/api / @tauri-apps/cli / @tauri-apps/plugin-dialog | 2.12.5 / 2.12.6 / 2.8.4 |
| @inlang/paraglide-js | 3.2.2 |
| zod / streamdown | 4.6.7 / 2.7.1 |

### 3.2 标签读写：内嵌 TagLib（已实测）

**结论：可以内嵌，并且优于 lofty。** 仓库里的子模块是 TagLib 2.3.2（含 utfcpp），格式覆盖 MP3、FLAC、MP4/M4A、Ogg Vorbis/Opus/Speex、WAV、AIFF、APE、MPC、WavPack、ASF/WMA、DSF、DSDIFF、TrueAudio、Shorten、MOD/S3M/IT/XM。

实测方法：用 `cmake` crate 在 `build.rs` 中从子模块源码外构建静态库（`BUILD_SHARED_LIBS=OFF`、`BUILD_BINDINGS=ON`、`WITH_ZLIB=OFF`），Rust 手写 FFI 调用 C API；写入中文标题、两个艺术家、专辑、音轨 3/12、PNG 封面，回读后再用 ffmpeg 完整解码。构建过程不改动子模块目录。

| 格式 | TagLib | lofty 0.25.5（对照） |
|---|---|---|
| MP3 / FLAC / M4A（AAC、ALAC）/ Ogg Vorbis / Opus / WAV / AIFF | 全部正确 | 全部正确 |
| WavPack | 全部正确（多值、封面都保留） | 丢失第二个艺术家和封面 |
| WMA | 可读写；两个艺术家合并为一个字符串（ASF 的作者字段只存单值） | 无法解析 |

接入方式：

- **包装层（已确认）**：不链接自带的 tag_c，改为自写约 150–200 行的 C++ 包装，只导出需要的函数：打开文件（Windows 下转宽字符路径）、一次读出全部信息（属性表、毫秒时长、位深、编码名、图片清单）、写属性、写图片、按指定 ID3v2 版本保存、关闭、释放。原因：tag_c 缺少毫秒时长、位深、编码名、ID3v2.3/2.4 版本选择和读取精度档位；它有全局字符串状态；读一首歌需要多次往返调用。下面关于 tag_c 的条目已作废，仅作调研记录。已在实验工程中验证：C++ 侧可以读出毫秒时长、24 位位深，并区分 AAC 与 ALAC。
- **crate 划分**：单独的 `crates/taglib`，负责构建和 `unsafe` FFI，向上只暴露安全接口（读取属性表、音频参数、图片；写入属性表与图片）。C++ 构建因此只在这个 crate 里重编。
- **C API 范围**：
  - 属性：`taglib_property_keys` / `_get` / `_set` / `_set_append`。
  - 图片：`taglib_complex_property_get` / `_set`，键为 `PICTURE`，属性为 `data`、`mimeType`、`description`、`pictureType`。
  - 音频参数与保存：`taglib_file_audioproperties`、`taglib_file_save`。
- **注意事项**：
  - **字符串管理**：C API 默认把返回的字符串记在一个全局列表里，多线程并行扫描时不安全。启动时调用 `taglib_set_string_management_enabled(FALSE)`，只使用由调用方释放的属性 API。
  - **Windows 中文路径**：用 `taglib_file_new_wchar` 打开文件，不经过 UTF-8 窄字符路径。
  - **C API 的缺口**：时长只精确到秒，也拿不到位深和编码名。M2 增加一个几十行的 C++ 薄封装（同一个 crate 内由 cmake 一起编译），读取毫秒时长、`bitsPerSample` 和编码名。
  - `WITH_ZLIB=OFF`：避免 Windows 上的 zlib 依赖。代价是读不了压缩的 ID3v2 帧，这种帧很少见。
- **构建要求**：开发机与 CI 需要 CMake 和 C++ 编译器（macOS 用 clang，Windows 用 MSVC）。Windows 构建尚未验证。
- **许可证**：TagLib 为 LGPL-2.1 与 MPL-1.1 双许可，按 MPL 静态链接可行；需要随包附上许可证文本，并注明源码位置。
- **写入安全**：仍采用 §6.2 的"临时副本、回读比对、原子替换"流程。TagLib 的写入路径久经考验，但回读比对能发现格式本身存不下的字段，例如 WMA 的多值艺术家。

### 3.3 播放：WebView `<audio>` + 自定义协议 + ffmpeg 兜底

| 格式 | WKWebView（macOS 13+） | WebView2（Windows） |
|---|---|---|
| MP3 / AAC (M4A) / FLAC / WAV | 支持 | 支持 |
| ALAC | 支持 | 不支持 |
| AIFF | 支持 | 不支持 |
| Ogg Vorbis / Opus | 仅 macOS 15.4+ | 支持 |
| APE / WMA / DSF / DFF / WavPack | 不支持 | 不支持 |

- 前端先用 `audio.canPlayType(mime)` 判断；不能播放或报错时，改用转码地址，由 ffmpeg 转成 FLAC 临时文件后播放。
- 音频字节由自定义协议 `media:` 提供（`register_asynchronous_uri_scheme_protocol`），不用内置 asset 协议：
  - asset 协议每次最多返回 1000 KiB；WKWebView 遇到被截短的显式 Range 会放弃解析 MP4。
  - 自定义协议按曲目 ID 解析路径，前端无法读取任意文件。
- 协议细节：macOS 地址为 `media://localhost/track/{id}`，Windows 为 `http://media.localhost/track/{id}`；显式 Range 完整返回，开放式 Range 按 8 MiB 分块返回 206。
- 不做无缝播放。

### 3.4 ffmpeg 分发

- sidecar 打包：`bundle.externalBin = ["binaries/ffmpeg", "binaries/ffprobe"]`，每个目标一份带三元组后缀的文件；只在 Rust 侧启动。
- 自编 LGPL 纯音频精简版（估计每个二进制 3–8 MB）。配置草案：

```text
--disable-everything --disable-autodetect --disable-network --disable-doc --disable-ffplay --enable-small
--enable-libmp3lame --enable-libopus
--enable-protocol=file,pipe
--enable-demuxer=aac,aiff,ape,asf,dsf,iff,flac,matroska,mov,mp3,mpc,mpc8,ogg,shorten,tak,tta,w64,wav,wv
--enable-decoder=aac,alac,ape,dsd_lsbf,dsd_lsbf_planar,dsd_msbf,dsd_msbf_planar,flac,mp3,mp3float,mpc7,mpc8,opus,shorten,tak,tta,vorbis,wavpack,wmalossless,wmapro,wmav1,wmav2,pcm_s16le,pcm_s16be,pcm_s24le,pcm_s24be,pcm_s32le,pcm_f32le
--enable-encoder=aac,alac,flac,libmp3lame,libopus,pcm_s16le,pcm_s24le
--enable-muxer=flac,ipod,mp3,mp4,ogg,opus,wav,null
--enable-parser=aac,flac,mpegaudio,opus,vorbis
--enable-filter=aformat,anull,aresample,volume
```

- 实测（`scripts/build-ffmpeg`，FFmpeg 9.0.2、LAME 3.100、Opus 1.6.1）：上面的组件名在 FFmpeg 9.0.2 中全部存在，已按 §6.1 的导入白名单补上 tta 与 shorten；另加 `--disable-version3` 并静态链接依赖。macOS arm64 产物 ffmpeg 3.8 MB、ffprobe 3.6 MB，只链接系统库，八种转码预设与十余种源格式解码通过。FFmpeg 9.0.2 没有 DSDIFF（.dff）解复用器：.dff 只能由 TagLib 读取标签，无法回退到 ffprobe，也无法转码或播放，界面标为不可播放。目前正式 macOS 目标仅 Apple Silicon；Windows 正式 MSVC 工具链需单独验收。
- 许可证义务：不启用 GPL / nonfree；附 LGPL 全文与 LAME、libopus 声明；关于页注明使用 FFmpeg；提供源码与构建脚本。
- macOS 只提供 Apple Silicon（arm64）安装包，不提供 Intel 或 Universal 版本。

### 3.5 模型层：由 rig 提供

- **协议**：OpenAI Responses、OpenAI Chat Completions 兼容、Anthropic Messages，三种都已在真实端点实测工具往返。其他厂商（DeepSeek、Moonshot、Ollama、OpenRouter、Gemini 等）也由 rig 内置，接入时再逐个验证。
- **自定义地址**：OpenAI 系列用 `OpenAIConfig::with_base_url`，地址带 `/v1`；Anthropic 用 `AnthropicConfig::with_base_url`，地址不带 `/v1`。
- **限制**：rig 的 Anthropic 配置不能附加自定义请求头；遇到需要特殊请求头的代理时要另行处理。
- **历史**：曾自写 `ai` crate（仿 AI SDK 的统一接口，含 Responses 与 Chat Completions 兼容适配器），在真实端点验证通过；采用 rig 后已删除。

### 3.6 Agent 框架：rig（已采用）

- **版本**：rig-core / rig-agent 0.46.0，精确锁定；仓库用 `rust-toolchain.toml` 固定 Rust 1.97.1。
- **封装**：`crates/agent` 把 rig 关在内部，对外只有四样东西：
  - `ModelConfig`：协议（OpenAI Responses、Chat Completions、Anthropic）、地址、Key、模型、输出上限。
  - `Tool` trait：应用自己的工具，运行时注册，经 rig 的动态工具执行；工具返回的错误信息原样交给模型。
  - `AgentEvent`：文本增量、推理增量、工具开始、工具调用、工具结果、用量。
  - `Agent::run`：传入历史和用户输入，返回最终回答和本轮新增的消息；丢弃 future 即取消，历史保持不变。
- **不限轮数**：rig 默认只允许一次模型调用，`run` 每次显式设为不限；只读工具最多 8 个并发。
- **Skill**：`crates/skills` 的两个工具经同一套适配接入；以 `/skill-name` 开头的消息先注入该 skill。
- **验证**：6 个离线测试（使用 rig 的 mock 模型）。用聊天示例在三种协议下实测：模型会自行激活 skill、调用工具，并按 skill 规定的格式回答；`/skill` 手动激活也正常。
- **待接入**：会话存储（在 SeaORM 上实现 rig-memory 的存储接口）、MCP（rig-rmcp 加 rmcp 的 OAuth）、界面实时显示工具执行状态（需要 rig 的钩子）。
- **不做**：审批与权限模式、运行步数上限、单批写入上限。

### 3.7 MCP（只支持 HTTP 与 OAuth）

- **传输**：rmcp 3.10，Streamable HTTP。优先 2026-07-28 协议，旧服务器回退到 2025-11-25。不支持本地进程方式。
- **鉴权**：无鉴权、静态 Token 或自定义请求头、标准 OAuth 三种。OAuth 按 MCP 规范发现授权服务器，使用 PKCE S256 和 `resource` 参数，校验 `iss`。
- **客户端注册**：用户提供的预注册 client_id 优先；其次 Client ID Metadata Document（需要一个 HTTPS 托管地址）；最后动态注册。
- **回调**：本机回环地址，每次授权临时监听；用系统浏览器打开授权页面。
- **Token**：实现 rmcp 的 `CredentialStore` 存进系统钥匙串；到期前自动刷新；403 `insufficient_scope` 时由应用发起增加 scope 的重新授权。
- **工具**：名称映射为 `mcp__{server}__{tool}`，并入 Agent 的工具集合，直接执行。

详细设计见 [ai-agent-plan.md](ai-agent-plan.md) §6。

### 3.8 密钥

keyring 4.2，服务名 `music-manage`，账户名形如 `provider:<id>`、`mcp:<id>`。前端只能看到"已配置"和末四位。MCP 的 OAuth 凭据可能超过 Windows 凭据管理器单条 2560 字节的上限，超出时把数据加密存文件、只把密钥放进钥匙串。

不用 Stronghold：Tauri 维护者已表示不再推荐，并将在 v3 移除。

### 3.9 存储：SeaORM

- **选型**：SeaORM 2.0.4（2026-09），async，跑在 sqlx-sqlite 上，默认内置 SQLite，不依赖系统库。
- **建表**：开启 `schema-sync` 与 `entity-registry` 后，启动时调用 `db.get_schema_registry("<crate>::entity::*").sync(&db)`，按实体建表、补列、补唯一键。删列、改类型等破坏性变更用 sea-orm-migration 写迁移，同样不写 SQL 文件。
- **唯一约束**：必须声明在实体里。sync 会删除实体中未声明的 UNIQUE 索引；用原始 SQL 建的普通索引不受影响。
- **JSON 列**：直接用 `serde_json::Value`。
- **连接参数**：用 `ConnectOptions::map_sqlx_sqlite_opts` 打开 WAL，设置 `synchronous=NORMAL`、`busy_timeout=5s`、外键开启。
- **全文索引**：FTS5 虚表和三个同步触发器是唯一需要手写的 SQL，用 `execute_unprepared` 执行：

```sql
CREATE VIRTUAL TABLE IF NOT EXISTS tracks_fts USING fts5(
  title, artist, album, album_artist, genre, path,
  content='tracks', content_rowid='id', tokenize='trigram');
-- 另有 AFTER INSERT / DELETE / UPDATE 三个触发器同步 tracks_fts
```

- **SQLite 版本**：sqlx 0.9 把 libsqlite3-sys 限制在 0.38 以下，内置 SQLite 为 3.51.3。trigram 分词需要 3.34+，满足要求。同一构建里不能再出现 rusqlite 0.42；也不要引入 tauri-plugin-sql，它会再带进一套 sqlx。
- **中文搜索**：三个字及以上走 FTS5；两个字及以下走 `LIKE`。该行为已在 SQLite 3.54.1 上实测，3.51.3 上需要复测。
- **数据库位置**：应用数据目录。不能放在 `tauri dev` 监视的目录里，否则数据库一写入就会触发重启。
- **待实测**：已有 FTS5 表（含影子表）时再次执行 sync 是否正常；M2 第一步就做这个冒烟测试。备选方案是 Diesel 2.4（同步 API，迁移需要 SQL 文件，可与 SQLite 3.54.1 共存）。

### 3.10 前端与多语言（推迟实现）

- **技术栈**：Vite 8 + React 19 + Tailwind 4 + shadcn 4（Base UI）。TanStack Router 用文件路由和 hash history。TanStack Form + zod 做表单，TanStack Query 包装 tauri-specta 生成的命令。TanStack Table v9 + Virtual 做大表，排序与筛选交给 SQL。shadcn AI Elements 渲染对话。
- **macOS 最低版本 13**：Tailwind 4 要求 Safari 16.4+ 内核。
- **多语言**：Paraglide JS 3.2。
  - 消息文件为 `messages/en.json` 和 `messages/zh-CN.json`，编译成带类型的 `m.key()` 函数；缺失的键或参数会在编译期报错，未用到的消息会被摇树移除。
  - 基础语言为 `en`。
  - 首次启动时，系统语言以 `zh` 开头就用 `zh-CN`，否则用英文。用户的选择保存在应用设置里，通过 `setLocale` 切换。
  - 桌面应用不在 URL 中放语言。
  - 日期、数字、时长用当前语言的 `Intl` 格式化。
- **后端不返回界面文案**：Rust 返回错误码与参数，由前端翻译。
- **Agent 的语言**：工具描述与系统提示用英文，系统提示要求模型用用户的语言回复。

### 3.11 Skill 系统

- **规范**：Agent Skills（agentskills.io）。一个 skill 是一个目录，包含 `SKILL.md`：YAML 头部有 `name`、`description`，正文是 Markdown 指令；可附带 `references/`、`assets/`、`scripts/`。
- **来源**：内置 skill 编入二进制；用户 skill 放在应用数据目录的 `skills/` 下，通过"导入文件夹"添加。同名时用户 skill 覆盖内置 skill。
- **加载**：渐进加载。名称和描述放进 `activate_skill` 工具的描述；模型激活后才注入完整正文；资源文件用 `read_skill_file` 按需读取，路径限制在 skill 目录内。用户可在聊天中输入 `/skill-name` 手动激活。
- **限制**：应用不提供命令执行工具，`scripts/` 不会被执行。
- **YAML 解析**：serde-saphyr 2.1，宽松校验，问题记录为诊断信息而不阻止加载。
- **实现状态**：`crates/skills` 已实现，9 个测试通过。它不依赖任何 Agent 框架，对外提供工具描述、JSON Schema 和调用函数，接入 rig 或自研时只需一层薄适配。
- **内置 skill**：用来指导模型完成不同工作流，清单草案见 [ai-agent-plan.md](ai-agent-plan.md) §5.1。

详细设计见 [ai-agent-plan.md](ai-agent-plan.md) §5。

## 4. 架构与工作区结构

```text
┌──────────────────────── WebView（React，推迟实现） ────────────────────────┐
│ 路由页面 · Query 缓存 · 表格与表单 · 播放器 <audio> · Agent 面板 · i18n      │
└──────┬─────────────────┬───────────────────────┬──────────────────────────┘
       │ invoke 命令      │ Channel 事件流          │ media: 协议（Range）
┌──────▼─────────────────▼───────────────────────▼──────────────────────────┐
│ core：工具注册表 · library · session · mcp · media    src-tauri：commands    │
│        │                    │                       │                     │
│   crates/agent（rig）   crates/skills                       crates/taglib  │
└───────┬───────────────┬───────────────┬──────────────┬──────────┬────────┘
        │ HTTPS         │ stdio / HTTP  │ SeaORM       │ FFI      │ sidecar
   模型服务 API      MCP 服务器      SQLite 数据库   TagLib 静态库  ffmpeg / ffprobe
```

```text
/
├─ Cargo.toml              # Cargo workspace（已建立）
├─ .gitignore              # /target
├─ crates/
│  ├─ skills/              # 已实现：Agent Skills 的加载、激活与资源读取
│  ├─ agent/               # 已实现：rig 封装、工具适配、skill 接入、事件
│  ├─ taglib/              # 已实现（mm-taglib）：静态 TagLib、自写 C++ 包装、安全接口；全部 unsafe 在这里
│  ├─ core/                # 已实现（mm-core）：SeaORM 实体、FTS5、库查询与聚合；扫描与导入进行中
│  ├─ edit/                # 已实现（mm-edit）：文件级安全写标签与撤销
│  ├─ media/               # 已实现（mm-media）：ffprobe 与 ffmpeg 进程封装、转码、播放缓存、标签带入
│  ├─ mcp/                 # 已实现（mm-mcp）：远程 HTTP MCP 客户端、OAuth、密钥存储
│  ├─ api/                 # 进行中（mm-api）：契约里的 Rust 类型，由脚本从契约生成，用 TypeScript 编译器证明与前端类型一致
│  ├─ tools/               # 进行中（mm-tools）：把音乐库适配成 Agent 工具与系统提示
│  ├─ session/             # 进行中（mm-session）：会话与消息、有效历史、压缩
│  └─ app/                 # 待实现（mm-app）：把以上全部装配成应用服务（供应商、会话运行器、MCP 管理、编辑服务、任务注册表）；Tauri 命令只是它的薄封装，端到端测试不需要窗口
├─ src-tauri/              # 待实现：Tauri 外壳（命令、media 协议、窗口），依赖 core
├─ src/                    # 待实现：Web UI
├─ taglib/                 # git 子模块：TagLib 2.3.2
└─ scripts/build-ffmpeg/   # Apple Silicon 与 Windows x64 的 ffmpeg 构建脚本
```

"一套核心，三个入口"：UI 命令、内置 Agent 和（P2）MCP 服务端调用同一组核心函数，这组函数由 `mm-app` 提供。

## 5. 数据模型（以 SeaORM 实体实现）

| 实体 | 关键字段 | 说明 |
|---|---|---|
| `library_roots` | path（唯一）、added_at | 库目录 |
| `tracks` | path（唯一）、size、mtime、container、codec、duration_ms、bitrate、sample_rate、channels、bit_depth、title、artist、album、album_artist、genre、year、track_no、track_total、disc_no、disc_total、comment、has_cover、tags（JSON 完整属性表）、writable、missing、scan_error、added_at、updated_at | 约 26 列 |
| `tracks_fts` | title、artist、album、album_artist、genre、path | FTS5 虚表，原始 SQL 创建，触发器同步 |
| `edit_batches` | source（ui / agent / mcp）、summary、created_at、undone_at | 撤销批次 |
| `edit_items` | batch_id、track_id、before（JSON）、after（JSON）、before_cover_file | 撤销明细；原封面另存于应用数据目录 |
| `providers` | kind（openai_responses / anthropic / openai_compatible …）、name、base_url、default_model、options（JSON） | Key 在钥匙串 |
| `conversations` | provider_id、model、title、created_at | — |
| `messages` | conversation_id、role、message（rig 的 `Message` JSON）、created_at | 只追加 |
| `mcp_servers` | name（唯一）、transport、command、args（JSON）、url、enabled、tool_policy（JSON） | 秘密值在钥匙串 |
| `settings` | key、value（JSON） | 含界面语言 |

转码任务只放内存。

## 6. 关键流程

### 6.1 导入与扫描

1. 拖入或用对话框选择，调用 `import_paths(paths)`。
2. 遍历目录，按扩展名白名单过滤：mp3、flac、m4a、mp4、aac、ogg、oga、opus、wav、aif、aiff、ape、wv、mpc、wma、asf、dsf、dff、tak、tta、shn。
3. 路径、大小、修改时间都没变的文件跳过；其余用 TagLib 读取。TagLib 无法打开时，再用 ffprobe 读取，并标记为只读。
4. 并发数等于 CPU 核数，分批写入数据库，通过 Channel 推送进度。
5. 单个文件的错误写入 `scan_error`，结束时给出导入报告。

### 6.2 安全写入标签

```text
对每个文件：
  1. 复制到同目录的临时文件 .<文件名>.mm-tmp
  2. 用 TagLib 写入临时文件
  3. 回读临时文件，逐字段比对期望值，记录"未能保存的字段"
  4. 校验：时长与原文件相差不超过 50 ms，且 ffprobe 能打开
  5. 保存撤销信息：写入前的属性表；封面有变化时另存原图
  6. 原子替换：rename(临时文件, 原文件)
  7. 更新数据库，返回结果（包括未能保存的字段）
任一步失败：删除临时文件，原文件不动，报告错误
```

第 4 步用应用配置的 ffprobe 打开临时文件，写入和撤销恢复都一样。打不开则拒绝这次写入，错误是 `write-failed`（`stage = verify`），原文件不替换。ffprobe 的等待按文件大小封顶：至少 3 秒，每 256 KiB 再加 1 秒（慢于机械盘顺序读完整个文件）。超时或取消后仍未结束则杀掉子进程并回收，同样是 `write-failed`（`stage = verify`），不 rename。第 5 步在第 6 步的 rename 之前落盘：先写批次来源，再为该文件写入撤销记录（写入前的属性与文件状态；封面有变化时含原图）。记录先写到临时名，fsync 后再改名。撤销记录里的写入后大小和修改时间是 rename 前临时文件的状态，rename 会保留它们；对账不从现场文件改写这两项，因此崩溃之后别人改过的修改时间仍会被撤销拒绝。记录里若没有这两项，该文件仍进入批次，但撤销按 `changed-on-disk` 拒绝，除非现场文件的大小和修改时间恰好等于缺省值（空文件、纪元时间）。进程在任意时刻退出后，下次启动对账：文件仍是写入前的那一个则丢掉记录，文件已被替换则补上可撤销批次。因此要么原文件未改且没有撤销项，要么文件已改且可以撤销。取消进行中的写入时，已经开始且已经过了 ffprobe 的文件写完并进入该批次；取消标志出现两秒后仍未结束的 ffprobe 被杀掉且不 rename，两秒内结束的探针按正常校验处理；尚未开始的文件不动。

磁盘满仍用 `io-error`，调试文本含 “No space left on device”。只读卷用 `permission-denied`，调试文本含 “Read-only file system”。不新增错误码。

代价是每次写入都要整文件复制一次。数据安全优先；批量性能不可接受时，再评估是否改为原地写入。

### 6.3 播放

```text
选择曲目 → canPlayType(mime)
  ├ 可以播放 → <audio src=".../track/{id}"> ── 播放报错 ──┐
  └ 不能播放 ─────────────────────────────────────────────┤
                                <audio src=".../transcoded/{id}">
                                Rust：命中缓存直接返回；否则用 ffmpeg 转成 FLAC 后返回
```

### 6.4 转码

| 预设 | 编码器 | 关键参数 |
|---|---|---|
| MP3 320k / MP3 V0 | libmp3lame | `-b:a 320k` / `-q:a 0` |
| AAC 256k（.m4a） | aac | `-b:a 256k` |
| ALAC（.m4a） | alac | — |
| FLAC | flac | `-compression_level 8` |
| Opus 160k | libopus | `-b:a 160k` |
| WAV | pcm_s16le / pcm_s24le | 跟随源文件位深 |

1. `ffmpeg -i <源> -map 0:a <编码参数> -progress pipe:1 -nostats <临时输出>`，根据 `out_time_us` 计算进度。TagLib 读得了源文件时加 `-map_metadata -1`，让标签只由下一步写入，避免 ffmpeg 与 TagLib 各写一份（MP3 会出现两个备注）；读不了时用 `-map_metadata 0` 兜底。
2. 用 TagLib 把源文件的标签和封面写入输出的一份中间副本，回读比对，再换回临时输出；报告丢失与改变的字段。这一步失败不会让转码失败，只报告为跳过。
3. 以硬链接把临时输出发布到最终文件名（名字被占用时依次加 `(1)`、`(2)`），再删除临时名；文件系统不支持硬链接（exFAT、FAT、部分网络共享）时退回占位文件加重命名，此时崩溃可能留下零字节文件。最终名与源文件是否同一文件按文件身份判断，不比较路径字符串，因为 APFS 与 NTFS 不区分大小写。
4. 并行数为 CPU 核数的一半（至少 1）；取消时结束子进程并删除临时输出。

### 6.5 Agent 的一轮对话

```text
用户发送 → 追加 user 消息（以 /skill-name 开头时先注入该 skill）
循环：
  调用模型（工具 = 内置工具 + skill 工具 + MCP 工具），把增量转发给界面
  追加助手消息
  结束原因为 length 或出错：结束并报告
  没有工具调用：结束
  执行工具：只读工具可以并发，写工具逐个执行；入参不合法时返回错误结果给模型
  写工具生成撤销批次，结果中带批次 ID
  追加工具结果，进入下一轮
取消 → 丢弃模型流、中断工具，未执行的调用记为"已取消"
```

工具结果过长时截断并提示分页；接近上下文上限时裁剪旧工具结果或压缩。

## 7. Agent 工具

| 工具 | 作用 | 类型 | 阶段 |
|---|---|---|---|
| `library_overview` | 曲目数、格式分布、各字段的缺失数量 | 只读 | MVP |
| `search_tracks` | 文本搜索 + 字段条件 + 缺失字段 + 格式/码率/路径前缀；排序、分页 | 只读 | MVP |
| `get_tracks` | 按 ID 取完整信息 | 只读 | MVP |
| `list_values` | 某字段的去重值及数量 | 只读 | MVP |
| `list_jobs` | 转码任务状态 | 只读 | MVP |
| `import_paths` | 导入文件或文件夹 | 写库 | MVP |
| `remove_from_library` | 从库中移除记录，不删除文件 | 写库 | MVP |
| `update_tags` | 批量设置或清除字段（含任意键），可撤销 | 写文件 | MVP |
| `set_cover` | 设置、替换或移除封面，可撤销 | 写文件 | MVP |
| `undo_edit` | 撤销一次编辑批次 | 写文件 | MVP |
| `transcode` | 按预设转码，只生成新文件 | 新建文件 | MVP |
| `activate_skill` | 载入一个 skill 的完整说明 | 只读 | MVP |
| `read_skill_file` | 读取 skill 目录内的资源文件 | 只读 | MVP |
| `find_duplicates` | 疑似重复 | 只读 | P1 |
| `rename_files` | 按模板重命名或移动，先返回预览 | 移动文件 | P1 |
| `play` | 播放指定曲目 | 界面 | P1 |

- 工具的入参、出参、限制与系统提示以 [2026-11-15-agent-tools.md](superpowers/specs/2026-11-15-agent-tools.md) 为准：新增只读工具 `list_artist_variants`、`list_albums`、`album_tracks`（支撑艺术家规范化与专辑整理）；`update_tags` 与 `transcode` 的目标可以是 ID 列表，也可以是“查询加期望数量”，数量不符则不执行；`update_tags` 支持 `dry_run`。
- 不做审批，工具直接执行；只读与写入的区分只用于决定能否并发。
- 写工具只接受明确的曲目 ID，每次写入生成撤销批次。
- 不提供删除文件和执行命令的工具。
- MCP 工具同样直接执行，用于获取外部信息；对音乐库的修改走内置写工具。

## 8. 安全边界

- **Tauri 权限**：前端只获得自定义命令和 dialog 插件，不开放 fs 与 shell 插件。
- **CSP**：`default-src 'self'`；`media-src` 只允许 `media:`；`img-src` 允许 `media:` 与 `data:`。
- **文件访问**：前端只能按曲目 ID 访问音频和封面；带路径参数的命令在 Rust 中校验。
- **Agent 与 MCP**：标签、文件名、MCP 结果都视为不可信数据；写入可以撤销，且不提供删除文件的工具；渲染 Markdown 时禁止原始 HTML。
- **密钥**：只在 Rust 内读取，不写日志，不进入前端。
- **FFI**：TagLib 的 `unsafe` 代码集中在 `crates/taglib`，对外只暴露安全接口。

## 9. 打包与发布

- **macOS**：Apple Silicon（arm64）DMG，最低 macOS 13；签名并公证（含 sidecar，M7 前在 CI 验证）。
- **Windows**：x64 NSIS 安装包，内嵌 WebView2 引导程序；Authenticode 签名可选。
- **CI**：GitHub Actions 发布目标为 Apple Silicon 和 Windows x64。构建机需要 Rust、CMake、C++ 编译器（Windows 为 MSVC）。ffmpeg 由单独的工作流构建并缓存。
- **自有作品与第三方声明**：自有原创作品按 [CC0-1.0](../PUBLIC-DOMAIN.md) 贡献给公有领域。设置 → 关于和安装包提供 TagLib（MPL-1.1）、utfcpp、FFmpeg、LAME、libopus 的条款与对应源码说明。macOS 的 LAME 仅用于 MP3 编码；构建检查静态库和两份 sidecar，MP3 解码由 FFmpeg 提供。Windows 仍需分别核查，旧版二进制也不能沿用新 macOS 构建的结论，见[分发说明](ci.md)。

## 10. 测试策略

- **`skills`**（已实现）：加载、宽松解析、目录、激活、资源路径限制、安装与删除。
- **`agent`**（已实现）：用 rig 的 mock 模型测试工具往返、工具报错、skill 激活、`/skill` 注入、历史续接。
- **`taglib`**：测试时用 ffmpeg 生成各格式样本，不在仓库放二进制文件。覆盖读写、中文、多值、封面、回读比对，以及写入失败时原文件不变。
- **数据库**：SeaORM schema sync 与 FTS5 共存的冒烟测试；三个字和两个字的中文搜索测试。
- **media 协议**：Range 解析单元测试。
- **前端**：类型检查、Agent 事件 reducer 测试、两种语言的消息文件键一致（由 Paraglide 编译期保证）。
- **冒烟**：每个里程碑结束时在 macOS 和 Windows 上手工检查。

## 11. 里程碑与当前进度

AI 对话链路的阶段与状态见 [ai-agent-plan.md](ai-agent-plan.md) §7。全局顺序：

| 阶段 | 内容 | 状态 |
|---|---|---|
| A | 模型层：Responses 与 Chat Completions 兼容 | 已完成，真实端点验证 |
| B | Agent 框架：采用 rig，`crates/agent` | 已完成，三种协议实测 |
| C | `taglib` crate（自写 C 包装）+ 最小音乐库 | 待开始 |
| D | 内置工具 + 命令行聊天：第一个端到端里程碑 | 待开始 |
| E | Skill 系统 | 已接入 Agent 并实测；待编写内置 skill |
| F | 会话层 | 待开始 |
| G | MCP（HTTP + OAuth） | 待开始 |
| H | ffmpeg 构建脚本与转码工具 | 待开始 |
| I | Tauri 外壳、`media:` 协议与播放、Web UI（英文与简体中文） | 推迟 |
| J | Anthropic 原生协议 | 由 rig 提供，协议链路已实测；真实 Claude 后端待验证 |
| K | 签名、公证、许可证声明 | 待开始 |

## 12. 风险与待验证

| 风险 | 对策 |
|---|---|
| rig：每两三周一个破坏性版本，最低 Rust 版本随之提高 | 精确锁定版本；隔离在 `core` 的一个模块后；升级单独提交并用录制样本回归 |
| rig：跨版本的会话格式兼容不保证 | 会话存在自己的 SeaORM 存储中；升级前测试旧会话能否加载 |
| TagLib 在 Windows MSVC 上的 cmake 构建未验证 | 尽早在 Windows CI 上构建 `crates/taglib` |
| SeaORM schema sync 遇到 FTS5 影子表的行为未验证 | 第一步做冒烟测试；不行就改为手动迁移或换用 Diesel |
| sqlx 锁定 SQLite 3.51.3 | 已确认 FTS5 与 trigram 可用；中文搜索在 3.51.3 上复测 |
| 不做审批，模型可能误改大量文件 | 每次写入生成撤销批次，`undo_edit` 可撤销；不提供删除工具 |
| MCP 服务器只接受预注册客户端或 CIMD | 提供填写 client_id 的界面；评估是否托管 CIMD 文件 |
| Windows 凭据管理器单条 2560 字节上限 | 超出时加密存文件，只把密钥放进钥匙串 |
| WKWebView 对截短 Range 的处理 | 自定义协议完整返回显式 Range；用"M4A + 2 MB 封面"样本验证 |
| 带 sidecar 的 macOS 公证失败 | 尽早在 CI 验证 |
| TypeScript 7 与部分工具的兼容性 | 做前端时验证 |
| 提示注入（标签、文件名、MCP 结果） | 视为数据而非指令；写入可撤销；不提供删除工具 |

## 13. 待确认问题

1. **MCP 的 CIMD 托管**：是否准备一个 HTTPS 地址托管客户端元数据？
2. **订阅登录**：OpenAI 的 "Sign in with ChatGPT" 是否需要？Claude.ai 账号登录被 Anthropic 禁止。
3. **应用许可证**：开源还是闭源？
4. **签名账号**：是否有 Apple Developer 账号和 Windows 代码签名证书？
5. **导入方式**：默认"原地引用"。是否需要"复制到托管目录并按模板整理"？
6. **最低系统版本**：macOS 13 和 Windows 10 是否可以接受？
7. **旧代码处置**：见 §14。

## 14. 旧代码处置

仓库还没有任何提交：Go 源码、`web/`、Makefile、Dockerfile 都未纳入 git；taglib 子模块只在暂存区。本次新增的 `Cargo.toml`、`.gitignore`、`crates/`、`docs/` 同样未提交。建议：

1. 先把旧代码提交一次并打标签 `legacy-go`。
2. 再把新增内容另行提交。
3. 删除 `main.go`、`go.mod`、`go.sum`、`Makefile`、`Dockerfile`、`.dockerignore`、`API.md`、`web/` 和构建产物 `main`，重写 README。
4. 保留 taglib 子模块（新版继续使用）。

以上涉及提交和删除，确认后再执行。

## 附录：来源

- AI SDK：`@ai-sdk/provider` 4.0.38（`LanguageModelV4` 类型）、`@ai-sdk/openai` 4.0.118（Responses 实现）——npm 包源码
- OpenAI：`openai` 7.57.0 Node SDK（`resources/responses/responses.d.ts`）；Responses API 文档 https://platform.openai.com/docs/api-reference/responses
- pi-agent-core：https://github.com/earendil-works/pi （`packages/agent`）；yoagent：https://github.com/yologdev/yoagent ；rig：https://github.com/0xPlaygrounds/rig
- SeaORM 2.0：https://www.sea-ql.org/blog/2026-07-27-sea-orm-2.0/ ；Entity first：https://www.sea-ql.org/SeaORM/docs/generate-entity/entity-first/ ；Diesel 2.4：https://github.com/diesel-rs/diesel/releases/tag/v2.4.0
- TagLib：https://github.com/taglib/taglib （`bindings/c/tag_c.h`）
- Paraglide JS：https://github.com/opral/paraglide-js ；TanStack Router i18n：https://tanstack.com/router/latest/docs/guide/internationalization-i18n
- Tauri：sidecar https://v2.tauri.app/develop/sidecar/ ；Channel https://v2.tauri.app/develop/calling-frontend/ ；asset 协议实现 https://github.com/tauri-apps/tauri/blob/dev/crates/tauri/src/protocol/asset.rs
- WebView 格式支持：https://webkit.org/blog/16574/webkit-features-in-safari-18-4/ ；https://chromium.googlesource.com/chromium/src/+/main/media/base/mime_util_internal.cc
- FFmpeg：https://ffmpeg.org/legal.html ；https://github.com/BtbN/FFmpeg-Builds
- rmcp：https://github.com/modelcontextprotocol/rust-sdk ；keyring：https://github.com/open-source-cooperative/keyring-rs ；fix-path-env-rs：https://github.com/tauri-apps/fix-path-env-rs
- Anthropic 第三方登录政策：https://code.claude.com/docs/en/legal-and-compliance ；Sign in with ChatGPT：https://help.openai.com/en/articles/20001542-using-your-chatgpt-plan-in-other-apps-and-sites
