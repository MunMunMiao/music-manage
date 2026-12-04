# Monochrome Pro AI-Native Music Management Workbench Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Rebuild Music Manage end-to-end in breaking-change / zero-legacy mode into an AI-Native music file management IDE (`Monochrome Pro` Light/Dark design system, top project tabs, 27px high-density flat foobar2000 table, collapsible bottom horizontal properties panel, dedicated right Claude/Cursor-grade AI Agent sidebar, unified 32px audition+status footer, single-layer Settings & AI Extensions Hub, and 5 polished tool dialogs).

**Architecture:** Full-stack cohesive refactor split into 12 independently testable tasks along strict contract seams: Tasks 1–4 update the IPC contract, Rust core/app/Tauri backend, and TS API/fixture layer (adding `edit_batch_diff`, `track_reveal`, `skill_get_content`, `skill_set_enabled`, `skill_reveal_dir`, `conversation_set_model`, provider `enabled/isDefault/visibleModels`, keyless loopback providers, slimmed `LayoutSettings`, and pruning 10 dead legacy IPC commands); Tasks 5–7 build the Monochrome Pro token system, Shell Arch 2, unified 32px Footer (with `playerStore.stop()`), 27px flat table, and bottom horizontal Properties panel; Tasks 8–11 rebuild the dedicated AI sidebar, single-layer Settings & AI Extensions Hub (Providers, Skills, MCP with JSON import), all 5 tool dialogs + `⌘K` palette, and Paraglide i18n; Task 12 locks TDD constraints, runs full Rust/TS/a11y verification, and builds the Release app.

**Tech Stack:** Rust 1.97.1, SeaORM 2.0.4 (SQLite), TagLib, FFmpeg, Tauri 2.12 + `tauri-specta`, React 19, Vite 8, Tailwind CSS 4, Base UI / shadcn 4, TanStack Router / Query / Table v9 / Virtual / Form / Store, Paraglide JS 3.2 (`en`, `zh-CN`), Vitest 5 + Testing Library + `axe-core`, `oxlint`, `oxfmt`.

**Spec:** [docs/superpowers/specs/2026-11-23-monochrome-pro-workbench-design.md](../specs/2026-11-23-monochrome-pro-workbench-design.md)

## Global Constraints

- **Design system:** Monochrome Pro tokens only (`--bg`, `--bg-chrome`, `--bg-panel`, `--bg-elev`, `--bg-subtle`, `--bg-hover`, `--bg-row-alt`, `--bg-sel`, `--bg-play`, `--border`, `--border-strong`, `--fg`, `--fg-2`, `--fg-3`, `--accent`, `--accent-soft`, `--accent-fg`, `--ok`/`--ok-bg`, `--warn`/`--warn-bg`, `--err`/`--err-bg`, `--cue`/`--cue-bg`, `--focus`); zero raw hex in components; delete legacy `--review`, `--review-soft`, `--success`, `--glass-sidebar`, `--glass-player` tokens.
- **Density & layout:** Main table strictly flat (zero album grouping headers), fixed row height `27px`, header `25px`; top bar `38px`; project tabs `31px`; toolbar `35px`; unified single-row footer `32px`; no permanent left sidebar; no separate playback bar; bottom Properties height `192px` default (`148..=380px`); right AI sidebar `380px` default (`320..=680px`, expand toggle `min(580px, 48vw)`); narrow overlay breakpoint `< 1000px` (window min `900×600`).
- **Safety & lifecycle:** Zero disk audio file deletion; `WriteGate` serialization preserved; atomic temp-copy + read-back tag writes; `overscroll-none` on every internal scrollport (no `overscroll-contain`); macOS `WKWebView` anti-jelly hardening preserved; offline 3-day JSONL logging & Diagnostics ZIP export preserved; API keys & MCP secrets remain keychain-only (last-4 only in UI).
- **Zero fake controls & zero nested modals:** Every switch/action is backed by real state/IPC; Settings (`⌘,`) never opens nested `ProviderFormDialog` / `InstallSkillDialog` / `McpFormDialog` modals.
- **A11y & i18n:** WCAG 2.1 AA contrast (`--fg-3` `#737373` light / `#8A8A8A` dark), full keyboard reachability + `role="separator"` resize handles + Escape focus restoration, `prefers-reduced-motion` support, Windows Forced Colors fallback, and 100% `en` / `zh-CN` Paraglide parity with 0 dead keys.
- **Verification gates:** `npm run check`, `npm test`, `npm run build`, `cargo test --workspace`, `cargo test --manifest-path src-tauri/Cargo.toml`, `cargo clippy --workspace --all-targets -- -D warnings`.

## Review Focus

1. **Disabled provider on an active conversation & mid-run model switch:** Sending to an existing conversation whose provider was just disabled must fail with `conflict` (`reason: "provider-disabled"`) and guide inline model switching in the Composer; calling `conversation_set_model` while a run is active must fail with `busy` without corrupting conversation state. *(Pinned in Task 2 & Task 8)*
2. **CUE virtual track reveal & missing-file path admission:** `track_reveal` on a CUE track whose `.cue` sheet exists reveals the `.cue` file; if `.cue` was removed but the underlying audio file exists, it falls back to the audio file; if neither exists or the ID is unknown, it returns `not-found` without invoking the OS file manager. *(Pinned in Task 3)*
3. **Disabled skill leakage across `/slash` and Agent runs:** Disabling a built-in or user skill via `skill_set_enabled(name, false)` must remove it from `slash_commands_list()`, reject `activate_skill` / exclude it from the active `SkillSet` during `agent_run`, and survive app restart. *(Pinned in Task 3 & Task 8)*
4. **MCP live-server `busy` lock during toggle-OFF, inline edit, and JSON bulk import:** When a server is `Connected` / `Connecting` / `Authorizing`, toggling it OFF, saving inline edits, or overwriting it via Paste JSON import must orchestrate `mcp_disconnect → mcp_server_save` rather than surfacing a raw `busy` error; JSON import containing unsupported `stdio` entries must surface a clear per-entry skip notice while importing valid HTTP servers. *(Pinned in Task 9)*
5. **Narrow viewport (`< 1000px`) AI overlay, footer stop/idle transitions, and `overscroll-none` enforcement:** Closing the narrow AI overlay with `Escape` must restore focus cleanly without swallowing nested popup `Escape`; clicking Footer Stop must abort in-flight playback, clear `current`, and reset position to `0` (idle state); no scrollport may regress to `overscroll-contain` or exceed the `32px` unified footer height. *(Pinned in Task 6 & Task 12)*

---

## File Structure

