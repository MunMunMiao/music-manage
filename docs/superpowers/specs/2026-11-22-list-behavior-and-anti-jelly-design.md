# Design Spec: Track List Simplification, Anti-Jelly Scroll, In-List Vertical Reorder & Direct File/Folder Listing

**Date:** 2026-11-22
**Branch:** `master` (in-place)
**Status:** Approved via user requirements + A1/A2 clarifications

## 1. Requirements Summary

1. **Remove Inline Editing in Track List (A1):**
   - Delete inline cell editing in `TrackTable` (`InlineCellEditor` component, `td.onDoubleClick` edit trigger, `Enter`/`F2` cell edit, multi-select inline lock banner, and dead `library.inline.*` i18n keys).
   - Double-clicking any cell on a track row auditions/plays the track.
   - Preserve Right Dock **"属性" (Properties)** panel editing, **BatchEditDialog**, and **Worklist title renaming** (`LibraryHeader` & `WorklistsRail`).

2. **Eliminate Rubber-Band / Jelly Scroll Bounce in Lists:**
   - Replace `overscroll-contain` (`overscroll-behavior: contain`, which still permits local rubber-band bounce in macOS `WKWebView` / Safari 16+) with **`overscroll-none`** (`overscroll-behavior: none`) across `TrackTable` (`[data-testid="library-track-scroll"]`) and all internal scrollports (`WorklistsRail`, `RightDock`, `ImportGuide`, `LibraryStates`, Inspector/Agent scrollports, dialogs).
   - Deepen `harden_macos_webview` subview traversal in `src-tauri/src/lib.rs` (bounded `depth = 4`) to disable `NSScrollElasticity` on any nested `NSScrollView`.
   - Enforce `overscroll-none` (forbidding `overscroll-contain` on list scrollports) in `tests/shell/shell-stability-constraints.test.tsx`.

3. **Bounded In-List Vertical-Only Track Reordering (A2):**
   - **Track List (`TrackTable`) ONLY** (`WorklistsRail` drag-and-drop remains unchanged per A2).
   - Remove HTML5 `draggable` / `onDragStart` (`TRACK_DRAG_MIME`) from `TrackTable` rows so track items can NEVER float or escape outside the track list!
   - Implement pointer-based **vertical-only drag reordering** strictly bounded inside the track list container:
     - Pointer threshold (`>= 4px`) preserves click, Shift/Cmd-click, double-click play, Play button, and right-click context menu.
     - Active drag locks X-axis delta to `0` (`translate3d(0, clampedY, 0)`), clamps visual indicator strictly inside `[0, scrollEl.clientHeight]`, gently auto-scrolls near top/bottom edges (`40px`), cancels on `Escape`, and commits via `worklist_reorder_tracks`.
     - Also support keyboard reordering (`Alt+ArrowUp` / `Alt+ArrowDown`) when in manual worklist order.
     - Reordering is active in the worklist's natural manual order (`sort.sort === null` and no search/filter active); when sorted or filtered, rows remain non-draggable (never leaving the list).
   - **Backend Persistence (`crates/core`, `crates/api`, `crates/app`, `src-tauri`, `src/lib/api/`):**
     - Add `SortField::WorklistPosition` in `crates/core/src/library/query.rs`: when `worklist_id.is_some()` and `LibraryQuery.sort` is empty (default worklist view), query orders by `worklist_tracks.position ASC, tracks.id ASC` via `INNER JOIN worklist_tracks`.
     - Add `Db::reorder_worklist_tracks(worklist_id, moved_track_ids, target_index)` in `crates/core/src/library/worklists.rs`: atomically moves `moved_track_ids` (single or multi-selected) to `target_index` and compacts `worklist_tracks.position = 0, 1, 2, ...` in one SQLite transaction.
     - Expose `worklist_reorder_tracks(worklist_id: WorklistId, track_ids: Vec<TrackId>, target_index: u32) -> Result<(), AppError>` across `App`, Tauri commands, `bindings.ts`, `client.ts`, `tauri-api.ts`, `hooks.ts` (`useReorderWorklistTracks`), and `fixture/worklists.ts` (emitting `LibraryChanged(Worklists)`).

