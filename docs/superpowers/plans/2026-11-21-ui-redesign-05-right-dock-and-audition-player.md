# Plan 05: Full-Height Right Dock Panels (Inspector, Agent, Queue) & Left+Center Slim Audition Player

> **For agentic workers:** REQUIRED SUB-SKILL: Use `superpowers:subagent-driven-development` (recommended) or `superpowers:executing-plans` to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Redesign all three full-height Right Dock panels (**Inspector** with unified top draggable cover card + 4 segments including LRC Lyrics + multi-select 3-state form; **Agent** strictly scoped per worklist project with session switcher, collapsible read/reasoning trace, prominent write result cards, context pill & `/skill` button; **Queue**) and the slim Left+Center frosted **Audition Player Bar**.

**Architecture:** Refactor `InspectorPanel` into a crisp single-vs-multi dispatcher (dropping legacy album/artist/task inspector views), consolidate cover preview & editing into a single `CoverHeroCard` with native drag-drop image support, add a dedicated `LyricsEditor` over `tags["LYRICS"]` synchronized with `playerStore.currentTimeMs`, bind `AgentPanel` session state to `activeWorklistId`, group consecutive read/reasoning events into a collapsible trace while elevating write tool calls to undo-equipped `WriteResultCard`s, and refine `GlobalPlayer` to a calm `56px` Left+Center frosted strip with zero fullscreen Now Playing overlay.

**Tech Stack:** React 19, TanStack Form, TanStack Query, Base UI / shadcn, Paraglide JS 3.2, Vitest + Testing Library.

**Spec:** [docs/superpowers/specs/2026-11-21-music-manage-ui-redesign-design.md](../specs/2026-11-21-music-manage-ui-redesign-design.md) (§8.4, §8.5, §8.6)

## Global Constraints

- Playback is a **lightweight auxiliary audition feature**: NO fullscreen "Now Playing" immersive overlay; Left+Center player bar stays strictly `56px` tall and calm.
- Right Dock stays full window height (`grid-row: 1 / -1`) with tabs `Agent | Inspector | Queue`; selecting tracks NEVER forcibly hijacks an active Agent conversation tab.
- Single-track Inspector preserves explicit `⌘S` save (`source: "ui-single"`), draft persistence across tab/panel close, and system quit protection (`QuitProtection`).
- Embedded lyrics read/write TagLib's `LYRICS` key through the same `tags` baseline & undoable `updateTags` pipeline (no separate storage).
- Switching worklists automatically switches `AgentPanel` to that worklist's project conversations without leaking or cancelling an active run on another worklist unintentionally.

## Review Focus

1. **Draft preservation & `⌘S` scoping in Inspector:** Pressing `⌘S` while Inspector has unsaved changes saves cleanly as 1 undoable batch; pressing `⌘S` when no Inspector changes exist or when a modal dialog is open must not trigger accidental writes; closing Inspector or switching to Agent retains the unsaved draft and prompts restore/discard on return (tested in Task 1).
2. **CUE virtual subtrack cover restriction in Inspector:** Selecting a CUE subtrack disables embedded cover replace/remove/copy with a clear explanation ("CUE split tracks cannot embed cover art; edit `.cue` tags instead") while keeping `.cue` text fields editable (tested in Task 1).
3. **LRC timestamp highlighting without re-render jank:** Parsing `[mm:ss.xx]` timestamps in `LyricsEditor` highlights the active line ONLY when the inspected track matches `playerStore.current.id`, and degrades cleanly to plain multiline text for unsynced lyrics or malformed timestamps (tested in Task 1).
4. **Worklist switch in `AgentPanel`:** Switching from Worklist A to Worklist B immediately loads Worklist B's conversation dropdown and resets the composer context pill to Worklist B without wiping Worklist A's stored messages or losing an unsent draft per worklist (tested in Task 3).
5. **Unplayable `.dff` & CUE slice feedback in `GlobalPlayer`:** Clicking play on a `.dff` track shows an inline dismissible error banner in the player bar (not a blocking modal); playing a CUE subtrack or FFmpeg-transcoded format displays a subtle `Transcoding preview` badge and clicking the track title locates/selects the track in the Inspector (tested in Task 4).

