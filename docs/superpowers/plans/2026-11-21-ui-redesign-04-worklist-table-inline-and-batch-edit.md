# Plan 04: Worklist Main Table, Single-Row Inline Editing & Wide Batch Edit Workbench

> **For agentic workers:** REQUIRED SUB-SKILL: Use `superpowers:subagent-driven-development` (recommended) or `superpowers:executing-plans` to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Redesign the center Worklist workspace with a clear two-row management header, airy `52px` virtualized track table showing explicit health status and full audio specs, custom expandable & resizable columns, **single-row direct inline cell editing**, **multi-select inline edit lock + full right-click context menu + floating selection pill**, and the wide dual-pane **Batch Edit Workbench Dialog** (3-state fields, batch cover, advanced batch rules, and live virtualized Before → After Diff preview).

**Architecture:** Rebind `LibraryPage` (`WorklistWorkspace`) to `activeWorklistId`, upgrade `TrackTable` (`52px` rows, explicit health column, full spec cell, column resize handles, draggable rows using `TRACK_DRAG_MIME`), separate editing ergonomics cleanly by selection cardinality (`InlineCellEditor` exclusively when `selectedCount === 1`; locked with right-click `TrackContextMenu` + `BatchEditDialog` when `selectedCount >= 2`), and drive the wide `BatchEditDialog` preview via `useBatchEditPreview` / `useBatchEditApply`.

**Tech Stack:** React 19, TanStack Table v9, TanStack Virtual, TanStack Query, Base UI / shadcn Dialog & Dropdown/Context Menu, Paraglide JS 3.2, Vitest + Testing Library.

**Spec:** [docs/superpowers/specs/2026-11-21-music-manage-ui-redesign-design.md](../specs/2026-11-21-music-manage-ui-redesign-design.md) (§5.3, §8.2, §8.3)

## Global Constraints

- Fixed airy standard row height `TRACK_ROW_HEIGHT = 52`; no compact/comfortable density switch.
- **Verification certainty**: keep clear two-row header (stats/actions + search/status tabs) and explicit per-row health status (`✓ Normal` / `⚠ Missing cover` / `⚠ Missing tags` / `✕ Missing file` / `✕ Unreadable` / `✕ Unplayable` + `CUE` badge) plus complete audio technical specs.
- **Single vs Multi DX contract**: Single selection (`count === 1`) allows direct inline cell editing; multi-selection (`count >= 2`) **strictly forbids** inline cell editing and routes batch changes through the right-click Batch Edit Dialog or Right Inspector.
- Every tag/cover edit emits an undoable batch (`source: "ui-single"` for inline edits, `"ui-batch"` for batch dialog).
- Every interactive control meets `>= 32px` hit target rules (`TAB_TARGET_CLASS`, button sizes) and WCAG 2.1 AA contrast.

## Review Focus

1. **Multi-select inline edit lockout:** When 2+ rows are selected, double-clicking any cell or pressing `Enter` must NEVER mount an inline `<input>`; instead it displays a clear accessible status hint directing the user to right-click Batch Edit or Right Inspector (tested in Task 3).
2. **Read-only / missing file / CUE inline edit guards:** Attempting inline edit on a missing or `!writable` track (e.g., unreadable file or `.dff` probe-only) must refuse inline input and announce why; IME composition (`isComposing` / `keyCode === 229`) must not prematurely commit on Enter (tested in Task 3).
3. **Explicit Clear vs Untouched in Batch Edit Dialog:** Clearing a field via the Clear toggle must submit `values: []`, while leaving a mixed/shared input untouched submits nothing for that key; switching Clear off returns the field cleanly to Untouched without wiping prior values on save (tested in Task 4).
4. **Invalid regex or unparseable filename template in Batch Edit rules:** Typing an invalid regex in Find/Replace must show an inline validation error without crashing or calling `batchEditApply`, and disabling the Apply button while invalid or when 0 tracks have effective changes (tested in Task 4).
5. **Large-selection (`all-matching`) virtualization & drag safety:** Selecting all matching rows in a 10,000-track worklist must resolve IDs lazily on opening Batch Edit / Transcode / Organize dialogs (never materializing 10,000 IDs on every render) and reset inline edit state cleanly on worklist switch or filter change (tested in Task 2 & Task 4).

---

## File Structure

