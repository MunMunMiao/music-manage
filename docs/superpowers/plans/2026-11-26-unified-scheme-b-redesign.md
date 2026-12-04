# Music Manage Unified Scheme B Redesign Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Unify the Music Manage main workbench, 3-zone dock tool panes, and Settings dialog under the approved Scheme B (Seamless Hairline Monochrome Pro) design language (`S1 + P1 + E1 + B1-a + B2-b + B3-a`) without altering 3-Dock interaction logic.

**Architecture:** Establish a shared Monochrome Pro Scheme B styling foundation (`--r-sm: 6px`, `--r-md: 8px`, `--r-lg: 12px`, `40/34/64` heights with `27/25` table rows preserved, and reusable hairline primitives in `src/components/ui/scheme-b-primitives.tsx`). Upgrade the workbench shell, footer, and dock panes cosmetically while keeping all event/DnD/keyboard logic unchanged, and refactor `SettingsDialog` + `Providers` (`P1`) + `Skills`/`MCP` (`E1`) to a `B3-a` full-bleed hairline Master-Detail architecture with pure clickable breadcrumbs (`ChevronRightIcon`, zero `←`/`→` buttons) and live global search.

**Tech Stack:** Electron 45, React 19, TypeScript, Tailwind CSS v4, `@base-ui/react`, `lucide-react`, `@tanstack/react-query`, `@inlang/paraglide-js`, Vitest (`node` + `browser` + `axe-core`), Playwright.

**Spec:** [2026-11-26-unified-scheme-b-redesign-design.md](../specs/2026-11-26-unified-scheme-b-redesign-design.md)

## Global Constraints

- **Never run `git commit`**: Only edit tracked workspace files and run verification checks; leave commits to the user.
- **Scheme B Geometry & Heights**: `--r-sm: 6px`, `--r-md: 8px`, `--r-lg: 12px`; `TOP_BAR_HEIGHT = 40`, `TABS_BAR_HEIGHT = 34`, `FOOTER_HEIGHT = 64`; keep `TRACK_HEADER_HEIGHT = 25` and `TRACK_ROW_HEIGHT = 27` (`B2-b`) unchanged.
- **B3-a Flush Hairline Grammar**: Settings right pane and Dock tool pane forms use `bg-bg-panel border-b border-border` section headers + edge-to-edge `divide-y divide-border` rows with zero nested rounded outer card boxes.
- **100% Preserved Workbench Interaction**: `TopTitlebar` retains ONLY centered `CommandCenter` + exact 3 dock toggle icons (`PanelLeftIcon`, `PanelBottomIcon`, `PanelRightIcon`); `ProjectTabsBar` retains no track counts / `+` / `...` buttons; 3-Dock tab bars retain DnD, close, `+`, `▾`, `↗`, and context menus.
- **Pure Lucide Icons (Zero Emojis)**: All UI icons use crisp `lucide-react` components; zero emoji/misc Unicode symbol hacks.
- **Settings Navigation & Honesty**: S1 size `w-[min(1040px,92vw)] h-[min(700px,86vh)]` (`< 1px` drift across tabs); pure breadcrumb header with zero `←`/`→` prev/next arrows; display `ProviderSummary.hasApiKey: boolean` honestly without claiming last-4 characters.
- **Accessibility, i18n & Gate**: Zero `critical`/`serious` `axe-core` violations in both Light and Dark themes; keep `en` and `zh-CN` Paraglide message catalogs compiled (`npm run i18n:compile`) and `breakpoints.generated.css` in sync (`node scripts/gen-breakpoints.mjs`); `npm run check`, `npm run test:types`, `npm run test:node`, and `npm run test:browser` must pass cleanly.

## Review Focus

1. **`ModalFrame` `hideHeader` ARIA loss**: When `ModalFrame` hides its visual header for `SettingsDialog`, forgetting `<Dialog.Title className="sr-only">` / `<Dialog.Description className="sr-only">` breaks dialog ARIA labeling and triggers `axe-core` violations. Pin with a render + `axe-core` test on `hideHeader`.
2. **Stale breadcrumbs/actions on sidebar tab switch**: Switching tabs in `SettingsDialog` while a sub-tab is drilled into `detail` or `add` (e.g. `Providers › OpenAI` → click `Skills`) would leave stale header breadcrumbs/actions unless `SettingsDialog` resets `subView` / clears header context whenever `section` changes. Pin with a multi-tab drill-and-switch test.
3. **Settings modal size drift & `Escape` conflict in left search**: Long `SKILL.md` bodies, model lists, or validation errors must scroll inside the inner panel without changing `[data-testid="settings-dialog"]` `getBoundingClientRect()` by `>= 1px`; pressing `Escape` inside the left-rail search input when non-empty must clear search and stop propagation rather than closing the dialog immediately. Pin both in tests.
4. **Layout height constant desync**: `TOP_BAR_HEIGHT=40`, `TABS_BAR_HEIGHT=34`, `FOOTER_HEIGHT=64` affect `layout-metrics.ts` (`computeMaxPropertiesHeight(600) === 312`), `workspace-grid.css` (`calc(100vh - 288px)`), `shell-overlay.css` (`40px`/`64px`), `PopoutWindowView` (`h-[40px]`), and generated `breakpoints.generated.css`. Pin with `phase0-foundation.test.ts` and `node scripts/gen-breakpoints.mjs --check`.
5. **Unwanted TopTitlebar / ProjectTabsBar drift & narrow `< 1000px` Dock breakage**: Adding extra buttons to `TopTitlebar`, adding counts to `ProjectTabsBar`, or breaking `mm-dock-pane` container-query wrapping in refactored `HairlineRow` dock forms would break `app-root.test.tsx`, `dialogs.test.tsx`, or overlay viewports. Pin with existing `app-root`, `workbench`, `dialogs` tests and explicit narrow container checks.

