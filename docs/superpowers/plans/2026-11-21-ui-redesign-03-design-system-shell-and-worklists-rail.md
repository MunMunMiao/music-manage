# Plan 03: Native Sea Design System, 3-Zone App Shell & Pure Multi-Worklists Rail

> **For agentic workers:** REQUIRED SUB-SKILL: Use `superpowers:subagent-driven-development` (recommended) or `superpowers:executing-plans` to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Replace the v1 Index/Vermilion theme, global top bar, multi-page navigation, and folder-roots rail with the **Native Sea / Frosted Glass** design system, unified **Left + Center over 56px bottom bar + Full-height Right Dock** grid, macOS Overlay titlebar integration, single-workspace router, and pure Foobar2000-style **Worklists Rail**.

**Architecture:** Rework CSS semantic tokens (`tokens.css`, `app.css`), breakpoint codegen (`layout-metrics.ts` -> `breakpoints.generated.css` at `1079px`), and grid layout (`workspace-grid.css`, `shell-overlay.css`) while keeping WCAG 2.1 AA contrast, Forced Colors, reduced motion, and 32px desktop hit targets enforced by automated tests. Collapse routing to the single main workspace (`/` with `worklist` URL param), remove legacy `AppTopBar` / `WorkspaceRail` / `AlbumsPage` / `ArtistsPage` / `TasksPage` / `SettingsPage` / `ContextPanel`, and introduce `WorklistsRail` with drag-and-drop file/track intake and bottom maintenance dialog triggers.

**Tech Stack:** React 19, Tailwind CSS 4, Base UI / shadcn 4, TanStack Router (hash history), Tauri 2 window overlay config, Paraglide JS 3.2 (`en`, `zh-CN`), Vitest + Testing Library + `axe-core`.

**Spec:** [docs/superpowers/specs/2026-11-21-music-manage-ui-redesign-design.md](../specs/2026-11-21-music-manage-ui-redesign-design.md) (§5, §6, §8.1)

## Global Constraints

- **No global top app bar** (`AppTopBar` removed completely); pure Left | Center | Right 3-zone shell.
- Bottom audition bar (`56px` fixed height) spans **Left + Center ONLY**; Right Dock spans **100% full window height** (`grid-row: 1 / -1`).
- Frosted glass (`backdrop-filter: blur(20px) saturate(160%)`) applies ONLY to `WorklistsRail`, Left+Center bottom player bar, and dialog overlays/frames; main track table and right dock body stay solid opaque for maximum contrast.
- Zero raw hex values or CSS gradients anywhere in `src/` outside `src/styles/tokens.css`; every scanned `text-*` / `bg-*` pair meets WCAG 2.1 AA (`>= 4.5:1`) in both Light and Dark themes.
- Single breakpoint source of truth: `DOCK_OVERLAY_MAX_WIDTH = 1079` (`< 1080px`) in `src/components/layout/layout-metrics.ts`; no literal `(min|max)-width: <n>px` media queries elsewhere in `src/`.
- Desktop hit targets `>= 32px` using `TAB_TARGET_CLASS` / `SLIDER_TARGET_CLASS`; global `52px` standard track row height with no density switcher.

## Review Focus

1. **Translucent glass surface contrast fallback:** On platforms without `backdrop-filter` or under `forced-colors: active`, `WorklistsRail` and bottom player bar must fall back cleanly to solid `--canvas` / `--surface` with crisp borders and `>= 4.5:1` text contrast (tested in Task 1).
2. **Temporary Right Dock expand (`⤢`) must not clobber persisted width:** Clicking `Expand` widens the dock to `min(620px, 50vw)` for the current session; clicking restore or reloading the app must restore the user's persisted regular width (`320–520px`) (tested in Task 2).
3. **Narrow window (`< 1080px`) focus restoration & drawer coexistence:** Opening the Right Dock overlay at `900×600` moves focus inside `#right-dock`, and pressing `Escape` closes it and returns focus to the triggering control without pushing the bottom player under the dock (tested in Task 3).
4. **Deleting active worklist & last-worklist guard in UI:** Deleting the currently active worklist smoothly switches to the first remaining worklist and clears track selection; when only 1 worklist remains, the Delete menu item is disabled (tested in Task 4).
5. **External file drop vs internal track drag onto a WorklistsRail item:** Dropping external OS audio files/folders onto a sidebar worklist calls `worklistAddPaths(targetId, paths)`, while dragging selected tracks from the table onto another worklist calls `worklistAddTracks` (copy) or `worklistMoveTracks` (with `⌘/Ctrl`) without firing both handlers (tested in Task 4).