- `src/components/library/`:
  - Modify `library-header.tsx`: Two-row header (Row 1: double-click renamable worklist title, tabular count + total duration, refresh button, Duplicates, Filter, Columns, `+ Add files` split button for files/folders/`.cue`; Row 2: `⌘F` search + `All / Needs attention / Recently added` segmented tabs + active filter chips).
  - Modify `use-columns.ts` & `column-chooser.tsx`: Extend `LIBRARY_COLUMNS` (`cover`, `title`, `artist`, `album`, `format`, `health`, `duration`, plus optional `genre`, `year`, `trackNo`, `discNo`, `albumArtist`, `sampleSpec`, `bitrate`, `size`, `path`) and add persisted `columnWidths` resize state (`setColumnWidth`, `resetColumnWidths`).
  - Create `inline-cell-editor.tsx`: IME-safe inline cell editor (`Enter`/blur commits `updateTags` with `source: "ui-single"`, `Esc` cancels, `Tab`/`Shift+Tab` navigates editable cells in the row).
  - Create `track-context-menu.tsx`: Full single-track and multi-track right-click context menu (Play/Queue, Edit in Inspector / **Batch edit…**, Ask Agent, Transcode…, Organize by template…, Copy/Move to worklist submenu, Reveal in Finder/Explorer, Copy path, Remove from worklist).
  - Modify `track-table.tsx`: `52px` row height, full specs cell (`FLAC` + `24-bit · 96 kHz · 2,840 kbps`), explicit `HealthCell` + `CUE` badge, hover cover play button, column resize handles, row drag handle (`TRACK_DRAG_MIME`), single-row inline editing & multi-select lockout.
  - Modify `bulk-action-bar.tsx`: Floating frosted selection pill anchored cleanly above the `56px` player bar (`Selected N · Batch edit… · Ask Agent · Organize… · Transcode… · Remove · Clear`).
  - Modify `import-guide.tsx`: Empty worklist drag-drop guide ("Drop audio files, folders, or .cue sheets into this list — in-place reference, never copies or deletes originals") + non-empty drop border highlight.
  - Create `batch-edit-dialog.tsx`, `batch-edit-rules.tsx`, `batch-edit-diff-table.tsx`: Wide (`min(1040px, 92vw)`) dual-pane Batch Edit Workbench with 3-state fields, batch cover (`cover_hash` state), advanced rules (Auto-Number, Find/Replace/Regex, Text Clean, Filename→Tags), and virtualized live Before→After Diff preview.
- `src/components/pages/library-page.tsx`: Bind workspace cleanly to `activeWorklistId` from URL search params.

---

### Task 1: Two-Row Worklist Header, Empty Worklist Drop Guide & Worklist-Scoped `LibraryPage`

**Files:**
- Modify: `src/components/library/library-header.tsx`
- Modify: `src/components/library/import-guide.tsx`
- Modify: `src/components/library/search-params.ts`
- Modify: `src/components/pages/library-page.tsx`
- Test: `tests/library/worklist-header-and-empty.test.tsx`

**Interfaces:**
- Consumes: `useWorklists`, `useRenameWorklist`, `useRefreshWorklist`, `useAddPathsToWorklist`, `useLibraryTracks`, `useLibraryCounts` (Plan 01 Task 8), `dialogStore` (Plan 03 Task 3).
- Produces:
  - `LibraryHeader` two-row header props (`worklist`, `counts`, `searchDraft`, `activeView`, `onRename`, `onRefresh`, `onAddFiles`, `onAddFolder`, `onAddCue`, `onOpenDuplicates`, `filterMenu`, `columnChooser`, `filterChips`).
  - `parseLibrarySearch` including `worklist: WorklistId | null`.

- [ ] **Step 1: Write failing tests in `tests/library/worklist-header-and-empty.test.tsx`**

Cover:
1. Renders active worklist title, tabular track count & total duration, Refresh button, Duplicates / Filter / Columns / `+ Add files` split menu, plus row-2 search `⌘F` and `All / Needs attention / Recently added` tabs.
2. Double-clicking worklist title enters inline rename and commits via `worklistRename`.
3. Empty worklist renders in-place drag-drop guide stating files are referenced in place and never copied/deleted; dropping paths invokes `worklistAddPaths(activeWorklistId, paths)`.
4. Switching `activeWorklistId` clears selection and queries only that worklist's tracks & counts.

- [ ] **Step 2: Run test to verify failure**