### Backend & Contract (Rust / Tauri / IPC)
- **Modify:** `docs/superpowers/specs/2026-11-15-ipc-contract.md` (single source of truth for `gen-api-types` & `gen-api-rust`)
- **Regenerate:** `crates/api/src/types.rs`, `src/lib/api/types.ts`, `src/lib/api/bindings.ts`
- **Modify:** `crates/core/src/entity/provider.rs` (add `enabled`, `is_default`, `visible_models`), `crates/core/src/library/mod.rs` (only if helper needed)
- **Modify:** `crates/app/src/settings.rs` (new `LayoutSettings`, new 9-col `LibrarySettings` defaults, `disabled_skills` storage)
- **Modify:** `crates/app/src/providers/{mod.rs,models.rs,http.rs,url.rs}` (persist `enabled/is_default/visible_models`, `requires_key`, keyless loopback support)
- **Modify:** `crates/app/src/conversations/{commands.rs,provider_pick.rs}` (`conversation_create` model param, `conversation_set_model`, disabled-provider / keyless-loopback rules)
- **Modify:** `crates/app/src/agent_run/{model.rs,send.rs,context.rs}` (disabled-provider rejection, keyless loopback, filtered enabled `SkillSet`, slimmed `AgentContext`)
- **Modify:** `crates/app/src/skills.rs` (`skill_get_content`, `skill_set_enabled`, `skill_reveal_dir`, enabled filtering in `skills_list` / `slash_commands_list`)
- **Modify:** `crates/app/src/edit/{batches.rs,commands.rs}` (add `edit_batch_diff(batch_id)`)
- **Modify:** `crates/app/src/library.rs`, `crates/app/src/import.rs`, `crates/app/src/roots.rs` (add `track_reveal`; delete 10 dead IPC methods & `roots.rs` if unused)
- **Modify:** `src-tauri/src/{lib.rs,commands/*}` (register new commands, remove 10 dead commands, wire `track_reveal` & `skill_reveal_dir`)
- **Modify:** `src/lib/api/{client.ts,tauri-api.ts,hooks.ts}`, `src/lib/api/fixture/*` (align TS API, React Query hooks, and deterministic browser/test fixtures)

### Frontend Architecture & Modules
- **Modify:** `src/styles/{tokens.css,app.css,workspace-grid.css,shell-overlay.css}` (Monochrome Pro Light/Dark tokens, Arch 2 shell CSS, `< 1000px` AI overlay)
- **Modify:** `src/app/{layout-state.ts,layout-store.ts,app-shell.tsx,router.tsx,player-store.ts}`, `src/lib/player-engine.ts` (`stop()` method, slimmed layout state, Arch 2 shell wiring)
- **Delete:** `src/app/page-registry.ts` (or trim dead `DockTabId`/`PageId`), `src/components/layout/{worklists-rail.tsx,panel-tabs.tsx,right-dock.tsx,global-player.tsx,shell-reopen-buttons.tsx}`, `src/components/dock/dock-empty-state.tsx`, `src/components/settings/providers/provider-form.tsx`, `src/components/settings/skills/install-skill-dialog.tsx`, `src/components/settings/mcp/mcp-form.tsx`
- **Create:**
  - `src/components/layout/top-titlebar.tsx` (38px bar: macOS traffic-light inset, project dropdown manager, `⌘K` trigger, settings/panel toggles)
  - `src/components/layout/project-tabs-bar.tsx` (31px foobar2000 playlist tabs: drag-reorder, inline rename, context menu, external drop import, `+` inline create)
  - `src/components/layout/unified-footer.tsx` (32px single-row audition transport + clickable locate + slim seek + volume popover + foobar specs + counts + AI/MCP status pill)
  - `src/components/properties/bottom-properties-panel.tsx` (collapsible resizable horizontal 4-col single-select 4-tab + multi-select summary/quick-batch panel)
  - `src/components/ai/ai-sidebar.tsx` (dedicated right AI sidebar: session dropdown/history/new/expand-width, empty starters, modern stream, floating composer with grouped model selector, `/skill` popover, MCP pill)
  - `src/components/settings/mcp/mcp-json-import.ts` (pure parser + validation for `{ mcpServers }` JSON bulk import)
- **Modify:**
  - `src/components/pages/library-page.tsx`, `src/components/library/{library-header.tsx,track-table.tsx,use-columns.ts,track-context-menu.tsx,bulk-action-bar.tsx,health-cell.tsx,batch-edit-dialog.tsx,transcode-dialog.tsx}` (27px flat rows, 9 default columns, single-row toolbar, real `track_reveal`, Monochrome Pro styling)
  - `src/components/dock/agent/{message-stream.tsx,composer.tsx,session-header.tsx,tool-group.tsx,write-result-card.tsx,panel-states.tsx}` (Claude/Cursor craft + `edit_batch_diff` inline diff cards + model switcher + disabled-provider banner)
  - `src/components/settings/{settings-dialog.tsx,settings-navigation.tsx}`, `src/components/settings/providers/providers-section.tsx`, `src/components/settings/skills/skills-section.tsx`, `src/components/settings/mcp/mcp-section.tsx`, `src/components/settings/{general,playback,about}/*` (single-layer zero-nested-modal Hub)
  - `src/components/organize/organize-files-dialog.tsx`, `src/components/duplicates/duplicates-dialog.tsx`, `src/components/layout/command-palette.tsx` (Monochrome Pro overhaul)
  - `messages/parts/*.{en,zh-CN}.json` (full bilingual keys, zero dead keys)

---

### Task 1: Breaking IPC Contract & Generated Type Foundations

**Files:**
- Modify: `docs/superpowers/specs/2026-11-15-ipc-contract.md`
- Regenerate: `crates/api/src/types.rs`, `src/lib/api/types.ts`
- Modify: `crates/api/src/manual.rs`, `crates/api/src/lib.rs`, `crates/api/tests/wire.rs`, `crates/api/tests/contract_equivalence.rs`, `crates/api/tests/adversarial_wire.rs`
- Test: `crates/api/tests/contract_equivalence.rs`, `tests/api/generator.test.ts`

**Interfaces:**
- Produces (in `mm_api` & `src/lib/api/types.ts`):
  - `LayoutSettings { aiOpen: boolean; aiWidth: number; propertiesOpen: boolean; propertiesHeight: number }`
  - `Provider { ...; enabled: boolean; isDefault: boolean; visibleModels: string[]; requiresKey: boolean }`
  - `ProviderInput { ...; enabled: boolean; isDefault: boolean; visibleModels: string[] }`
  - `SkillInfo { ...; enabled: boolean }`
  - `SkillContent { name: string; source: SkillSource; body: string; rawMarkdown: string; resources: string[]; dirPath: string | null }`
  - `EditBatchTrackDiff { trackId: TrackId; fileName: string; title: string | null; diffs: FieldDiff[]; coverChanged: boolean }`
  - `EditBatchDiff { batchId: BatchId; tracks: EditBatchTrackDiff[] }`
  - `AgentContext { worklistId: WorklistId | null; worklistName: string | null; selectedTracks: SelectedTracks | null }`
  - Removes: `DockTabId`, `PageId`, `InspectorContext`, `AlbumId`, `AlbumQuery`, `AlbumSummary`, `AlbumDetail`, `ArtistId`, `ArtistQuery`, `ArtistSummary`, `ArtistDetail`, `RootId`, `LibraryRoot`, `RemoveResult`, plus the 10 dead commands (`albums_list`, `album_get`, `artists_list`, `artist_get`, `roots_list`, `roots_add`, `roots_remove`, `library_rescan`, `library_import_paths`, `library_remove_tracks`).
  - Adds commands: `edit_batch_diff`, `track_reveal`, `skill_get_content`, `skill_set_enabled`, `skill_reveal_dir`, `conversation_set_model`; extends `conversation_create(worklistId, providerId, model: string | null)`.

