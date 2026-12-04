# Plan 01: Rust Core, Worklists, CUE, Security Boundary & IPC Contract

> **For agentic workers:** REQUIRED SUB-SKILL: Use `superpowers:subagent-driven-development` (recommended) or `superpowers:executing-plans` to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Build the full backend foundation for the multi-worklist music manager—including SQLite/SeaORM entities and upgrade migration, CUE composite track identity/parsing/editing/slicing, `cover_hash`, explicit `ui_single`/`ui_batch` edit history diffs, non-root file-access security, batch editing rules, file template organize/revert, duplicate detection, and regenerated `mm-api`/Tauri/TS bindings + dev fixtures.

**Architecture:** Extend `mm-core` entities (`worklists`, `worklist_tracks`, `tracks`, `conversations`, `edit_batches`) with an idempotent table-rebuild migration before SeaORM `schema-sync` so `tracks.path` drops `UNIQUE` in favor of `tracks.track_key UNIQUE`. Replace `library_roots`-based containment in `mm-app` (`media.rs`, `escape.rs`, `transcode`, `app.rs`) with canonical managed-track containment while preserving symlink-escape guards, then update `docs/superpowers/specs/2026-11-15-ipc-contract.md` and run both Rust/TS generators and Tauri bindings export so all contract parity tests stay green.

**Tech Stack:** Rust 1.97.1, SeaORM 2.0.4 (`sqlx-sqlite`, `schema-sync`, `entity-registry`), SQLite FTS5, TagLib 2.3.2 (`mm-taglib`), FFmpeg 9.0.2 (`mm-media`), `mm-edit`, `tauri-specta`, Node codegen scripts (`scripts/gen-api-rust.mjs`, `scripts/gen-api-types.mjs`), TypeScript 7 + React Query + Fixture API.

**Spec:** [docs/superpowers/specs/2026-11-21-music-manage-ui-redesign-design.md](../specs/2026-11-21-music-manage-ui-redesign-design.md) (§3, §4, §7)

## Global Constraints

- Minimum Rust `1.97.1`, Tauri `2.12`, SeaORM `2.0.4`, macOS `13.0+` (Apple Silicon) & Windows.
- Never delete or modify user source audio files on `worklist_delete`, `worklist_clear`, `worklist_remove_tracks`, duplicate cleanup, task cancel, or transcode.
- Every tag, cover, and `.cue` edit writes via atomic temporary copy + read-back verification and records an undoable row in `edit_batches` / `edit_items`.
- `needsAttention` remains strictly the 6 metadata/file health conditions (`missing-file`, `unreadable`, `no-cover`, `no-title`, `no-artist`, `no-album`); `.dff` unplayable tracks do NOT count toward `needsAttention`.
- `TrackRow.playable` is a static decodability derivation (`.dff`, missing, unreadable -> `false`, independent of `playback.transcodeFallback`).
- Edit history cover changes expose `coverChanged: bool` only (no after-cover disk snapshots, no new `media://` cover snapshot route).
- `docs/superpowers/specs/2026-11-15-ipc-contract.md` §3 and §4 remain the single source of truth for `crates/api/src/types.rs`, `src/lib/api/types.ts`, and `contract_surface` / `contract_equivalence` tests.

## Review Focus

