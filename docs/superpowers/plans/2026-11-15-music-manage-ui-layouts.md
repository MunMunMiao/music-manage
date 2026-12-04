# Music Manage UI Layouts Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Build the React/Tauri desktop UI around the approved three-zone shell: a page main area above a left-only global player and a right dock spanning both rows, with page-specific layouts for Library, Albums, Artists, Tasks, and Settings.

**Architecture:** Create a thin application shell that owns the CSS grid, persisted workspace layout, page navigation, and right-dock tab state. Each page owns only its main-region content and declares its default dock tab; Agent, Inspector, Queue, Context/Help, and the player are independent panels rendered by the shell. Use fixture data and typed adapters until Tauri `core` commands and Channel events are available, so layout behavior is testable without touching the filesystem or SQLite.

**Tech Stack:** React 19, Vite 8, TypeScript 7, Tailwind 4, TanStack Router, TanStack Query/Table/Virtual, Paraglide JS, Vitest, Testing Library, Tauri 2 bindings when the shell is connected.

**Spec:** `docs/superpowers/specs/2026-11-15-music-manage-ui-design.md`

## Global Constraints

- The viewport grid is `grid-template-columns: minmax(0, 1fr) 320px` and `grid-template-rows: minmax(0, 1fr) auto`; the right dock uses `grid-row: 1 / span 2`.
- `Page main` owns one page-level task; `Global player` occupies only the left column and persists across pages.
- The right dock keeps one shared width, close behavior, tab order, and persistence model across pages.
- Page defaults are Library → Agent, Albums → Inspector, Artists → Inspector, Tasks → Queue, Settings → Context / Help; a manual tab choice is restored on return.
- The approved visual system is Index / Vermilion with semantic Light/Dark/System tokens; components never hard-code palette hex values.
- The default locale is English and `zh-CN` is supported through Paraglide JS; user-facing strings do not come from Rust.
- The app must not use a freeform canvas, mobile-only layout, direct frontend filesystem access, direct SQLite access, or a delete-files Agent tool.
- Search, sort, filter, and large-list windows belong to the database/core adapter; the frontend does not load 100,000 tracks into one client array.
- Keyboard focus, non-color state cues, `prefers-reduced-motion`, and Windows Forced Colors are part of the implementation, not a later polish pass.
- Do not commit or push during execution without explicit authorization for that operation.

---

## File Map

The current repository has only the legacy embedded page at `web/index.html`; the new UI is not scaffolded yet. The implementation creates a root Vite app and leaves the legacy Go page untouched until the Tauri entry point is ready.

**Create:**

- `package.json` — frontend scripts and versions from the approved architecture.
- `index.html` — Vite document shell, `lang`, title, `color-scheme` meta, and no-FOUC theme bootstrap.
- `vite.config.ts` — React and Tailwind Vite plugins.
- `tsconfig.json` — strict TypeScript configuration for the frontend.
- `src/main.tsx` — React entry point.
- `src/app/router.tsx` — TanStack Router route tree for the five pages.
- `src/app/app-shell.tsx` — top-level shell and page outlet.
- `src/app/page-registry.ts` — page IDs, default dock tabs, and page metadata.
- `src/app/layout-state.ts` — typed layout preferences and persistence adapter.
- `src/lib/theme.ts` — `System`/`Light`/`Dark` preference resolution and persistence.
- `src/lib/fixtures.ts` — deterministic fixture data used before Tauri commands exist.
- `src/styles/tokens.css` — Index / Vermilion raw and semantic Light/Dark tokens.
- `src/styles/app.css` — scoped base styles, grid primitives, focus, reduced motion, and forced-colors fallbacks.
- `src/components/layout/workspace-grid.tsx` — the three-zone CSS grid.
- `src/components/layout/global-player.tsx` — persistent player in the left bottom cell.
- `src/components/layout/right-dock.tsx` — shared dock and tab semantics.
- `src/components/layout/app-navigation.tsx` — top navigation and left workspace rail.
- `src/components/layout/panel-tabs.tsx` — reusable keyboard-operable tablist.
- `src/components/pages/library-page.tsx` — Library main region.
- `src/components/pages/albums-page.tsx` — Albums main region.
- `src/components/pages/artists-page.tsx` — Artists main region.
- `src/components/pages/tasks-page.tsx` — Tasks main region.
- `src/components/pages/settings-page.tsx` — Settings main region.
- `src/components/dock/agent-panel.tsx` — chat stream, composer, and tool cards.
- `src/components/dock/inspector-panel.tsx` — track/album/artist inspector states.
- `src/components/dock/queue-panel.tsx` — playback queue.
- `src/components/dock/context-panel.tsx` — Settings help/context panel.
- `src/components/library/track-table.tsx` — virtualized fixture table boundary.
- `src/components/library/library-toolbar.tsx` — search, filters, import, and columns controls.
- `src/components/library/selection-bar.tsx` — multi-selection actions.
- `src/components/catalog/album-grid.tsx` — album grid/list switch.
- `src/components/catalog/artist-index.tsx` — artist index and variants.
- `src/components/tasks/task-list.tsx` — import/scan/transcode task rows.
- `src/components/settings/settings-navigation.tsx` — Settings section navigation.
- `src/components/settings/settings-form.tsx` — General/Providers/Skills/MCP/Playback/About panels.
- `src/messages/en.json` and `src/messages/zh-CN.json` — typed UI strings.
- `tests/layout-state.test.ts` — layout persistence and page defaults.
- `tests/theme.test.ts` — theme preference resolution.
- `tests/panel-tabs.test.tsx` — keyboard tabs and selection behavior.
- `tests/app-shell.test.tsx` — three-zone DOM structure and page transitions.

