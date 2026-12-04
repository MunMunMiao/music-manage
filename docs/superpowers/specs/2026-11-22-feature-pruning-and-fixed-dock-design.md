# Design Spec: Full-Stack Removal of Queue, Edit History & Tasks + Fixed `[属性, AI]` Right Dock

**Date:** 2026-11-22
**Branch:** `master` (in-place)
**Status:** Draft awaiting user sign-off

## 1. Goals & Explicit Requirements

Remove unused complexity across **both Rust/Tauri IPC backend and React frontend**, and simplify the Right Dock chrome:

1. **Remove Queue (队列) end-to-end:**
   - Remove `queue_get`, `queue_set`, `QueueState` wire type, `crates/app/src/queue.rs`, Tauri commands, TS client/hooks/fixtures, `QueuePanel`, `queue-writer.ts`, `GlobalPlayer` queue button & count badge, `TrackContextMenu` "Add to queue", `⌘3` shortcut, and `CommandPalette` queue entries.
   - Keep pure in-memory audition playback in `GlobalPlayer` / `playerStore` (play selected track + Previous/Next stepping through the current worklist track list in memory; zero backend queue persistence).
   - Maintain SQLite DB backward-compatibility so existing `music-manage.db` files open cleanly without migration failures.

2. **Remove Edit History (编辑历史) end-to-end:**
   - Remove `batches_list`, `batch_get`, `EditBatch`, `EditBatchSummary`, `EditBatchTrack`, `BatchFieldDiff` from Rust (`crates/api`, `crates/app`, `src-tauri`), TS client/hooks/fixtures, and IPC contract.
   - Remove `HistoryDialog` (`src/components/history/*`), `history-dialog-store.ts`, Left Rail "Edit history" button, `CommandPalette` "Edit history" item, and `"View history"` links on Inspector / AI write cards.
   - **Undo policy (`undo_batch`):** Retain single-step `undo_batch` (and AI tool `undo_edit`) solely as an immediate safety rollback on the most recent edit toast/card (without any History browser UI or `batches_list`/`batch_get` API) — *or remove `undo_batch` as well if the user prefers zero batch-undo machinery*.

3. **Remove Tasks (任务) end-to-end & Replace with Direct Async Operation Results:**
   - Delete Task IPC commands, types, and event:
     - Commands: `tasks_list`, `task_get`, `task_cancel`, `task_retry`, `task_reveal_output`, `file_organize_revert`.
     - Event: `mm:task-event` (`TaskEventEmit`, `TaskEvent`, `TaskEventKind`).
     - Types: `Task`, `TaskId`, `TaskKind`, `TaskStatus`, `TaskPhase`, `TaskProgress`, `TaskSummary`, `TaskReport`, `MovedPath`.
     - Rust module: delete `crates/app/src/tasks/` (`TaskRegistry` state machine, retry/cancel queues, event throttling) and `src-tauri/src/commands/tasks.rs`; delete AI tool `list_jobs` (`crates/tools/src/tools/jobs.rs`).
     - Frontend: delete `src/components/tasks/*`, `task-banner.tsx`, `task-status.tsx`, `task-report-dialog.tsx`, `use-task-activity.ts`, `task-handoff.ts`, Left Rail "Tasks" button + active/failed task badges, and `CommandPalette` "Tasks" entry.
   - Replace task-returning commands with **direct async execution** (blocking disk/TagLib/ffmpeg work runs on `spawn_blocking` / existing ffmpeg concurrency permits, serialized by `WriteGate`, still emitting `mm:library-changed` on completion, returning structured immediate results):
     - `worklist_add_paths(worklist_id, paths) -> ImportResult` (`added`, `updated`, `skipped`, `missing`, `failed`, `errors: Vec<FileError>`)
     - `worklist_refresh(worklist_id) -> ImportResult`
     - `library_import_paths(paths) -> ImportResult`
     - `library_rescan(root_ids) -> ImportResult`
     - `file_organize_apply(worklist_id, request) -> OrganizeResult` (`moved`, `skipped`, `failed`, `errors: Vec<FileError>`)
     - `transcode_start(request) -> TranscodeResult` (`succeeded`, `failed`, `output_dir`, `outputs`, `errors: Vec<FileError>`) — moved alongside `presets_list` into `src-tauri/src/commands/playback.rs` (or `media.rs`).
   - Update AI tools `import_paths` & `transcode` to invoke the direct services and return immediate structured outcomes (`added`/`updated`/`failed`, `succeeded`/`failed`/`outputs`).
   - Frontend dialogs (`OrganizeFilesDialog`, `TranscodeDialog`, `LibraryHeader` Refresh / Add Files / Folder drop) show clear inline pending states while awaiting the command and surface immediate success / partial-failure toasts (no task handoff or Tasks dialog links).