---

## File Structure

- `src/styles/`: Rewrite `tokens.css` (Native Sea / Frosted Glass light & dark tokens + shadcn mappings), update `app.css` (new utility mappings, `13.5px` body base, focus ring, Forced Colors, reduced motion), rewrite `workspace-grid.css` & `shell-overlay.css` (Left+Center over 56px player + Full-height Right Dock).
- `src/components/layout/layout-metrics.ts`: Set `DOCK_OVERLAY_MAX_WIDTH = 1079`, `RAIL_WIDTH_MIN = 180`, `RAIL_WIDTH_MAX = 280`, `RAIL_WIDTH_DEFAULT = 216`, `DOCK_WIDTH_MIN = 320`, `DOCK_WIDTH_MAX = 520`, `DOCK_WIDTH_DEFAULT = 360`, `DOCK_EXPANDED_MAX_PX = 620`.
- `src-tauri/tauri.conf.json`: Configure macOS overlay titlebar (`titleBarStyle: "Overlay"`, `hiddenTitle: true` via Tauri window config) while preserving standard Windows chrome.
- `src/app/`:
  - `layout-state.ts` & `layout-store.ts`: Add `railWidth`, `dockCollapsed`, `selectedDockTab` (single workspace; drop `selectedDockTabByPage` & `"context"` tab), `dockExpanded` (transient session flag).
  - `page-registry.ts`: Simplify to `DockTabId = "agent" | "inspector" | "queue"` and single workspace constants (removing `PageId` multi-page map).
  - `router.tsx`: Single `/` route with validated search params (`worklist`, search/filter/sort).
  - `stores/dialog-store.ts` (Create): Unified modal dialog state for `tasks`, `history`, `settings`, `batchEdit`, `organize`, `duplicates`, `transcode`, `commandPalette`.
  - `app-shell.tsx`: Assemble `WorklistsRail` + `main` + `56px GlobalPlayer` (Left+Center) + Full-height `RightDock` + overlay toggle + global dialog slots.
- `src/components/layout/`:
  - Create `worklists-rail.tsx` (Worklists list, `+` inline create, rename, drag reorder + `Alt+↑/↓`, external drop highlight, internal track drop copy/move, context menu, bottom pinned `Tasks` [live badge] / `History` / `Settings ⌘,`).
  - Modify `workspace-grid.tsx`, `right-dock.tsx` (add `⤢` temporary expand + collapse button, drag resize `320–520px`, remove `ContextPanel`).
  - Delete obsolete `app-navigation.tsx`, `src/components/pages/{albums,artists,tasks,settings}-page.tsx`, `src/components/catalog/*`, `src/components/dock/context-panel.tsx`, `src/components/dock/context/*`.

---

### Task 1: Native Sea / Frosted Glass Design Tokens & Automated Contrast Tests

**Files:**
- Modify: `src/styles/tokens.css`
- Modify: `src/styles/app.css`
- Modify: `tests/tokens/styles.ts`
- Modify: `tests/tokens/contrast.test.ts`
- Modify: `tests/acceptance/criterion-10-index-vermilion-tokens.test.ts` (update assertions to Native Sea semantic tokens)

**Interfaces:**
- Produces: Semantic tokens `--canvas`, `--surface`, `--surface-raised`, `--glass-sidebar`, `--glass-player`, `--text-primary`, `--text-secondary`, `--text-muted`, `--border`, `--accent`, `--accent-soft`, `--on-accent`, `--health-ok`, `--health-warn`, `--health-error`, `--health-error-soft`, `--playback`, `--focus` (with compatibility aliases for `--review` -> `--health-error`, `--review-soft` -> `--health-error-soft`, `--success` -> `--health-ok` during transition) + all 24 shadcn `--color-*` mappings.

- [ ] **Step 1: Update token & contrast tests to assert Native Sea Light/Dark spec values**

Update `tests/tokens/styles.ts`, `tests/tokens/contrast.test.ts`, and `tests/acceptance/criterion-10-index-vermilion-tokens.test.ts` to assert exact Light & Dark values from Spec §5.2 (`--canvas: #F6F7F9 / #16181D`, `--surface: #FFFFFF / #1E2128`, `--accent: #0066CC / #58A6FF`, `--health-ok: #157A4F / #4FD19B`, `--health-warn: #9A5500 / #F5B74F`, `--health-error: #C42B23 / #FF7A70`, `--playback: #A66308 / #F0B45A`), composite translucent glass surfaces over `--canvas` for `>= 4.5:1` AA checks, and forbid raw hex/gradients outside `tokens.css`.

