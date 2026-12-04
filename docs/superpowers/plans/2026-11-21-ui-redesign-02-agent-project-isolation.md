# Plan 02: AI Agent Project-Level Worklist Isolation (`mm-session`, `mm-tools`, `mm-app`)

> **For agentic workers:** REQUIRED SUB-SKILL: Use `superpowers:subagent-driven-development` (recommended) or `superpowers:executing-plans` to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Enforce the core mental model **「Each Worklist = One Isolated AI Agent Project」** across conversation storage, tool execution, system prompt, and `agent_run`, so every built-in read, aggregate, edit, import, transcode, and removal tool operates strictly inside the active worklist.

**Architecture:** Bind `conversations` to `worklist_id` in `mm-session` and `mm-app::conversations`, carry mandatory `active_worklist_id: i64` inside `mm_tools::ToolContext`, scope every read/aggregate tool and `resolve::resolve` write target to that worklist (rejecting foreign track IDs), replace global `remove_from_library` with `remove_from_worklist`, route `import_paths` into the active worklist, and update `crates/tools/src/prompt.rs` + all tool/agent adversarial suites.

**Tech Stack:** Rust 1.97.1, SeaORM 2.0.4, `mm-core`, `mm-session`, `mm-tools`, `mm-app` (`agent_run`, `conversations`), `rig` 0.46.

**Spec:** [docs/superpowers/specs/2026-11-21-music-manage-ui-redesign-design.md](../specs/2026-11-21-music-manage-ui-redesign-design.md) (§2.2, §2.3, §7.1, §7.3, §8.5)

## Global Constraints

- **Project isolation is non-negotiable**: Agent tools must NEVER read, summarize, edit, transcode, or remove tracks belonging exclusively to another worklist.
- Deleting/removing via Agent removes membership from the active worklist ONLY (`remove_from_worklist`); it never deletes tracks from other worklists and never deletes disk files.
- Agent does NOT expose cross-worklist create/copy/move tools.
- No approval gates, step limits, or per-batch write caps; safety relies on worklist isolation + undoable edit batches + zero disk deletion.

## Review Focus

1. **Foreign track ID injection in write tools:** If the model passes `track_ids` containing IDs from another worklist (or a mix of active + foreign IDs) into `get_tracks`, `update_tags`, `set_cover`, `transcode`, or `remove_from_worklist`, the tool must refuse/skip the foreign IDs and never leak metadata or mutate them (tested in Task 2 & Task 3).
2. **`remove_from_worklist` on a shared track:** Removing a track that belongs to both Worklist A (active) and Worklist B must remove it from A ONLY and leave B untouched (tested in Task 3).
3. **Unfiltered `SearchQuery` write target:** Calling `update_tags` or `set_cover` with `{ target: { query: { filters: { missing_fields: ["cover"] } } } }` must resolve candidates exclusively inside `active_worklist_id`, never touching matching tracks in another worklist (tested in Task 3).
4. **Cross-worklist `undo_edit` refusal:** Calling `undo_edit` with a `batch_id` that only touched tracks outside `active_worklist_id` (or belongs to another project) must not silently revert another worklist's edits (tested in Task 3).
5. **Switching worklists during an active Agent run:** Sending a message in Worklist A binds the run to Worklist A's `conversation.worklist_id` (not a mutable global UI pointer), so switching the UI to Worklist B mid-stream cannot redirect Worklist A's in-flight tool calls into Worklist B (tested in Task 4).

---

## File Structure

- `crates/session/src/{store.rs,bounds.rs}`: Scope `SessionStore::create` and `list` / `conversation_count` by `worklist_id: i64`.
- `crates/app/src/conversations/commands.rs`: Update `conversations_list(worklist_id, limit, offset)` and `conversation_create(worklist_id, provider_id)`.
- `crates/tools/src/context.rs`: Add `active_worklist_id: i64` to `ToolContext` + `WorklistService` trait (or extend `ImportService` with worklist-scoped `import_paths` & `remove_from_worklist`).
- `crates/tools/src/query.rs` & `crates/tools/src/resolve.rs`: Inject `worklist_id: Some(ctx.active_worklist_id())` into `to_library_query` and filter explicit `track_ids` against `db.track_belongs_to_worklist`.
- `crates/tools/src/tools/`: Update all 14 tools (`overview`, `search`, `tracks`, `values`, `artists`, `albums`, `album_tracks`, `jobs`, `import_paths`, `remove` -> `remove_from_worklist`, `update_tags`, `set_cover`, `undo`, `transcode`) + `prompt.rs`.
- `crates/app/src/agent_run/{runner.rs,tools.rs,context.rs,send.rs}`: Bind `ToolContext` to the conversation's persisted `worklist_id`, format worklist project context in `context::suffix`.