4. **Right Dock Simplification & Fixed `[属性, AI]` Tabs:**
   - **Header controls:**
     - **Remove** the Expand width (`⤢` / `Maximize2Icon` / `Minimize2Icon`) button, `dockExpanded` / `toggleDockExpanded` / `data-dock-expanded` state, and `CommandPalette` "Expand right dock" action.
     - **Remove** the Close tab (`×` / `XIcon`) button, `closeDockTab` / `openDockTab` / `closedTabs`, and the empty `"No panels open"` state.
     - **Keep** the Collapse/Expand Right Dock button (`PanelRightCloseIcon`, `⌘J`, and inline reopen button in `LibraryHeader` Row 1 when collapsed).
   - **Fixed, non-closable, non-reorderable tabs:**
     - `DockTabId = "inspector" | "agent"` (both `crates/api/src/types.rs` and `src/app/page-registry.ts`), fixed order **`["inspector", "agent"]`**.
     - Display names:
       - `zh-CN`: **`属性`**（原“检查器”）、**`AI`**（原“Agent”）
       - `en`: **`Properties`**（formerly "Inspector"）、**`AI`**（formerly "Agent"）
     - Align secondary user-visible copy across Shell, Dock, Player, Command Palette, and Settings shortcuts (`⌘1` 属性 / Properties, `⌘2` AI, `⌘J` 切换右侧栏; remove `⌘3`).
     - Default active tab: **`"inspector"` (`属性` / `Properties`)**.
     - `PanelTabs`: remove `Alt+Arrow` tab reordering (`onMove`); keep standard WAI-ARIA `ArrowLeft`/`ArrowRight`/`Home`/`End` tab selection.
     - **Backward-compatible settings/localStorage migration:** tolerate legacy stored `dockTabs` (`["agent", "inspector", "queue"]`), `closedTabs`, or `selectedDockTab: "queue" | "context"` cleanly in both Rust (`crates/app/src/settings.rs`) and TS (`src/app/layout-state.ts`), normalizing to `["inspector", "agent"]`, `closedTabs: []`, and defaulting invalid selections to `"inspector"`.

## 2. Architecture & Error/Lifecycle Guarantees

- **Write serialization preserved:** `WriteGate` (`crates/app/src/write_gate.rs`) continues preventing concurrent import/refresh/organize/tag-edit conflicts (returning `busy` if another write is active).
- **Clean shutdown preserved:** `App::shutdown()` cancels the shared cancellation token so any in-flight direct import/organize/transcode operation aborts cleanly within the shutdown deadline.
- **No regressions on walkthrough hardening:**
  - Offline 3-day auto-purging JSONL logging & Diagnostics ZIP export remain 100% intact.
  - Zero rubber-band overscroll bounce (macOS `WKWebView` + CSS `overflow: clip` / `overscroll-behavior`) remains 100% intact.
  - Uncapped Right Dock dragging (`320..4096px`, 3-pane minimums `180 / 420 / 320px`) & harmonized `48px` top bars remain 100% intact.
  - Zero raw colors, WCAG 2.1 AA contrast, `>= 32px` hit targets, and 100% `en`/`zh-CN` i18n parity with 0 dead keys.

## 3. Task Breakdown Overview

1. **Task 1 (Rust Core & IPC Contract):** Remove Queue, Edit History reads (`batches_list`/`batch_get`), Task Registry, and `mm:task-event` across `crates/api`, `crates/app`, `crates/tools`; introduce direct `ImportResult`, `OrganizeResult`, `TranscodeResult`; narrow `DockTabId` to `["inspector", "agent"]` with legacy deserialization fallback; update IPC contract doc & Rust tests.
2. **Task 2 (Tauri Shell, Bindings & TS API/Fixture Layer):** Remove deleted Tauri commands/events from `src-tauri`, regenerate `bindings.ts`, update `client.ts`, `tauri-api.ts`, `hooks.ts`, and `fixture/*`, update `src-tauri` & `tests/api/` suites.
3. **Task 3 (Frontend Shell, Right Dock `[属性, AI]`, Player & Dialogs):** Delete Queue/History/Tasks UI components & stores; lock Right Dock to fixed `[属性, AI]` tabs (default `属性`, `⌘1`/`⌘2`, no Expand/Close buttons, keep Collapse); simplify `GlobalPlayer`/`playerStore` (in-memory auditioning without Queue), `WorklistsRail`, `LibraryPage`, `OrganizeFilesDialog`, `TranscodeDialog`, `CommandPalette`, and `Settings`; update `en`/`zh-CN` catalogs (0 dead keys).
4. **Task 4 (TDD Constraints, Test Alignment, Full-Stack Verification & macOS Release Build):** Add TDD constraints asserting fixed `[属性, AI]` dock tabs, absence of Expand/Close/Queue/History/Tasks controls, and clean `en`/`zh-CN` copy; run full Vitest, Rust workspace, `src-tauri`, `clippy -D warnings`, and rebuild/relaunch Release `Music Manage.app`.