---

## File Structure

- `src/components/dock/`:
  - Modify `inspector-panel.tsx`: Dispatch exclusively on `null | "track" | "multi" | "multi-matching" | "multi-range"` (delete obsolete `inspector/{album,artist,task}-inspector.tsx` & `track-list.tsx`).
  - Create `inspector/cover-hero-card.tsx`: Unified top `88×88px` draggable cover card with hover actions (Replace / Copy from track / Remove / View full-size lightbox), dimensions/bytes metadata, pending change chip, and CUE/read-only guard.
  - Create `inspector/lyrics-editor.tsx`: LRC parser, `.lrc` file import button, clear button, monospace/plain toggle, and live synced-line highlight when auditioning the inspected track.
  - Modify `inspector/single-inspector.tsx`: `CoverHeroCard` + 4-segment `role="tablist"` (`Common Tags` / `All Tags` / `Lyrics` / `File & Specs` using `TAB_TARGET_CLASS`) + sticky explicit `⌘S` Save/Reset/Undo bar + "Copy path" & "Reveal in Finder/Explorer".
  - Modify `inspector/multi-inspector.tsx`: Selection summary card (`useSelectionSummary` with exact `cover_hash` state) + prominent `Open Batch Edit Workbench…` CTA (`dialogStore.openDialog("batch-edit")`) + 3-state quick form (`Keep / Overwrite / Clear`) + batch cover actions.
  - Modify `agent-panel.tsx` & `agent/session.ts`: Scope conversations and drafts by `activeWorklistId`, wire `⤢` expand support and `Settings → Providers` dialog jump on unconfigured provider.
  - Modify `agent/session-header.tsx`: Direct clickable conversation dropdown switcher + provider/model badge + `+ New conversation` button + `Stop` button.
  - Create `agent/tool-group.tsx` & `agent/write-result-card.tsx`, modify `agent/message-stream.tsx`: Collapse consecutive read-only tool calls + reasoning summaries into one expandable trace row; render write tools (`update_tags`, `set_cover`, `transcode`, `import_paths`, `remove_from_worklist`) as highlighted `WriteResultCard`s with affected count, inline `Undo`, and `View details` (opens `HistoryDialog` on `batchId`).
  - Modify `agent/composer.tsx`: Project context pill (`Project: <Worklist> · N selected` with dismissible selection `×`) + explicit `/ Skill` picker button next to Send/Stop.
  - Modify `queue-panel.tsx` & `queue/{queue-list,recent-list}.tsx`: Clean Native Sea styling + drag & keyboard reorder + remove + clear.
- `src/components/layout/global-player.tsx`: Slim `56px` frosted Left+Center audition bar (`38×38px` cover + clickable track title locating in Inspector + codec/transcoding/unplayable pill + prev/play-pause/next + wide scrubber + tabular clock + volume + Queue tab button with badge).

---

### Task 1: Redesigned Single-Track Inspector (Unified Cover Card + 4 Segments incl. LRC Lyrics + `⌘S` Bar)

**Files:**
- Create: `src/components/dock/inspector/cover-hero-card.tsx`
- Create: `src/components/dock/inspector/lyrics-editor.tsx`
- Modify: `src/components/dock/inspector/single-inspector.tsx`
- Modify: `src/components/dock/inspector/tags-editor.tsx`
- Modify: `messages/parts/inspector.{en,zh-CN}.json`
- Test: `tests/inspector/single-inspector-redesign.test.tsx`

**Interfaces:**
- Consumes: `useUpdateTags`, `useUndoBatch`, `inspectorDrafts`, `playerStore`, `dialogStore` (`openDialog("history", { batchId })`).
- Produces:
  - `CoverHeroCard({ detail, cover, readOnly, onChange })`
  - `LyricsEditor({ value, readOnly, isPlayingThisTrack, currentTimeMs, onChange })` + pure `parseLrcLines(text: string): LrcLine[]`
  - `SingleInspector({ detail })` with 4 accessible tabs (`common`, `all-tags`, `lyrics`, `file`).