---

### Task 1: Per-Worklist Conversation Scoping (`mm-session` & `mm-app::conversations`)

**Files:**
- Modify: `crates/session/src/store.rs`
- Modify: `crates/session/src/bounds.rs`
- Modify: `crates/app/src/conversations/commands.rs`
- Modify: `src-tauri/src/commands/conversations.rs`
- Modify: `src/lib/api/fixture/agent.ts`
- Test: `crates/app/tests/conversations_worklist.rs`

**Interfaces:**
- Consumes: `conversation::Model.worklist_id` (Plan 01 Task 1), `WorklistId` (Plan 01 Task 5).
- Produces:
  - `SessionStore::create(worklist_id: i64, provider_id: i64, model: String, title: Option<String>) -> Result<Conversation, SessionError>`
  - `SessionStore::list_for_worklist(worklist_id: i64, offset: u64, limit: u64) -> Result<(Vec<Conversation>, u64), SessionError>`
  - `App::conversations_list(worklist_id: WorklistId, limit: u32, offset: u32) -> Result<Page<Conversation>, AppError>`
  - `App::conversation_create(worklist_id: WorklistId, provider_id: Option<ProviderId>) -> Result<Conversation, AppError>`

- [ ] **Step 1: Write failing per-worklist conversation isolation tests**

Create `crates/app/tests/conversations_worklist.rs`:
1. `conversations_list_returns_only_conversations_in_requested_worklist` — creates conversations in Worklist A and Worklist B, verifies `conversations_list(A)` returns only A's and `conversations_list(B)` returns only B's.
2. `deleting_worklist_cascades_its_conversations_only` — deletes Worklist B, verifies Worklist B's conversations are removed while Worklist A's remain intact.

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p mm-app --test conversations_worklist`
Expected: FAIL to compile (`conversations_list` does not accept `worklist_id`).

- [ ] **Step 3: Implement `worklist_id` scoping in `mm-session`, `mm-app`, `src-tauri`, and fixture API**

- Update `SessionStore::create` to write `worklist_id: Set(Some(worklist_id))` and `bounds.rs` (`list_for_worklist`, `conversation_count_for_worklist`) to filter `Column::WorklistId.eq(worklist_id)`.
- Update `App::conversations_list` / `conversation_create` (validating worklist existence -> `not-found`), `src-tauri/src/commands/conversations.rs`, `docs/superpowers/specs/2026-11-15-ipc-contract.md`, `src/lib/api/{client,tauri-api,hooks}.ts`, and `src/lib/api/fixture/agent.ts`; run `node scripts/gen-api-rust.mjs && npm run gen:api-types` and `cargo test --manifest-path src-tauri/Cargo.toml --test bindings_export` to keep contract & bindings parity green.

- [ ] **Step 4: Run tests to verify pass**

Run: `cargo test -p mm-session && cargo test -p mm-app --test conversations_worklist --test conversations --test contract_surface && cargo test --manifest-path src-tauri/Cargo.toml --test contract_surface --test bindings_equivalence`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add crates/session crates/app src-tauri src/lib/api docs/superpowers/specs/2026-11-15-ipc-contract.md
git commit -m "feat(session): scope Agent conversations per worklist project"
```

---

### Task 2: Scope `ToolContext` & All 8 Read-Only Tools to `active_worklist_id`

**Files:**
- Modify: `crates/tools/src/context.rs`
- Modify: `crates/tools/src/query.rs`
- Modify: `crates/tools/src/tools/{overview,search,tracks,values,artists,albums,album_tracks,jobs}.rs`
- Test: `crates/tools/tests/worklist_read_isolation.rs`