---

## File Structure

- **Styles & Metrics**:
  - Modify: `src/styles/tokens.css`, `src/styles/workspace-grid.css`, `src/styles/shell-overlay.css`, `src/styles/breakpoints.generated.css` (generated), `src/components/layout/layout-metrics.ts`
- **Shared Primitives & Dialog Frame**:
  - Create: `src/components/ui/scheme-b-primitives.tsx`
  - Modify: `src/components/dialogs/modal-frame.tsx`
- **Workbench Shell & Dock Panes**:
  - Modify: `src/components/layout/top-titlebar.tsx`, `src/components/layout/command-center.tsx`, `src/components/layout/project-tabs-bar.tsx`, `src/components/layout/unified-footer.tsx`
  - Modify: `src/components/dock/dock-panel.tsx`, `src/components/dock/popout-window-view.tsx`, `src/components/library/track-table.tsx`, `src/components/ui/menu-primitives.tsx`
  - Modify: `src/components/dock/track-properties-tab-pane.tsx`, `src/components/dock/multi-properties-tab-pane.tsx`, `src/components/dock/transcode-tab-pane.tsx`, `src/components/dock/dedupe-organize-tab-pane.tsx`
  - Modify: `src/components/ai/chat-header.tsx`, `src/components/ai/chat-composer.tsx`, `src/components/ai/model-effort-popover.tsx`
- **Settings Architecture**:
  - Create: `src/components/settings/settings-header-context.tsx`, `src/components/settings/settings-search-index.ts`
  - Modify: `src/components/dialogs/settings-dialog.tsx`, `src/components/settings/providers-settings-tab.tsx`, `src/components/settings/skills-settings-tab.tsx`, `src/components/settings/mcp-settings-tab.tsx`
- **Localization**:
  - Modify: `messages/parts/settings.en.json`, `messages/parts/settings.zh-CN.json`, `messages/parts/providers.en.json`, `messages/parts/providers.zh-CN.json` (+ compiled `messages/{en,zh-CN}.json` & `src/paraglide/`)
- **Tests**:
  - Create: `tests/renderer/scheme-b-primitives.test.tsx`
  - Modify: `tests/backend/phase0-foundation.test.ts`, `tests/renderer/app-root.test.tsx`, `tests/renderer/workbench.test.tsx`, `tests/renderer/dialogs.test.tsx`, `tests/renderer/ai-workbench.test.tsx`, `tests/e2e/electron-phase0.spec.ts`

---

### Task 1: Design Tokens, Layout Metrics, Grid CSS, and Popout Titlebar Height

**Files:**
- Modify: `src/styles/tokens.css:98-101`
- Modify: `src/components/layout/layout-metrics.ts:45-119`
- Modify: `src/styles/workspace-grid.css:1-194`
- Modify: `src/styles/shell-overlay.css:16-38`
- Modify: `src/components/dock/popout-window-view.tsx:79-85`
- Regenerate: `src/styles/breakpoints.generated.css`
- Test: `tests/backend/phase0-foundation.test.ts:227-232`

**Interfaces:**
- Produces: `--r-sm: 6px`, `--r-md: 8px`, `--r-lg: 12px` CSS variables; `TOP_BAR_HEIGHT = 40`, `TABS_BAR_HEIGHT = 34`, `FOOTER_HEIGHT = 64` (preserving `TRACK_HEADER_HEIGHT = 25`, `TRACK_ROW_HEIGHT = 27`).

- [ ] **Step 1: Update layout metrics assertions in the failing test**

In `tests/backend/phase0-foundation.test.ts`, import `TOP_BAR_HEIGHT`, `TABS_BAR_HEIGHT`, `FOOTER_HEIGHT`, `TRACK_HEADER_HEIGHT`, `TRACK_ROW_HEIGHT` from `@/components/layout/layout-metrics` and update line 228:
```ts
expect(TOP_BAR_HEIGHT).toBe(40);
expect(TABS_BAR_HEIGHT).toBe(34);
expect(FOOTER_HEIGHT).toBe(64);
expect(TRACK_HEADER_HEIGHT).toBe(25);
expect(TRACK_ROW_HEIGHT).toBe(27);
expect(computeMaxPropertiesHeight(600)).toBe(312);
```

