# Plan 06: Wide Native Dialogs (Tasks, Dual-Pane History, Settings, Organize, Duplicates), `⌘K` Command Palette & Full A11y/i18n Verification

> **For agentic workers:** REQUIRED SUB-SKILL: Use `superpowers:subagent-driven-development` (recommended) or `superpowers:executing-plans` to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Deliver the complete family of wide centered frosted modal dialogs (**Tasks**, **Dual-Pane Edit History**, **6-Section Preferences Settings (`⌘,`)**, **Template Organize Files**, **Duplicates Cleanup**, upgraded **Transcode**), the 4-group **`⌘K` Command Palette**, updated Paraglide `en`/`zh-CN` message bundles with zero dead keys, and pass full WCAG 2.1 AA / `axe-core` / Forced Colors / reduced-motion / Rust + Frontend end-to-end verification.

**Architecture:** Mount all maintenance and power-tool dialogs in `AppShell` driven by `dialogStore` so opening and closing any dialog never disturbs the active worklist scroll offset, row selection, or Inspector draft. Upgrade `HistoryDialog` into a `min(920px, 90vw)` two-pane master-detail diff viewer, move `Settings` into a `min(880px, 90vw)` macOS-style Preferences dialog with Provider quick presets & playback cache limit, add `OrganizeFilesDialog` and `DuplicatesDialog`, rebuild `CommandPalette` around worklists/actions/dialogs/track-search, and bring all 300+ Vitest tests, `npm run check`, `npm run build`, and Rust tests to 100% green.

**Tech Stack:** React 19, Base UI / shadcn Dialog, `cmdk`, TanStack Query & Form, Paraglide JS 3.2 (`en`, `zh-CN`), Vitest + Testing Library + `axe-core`, `oxlint`, `oxfmt`, `tsc --noEmit`, `scripts/a11y-audit.mjs`.

**Spec:** [docs/superpowers/specs/2026-11-21-music-manage-ui-redesign-design.md](../specs/2026-11-21-music-manage-ui-redesign-design.md) (§8.7, §9)

## Global Constraints

- Opening or closing any dialog (`Tasks`, `History`, `Settings`, `Batch Edit`, `Organize`, `Duplicates`, `Transcode`, `Command Palette`) MUST NOT reset active worklist scroll position, track selection, playback, Agent conversation, or Inspector draft.
- `SettingsDialog` (`⌘,`) has 6 left-nav sections (`General`, `Providers`, `Skills`, `MCP`, `Playback`, `About`) and NO right-hand Context/Help panel.
- `HistoryDialog` right pane displays field `Before → After` diffs and a simple `Cover changed` indicator when `coverChanged === true` (no cover thumbnails).
- `DuplicatesDialog` removal ONLY removes checked items from the active worklist (`worklistRemoveTracks`) and explicitly states disk files are never deleted.
- Zero dead i18n keys in `messages/parts/*.json` (`tests/messages.test.ts`), matching shortcut table in `GeneralSection` (`tests/a11y/shortcut-list.test.ts`), zero `axe-core` WCAG 2.1 AA violations across `[light, dark] × [en, zh-CN]`, and all contrast / target-size / breakpoint / Forced Colors tests passing.

## Review Focus

1. **Nested dialog dimming & Escape stacking:** Opening a confirmation dialog inside `SettingsDialog` (e.g., Clear cache or Delete Provider) or `TasksDialog` must close only the inner confirmation on `Escape` and preserve `DialogDepthContext` focus return to the parent dialog (tested in Task 2 & Task 5).
2. **Organize Files collision & traversal blocking:** If `fileOrganizePreview` reports any `collision` or `traversal` error item, the Apply CTA must stay disabled (or explicitly exclude blocked rows with clear count), and completed Organize tasks in `TasksDialog` must offer `Revert paths` (tested in Task 1 & Task 3).
3. **Duplicates "Keep highest quality" deterministic tie-breaking:** Clicking "Keep highest quality, select others" must preserve at least 1 track per duplicate group (never checking every track in a group!) and rank lossless (`FLAC/ALAC/WAV/AIFF/WV/APE`) > higher bit depth/sample rate > higher bitrate > has cover (tested in Task 3).
4. **Provider quick presets & loopback HTTP URL safety:** Selecting a preset (`DeepSeek`, `Qwen`, `Ollama`, `OpenRouter`, `OpenAI`, `Anthropic`) pre-fills protocol, base URL, and suggested model while preserving `provider-url.ts` validation (HTTPS remotely, HTTP allowed on loopback for Ollama) and never exposing full API keys (tested in Task 2).
5. **Complete dead-key, contrast, target-size & shortcut parity after legacy removal:** Removing old `albums`, `artists`, and `help.context` UI must remove their dead message keys and update `scripts/merge-messages.mjs` `AREAS` (if areas are retired) + `tests/a11y/*` + `tests/acceptance/*` so `npm run check && npm test && npm run build` passes cleanly with zero skipped suites (tested in Task 5).