**Interfaces:**
- Consumes: `Db::query_tracks`, `overview_for`, `list_values_for`, `albums_for`, `album_tracks_for`, `artists_for`, `track_belongs_to_worklist` (Plan 01 Task 2).
- Produces:
  - `ToolContext::new(db, active_worklist_id: i64, jobs)` and `ToolContext::active_worklist_id(&self) -> i64`.
  - `SearchQuery::to_library_query(&self, worklist_id: i64) -> LibraryQuery` (always sets `worklist_id: Some(worklist_id)`).

- [ ] **Step 1: Write failing read-isolation tests in `crates/tools/tests/worklist_read_isolation.rs`**

Seed Worklist A (2 FLAC tracks by Artist A, Album A) and Worklist B (3 MP3 tracks by Artist B with spelling variants, Album B). Construct `ToolContext` bound to Worklist A and assert:
1. `library_overview` reports `track_count == 2`, only FLAC, and omits `roots`.
2. `search_tracks` with empty query returns only Worklist A's 2 tracks.
3. `get_tracks` passed `[a1, b1]` returns only `a1` and reports `b1` as missing/not in current worklist.
4. `list_values`, `list_artist_variants`, `list_albums`, `album_tracks` never return Artist B / Album B / MP3 data.

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p mm-tools --test worklist_read_isolation`
Expected: FAIL to compile (`ToolContext::new` arity mismatch).

- [ ] **Step 3: Implement `active_worklist_id` across `ToolContext`, `query.rs`, and all 8 read tools**

- Store `active_worklist_id: i64` on `ToolContext`; remove `roots` output from `library_overview` (report active worklist stats instead).
- Pass `ctx.active_worklist_id()` into `SearchQuery::to_library_query` and every aggregate query in `overview.rs`, `search.rs`, `values.rs`, `artists.rs`, `albums.rs`, `album_tracks.rs`.
- Filter `get_tracks` IDs through `db.track_belongs_to_worklist(ctx.active_worklist_id(), &ids)` before fetching details.

- [ ] **Step 4: Run tests to verify pass**

Run: `cargo test -p mm-tools --test worklist_read_isolation --test read_tools --test adversarial_read`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add crates/tools
git commit -m "feat(tools): strictly scope ToolContext and all read-only Agent tools to active worklist"
```

---

### Task 3: Scope All 6 Write Tools, Replace `remove_from_library` with `remove_from_worklist`, & Update System Prompt

**Files:**
- Modify: `crates/tools/src/resolve.rs`
- Modify: `crates/tools/src/services.rs`
- Modify: `crates/tools/src/tools/{mod,import_paths,remove,update_tags,set_cover,undo,transcode}.rs`
- Modify: `crates/tools/src/prompt.rs`
- Modify: `crates/app/src/tasks/service.rs` (`AppImportService::import_paths` takes `worklist_id`)
- Modify: `crates/app/src/edit/service.rs` (`AppEditService::undo` verifies batch touches active worklist)
- Test: `crates/tools/tests/worklist_write_isolation.rs`

**Interfaces:**
- Consumes: `ToolContext::active_worklist_id()`, `Db::remove_tracks_from_worklist`, `Db::track_belongs_to_worklist`.
- Produces:
  - `resolve::resolve(tool, target, db, worklist_id: i64) -> Result<Resolved, ToolError>` (both `track_ids` and `query` strictly filtered to `worklist_id`; foreign IDs recorded in `Skipped`).
  - Tool name `remove_from_worklist` (replacing `remove_from_library`); removes membership from `active_worklist_id` only.
  - `ImportService::import_paths(worklist_id: i64, paths: Vec<String>) -> Result<ImportReport, ImportError>`.
  - `EditService::undo(worklist_id: i64, batch_id: i64) -> Result<UndoReport, ToolError>` (refuses batches with no tracks in `worklist_id`).

- [ ] **Step 1: Write failing write-isolation tests in `crates/tools/tests/worklist_write_isolation.rs`**