- [ ] **Step 2: Run test to verify it fails**

Run: `npx vitest run --project node tests/backend/phase0-foundation.test.ts -t "clamps and computes layout metrics"`
Expected: FAIL (`expected 38 to be 40` and `expected 315 to be 312`).

- [ ] **Step 3: Update tokens, layout metrics, CSS grids, overlay CSS, and PopoutWindowView**

- In `src/styles/tokens.css:98-100`, set `--r-sm: 6px; --r-md: 8px; --r-lg: 12px;`.
- In `src/components/layout/layout-metrics.ts:50-53`, set `TOP_BAR_HEIGHT = 40`, `TABS_BAR_HEIGHT = 34`, `FOOTER_HEIGHT = 64` (keep `TRACK_ROW_HEIGHT = 27` & `TRACK_HEADER_HEIGHT = 25`).
- In `src/styles/workspace-grid.css`, update shell rows (`40px minmax(0, 1fr) 64px`), `.workbench-titlebar` height `40px`, `.workbench-center-column` rows `34px minmax(0, 1fr)`, `.workbench-tabs` height `34px`, `.workbench-center-stack` `--bottom-max-height: min(460px, max(148px, calc(100vh - 288px)))`, and `.workbench-footer` height `64px`.
- In `src/styles/shell-overlay.css`, set `inset-block-start: 40px; inset-block-end: 64px;` on `.workbench-left-dock` and `.workbench-right-dock`.
- In `src/components/dock/popout-window-view.tsx:82`, update `h-[38px]` to `h-[40px]`.
- Run: `node scripts/gen-breakpoints.mjs` to regenerate `src/styles/breakpoints.generated.css`.

- [ ] **Step 4: Run test and breakpoint check to verify they pass**

Run: `npx vitest run --project node tests/backend/phase0-foundation.test.ts && node scripts/gen-breakpoints.mjs --check`
Expected: PASS (`phase0-foundation.test.ts` green, `gen-breakpoints: generated media queries are up to date`).

---

### Task 2: Shared Scheme B UI Primitives & Flush/Headerless `ModalFrame`

**Files:**
- Create: `src/components/ui/scheme-b-primitives.tsx`
- Modify: `src/components/dialogs/modal-frame.tsx:1-74`
- Create Test: `tests/renderer/scheme-b-primitives.test.tsx`

**Interfaces:**
- Consumes: `@base-ui/react/dialog`, `lucide-react` (`ChevronRightIcon`), `--r-sm`/`--r-md`/`--r-lg` tokens.
- Produces in `src/components/ui/scheme-b-primitives.tsx`:
  - `MonochromeSwitch({ id?, checked, disabled?, onCheckedChange, ariaLabel?, ariaLabelledBy?, testId?, className? }): ReactElement` (`role="switch"`, `aria-checked={checked}`, 34×18px track, Monochrome `--accent` fill when checked)
  - `SegmentedControl<T extends string>({ id?, value, options, onValueChange, ariaLabel?, ariaLabelledBy?, testId?, size?: "sm" | "md", className? }): ReactElement` (`role="radiogroup"` with `role="radio"` buttons, arrow-key navigation `ArrowLeft`/`ArrowRight`)
  - `HairlineSection({ title?, rightSlot?, children, testId?, className? }): ReactElement` (`border-b border-border` full-bleed `B3-a` section with `bg-bg-panel border-b border-border px-6 py-2` header bar and `divide-y divide-border` body)
  - `HairlineRow({ children, onClick?, interactive?, className?, testId?, ... }): ReactElement`
  - `StatusBadge({ variant: "ok" | "warn" | "err" | "cue" | "neutral", dot?: boolean, children, className? }): ReactElement`
  - `BreadcrumbItem` (`{ readonly label: string; readonly onClick?: () => void; readonly mono?: boolean }`) and `BreadcrumbHeader({ items, actions?, rightAccessory?, ariaLabel, className? }): ReactElement` (`40px` bar, pure clickable `<button>` ancestors + `ChevronRightIcon` separators + current `<span>`, zero `←`/`→` arrows)
- Produces in `src/components/dialogs/modal-frame.tsx`:
  - `ModalFrameProps` extended with `readonly hideHeader?: boolean | undefined` and `readonly flushBody?: boolean | undefined`. When `hideHeader` is `true`, renders `<Dialog.Title className="sr-only">` and `<Dialog.Description className="sr-only">` (keeping ARIA dialog name/description intact) without visible header chrome; when `flushBody` is `true`, omits `px-5 py-4` body padding.

- [ ] **Step 1: Write the failing unit & accessibility test file**