- [ ] **Step 1: Write failing contract-wire test assertions**
  Add assertions in `crates/api/tests/wire.rs` for round-tripping `LayoutSettings { ai_open: true, ai_width: 380, properties_open: true, properties_height: 192 }`, `SkillContent`, `EditBatchDiff`, `Provider` (`enabled`, `is_default`, `visible_models`, `requires_key`), and slimmed `AgentContext` (`worklist_id`, `worklist_name`, `selected_tracks`).
- [ ] **Step 2: Run test to verify it fails**
  Run: `cargo test -p mm-api --test wire`
  Expected: FAIL (missing fields/types in `mm_api`).
- [ ] **Step 3: Update `docs/superpowers/specs/2026-11-15-ipc-contract.md` and regenerate types**
  Edit sections 3 and 4 of `2026-11-15-ipc-contract.md` per the Produces list above, then run:
  `node scripts/gen-api-rust.mjs && node scripts/gen-api-types.mjs`
  Update `crates/api/src/manual.rs` / `crates/api/src/lib.rs` exports if any removed/added type is re-exported manually.
- [ ] **Step 4: Run `mm-api` and generator verification tests**
  Run: `cargo test -p mm-api && node scripts/gen-api-rust.mjs --check && node scripts/gen-api-types.mjs --check`
  Expected: PASS (`contract_equivalence` and `wire` green).
- [ ] **Step 5: Commit**
  ```bash
  git add docs/superpowers/specs/2026-11-15-ipc-contract.md crates/api src/lib/api/types.ts
  git commit -m "feat(api): update breaking IPC contract for Monochrome Pro workbench"
  ```

---

### Task 2: Rust Providers, Keyless Loopback & Conversations Model Switching

**Files:**
- Modify: `crates/core/src/entity/provider.rs`
- Modify: `crates/app/src/providers/{mod.rs,models.rs,http.rs,url.rs}`
- Modify: `crates/app/src/conversations/{commands.rs,provider_pick.rs}`
- Modify: `crates/app/src/agent_run/{model.rs,send.rs,context.rs}`
- Test: `crates/app/tests/conversations.rs`, `crates/app/tests/adversarial_a2_providers.rs`, `crates/app/tests/agent_run.rs`

**Interfaces:**
- Consumes: Task 1 `mm_api::{Provider, ProviderInput, AgentContext, Conversation}`
- Produces:
  - `App::provider_save(&self, input: ProviderInput) -> Result<Provider, AppError>` (persists `enabled`, `is_default` atomically clearing other defaults, `visible_models`, computes `requires_key = !is_loopback_base_url(base_url)`)
  - `App::conversation_create(&self, worklist_id: WorklistId, provider_id: Option<ProviderId>, model: Option<String>) -> Result<Conversation, AppError>`
  - `App::conversation_set_model(&self, id: ConversationId, provider_id: ProviderId, model: String) -> Result<Conversation, AppError>` (rejects `busy` while active run exists, rejects disabled provider with `conflict` `{ reason: "provider-disabled" }`, rejects empty model with `invalid-argument`, allows cross-protocol switch and keyless loopback)
  - `App::message_send` rejects disabled bound provider with `conflict` `{ reason: "provider-disabled" }` and accepts keyless loopback providers without `Authorization` header.

- [ ] **Step 1: Write failing Rust tests covering provider fields, keyless loopback, disabled-provider send rejection, and `conversation_set_model`**
  Add tests in `crates/app/tests/conversations.rs` and `crates/app/tests/adversarial_a2_providers.rs`:
  - `provider_save_persists_enabled_default_and_visible_models` (setting second provider `is_default: true` clears first)
  - `loopback_ollama_provider_tests_and_chats_without_api_key` (`requires_key == false`, `conversation_create` succeeds with no keychain entry)
  - `disabled_provider_rejects_new_and_existing_conversation_send` (`message_send` returns `ErrorCode::Conflict` with `params["reason"] == "provider-disabled"`)
  - `conversation_set_model_switches_across_protocols_and_rejects_busy_run` (switches `Anthropic` → `OpenaiChat`, persists row, rejects active run with `ErrorCode::Busy`)
- [ ] **Step 2: Run tests to verify they fail**
  Run: `cargo test -p mm-app --test conversations --test adversarial_a2_providers`
  Expected: FAIL (missing entity columns and `conversation_set_model`).
- [ ] **Step 3: Implement schema & app logic across `crates/core` and `crates/app`**
  Add `enabled: bool` (default `true`), `is_default: bool` (default `false`), `visible_models: Json` (default `[]`) to `provider::Model`; implement `is_loopback_base_url` in `providers/url.rs`; skip keychain check & `Authorization` header for loopback URLs when key absent; implement `conversation_set_model`, `provider_pick` priority (`enabled && is_default` → recent enabled → sole enabled), disabled-provider guard in `agent_run/model.rs`, and slimmed `AgentContext` handling in `agent_run/context.rs`.
- [ ] **Step 4: Run provider, conversation, and agent tests**
  Run: `cargo test -p mm-core -p mm-app --test conversations --test conversations_worklist --test adversarial_a2_providers --test agent_run --test agent_worklist_project`
  Expected: PASS.
- [ ] **Step 5: Commit**
  ```bash
  git add crates/core crates/app
  git commit -m "feat(app): add provider enable/default/models, keyless loopback, and conversation_set_model"
  ```

---

### Task 3: Rust Skills Content/Enable, `edit_batch_diff`, `track_reveal`, New Settings & Dead IPC Pruning

**Files:**
- Modify: `crates/app/src/settings.rs`
- Modify: `crates/app/src/skills.rs`, `crates/app/src/agent_run/send.rs`
- Modify: `crates/app/src/edit/{batches.rs,commands.rs}`
- Modify: `crates/app/src/library.rs`, `crates/app/src/import.rs`, `crates/app/src/lib.rs`
- Delete: `crates/app/src/roots.rs` (if zero internal callers remain; keep `crates/core` DB helpers used by `crates/tools`)
- Test: `crates/app/tests/{skills.rs,settings.rs,edit.rs,batch_rules_and_history.rs,contract_surface.rs,library.rs}`

**Interfaces:**
- Consumes: Task 1 `mm_api::{LayoutSettings, LibrarySettings, SkillContent, SkillInfo, EditBatchDiff}`, `Host::reveal_in_file_manager`
- Produces:
  - `App::skill_get_content(&self, name: String) -> Result<SkillContent, AppError>`
  - `App::skill_set_enabled(&self, name: String, enabled: bool) -> Result<SkillInfo, AppError>` (persists `settings.disabled_skills`; `slash_commands_list` & `agent_run` filter disabled skills)
  - `App::skill_reveal_dir(&self, name: String) -> Result<(), AppError>` (user skills only; built-in returns `invalid-argument`)
  - `App::edit_batch_diff(&self, batch_id: BatchId) -> Result<EditBatchDiff, AppError>`
  - `App::track_reveal(&self, id: TrackId) -> Result<(), AppError>` (CUE → `.cue` file if exists, else underlying audio file; missing → `not-found`)
  - `LayoutSettings` defaults `{ ai_open: true, ai_width: 380, properties_open: true, properties_height: 192 }` with clamping `ai_width: 320..=680`, `properties_height: 148..=380`; `LibrarySettings` default 9 columns `["title","artist","album","trackNo","year","format","health","duration","path"]`.
  - Removes the 10 dead IPC methods from `App`.

