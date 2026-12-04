# Implementation Plan: Full-Stack Removal of Queue, Edit History & Tasks + Fixed `[属性, AI]` Right Dock

> **For agentic workers:** REQUIRED SUB-SKILL: Use `superpowers:subagent-driven-development` to implement this plan task-by-task with strict TDD (RED → GREEN → REFACTOR) and independent per-task review.

**Goal:** Cleanly delete Queue, Edit History, and Tasks across Rust (`crates/api`, `crates/app`, `crates/tools`), Tauri (`src-tauri`), and Frontend (`src/`), replace task-returning operations with direct async results (`ImportResult`, `OrganizeResult`, `TranscodeResult`), and lock the Right Dock to fixed non-closable `[属性, AI]` (`[Properties, AI]`) tabs with only the Collapse button (removing Expand and Close buttons).

**Spec:** [docs/superpowers/specs/2026-11-22-feature-pruning-and-fixed-dock-design.md](../specs/2026-11-22-feature-pruning-and-fixed-dock-design.md)

**Branch:** `master` (in-place per user preference; implementer model `gemini-4-hydrogen-xhigh`).

---

### Task 1: Rust Core, AI Tools & IPC Wire Types Refactor (`crates/api`, `crates/app`, `crates/tools`)

**Files:**
- Modify: `docs/superpowers/specs/2026-11-15-ipc-contract.md`
- Modify: `crates/api/src/types.rs`, `src/lib/api/types.ts` (via `npm run gen:api-types`)
- Delete: `crates/app/src/queue.rs`, `crates/app/src/tasks/` (extract pure import/scan execution into `crates/app/src/import.rs`)
- Delete: `crates/tools/src/tools/jobs.rs`
- Modify: `crates/app/src/lib.rs`, `crates/app/src/app.rs`, `crates/app/src/host.rs`, `crates/app/src/settings.rs`, `crates/app/src/worklists.rs`, `crates/app/src/organize.rs`, `crates/app/src/edit/commands.rs`, `crates/app/src/edit/batches.rs`, `crates/app/src/transcode/{mod,commands,service,worker}.rs`, `crates/app/src/diagnostics.rs`
- Modify: `crates/tools/src/{lib,context,services,prompt}.rs`, `crates/tools/src/tools/{mod,import,transcode}.rs`
- Update/Prune Tests: `crates/api/tests/*`, `crates/app/tests/*`, `crates/tools/tests/*`

**Requirements:**
1. Remove `QueueState`, `EditBatch`, `EditBatchSummary`, `EditBatchTrack`, `BatchFieldDiff`, `Task`, `TaskId`, `TaskKind`, `TaskStatus`, `TaskPhase`, `TaskProgress`, `TaskSummary`, `TaskReport`, `TaskEvent`, `TaskEventKind`, `MovedPath` from `crates/api/src/types.rs`; remove `AppEvent::Task` from `crates/app/src/host.rs`.
2. Add direct operation result DTOs in `crates/api/src/types.rs`:
   - `ImportResult { added: u32, updated: u32, skipped: u32, missing: u32, failed: u32, errors: Vec<FileError> }`
   - `OrganizeResult { moved: u32, skipped: u32, failed: u32, errors: Vec<FileError> }`
   - `TranscodeResult { succeeded: u32, failed: u32, output_dir: Option<String>, outputs: Vec<String>, errors: Vec<FileError> }`
3. Narrow `DockTabId` to `Inspector | Agent` (default `dock_tabs: [Inspector, Agent]`, `selected_dock_tab: Some(Inspector)`, `closed_tabs: []`), while tolerating legacy persisted `"queue"` / `"context"` / `"tasks"` JSON values cleanly in `crates/app/src/settings.rs`!
4. Convert `library_import_paths`, `library_rescan`, `worklist_add_paths`, `worklist_refresh`, `file_organize_apply`, and `transcode_start` to direct async operations serialized with `WriteGate` (for library writes) / ffmpeg permits (for transcode), respecting shutdown cancellation and emitting `LibraryChanged` on completion.
5. Delete `queue_get`, `queue_set`, `batches_list`, `batch_get`, `tasks_list`, `task_get`, `task_cancel`, `task_retry`, `task_reveal_output`, `file_organize_revert`, and AI tool `list_jobs`.
6. Ensure `cargo test --workspace` and `cargo clippy --workspace --all-targets -- -D warnings` pass with 0 failures and 0 warnings.

---

### Task 2: Tauri Shell Commands/Events, Regenerated `bindings.ts` & TS API/Fixture Layer

**Files:**
- Delete: `src-tauri/src/commands/tasks.rs`
- Modify: `src-tauri/src/commands/{mod,edit,library,playback,worklists}.rs`, `src-tauri/src/{events,host,lib,live_media}.rs`
- Update: `src-tauri/tests/*` (`contract_surface.rs`, `bindings_equivalence.rs`, `adversarial_bindings.rs`, etc.)
- Regenerate: `src/lib/api/bindings.ts`
- Modify: `src/lib/api/{client,tauri-api,hooks}.ts`, `src/lib/api/fixture/{index,edit,library,playback,settings,worklists}.ts` (delete `fixture/tasks.ts` if separate)
- Update: `tests/api/*`