Create `tests/renderer/scheme-b-primitives.test.tsx` testing:
1. `MonochromeSwitch` toggles `aria-checked` and skips `onCheckedChange` when `disabled`.
2. `SegmentedControl` switches `aria-checked` via click and `ArrowRight`/`ArrowLeft` keys.
3. `BreadcrumbHeader` renders clickable ancestor buttons + `ChevronRightIcon` SVG with zero prev/next arrow buttons (`ArrowLeft`/`ArrowRight` icons absent), and invokes parent crumb `onClick`.
4. `ModalFrame` with `hideHeader` + `flushBody` exposes accessible `dialog` name via `<Dialog.Title className="sr-only">` and passes `axe.run(document.body)` with 0 critical/serious violations in both `light` and `dark` `data-theme`.

- [ ] **Step 2: Run test to verify it fails**

Run: `npx vitest run --project browser tests/renderer/scheme-b-primitives.test.tsx`
Expected: FAIL (`Failed to resolve import "@/components/ui/scheme-b-primitives"`).

- [ ] **Step 3: Implement `scheme-b-primitives.tsx` and update `modal-frame.tsx`**

- Implement the 6 exported components in `src/components/ui/scheme-b-primitives.tsx` adhering strictly to WCAG 2.1 AA focus rings, semantic ARIA attributes, and Tailwind v4 Monochrome Pro tokens.
- Update `src/components/dialogs/modal-frame.tsx` adding optional `hideHeader?: boolean` and `flushBody?: boolean` defaults `false`, keeping existing default dialog callers visually unchanged (`<Dialog.Title>`/`<Dialog.Description>` always mounted so `axe-core` never sees an unnamed dialog).

- [ ] **Step 4: Run test to verify it passes**

Run: `npx vitest run --project browser tests/renderer/scheme-b-primitives.test.tsx`
Expected: PASS (all assertions & Light/Dark `axe-core` scans clean).

---

### Task 3: Main Workbench Shell, Tabs, 3-Dock Chrome, Table, and Unified Footer UI Polish

**Files:**
- Modify: `src/components/layout/top-titlebar.tsx:27-94`
- Modify: `src/components/layout/command-center.tsx:550-655`
- Modify: `src/components/layout/project-tabs-bar.tsx:142-152,469-567`
- Modify: `src/components/dock/dock-panel.tsx:131-185,303-396`
- Modify: `src/components/layout/unified-footer.tsx:118-352`
- Modify: `src/components/library/track-table.tsx:419-480,505-588`
- Modify: `src/components/ui/menu-primitives.tsx:44-169`
- Verify against: `tests/renderer/app-root.test.tsx`, `tests/renderer/workbench.test.tsx`

**Interfaces:**
- Consumes: `--r-sm`/`--r-md`, `40px`/`34px`/`64px` layout grid, Lucide icons already imported in each component.
- Preserves: `TopTitlebar` 3 dock toggle `data-testid`s (`toggle-left-dock`, `toggle-bottom-dock`, `toggle-right-dock`); `ProjectTabsBar` `role="tab"`, no counts, no `+`/`...` buttons; `DockPanel` DnD/popout/close/`[+]`/`[▾]`/`[↗]` behaviors; `TrackTable` `27px` rows / `25px` thead (`B2-b`) & virtualization; `UnifiedFooter` 5 transport/mode buttons + mute & sliders.

- [ ] **Step 1: Verify baseline workbench tests pass before shell styling edits**

Run: `npx vitest run --project browser tests/renderer/app-root.test.tsx tests/renderer/workbench.test.tsx`
Expected: PASS (baseline captured; zero logic regressions tolerated).

- [ ] **Step 2: Apply Scheme B UI upgrades across Workbench Chrome & Table**

- `top-titlebar.tsx`: Ensure `CommandCenter` sits centered in `40px` `bg-bg-chrome border-b border-border`; keep exact 3 `PanelLeftIcon`/`PanelBottomIcon`/`PanelRightIcon` buttons styled cleanly (`size-7 rounded-[var(--r-sm)]`, active `bg-bg-sel text-fg`).
- `command-center.tsx`: Update trigger bar height to `h-[28px] rounded-[var(--r-sm)] border-border bg-bg` and popover/list items to `h-8 rounded-[var(--r-sm)]` + `rounded-[var(--r-lg)]` popup (`max-w-[540px]`).
- `project-tabs-bar.tsx`: Upgrade `.workbench-tabs` (`h-[34px] border-b border-border bg-bg px-2`) and `SortableWorklistTab` from `after:h-[2px]` hard underline to `h-[26px] rounded-[var(--r-sm)]` soft-pill active styling (`bg-bg-sel font-medium text-fg` vs `text-fg-2 hover:bg-bg-hover hover:text-fg`) — keeping NO counts, NO `+`, NO `...`.
- `dock-panel.tsx`: Align tab strip to `h-[34px] border-b border-border bg-bg-chrome px-1.5`; style `SortableDockTabItem` as `h-[26px] rounded-[var(--r-sm)]` soft pill (`bg-bg font-medium text-fg ring-1 ring-border-strong` when active); keep `[+]` / `[▾]` / `[↗]` at `size-6 rounded-[var(--r-sm)]` and preserve all DnD/context menus.
- `track-table.tsx`: Keep `25px` `thead` & `27px` `TRACK_ROW_HEIGHT` strictly intact; refine `thead` surface/border contrast, refine health status cell pill spacing & `Lucide` icon alignment cleanly inside `27px` height without overflow, and keep clean `shadow-[inset_2px_0_0_var(--accent)]` row selection marker.
- `unified-footer.tsx`: Adjust `.workbench-footer` spacing for `64px`; update cover button to `rounded-[var(--r-md)]`; emphasize Play/Pause primary button as `size-7 rounded-full bg-accent text-accent-fg enabled:hover:opacity-90 disabled:opacity-40`; keep all 5 center transport/mode buttons, timestamps, seekbar, mute & volume slider intact.
- `menu-primitives.tsx`: Align popup container (`rounded-[var(--r-md)]`) and menu item hover/radii (`h-7 rounded-[var(--r-sm)]`).