- [ ] **Step 1: Write failing Rust tests for skills enable/content, `edit_batch_diff`, `track_reveal` (incl. CUE fallback), and new `LayoutSettings` defaults**
  Add tests in `crates/app/tests/skills.rs`, `crates/app/tests/settings.rs`, `crates/app/tests/edit.rs`, and `crates/app/tests/library.rs`:
  - `skill_get_content_returns_builtin_and_user_markdown`
  - `skill_set_enabled_false_hides_from_slash_commands_and_agent_skillset_across_reload`
  - `edit_batch_diff_returns_per_track_before_after_and_cover_changed`
  - `track_reveal_prefers_cue_sheet_falls_back_to_audio_and_rejects_missing`
  - `layout_settings_clamps_ai_width_and_properties_height_and_falls_back_from_legacy_json`
- [ ] **Step 2: Run tests to verify they fail**
  Run: `cargo test -p mm-app --test skills --test settings --test edit --test library`
  Expected: FAIL.
- [ ] **Step 3: Implement backend commands, settings defaults, and prune the 10 dead IPC methods**
  Implement the 5 new `App` methods, filter disabled skills when loading/building the Agent `SkillSet` and `slash_commands_list`, update `settings.rs` defaults & validation, remove the 10 dead IPC methods from `App` (updating `crates/app/tests/contract_surface.rs` and deleting dead `roots.rs`/`adversarial_roots.rs` tests for removed IPC commands while preserving all `crates/tools` Agent tool tests).
- [ ] **Step 4: Run full Rust workspace test suite**
  Run: `cargo test --workspace`
  Expected: PASS across all workspace crates (`mm-core`, `mm-api`, `mm-edit`, `mm-media`, `mm-skills`, `mm-session`, `mm-tools`, `mm-mcp`, `mm-agent`, `mm-app`).
- [ ] **Step 5: Commit**
  ```bash
  git add crates
  git commit -m "feat(app): add skills content/enable, edit_batch_diff, track_reveal, new layout settings, and prune legacy IPC"
  ```

---

### Task 4: Tauri Shell Commands, Regenerated Bindings & TS API / Fixture Layer

**Files:**
- Modify: `src-tauri/src/{lib.rs,bindings.rs,commands/edit.rs,commands/library.rs,commands/skills.rs,commands/conversations.rs,commands/mod.rs}`
- Regenerate: `src/lib/api/bindings.ts`
- Modify: `src/lib/api/{client.ts,tauri-api.ts,hooks.ts}`, `src/lib/api/fixture/{index.ts,library.ts,edit.ts,providers.ts,skills.ts,agent.ts,settings.ts}`
- Delete: `src/lib/api/fixture/library-roots.ts`
- Test: `src-tauri/tests/{contract_surface.rs,bindings_export.rs,bindings_equivalence.rs,w6c_fix2_reveal.rs}`, `tests/api/{contract-surface.test.ts,skills-mcp.test.ts,edit.test.ts,settings-app.test.ts,agent.test.ts}`

**Interfaces:**
- Consumes: Task 2 & Task 3 `App` methods
- Produces:
  - Tauri commands + `Api` methods + React Query hooks:
    - `useEditBatchDiff(batchId)`
    - `useRevealTrack()` (`api.trackReveal`)
    - `useSkillContent(name)` (`api.skillGetContent`)
    - `useSetSkillEnabled()` (`api.skillSetEnabled`)
    - `useRevealSkillDir()` (`api.skillRevealDir`)
    - `useSetConversationModel()` (`api.conversationSetModel`)
    - Updated `useCreateConversation` accepting `{ worklistId, providerId, model? }`
  - Removes the 10 pruned commands from `src-tauri`, `client.ts`, `tauri-api.ts`, `hooks.ts`, and `fixture/*`.

- [ ] **Step 1: Update `src-tauri` command registrations and export `bindings.ts`**
  Wire `edit_batch_diff`, `track_reveal`, `skill_get_content`, `skill_set_enabled`, `skill_reveal_dir`, `conversation_set_model`, updated `conversation_create`, and remove the 10 pruned Tauri commands from `src-tauri/src/lib.rs` and `src-tauri/src/commands/`. Run `cargo test --manifest-path src-tauri/Cargo.toml --test bindings_export` to regenerate `src/lib/api/bindings.ts`.
- [ ] **Step 2: Write failing TS API & fixture tests for new commands and removed legacy surface**
  Update `tests/api/contract-surface.test.ts`, `tests/api/skills-mcp.test.ts`, `tests/api/edit.test.ts`, and `tests/api/agent.test.ts` to assert all 6 new methods exist in `Api` + fixture + `tauri-api`, disabled skills vanish from `slashCommandsList`, `conversationSetModel` updates the conversation row, and the 10 legacy methods are absent.
- [ ] **Step 3: Run TS API tests to verify they fail**
  Run: `npx vitest run tests/api/`
  Expected: FAIL.
- [ ] **Step 4: Implement `client.ts`, `tauri-api.ts`, `hooks.ts`, and `fixture/*` updates**
  Implement the 6 new methods, update `Provider`/`SkillInfo`/`LayoutSettings`/`AgentContext` fixtures, delete dead legacy fixture code.
- [ ] **Step 5: Verify `src-tauri` tests and TS API tests pass**
  Run: `cargo test --manifest-path src-tauri/Cargo.toml && npx vitest run tests/api/`
  Expected: PASS.
- [ ] **Step 6: Commit**
  ```bash
  git add src-tauri src/lib/api tests/api
  git commit -m "feat(ipc): wire new Tauri commands, regenerate bindings, and align TS API/fixtures"
  ```

---

### Task 5: Monochrome Pro Design System, Tokens, Contrast Gate & Clean Layout State

**Files:**
- Modify: `src/styles/{tokens.css,app.css,workspace-grid.css,shell-overlay.css}`
- Modify: `src/app/{layout-state.ts,layout-store.ts}`, `src/components/layout/layout-metrics.ts`, `src/lib/theme.ts`
- Delete: `src/app/page-registry.ts` (move any remaining shared title helper into `src/app/layout-state.ts`)
- Test: `tests/tokens/contrast.test.ts`, `tests/layout-state.test.ts`, `tests/theme.test.ts`

**Interfaces:**
- Produces:
  - Monochrome Pro CSS custom properties & Tailwind `@theme inline` tokens in `src/styles/tokens.css` (exact spec §5.2 Light & Dark hex/rgba values, `--fg-3` `#737373` light / `#8A8A8A` dark, `--r-sm: 5px`, `--r-md: 7px`, `--r-lg: 11px`)
  - `LayoutState { aiOpen: boolean; aiWidth: number; propertiesOpen: boolean; propertiesHeight: number }`
  - `setAiWidth`, `toggleAiOpen`, `setPropertiesHeight`, `togglePropertiesOpen`, `resetLayoutState`, `parseLayoutState` in `src/app/layout-state.ts`
  - Constants in `layout-metrics.ts`: `AI_WIDTH_DEFAULT = 380`, `AI_WIDTH_MIN = 320`, `AI_WIDTH_MAX = 680`, `PROPS_HEIGHT_DEFAULT = 192`, `PROPS_HEIGHT_MIN = 148`, `PROPS_HEIGHT_MAX = 380`, `AI_OVERLAY_QUERY = "(max-width: 999px)"`