4. **Remove Worklist Refresh Feature End-to-End:**
   - Remove `worklist_refresh` from Rust (`crates/app/src/worklists.rs`), Tauri (`src-tauri/src/commands/worklists.rs`, `src-tauri/src/lib.rs`, `bindings.ts`), TS API/hooks/fixtures (`client.ts`, `tauri-api.ts`, `hooks.ts`, `fixture/*`).
   - Remove Refresh button from `LibraryHeader`, `"Refresh"` row menu item from `WorklistsRail`, `"Refresh worklist"` from `CommandPalette`, `notifyRefreshResult` / `formatRefreshResultMessage`, and all dead `refresh` i18n keys (`en` + `zh-CN`).
   - Keep internal `Db::refresh_files` used exclusively by `crates/app/src/edit/refresh.rs` after tag writes.

5. **Direct File / Folder Listing (Simple Read-and-List Semantics):**
   - Add `chooseNativeDirectoryOnce()` in `src/lib/native-dialog.ts` (under the shared single-panel lock).
   - In Tauri desktop runtime (`isTauriRuntime()`), clicking **"添加文件夹" (Add folder)** in `LibraryHeader`, `ImportGuide`, or `CommandPalette` **directly opens the native OS folder chooser** and immediately reads & lists the audio files in the current worklist — **no intermediate `"添加曲库目录"` modal!** (Keep `<FolderPicker>` only as non-Tauri browser/test fallback with simplified `"添加文件夹"` copy.)
   - Fix `worklist_add_paths` (`crates/app/src/worklists.rs` & `fixture/import.ts`): when tracks already exist in `tracks` but are newly linked into the target worklist (`linked > 0`), ensure `ImportResult.added` reflects the newly listed tracks (`added.max(linked)`) so re-adding a previously removed track reports `"已添加 N 首曲目到列表"` instead of `"未导入新曲目"`!
   - Simplify user-facing copy in `messages/parts/library.{en,zh-CN}.json` (`operation-results.ts`, `import-guide.tsx`, `library-header.tsx`, `folder-picker.tsx`) from heavy library-import jargon to simple file/folder listing language.

## 2. Task Breakdown

- **Task 1 (Rust Core, App & Tauri IPC):** Remove `worklist_refresh`; add default `worklist_tracks.position` ordering + `Db::reorder_worklist_tracks` + `worklist_reorder_tracks` IPC; fix `worklist_add_paths` `added`/`linked` count; deepen macOS `harden_macos_webview` subview traversal; regenerate `bindings.ts` & `types.ts`; update TS API/hooks/fixtures & Rust/`src-tauri`/`tests/api/` suites.
- **Task 2 (Frontend Track List, Anti-Jelly Scroll, Direct Pickers & i18n):** Remove `InlineCellEditor` & inline editing from `TrackTable`; switch scrollports to `overscroll-none`; replace HTML5 row drag in `TrackTable` with bounded vertical-only pointer drag reordering (`useReorderWorklistTracks`) + `Alt+ArrowUp/Down`; remove Refresh UI from `LibraryHeader`/`WorklistsRail`/`CommandPalette`; wire direct native folder chooser (`chooseNativeDirectoryOnce`) and simplified file-listing copy (`en`/`zh-CN`, 0 dead keys).
- **Task 3 (TDD Constraints, Test Alignment, Full-Stack Verification & macOS Release Build):** Add TDD constraints locking no-inline-edit, `overscroll-none` anti-jelly scrollports, bounded vertical-only track drag, no Refresh UI, and direct folder picker; align all Vitest suites (`npm test`), verify Rust workspace + `src-tauri` + clippy `-D warnings`, and rebuild/relaunch Release `Music Manage.app`.