**Modify:**

- `.gitignore` — ignore Vite output and frontend-only local caches without removing existing entries.
- `docs/superpowers/specs/2026-11-15-music-manage-ui-design.md` — record the approved page layout contract and implementation status after each verified milestone.

---

## Task 1: Scaffold the frontend and theme bootstrap

**Files:** Create `package.json`, `index.html`, `vite.config.ts`, `tsconfig.json`, `src/main.tsx`, `src/styles/tokens.css`, `src/styles/app.css`, `src/lib/theme.ts`; modify `.gitignore`.

**Interfaces:**

- `ThemePreference = "system" | "light" | "dark"`.
- `resolveTheme(preference: ThemePreference, systemScheme: "light" | "dark"): "light" | "dark"`.
- `persistThemePreference(preference: ThemePreference): void` and `readThemePreference(): ThemePreference`.
- `tokens.css` exports semantic variables such as `--canvas`, `--surface`, `--text-primary`, `--accent`, `--review`, `--playback`, and `--focus`; components never use raw palette values.

- [ ] **Step 1: Add the smallest Vite/React scripts and strict compiler settings.**

```json
{
  "scripts": {
    "dev": "vite",
    "build": "tsc --noEmit && vite build",
    "test": "vitest run",
    "test:watch": "vitest"
  }
}
```

Use the versions already recorded in `docs/desktop-redesign.md`; do not add a second UI framework or a second styling system.

- [ ] **Step 2: Add the document-level theme contract.**

`index.html` must set `lang="en"`, a unique title, and `<meta name="color-scheme" content="light dark">` before the root mount. The tiny bootstrap reads the stored preference only to set the meta value before React mounts; it does not own the rest of theme behavior.

- [ ] **Step 3: Write `resolveTheme` tests before implementing the resolver.**

```ts
import { describe, expect, it } from "vitest";
import { resolveTheme } from "../src/lib/theme";

describe("resolveTheme", () => {
  it.each([
    ["system", "light", "light"],
    ["system", "dark", "dark"],
    ["light", "dark", "light"],
    ["dark", "light", "dark"],
  ] as const)("resolves %s against %s", (preference, system, expected) => {
    expect(resolveTheme(preference, system)).toBe(expected);
  });
});
```

- [ ] **Step 4: Implement semantic Light/Dark tokens and the resolver.**

Use the exact token table in spec section 4.1. Provide a `prefers-color-scheme` fallback for WebView versions that do not support `light-dark()`, keep `color-scheme: light dark` on the root, and add `:focus-visible`, `prefers-reduced-motion`, and `forced-colors` rules.

- [ ] **Step 5: Run the scaffold checks.**

Run `npm test -- --run tests/theme.test.ts` and `npm run build`. Expected: the resolver test passes and Vite emits a build without TypeScript errors.

---

## Task 2: Build the shared three-zone shell

**Files:** Create `src/app/app-shell.tsx`, `src/app/page-registry.ts`, `src/app/layout-state.ts`, `src/components/layout/workspace-grid.tsx`, `src/components/layout/global-player.tsx`, `src/components/layout/right-dock.tsx`, `src/components/layout/app-navigation.tsx`, `src/components/layout/panel-tabs.tsx`, `tests/layout-state.test.ts`, `tests/panel-tabs.test.tsx`, `tests/app-shell.test.tsx`.