**Requirements:**
1. Remove deleted commands (`queue_get`, `queue_set`, `batches_list`, `batch_get`, `tasks_list`, `task_get`, `task_cancel`, `task_retry`, `task_reveal_output`, `file_organize_revert`) and `TaskEventEmit` from `bindings_builder()` and `src-tauri/src/`. Move `presets_list` and `transcode_start` cleanly into `commands/playback.rs`.
2. Regenerate `src/lib/api/bindings.ts` and align `client.ts`, `tauri-api.ts`, `hooks.ts`, and `fixture/*` with direct `ImportResult`, `OrganizeResult`, `TranscodeResult` and fixed `[inspector, agent]` dock defaults.
3. Verify `npm run check` (or TS API checks), `npx vitest run --maxWorkers=2 tests/api/`, `cargo test --manifest-path src-tauri/Cargo.toml`, and `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings`.

---

### Task 3: Frontend Pruning (Queue, History, Tasks) & Fixed `[属性, AI]` Right Dock

**Files:**
- Delete:
  - `src/components/dock/queue-panel.tsx`, `src/components/dock/queue/*`, `src/lib/player/queue-writer.ts`
  - `src/components/history/*`, `src/app/stores/history-dialog-store.ts`
  - `src/components/tasks/*`, `src/components/library/{task-banner,task-status,task-report-dialog,use-task-activity}.tsx|.ts`, `src/app/stores/task-handoff.ts`
- Modify:
  - `src/app/{page-registry,layout-state,layout-store,app-shell,player-store}.ts|.tsx`, `src/app/stores/dialog-store.ts`, `src/lib/player-engine.ts`
  - `src/components/layout/{right-dock,panel-tabs,workspace-grid,worklists-rail,global-player,command-palette}.tsx`, `src/styles/workspace-grid.css`
  - `src/components/library/{library-header,track-context-menu,bulk-action-bar,organize-files-dialog,transcode-dialog}.tsx`, `src/components/pages/library-page.tsx`
  - `src/components/dock/inspector/{single-inspector,multi-inspector}.tsx`, `src/components/dock/agent/write-result-card.tsx`, `src/components/settings/general/general-section.tsx`
  - `messages/parts/*.{en,zh-CN}.json`

**Requirements:**
1. Right Dock (`right-dock.tsx`, `panel-tabs.tsx`, `layout-state.ts`, `workspace-grid.css`, `app-shell.tsx`):
   - Fixed non-closable, non-reorderable tabs: `["inspector", "agent"]`, labels `属性` / `AI` (`en`: `Properties` / `AI`), default `"inspector"`.
   - Remove Expand button (`⤢`), `dockExpanded` / `data-dock-expanded`, Close tab button (`×`), `closeDockTab` / `openDockTab` / `closedTabs`, and empty `"No panels open"` view.
   - Keep Collapse/Expand dock button (`PanelRightCloseIcon`), `⌘J`, and inline reopen button in `LibraryHeader` Row 1.
   - Update shortcuts: `⌘1` 属性 / Properties, `⌘2` AI, `⌘J` 切换右侧栏; remove `⌘3`.
2. Remove Queue UI & simplify `GlobalPlayer` / `playerStore` to pure in-memory track auditioning (no queue button/badge, no `Add to queue` context menu item, no backend `queue_get`/`queue_set`).
3. Remove Edit History UI (`HistoryDialog`, Left Rail button, `⌘K` item, `"View history"` links on Inspector & AI write cards) and Tasks UI (`TasksDialog`, Left Rail button & badges, `⌘K` item, task banners/reports); update `LibraryPage`, `WorklistsRail`, `OrganizeFilesDialog`, `TranscodeDialog`, and `CommandPalette` to handle direct `ImportResult` / `OrganizeResult` / `TranscodeResult` with clean pending states & toast feedback.
4. Update `en`/`zh-CN` copy (`检查器` -> `属性`, `Agent` -> `AI` where user-facing in dock/shell/shortcuts/player), remove all dead message keys for deleted features, run `npm run i18n:compile`, verify `tests/messages.test.ts` passes with 0 dead keys.

---

### Task 4: TDD Code Constraints, Test Suite Alignment, Full-Stack Verification & macOS Release Build

**Files:**
- Modify/Prune: `tests/shell/shell-stability-constraints.test.tsx`, `tests/app-shell.test.tsx`, `tests/layout/*`, `tests/player/*`, `tests/dock/*`, `tests/history/*`, `tests/tasks/*`, `tests/library/*`, `tests/settings/*`, `tests/acceptance/*`, `tests/a11y/*`

**Requirements:**
1. Add explicit TDD constraints in `tests/shell/shell-stability-constraints.test.tsx` asserting:
   - Right Dock tabs are strictly fixed `["inspector", "agent"]` (`属性` / `AI` in `zh-CN`, `Properties` / `AI` in `en`), default active `"inspector"`, non-closable (no Close button), non-expandable (no Expand button), while keeping the Collapse button.
   - No Queue, Edit History, or Tasks dialogs/buttons exist in `AppShell`, `WorklistsRail`, `GlobalPlayer`, or `CommandPalette`.
2. Remove obsolete test suites exclusively testing deleted Queue/History/Tasks features and align shared shell/a11y/acceptance tests.
3. Run FULL verification after final edit:
   - `npm run i18n:compile && npm run check && npm test && npm run build`
   - `NO_PROXY='127.0.0.1,localhost,::1,[::1]' no_proxy='127.0.0.1,localhost,::1,[::1]' cargo test --workspace`
   - `NO_PROXY='127.0.0.1,localhost,::1,[::1]' no_proxy='127.0.0.1,localhost,::1,[::1]' cargo test --manifest-path src-tauri/Cargo.toml`
   - `cargo clippy --workspace --all-targets -- -D warnings && cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings`
   - `git diff --check`
4. Rebuild and launch Release macOS `Music Manage.app` (and restore `src-tauri/Cargo.toml` immediately after `tauri build`).