Run: `npx vitest run tests/library/worklist-header-and-empty.test.tsx`
Expected: FAIL (`worklist` prop & split add button missing).

- [ ] **Step 3: Implement two-row header, empty worklist guide, and `worklistId`-scoped `LibraryPage`**

- Update `search-params.ts` to carry `worklist` ID in URL search state and include `worklistId` in `libraryQueryOf`.
- Refactor `LibraryHeader` into the crisp two-row layout with inline title rename, `+ Add files` split button (native multi-file picker / folder picker / `.cue` picker), `Duplicates` trigger (`dialogStore.openDialog("duplicates")`), `Filter`, `Columns`, and row-2 search + status tabs.
- Update `ImportGuide` / `LibraryDropZone` to call `worklistAddPaths(activeWorklistId, paths)` instead of `rootsAdd`.

- [ ] **Step 4: Run tests to verify pass**

Run: `npx vitest run tests/library/worklist-header-and-empty.test.tsx`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add src/components/library/library-header.tsx src/components/library/import-guide.tsx src/components/library/search-params.ts src/components/pages/library-page.tsx tests/library/worklist-header-and-empty.test.tsx
git commit -m "feat(library): bind workspace to active worklist with two-row header and empty drop guide"
```

---

### Task 2: Airy `52px` Virtualized Track Table, Explicit Health/Specs, Custom Expandable Columns & Resizable Widths

**Files:**
- Modify: `src/components/library/use-columns.ts`
- Modify: `src/components/library/column-chooser.tsx`
- Modify: `src/components/library/health-cell.tsx`
- Modify: `src/components/library/track-table.tsx`
- Test: `tests/library/columns-and-specs-table.test.tsx`

**Interfaces:**
- Consumes: Extended `TrackRow` (`bitrate`, `sampleRate`, `bitDepth`, `channels`, `genre`, `year`, `trackNo`, `trackTotal`, `discNo`, `discTotal`, `albumArtist`, `sizeBytes`, `path`, `playable`, `isCue`, `attentionReasons`) & `settings.library.columnWidths` (Plan 01 Task 5 & Task 8).
- Produces:
  - `TRACK_ROW_HEIGHT = 52`.
  - `ALL_LIBRARY_COLUMNS` (default visible: `cover`, `title`, `artist`, `album`, `format`, `health`, `duration`; optional: `genre`, `year`, `trackNo`, `discNo`, `albumArtist`, `sampleSpec`, `bitrate`, `size`, `path`).
  - `useLibraryColumns()` exposing `columns`, `widths`, `visible(id)`, `setVisible(id, bool)`, `setWidth(id, px)`, `resetWidths()`.

- [ ] **Step 1: Write failing tests in `tests/library/columns-and-specs-table.test.tsx`**

Cover:
1. `TRACK_ROW_HEIGHT === 52`; every healthy row explicitly displays `✓ Normal` (`health-ok`), missing-cover displays `⚠ Missing cover` (`health-warn`), missing-file / `.dff` unplayable display explicit error/unplayable badge (`health-error`), CUE subtrack renders `CUE` badge.
2. Audio spec cell displays codec/container + full tabular specs (`FLAC` + `24-bit · 96 kHz · 2,840 kbps`).
3. Toggling optional columns (`genre`, `year`, `path`) in `ColumnChooser` renders those columns and persists via `settingsSet`; dragging a column header resize handle updates and persists `columnWidths` clamped to `[80, 640]`; header context menu resets default widths.
4. Dragging selected row(s) sets `TRACK_DRAG_MIME` payload with selected IDs.

- [ ] **Step 2: Run test to verify failure**

Run: `npx vitest run tests/library/columns-and-specs-table.test.tsx`
Expected: FAIL (`TRACK_ROW_HEIGHT` is 64; extended columns & widths missing).

- [ ] **Step 3: Implement `52px` table, explicit health/specs rendering, custom columns & column resize**

- Extend `use-columns.ts` and `column-chooser.tsx` with all 16 columns and persisted `columnWidths` (`settingsSet({ library: { columns, columnWidths } })`) with optimistic out-of-order write protection.
- Update `health-cell.tsx` and `track-table.tsx` to render explicit health + CUE badge, full two-line monospace audio spec, hover-play cover button, pointer + keyboard (`ArrowLeft`/`ArrowRight` on header resizer) column resizing, and row drag start setting `TRACK_DRAG_MIME`.

- [ ] **Step 4: Run tests to verify pass**

Run: `npx vitest run tests/library/columns-and-specs-table.test.tsx`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add src/components/library/use-columns.ts src/components/library/column-chooser.tsx src/components/library/health-cell.tsx src/components/library/track-table.tsx tests/library/columns-and-specs-table.test.tsx
git commit -m "feat(table): upgrade track table to 52px rows, explicit health/specs, expandable columns, and resizable widths"
```