**Interfaces:**

```ts
export type PageId = "library" | "albums" | "artists" | "tasks" | "settings";
export type DockTabId = "agent" | "inspector" | "queue" | "context";

export type PageLayout = {
  page: PageId;
  defaultDockTab: DockTabId;
  availableDockTabs: DockTabId[];
};

export type LayoutState = {
  leftRailCollapsed: boolean;
  dockWidth: number;
  dockTabs: DockTabId[];
  closedTabs: DockTabId[];
  selectedDockTabByPage: Partial<Record<PageId, DockTabId>>;
};
```

- [ ] **Step 1: Write tests for the page registry and layout persistence.**

```ts
it("maps page defaults from the approved layout contract", () => {
  expect(pageRegistry.library.defaultDockTab).toBe("agent");
  expect(pageRegistry.albums.defaultDockTab).toBe("inspector");
  expect(pageRegistry.artists.defaultDockTab).toBe("inspector");
  expect(pageRegistry.tasks.defaultDockTab).toBe("queue");
  expect(pageRegistry.settings.defaultDockTab).toBe("context");
});

it("restores a manual tab choice instead of reapplying the page default", () => {
  const state = setSelectedDockTab(defaultLayoutState, "library", "inspector");
  expect(resolveDockTab("library", state)).toBe("inspector");
});
```

- [ ] **Step 2: Implement `page-registry.ts` and `layout-state.ts`.**

Clamp `dockWidth` to 280–440px, store layout preferences in the app settings adapter, and leave business data in Query/core state. Closing a tab only updates `closedTabs`; it does not cancel Agent sessions or playback.

- [ ] **Step 3: Write the shell structure test.**

```tsx
it("keeps the dock across both rows and keeps the player in the left column", () => {
  render(<AppShell initialPage="library" />);
  expect(screen.getByRole("main", { name: "Library" })).toHaveAttribute("data-grid-area", "main");
  expect(screen.getByRole("region", { name: "Global player" })).toHaveAttribute("data-grid-area", "player");
  expect(screen.getByRole("complementary", { name: "Right dock" })).toHaveAttribute("data-grid-area", "dock");
});
```

- [ ] **Step 4: Implement the shell grid.**

Use semantic landmarks and CSS grid:

```css
.workspace-grid {
  display: grid;
  grid-template-columns: minmax(0, 1fr) var(--dock-width, 320px);
  grid-template-rows: minmax(0, 1fr) auto;
}
.workspace-grid__main { grid-column: 1; grid-row: 1; }
.workspace-grid__player { grid-column: 1; grid-row: 2; }
.workspace-grid__dock { grid-column: 2; grid-row: 1 / span 2; }
```

The top application navigation and left workspace rail live outside the three-zone viewport without changing the three-zone contract. Add the shared player and dock resize/close controls with visible focus states.

- [ ] **Step 5: Implement `PanelTabs` with native buttons and ARIA tab semantics.**

Support Arrow keys, Home, End, `aria-selected`, `aria-controls`, and a single active tab. Do not attach redundant key handlers to native buttons. Add tests for keyboard navigation and for a manual dock tab selection not changing the page route.

- [ ] **Step 6: Run shell checks.**

Run `npm test -- --run tests/layout-state.test.ts tests/panel-tabs.test.tsx tests/app-shell.test.tsx` and `npm run build`. Expected: all shell tests pass and the grid renders without overflow at 1280px.

---

## Task 3: Add navigation and Library main content

**Files:** Create `src/app/router.tsx`, `src/components/pages/library-page.tsx`, `src/components/library/library-toolbar.tsx`, `src/components/library/track-table.tsx`, `src/components/library/selection-bar.tsx`, `src/lib/fixtures.ts`; add Library route tests.

**Interfaces:**

```ts
export type TrackFixture = {
  id: string;
  title: string;
  artist: string;
  album: string;
  format: "FLAC" | "MP3" | "AAC";
  durationMs: number;
  hasCover: boolean;
};

export type LibraryQuery = {
  search: string;
  view: "all" | "needs-attention" | "recent";
  sort: "title" | "artist" | "album" | "duration";
};
```

- [ ] **Step 1: Add fixture tests for the three Library views and selection behavior.**

Assert that `needs-attention` only returns missing/flagged fixtures, that clearing search restores the list, and that selecting a row does not change the right dock tab.