- [ ] **Step 1: Write failing tests in `tests/inspector/single-inspector-redesign.test.tsx`**

Cover:
1. Renders exactly ONE cover preview (`CoverHeroCard`) at top with dimensions/size and drag-drop / Replace / Copy / Remove actions (no duplicate cover section); CUE track disables cover actions with clear explanation.
2. 4 segmented tabs (`Common Tags`, `All Tags`, `Lyrics`, `File & Specs`) switch cleanly via click and ArrowLeft/Right; `Common Tags` groups `Year / Track / Disc` in compact grids and marks dirty fields; `File & Specs` displays full audio specs + Copy path & Reveal buttons.
3. `Lyrics` tab edits `tags["LYRICS"]`, imports `.lrc` text, highlights the active timestamped line when `playerStore.current?.id === detail.row.id`, and saves via `⌘S` together with common tag edits in 1 undoable `ui-single` batch.
4. Draft survives unmount/remount and prompts Restore/Discard.

- [ ] **Step 2: Run test to verify failure**

Run: `npx vitest run tests/inspector/single-inspector-redesign.test.tsx`
Expected: FAIL (`cover-hero-card.tsx` / `lyrics-editor.tsx` missing).

- [ ] **Step 3: Implement `CoverHeroCard`, `LyricsEditor`, and 4-segment `SingleInspector`**

- Implement `cover-hero-card.tsx` (handles HTML5 image drop + Tauri native image picker + lightbox preview + CUE/read-only disabled state).
- Implement `lyrics-editor.tsx` (`parseLrcLines`, `.lrc` import via native/file input, clear button, synced active-line highlight).
- Refactor `single-inspector.tsx` to unify `tags["LYRICS"]` into the single baseline `TagValues` map, bind `⌘S` / `Ctrl+S` when dirty and no modal dialog is open, and pin the Save/Reset/Undo bar at the bottom of the full-height dock.

- [ ] **Step 4: Run inspector tests**

Run: `npm run i18n:compile && npx vitest run tests/inspector/single-inspector-redesign.test.tsx`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add src/components/dock/inspector/ messages/parts/inspector.{en,zh-CN}.json tests/inspector/single-inspector-redesign.test.tsx
git commit -m "feat(inspector): redesign single-track inspector with unified cover card, 4 segments, and LRC lyrics"
```

---

### Task 2: Redesigned Multi-Select Inspector & Removal of Legacy Album/Artist/Task Inspector Views

**Files:**
- Modify: `src/components/dock/inspector/multi-inspector.tsx`
- Modify: `src/components/dock/inspector-panel.tsx`
- Delete: `src/components/dock/inspector/album-inspector.tsx`, `artist-inspector.tsx`, `task-inspector.tsx`, `track-list.tsx`
- Modify: `src/app/stores/selection-store.ts` (remove unused `ExplicitInspectorContext` for album/artist/task)
- Test: `tests/inspector/multi-inspector-redesign.test.tsx`

**Interfaces:**
- Consumes: `useSelectionSummary`, `useUpdateTags`, `useSetCover`, `dialogStore`.
- Produces:
  - `MultiInspector` displaying exact `cover_hash` cover summary (`Same` / `Mixed` / `None`), primary `Open Batch Edit Workbench…` CTA, 3-state quick form (`Keep / Overwrite / Clear`), and quick batch cover controls.

- [ ] **Step 1: Write failing tests in `tests/inspector/multi-inspector-redesign.test.tsx`**

Cover:
1. Displays selection count, format breakdown, total duration, and exact `Same / Mixed / None` cover badge from `useSelectionSummary`.
2. Clicking `Open Batch Edit Workbench…` calls `dialogStore.openDialog("batch-edit")`.
3. 3-state quick fields distinguish `Keep` (omitted), `Overwrite` (value submitted), and `Clear` (`values: []` submitted) with `source: "ui-batch"`.

- [ ] **Step 2: Run test to verify failure**

Run: `npx vitest run tests/inspector/multi-inspector-redesign.test.tsx`
Expected: FAIL (`Open Batch Edit Workbench` button & 3-state clear toggle missing).

- [ ] **Step 3: Implement redesigned `MultiInspector`, clean `InspectorPanel`, and prune obsolete views**

- Refactor `MultiInspector` to consume `useSelectionSummary` (fast for up to 10,000 tracks without sequential `tracks_get` cover extraction) and reuse the shared 3-state field control from Plan 04.
- Clean `inspector-panel.tsx` and `selection-store.ts` of legacy album/artist/task explicit contexts.

- [ ] **Step 4: Run inspector & selection store tests**

Run: `npx vitest run tests/inspector/ tests/stores/`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add src/components/dock/ src/app/stores/selection-store.ts tests/inspector/multi-inspector-redesign.test.tsx
git commit -m "feat(inspector): upgrade multi-select inspector with cover_hash summary, 3-state quick edit, and batch workbench CTA"
```