- [ ] **Step 2: Run token tests to verify they fail against old Index/Vermilion tokens**

Run: `npx vitest run tests/tokens/contrast.test.ts tests/acceptance/criterion-10-index-vermilion-tokens.test.ts`
Expected: FAIL on old `#F5F3EE` / `#1A5A73` values.

- [ ] **Step 3: Implement Native Sea / Frosted Glass tokens in `tokens.css` and `app.css`**

- Define `--sea-light-*` and `--sea-dark-*` palettes + 4-layer theme resolution (`:root`, `prefers-color-scheme: dark`, `@supports (color: light-dark(...))`, `:root[data-theme]`) + `@supports (backdrop-filter: blur(20px))` frosted glass classes (`.glass-sidebar`, `.glass-player`) with solid fallback and `@media (prefers-reduced-transparency: reduce)` solid fallback.
- Expose all semantic utilities & radii (`12px` card, `14px` dialog, `8px` control) and native UI/data font stacks in `src/styles/app.css`; preserve `:focus-visible`, `prefers-reduced-motion`, and `forced-colors: active` rules.

- [ ] **Step 4: Run token, contrast, focus, motion, and forced-colors tests**

Run: `npx vitest run tests/tokens/ tests/a11y/focus-and-motion.test.ts tests/a11y/forced-colors-and-motion.test.ts tests/acceptance/criterion-10-index-vermilion-tokens.test.ts`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add src/styles/tokens.css src/styles/app.css tests/tokens tests/acceptance/criterion-10-index-vermilion-tokens.test.ts
git commit -m "feat(ui): implement Native Sea / Frosted Glass design tokens and contrast tests"
```

---

### Task 2: Layout Metrics (`< 1080px` Breakpoint), 3-Zone Grid CSS, Layout State & macOS Overlay Titlebar

**Files:**
- Modify: `src/components/layout/layout-metrics.ts`
- Modify: `src/styles/workspace-grid.css`
- Modify: `src/styles/shell-overlay.css`
- Modify: `src/app/page-registry.ts`
- Modify: `src/app/layout-state.ts`
- Modify: `src/app/layout-store.ts`
- Modify: `src-tauri/tauri.conf.json`
- Test: `tests/layout-state.test.ts`, `tests/tokens/breakpoints.test.ts`, `tests/layout/generated-breakpoints.test.ts`

**Interfaces:**
- Produces:
  - `DOCK_OVERLAY_MAX_WIDTH = 1079`, `DOCK_WIDTH_MIN = 320`, `DOCK_WIDTH_MAX = 520`, `DOCK_WIDTH_DEFAULT = 360`, `RAIL_WIDTH_MIN = 180`, `RAIL_WIDTH_MAX = 280`, `RAIL_WIDTH_DEFAULT = 216`, `PLAYER_HEIGHT_PX = 56`.
  - `DockTabId = "agent" | "inspector" | "queue"`.
  - `LayoutState { leftRailCollapsed, railWidth, dockCollapsed, dockWidth, dockTabs, closedTabs, selectedDockTab }` + helpers `clampRailWidth`, `clampDockWidth`, `setRailWidth`, `toggleDockCollapsed`, `toggleLeftRail`.
  - `useLayoutState()` also returning transient `dockExpanded` & `toggleDockExpanded` (not persisted to storage).

- [ ] **Step 1: Write failing tests in `tests/layout-state.test.ts` & `tests/layout/generated-breakpoints.test.ts`**

Assert:
1. `DOCK_OVERLAY_MAX_WIDTH === 1079`, `DOCK_WIDTH_DEFAULT === 360`, clamped to `[320, 520]`; `RAIL_WIDTH_DEFAULT === 216`, clamped to `[180, 280]`.
2. `dockTabOrder` is `["agent", "inspector", "queue"]` (no `"context"`).
3. `dockExpanded` toggles session width without mutating persisted `dockWidth` in `SettingsAdapter`.
4. `breakpoints.generated.css` regenerates cleanly with `@media (max-width: 1079px)`.

- [ ] **Step 2: Run tests to verify failure**

Run: `npx vitest run tests/layout-state.test.ts tests/layout/generated-breakpoints.test.ts`
Expected: FAIL (`DOCK_WIDTH_DEFAULT` is 320, `"context"` still present).

- [ ] **Step 3: Implement updated metrics, 3-zone grid CSS, layout state, and macOS `titleBarStyle: "Overlay"`**

- Rewrite `workspace-grid.css`: outer grid `grid-template-columns: minmax(0, 1fr) var(--dock-width, 360px)` where `.workspace-grid__left-center` (`col 1`, `grid-template-rows: minmax(0, 1fr) 56px`) contains `.workspace-grid__body` (`grid-template-columns: var(--rail-width, 216px) minmax(0, 1fr)` holding `rail` + `main`) and `.workspace-grid__player` (`row 2`, spanning Left+Center only); `.workspace-grid__dock` spans `col 2, row 1 / -1` full window height.
- Update `shell-overlay.css` so `< 1080px` switches `.workspace-grid` to 1-col, keeps `.workspace-grid__player` beneath Left+Center, and positions `.workspace-grid__dock` as a full-height right frosted overlay (`inset-block: 0`).
- Add macOS overlay titlebar config (`"titleBarStyle": "Overlay"`, `"hiddenTitle": true`) to `src-tauri/tauri.conf.json` (Tauri applies `titleBarStyle` on macOS and preserves native chrome on Windows).
- Regenerate `src/styles/breakpoints.generated.css` via `node scripts/gen-breakpoints.mjs`.

- [ ] **Step 4: Run tests to verify pass**

Run: `node scripts/gen-breakpoints.mjs && npx vitest run tests/layout-state.test.ts tests/tokens/breakpoints.test.ts tests/layout/generated-breakpoints.test.ts`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add src/components/layout/layout-metrics.ts src/styles/workspace-grid.css src/styles/shell-overlay.css src/app/page-registry.ts src/app/layout-state.ts src/app/layout-store.ts src-tauri/tauri.conf.json tests/layout-state.test.ts tests/layout/generated-breakpoints.test.ts
git commit -m "feat(layout): implement 3-zone Left+Center player + full-height Right Dock grid and 1079px breakpoint"
```