- [ ] **Step 2: Implement the TanStack Router route tree and Library page.**

The main region must match the approved shell: page heading and search toolbar, Library tabs, virtualized table, and selection action bar. Use `table`, `caption`, `th scope="col"`, and `td` semantics; do not use a CSS grid as a fake table for the real track data.

- [ ] **Step 3: Implement the toolbar and table boundary.**

Keep query state typed and ready to be replaced by a core query adapter. Render title, artist, album, format/health, and duration; use `tabular-nums` for durations and provide text plus icon for health state.

- [ ] **Step 4: Run the Library checks.**

Run the focused Library tests, then `npm run build`. Manually verify 10,000 fixture rows with virtual scrolling, keyboard row selection, and the 1280px three-zone layout.

---

## Task 4: Add Albums and Artists page layouts

**Files:** Create `src/components/pages/albums-page.tsx`, `src/components/pages/artists-page.tsx`, `src/components/catalog/album-grid.tsx`, `src/components/catalog/artist-index.tsx`, and focused tests.

**Interfaces:**

```ts
export type AlbumSummary = {
  id: string;
  title: string;
  artist: string;
  year?: number;
  trackCount: number;
  hasCover: boolean;
};

export type ArtistSummary = {
  id: string;
  name: string;
  albumCount: number;
  trackCount: number;
  variants: string[];
};
```

- [ ] **Step 1: Write tests for page-specific main content and dock defaults.**

Albums must render a grid/list switch and set Inspector as the initial dock tab. Artists must render an index with variant counts and also set Inspector as the initial dock tab.

- [ ] **Step 2: Implement album grid/list and artist index.**

Album selection populates Inspector context without replacing the page main region. Artist variant actions expose a later `normalize` command boundary but use a disabled/fixture state until core tools exist.

- [ ] **Step 3: Run tests and verify the shared shell.**

Run the focused tests and build; switch from Library to Albums and Artists while confirming the player, dock width, and left rail state remain stable.

---

## Task 5: Add Tasks and Settings page layouts

**Files:** Create `src/components/pages/tasks-page.tsx`, `src/components/tasks/task-list.tsx`, `src/components/pages/settings-page.tsx`, `src/components/settings/settings-navigation.tsx`, `src/components/settings/settings-form.tsx`, and focused tests.

**Interfaces:**

```ts
export type TaskStatus = "queued" | "running" | "completed" | "failed" | "cancelled";
export type TaskFixture = {
  id: string;
  kind: "import" | "scan" | "transcode";
  label: string;
  status: TaskStatus;
  progress?: number;
  error?: string;
};

export type SettingsSection = "general" | "providers" | "skills" | "mcp" | "playback" | "about";
```

- [ ] **Step 1: Write tests for Tasks and Settings layout defaults.**

Tasks must render progress and failure text in the main region with Queue as the dock default. Settings must render grouped navigation and the General form with Context/Help as the dock default; selecting Appearance must expose System, Light, and Dark.

- [ ] **Step 2: Implement Tasks.**

Separate import/scan/transcode progress from playback queue. Use `<progress>` for determinate progress, explicit status text, and a retry action for file-level failures. Do not imply that cancellation deletes or rolls back files.

- [ ] **Step 3: Implement Settings.**

Render General, Providers, Skills, MCP, Playback, and About sections within the main region. Connect Appearance to `ThemePreference`; keep the theme control in Settings rather than the always-visible shell. Secrets display only configured state and last four characters.

- [ ] **Step 4: Run focused tests and build.**

Run the Tasks/Settings tests and `npm run build`. Verify switching Settings sections does not alter the dock or player state.

---

## Task 6: Implement right-dock panels

**Files:** Create `src/components/dock/agent-panel.tsx`, `src/components/dock/inspector-panel.tsx`, `src/components/dock/queue-panel.tsx`, `src/components/dock/context-panel.tsx`, plus panel tests.

**Interfaces:**

```ts
export type AgentEvent =
  | { type: "text"; id: string; content: string }
  | { type: "tool"; id: string; name: string; status: "queued" | "running" | "completed" | "failed" | "cancelled"; summary: string }
  | { type: "error"; id: string; message: string };

export type InspectorContext =
  | { kind: "track"; id: string }
  | { kind: "album"; id: string }
  | { kind: "artist"; id: string }
  | null;
```

- [ ] **Step 1: Test Agent event rendering and cancellation state.**