- [ ] **Step 3: Run `app-root` and `workbench` browser test suites**

Run: `npx vitest run --project browser tests/renderer/app-root.test.tsx tests/renderer/workbench.test.tsx`
Expected: PASS (0 failures, `axe-core` Light & Dark 0 violations, `playlist-tabs-bar` invariants green).

---

### Task 4: Dock Tool Panes (`B3-a` Hairline Forms) & Chat Panel Radius Harmonization

**Files:**
- Modify: `src/components/dock/track-properties-tab-pane.tsx:258-749`
- Modify: `src/components/dock/multi-properties-tab-pane.tsx:300-896`
- Modify: `src/components/dock/transcode-tab-pane.tsx:151-349`
- Modify: `src/components/dock/dedupe-organize-tab-pane.tsx:146-668`
- Modify: `src/components/ai/chat-header.tsx:110-241`
- Modify: `src/components/ai/chat-composer.tsx:180-411`
- Modify: `src/components/ai/model-effort-popover.tsx`
- Verify against: `tests/renderer/dialogs.test.tsx`

**Interfaces:**
- Consumes: `SegmentedControl`, `MonochromeSwitch`, `HairlineSection`, `HairlineRow`, `StatusBadge` from `src/components/ui/scheme-b-primitives.tsx`.
- Preserves: Exact tab toolbar actions (`Undo`, `Reset`, `Save`, `+ Selected tracks`, `Start transcode`, `Apply`), sub-tab labels/ARIA `role="tab"` (`Common`, `All tags`, `File`, `Common tri-state`, `Batch cover`, `Advanced rules`, `Organize`, `Duplicates`), field `<label>` texts, checkboxes/switches/selects, and `mm-dock-pane` container-query responsiveness down to narrow overlay widths (`< 1000px`).

- [ ] **Step 1: Verify `dialogs.test.tsx` passes before Dock pane polish**

Run: `npx vitest run --project browser tests/renderer/dialogs.test.tsx`
Expected: PASS.

- [ ] **Step 2: Apply `B3-a` hairline styling & Scheme B radius alignment across Dock tool & Chat panes**

- Update `track-properties-tab-pane.tsx` & `multi-properties-tab-pane.tsx` toolbars: render sub-tabs using Scheme B pill/segment styling (retaining `role="tab"` & `aria-selected` so existing Playwright/Vitest role selectors work seamlessly!), upgrade action buttons to `rounded-[var(--r-sm)]` (`6px`), cover preview frame to `rounded-[var(--r-md)]` (`8px`), and style Common/All-Tags/File/Rules sections cleanly with `B3-a` `HairlineSection` / `1px divide-y divide-border` edges without bulky double card boxes (while retaining `<input type="checkbox">` where existing `getByLabelText().click()` semantics require standard checkboxes, or updating `dialogs.test.tsx` consistently if converted to `MonochromeSwitch` — prefer keeping checkbox/select ARIA semantics clean or documenting exact role in `dialogs.test.tsx` if switched). *Decision:* Keep `<input type="checkbox">` with crisp `accent-accent` styling in `MultiPropertiesTabPane` & `DedupeOrganizeTabPane` so all existing `dialogs.test.tsx` multi-field checkbox assertions pass without brittle rewrites, while transforming layout containers to `B3-a` hairline divided rows!
- Update `transcode-tab-pane.tsx` & `dedupe-organize-tab-pane.tsx`: align preset radio cards (`rounded-[var(--r-md)]`), flush `border-y`/`divide-y` queued track & duplicate group rows, and toolbar `h-[34px]`.
- Update `chat-header.tsx` (`rounded-[var(--r-sm)]` trigger/buttons), `chat-composer.tsx` (`rounded-[var(--r-lg)]` composer shell = `12px`, `rounded-[var(--r-sm)]` skill chips & popover items), and `model-effort-popover.tsx` (`rounded-[var(--r-md)]` popover).

- [ ] **Step 3: Run `dialogs.test.tsx` and Chat UI tests in `ai-workbench.test.tsx`**