- [ ] **Step 1: Write failing contrast & layout-state tests**
  Update `tests/tokens/contrast.test.ts` to assert every Monochrome Pro foreground/background pair (`--fg`, `--fg-2`, `--fg-3`, `--ok`, `--warn`, `--err`, `--cue` on `--bg`/`--bg-panel`/`--bg-chrome`, `--accent-fg` on `--accent`) meets WCAG 2.1 AA (`>= 4.5:1`) in both Light and Dark, and asserts zero legacy `--sea-*`, `--review`, `--glass-sidebar`, or `--glass-player` tokens exist.
  Rewrite `tests/layout-state.test.ts` for `{ aiOpen, aiWidth, propertiesOpen, propertiesHeight }` clamping (`320..680`, `148..380`) and legacy JSON fallback to defaults.
- [ ] **Step 2: Run tests to verify they fail**
  Run: `npx vitest run tests/tokens/contrast.test.ts tests/layout-state.test.ts tests/theme.test.ts`
  Expected: FAIL.
- [ ] **Step 3: Implement Monochrome Pro tokens, CSS grid/overlay rules, and clean `layout-state.ts`**
  Replace `src/styles/tokens.css` with exact §5.2 values (preserving `light-dark()`, `prefers-color-scheme`, `[data-theme]`, Windows Forced Colors, and `prefers-reduced-motion`); rewrite `workspace-grid.css` & `shell-overlay.css` for the vertical `38px / 1fr / 32px` frame and `< 1000px` AI overlay; rewrite `layout-state.ts` & `layout-metrics.ts`.
- [ ] **Step 4: Run token, theme, and layout tests**
  Run: `npx vitest run tests/tokens/ tests/layout-state.test.ts tests/theme.test.ts`
  Expected: PASS.
- [ ] **Step 5: Commit**
  ```bash
  git add src/styles src/app/layout-state.ts src/app/layout-store.ts src/components/layout/layout-metrics.ts src/app/page-registry.ts tests/tokens tests/layout-state.test.ts tests/theme.test.ts
  git commit -m "feat(ui): introduce Monochrome Pro design tokens and clean Arch 2 layout state"
  ```

---

### Task 6: Shell Arch 2 (Top Titlebar, Project Tabs Bar, Unified 32px Footer & `playerStore.stop()`)

**Files:**
- Modify: `src/lib/player-engine.ts`, `src/app/player-store.ts`
- Create: `src/components/layout/top-titlebar.tsx`, `src/components/layout/project-tabs-bar.tsx`, `src/components/layout/unified-footer.tsx`
- Modify: `src/app/app-shell.tsx`, `src/app/stores/dock-bus.ts` (simplify to `requestAiFocus()` / `requestPropertiesOpen()`), `src/app/router.tsx`
- Delete: `src/components/layout/{worklists-rail.tsx,panel-tabs.tsx,right-dock.tsx,global-player.tsx,shell-reopen-buttons.tsx,workspace-grid.tsx}`
- Test: `tests/player/player-store.test.ts`, `tests/player/unified-footer.test.tsx`, `tests/shell/project-tabs-bar.test.tsx`, `tests/app-shell.test.tsx`

**Interfaces:**
- Consumes: Task 4 worklists/providers/MCP hooks, Task 5 `LayoutState` & Monochrome Pro tokens
- Produces:
  - `PlayerEngine.stop(): void` and `playerStore.stop(): void` (aborts in-flight play request, removes audio `src`, resets `current: null`, `isPlaying: false`, `positionMs: 0`, `status: "idle"`, `error: null`)
  - `<TopTitlebar activeWorklist onSelectWorklist onOpenCommandPalette onOpenSettings propertiesOpen onToggleProperties aiOpen onToggleAi />`
  - `<ProjectTabsBar activeWorklistId onSelectWorklist />` (drag-reorder via `worklistReorder`, double-click inline rename, right-click menu [rename/duplicate/clear/delete], external file/folder drop onto tab via `worklistAddPaths`, `+` inline create)
  - `<UnifiedFooter activeWorklist selectedCount onLocateTrack onOpenSettings />` (`h-8` = `32px`, idle/playing/transcoding/error states, compact transport + Stop + seek + volume disclosure + foobar audio spec + worklist/selection counts + active model & MCP count status button)
  - Global shortcuts in `AppShell`: `⌘K` palette, `⌘,` settings, `⌘B` toggle bottom Properties, `⌘J` toggle/focus right AI, `⌘N` create worklist, `⌘E` batch edit, `⌘R` organize, `Esc` dismiss narrow overlay with focus return.

- [ ] **Step 1: Write failing tests for `playerStore.stop()`, `UnifiedFooter`, `ProjectTabsBar`, and `AppShell` shortcuts/overlay**
  - In `tests/player/player-store.test.ts`: calling `playerStore.stop()` during playback or in-flight load resets state to `idle` (`current === null`, `positionMs === 0`, `isPlaying === false`).
  - Create `tests/player/unified-footer.test.tsx`: asserts `32px` footer renders idle hint when stopped, compact transport + Stop + audio specs + counts + AI/MCP status when playing, clicking track locates it, clicking Stop returns to idle, error banner dismisses cleanly.
  - Create `tests/shell/project-tabs-bar.test.tsx`: asserts switching, `+` inline create, double-click rename, drag-reorder calling `worklistReorder`, clear confirmation, delete disabled on last list, and external path drop onto tab calling `worklistAddPaths`.
  - Update `tests/app-shell.test.tsx`: asserts no `WorklistsRail`, `⌘B` toggles bottom Properties, `⌘J` toggles right AI, `< 1000px` AI opens as overlay and `Escape` closes it restoring focus without closing if a nested popup handles `Escape`.
- [ ] **Step 2: Run tests to verify they fail**
  Run: `npx vitest run tests/player/player-store.test.ts tests/player/unified-footer.test.tsx tests/shell/project-tabs-bar.test.tsx tests/app-shell.test.tsx`
  Expected: FAIL.
- [ ] **Step 3: Implement `player-engine.ts` / `player-store.ts` `stop()`, the 3 shell components, and refactor `AppShell`**
  Implement `stop()` cleanly on both `HtmlAudioPlayerEngine` and `FakePlayerEngine`; build `TopTitlebar` (`38px`, macOS traffic-lights inset, `data-tauri-drag-region`), `ProjectTabsBar` (`31px`, `overscroll-none`), and `UnifiedFooter` (`32px`); rewire `AppShell` and delete obsolete rail/dock/player files.
- [ ] **Step 4: Run player and shell tests**
  Run: `npx vitest run tests/player/ tests/shell/project-tabs-bar.test.tsx tests/app-shell.test.tsx`
  Expected: PASS.
