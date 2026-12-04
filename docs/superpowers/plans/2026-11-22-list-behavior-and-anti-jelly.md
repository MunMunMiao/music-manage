# Implementation Plan: Track List Simplification, Anti-Jelly Scroll, In-List Vertical Reorder & Direct File/Folder Listing

> **For agentic workers:** REQUIRED SUB-SKILL: Use `superpowers:subagent-driven-development` to implement this plan task-by-task with strict TDD (RED → GREEN → REFACTOR) and independent per-task review.

**Goal:** (1) Remove inline cell editing in `TrackTable`, (2) eliminate macOS jelly/rubber-band scroll bounce in all list scrollports (`overscroll-none`), (3) replace free-floating HTML5 track row drag with bounded in-list vertical-only reordering persisted via `worklist_tracks.position` (`worklist_reorder_tracks`), (4) remove worklist Refresh end-to-end (Rust + Tauri + Frontend), and (5) make Add Files / Add Folder directly open native OS pickers and simply list audio files into the active worklist.

**Spec:** [docs/superpowers/specs/2026-11-22-list-behavior-and-anti-jelly-design.md](../specs/2026-11-22-list-behavior-and-anti-jelly-design.md)

**Branch:** `master` (in-place; implementer model `gemini-4-hydrogen-xhigh`).

---

### Task 1: Backend & API Layer (`worklist_reorder_tracks`, Default Position Sort, Remove `worklist_refresh`, Direct `added` Count, macOS WebView Depth & TS API/Fixtures)

**Files:**
- Modify: `docs/superpowers/specs/2026-11-15-ipc-contract.md`
- Modify: `crates/core/src/library/query.rs`, `crates/core/src/library/worklists.rs`
- Modify: `crates/app/src/convert/query.rs`, `crates/app/src/worklists.rs`
- Modify: `src-tauri/src/commands/worklists.rs`, `src-tauri/src/commands/mod.rs`, `src-tauri/src/lib.rs`
- Regenerate: `src/lib/api/types.ts`, `src/lib/api/bindings.ts`
- Modify: `src/lib/api/{client,tauri-api,hooks}.ts`, `src/lib/api/fixture/{index,worklists,import,library}.ts`
- Update Tests: `crates/core/tests/*`, `crates/app/tests/*`, `src-tauri/tests/*`, `tests/api/*`

**Requirements:**
1. **Default Worklist Position Ordering (`crates/core/src/library/query.rs`, `crates/app/src/convert/query.rs`):**
   - Add `SortField::WorklistPosition` (internal to `mm-core`, used automatically when `worklist_id.is_some()` and `LibraryQuery.sort` is empty).
   - When `worklist_id = Some(wid)` and `query.sort.is_empty()`, join `worklist_tracks` (`wt.worklist_id = wid AND wt.track_id = tracks.id`) and order by `wt.position ASC, tracks.id ASC`.
   - Mirror the exact same default ordering in `src/lib/api/fixture/library.ts` (when `query.worklistId !== null && query.sort.length === 0`, preserve `worklist.trackIds` order!).
2. **`worklist_reorder_tracks` End-to-End:**
   - `Db::reorder_worklist_tracks(&self, worklist_id: i64, track_ids: &[i64], target_index: u32) -> Result<(), Error>`: atomic transaction validating worklist exists, all `track_ids` belong to `worklist_id`, removing them from the current ordered list, inserting them in their relative order at `target_index.min(remaining.len())`, and rewriting `position = 0, 1, 2, ...` cleanly.
   - `App::worklist_reorder_tracks(&self, worklist_id: WorklistId, track_ids: Vec<TrackId>, target_index: u32) -> Result<(), AppError>`: validates non-empty unique `track_ids`, calls `Db::reorder_worklist_tracks`, emits `LibraryChanged(Worklists)`.
   - Export `worklist_reorder_tracks` in `src-tauri/src/commands/worklists.rs`, `commands/mod.rs`, `bindings_builder()`, regenerate `bindings.ts`, wire `client.ts`, `tauri-api.ts`, `hooks.ts` (`useReorderWorklistTracks`), and `fixture/worklists.ts`.