---

### Task 3: Single-Row Direct Inline Cell Editing, Multi-Select Inline Lock, Context Menu & Floating Selection Pill

**Files:**
- Create: `src/components/library/inline-cell-editor.tsx`
- Create: `src/components/library/track-context-menu.tsx`
- Modify: `src/components/library/track-table.tsx`
- Modify: `src/components/library/bulk-action-bar.tsx`
- Modify: `src/components/pages/library-page.tsx`
- Test: `tests/library/inline-vs-multi-dx.test.tsx`

**Interfaces:**
- Consumes: `useUpdateTags`, `useRemoveTracksFromWorklist`, `useAddTracksToWorklist`, `useMoveTracksBetweenWorklists`, `dialogStore`, `setAgentDraft`, `requestDockTab`, `playerStore`.
- Produces:
  - `INLINE_EDITABLE_COLUMNS`: `title`, `artist`, `album`, `genre`, `year`, `trackNo`, `discNo`, `albumArtist`.
  - `InlineCellEditor({ value, field, trackId, onCommit, onCancel, onTabMove })`.
  - `TrackContextMenu({ targetIds, selectionCount, worklists, activeWorklistId, ... })`.

- [ ] **Step 1: Write failing single-vs-multi DX tests in `tests/library/inline-vs-multi-dx.test.tsx`**

Cover:
1. **Single selection inline edit**: With 1 row selected, double-clicking `Title` (or pressing `Enter` on focused cell) mounts inline input; typing new title + `Enter` calls `updateTags({ trackIds: [id], fields: [{ key: "title", values: ["New"] }], source: "ui-single" })` and shows undo toast; `Esc` reverts without API call; `Tab` commits and advances to `Artist`; IME `isComposing` Enter does not commit.
2. **Read-only / missing guard**: Double-clicking a missing or `!writable` row does not mount input and announces why.
3. **Multi-select lockout**: With 2+ rows selected, double-clicking any cell or pressing `Enter` does NOT mount inline input and announces the batch-edit hint; floating selection pill appears with `Batch edit…`, `Ask Agent`, `Organize…`, `Transcode…`, `Remove`, `Clear`.
4. **Right-click context menu**: Single-track menu exposes Play, Queue, Edit in Inspector, Ask Agent, Transcode…, Organize…, Copy/Move to worklist, Reveal, Copy path, Remove from list; multi-track menu highlights **Batch edit tags & cover…** as primary item and opens `dialogStore.openDialog("batch-edit")`.

- [ ] **Step 2: Run test to verify failure**

Run: `npx vitest run tests/library/inline-vs-multi-dx.test.tsx`
Expected: FAIL (`inline-cell-editor.tsx` & `track-context-menu.tsx` do not exist).

- [ ] **Step 3: Implement `InlineCellEditor`, `TrackContextMenu`, multi-select lockout, and floating `BulkActionBar`**

- Implement `inline-cell-editor.tsx` with IME guard, numeric validation for `year`/`trackNo`/`discNo`, `Tab`/`Shift+Tab` traversal, and rollback on save failure with error toast.
- Implement `track-context-menu.tsx` (accessible context menu triggered by right-click or `Shift+F10` / ContextMenu key, including Copy/Move worklist submenus excluding `activeWorklistId`).
- Update `bulk-action-bar.tsx` into a sleek floating frosted pill hovering above the `56px` player bar with `Batch edit…`, `Ask Agent` (pre-focuses Agent tab with current selection), `Organize…`, `Transcode…`, `Remove from list`, and `Clear`.
- Wire `Space` (non-editing table focus -> play/pause) and cover hover play button cleanly alongside inline edit.

- [ ] **Step 4: Run tests to verify pass**