1. **Legacy DB upgrade with existing `tracks` & `conversations`:** Opening an older SQLite DB that has `tracks.path UNIQUE` and no `worklists` table must migrate idempotently without losing rows, FTS5 sync, `edit_items` references, or conversations, and associate all existing tracks & conversations with the created default worklist (tested in Task 1).
2. **Symlink-escape swap without `library_roots`:** Swapping a managed track file (or a `.cue` file's `FILE` target) to a symlink pointing outside its parent directory between import and `media://` read, tag edit, undo, transcode, or file move must be rejected with `permission-denied` / 404 (tested in Task 3 & Task 4).
3. **Deleting the last remaining worklist or empty/whitespace worklist names:** Attempting to delete the sole remaining worklist or create/rename with blank or >100-char names must return `invalid-argument` / `conflict` and leave DB intact (tested in Task 2).
4. **CUE split track sharing one backing audio file:** Importing a `.cue` referencing one `.flac` with 10 tracks must create 10 distinct `tracks` rows (`cue:<cue_path>#1..10`) sharing `path`, support independent tag edits written atomically to `.cue` with undo, and never let `file_organize_apply` corrupt or move a single virtual subtrack (tested in Task 4 & Task 7).
5. **Cross-list track removal & file move rebinding:** Removing a track from worklist A must keep it intact in worklist B; moving/renaming a file on disk via `file_organize_apply` must preserve `track_id` so worklists, playback queue, and `edit_items` undo continue working seamlessly (tested in Task 2 & Task 7).

---

## File Structure

- `crates/core/src/entity/`: Add `worklist.rs`, `worklist_track.rs`; update `mod.rs`, `track.rs` (`track_key`, `cue_*`, `cover_hash`, drop `path` unique), `conversation.rs` (`worklist_id`), `edit_batch.rs` (`Source::UiSingle`, `Source::UiBatch`).
- `crates/core/src/migrate.rs` (Create): Idempotent pre-sync SQLite migration rebuilding legacy `tracks` without `UNIQUE(path)`, backfilling `track_key`, seeding default worklist, linking legacy tracks & conversations, mapping legacy `edit_batches.source = 'ui'`.
- `crates/core/src/library/`: Create `worklists.rs` (CRUD, reorder, duplicate, clear, add/move/remove tracks, counts, selection summary, duplicate finder); update `query.rs` (`worklist_id` filter, extended `TrackRow` fields, `playable`), `writes.rs` (`upsert_tracks` on `track_key`, `rebind_track_path`), `aggregates.rs` & `catalog.rs` (optional `worklist_id` scoping).
- `crates/core/src/scan/`: Create `cue.rs` (`.cue` parser + atomic writer + safe backing-file resolver); update `walk.rs` (include `.cue` in import extensions), `read.rs` (compute BLAKE3 `cover_hash`), `mod.rs` (`import_paths_for_worklist`, `refresh_worklist`).
- `crates/api/src/manual.rs` & `docs/superpowers/specs/2026-11-15-ipc-contract.md`: Add `WorklistId` + all §3 types & §4 command signatures; regenerate `crates/api/src/types.rs` and `src/lib/api/types.ts`.
- `crates/app/src/`:
  - `media.rs`, `edit/escape.rs`, `transcode/plan.rs`, `transcode/worker.rs`, `app.rs`: Replace `library_roots` containment with canonical managed-track containment & parent-dir temp sweep.
  - `worklists.rs` (Create): App worklist commands, `selection_summary`, `worklist_find_duplicates`, `worklist_add_paths`, `worklist_refresh`.
  - `edit/batch_rules.rs` (Create) & `edit/commands.rs` & `edit/engine.rs` & `edit/cue_edit.rs` (Create): Explicit `ui_single`/`ui_batch`, `batch_get` field before/after diffs, `batch_edit_preview`/`batch_edit_apply` (auto-number, find/replace/regex, case/trim, filename→tags), CUE atomic tag write + undo.
  - `organize.rs` (Create): `file_organize_preview`, `file_organize_apply` (task), `file_organize_revert`.
  - `playback.rs`, `transcode/`, `settings.rs`, `providers/presets.rs` (Create): CUE slice playback & transcode, `columnWidths`, `cacheLimitBytes` enforcement, provider presets metadata.
- `src-tauri/src/commands/` & `src-tauri/src/lib.rs`: Register new commands in `bindings_builder()` and regenerate `src/lib/api/bindings.ts`.
- `src/lib/api/`: Update `client.ts`, `tauri-api.ts`, `hooks.ts`, and `fixture/` to implement the complete new `Api` contract.

---

### Task 1: Core Schema Entities & Idempotent Legacy Database Migration

**Files:**
- Create: `crates/core/src/entity/worklist.rs`
- Create: `crates/core/src/entity/worklist_track.rs`
- Create: `crates/core/src/migrate.rs`
- Modify: `crates/core/src/entity/mod.rs`
- Modify: `crates/core/src/entity/track.rs`
- Modify: `crates/core/src/entity/conversation.rs`
- Modify: `crates/core/src/entity/edit_batch.rs`
- Modify: `crates/core/src/lib.rs`
- Test: `crates/core/tests/worklist_migration.rs`

**Interfaces:**
- Produces:
  - `mm_core::entity::worklist::{Entity, Model, ActiveModel, Column}` (`id`, `name`, `position`, `is_default`, `created_at`, `updated_at`)
  - `mm_core::entity::worklist_track::{Entity, Model, ActiveModel, Column}` (`worklist_id`, `track_id`, `position`, `added_at`, unique `(worklist_id, track_id)`, FK `ON DELETE CASCADE`)
  - `mm_core::entity::track::Model` additions: `track_key: String` (unique), `cue_path: Option<String>`, `cue_track_no: Option<i32>`, `cue_start_ms: Option<i64>`, `cue_end_ms: Option<i64>`, `cover_hash: Option<String>` (with `path` indexed, NOT unique)
  - `mm_core::entity::conversation::Model` addition: `worklist_id: Option<i64>` (indexed, FK `ON DELETE CASCADE`)
  - `mm_core::entity::edit_batch::Source`: `UiSingle ("ui_single")`, `UiBatch ("ui_batch")`, `Ui ("ui")` (legacy read compat), `Agent ("agent")`, `Mcp ("mcp")`
  - `mm_core::migrate::run_pre_sync_migrations(&DatabaseConnection) -> Result<(), CoreError>`
  - `mm_core::migrate::ensure_default_worklist(&DatabaseConnection) -> Result<i64, CoreError>`

- [ ] **Step 1: Write the failing migration & entity tests**

Create `crates/core/tests/worklist_migration.rs` covering:
1. `fresh_db_creates_default_worklist_and_allows_duplicate_paths_with_distinct_track_keys` — opens fresh `Db::open_in_memory()`, asserts 1 default worklist exists (`is_default == true`), inserts two CUE tracks sharing the same `path` with distinct `track_key`s (`cue:/a.cue#1`, `cue:/a.cue#2`), asserts both persist and FTS5 finds both.
2. `legacy_db_upgrades_idempotently_preserving_tracks_conversations_and_edit_batches` — builds a raw SQLite DB matching the old schema (`tracks.path UNIQUE`, no `worklists` table, 3 tracks, 1 conversation without `worklist_id`, 2 `edit_batches` with `source = 'ui'` having 1 and 2 `edit_items` respectively), opens via `Db::open`, asserts all 3 tracks have `track_key == format!("file:{path}")` and are linked into the created default worklist, the conversation has `worklist_id == Some(default_id)`, opening a second time is a no-op, and FTS5 triggers still sync on update.

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p mm-core --test worklist_migration`
Expected: FAIL to compile (`worklist` entity / `track_key` field missing).

- [ ] **Step 3: Implement entities and pre/post-sync migration**

- Create `worklist.rs` and `worklist_track.rs` with SeaORM `DeriveEntityModel` and FK cascade relations; register both in `entity/mod.rs`.
- Update `track.rs`: remove `#[sea_orm(unique)]` from `path` (replace with `#[sea_orm(indexed)]`), add `#[sea_orm(unique)] pub track_key: String`, `pub cue_path: Option<String>`, `pub cue_track_no: Option<i32>`, `pub cue_start_ms: Option<i64>`, `pub cue_end_ms: Option<i64>`, `pub cover_hash: Option<String>`.
- Update `conversation.rs` with `#[sea_orm(indexed)] pub worklist_id: Option<i64>` and `edit_batch.rs` with `UiSingle`, `UiBatch`, keeping `Ui` for legacy compatibility.
- Create `crates/core/src/migrate.rs` executing inside a transaction: detect legacy `tracks` table missing `track_key` via `PRAGMA table_info(tracks)`, disable `PRAGMA foreign_keys = OFF` around table rebuild (drop FTS triggers -> create `tracks_new` with new columns & `UNIQUE(track_key)` -> copy & backfill `track_key = 'file:' || path` -> swap -> re-enable FTS triggers and `foreign_keys = ON`). After `schema-sync`, call `ensure_default_worklist` which creates the default worklist if `worklists` is empty, links any unlinked legacy `tracks`, and attaches `conversations` with `worklist_id IS NULL`.
- Wire `migrate::run_pre_sync_migrations` and `migrate::ensure_default_worklist` into `Db::initialize` in `crates/core/src/lib.rs`, and update `NewTrack` / `upsert_tracks` in `crates/core/src/library/writes.rs` to conflict on `TrackColumn::TrackKey`.

- [ ] **Step 4: Run tests to verify pass**

Run: `cargo test -p mm-core --test worklist_migration && cargo test -p mm-core`
Expected: PASS (fix any existing `mm-core` test fixture literals constructing `NewTrack` without `track_key`/`cover_hash`/`cue_*`).

- [ ] **Step 5: Commit**

```bash
git add crates/core
git commit -m "feat(core): add worklist entities, CUE track_key, cover_hash, and legacy DB migration"
```

---

### Task 2: Core Worklist Operations, Extended `TrackRow`, Selection Summary & Duplicate Finder

**Files:**
- Create: `crates/core/src/library/worklists.rs`
- Modify: `crates/core/src/library/mod.rs`
- Modify: `crates/core/src/library/query.rs`
- Modify: `crates/core/src/library/writes.rs`
- Modify: `crates/core/src/library/aggregates.rs`
- Modify: `crates/core/src/library/catalog.rs`
- Test: `crates/core/tests/worklists_api.rs`

**Interfaces:**
- Consumes: `worklist`, `worklist_track`, `track` entities from Task 1.
- Produces:
  - `WorklistSummary { id, name, position, is_default, track_count, total_duration_ms, needs_attention_count }`
  - `SelectionCoverSummary { kind: Same(TrackId) | Mixed | None }`
  - `SelectionSummary { count, total_duration_ms, by_container, cover: SelectionCoverSummary, shared_fields }`
  - `DuplicateGroup { key, tracks: Vec<TrackRow> }`
  - `Db` methods: `list_worklists`, `create_worklist(name)`, `rename_worklist(id, name)`, `reorder_worklists(ordered_ids)`, `duplicate_worklist(id, name)`, `clear_worklist(id)`, `delete_worklist(id)`, `add_tracks_to_worklist(id, track_ids)`, `move_tracks_between_worklists(from, to, track_ids)`, `remove_tracks_from_worklist(id, track_ids)`, `worklist_track_paths(id)`, `track_belongs_to_worklist(worklist_id, track_ids)`, `selection_summary(worklist_id, track_ids_or_query)`, `find_worklist_duplicates(worklist_id)`, `rebind_track_path(track_id, new_path, new_track_key, new_mtime)`.
  - Extended `LibraryQuery.worklist_id: Option<i64>`, `Db::view_counts_for(worklist_id: Option<i64>)`, `Db::overview_for(worklist_id: Option<i64>)`, `Db::list_values_for(worklist_id, ...)`, `Db::albums_for(worklist_id, ...)`, `Db::album_tracks_for(worklist_id, ...)`, `Db::artists_for(worklist_id, ...)`.
  - Extended `mm_core::library::TrackRow`: adds `bitrate`, `sample_rate`, `bit_depth`, `channels`, `genre`, `track_total`, `disc_total`, `cue_path`, `cue_track_no`, `cue_start_ms`, `cue_end_ms`, `cover_hash`.

- [ ] **Step 1: Write failing tests in `crates/core/tests/worklists_api.rs`**

Cover:
1. `worklist_crud_validation_and_last_worklist_protection` — create, rename, reorder, duplicate (copies track memberships), reject empty/>100-char names, reject deleting the sole remaining worklist.
2. `cross_list_add_move_and_remove_isolation` — same track in worklists A & B; `remove_tracks_from_worklist(A, [t1])` keeps `t1` in B; `query_tracks` with `worklist_id: Some(A)` returns only A's rows; `view_counts_for(Some(A))` counts only A.
3. `selection_summary_uses_cover_hash_accurately` — 2 tracks with identical `cover_hash` -> `Same`; 2 tracks with different `cover_hash` -> `Mixed`; 1 with cover + 1 without -> `Mixed`; 0 with cover -> `None`; track with `has_cover = true` and `cover_hash = None` -> `Mixed`.
4. `find_worklist_duplicates_groups_by_normalized_title_artist_and_3s_duration` — groups same normalized title+artist within ±3000ms, ignores tracks differing by >3000ms, excludes tracks in other worklists.
5. `rebind_track_path_preserves_track_id_across_worklists_and_fts` — rebinds `path` & `track_key`, asserts `worklist_tracks` membership unchanged and FTS5 path search matches new path.

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p mm-core --test worklists_api`
Expected: FAIL to compile (`list_worklists` / `worklist_id` missing).

- [ ] **Step 3: Implement worklists, extended `TrackRow`, and `worklist_id` query/aggregate scoping**

- Implement `crates/core/src/library/worklists.rs` with SQLite `INNER JOIN worklist_tracks` / `EXISTS` scoping, transactional reorder/duplicate/move, `COUNT(DISTINCT cover_hash)` selection summary, and duplicate grouping.
- Extend `TrackRow`, `row_select()`, `filtered()`, and `view_counts_for()` in `crates/core/src/library/query.rs` to filter by `query.worklist_id` when `Some`.
- Add `*_for(worklist_id: Option<i64>, ...)` variants in `aggregates.rs` (keeping existing no-worklist methods delegating to `None` for backwards compatibility with existing core tests).
- Add `Db::rebind_track_path` in `crates/core/src/library/writes.rs`.

- [ ] **Step 4: Run tests to verify pass**

Run: `cargo test -p mm-core`
Expected: PASS across all `mm-core` tests.

- [ ] **Step 5: Commit**

```bash
git add crates/core
git commit -m "feat(core): add worklist queries, selection summary, duplicate finder, and extended TrackRow"
```

---

### Task 3: Non-Root File Security Boundary (`media://`, Edit Escape Guard, Transcode, Temp Sweep)

**Files:**
- Modify: `crates/app/src/media.rs`
- Modify: `crates/app/src/edit/escape.rs`
- Modify: `crates/app/src/edit/engine.rs`
- Modify: `crates/app/src/edit/undo.rs`
- Modify: `crates/app/src/edit/covers.rs`
- Modify: `crates/app/src/transcode/plan.rs`
- Modify: `crates/app/src/transcode/worker.rs`
- Modify: `crates/app/src/app.rs`
- Modify: `crates/core/src/scan/read.rs` (compute BLAKE3 `cover_hash` during `from_taglib`)
- Modify/Add Tests: `crates/app/tests/media.rs`, `crates/app/tests/symlink_escape.rs`, `crates/app/tests/symlink_escape_swap.rs`, `crates/app/tests/symlink_escape_transcode.rs`, `crates/app/tests/adversarial_w6c3_sibling.rs`

**Interfaces:**
- Consumes: `mm_core::library::identity::blake3`, `mm_core::entity::track::Model`.
- Produces:
  - `mm_app::edit::escape::checked_managed_file(stored: &Path, operation: &'static str) -> Result<CheckedFile, AppError>` — verifies `stored` has no symlink component at the target file, canonicalizes without escaping its recorded parent directory, and captures `(device, inode)`.
  - `mm_app::edit::escape::checked_cue_backing(cue_path: &Path, audio_path: &Path, operation: &'static str) -> Result<CheckedFile, AppError>` — verifies CUE backing audio lies inside the canonical `.cue` parent directory with no symlink escape.
  - `mm_app::MediaResolver::managed_path(&self, track: &TrackDetail)` replacing `library_path` (no longer requires `library_roots` membership).

- [ ] **Step 1: Write failing security & non-root playback tests**

In `crates/app/tests/media.rs` and `crates/app/tests/symlink_escape.rs`:
1. `managed_track_without_library_root_serves_audio_and_cover` — inserts a track via `worklist_add_paths` / `import_paths` with zero `library_roots` rows, asserts `app.media().track(id)` and `app.media().cover(id, Thumb)` return `Ok`.
2. `symlink_target_or_post_import_symlink_swap_is_rejected_without_roots` — replaces managed file with a symlink to an external file, asserts `media().track(id)`, `update_tags`, `undo_batch`, and `transcode_start` all reject with 404 / `permission-denied` and never read or modify the external target.
3. `scan_read_populates_blake3_cover_hash` — imports two files with identical embedded cover bytes and one with different cover bytes, asserts matching/distinct `cover_hash` values.

- [ ] **Step 2: Run tests to verify failure**

Run: `cargo test -p mm-app --test media --test symlink_escape`
Expected: FAIL (`managed_track_without_library_root_serves_audio_and_cover` gets 404 from `below_any_root`).

- [ ] **Step 3: Implement canonical managed-file security boundary & `cover_hash` extraction**

- In `crates/core/src/scan/read.rs`: compute `cover_hash` using `crate::library::identity::blake3` over the primary picture bytes during `from_taglib`; recompute on `set_cover` / `update_tags` cover edits in `crates/app/src/edit/refresh.rs`.
- In `crates/app/src/edit/escape.rs`: implement `checked_managed_file` and `checked_cue_backing` (reject symlinks at the file path via `symlink_metadata`, require canonicalized path to match canonicalized parent + file_name, verify regular file & `FileIdentity`).
- Update `crates/app/src/media.rs` (`MediaResolver::managed_path`), `crates/app/src/edit/{engine,undo,covers}.rs`, `crates/app/src/transcode/{plan,worker}.rs`, and `crates/app/src/app.rs` (`spawn_managed_temp_sweep` sweeping distinct parent directories of managed tracks + app cache dir) to use managed-file checks instead of `canonical_roots`.
- Update legacy root-only assertions in existing `media.rs` / `adversarial_w6c3_*` tests to validate the new managed-file containment contract.

- [ ] **Step 4: Run security & app test suites**

Run: `cargo test -p mm-core && cargo test -p mm-app --test media --test media_identity --test symlink_escape --test symlink_escape_swap --test symlink_escape_transcode --test symlink_escape_transcode_swap --test adversarial_w6c3_sibling --test adversarial_w6c3_transcode_roots`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add crates/core crates/app
git commit -m "feat(security): replace library_roots containment with canonical managed-file guards and cover_hash"
```

---

### Task 4: CUE Sheet Parsing, Atomic Tag Editing, Undo & Slice Playback/Transcode

**Files:**
- Create: `crates/core/src/scan/cue.rs`
- Create: `crates/app/src/edit/cue_edit.rs`
- Modify: `crates/core/src/scan/walk.rs`
- Modify: `crates/core/src/scan/mod.rs`
- Modify: `crates/media/src/lib.rs` (add optional `start_ms` / `end_ms` slicing to `playable_flac` and `transcode`)
- Modify: `crates/app/src/media.rs` (`transcoded` slices CUE tracks; `track` routes CUE tracks to transcoded slice)
- Modify: `crates/app/src/playback.rs` (`playable_info` marks CUE tracks as transcode-backed when backing audio is decodable)
- Modify: `crates/app/src/edit/engine.rs` & `crates/app/src/edit/undo.rs`
- Modify: `crates/app/src/transcode/plan.rs` & `crates/app/src/transcode/worker.rs`
- Test: `crates/core/tests/cue_scan.rs`
- Test: `crates/app/tests/cue_lifecycle.rs`

**Interfaces:**
- Produces:
  - `mm_core::scan::cue::{CueSheet, CueTrack, parse_cue(cue_path: &Path) -> Result<CueSheet, CueError>, rewrite_cue_track(cue_path: &Path, track_no: i32, patch: &CueTrackPatch) -> Result<String, CueError>}`
  - `mm_media::TimeRange { start_ms: i64, end_ms: Option<i64> }` accepted by `mm_media::playable_flac_range` and `mm_media::transcode_range`.
  - `mm_app::edit::cue_edit::{apply_cue_edit, restore_cue_edit}` integrated with `edit_batches` / `edit_items` undo snapshots.

- [ ] **Step 1: Write failing CUE scan, edit/undo, and slice transcode tests**

1. `crates/core/tests/cue_scan.rs`: parses a multi-track `.cue` (UTF-8 + BOM + quoted titles + `REM GENRE` / `REM DATE` + `INDEX 01 mm:ss:ff`), computes exact `cue_start_ms` / `cue_end_ms` (75 frames/sec), rejects `FILE "../outside.flac"` path traversal.
2. `crates/app/tests/cue_lifecycle.rs`: imports `.cue` into a worklist -> creates N tracks sharing backing audio path -> edits track 2 title & performer via `update_tags` -> verifies `.cue` file updated atomically and backing audio untouched -> `undo_batch` restores exact original `.cue` tags -> rejects `set_cover` on CUE virtual subtrack with clear `invalid-argument` / `write-failed` -> `playable_info` returns slice `transcodeUrl` -> `transcode_start` exports standalone sliced file with track tags.

- [ ] **Step 2: Run tests to verify failure**

Run: `cargo test -p mm-core --test cue_scan && cargo test -p mm-app --test cue_lifecycle`
Expected: FAIL to compile (`cue` module missing).

- [ ] **Step 3: Implement CUE parser/writer, scan hook, edit/undo integration, and FFmpeg range slicing**

- Implement `crates/core/src/scan/cue.rs`: parses `FILE`, `PERFORMER`, `TITLE`, `REM GENRE`, `REM DATE`, `TRACK nn AUDIO`, `INDEX 01`; resolves backing audio strictly inside the canonical `.cue` directory; probes total backing duration for the final track's `cue_end_ms`; supports lossless line-preserving rewrite for `TITLE`/`PERFORMER`/`REM GENRE`/`REM DATE`.
- Add `"cue"` to `walk::EXTENSIONS` in `crates/core/src/scan/walk.rs`; expand `.cue` files into N `NewTrack` entries (`track_key = cue:<canonical_cue>#<no>`) in `crates/core/src/scan/mod.rs`.
- Add `-ss` / `-to` range support in `crates/media/src/lib.rs`, wire into `crates/app/src/media.rs`, `playback.rs`, and `transcode/{plan,worker}.rs`.
- Implement `crates/app/src/edit/cue_edit.rs` using temp-file atomic write + read-back verification + `edit_batches`/`edit_items` undo; disallow embedded cover write on CUE virtual subtracks with a structured error.

- [ ] **Step 4: Run tests to verify pass**

Run: `cargo test -p mm-core --test cue_scan && cargo test -p mm-media && cargo test -p mm-app --test cue_lifecycle`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add crates/core crates/media crates/app
git commit -m "feat(cue): support CUE sheet parsing, atomic tag editing with undo, and sliced playback/transcode"
```

---

### Task 5: IPC Contract Type Definitions & `mm-api` / `src/lib/api/types.ts` Codegen

**Files:**
- Modify: `docs/superpowers/specs/2026-11-15-ipc-contract.md` (§3 types, §4 command signatures, §5.1 managed-file security boundary)
- Modify: `crates/api/src/manual.rs` (add `WorklistId` via `numeric_id!`)
- Regenerate: `crates/api/src/types.rs` (`node scripts/gen-api-rust.mjs`)
- Regenerate: `src/lib/api/types.ts` (`npm run gen:api-types`)
- Test: `crates/api/tests/contract_equivalence.rs`, `crates/api/tests/wire.rs`

**Interfaces:**
- Produces: All new & extended wire types in `mm_api` and `src/lib/api/types.ts` before `mm-app` services implement them (`WorklistId`, `WorklistSummary`, `SelectionCoverKind`, `SelectionSummary`, `BatchRule`, `BatchEditRequest`, `BatchEditTrackPreview`, `BatchEditPreview`, `FieldDiff`, `EditSource` [`ui-single | ui-batch | agent | mcp`], `EditBatchTrack.fieldDiffs`, `OrganizeRequest`, `OrganizeItemStatus`, `OrganizePreviewItem`, `OrganizePreview`, `DuplicateGroup`, `ProviderPreset`, extended `TrackRow`, extended `ColumnId`, `LibrarySettings.columnWidths`, `LibraryQuery.worklistId`, `AgentContext.worklistId` / `worklistName`).

- [ ] **Step 1: Update IPC contract §3, §4, §5.1 and add `WorklistId` in `crates/api/src/manual.rs`**

Define every wire struct/enum cleanly in `docs/superpowers/specs/2026-11-15-ipc-contract.md` §3 and every new §4 command signature (`worklists_list`, `worklist_create`, `worklist_rename`, `worklist_reorder`, `worklist_duplicate`, `worklist_clear`, `worklist_delete`, `worklist_add_paths`, `worklist_add_tracks`, `worklist_move_tracks`, `worklist_remove_tracks`, `worklist_refresh`, `selection_summary`, `batch_edit_preview`, `batch_edit_apply`, `file_organize_preview`, `file_organize_apply`, `file_organize_revert`, `worklist_find_duplicates`, `provider_presets`), and update §5.1 to document the canonical managed-file security boundary.

- [ ] **Step 2: Run Rust & TypeScript type generators**

Run: `node scripts/gen-api-rust.mjs && npm run gen:api-types`
Expected: Regenerates `crates/api/src/types.rs` and `src/lib/api/types.ts` cleanly with zero syntax errors.

- [ ] **Step 3: Verify `mm-api` contract equivalence & wire serialization tests**

Run: `cargo test -p mm-api`
Expected: PASS (`contract_equivalence` and `wire` tests green).

- [ ] **Step 4: Commit**

```bash
git add docs/superpowers/specs/2026-11-15-ipc-contract.md crates/api src/lib/api/types.ts
git commit -m "feat(api): define worklist, CUE, batch rule, organize, and duplicate wire types in IPC contract"
```

---

### Task 6: Batch Edit Rules (`preview`/`apply`), Explicit Edit Sources, & `batch_get` Field Diffs

**Files:**
- Create: `crates/app/src/edit/batch_rules.rs`
- Modify: `crates/app/src/edit/commands.rs`
- Modify: `crates/app/src/edit/engine.rs`
- Modify: `crates/app/src/edit/batches.rs`
- Test: `crates/app/tests/batch_rules_and_history.rs`

**Interfaces:**
- Consumes: `mm_api::{BatchRule, BatchEditRequest, BatchEditPreview, FieldDiff, EditSource}` (Task 5).
- Produces:
  - `BatchRule` execution (`AutoNumber`, `FindReplace`, `TextClean`, `FilenameToTags`).
  - `App::batch_edit_preview(request: BatchEditRequest) -> Result<BatchEditPreview, AppError>` (per-track before/after diffs + cover change flag + warnings for read-only / missing / WMA multi-value / CUE cover limit).
  - `App::batch_edit_apply(request: BatchEditRequest) -> Result<EditResult, AppError>` (records `Source::UiBatch`).
  - `App::batch_get(batch_id)` returning `field_diffs: Vec<FieldDiff>` from `edit_items.before` / `edit_items.after` JSON + `cover_changed: bool`.

- [ ] **Step 1: Write failing tests in `crates/app/tests/batch_rules_and_history.rs`**

Cover:
1. `three_state_fields_distinguish_keep_overwrite_and_explicit_clear` — empty `values: []` removes `comment` across tracks; omitted field stays unchanged; `source: "ui-single"` vs `"ui-batch"` persists and filters cleanly in `batches_list`.
2. `advanced_batch_rules_preview_and_apply` — auto-number with zero-pad & per-disc reset (`01/03`), regex find/replace, trim + Title Case, and `%track% - %artist% - %title%` filename parsing; verifies `batch_edit_preview` does not touch disk and `batch_edit_apply` produces exact predicted values + 1 undoable `ui-batch`.
3. `batch_get_returns_before_and_after_field_diffs_and_simple_cover_flag` — edits title + cover, asserts `batch_get` returns `{ key: "title", before: ["Old"], after: ["New"] }` and `coverChanged: true`.
4. `lyrics_property_round_trips_through_taglib_update_tags` — writes `LYRICS` on FLAC/MP3/M4A via `update_tags` and verifies read-back and `undo_batch`.

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p mm-app --test batch_rules_and_history`
Expected: FAIL to compile (`batch_edit_preview` missing on `App`).

- [ ] **Step 3: Implement `batch_rules.rs`, explicit `EditSource`, and `batch_get` diff projection**

- Implement pure deterministic rule engine in `crates/app/src/edit/batch_rules.rs` (validate regex syntax & template tokens, return `invalid-argument` on invalid regex, order tracks deterministically for `AutoNumber`, produce per-track `Vec<FieldChange>`).
- Update `crates/app/src/edit/commands.rs`, `engine.rs`, and `batches.rs`: accept `source` on `EditRequest`/`CoverRequest`, map legacy `Source::Ui` by `track_count <= 1` -> `ui-single` else `ui-batch`, project `field_diffs` from `BeforeState.properties` vs `AfterState.properties` in `batch_get`.

- [ ] **Step 4: Run tests to verify pass**

Run: `cargo test -p mm-app --test batch_rules_and_history --test edit`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add crates/app
git commit -m "feat(edit): add batch edit rules with diff preview, ui_single/ui_batch sources, and batch_get diffs"
```

---

### Task 7: Template File Rename/Move (`file_organize`), Duplicate Detection, Worklist App Services & Settings Extensions

**Files:**
- Create: `crates/app/src/worklists.rs`
- Create: `crates/app/src/organize.rs`
- Create: `crates/app/src/providers/presets.rs`
- Modify: `crates/app/src/lib.rs`
- Modify: `crates/app/src/settings.rs`
- Modify: `crates/app/src/playback.rs` (enforce `cache_limit_bytes` LRU eviction on playback cache writes)
- Modify: `crates/app/src/tasks/spec.rs` & `crates/app/src/tasks/commands.rs` (add `TaskKind::Organize`, `file_organize_revert`)
- Test: `crates/app/tests/organize_and_duplicates.rs`

**Interfaces:**
- Consumes: `mm_api` types (Task 5), `mm_core` worklists & `rebind_track_path` (Task 2).
- Produces:
  - `App::worklists_list`, `worklist_create`, `worklist_rename`, `worklist_reorder`, `worklist_duplicate`, `worklist_clear`, `worklist_delete`, `worklist_add_paths`, `worklist_add_tracks`, `worklist_move_tracks`, `worklist_remove_tracks`, `worklist_refresh`, `selection_summary`, `worklist_find_duplicates`.
  - `App::file_organize_preview(worklist_id, request) -> OrganizePreview` (sanitizes `/ \ : * ? " < > |`, detects disk collision, batch collision, traversal outside base dir, missing files, CUE virtual subtracks).
  - `App::file_organize_apply(worklist_id, request) -> Task` (executes moves atomically on same volume or copy+verify+remove cross-volume, calls `db.rebind_track_path` preserving `track_id`, records `moved: Vec<(TrackId, old_path, new_path)>` in task report).
  - `App::file_organize_revert(task_id) -> Task` (reverts moved paths back to `old_path` where no conflict exists, rebinding `tracks.path` & `track_key`).
  - `App::provider_presets() -> Vec<ProviderPreset>` (OpenAI, Anthropic, DeepSeek, Qwen/通义千问, Ollama, OpenRouter).
  - `settings.library.column_widths: BTreeMap<ColumnId, i32>` and active LRU cache trimming against `settings.playback.cache_limit_bytes`.

- [ ] **Step 1: Write failing tests in `crates/app/tests/organize_and_duplicates.rs`**

Cover:
1. `organize_preview_sanitizes_illegal_chars_and_flags_collisions_and_cue_skips` — template `%artist%/%album%/%track% - %title%`, track with `/` & `:` in title sanitized, two tracks mapping to same path both flagged `collision`, CUE subtrack flagged `skipped-cue`, path escaping base dir rejected.
2. `organize_apply_moves_files_preserves_track_id_and_reverts_cleanly` — moves 2 files, verifies files exist at new paths, `track_id` unchanged, worklist & queue still reference them, `edit_items` undo still works on moved track, `file_organize_revert` moves them back when original path is free.
3. `worklist_find_duplicates_and_remove_never_deletes_disk_files` — imports 2 duplicate tracks into worklist, `worklist_find_duplicates` groups them, `worklist_remove_tracks` removes lower-bitrate copy from worklist while file remains on disk.
4. `playback_cache_evicts_oldest_files_when_cache_limit_bytes_set` — sets `cacheLimitBytes`, writes cached files exceeding limit, verifies oldest evicted while newest retained.

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p mm-app --test organize_and_duplicates`
Expected: FAIL to compile (`file_organize_preview` / `worklist_find_duplicates` missing).

- [ ] **Step 3: Implement `worklists.rs`, `organize.rs`, `providers/presets.rs`, and `settings.rs` / `playback.rs` updates**

- Implement `crates/app/src/worklists.rs` wrapping `mm-core` worklist methods, spawning import/refresh tasks on `TaskRegistry` (emitting `LibraryChanged`), and enforcing managed-file security.
- Implement `crates/app/src/organize.rs` with strict canonical base-dir containment, character sanitization, conflict checks, atomic/cross-device move, `rebind_track_path`, and `file_organize_revert`.
- Add `column_widths` sanitization (`80..=640px` clamp) and updated `DEFAULT_DOCK_WIDTH = 360`, `MIN_DOCK_WIDTH = 320`, `MAX_DOCK_WIDTH = 520` in `crates/app/src/settings.rs`; enforce `cache_limit_bytes` LRU eviction in `crates/app/src/playback.rs`.
- Add `crates/app/src/providers/presets.rs` returning static preset templates.

- [ ] **Step 4: Run tests to verify pass**

Run: `cargo test -p mm-app --test organize_and_duplicates --test settings --test playback --test tasks --test contract_surface`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add crates/app
git commit -m "feat(app): add worklist services, file organize preview/apply/revert, duplicate finder, and settings extensions"
```

---

### Task 8: Tauri Commands, Regenerated `bindings.ts`, Frontend API Client, Hooks & Fixture Backend

**Files:**
- Regenerate: `src/lib/api/bindings.ts`
- Create: `src-tauri/src/commands/worklists.rs`
- Modify: `src-tauri/src/commands/{mod,library,edit,tasks,providers,conversations}.rs`
- Modify: `src-tauri/src/lib.rs` (register all new commands in `bindings_builder()`)
- Modify: `src/lib/api/client.ts`, `src/lib/api/tauri-api.ts`, `src/lib/api/hooks.ts`
- Create: `src/lib/api/fixture/worklists.ts`, `src/lib/api/fixture/organize.ts`
- Modify: `src/lib/api/fixture/{index,records,library,edit,tasks,settings,providers,agent}.ts`
- Test: `tests/api/worklists-contract.test.ts`

**Interfaces:**
- Consumes: Task 5 wire types and Task 6–7 `App` methods.
- Produces:
  - Regenerated `src/lib/api/bindings.ts` passing `src-tauri` `contract_surface` / `bindings_equivalence` / `binding_argument_names`.
  - `Api` interface methods & React Query hooks (`useWorklists`, `useCreateWorklist`, `useRenameWorklist`, `useReorderWorklists`, `useDuplicateWorklist`, `useClearWorklist`, `useDeleteWorklist`, `useAddPathsToWorklist`, `useAddTracksToWorklist`, `useMoveTracksBetweenWorklists`, `useRemoveTracksFromWorklist`, `useRefreshWorklist`, `useSelectionSummary`, `useBatchEditPreview`, `useBatchEditApply`, `useFileOrganizePreview`, `useFileOrganizeApply`, `useFileOrganizeRevert`, `useWorklistDuplicates`, `useProviderPresets`) backed by both `createTauriApi()` and `createFixtureApi()`.

- [ ] **Step 1: Wire Tauri commands & export `bindings.ts`**

- Create `src-tauri/src/commands/worklists.rs` and update `commands/{edit,tasks,providers,conversations,library}.rs` + `src-tauri/src/lib.rs`.
- Run Tauri binding export test to regenerate `src/lib/api/bindings.ts`:
  Run: `cargo test --manifest-path src-tauri/Cargo.toml --test bindings_export`

- [ ] **Step 2: Write failing frontend API & fixture contract test**

Create `tests/api/worklists-contract.test.ts` exercising `createFixtureApi()` for worklist CRUD, cross-list add/move/remove, `selectionSummary` (`same`/`mixed`/`none`), `batchEditPreview`/`Apply` (3-state + auto-number + regex + filename→tags), `batchGet` field diffs, `fileOrganizePreview`/`Apply`/`Revert`, `worklistFindDuplicates`, and `providerPresets`.

- [ ] **Step 3: Run test to verify failure**

Run: `npx vitest run tests/api/worklists-contract.test.ts`
Expected: FAIL (`worklistsList` not implemented on fixture API).

- [ ] **Step 4: Implement `client.ts`, `tauri-api.ts`, `hooks.ts`, and `fixture/` support**

- Update `src/lib/api/client.ts` (`Api`), `tauri-api.ts` (wrapping generated `commands.*`), and `hooks.ts` (`apiKeys` + all new hooks + `onLibraryChanged` invalidation including `apiKeys.worklists`).
- Implement `src/lib/api/fixture/worklists.ts`, `organize.ts`, and update existing fixture modules so dev mode and UI tests run with rich multi-worklists, CUE sample tracks, LRC lyrics, duplicate pairs, and full audio specs.

- [ ] **Step 5: Run full backend contract parity & frontend API tests**

Run:
```bash
cargo test -p mm-api -p mm-core -p mm-edit -p mm-media -p mm-app
cargo test --manifest-path src-tauri/Cargo.toml
npx vitest run tests/api/worklists-contract.test.ts
npm run typecheck
```
Expected: ALL PASS (including `contract_equivalence`, `contract_surface`, `bindings_equivalence`, `binding_argument_names`).

- [ ] **Step 6: Commit**

```bash
git add src-tauri src/lib/api tests/api/worklists-contract.test.ts
git commit -m "feat(ipc): wire Tauri commands, regenerate bindings.ts, and implement frontend hooks and fixtures"
```