3. **Remove `worklist_refresh` End-to-End:**
   - Delete `App::worklist_refresh` & `run_worklist_refresh` from `crates/app/src/worklists.rs`, remove `worklist_refresh` from `src-tauri/src/commands/worklists.rs`, `commands/mod.rs`, `bindings_builder()`, `bindings.ts`, `client.ts`, `tauri-api.ts`, `hooks.ts` (`useRefreshWorklist`), `fixture/worklists.ts`, `fixture/import.ts`.
4. **Accurate `added` Count in `worklist_add_paths`:**
   - When `worklist_add_paths` links tracks into `worklist_id`, ensure `ImportResult.added` reflects newly added tracks in that worklist (`totals.added.max(count_u32(linked))` or `count_u32(linked)` when `linked > 0`, while keeping `skipped` accurate for tracks already present in that worklist) in both `crates/app/src/worklists.rs` and `src/lib/api/fixture/import.ts`!
5. **macOS `harden_macos_webview` Depth (`src-tauri/src/lib.rs`):**
   - Increase `harden_scroll_subviews(wk, 4)` (from `2` to `4`) to ensure nested `NSScrollView`s have `NSScrollElasticity::None`.
6. **Verification:** `node scripts/gen-api-rust.mjs --check && node scripts/gen-api-types.mjs --check && NO_PROXY='127.0.0.1,localhost,::1,[::1]' no_proxy='127.0.0.1,localhost,::1,[::1]' cargo test --workspace && NO_PROXY='127.0.0.1,localhost,::1,[::1]' no_proxy='127.0.0.1,localhost,::1,[::1]' cargo test --manifest-path src-tauri/Cargo.toml && cargo clippy --workspace --all-targets -- -D warnings && cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings && npx vitest run --maxWorkers=2 tests/api/ && git diff --check`.

---

### Task 2: Frontend Track List Simplification, Anti-Jelly `overscroll-none`, Bounded Vertical-Only Track Reorder, Direct Pickers & i18n

**Files:**
- Delete: `src/components/library/inline-cell-editor.tsx` (move `validateInlineValue` to `src/components/library/batch-common-field.tsx` or `src/components/library/tag-validation.ts`)
- Modify: `src/lib/native-dialog.ts` (add `chooseNativeDirectoryOnce`)
- Modify: `src/components/library/track-table.tsx`, `src/components/library/library-header.tsx`, `src/components/library/import-guide.tsx`, `src/components/library/folder-picker.tsx`, `src/components/library/operation-results.ts`, `src/components/pages/library-page.tsx`
- Modify: `src/components/layout/worklists-rail.tsx` (ONLY remove Refresh menu item + switch `overscroll-contain` -> `overscroll-none`; keep WorklistsRail drag-and-drop unchanged per A2!)
- Modify: `src/components/layout/command-palette.tsx` (remove Refresh worklist command; use `chooseNativeDirectoryOnce` for Add folder)
- Modify: `src/components/layout/right-dock.tsx`, `src/components/dock/**`, `src/components/library/**`, `src/components/organize/**`, `src/components/duplicates/**`, `src/components/settings/**`, `src/styles/app.css` (switch `overscroll-contain` -> `overscroll-none` on all internal scrollports!)
- Modify: `messages/parts/library.{en,zh-CN}.json`, `messages/parts/shell.{en,zh-CN}.json`

**Requirements:**
1. **Remove Inline Editing in `TrackTable`:**
   - Delete `InlineCellEditor` and all inline-editing state/handlers/props from `TrackTable` (`src/components/library/track-table.tsx`) and `LibraryPage`; double-clicking any track cell plays the track cleanly.
2. **Eliminate Jelly Scroll (`overscroll-none`):**
   - Replace `overscroll-contain` with `overscroll-none` (`overscroll-behavior: none`) across `TrackTable` (`[data-testid="library-track-scroll"]`) and all internal scrollports so macOS `WKWebView` never renders local rubber-band/jelly bounce.