Cover:
1. `update_tags_and_set_cover_refuse_foreign_ids_and_scope_query_targets` — query target matching tracks in A and B mutates only A; explicit foreign ID from B is skipped/refused.
2. `remove_from_worklist_keeps_shared_track_in_other_worklist` — track `t1` in A & B; calling `remove_from_worklist` under A removes from A, leaves `t1` in B and `tracks` intact.
3. `import_paths_attaches_new_tracks_to_active_worklist_only` — calls `import_paths` under A, asserts tracks appear in A and not B.
4. `undo_edit_rejects_batch_from_other_worklist` — batch belonging exclusively to Worklist B cannot be undone from Worklist A's `ToolContext`.
5. `transcode_scopes_query_and_explicit_ids_to_active_worklist`.

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p mm-tools --test worklist_write_isolation`
Expected: FAIL (`remove_from_worklist` / `resolve` arity missing).

- [ ] **Step 3: Implement write isolation & update `prompt.rs`**

- Update `crates/tools/src/resolve.rs` so both `query_candidates` and explicit `track_ids` enforce membership in `worklist_id`.
- Rename `remove_from_library` -> `remove_from_worklist` in `crates/tools/src/tools/remove.rs` and `mod.rs`; call `db.remove_tracks_from_worklist(ctx.active_worklist_id(), &ids)`.
- Pass `ctx.active_worklist_id()` into `ImportService::import_paths` and `EditService::undo`.
- Update `crates/tools/src/prompt.rs` to state clearly that the assistant works strictly within the user's current worklist project (no global library or root folders; removals only detach from this worklist).

- [ ] **Step 4: Run all `mm-tools` tests**

Run: `cargo test -p mm-tools`
Expected: PASS (update existing `mm-tools` tests that referenced `remove_from_library` or old `ToolContext::new` signature).

- [ ] **Step 5: Commit**

```bash
git add crates/tools crates/app/src/tasks/service.rs crates/app/src/edit/service.rs
git commit -m "feat(tools): enforce worklist isolation across all write tools and replace remove_from_library"
```

---

### Task 4: Wire Immutable Conversation Worklist Binding in `mm-app::agent_run`

**Files:**
- Modify: `crates/app/src/agent_run/tools.rs`
- Modify: `crates/app/src/agent_run/runner.rs`
- Modify: `crates/app/src/agent_run/context.rs`
- Modify: `crates/app/src/agent_run/send.rs`
- Test: `crates/app/tests/agent_worklist_project.rs`

**Interfaces:**
- Consumes: `Conversation.worklist_id` (Task 1), `ToolContext::new(db, worklist_id, jobs)` (Task 2).
- Produces:
  - `agent_run::tools::assemble(app: &App, worklist_id: i64)` binding every tool run to the conversation's immutable `worklist_id`.
  - `agent_run::context::suffix` formatting the active worklist name + optional selected track IDs (rejecting selected IDs outside `conversation.worklist_id`).

- [ ] **Step 1: Write failing end-to-end Agent project isolation test**

Create `crates/app/tests/agent_worklist_project.rs`:
1. `agent_run_uses_conversation_worklist_even_if_ui_context_omits_or_changes` — starts a mock-model run on a Worklist A conversation calling `library_overview` and `update_tags`; verifies `ToolContext` uses Worklist A's `worklist_id`, Worklist B tracks are never visible or modified, and passing a foreign `AgentContext.worklist_id` is rejected with `invalid-argument`.

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p mm-app --test agent_worklist_project`
Expected: FAIL (`assemble` does not bind `worklist_id`).

- [ ] **Step 3: Implement conversation-bound `worklist_id` in `agent_run`**

- In `send.rs`: load the conversation's `worklist_id` from DB; if `context.worklist_id` is provided and mismatches `conversation.worklist_id`, return `AppError::invalid_argument`.
- In `runner.rs` & `tools.rs`: pass `worklist_id` into `tools::assemble(input.app, input.worklist_id)`.
- In `context.rs`: emit `[Worklist: <name>]` + optional selected tracks section without legacy page names (`Albums`/`Artists`/`Settings`).

- [ ] **Step 4: Run full `mm-app` agent & session tests**

Run: `cargo test -p mm-app --test agent_worklist_project --test agent_run --test agent_run_cancel --test send --test adversarial_w6c_agent`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add crates/app
git commit -m "feat(agent): bind agent_run tool assembly and context strictly to conversation worklist"
```