- [ ] **Step 5: Commit**
  ```bash
  git add src/lib/player-engine.ts src/app src/components/layout tests/player tests/shell tests/app-shell.test.tsx
  git commit -m "feat(shell): build Arch 2 titlebar, project tabs, unified 32px footer, and player stop"
  ```

---

### Task 7: 27px High-Density Flat File Table & Collapsible Bottom Horizontal Properties Panel

**Files:**
- Modify: `src/components/library/{use-columns.ts,track-table.tsx,library-header.tsx,track-context-menu.tsx,bulk-action-bar.tsx,health-cell.tsx}`
- Modify: `src/components/pages/library-page.tsx`
- Create: `src/components/properties/bottom-properties-panel.tsx`
- Modify: `src/components/dock/inspector/{single-inspector.tsx,multi-inspector.tsx,lyrics-editor.tsx,tags-editor.tsx,cover-hero-card.tsx}` (re-layout into horizontal 4-col compact forms & clean Monochrome Pro styling, wire real `api.trackReveal`)
- Delete: `src/components/dock/{inspector-panel.tsx,dock-empty-state.tsx}`
- Test: `tests/library/{track-table.test.tsx,columns-and-specs-table.test.tsx,library-page.test.tsx}`, `tests/inspector/{inspector-single.test.tsx,inspector-multi.test.tsx}`

**Interfaces:**
- Consumes: Task 4 `useRevealTrack`, Task 5 `LayoutState.propertiesOpen/propertiesHeight`, Task 6 `AppShell`
- Produces:
  - `TRACK_ROW_HEIGHT = 27` in `track-table.tsx`; `DEFAULT_LIBRARY_COLUMNS = ["title","artist","album","trackNo","year","format","health","duration","path"]` (`cover` optional)
  - Single-row `35px` `LibraryHeader` (filter `⌘F` + `All / Needs attention / Recent` segmented + Filter + Columns + Batch / Organize / Duplicates / Transcode / `+ Add files ▾`)
  - `<BottomPropertiesPanel open height onResize onClose />` (vertical drag `role="separator"` top edge `148..380px`, single-select horizontal 4-col 4-tab view [Common / All Raw Keys / Lyrics / Technical Specs with real `trackReveal`], multi-select 4-col summary + quick 3-state batch + open `BatchEditDialog`, quit-protection dirty tracking preserved)

- [ ] **Step 1: Write failing tests for 27px flat table, 9 default columns, real `trackReveal`, and horizontal `BottomPropertiesPanel`**
  - Update `tests/library/columns-and-specs-table.test.tsx`: assert `TRACK_ROW_HEIGHT === 27`, 9 default columns (without `cover` by default, `cover` toggleable), single-line compact codec/spec formatting (`FLAC 24/96 · 2,840k`), no album group headers, `overscroll-none`, vertical pointer drag reorder preserved.
  - Update `tests/library/library-page.test.tsx`: assert single-row toolbar actions and context-menu "Show in Finder/Explorer" invokes `api.trackReveal(track.id)`.
  - Update `tests/inspector/inspector-single.test.tsx` & `inspector-multi.test.tsx`: assert `BottomPropertiesPanel` renders horizontal 4-tab single view (with real `trackReveal` in Technical Specs, `⌘S` save, lyrics editor, raw tags) and multi-select summary + quick batch + resize separator (`148..380`).
- [ ] **Step 2: Run tests to verify they fail**
  Run: `npx vitest run tests/library/columns-and-specs-table.test.tsx tests/library/track-table.test.tsx tests/inspector/inspector-single.test.tsx tests/inspector/inspector-multi.test.tsx`
  Expected: FAIL.
- [ ] **Step 3: Refactor `TrackTable`, `LibraryHeader`, `LibraryPage`, and build `BottomPropertiesPanel`**
  Collapse `LibraryHeader` to the `35px` single-row toolbar; update `use-columns.ts` and `TrackTable` to `27px` Monochrome Pro rows with left 2px `--accent` selection indicator and real `trackReveal`; build `BottomPropertiesPanel` reusing `SingleInspector` (horizontal 4-col layout) and `MultiInspector` (4-col quick batch layout).
- [ ] **Step 4: Run library and inspector test suites**
  Run: `npx vitest run tests/library/ tests/inspector/`
  Expected: PASS.
- [ ] **Step 5: Commit**
  ```bash
  git add src/components/library src/components/pages/library-page.tsx src/components/properties src/components/dock tests/library tests/inspector
  git commit -m "feat(workbench): build 27px flat file table and collapsible bottom horizontal properties panel"
  ```

---

### Task 8: Dedicated Modern AI Agent Sidebar (Claude.app / Cursor Craft)

**Files:**
- Create: `src/components/ai/ai-sidebar.tsx`
- Modify: `src/components/dock/agent-panel.tsx` (or relocate into `src/components/ai/`)
- Modify: `src/components/dock/agent/{session-header.tsx,message-stream.tsx,tool-group.tsx,write-result-card.tsx,composer.tsx,panel-states.tsx,context.ts,reducer.ts,markdown.tsx}`
- Modify: `src/app/stores/agent-context.ts` (drop `page` and `InspectorContext`, store `{ worklistId, worklistName, selectedTracks }`)
- Test: `tests/agent-panel/{agent-panel.test.tsx,composer.test.tsx,write-result-card.test.tsx,session-header.test.tsx}`, `tests/stores/agent-context.test.tsx`