Run: `npx vitest run tests/library/inline-vs-multi-dx.test.tsx`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add src/components/library/inline-cell-editor.tsx src/components/library/track-context-menu.tsx src/components/library/track-table.tsx src/components/library/bulk-action-bar.tsx src/components/pages/library-page.tsx tests/library/inline-vs-multi-dx.test.tsx
git commit -m "feat(library): add single-row inline editing, multi-select lockout, context menu, and floating selection pill"
```

---

### Task 4: Wide Dual-Pane Batch Edit Workbench Dialog (`BatchEditDialog`)

**Files:**
- Create: `src/components/library/batch-edit-dialog.tsx`
- Create: `src/components/library/batch-edit-rules.tsx`
- Create: `src/components/library/batch-edit-diff-table.tsx`
- Modify: `src/app/app-shell.tsx` (mount `BatchEditDialog` from `dialogStore`)
- Modify: `messages/parts/library.{en,zh-CN}.json`
- Test: `tests/library/batch-edit-dialog.test.tsx`

**Interfaces:**
- Consumes: `useSelectionSummary`, `useBatchEditPreview`, `useBatchEditApply`, `resolveSelectionIds`, `dialogStore`, `notifyUndo`.
- Produces:
  - `BatchEditDialog`: wide `min(1040px, 92vw)` × `min(740px, 86vh)` frosted modal with Left 40% (3-state common fields `Keep / Overwrite / Clear`, batch cover with `cover_hash` state, advanced rule tabs/accordions: Auto-Number, Find/Replace/Regex, Text Clean, Filename→Tags with variable chips) and Right 60% (virtualized live `Before → After` Diff table, "Only changed rows" filter, per-track read-only/WMA/CUE warnings, bottom "Apply to X tracks" CTA).

- [ ] **Step 1: Write failing tests in `tests/library/batch-edit-dialog.test.tsx`**

Cover:
1. Displays selection count and exact `cover_hash` cover state (`Same` with preview / `Mixed` / `None`).
2. 3-state field interaction: untouched field shows shared value or `Mixed` and is excluded from preview/apply; typing sets `Overwrite` (accent dot + reset button); toggling `Clear` locks input to red `Will clear` state and submits `values: []`.
3. Advanced rules: enabling Auto-Number (`start: 1, padWidth: 2, writeTotal: true`), Find/Replace (with regex validation error on invalid pattern `[unclosed`), Text Clean (`trim + Title Case`), or Filename→Tags (`%track% - %artist% - %title%` via chip click) triggers debounced `batchEditPreview` and renders `old (strikethrough) → new (accent)` diffs in the right virtualized table.
4. "Only changed rows" toggle filters unchanged tracks; Apply button stays disabled when 0 tracks change or regex is invalid; clicking Apply calls `batchEditApply`, shows undo toast with batch link, and closes cleanly.

- [ ] **Step 2: Run test to verify failure**

Run: `npx vitest run tests/library/batch-edit-dialog.test.tsx`
Expected: FAIL (`batch-edit-dialog.tsx` does not exist).

- [ ] **Step 3: Implement `BatchEditDialog`, `BatchEditRules`, `BatchEditDiffTable`, and i18n keys**

- Build 3-state field row component (`Keep | Overwrite | Clear`) with clear non-color indicators and keyboard accessibility.
- Build `BatchEditRules` with Auto-Number, Find/Replace (regex toggle + client-side `new RegExp` pre-validation + server validation), Text Clean, and Filename→Tags template with clickable variable chips (`%track%`, `%artist%`, `%title%`, `%album%`, `%albumartist%`, `%year%`, `%genre%`, `%disc%`, `%ignore%`).
- Build `BatchEditDiffTable` using `@tanstack/react-virtual` showing only track identifier + affected field columns + warning icons for read-only/missing/WMA/CUE rows.
- Add all `library.batchEdit.*` messages to `en` & `zh-CN` message parts and mount `BatchEditDialog` in `AppShell`.

- [ ] **Step 4: Run tests and lint/typecheck**

Run: `npm run i18n:compile && npx vitest run tests/library/batch-edit-dialog.test.tsx tests/library/ && npm run typecheck`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add src/components/library/batch-edit-*.tsx src/app/app-shell.tsx messages/parts/library.en.json messages/parts/library.zh-CN.json tests/library/batch-edit-dialog.test.tsx
git commit -m "feat(batch-edit): implement wide dual-pane Batch Edit Workbench with 3-state fields, rules, and live diff preview"
```