3. **Bounded Vertical-Only Pointer Drag Reorder in `TrackTable`:**
   - Remove HTML5 `draggable` & `onDragStart` (`TRACK_DRAG_MIME`) from `TrackTable` rows!
   - Implement smooth, bounded vertical-only pointer drag reordering strictly inside `[data-testid="library-track-scroll"]` (enabled when `sort.sort === null && !isFiltered`):
     - `>= 4px` vertical movement threshold before activating drag (preserving clicks, double-clicks, Play button, Shift/Cmd-select, context menu).
     - X-axis locked to `0`; visual indicator/ghost clamped strictly inside `[0, scrollEl.clientHeight]`; gentle edge auto-scroll; `Escape` cancels; `pointerup` commits via `useReorderWorklistTracks`.
     - Keyboard `Alt+ArrowUp` / `Alt+ArrowDown` reorders the focused/selected track(s) in manual order.
     - Keep `WorklistsRail` drag-and-drop unchanged per A2!
4. **Remove Refresh UI & Wire Direct Native Folder Picker + Clean Copy:**
   - Remove Refresh button (`LibraryHeader`), Refresh menu item (`WorklistsRail`), Refresh command (`CommandPalette`), `notifyRefreshResult` / `formatRefreshResultMessage`, and dead refresh i18n keys.
   - Add `chooseNativeDirectoryOnce()` in `src/lib/native-dialog.ts`; clicking `"添加文件夹"` in Tauri opens the native OS folder chooser directly and immediately reads & lists audio files in the current worklist (fallback `<FolderPicker>` only in non-Tauri browser/test runtime).
   - Simplify add-files/add-folder toasts and empty-state copy to direct file/folder listing copy (`en` & `zh-CN` 100% parity, 0 dead keys).
5. **Verification:** `npm run i18n:compile && npx vite build && npx oxlint src/ && npx oxfmt --check src/ messages/ && npx vitest run --maxWorkers=2 tests/messages.test.ts tests/messages/ tests/adversarial/messages-usage.test.ts tests/tokens/ tests/api/ && git diff --check`.

---

### Task 3: TDD Code Constraints, Test Alignment, Full-Stack Verification & Release Build Readiness

**Files:**
- Modify: `tests/shell/shell-stability-constraints.test.tsx`
- Delete obsolete inline-edit & refresh-only tests (e.g. `tests/library/inline-cell-edit.test.tsx` if exclusively inline-edit)
- Align: `tests/library/*`, `tests/shell/*`, `tests/layout/*`, `tests/acceptance/*`, `tests/a11y/*`, `tests/adversarial/*`

**Requirements:**
1. Add explicit TDD constraints in `tests/shell/shell-stability-constraints.test.tsx` verifying:
   - `TrackTable` rows have NO HTML5 `draggable` attribute and NO `InlineCellEditor` / inline editing on double-click (double-click auditions the track).
   - `TrackTable` scrollport (`[data-testid="library-track-scroll"]`) and internal scrollports use `overscroll-none` (NEVER `overscroll-contain`), blocking macOS jelly bounce.
   - Pointer vertical drag inside `TrackTable` clamps strictly within the list bounds, reorders tracks via `worklistReorderTracks`, cancels cleanly on `Escape`, and never escapes the list; `Alt+ArrowDown` / `Alt+ArrowUp` reorders via keyboard.
   - ZERO Refresh buttons/menu items/commands exist in `LibraryHeader`, `WorklistsRail`, or `CommandPalette`.
   - In Tauri runtime, clicking `"Add folder"` invokes `plugin:dialog|open` (`directory: true`) directly without rendering the intermediate `<FolderPicker>` modal, and lists the selected folder's audio files immediately.
2. Align all remaining test suites with zero weakened a11y/contrast/hit-target/security assertions.
3. **Full-Stack Final Verification (MANDATORY AFTER FINAL EDIT):**
   - `npm run i18n:compile && npm run check && npm test && npm run build`
   - `NO_PROXY='127.0.0.1,localhost,::1,[::1]' no_proxy='127.0.0.1,localhost,::1,[::1]' cargo test --workspace`
   - `NO_PROXY='127.0.0.1,localhost,::1,[::1]' no_proxy='127.0.0.1,localhost,::1,[::1]' cargo test --manifest-path src-tauri/Cargo.toml`
   - `cargo clippy --workspace --all-targets -- -D warnings && cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings`
   - `git diff --check`