---

### Task 3: Single-Workspace Router, Unified Dialog Store & Topbar-Free `AppShell`

**Files:**
- Create: `src/app/stores/dialog-store.ts`
- Modify: `src/app/router.tsx`
- Modify: `src/app/app-shell.tsx`
- Modify: `src/components/layout/workspace-grid.tsx`
- Modify: `src/components/layout/right-dock.tsx`
- Delete: `src/components/layout/app-navigation.tsx`, `src/components/pages/{albums,artists,tasks,settings}-page.tsx`, `src/components/catalog/*`, `src/components/dock/context-panel.tsx`, `src/components/dock/context/*`
- Test: `tests/app-shell.test.tsx`, `tests/shell-focus.test.tsx`

**Interfaces:**
- Produces:
  - `DialogKind = "tasks" | "history" | "settings" | "batch-edit" | "organize" | "duplicates" | "transcode" | "command-palette"`
  - `dialogStore` / `useDialogState()` (`openDialog(kind, payload?)`, `closeDialog()`, `isDialogOpen(kind)`).
  - `AppShell({ rail, children })`: no top bar, renders `WorkspaceGrid` (`rail`, `main`, `player`, `dock` with `⤢` expand + collapse toggle + resize handle `aria-valuemin="320"` `aria-valuemax="520"`), global shortcuts (`⌘K`, `⌘,`, `⌘1/2/3`, `⌘\`, `⌘J`), and modal dialog host slots.

- [ ] **Step 1: Write failing shell layout & shortcut tests in `tests/app-shell.test.tsx` and `tests/shell-focus.test.tsx`**

Assert:
1. No top global navigation bar (`AppTopBar` links for Albums/Artists/Tasks/Settings absent); `#right-dock` spans full height alongside Left+Center container and `data-grid-area="player"` lives inside Left+Center.
2. `⌘1` / `⌘2` / `⌘3` select `Agent` / `Inspector` / `Queue`; `⌘\` toggles left rail collapse; `⌘,` opens `settings` dialog; `⌘K` toggles command palette; clicking `⤢` expands right dock temporarily and clicking again restores persisted width.
3. At `< 1080px` overlay mode, opening dock moves focus into `#right-dock` and `Escape` restores focus to the opener.

- [ ] **Step 2: Run tests to verify failure**

Run: `npx vitest run tests/app-shell.test.tsx tests/shell-focus.test.tsx`
Expected: FAIL (`AppTopBar` still rendered; new shortcuts missing).

- [ ] **Step 3: Implement `dialog-store.ts`, single-route `router.tsx`, topbar-free `AppShell`, and updated `RightDock` / `WorkspaceGrid`**

- Create `src/app/stores/dialog-store.ts` (replacing standalone `history-dialog-store.ts` or keeping `openHistory(batchId)` as a thin adapter over `dialogStore` so callers stay clean).
- Simplify `src/app/router.tsx` to a single `/` route rendering the active Worklist workspace (preserving hash history and unknown-hash fallback to `/`).
- Remove `AppTopBar` and legacy pages (`albums`, `artists`, `tasks`, `settings`, `catalog/`, `context-panel`); update `AppShell` and `RightDock` (add `⤢` temporary expand toggle and collapse/reopen affordance).
- Update `tests/helpers/render-app.tsx` to wrap the new single-workspace `AppShell`.

- [ ] **Step 4: Run shell & focus tests**

Run: `npx vitest run tests/app-shell.test.tsx tests/shell-focus.test.tsx tests/shell-fixes.test.tsx tests/panel-tabs.test.tsx`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add src/app src/components/layout tests/app-shell.test.tsx tests/shell-focus.test.tsx tests/helpers/render-app.tsx
git commit -m "feat(shell): remove global top bar, collapse to single workspace, and add full-height expandable RightDock"
```

---

### Task 4: Pure Multi-Worklists Sidebar (`WorklistsRail`) with Drag-and-Drop & Maintenance Triggers

**Files:**
- Create: `src/components/layout/worklists-rail.tsx`
- Modify: `src/app/app-shell.tsx`
- Modify: `messages/parts/shell.{en,zh-CN}.json`
- Test: `tests/shell/worklists-rail.test.tsx`

**Interfaces:**
- Consumes: `useWorklists`, `useCreateWorklist`, `useRenameWorklist`, `useReorderWorklists`, `useDuplicateWorklist`, `useClearWorklist`, `useDeleteWorklist`, `useAddPathsToWorklist`, `useAddTracksToWorklist`, `useMoveTracksBetweenWorklists`, `useRefreshWorklist`, `useTasks` (Plan 01 Task 8), `dialogStore` (Task 3).
- Produces:
  - `WorklistsRail({ activeWorklistId, collapsed, width, onSelectWorklist, onToggleCollapse, onResize })`
  - Drag data MIME constant `TRACK_DRAG_MIME = "application/x-mm-track-ids"` shared with Plan 04 `TrackTable`.

- [ ] **Step 1: Write failing tests in `tests/shell/worklists-rail.test.tsx`**

Cover:
1. Renders all worklists with tabular track counts and highlights active worklist; shows no "All tracks" aggregate or "Local folders" section.
2. Inline `+` create (Enter creates, Escape cancels), context menu Rename / Duplicate / Refresh / Clear (with non-destructive confirm dialog) / Delete (disabled when only 1 worklist remains; deleting active switches to remaining worklist).
3. Keyboard `Alt+ArrowUp` / `Alt+ArrowDown` reorders worklists via `worklistReorder`.
4. Dropping internal `TRACK_DRAG_MIME` payload onto another worklist calls `worklistAddTracks` by default and `worklistMoveTracks` when `metaKey`/`ctrlKey` is held; dropping external file paths calls `worklistAddPaths`.
5. Bottom pinned utility buttons (`Tasks` with active-task count/progress badge & failed-task dot, `History`, `Settings ⌘,`) open the respective dialogs in `dialogStore`.

- [ ] **Step 2: Run test to verify failure**

Run: `npx vitest run tests/shell/worklists-rail.test.tsx`
Expected: FAIL (`worklists-rail.tsx` does not exist).

- [ ] **Step 3: Implement `WorklistsRail` and wire into `AppShell`**

- Build `src/components/layout/worklists-rail.tsx` using `.glass-sidebar`, macOS `38px` top drag region (`data-tauri-drag-region`) + collapse toggle, resizable right divider (`180–280px`), `36px` rounded `8px` worklist rows, native `DropdownMenu`/context menu, external & internal drop handlers, and sticky bottom utility section (`Tasks`, `History`, `Settings`).
- Add `shell.worklists.*` messages to `messages/parts/shell.en.json` and `messages/parts/shell.zh-CN.json` and compile i18n.

- [ ] **Step 4: Run rail tests and lint/typecheck**

Run: `npm run i18n:compile && npx vitest run tests/shell/worklists-rail.test.tsx && npm run typecheck`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add src/components/layout/worklists-rail.tsx src/app/app-shell.tsx messages/parts/shell.en.json messages/parts/shell.zh-CN.json tests/shell/worklists-rail.test.tsx
git commit -m "feat(rail): implement pure multi-worklists sidebar with drag-drop and bottom dialog triggers"
```
