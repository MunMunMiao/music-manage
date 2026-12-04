# Music Manage 全局重设计实施计划总览

> **For agentic workers:** REQUIRED SUB-SKILL: Use `superpowers:subagent-driven-development` (recommended) or `superpowers:executing-plans` to implement each sub-plan sequentially task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 按全量重设计规格一次性将 Music Manage 重构为「原生桌面融合感 · 纯左中右三区 · 纯多工作列表 = 独立 AI Agent 项目」的专业本地音乐管理工作台，含全部进阶管理能力（CUE 分轨、批量规则与 Diff 预览、模板整理文件、去重清理、自定义可扩展列宽、内嵌 LRC 歌词、宽幅弹窗家族）。

**Architecture:** 为保持每个实施阶段独立可测、评审边界清晰且不破坏仓库内置的 IPC 契约校验与无障碍测试基线，全量实施按依赖顺序拆分为 6 份独立子计划：先落地 Rust 数据层、安全边界与 IPC 契约（Plan 01）及 AI Agent 项目级严格隔离（Plan 02），再重构前端原生视觉与三区壳层/工作列表侧栏（Plan 03）、主曲目表与批量编辑工作台（Plan 04）、通顶右侧三面板与左中试听底栏（Plan 05），最后交付全部宽幅维护/进阶工具弹窗、⌘K 命令面板及全量无障碍/双语验收（Plan 06）。

**Tech Stack:** Rust 1.97.1, SeaORM 2.0.4 (SQLite + FTS5), TagLib 2.3.2, FFmpeg 9.0.2, Tauri 2.12 + `tauri-specta`, React 19, Vite 8, Tailwind CSS 4, Base UI / shadcn 4, TanStack Router / Query / Table v9 / Virtual / Form, Paraglide JS 3.2 (`en`, `zh-CN`), Vitest 5 + Testing Library + `axe-core`, `oxlint` / `oxfmt`.

**Spec:** [docs/superpowers/specs/2026-11-21-music-manage-ui-redesign-design.md](../specs/2026-11-21-music-manage-ui-redesign-design.md)

## 执行顺序与子计划清单

| 顺序 | 子计划 | 负责子系统 | 独立验收门禁 |
|---|---|---|---|
| 01 | [01-core-worklists-and-security.md](2026-11-21-ui-redesign-01-core-worklists-and-security.md) | Rust `mm-core`/`mm-api`/`mm-edit`/`mm-media`/`mm-app`/`src-tauri` 数据迁移、多工作列表、CUE 分轨、安全边界、`cover_hash`、批量规则、文件整理、去重与 TS API/Fixture | `cargo test -p mm-core -p mm-api -p mm-edit -p mm-app` + `cargo test --manifest-path src-tauri/Cargo.toml` + `npm run typecheck` |
| 02 | [02-agent-project-isolation.md](2026-11-21-ui-redesign-02-agent-project-isolation.md) | `mm-session`、`mm-tools`（14 个内置工具）与 `mm-app::agent_run` 的工作列表项目级严格隔离 | `cargo test -p mm-session -p mm-tools -p mm-app` |
| 03 | [03-design-system-shell-and-worklists-rail.md](2026-11-21-ui-redesign-03-design-system-shell-and-worklists-rail.md) | Native Sea / Frosted Glass 令牌与对比度测试、macOS Overlay 标题栏、无顶栏三区网格与 `< 1080px` 覆层、纯多工作列表侧栏 | `npm run check && npm test`（令牌/对比度/断点/壳层/侧栏全绿） |
| 04 | [04-worklist-table-inline-and-batch-edit.md](2026-11-21-ui-redesign-04-worklist-table-inline-and-batch-edit.md) | 两层表头、`52px` 虚拟表、显式健康与完整技术参数、扩展列与拖宽、单曲直编/多选锁定、右键菜单与宽幅 `BatchEditDialog` | `npm run check && npm test`（曲库表/直编/批量工作台全绿） |
| 05 | [05-right-dock-and-audition-player.md](2026-11-21-ui-redesign-05-right-dock-and-audition-player.md) | 通顶右侧检查器（4 分段含 LRC 歌词）、项目隔离 Agent 面板、队列面板与左中 `56px` 试听底栏 | `npm run check && npm test`（检查器/Agent/队列/播放器全绿） |
| 06 | [06-wide-dialogs-command-palette-and-a11y.md](2026-11-21-ui-redesign-06-wide-dialogs-command-palette-and-a11y.md) | 宽幅任务/双栏编辑历史/6 分区设置/模板整理/去重弹窗、`⌘K` 命令面板、快捷键、Paraglide 双语与全量 WCAG AA / Forced Colors 验收 | `npm run check && npm test && npm run build` + 全量 Rust 回归 |