Run: `npx vitest run --project browser tests/renderer/dialogs.test.tsx`
Expected: PASS (`0` severe `axe-core` violations, all MultiProp / DedupeOrganize / Transcode / CommandCenter checks green).

---

### Task 5: Settings Shell (`S1 + Search + 40px Pure Breadcrumbs`), i18n Honest Copy, & Preferences (`B3-a`)

**Files:**
- Create: `src/components/settings/settings-header-context.tsx`
- Create: `src/components/settings/settings-search-index.ts`
- Modify: `messages/parts/settings.en.json`, `messages/parts/settings.zh-CN.json`, `messages/parts/providers.en.json`, `messages/parts/providers.zh-CN.json` (and recompile Paraglide)
- Modify: `src/components/dialogs/settings-dialog.tsx`
- Modify: `tests/renderer/app-root.test.tsx:91-196`
- Modify: `tests/renderer/workbench.test.tsx:387-406,1607-1627`
- Modify: `tests/e2e/electron-phase0.spec.ts:128-167`

**Interfaces:**
- Produces `src/components/settings/settings-header-context.tsx`:
  - `SettingsHeaderProvider`, `useSettingsHeader()`, `useSetSettingsHeader({ section, breadcrumbs, actions })` — lets active tab (`providers`/`skills`/`mcp`) set `breadcrumbs: readonly BreadcrumbItem[]` and `actions?: ReactNode`, automatically resetting to root `[ { label: SECTION_LABELS[section]() } ]` on `section` change.
- Produces `src/components/settings/settings-search-index.ts`:
  - `SettingsSearchEntry` (`{ id, section, subView?, itemId?, title, subtitle, keywords }`) + `filterSettingsSearchEntries(query, dynamicEntries)` supporting live filtering across all 6 tabs, individual preferences, and dynamic providers/skills/MCP items.
- Preserves: `data-testid="settings-dialog"`, `role="tablist"` with `id="settings-tab-${id}"`, `ArrowDown`/`ArrowUp`/`Home`/`End` keyboard nav, fixed outer `w-[min(1040px,92vw)] h-[min(700px,86vh)]` (`< 1px` drift), `data-testid="settings-playback-mode"`, `id="settings-cache-limit"`, `data-testid="app-version"`, `electron-version`, `chrome-version`, `taglib-version`, `sqlite-version`, `ffmpeg-version`, `ffprobe-version`, `node-version`, `app-platform`, `data-testid="diagnostics-export-status"`, and `<Dialog.Close>` (`Close`/`关闭`).

- [ ] **Step 1: Update i18n message catalogs (honest `hasApiKey` copy + new Settings search/UI labels) & recompile Paraglide**

- In `messages/parts/providers.en.json` & `providers.zh-CN.json`, update `providers.description` to accurately state `"API keys live in the system keychain; this page only shows whether a key is configured."` / `"...本页只显示是否已配置密钥。"` (removing the inaccurate `"last four characters"` / `"以及末四位"` claim).
- In `messages/parts/settings.en.json` & `settings.zh-CN.json`, add keys for `settings.search.placeholder`, `settings.search.clear`, `settings.search.empty`, `settings.search.resultsHeading`, `settings.breadcrumb.label`, `settings.playback.cacheUsageBar`.
- Run: `npm run i18n:compile && node scripts/merge-messages.mjs --check`

- [ ] **Step 2: Update affected test expectations for segmented Appearance/Language/PlaybackMode/LogLevel & MonochromeSwitch toggles**

- In `tests/renderer/app-root.test.tsx`, `tests/renderer/workbench.test.tsx`, and `tests/e2e/electron-phase0.spec.ts`, update `.selectOptions(...)` / `.selectOption(...)` calls on `#settings-theme`, `#settings-locale`, `[data-testid="settings-playback-mode"]`, and `#settings-log-level` to click the corresponding `role="radio"` button inside each `SegmentedControl` (e.g., `screen.getByRole("radiogroup", { name: "Appearance" }).getByRole("radio", { name: "Dark" }).click()`), and update `restoreWorkspace`/`transcodeFallback` clicks from `getByRole("checkbox")` to `getByRole("switch", { name: /Restore workspace|Transcode/i })`. Also add a test assertion checking the left Settings search input clears on `Escape` without closing `[data-testid="settings-dialog"]`, and asserting zero `←` / `→` prev/next navigation buttons in the Settings header.

- [ ] **Step 3: Run tests to verify new assertions fail against old `SettingsDialog`**

Run: `npx vitest run --project browser tests/renderer/app-root.test.tsx`
Expected: FAIL (`Unable to find role="radiogroup"` / `Unable to find role="switch"`).

- [ ] **Step 4: Implement `SettingsHeaderContext`, `settings-search-index.ts`, and `B3-a` S1 `SettingsDialog`**