Assert that text, tool status, errors, and Stop are visible; cancelling preserves existing history and does not render a fake final answer. Use one polite live region for completed status and do not announce every streaming token.

- [ ] **Step 2: Implement Agent panel and composer.**

Render human-readable tool cards, `/skill-name` hinting, provider/model context, Stop, and Undo batch links. The adapter accepts `AgentEvent[]` and emits a cancel callback; it does not import rig types.

- [ ] **Step 3: Implement Inspector panel.**

Render track, album, artist, multi-selection, and empty states behind the `InspectorContext` interface. Keep save/reset actions typed and fixture-backed; show changed fields and Undo batch without approval-mode UI.

- [ ] **Step 4: Implement Queue and Context/Help panels.**

Queue displays ordered tracks and playback actions. Context/Help explains the active Settings section and opens Agent on demand. Both panels use the shared `PanelTabs` contract.

- [ ] **Step 5: Run dock tests and build.**

Run focused panel tests and `npm run build`; verify that switching dock tabs never changes the route, player, or main-region scroll position.

---

## Task 7: Add localization and layout persistence integration

**Files:** Create/update `src/messages/en.json`, `src/messages/zh-CN.json`, `src/app/layout-state.ts`, `src/components/settings/settings-form.tsx`, and integration tests.

- [ ] **Step 1: Add matching English and Simplified Chinese keys for shell, page headings, dock labels, empty states, errors, and Settings Appearance.**

Every key used by a component must exist in both message files; no component may use a translated string as a stable ID.

- [ ] **Step 2: Persist layout state through the app settings adapter.**

Persist page, rail collapse, dock width, closed tabs, tab order, and selected tab by page. Restore state on startup; clamp invalid width and fall back to the page registry if a stored tab is no longer available.

- [ ] **Step 3: Test locale and persistence round trips.**

Serialize a layout, reload it through the adapter, and assert equality. Switch to `zh-CN` and assert that the page landmarks and tab accessible names remain present.

- [ ] **Step 4: Run the full frontend test suite and build.**

Run `npm test` and `npm run build`. Do not claim backend integration is complete; the adapters remain fixture-backed until `core` commands are available.

---

## Task 8: Visual and accessibility verification

**Files:** Modify `docs/superpowers/specs/2026-11-15-music-manage-ui-design.md` only to record verified status; add `tests/visual-contract.test.ts` if automated layout assertions are useful.

- [ ] **Step 1: Verify the three-zone contract at 1280px, 1024px, and a compact desktop viewport.**

Confirm the right dock spans both rows, the player remains left-only, no main content is compressed below its minimum, and the compact state turns the dock into an overlay without moving the player below it.

- [ ] **Step 2: Verify Light, Dark, and System.**

Use the Settings Appearance control and OS scheme changes. Confirm that native controls follow `color-scheme`, theme preference does not reset page/dock/player state, and no component uses obsolete Signal Night tokens.

- [ ] **Step 3: Run keyboard and accessibility checks.**

Navigate top navigation, page tabs, dock tabs, table rows, player controls, Settings fields, and overlay controls with Tab, Shift+Tab, Arrow keys, Enter, Space, and Escape. Verify focus rings, tab semantics, table headers, labels, live regions, reduced motion, and forced-colors alternatives.

- [ ] **Step 4: Run final checks.**

Run `npm test`, `npm run build`, and a browser accessibility audit. Capture screenshots of Library, Albums, Tasks, Settings in both themes. Update the spec only with verified facts; report any unverified Tauri/core integration separately.

- [ ] **Step 5: Request authorization before any commit or PR.**

No commit, push, PR, or deployment is part of this plan until the user explicitly authorizes that outward-facing operation.

---

## Self-Review Checklist

- The approved three-zone sketch is covered by Tasks 2 and 8, including the exact grid rows and the right dock spanning both rows.
- All five page mappings and default dock tabs are covered by Tasks 2–5.
- Agent, Inspector, Queue, Context/Help, player persistence, and no-interruption behavior are covered by Tasks 2 and 6.
- Index / Vermilion semantic Light/Dark/System behavior is covered by Tasks 1, 5, 7, and 8.
- Localization, accessibility, reduced motion, Forced Colors, large-table virtualization, and fixture-to-core boundaries are covered by Tasks 1, 3, 7, and 8.
- No task depends on an undefined type or function; all cross-task interfaces are declared before use.
- No implementation, commit, or PR has been performed while writing this plan.