---

## File Structure

- `src/components/tasks/`: Create `tasks-dialog.tsx` (`min(820px, 88vw)` wrapping `TasksView` + `Organize` task `Revert paths` button); update `task-report.tsx`, `task-row.tsx`, and `src/components/library/transcode-dialog.tsx` (CUE track note).
- `src/components/history/`: Rewrite `history-dialog.tsx` (`min(920px, 90vw)` dual-pane master-detail), update `batch-list.tsx` (4-way source filter `All / Manual / Batch / Agent / MCP`), update `batch-detail.tsx` (per-track field `Before → After` diffs + simple `Cover changed` badge + `Undo batch`).
- `src/components/settings/`: Create `settings-dialog.tsx` (`min(880px, 90vw)` macOS-style left-nav + grouped cards), update `providers/provider-form.tsx` (add preset quick-fill strip using `useProviderPresets`), update `playback/playback-section.tsx` (add editable `cacheLimitBytes` selector/input), update `general/general-section.tsx` (updated shortcut table matching Spec §9).
- `src/components/organize/` (Create): `organize-files-dialog.tsx` (`min(1000px, 92vw)` left base-dir/template/variable-chips/sanitization + right live `Before → After` path preview with conflict/CUE highlights).
- `src/components/duplicates/` (Create): `duplicates-dialog.tsx` (`min(920px, 90vw)` grouped quality comparison + "Keep highest quality" helper + non-destructive worklist removal).
- `src/components/layout/command-palette.tsx`: Rebuild 4 groups (Switch Worklist, Current Worklist Actions, Panels & Dialogs, Quick-find Track in Active Worklist).
- `messages/parts/*.json` & `scripts/merge-messages.mjs`: Complete `en` & `zh-CN` updates, prune removed page areas (`albums`, `artists`).
- `tests/a11y/`, `tests/acceptance/`, `scripts/a11y-audit.mjs`: Update acceptance & a11y matrices to exercise the new 3-zone workspace + all wide dialogs across Light/Dark and EN/ZH-CN.

---

### Task 1: Wide `TasksDialog` (incl. Organize Path Revert), Upgraded `TranscodeDialog` & Dual-Pane `HistoryDialog`

**Files:**
- Create: `src/components/tasks/tasks-dialog.tsx`
- Modify: `src/components/tasks/task-list.tsx`, `task-row.tsx`, `task-report.tsx`, `task-format.ts`
- Modify: `src/components/library/transcode-dialog.tsx`
- Modify: `src/components/history/history-dialog.tsx`, `batch-list.tsx`, `batch-detail.tsx`
- Modify: `src/app/app-shell.tsx`
- Test: `tests/tasks/tasks-dialog.test.tsx`, `tests/history/history-dual-pane.test.tsx`

**Interfaces:**
- Consumes: `useTasks`, `useTask`, `useCancelTask`, `useRetryTask`, `useRevealTaskOutput`, `useFileOrganizeRevert`, `useBatches`, `useBatch`, `useUndoBatch`, `dialogStore`.
- Produces:
  - `TasksDialog` (`min(820px, 88vw)`, Running / History / Reports tabs, live progress, per-file failure retry, Reveal output, and `Revert paths` on completed Organize tasks).
  - `HistoryDialog` (`min(920px, 90vw)` dual-pane: Left 4-way source filter `All / Manual / Batch / Agent / MCP` + batch timeline; Right selected batch summary + `Undo batch` + per-track `Before → After` field diffs + simple `Cover changed` badge).

- [ ] **Step 1: Write failing tests in `tests/tasks/tasks-dialog.test.tsx` and `tests/history/history-dual-pane.test.tsx`**

Cover:
1. `TasksDialog`: opens via `dialogStore.openDialog("tasks")`, renders Running/History/Reports tabs, retries failed items via `taskRetry`, reveals output, and exposes `Revert paths` on completed Organize tasks calling `fileOrganizeRevert`; closing preserves background selection.
2. `HistoryDialog`: renders left source filter (`All`, `Manual`, `Batch`, `Agent`, `MCP`) and right diff pane simultaneously; selecting a batch displays `old → new` field diffs and `Cover changed` badge (no cover `<img>` thumbnail); opening with `{ batchId }` pre-selects that batch directly; clicking `Undo batch` triggers `undoBatch` and updates undone state.