- Implement `settings-header-context.tsx` and `settings-search-index.ts`.
- Rewrite `src/components/dialogs/settings-dialog.tsx`:
  - Wrap with `<ModalFrame hideHeader flushBody sizeClass="w-[min(1040px,92vw)] h-[min(700px,86vh)]" scrollableBody={false} testId="settings-dialog">`.
  - Left `232px` Chrome rail (`bg-bg-chrome border-r border-border`): `SearchIcon` search input (`Escape` clears query via `stopPropagation()` when non-empty), live search jump list when query is non-empty, or categorized `应用偏好` (`general`, `playback`, `about`) & `AI 与扩展` (`providers`, `skills`, `mcp`) `role="tab"` list with Lucide icons (`SettingsIcon`, `Volume2Icon`, `InfoIcon`, `ServerIcon`, `ZapIcon`, `PlugIcon`).
  - Right column: `40px` `BreadcrumbHeader` (`role="navigation"`, pure breadcrumbs with `ChevronRightIcon`, contextual header actions, `<Dialog.Close>` `XIcon` `Close` button — zero `←`/`→` buttons!) + `role="tabpanel"` scrollable body using `HairlineSection`, `HairlineRow`, `SegmentedControl`, `MonochromeSwitch`, cache usage progress meter + `id="settings-cache-limit"` `<select>`, 9-row component versions, and diagnostics controls for `general`/`playback`/`about`.

- [ ] **Step 5: Run `app-root.test.tsx` and `workbench.test.tsx` to verify pass**

Run: `npx vitest run --project browser tests/renderer/app-root.test.tsx tests/renderer/workbench.test.tsx`
Expected: PASS (0 failures, fixed S1 rect `< 1px` across all tabs, Light/Dark `axe-core` clean).

---

### Task 6: Providers Settings Tab (`P1` Master-Detail + `B3-a` Hairline + Pure Breadcrumbs)

**Files:**
- Modify: `src/components/settings/providers-settings-tab.tsx`
- Modify: `tests/renderer/ai-workbench.test.tsx:458-496,731-820,1322-1382`

**Interfaces:**
- Consumes: `useSetSettingsHeader` from `src/components/settings/settings-header-context.tsx`, `HairlineSection`, `HairlineRow`, `MonochromeSwitch`, `SegmentedControl`, `StatusBadge` from `src/components/ui/scheme-b-primitives.tsx`, all existing `providers.*` RPC methods.
- Preserves: All Zod/URL/loopback validations, `kind` (`openai`, `openai-compatible`, `anthropic`, `gemini`, `ollama`), `apiDialect`, `allowInsecureHttp`, write-only keychain `setApiKey`/`clearApiKey` (never displaying last-4 digits!), `testConnection`, `listModels`, `visibleModels` toggles, custom model add, `setDefault`, `delete`, all error alerts & retries.

- [ ] **Step 1: Update Providers test steps in `tests/renderer/ai-workbench.test.tsx` for `P1` Master-Detail navigation**

Update the 3 Providers test blocks in `tests/renderer/ai-workbench.test.tsx` so they navigate authentically via `P1`:
- Click `+ Add provider` (or preset button like `DeepSeek`) in List view → interact with `role="form" name="Add provider"` in Add view (`Providers › Add provider` breadcrumb visible) → click `Save provider`.
- Click `[data-testid="provider-row-${id}"]` in List view → verify breadcrumb `Providers › <Name>` → exercise `Test connection`, `Fetch models`, `visibleModels` toggle (`MonochromeSwitch`), `Save key`, `Clear`, `Enable provider` switch, `Set as default`, inline error alerts (`--err` styling preserved), `Edit` fields & `Add model`, and `Delete <Name>` returning cleanly to List view.
- Verify clicking parent `Providers` breadcrumb returns from `add`/`detail` to `list`, and switching away to `Playback` then back resets to `list` with zero stale breadcrumbs.

- [ ] **Step 2: Run targeted test block to verify failure before refactor**

Run: `npx vitest run --project browser tests/renderer/ai-workbench.test.tsx -t "Open Settings via CommandCenter|covers Settings keyboard navigation|Providers tab"`
Expected: FAIL (no `+ Add provider` drill-in / `provider-row-*` yet).

- [ ] **Step 3: Refactor `providers-settings-tab.tsx` to `P1` Master-Detail + `B3-a` hairline**

Implement `view: "list" | "detail" | "add"` state inside `ProvidersSettingsTab`:
- Register dynamic `breadcrumbs` and `actions` (`+ Add provider` in `list`, `Set as default` / `Default` badge in `detail`) into `SettingsHeaderContext`.
- Render `list` (`Default provider` hairline section, `Configured providers` hairline rows `provider-row-${id}` showing kind badge, honest `Key configured`/`No key configured`/`Keyless` `StatusBadge`, `MonochromeSwitch` for `enabled`, `ChevronRightIcon`; plus `Quick presets` section + empty state), `add` (5 quick presets + full validated hairline form), and `detail` (`enabled` + `Test connection` section, connection/protocol/`apiDialect`/`allowInsecureHttp` editable hairline form, write-only keychain `setApiKey`/`clearApiKey` section, `defaultModel` + `Fetch models` + model search + per-model `visibleModels` `MonochromeSwitch` + star default + custom model add, danger `Delete provider` section with confirmation).