---

### Task 3: Project-Scoped AI Agent Panel (Direct Session Switcher, Collapsible Read Trace, Write Cards & `/Skill` Picker)

**Files:**
- Create: `src/components/dock/agent/tool-group.tsx`
- Create: `src/components/dock/agent/write-result-card.tsx`
- Modify: `src/components/dock/agent/session.ts`
- Modify: `src/components/dock/agent/session-header.tsx`
- Modify: `src/components/dock/agent/message-stream.tsx`
- Modify: `src/components/dock/agent/composer.tsx`
- Modify: `src/components/dock/agent/context.ts`
- Modify: `src/components/dock/agent-panel.tsx`
- Modify: `src/app/stores/agent-context.ts`
- Modify: `messages/parts/agent.{en,zh-CN}.json`
- Test: `tests/agent-panel/agent-project-redesign.test.tsx`

**Interfaces:**
- Consumes: `useConversations(activeWorklistId)`, `useCreateConversation`, `useSendMessage`, `useUndoBatch`, `useSlashCommands`, `dialogStore` (`openDialog("settings", { section: "providers" })`, `openDialog("history", { batchId })`).
- Produces:
  - `isWriteTool(name: string): boolean` (`update_tags`, `set_cover`, `transcode`, `import_paths`, `remove_from_worklist`, `undo_edit`).
  - `ToolTraceGroup({ steps, running })` (collapses consecutive read tools + reasoning into 1 expandable line).
  - `WriteResultCard({ tool })` (elevated summary card with affected count, inline `Undo`, and `View details`).

- [ ] **Step 1: Write failing tests in `tests/agent-panel/agent-project-redesign.test.tsx`**

Cover:
1. Header renders clickable conversation dropdown switcher + `+ New conversation` button directly (not hidden in `⋮`), listing only conversations for `activeWorklistId`; switching worklist switches active conversation list and resets context pill to `Project: <WorklistName>`.
2. Unconfigured provider empty state opens `SettingsDialog` directly at `providers` section; configured empty state shows 3 worklist-scoped clickable prompt examples.
3. Message stream collapses 3 consecutive read-only tools + reasoning into 1 collapsed trace row (`Executed 3 steps ▾`, expandable on click), while rendering `update_tags` as a prominent `WriteResultCard` with working inline `Undo` and `View details` opening `HistoryDialog` at that `batchId`.
4. Composer displays `Project: <Worklist> · 3 selected` pill where clicking `×` drops only the selected-track filter (keeping worklist project isolation), and clicking the `/ Skill` button opens the slash-command picker popup.

- [ ] **Step 2: Run test to verify failure**

Run: `npx vitest run tests/agent-panel/agent-project-redesign.test.tsx`
Expected: FAIL (`tool-group.tsx` / `write-result-card.tsx` missing).

- [ ] **Step 3: Implement project-scoped `AgentPanel`, `SessionHeader`, `ToolTraceGroup`, `WriteResultCard`, and `Composer`**