- [ ] **Step 2: Run tests to verify failure**

Run: `npx vitest run tests/tasks/tasks-dialog.test.tsx tests/history/history-dual-pane.test.tsx`
Expected: FAIL (`tasks-dialog.tsx` missing; `HistoryDialog` is single-pane without source filter or field diffs).

- [ ] **Step 3: Implement `TasksDialog`, updated `TranscodeDialog`, and dual-pane `HistoryDialog`**

- Build `tasks-dialog.tsx` and extend `task-report.tsx` / `task-format.ts` for `organize` tasks + `Revert paths` action; update `transcode-dialog.tsx` toast action to open `dialogStore.openDialog("tasks")` instead of navigating to `/tasks`, and mention CUE track export support when CUE rows are selected.
- Rewrite `history-dialog.tsx` as a `min(920px, 90vw)` dual-pane frosted modal (`grid-cols-[20rem_minmax(0,1fr)]` collapsing cleanly on narrow viewports), add 4-way source filter tabs in `batch-list.tsx`, and render field-level `before → after` diffs + simple `Cover changed` text badge in `batch-detail.tsx`.

- [ ] **Step 4: Run tests to verify pass**

Run: `npx vitest run tests/tasks/ tests/history/history-dual-pane.test.tsx`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add src/components/tasks/ src/components/history/ src/components/library/transcode-dialog.tsx src/app/app-shell.tsx tests/tasks/tasks-dialog.test.tsx tests/history/history-dual-pane.test.tsx
git commit -m "feat(dialogs): implement wide TasksDialog and dual-pane Before/After HistoryDialog"
```

---

### Task 2: Wide `SettingsDialog` (`⌘,`) with Provider Presets, Cache Limit & Updated Shortcut List

**Files:**
- Create: `src/components/settings/settings-dialog.tsx`
- Modify: `src/components/settings/settings-navigation.tsx`
- Modify: `src/components/settings/general/general-section.tsx`
- Modify: `src/components/settings/providers/provider-form.tsx`
- Modify: `src/components/settings/playback/playback-section.tsx`
- Modify: `src/app/app-shell.tsx`
- Test: `tests/settings/settings-dialog.test.tsx`

**Interfaces:**
- Consumes: `useSettings`, `useUpdateSettings`, `useProviders`, `useProviderPresets`, `useSkills`, `useMcpServers`, `useCacheStatus`, `useClearCache`, `useAppInfo`, `dialogStore`.
- Produces:
  - `SettingsDialog` (`min(880px, 90vw)`, 180px left category nav for `General / Providers / Skills / MCP / Playback / About`, right grouped cards, supports initial `section` payload e.g. from Agent unconfigured CTA).

- [ ] **Step 1: Write failing tests in `tests/settings/settings-dialog.test.tsx`**

Cover:
1. Opens via `dialogStore.openDialog("settings", { section: "providers" })` directly on Providers tab with no Context/Help side panel.
2. Provider form renders quick presets (`OpenAI`, `Anthropic`, `DeepSeek`, `Qwen`, `Ollama`, `OpenRouter`); picking `Ollama` pre-fills `openai-chat` and loopback URL (`http://127.0.0.1:11434/v1`) passing URL validation.
3. Playback section allows configuring `cacheLimitBytes` (Unlimited / 512 MB / 1 GB / 2 GB / 5 GB) and persists via `settingsSet`.
4. General section shortcut table matches all Spec §9.2 chords (`⌘K`, `⌘F`, `⌘,`, `⌘S`, `⌘1/2/3`, `⌘\`, `⌘J`, `Space`, `Enter`, `Esc`).
5. Inner confirmation dialogs (Clear cache, Delete provider) close on `Escape` without closing `SettingsDialog`.

- [ ] **Step 2: Run test to verify failure**

Run: `npx vitest run tests/settings/settings-dialog.test.tsx`
Expected: FAIL (`settings-dialog.tsx` missing).

- [ ] **Step 3: Implement `SettingsDialog`, provider presets, playback cache limit, and updated shortcut table**

- Build `settings-dialog.tsx` (`180px` vertical `role="tablist"` using `TAB_TARGET_CLASS` + right grouped cards) and mount in `AppShell`.
- Add preset selector buttons in `provider-form.tsx`, cache limit control in `playback-section.tsx`, and update `const shortcuts = [...]` in `general-section.tsx` (keeping `tests/a11y/shortcut-list.test.ts` green).

- [ ] **Step 4: Run settings & shortcut tests**

Run: `npx vitest run tests/settings/ tests/settings-connections/ tests/a11y/shortcut-list.test.ts`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add src/components/settings/ src/app/app-shell.tsx tests/settings/settings-dialog.test.tsx
git commit -m "feat(settings): move Settings to wide native Preferences dialog with provider presets and cache limit"
```

---

### Task 3: Template File Organize Dialog (`OrganizeFilesDialog`) & Duplicates Cleanup Dialog (`DuplicatesDialog`)

**Files:**
- Create: `src/components/organize/organize-files-dialog.tsx`
- Create: `src/components/duplicates/duplicates-dialog.tsx`
- Modify: `src/app/app-shell.tsx`
- Modify: `messages/parts/library.{en,zh-CN}.json`
- Test: `tests/library/organize-and-duplicates-dialogs.test.tsx`

**Interfaces:**
- Consumes: `useFileOrganizePreview`, `useFileOrganizeApply`, `useWorklistDuplicates`, `useRemoveTracksFromWorklist`, `useDirectoryChooser`, `dialogStore`.
- Produces:
  - `OrganizeFilesDialog` (`min(1000px, 92vw)`): Left 40% (base directory picker, template input + clickable variable chips `%albumartist%`, `%artist%`, `%year%`, `%album%`, `%disc%`, `%track%`, `%title%`, illegal-char replacement policy) + Right 60% (virtualized live `Before → After` path preview flagging collisions, traversals, read-only/missing, and CUE skips).
  - `DuplicatesDialog` (`min(920px, 90vw)`): Grouped duplicate comparison table (format, bit depth/sample rate, bitrate, size, cover presence, path) + deterministic "Keep highest quality, select others" button + explicit non-destructive removal notice + `Remove checked from worklist` CTA.

- [ ] **Step 1: Write failing tests in `tests/library/organize-and-duplicates-dialogs.test.tsx`**

Cover:
1. `OrganizeFilesDialog`: inserting template chips updates preview via `fileOrganizePreview`, renders `beforePath → afterPath`, highlights `collision` and `skipped-cue` rows, blocks apply when conflicts exist (or clearly gates), and starts background task via `fileOrganizeApply` with toast linking to `TasksDialog`.
2. `DuplicatesDialog`: displays duplicate groups with audio quality columns; clicking "Keep highest quality, select others" keeps the lossless/highest-spec track unchecked in EVERY group (never selecting all tracks in a group), displays "Only removes from this list; never deletes files on disk", and calls `worklistRemoveTracks` on confirm.

- [ ] **Step 2: Run test to verify failure**

Run: `npx vitest run tests/library/organize-and-duplicates-dialogs.test.tsx`
Expected: FAIL (`organize-files-dialog.tsx` & `duplicates-dialog.tsx` missing).

- [ ] **Step 3: Implement `OrganizeFilesDialog` and `DuplicatesDialog`**

- Build `organize-files-dialog.tsx` with debounced preview, conflict banner, virtualized preview table, and safe background apply.
- Build `duplicates-dialog.tsx` with deterministic quality scorer (`lossless > bitDepth > sampleRate > bitrate > hasCover > fileSize`) and safe worklist-only removal.
- Mount both dialogs in `AppShell` and add `en` / `zh-CN` i18n keys.

- [ ] **Step 4: Run tests to verify pass**

Run: `npm run i18n:compile && npx vitest run tests/library/organize-and-duplicates-dialogs.test.tsx`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add src/components/organize/ src/components/duplicates/ src/app/app-shell.tsx messages/parts/library.{en,zh-CN}.json tests/library/organize-and-duplicates-dialogs.test.tsx
git commit -m "feat(tools-ui): implement OrganizeFilesDialog and DuplicatesDialog"
```

---

### Task 4: Redesigned 4-Group `⌘K` Command Palette

**Files:**
- Modify: `src/components/layout/command-palette.tsx`
- Modify: `src/app/app-shell.tsx`
- Test: `tests/shell/command-palette-redesign.test.tsx`

**Interfaces:**
- Consumes: `useWorklists`, `useLibraryQuery` (debounced quick track search scoped to `activeWorklistId`), `dialogStore`, `requestDockTab`, `agentSession`.
- Produces:
  - `CommandPalette` centered frosted `cmdk` dialog with 4 groups: (1) Switch Worklist, (2) Current Worklist Actions (Add files / Add folder / Refresh / Batch edit / Organize / Duplicates / Transcode), (3) Panels & Dialogs (Agent / Inspector / Queue / New AI session / Toggle Left Rail / Toggle Expand Right Dock / Tasks / Edit History / Preferences / Theme / Language), (4) Quick-find Track in Active Worklist (selecting locates & selects the track).

- [ ] **Step 1: Write failing tests in `tests/shell/command-palette-redesign.test.tsx`**

Cover:
1. Lists all worklists under Switch Worklist (selecting switches active worklist); omits removed pages (`Albums`, `Artists`, `Context`).
2. Lists Current Worklist Actions & Panels/Dialogs; selecting `Preferences`, `Tasks`, `Edit History`, `Organize`, or `Duplicates` opens the corresponding modal in `dialogStore`.
3. Typing a track title searches `activeWorklistId` and selecting the matched track selects it in `selectionStore` and focuses Inspector.

- [ ] **Step 2: Run test to verify failure**

Run: `npx vitest run tests/shell/command-palette-redesign.test.tsx`
Expected: FAIL (legacy 5-page navigation items still present).

- [ ] **Step 3: Implement 4-group `CommandPalette`**

- Rebuild `src/components/layout/command-palette.tsx` with the 4 groups, debounced active-worklist track search, and frosted dialog chrome.

- [ ] **Step 4: Run tests to verify pass**

Run: `npx vitest run tests/shell/command-palette-redesign.test.tsx`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add src/components/layout/command-palette.tsx src/app/app-shell.tsx tests/shell/command-palette-redesign.test.tsx
git commit -m "feat(command-palette): redesign Cmd+K palette for worklists, actions, dialogs, and quick track search"
```

---

### Task 5: i18n Dead-Key Cleanup, A11y / Acceptance Suite Alignment & Full-Stack Verification

**Files:**
- Modify: `scripts/merge-messages.mjs` (remove retired `albums`, `artists` areas if empty)
- Delete/Modify: `messages/parts/*.json` (ensure 100% `en` / `zh-CN` key parity and zero dead keys)
- Modify: `tests/a11y/{pages,dialogs,dock,semantics,settings-sections,states,target-size}.test.tsx`
- Modify: `tests/acceptance/criterion-01`..`10` (align with single-workspace multi-worklist shell, Left+Center player, full-height dock, Native Sea tokens, and wide dialogs)
- Modify: `scripts/a11y-audit.mjs` (audit new single workspace + open Tasks / History / Settings / Batch Edit / Organize / Duplicates dialogs across `1280×800` and `960×700`, Light/Dark, EN/ZH-CN)

**Interfaces:**
- Consumes: All Plans 01–06 deliverables.
- Produces: Complete green verification across Rust workspace, Tauri shell, Vitest (unit + acceptance + contrast + target-size + `axe-core` + i18n dead-key check), `oxlint`, `oxfmt`, `tsc --noEmit`, and production Vite build.

- [ ] **Step 1: Reconcile i18n parts and update a11y/acceptance tests for the new architecture**

- Remove obsolete `albums.*`, `artists.*`, `help.context.*`, and `shell.nav.albums/artists` keys; update `scripts/merge-messages.mjs` `AREAS`; run `npm run i18n:compile && npx vitest run tests/messages.test.ts` until 0 dead/missing keys remain.
- Update `tests/a11y/*` (`target-size.test.ts` consumer file list, `pages.test.tsx`, `dialogs.test.tsx` adding `BatchEditDialog`, `TasksDialog`, `HistoryDialog`, `SettingsDialog`, `OrganizeFilesDialog`, `DuplicatesDialog`, `dock.test.tsx`, `semantics.test.tsx`) and `tests/acceptance/*` + `scripts/a11y-audit.mjs`.

- [ ] **Step 2: Run full frontend static checks, unit/a11y/acceptance suite, and production build**

Run:
```bash
npm run check
npm test
npm run build
```
Expected: ALL PASS with zero TypeScript errors, zero `oxlint` warnings/errors, clean `oxfmt`, zero `axe-core` violations, 100% passing Vitest tests, and successful `vite build`.

- [ ] **Step 3: Run full Rust & Tauri regression suites**

Run:
```bash
cargo test --workspace
cargo test --manifest-path src-tauri/Cargo.toml
```
Expected: ALL PASS across every Rust crate and Tauri command/media/bindings test.

- [ ] **Step 4: Commit**

```bash
git add messages scripts tests
git commit -m "chore(verify): align i18n, a11y, and acceptance suites with redesigned Music Manage workspace"
```