**Interfaces:**
- Consumes: Task 4 `useEditBatchDiff`, `useSetConversationModel`, `useProviders`, `useMcpStatuses`, `useSlashCommands`; Task 5 `LayoutState.aiOpen/aiWidth`
- Produces:
  - `<AiSidebar open width onResize onClose onOpenSettings />` (resizable `320..680px` + transient `⤢` expand toggle `min(580px, 48vw)`, dedicated header with session dropdown / history / `+ new` / expand)
  - `WriteResultCard`: for `update_tags`/`set_cover` (with `undoBatchId`), loads `useEditBatchDiff(batchId)` to display per-file `fileName | before → after` diff rows, Locate track button, and one-click `undoBatch`; for `import_paths`/`remove_from_worklist`/`transcode`, renders structured outcome summary without undo button.
  - `Composer`: project context chip + removable `@selected N` chip + inline grouped Model/Provider selector (reads enabled providers' `visibleModels`, calls `conversationSetModel` on idle existing conversation or supplies `{ providerId, model }` to `conversationCreate`) + `/skill` popover (shows enabled skills only) + live `● MCP (N)` button + disabled-provider warning banner with inline switch prompt.
  - `MessageStream`: right-aligned user bubbles (with project, `/skill`, and ephemeral live-session `@selected N` badges), refined assistant Markdown with copy button + token usage, collapsible step trace tree (`ToolTraceGroup`).

- [ ] **Step 1: Write failing AI sidebar, diff card, model picker, and disabled-provider tests**
  Update/add tests in `tests/agent-panel/`:
  - `write-result-card.test.tsx`: asserts `update_tags` card calls `editBatchDiff(batchId)`, renders `fileName`, old value, new value, Locate button, and Undo button; `transcode` / `import_paths` render structured summary with no Undo button.
  - `composer.test.tsx`: asserts inline model selector lists only enabled providers' `visibleModels`, switching model on an idle conversation calls `conversationSetModel`, disabled bound provider shows inline switch banner and blocks send until switched, `/skill` popover excludes disabled skills.
  - `agent-panel.test.tsx`: asserts project-scoped empty starter cards, right-aligned user bubbles with ephemeral `@selected` badge, collapsible step trace, and `⤢` width expand toggle.
- [ ] **Step 2: Run AI panel tests to verify they fail**
  Run: `npx vitest run tests/agent-panel/ tests/stores/agent-context.test.tsx`
  Expected: FAIL.
- [ ] **Step 3: Implement `AiSidebar` and overhaul all agent subcomponents**
  Update `agent-context.ts`, build `AiSidebar` shell with resize handle + expand width, upgrade `SessionHeader`, `MessageStream`, `ToolTraceGroup`, `WriteResultCard` (wired to `useEditBatchDiff`), `Composer` (model dropdown + disabled-provider banner + `/skill` popover + MCP indicator), and `PanelStates` (Monochrome Pro empty starter screen).
- [ ] **Step 4: Run AI panel & agent lifecycle tests**
  Run: `npx vitest run tests/agent-panel/ tests/agent/ tests/stores/agent-context.test.tsx`
  Expected: PASS.
- [ ] **Step 5: Commit**
  ```bash
  git add src/components/ai src/components/dock src/app/stores/agent-context.ts tests/agent-panel tests/agent tests/stores/agent-context.test.tsx
  git commit -m "feat(ai): build dedicated Claude/Cursor-grade AI sidebar with diff cards and model picker"
  ```

---

### Task 9: Single-Layer Settings & AI Extensions Hub (Providers, Skills, MCP & General/Playback/About)

**Files:**
- Create: `src/components/settings/mcp/mcp-json-import.ts`
- Modify: `src/components/settings/{settings-dialog.tsx,settings-navigation.tsx,settings-form.tsx}`
- Modify: `src/components/settings/providers/providers-section.tsx`
- Modify: `src/components/settings/skills/skills-section.tsx`
- Modify: `src/components/settings/mcp/mcp-section.tsx`, `src/components/settings/mcp/mcp-tools.tsx`
- Modify: `src/components/settings/{general/general-section.tsx,playback/playback-section.tsx,about/about-section.tsx}`
- Delete: `src/components/settings/providers/provider-form.tsx`, `src/components/settings/skills/install-skill-dialog.tsx`, `src/components/settings/mcp/mcp-form.tsx`
- Test: `tests/settings-connections/{providers.test.tsx,skills.test.tsx,mcp.test.tsx,mcp-json-import.test.ts}`, `tests/settings/{settings-dialog.test.tsx,about-diagnostics.test.tsx}`

**Interfaces:**
- Consumes: Task 4 provider/skill/MCP hooks (`useSkillContent`, `useSetSkillEnabled`, `useRevealSkillDir`, updated `useSaveProvider`)
- Produces:
  - `parseMcpJsonImport(raw: string): { entries: ParsedMcpEntry[]; skipped: SkippedMcpEntry[]; error: string | null }` (parses `{ mcpServers: { ... } }` or flat map; extracts Streamable HTTP `url`/`serverUrl`, `headers`/Bearer token; records clean skip entries for unsupported `stdio` `command` definitions)
  - Zero-nested-modal `SettingsDialog` (`min(1020px, 94vw) × min(640px, 88vh)`) with 2-group left nav (`AI 与扩展`: Providers / Skills / MCP; `应用偏好`: General / Playback / About & Diagnostics):
    - `ProvidersSection`: left list (configured + built-in presets + `+ Custom` + live `enabled` switch) & right inline editor (Name, Protocol, Keychain Key / keyless loopback badge, Base URL, Test Connection ms, Save/Delete, Fetch Models 2-col grid with star `isDefault`/`defaultModel` + `visibleModels` toggles)
    - `SkillsSection`: search + `All / Builtin / User` filter + direct native folder install + enable/disable switches + right `310px` live `SKILL.md` preview pane + `Reveal Dir` / inline uninstall confirm
    - `McpSection`: inline `+ Add` form + inline `{ } Paste JSON Import` panel + frontend `disconnect → save` / `save(enabled:true) → connect` orchestration around backend `busy` lock + expandable 2-col tools grid

- [ ] **Step 1: Write failing tests for single-layer Providers, Skills `SKILL.md` preview/toggle, MCP JSON import & `busy` orchestration**
  - Create `tests/settings-connections/mcp-json-import.test.ts`: tests valid `{ mcpServers }` HTTP + Bearer/Headers parsing, malformed JSON error, and `stdio` (`command`) skipped with clear reason while HTTP entries succeed.
  - Update `tests/settings-connections/providers.test.tsx`: asserts zero nested dialogs, left-list toggle persists `enabled`, right-pane edits + test connection + fetch models + star default + toggle `visibleModels`, Ollama shows keyless hint.
  - Update `tests/settings-connections/skills.test.tsx`: asserts zero nested install dialog, search/filter, toggling switch calls `skillSetEnabled`, selecting skill fetches and displays `SKILL.md` body via `skillGetContent`, user skill exposes `skillRevealDir`.
  - Update `tests/settings-connections/mcp.test.tsx`: asserts zero nested form dialog, toggling OFF or saving edit or JSON-overwriting a `connected` server calls `mcpDisconnect` before `mcpServerSave`, toggling ON calls `mcpServerSave(enabled: true)` then `mcpConnect`, and connected card expands 2-col tool cards.
- [ ] **Step 2: Run settings tests to verify they fail**
  Run: `npx vitest run tests/settings-connections/ tests/settings/`
  Expected: FAIL.
- [ ] **Step 3: Implement `mcp-json-import.ts` and rebuild all 6 Settings sections + `SettingsDialog`**
  Delete the 3 old nested modal components (`provider-form.tsx`, `install-skill-dialog.tsx`, `mcp-form.tsx`) and implement the single-layer master-detail Providers, split Skills+preview, inline/JSON-import MCP, and Monochrome Pro General/Playback/About sections.
- [ ] **Step 4: Run all settings & connections tests**
  Run: `npx vitest run tests/settings-connections/ tests/settings/`
  Expected: PASS.
- [ ] **Step 5: Commit**
  ```bash
  git add src/components/settings tests/settings-connections tests/settings
  git commit -m "feat(settings): build single-layer Providers, Skills preview/toggle, and MCP JSON import hub"
  ```

---

### Task 10: Monochrome Pro Tool Dialogs & `⌘K` Command Palette

**Files:**
- Modify: `src/components/library/batch-edit-dialog.tsx`, `src/components/library/transcode-dialog.tsx`
- Modify: `src/components/organize/organize-files-dialog.tsx`
- Modify: `src/components/duplicates/duplicates-dialog.tsx`
- Modify: `src/components/layout/command-palette.tsx`
- Test: `tests/library/{batch-edit-dialog.test.tsx,organize-and-duplicates-dialogs.test.tsx,transcode-dialog.test.tsx}`, `tests/shell/command-palette-redesign.test.tsx`

**Interfaces:**
- Consumes: Task 5 Monochrome Pro tokens, Task 6 `AppShell` panel toggles & dialogs
- Produces:
  - Unified Monochrome Pro dialog chrome (`44px` header / `46px` footer, `--r-lg` corners, `--bg-chrome` chrome strips, `overscroll-none`) across all 4 tool dialogs
  - `BatchEditDialog`: 3-segment left panel (`常用三态` / `批量封面` / `进阶规则`) + right live Diff table
  - `TranscodeDialog`: renders all 7 backend `presets_list()` entries dynamically as selectable preset cards + native output dir chooser + right export summary
  - `OrganizeFilesDialog` & `DuplicatesDialog`: Monochrome Pro styling + native folder picker + quality-retain auto-select
  - `CommandPalette` (`⌘K`): Spotlight-style 4-group fuzzy search aligned to Arch 2 actions (toggle bottom Properties `⌘B`, toggle AI `⌘J`, open Providers/Skills/MCP directly, switch project tabs, list actions, locate track; zero legacy left-rail/dock-tab commands)

- [ ] **Step 1: Write failing tests for updated `TranscodeDialog` preset cards and Arch 2 `CommandPalette` actions**
  Update `tests/library/transcode-dialog.test.tsx` (asserts all 7 presets from `presetsList()` render as selectable cards with Monochrome Pro tokens and export summary) and `tests/shell/command-palette-redesign.test.tsx` (asserts `⌘B`/`⌘J`/Providers/Skills/MCP entries exist and legacy rail/tab entries are gone).
- [ ] **Step 2: Run dialog & palette tests to verify failures**
  Run: `npx vitest run tests/library/batch-edit-dialog.test.tsx tests/library/organize-and-duplicates-dialogs.test.tsx tests/library/transcode-dialog.test.tsx tests/shell/command-palette-redesign.test.tsx`
  Expected: FAIL.
- [ ] **Step 3: Restyle all 4 tool dialogs and update `CommandPalette`**
  Apply Monochrome Pro chrome & tokens cleanly across `BatchEditDialog`, `OrganizeFilesDialog`, `DuplicatesDialog`, `TranscodeDialog`, and `CommandPalette`; verify `overscroll-none` on all dialog scrollports.
- [ ] **Step 4: Run all dialog and command palette tests**
  Run: `npx vitest run tests/library/batch-edit-dialog.test.tsx tests/library/organize-and-duplicates-dialogs.test.tsx tests/library/transcode-dialog.test.tsx tests/shell/command-palette-redesign.test.tsx`
  Expected: PASS.
- [ ] **Step 5: Commit**
  ```bash
  git add src/components/library/batch-edit-dialog.tsx src/components/library/transcode-dialog.tsx src/components/organize src/components/duplicates src/components/layout/command-palette.tsx tests/library tests/shell/command-palette-redesign.test.tsx
  git commit -m "feat(dialogs): align BatchEdit, Organize, Duplicates, Transcode, and CommandPalette to Monochrome Pro"
  ```

---

### Task 11: Full Paraglide Bilingual (`en` / `zh-CN`) Parity & Dead-Key Purge

**Files:**
- Modify: `messages/parts/*.{en,zh-CN}.json` (`shell`, `library`, `inspector`, `agent`, `player`, `settings`, `providers`, `skills`, `mcp`, `common`)
- Delete: unused part files if any remain from pruned modules (`tasks`, `queue`, `help` if unreferenced)
- Test: `tests/messages.test.ts`, `tests/messages/part-files.test.ts`, `tests/locale.test.tsx`

**Interfaces:**
- Produces: 100% matched `en` and `zh-CN` Paraglide catalogs with 0 missing keys and 0 dead keys; regenerated `messages/{en,zh-CN}.json` and `src/paraglide/*`.

- [ ] **Step 1: Audit and update `messages/parts/*.{en,zh-CN}.json`**
  Add clean bilingual copy for every new control (Project Tabs menu, Unified Footer idle/stop/specs, Bottom Properties toggle, AI model switcher/disabled-provider banner/diff cards, single-layer Providers/Skills `SKILL.md` preview/MCP JSON import) and remove every dead key from deleted `WorklistsRail`, `PanelTabs`, `DockEmptyState`, and nested modal dialogs.
- [ ] **Step 2: Compile Paraglide messages and run i18n integrity tests**
  Run: `npm run i18n:compile && npx vitest run tests/messages.test.ts tests/messages/part-files.test.ts tests/locale.test.tsx`
  Expected: PASS with 0 dead keys and 0 missing keys.
- [ ] **Step 3: Commit**
  ```bash
  git add messages
  git commit -m "chore(i18n): update en/zh-CN catalogs and purge dead legacy keys"
  ```

---

### Task 12: TDD Architecture Constraints, Full-Stack Regression, A11y Audit & Release Build

**Files:**
- Modify: `tests/shell/shell-stability-constraints.test.tsx`, `tests/shell/window-drag-constraints.test.tsx`
- Delete obsolete tests for removed components (`tests/shell/worklists-rail.test.tsx`, `tests/panel-tabs.test.tsx`, `tests/helpers/test-roots-rail.tsx`, etc.)
- Test: full Vitest suite, `scripts/a11y-audit.mjs`, Rust workspace + `src-tauri` + Clippy, `npm run build`, macOS Tauri Release build (if in macOS release env)

**Interfaces:**
- Produces: Automated TDD regression guards locking Arch 2 (`WorklistsRail` / `PanelTabs` / `GlobalPlayer` / nested Settings modals absent), `TRACK_ROW_HEIGHT === 27`, `overscroll-none` (forbidding `overscroll-contain`), `Monochrome Pro` token purity (zero raw colors / legacy aliases), and WCAG 2.1 AA + `axe-core` compliance.

- [ ] **Step 1: Add & update TDD architectural constraint tests**
  Update `tests/shell/shell-stability-constraints.test.tsx` and `tests/shell/window-drag-constraints.test.tsx` to assert:
  - No `overscroll-contain` anywhere in `src/components/`;
  - No legacy `--sea-*`, `--review`, `--glass-sidebar`, `--glass-player` references anywhere in `src/`;
  - `UnifiedFooter` is single-row (`h-8`), `TRACK_ROW_HEIGHT === 27`, no nested modal components in `src/components/settings/`;
  - `data-tauri-drag-region` properly marks `TopTitlebar`, `ProjectTabsBar`, and `AiSidebar` header spacers without covering interactive buttons.
  Remove obsolete test files targeting deleted legacy components.
- [ ] **Step 2: Run full frontend checks, Vitest suite, a11y audit, and Vite production build**
  Run: `npm run check && npm test && npm run build`
  Expected: 0 TypeScript errors, 0 oxlint errors, 0 oxfmt diffs, 100% Vitest pass, clean `dist/` build.
- [ ] **Step 3: Run full Rust workspace tests, Tauri tests, and strict Clippy**
  Run: `cargo test --workspace && cargo test --manifest-path src-tauri/Cargo.toml && cargo clippy --workspace --all-targets -- -D warnings && cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings`
  Expected: 100% PASS with 0 warnings.
- [ ] **Step 4: Commit final verification & test alignments**
  ```bash
  git add tests src
  git commit -m "test(workbench): add Monochrome Pro Arch 2 constraints and align full test suite"
  ```