- Update `agent/session.ts` and `agent-context.ts` to key active conversation and drafts per `worklistId`.
- Implement `tool-group.tsx` and `write-result-card.tsx` and partition tool events cleanly inside `message-stream.tsx`.
- Update `session-header.tsx` (direct switcher dropdown + `+` new session + provider/model chip) and `composer.tsx` (project context pill + `/ Skill` trigger button).
- Update `messages/parts/agent.{en,zh-CN}.json`.

- [ ] **Step 4: Run agent & agent-panel tests**

Run: `npm run i18n:compile && npx vitest run tests/agent-panel/ tests/agent/`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add src/components/dock/agent/ src/components/dock/agent-panel.tsx src/app/stores/agent-context.ts messages/parts/agent.{en,zh-CN}.json tests/agent-panel/agent-project-redesign.test.tsx
git commit -m "feat(agent): redesign Agent panel with worklist project scoping, collapsible traces, write cards, and skill picker"
```

---

### Task 4: Slim Left+Center Frosted Audition Player & Queue Panel Polish

**Files:**
- Modify: `src/components/layout/global-player.tsx`
- Modify: `src/components/dock/queue-panel.tsx`
- Modify: `src/components/dock/queue/queue-list.tsx`
- Modify: `src/components/dock/queue/recent-list.tsx`
- Modify: `messages/parts/player.{en,zh-CN}.json`
- Test: `tests/player/audition-player-redesign.test.tsx`

**Interfaces:**
- Consumes: `usePlayer`, `playerStore`, `selectionStore`, `requestDockTab`, `useQueueEditor`.
- Produces:
  - `GlobalPlayer({ onOpenQueue, onLocateTrack })`: `h-14` (`56px`) `.glass-player` strip spanning Left+Center ONLY, with cover thumb (`38×38px`), clickable track title/artist calling `onLocateTrack(trackId)` (selects track & switches/focuses Inspector), format / `Transcoding preview` / `.dff` unplayable indicator, prev/play-pause/next, wide seekbar (`SLIDER_TARGET_CLASS`), tabular timecodes, volume control, and Queue button showing queued count badge.

- [ ] **Step 1: Write failing tests in `tests/player/audition-player-redesign.test.tsx`**

Cover:
1. Renders `56px` frosted strip with no fullscreen "Now Playing" expand button; shows `38×38px` cover, title/artist, format badge, wide seekbar, volume, and Queue badge count.
2. Clicking the playing track's title/artist calls `onLocateTrack(id)` which selects that track and reveals Inspector.
3. Playing a transcoded/CUE track displays a clear non-blocking transcode indicator; attempting an unplayable `.dff` shows an inline dismissible error banner in the player bar.
4. `QueuePanel` supports drag & keyboard item reorder, single-item remove, clear queue, and clicking a recent item to audition.

- [ ] **Step 2: Run test to verify failure**

Run: `npx vitest run tests/player/audition-player-redesign.test.tsx`
Expected: FAIL (`onLocateTrack` & format badge missing).

- [ ] **Step 3: Implement slim `GlobalPlayer` & polished `QueuePanel`**

- Refine `global-player.tsx` with clean 3-column symmetric Left / Center / Right layout, `SLIDER_TARGET_CLASS` on sliders, clickable locate-track button, codec/transcoding badge, and compact volume disclosure below narrow widths.
- Polish `queue-panel.tsx`, `queue-list.tsx`, and `recent-list.tsx` with Native Sea surfaces, pointer drag-reorder alongside existing keyboard reorder buttons, and accessible `>= 32px` targets.

- [ ] **Step 4: Run player & queue tests**

Run: `npm run i18n:compile && npx vitest run tests/player/ tests/queue/`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add src/components/layout/global-player.tsx src/components/dock/queue-panel.tsx src/components/dock/queue/ messages/parts/player.{en,zh-CN}.json tests/player/audition-player-redesign.test.tsx
git commit -m "feat(player): redesign slim Left+Center frosted audition bar and polish Queue panel"
```