- [ ] **Step 4: Run `ai-workbench.test.tsx` Providers tests to verify pass**

Run: `npx vitest run --project browser tests/renderer/ai-workbench.test.tsx`
Expected: PASS (all Providers tests + other existing AI tests green).

---

### Task 7: Skills & MCP Settings Tabs (`E1` Master-Detail + `B3-a`) & Final Verification Gate

**Files:**
- Modify: `src/components/settings/skills-settings-tab.tsx`
- Modify: `src/components/settings/mcp-settings-tab.tsx`
- Modify: `tests/renderer/ai-workbench.test.tsx:497-547,821-967,1400-1449`

**Interfaces:**
- Consumes: `useSetSettingsHeader`, `HairlineSection`, `HairlineRow`, `MonochromeSwitch`, `SegmentedControl`, `StatusBadge`, existing `skills.*` and `mcp.*` RPC endpoints.
- Preserves: Skills search + `All | Built-in | User` segmented filter + `Install from folder` (with `Overwrite`, native picker, error messages, auto-drill to installed skill preview `data-testid="skill-preview-panel"`) + `Remove <name>` for user skills; MCP `Add server`, `Paste JSON Import` (`jsonOverwrite` + `Skipped (N)` reasons), `Connect`/`Disconnect`, OAuth `Authorize`/`Cancel`, `authKind: none|token|headers|oauth`, `Tools (N)` `toolPolicy` switches, `lastError`, and `Delete <Name>`.

- [ ] **Step 1: Update Skills & MCP test steps in `tests/renderer/ai-workbench.test.tsx` for `E1` Master-Detail**

Update the Skills and MCP sections in `tests/renderer/ai-workbench.test.tsx`:
- **Skills (`E1`)**: toggle inline `Install from folder` panel via `[data-testid="skills-install-toggle"]` when needed; verify install validation errors & success auto-opens `detail` (`Skills › <name>`, `data-testid="skill-preview-panel"`), click `Skills` breadcrumb to return to list, use `[data-testid="skill-row-${source}-${name}"]` click to drill into `SKILL.md` detail (`Allowed tools:`, `Directory:`, warning banner, `skills.get` error banner), test `Filter skills…` search, `All`/`Built-in`/`User` segmented radios, `Enable skill` `MonochromeSwitch`, and `Remove <name>`.
- **MCP (`E1`)**: click `Paste JSON Import` header action to drill into `MCP › Import MCP servers from JSON` (`role="form"`), verify `Imported`/`Skipped (N)` & `Overwrite` switch; click `Add server` to drill into `MCP › Add MCP server` (`role="form"`), verify validation (`plain http`, OAuth `clientSecret` without `clientId`) & save creates row and returns to list; click `[data-testid="mcp-server-row-${id}"]` to drill into `detail`, verify `Enable server` switch, `Connect`/`Disconnect`, `Authorize`/`Cancel` OAuth flow, `Tools (N)` `toolPolicy` checkboxes/switches, `Key configured`, edit & `Delete <Name>`.

- [ ] **Step 2: Run `ai-workbench.test.tsx` to verify updated assertions fail prior to E1 refactor**

Run: `npx vitest run --project browser tests/renderer/ai-workbench.test.tsx`
Expected: FAIL on updated `E1` drill-in selectors.

- [ ] **Step 3: Refactor `skills-settings-tab.tsx` and `mcp-settings-tab.tsx` to `E1` + `B3-a`**

- Refactor `skills-settings-tab.tsx`: `view: "list" | "detail"`, register header `breadcrumbs` & collapsible `Install from folder` action (`data-testid="skills-install-toggle"`), use `SegmentedControl` for `All | Built-in | User`, `B3-a` `HairlineSection` + `HairlineRow` list with `MonochromeSwitch`, `StatusBadge` (`Builtin`/`User`/`Override`/warning count), user-only `Remove`, and spacious `SKILL.md` detail page (`data-testid="skill-preview-panel"`).
- Refactor `mcp-settings-tab.tsx`: `view: "list" | "detail" | "add" | "import-json"`, register header `breadcrumbs` & header buttons (`Paste JSON Import`, `Add server` on `list`; `Edit`/`Delete` on `detail`), use `B3-a` hairline rows across list, server detail (`Connect/Disconnect`, OAuth start/cancel banner, editable auth/URL/headers/clientId/clientSecret section, `Tools (N)` `toolPolicy` rows), `Add MCP server` view, and `Import JSON` view.

- [ ] **Step 4: Run full static checks and complete test suites**

Run:
```bash
npm run check && npm run test:types && npm run test:node && npm run test:browser
```
Expected: ALL commands exit `0` — zero TypeScript/oxlint/oxfmt/exemption/breakpoint/i18n errors, all Node tests PASS, and all Browser renderer + `axe-core` tests PASS.
