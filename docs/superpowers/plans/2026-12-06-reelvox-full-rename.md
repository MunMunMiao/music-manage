# Reelvox Full Clean-Slate Rename Implementation Plan

> **For agentic workers:** Execute this plan task-by-task in order, checking off steps (`- [x]`) or verifying each task's gate before moving to the next. Every commit must pass the repository's pre-commit hook (`bash scripts/guardrails.sh`).

**Goal:** Perform a full clean-slate rename of the workspace from `Music Manage` (`music-manage`, `mm-*`, `MM_*`) to **Reelvox** (`reelvox`, `rv-*`, `RV_*`) with zero legacy compatibility fallbacks, and repoint `git remote origin` to `git@github.com:MunMunMiao/reelvox.git`.

**Architecture:** Because Cargo resolves all workspace members simultaneously and `.githooks/pre-commit` enforces `scripts/guardrails.sh` on every commit, the rename is sequenced into six clean, independently verifiable milestones: (1) local git config & hook scripts, (2) atomic Cargo workspace / C++ FFI / `xtask` / env-var cutover, (3) clean-slate runtime persistence / URI scheme / IPC / staging files cutover, (4) 10-locale UI branding & built-in skills, (5) CI / packaging / FFmpeg scripts / active docs, and (6) zero-residue audit + full verification suite.

**Tech Stack:** Rust (edition 2024, `resolver = "3"`, `rust-version = "1.98"`), GPUI (`gpui-kit` `0.11.0`), C++17 static TagLib FFI (`cc` + `cmake`), SQLite (`rusqlite`), `rig` / `rig-rmcp`, GitHub Actions, `xtask` guardrails, `cargo-nextest`, `cargo-deny`, `cargo-machete`, `actionlint`.

**Spec:** `docs/superpowers/specs/2026-12-06-reelvox-full-rename-design.md`

## Global Constraints

- Brand display name is `Reelvox` uniformly across all 10 locales (`en-US`, `zh-Hans`, `zh-Hant-HK`, `zh-Hant-TW`, `ja`, `ko`, `ar`, `es`, `fr`, `ru`); shipping binary is `reelvox`.
- All 21 internal workspace crates switch `mm-*` → `rv-*` (`mm_*` → `rv_*`); `xtask` and `crates/rig-sqlite-compat` keep their names.
- All active `MM_*` env vars and compile-time env keys switch to `RV_*`; native TagLib FFI switches `mm_taglib.*` / `MM_TAGLIB_*` / `mm_taglib_*` → `rv_taglib.*` / `RV_TAGLIB_*` / `rv_taglib_*`.
- Clean-slate persistence policy (zero legacy fallbacks): data dir defaults directly to `<platform-app-data>/reelvox` (no nested `-data` directory, no `library.db` legacy fallback), OS keyring service is `"reelvox"` (no `"music-manage"` read fallback), SQLite namespaces are `"reelvox:context-compaction"`, `"reelvox:compaction:v2-cjk:..."`, and `"reelvox:context-meter"`.
- Internal media URI scheme switches `mm-media://` → `rv-media://` with no hardcoded byte-length magic number.
- Non-brand tokens MUST NOT be modified: `[mm:ss]`, `[mm:ss.xx]`, `[mm:ss.xxx]`, `h:mm:ss`, `comm_size`, `taglib/` submodule contents, `MonoTheme` / `MonoButton` / Monochrome Pro visual system names, `resources/icons/*`, untracked `.claude/`, and dated historical docs (`docs/desktop-redesign.md`, `docs/README-desktop.md`, `docs/ai-agent-plan.md`, dated files in `docs/superpowers/` before `2026-12-06`).
- Prefix non-interactive `cargo` invocations with `CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0`.
- Never relax `[workspace.lints]`, `#![forbid(unsafe_code)]`, or `xtask` guardrails; never push to GitHub automatically.

## Review Focus

1. **Case-insensitive and malformed `rv-media://` parsing without hardcoded slice lengths:** `media_cover_request` previously sliced `src.get(..11)` for `"mm-media://"`. It must accept `RV-MEDIA://cover/1`, reject legacy `mm-media://cover/1`, and reject short strings (`< 11` bytes) without panicking — pinned by unit tests in Task 3.
2. **Clean-slate data directory ignores leftover `library.db` or `music-manage-data`:** `resolve_data_dir_with(None, base)` must return `base` directly even when `base/library.db` or `base/music-manage-data` exists; empty `RV_DATA_DIR=""` must fall back to `base`; non-empty `RV_DATA_DIR` must win — pinned by unit test in Task 3.
3. **Word-boundary safety on non-brand `mm` tokens:** Automated replacements must not corrupt `[mm:ss]` / `h:mm:ss` timestamp format docs/placeholders/tests, `comm_size` in `rv-media/src/tests/common.rs`, or the `taglib/` submodule — pinned by explicit checks in Task 2 and Task 6.
4. **Chained local git hooks remain active after `mm.chainedHooksPath` → `rv.chainedHooksPath`:** Migrating this clone's `.git/config` before committing ensures the user's global hooks keep running, and re-running `bash scripts/install-git-hooks.sh` preserves `rv.chainedHooksPath` — pinned in Task 1.
5. **CI / `--locked` / `cargo deny` / `xtask` parity after crate renames:** `Cargo.lock`, `deny.toml` (`allow-build-scripts`), `.config/nextest.toml`, `.github/workflows/ci.yml` (`jq` `rv-core` check & `-p rv-ui`), and all 9 `xtask` mutation self-tests must stay in sync — pinned in Tasks 2, 5, and 6.

## File Structure Overview

- **Git config & hooks (Task 1):** local `.git/config`, `.githooks/run-chained`, `scripts/install-git-hooks.sh`.
- **Workspace crates, C++ FFI, guardrails & Cargo configs (Task 2):** `Cargo.toml`, `Cargo.lock`, `deny.toml`, `.config/nextest.toml`, `clippy.toml`, `rustfmt.toml`, `crates/rv-{core,i18n,taglib,db,secrets,media,audio,ai,app,ui-kit,plugin-api,ui}/**`, `crates/plugins/*/Cargo.toml` + `src/**`, `xtask/src/**`, `scripts/guardrails.sh`, `scripts/guardrails/toolchain_parity.sh`.
- **Runtime persistence, protocols, IPC, staging & tests (Task 3):** `crates/rv-ui/src/{shell_bridge.rs,cover.rs,state/cover_images.rs,state/image_viewer.rs,main.rs,tests.rs,library/tests.rs,settings/tests.rs}`, `crates/rv-secrets/src/secret_store.rs`, `crates/rv-db/src/selection_summary.rs`, `crates/rv-app/src/{service.rs,shell.rs,validate.rs,tests/*}`, `crates/rv-ai/src/{compaction.rs,mcp.rs,oauth.rs,agent.rs,parity_tests.rs,tests.rs}`, `crates/plugins/chat/src/{lib.rs,message_list.rs}`, `crates/rv-audio/src/{decoder/ffmpeg.rs,player/*}`, `crates/rv-media/src/{lyrics.rs,metadata_edit.rs,transcoder.rs,tests/*}`, `crates/plugins/properties/src/single/fields.rs`.
- **10-locale UI copy, About/Playground & Skills (Task 4):** `messages/parts/shell.<locale>.json` (10 files), `crates/rv-i18n/src/{menu_copy.rs,lib.rs}`, `crates/rv-ui/src/{settings/about.rs,tests.rs}`, `crates/rv-ui/examples/playground.rs`, `assets/skills/*/SKILL.md` (7 files).
- **CI, packaging, FFmpeg scripts & active docs (Task 5):** `.github/workflows/{bundle.yml,ci.yml,cache-warm.yml}`, `.github/actions/linux-deps/action.yml`, `scripts/build-ffmpeg/{build.sh,build-windows.sh,tests/*,LICENSES/*}`, `README.md`, `AGENTS.md`, `CLAUDE.md`, `PUBLIC-DOMAIN.md`, `docs/ci.md`, `docs/project-decisions.md`, `licenses/taglib/NOTICE.txt`, `messages/README.md`.
- **Verification & zero-residue audit (Task 6):** repo-wide `git grep` audit + `scripts/guardrails.sh --selftest` + `scripts/guardrails.sh --full` + `cargo build --bin reelvox --profile dev-fast`.

---

### Task 1: Repoint Git `origin` and Migrate Chained Git Hooks (`mm.chainedHooksPath` → `rv.chainedHooksPath`)

**Files:**
- Modify: `.githooks/run-chained`
- Modify: `scripts/install-git-hooks.sh`
- Local config (untracked): `.git/config`

**Interfaces:**
- Consumes: existing `.git/config` (`remote.origin.url`, `core.hooksPath`, `mm.chainedHooksPath`)
- Produces: `origin` pointing to `git@github.com:MunMunMiao/reelvox.git`, tracked hooks reading `rv.chainedHooksPath`, and local `.git/config` migrated cleanly so every subsequent commit runs chained global hooks.

- [ ] **Step 1: Update local `.git/config` for `origin` and migrate `mm.chainedHooksPath`**

Run:
```bash
git remote set-url origin git@github.com:MunMunMiao/reelvox.git
old_chained="$(git config --local --get mm.chainedHooksPath || true)"
if [ -n "$old_chained" ]; then
  git config --local rv.chainedHooksPath "$old_chained"
  git config --local --unset mm.chainedHooksPath
fi
```

- [ ] **Step 2: Rename `mm.chainedHooksPath` → `rv.chainedHooksPath` in `.githooks/run-chained` and `scripts/install-git-hooks.sh`**

Update every occurrence (comments, `git config` reads/writes/unsets, and undo instructions) in both files from `mm.chainedHooksPath` to `rv.chainedHooksPath`. Keep zero fallback reads of `mm.chainedHooksPath`.

- [ ] **Step 3: Verify git remote, hook config preservation, and guardrails**

Run:
```bash
git remote -v
bash scripts/install-git-hooks.sh
git config --local --get rv.chainedHooksPath
! git config --local --get mm.chainedHooksPath
bash scripts/guardrails.sh
```
Expected:
- `origin` shows `git@github.com:MunMunMiao/reelvox.git` for both fetch and push.
- `scripts/install-git-hooks.sh` succeeds and reports the preserved global hooks directory.
- `rv.chainedHooksPath` is set (if `mm.chainedHooksPath` was previously set) and `mm.chainedHooksPath` is unset.
- `bash scripts/guardrails.sh` passes.

- [ ] **Step 4: Commit Task 1 (including the approved spec and this plan)**

```bash
git add docs/superpowers/specs/2026-12-06-reelvox-full-rename-design.md \
        docs/superpowers/plans/2026-12-06-reelvox-full-rename.md \
        .githooks/run-chained scripts/install-git-hooks.sh
git commit -m "chore: rename git hooks config to rv.chainedHooksPath and add Reelvox rename plan"
```

---

### Task 2: Atomic Workspace Cutover (`mm-*` → `rv-*`, Native `rv_taglib`, `RV_*` Env Vars & `xtask` Guardrails)

**Files:**
- Move (`git mv`):
  - `crates/mm-core` → `crates/rv-core`
  - `crates/mm-i18n` → `crates/rv-i18n`
  - `crates/mm-taglib` → `crates/rv-taglib`
  - `crates/mm-db` → `crates/rv-db`
  - `crates/mm-secrets` → `crates/rv-secrets`
  - `crates/mm-media` → `crates/rv-media`
  - `crates/mm-audio` → `crates/rv-audio`
  - `crates/mm-ai` → `crates/rv-ai`
  - `crates/mm-app` → `crates/rv-app`
  - `crates/mm-ui-kit` → `crates/rv-ui-kit`
  - `crates/mm-plugin-api` → `crates/rv-plugin-api`
  - `crates/mm-ui` → `crates/rv-ui`
  - `crates/rv-taglib/native/mm_taglib.h` → `crates/rv-taglib/native/rv_taglib.h`
  - `crates/rv-taglib/native/mm_taglib.cpp` → `crates/rv-taglib/native/rv_taglib.cpp`
- Modify:
  - `Cargo.toml`, `Cargo.lock`
  - `crates/rv-*/Cargo.toml` (12 manifests) and `crates/plugins/*/Cargo.toml` (9 manifests)
  - `crates/rv-ui/Cargo.toml` (`[[bin]] name = "reelvox"`, `[lib] name = "rv_ui"`)
  - `crates/rv-ui/src/actions.rs` (`gpui_kit::actions!(rv_ui, [...])`)
  - `crates/rv-taglib/{build.rs,src/lib.rs,native/rv_taglib.h,native/rv_taglib.cpp}`
  - `crates/rv-core/{build.rs,src/health.rs}` (`RV_RUSTC_VERSION`)
  - All Rust files under `crates/` importing `mm_*` or reading `MM_*` env vars
  - `xtask/src/rules/{mod.rs,dag.rs,unsafe_attr.rs,ui_roots.rs,ui_drift.rs,component.rs,contract.rs,process.rs,i18n.rs,design_tokens.rs}`
  - `scripts/guardrails.sh`, `scripts/guardrails/toolchain_parity.sh`
  - `deny.toml`, `.config/nextest.toml`, `clippy.toml`, `rustfmt.toml`

**Interfaces:**
- Consumes: Task 1 clean git hooks
- Produces: Entire Cargo workspace compiling under `rv-*` / `rv_*`, binary named `reelvox`, native static lib `rv_taglib`, all `RV_*` env vars active, `Cargo.lock` regenerated, and `xtask` Rules 1–9 + mutation self-tests passing on the `rv-*` layout.

- [ ] **Step 1: `git mv` all 12 crate directories and the 2 native TagLib files**

Run:
```bash
for crate in core i18n taglib db secrets media audio ai app ui-kit plugin-api ui; do
  git mv "crates/mm-${crate}" "crates/rv-${crate}"
done
git mv crates/rv-taglib/native/mm_taglib.h crates/rv-taglib/native/rv_taglib.h
git mv crates/rv-taglib/native/mm_taglib.cpp crates/rv-taglib/native/rv_taglib.cpp
```

- [ ] **Step 2: Update root `Cargo.toml`, all 21 crate `Cargo.toml` manifests, `deny.toml`, `.config/nextest.toml`, `clippy.toml`, and `rustfmt.toml`**

Exact requirements:
- Root `Cargo.toml`: `members`, `default-members`, and `[workspace.dependencies]` use `crates/rv-*` and `rv-*` / `rv-plugin-*`.
- `crates/rv-ui/Cargo.toml`: `name = "rv-ui"`, `[lib] name = "rv_ui"`, `[[bin]] name = "reelvox"`, all workspace deps & `test-support` feature forwards use `rv-*` / `rv-plugin-*`.
- All 9 `crates/plugins/*/Cargo.toml`: `name = "rv-plugin-<id>"`, descriptions replace `Music Manage` with `Reelvox`, deps use `rv-*`.
- `crates/rv-plugin-api/Cargo.toml`: description replaces `Music Manage` with `Reelvox`.
- `deny.toml`: `allow-build-scripts` entries `"mm-core"`, `"mm-i18n"`, `"mm-taglib"` → `"rv-core"`, `"rv-i18n"`, `"rv-taglib"`, plus comments updated.
- `.config/nextest.toml`: comments and all `package(=mm-*)` filters updated to `package(=rv-*)`. Also update the regex in `crates/rv-ui/src/tests.rs` (`nextest_media_tools_filter_covers_every_ffmpeg_plugin_test`) from `package\(=mm-ui\)` to `package\(=rv-ui\)`.
- `clippy.toml` & `rustfmt.toml`: header comments replace `music-manage` with `reelvox`.

- [ ] **Step 3: Rename all Rust crate imports, C++ FFI symbols, GPUI action namespace, and `MM_*` env vars using word-boundary-safe edits**

Perform targeted word-boundary replacements across `crates/` (never touching `taglib/`):
1. Crate path / ident renames (word-bounded `\b`):
   - `mm_core` → `rv_core`, `mm_i18n` → `rv_i18n`, `mm_taglib` → `rv_taglib`, `mm_db` → `rv_db`, `mm_secrets` → `rv_secrets`, `mm_media` → `rv_media`, `mm_audio` → `rv_audio`, `mm_ai` → `rv_ai`, `mm_app` → `rv_app`, `mm_ui_kit` → `rv_ui_kit`, `mm_plugin_api` → `rv_plugin_api`, `mm_ui` → `rv_ui`
   - `mm_plugin_{chat,cover_viewer,lyrics,oscilloscope,peak_meter,properties,spectrogram,spectrum,transcode}` → `rv_plugin_<id>`
2. Native C++ FFI in `crates/rv-taglib/{build.rs,src/lib.rs,native/rv_taglib.h,native/rv_taglib.cpp}`:
   - Include `#include "rv_taglib.h"`, guard `RV_TAGLIB_H`, `build.compile("rv_taglib")`, `cargo:rerun-if-changed=native/rv_taglib.{h,cpp}`, all `MM_TAGLIB_*` → `RV_TAGLIB_*`, all `mm_taglib_*` → `rv_taglib_*`.
3. Active `MM_*` env vars & compile-time env keys across `crates/`:
   - `MM_DATA_DIR` → `RV_DATA_DIR`
   - `MM_FFMPEG_PATH` → `RV_FFMPEG_PATH`
   - `MM_FFPROBE_PATH` → `RV_FFPROBE_PATH`
   - `MM_RESOURCES_PATH` → `RV_RESOURCES_PATH`
   - `MM_TAGLIB_SOURCE_DIR` → `RV_TAGLIB_SOURCE_DIR`
   - `MM_RENDERING_DUMP_DIR` → `RV_RENDERING_DUMP_DIR`
   - `MM_RUSTC_VERSION` → `RV_RUSTC_VERSION`
   - `MM_OAUTH_LOOPBACK_AUTO_FOLLOW` → `RV_OAUTH_LOOPBACK_AUTO_FOLLOW`
   - `MM_BENCH_SECS` → `RV_BENCH_SECS`
   - `MM_AUDIO_DECODER_INHERITED_PIPES` → `RV_AUDIO_DECODER_INHERITED_PIPES`
   - `MM_AUDIO_DECODER_PIPE_DESCENDANT` → `RV_AUDIO_DECODER_PIPE_DESCENDANT`
   - `MM_TEST_VERSION_PIPE_DIR` → `RV_TEST_VERSION_PIPE_DIR`
   - `MM_TEST_VERSION_PIPE_HOLDER` → `RV_TEST_VERSION_PIPE_HOLDER`
4. Verify non-brand tokens were untouched:
   - `git grep -n 'comm_size' crates/rv-media/src/tests/common.rs` still matches.
   - `git grep -n '\[mm:ss' crates/rv-media/ crates/rv-taglib/ crates/plugins/lyrics/messages/` still matches.
   - `git submodule status` shows `taglib` clean (no `+` or `-` dirty markers).

- [ ] **Step 4: Update `xtask/src/rules/*`, `scripts/guardrails.sh`, and `scripts/guardrails/toolchain_parity.sh`**

Exact requirements:
- Every rule in `xtask/src/rules/` (`dag.rs`, `unsafe_attr.rs`, `ui_roots.rs`, `ui_drift.rs`, `component.rs`, `contract.rs`, `process.rs`, `i18n.rs`, `design_tokens.rs`, `mod.rs`): update all tier tables, crate names (`mm-*` → `rv-*`), crate import strings (`mm_*` → `rv_*`), directory paths (`crates/mm-*` → `crates/rv-*`), allowlist paths, error messages, temp dir prefixes (`mm-shared-sources-` → `rv-shared-sources-`, `mm-i18n-guardrails-` → `rv-i18n-guardrails-`), and synthetic test fixtures.
- `scripts/guardrails.sh`: header comment (`music-manage` → `reelvox`), `MM_XTASK_BIN` → `RV_XTASK_BIN`, `crates/mm-ui/Cargo.toml` → `crates/rv-ui/Cargo.toml`, `-p mm-ui` → `-p rv-ui`, and rule comments `mm-*` → `rv-*`.
- `scripts/guardrails/toolchain_parity.sh`: `crates/mm-core` → `crates/rv-core` in both real checks and `--selftest` fixture.

- [ ] **Step 5: Format imports (`cargo fmt --all`), regenerate `Cargo.lock`, and verify workspace compilation + guardrails self-tests**

Note: Renaming `mm_*` → `rv_*` changes alphabetical `use` import ordering (`rv_*` sorts after `rand`/`regex`/`reqwest`/`rfd`/`rig`/`rodio`/`rusqlite`), so run `cargo fmt --all` before `scripts/guardrails.sh`.

Run:
```bash
cargo fmt --all
CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0 \
  cargo check --workspace --all-targets
CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0 \
  cargo check -p rv-ui --all-targets --features test-support
CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0 \
  cargo test -p xtask
bash scripts/guardrails.sh --selftest
```
Expected:
- `Cargo.lock` updated with zero `mm-*` workspace entries.
- `cargo check` passes cleanly across all targets including `rv-ui` `test-support` plugins & rendering targets.
- All `xtask` unit tests pass.
- `bash scripts/guardrails.sh --selftest` exits 0 (`Rules 1–9`, mutation selftests, `cargo fmt --check`, `actionlint`).

- [ ] **Step 6: Commit Task 2**

```bash
git add -A
git commit -m "refactor: rename workspace crates mm-* to rv-*, binary to reelvox, and MM_* env vars to RV_*"
```

---

### Task 3: Clean-Slate Runtime Persistence, `rv-media://` URI Scheme, IPC, Staging Files & Internal IDs

**Files:**
- Modify: `crates/rv-ui/src/shell_bridge.rs:197-249`
- Modify: `crates/rv-ui/src/main.rs:1-35`
- Modify: `crates/rv-ui/src/tests.rs` (data-dir tests & `rv-media://` tests)
- Modify: `crates/rv-secrets/src/secret_store.rs:260-266,1125-1140`
- Modify: `crates/rv-db/src/selection_summary.rs` (`rv-media://cover/{id}`)
- Modify: `crates/rv-app/src/{service.rs,shell.rs,validate.rs}` + `crates/rv-app/src/tests/{coverage.rs,e2e.rs,shell.rs}`
- Modify: `crates/rv-ui/src/{cover.rs,state/cover_images.rs,state/image_viewer.rs,library/tests.rs,settings/tests.rs}`
- Modify: `crates/rv-ai/src/{compaction.rs,mcp.rs,oauth.rs,agent.rs,parity_tests.rs,tests.rs}`
- Modify: `crates/plugins/chat/src/{lib.rs,message_list.rs}`
- Modify: `crates/rv-audio/src/{decoder/ffmpeg.rs,player/feed.rs,player/mod.rs,player/output.rs,player/stream.rs}`
- Modify: `crates/rv-media/src/{lyrics.rs,metadata_edit.rs,transcoder.rs}` + `crates/rv-media/src/tests/{perf_bench.rs,transcode.rs}`
- Modify: `crates/plugins/properties/src/single/fields.rs`
- Modify: `crates/rv-taglib/taglib_worktree.rs` (doc comment & unit test fixture paths referencing `music-manage` → `reelvox`)

**Interfaces:**
- Consumes: Task 2 `rv-*` workspace and `RV_*` env vars
- Produces:
  - `rv_ui::shell_bridge::resolve_data_dir_with(env_dir: Option<OsString>, base: PathBuf) -> PathBuf` (clean-slate: non-empty `env_dir` wins, else `base` directly; `platform_data_dir()` ends in `reelvox`)
  - `rv_secrets::DEFAULT_KEYRING_SERVICE: &str = "reelvox"`
  - Internal media scheme `rv-media://{cover,audio,stream}/{id}` parsed with `MEDIA_SCHEME_PREFIX.len()` instead of hardcoded `11`
  - Clean `reelvox:*` SQLite namespaces, `Reelvox` AI/MCP/OAuth identities, `\\.\pipe\reelvox-ffmpeg-...`, `rv-audio-*` threads, `.rv-*` atomic staging files, `"rv-code-block"`.

- [ ] **Step 1: Update clean-slate data directory in `crates/rv-ui/src/shell_bridge.rs` and `crates/rv-ui/src/main.rs` + unit test**

1. In `crates/rv-ui/src/shell_bridge.rs`:
   - `platform_data_dir()` returns:
     - macOS: `home_dir().join("Library/Application Support/reelvox")`
     - Windows: `PathBuf::from(appdata).join("reelvox")` (fallback `LOCALAPPDATA`, then `PathBuf::from("reelvox")`)
     - Linux/other Unix: `PathBuf::from(xdg).join("reelvox")` (fallback `home_dir().join(".local/share/reelvox")`)
   - `resolve_data_dir_with(env_dir: Option<std::ffi::OsString>, base: PathBuf) -> PathBuf`: return `PathBuf::from(dir)` if `env_dir` is `Some` and non-empty, else return `base` directly (no `music-manage-data`, no `library.db` legacy branch).
2. In `crates/rv-ui/src/main.rs`: update doc comment to `` //! `reelvox` desktop process. `` and `.expect("open reelvox")`.
3. In `crates/rv-ui/src/tests.rs`: replace `resolve_data_dir_with_default_and_legacy_library_db` with `resolve_data_dir_with_default_and_env_override` asserting:
   - `resolve_data_dir_with(None, base.clone()) == base` (even after creating `base.join("library.db")` and `base.join("music-manage-data")`)
   - `resolve_data_dir_with(Some("custom-data".into()), base.clone()) == PathBuf::from("custom-data")`
   - `resolve_data_dir_with(Some(OsString::new()), base.clone()) == base`
   - Temp dir prefix uses `"rv-ui-data-dir-..."`.

- [ ] **Step 2: Update OS keyring service in `crates/rv-secrets/src/secret_store.rs`**

Set `pub const DEFAULT_KEYRING_SERVICE: &str = "reelvox";` and update the unit test `os_keyring_cipher_construction_does_not_format_key_material` assertions to expect `"reelvox"`. Update any `mm-secrets-*` test temp dir prefixes in `crates/rv-secrets` to `rv-secrets-*`.

- [ ] **Step 3: Switch `mm-media://` → `rv-media://` across `rv-db`, `rv-app`, and `rv-ui` + pin Review Focus #1 tests**

1. Update all producers & validators:
   - `crates/rv-db/src/selection_summary.rs`: `format!("rv-media://cover/{id}")`
   - `crates/rv-app/src/service.rs`: `format!("rv-media://audio/{}", ...)` and `format!("rv-media://stream/{}", ...)`
   - `crates/rv-app/src/shell.rs`: `src.strip_prefix("rv-media://cover/")`
   - `crates/rv-ui/src/cover.rs` and `crates/rv-ui/src/state/image_viewer.rs`: `format!("rv-media://cover/...")`
   - `crates/rv-ui/src/state/cover_images.rs`:
     ```rust
     const MEDIA_SCHEME_PREFIX: &str = "rv-media://";
     ```
     Replace `src.get(..11)` / `"mm-media://"` / `url.scheme() != "mm-media"` with `src.get(..MEDIA_SCHEME_PREFIX.len())`, `MEDIA_SCHEME_PREFIX`, and `url.scheme() != "rv-media"`.
2. Update all existing tests in `crates/rv-app/src/{validate.rs,tests/{coverage.rs,e2e.rs,shell.rs}}` and `crates/rv-ui/src/{library/tests.rs,tests.rs}` from `mm-media://` to `rv-media://`.
3. Add explicit unit test assertions in `crates/rv-ui/src/state/cover_images.rs` (or `crates/rv-ui/src/tests.rs`) covering Review Focus #1:
   - `media_cover_request("RV-MEDIA://cover/7?v=abc") == Some((7, Some("abc".to_owned())))`
   - `media_cover_request("mm-media://cover/7") == None`
   - `media_cover_request("rv://1") == None` (short string `< MEDIA_SCHEME_PREFIX.len()` does not panic)

- [ ] **Step 4: Update AI, MCP, OAuth, Chat namespaces & renderer ID**

- `crates/rv-ai/src/compaction.rs`: `CHECKPOINT_NAMESPACE = "reelvox:context-compaction"` and `strategy_key` strings `"reelvox:compaction:v2-cjk:{model}:maxTokens={budget}"` / `"reelvox:compaction:v2-cjk:maxTokens={budget}"`. Update unit tests in `compaction.rs`, `parity_tests.rs`, `tests.rs`.
- `crates/rv-ai/src/mcp.rs`: `rig_rmcp::client_config("reelvox", "0.1.0")`.
- `crates/rv-ai/src/oauth.rs`: `"client_name": format!("Reelvox ({})", self.server_name)` and `"<html><body><h1>Authorization complete</h1><p>You may return to Reelvox.</p></body></html>"`.
- `crates/rv-ai/src/agent.rs`: `"You are the Reelvox desktop assistant. Use the library and MCP tools to inspect tracks, fix metadata tags cleanly, import files, manage playlists, and run audio workflows safely.\n"`.
- `crates/plugins/chat/src/lib.rs`: `const CONTEXT_METER_NAMESPACE: &str = "reelvox:context-meter";`.
- `crates/plugins/chat/src/message_list.rs`: `"mm-code-block"` → `"rv-code-block"`.

- [ ] **Step 5: Update IPC pipes, audio thread names, atomic staging file prefixes, and test temp prefixes**

- `crates/rv-audio/src/decoder/ffmpeg.rs`: `r"\\.\pipe\reelvox-ffmpeg-{}-{id}"` and thread name `"rv-audio-ffmpeg"`.
- `crates/rv-audio/src/player/{feed.rs,mod.rs,output.rs,stream.rs}`: thread names and doc comments `mm-audio-{feed,output,drain,decode}` → `rv-audio-{feed,output,drain,decode}`.
- `crates/rv-media/src/{lyrics.rs,metadata_edit.rs,transcoder.rs}` and `crates/plugins/properties/src/single/fields.rs` + `crates/rv-media/src/tests/{perf_bench.rs,transcode.rs}`: `.mm-tmp-` → `.rv-tmp-`, `.mm-reserve` → `.rv-reserve`, `.mm-lrc-` → `.rv-lrc-`, `.mm-edit-cue-` → `.rv-edit-cue-`, `.mm-edit-` → `.rv-edit-`, `.mm-undo-cue-` → `.rv-undo-cue-`, `.mm-cover-` → `.rv-cover-`.
- Test fixture / temp path strings in `crates/rv-ui/src/{library/tests.rs,settings/tests.rs,tests.rs}`, `crates/rv-app/src/tests/shell.rs`, `crates/rv-taglib/taglib_worktree.rs`, `crates/rv-ui/examples/playground.rs`, `crates/rv-media/src/tests/*`, `crates/rv-ui-kit/src/{lib.rs,components/modal_dialog.rs}`: replace remaining `mm-*` / `music-manage` / `Music Manage` comments and fixture prefixes with `rv-*` / `reelvox` / `Reelvox`.

- [ ] **Step 6: Run targeted crate tests + guardrails**

Run:
```bash
cargo fmt --all
CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0 \
  cargo test -p rv-secrets -p rv-db -p rv-ai -p rv-taglib
CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0 \
  cargo test -p rv-ui resolve_data_dir_with_default_and_env_override
CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0 \
  cargo test -p rv-ui media_cover_request
CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0 \
  cargo test -p rv-ui nextest_media_tools_filter_covers_every_ffmpeg_plugin_test
bash scripts/guardrails.sh
```
Expected: All targeted unit tests and guardrails pass.

- [ ] **Step 7: Commit Task 3**

```bash
git add -A
git commit -m "refactor: switch persistence, rv-media scheme, AI namespaces, IPC and staging files to Reelvox"
```

---

### Task 4: Unify 10-Locale Brand Copy (`Reelvox`), About/Playground Titles & Built-in Skills

**Files:**
- Modify: `messages/parts/shell.{ar,en-US,es,fr,ja,ko,ru,zh-Hans,zh-Hant-HK,zh-Hant-TW}.json` (10 files)
- Modify: `crates/rv-i18n/src/menu_copy.rs`
- Modify: `crates/rv-i18n/src/lib.rs:175-207`
- Modify: `crates/rv-ui/src/tests.rs:4161-4183`
- Modify: `crates/rv-ui/src/settings/about.rs:583-589`
- Modify: `crates/rv-ui/examples/playground.rs` (all 8 scene titles)
- Modify: `assets/skills/{album-cleanup,artist-normalization,import-new-music,library-health-check,metadata-lookup,tag-conventions,transcode-for-device}/SKILL.md` (7 files)

**Interfaces:**
- Consumes: Task 2 `rv-i18n` & `rv-ui` crates
- Produces: Uniform `"Reelvox"` brand copy across all 10 locales, updated native menu copy, About license title `"Reelvox · CC0 1.0"`, playground titles `"Reelvox · ..."`, and built-in skills `owner: reelvox`.

- [ ] **Step 1: Update all 10 `messages/parts/shell.<locale>.json` files**

Set both `"shell.appName"` and `"shell.appTitle"` to `"Reelvox"` in every one of the 10 files (`ar`, `en-US`, `es`, `fr`, `ja`, `ko`, `ru`, `zh-Hans`, `zh-Hant-HK`, `zh-Hant-TW`).

- [ ] **Step 2: Update all 10 locale blocks in `crates/rv-i18n/src/menu_copy.rs`**

Apply exact strings:

| Locale | `app_name` | `about` | `hide` | `quit` |
| --- | --- | --- | --- | --- |
| `en-US` | `"Reelvox"` | `"About Reelvox"` | `"Hide Reelvox"` | `"Quit Reelvox"` |
| `zh-Hans` | `"Reelvox"` | `"关于 Reelvox"` | `"隐藏 Reelvox"` | `"退出 Reelvox"` |
| `zh-Hant-HK` | `"Reelvox"` | `"關於 Reelvox"` | `"隱藏 Reelvox"` | `"結束 Reelvox"` |
| `zh-Hant-TW` | `"Reelvox"` | `"關於 Reelvox"` | `"隱藏 Reelvox"` | `"結束 Reelvox"` |
| `ja` | `"Reelvox"` | `"Reelvox について"` | `"Reelvox を非表示"` | `"Reelvox を終了"` |
| `ko` | `"Reelvox"` | `"Reelvox 정보"` | `"Reelvox 가리기"` | `"Reelvox 종료"` |
| `ar` | `"Reelvox"` | `"حول Reelvox"` | `"إخفاء Reelvox"` | `"إنهاء Reelvox"` |
| `es` | `"Reelvox"` | `"Acerca de Reelvox"` | `"Ocultar Reelvox"` | `"Salir de Reelvox"` |
| `fr` | `"Reelvox"` | `"À propos de Reelvox"` | `"Masquer Reelvox"` | `"Quitter Reelvox"` |
| `ru` | `"Reelvox"` | `"О программе Reelvox"` | `"Скрыть Reelvox"` | `"Завершить Reelvox"` |

- [ ] **Step 3: Update i18n & window-title unit tests, About row, Playground titles & 7 Skills**

1. `crates/rv-i18n/src/lib.rs`: assert for every `locale in SUPPORTED_LOCALES` that `menu_copy(locale).app_name == "Reelvox"` and `t(locale, "shell.appName") == "Reelvox"`, plus `menu_copy(Locale::EnUs).about == "About Reelvox"`, `menu_copy(Locale::ZhHans).about == "关于 Reelvox"`, `menu_copy(Locale::Ar).about == "حول Reelvox"`.
2. `crates/rv-ui/src/tests.rs` (`main_window_sets_localized_title_and_root_focus_has_role`): update expected titles for `Locale::EnUs`, `Locale::ZhHans`, and `Locale::Ar` to `"Reelvox"`.
3. `crates/rv-ui/src/settings/about.rs`: `"Music Manage · CC0 1.0"` → `"Reelvox · CC0 1.0"`.
4. `crates/rv-ui/examples/playground.rs`: replace all 8 `"Music Manage · ..."` window titles with `"Reelvox · ..."`.
5. `assets/skills/*/SKILL.md` (all 7 files): `owner: music-manage` → `owner: reelvox`.

- [ ] **Step 4: Run i18n, UI title, and skills tests + guardrails**

Run:
```bash
cargo fmt --all
CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0 \
  cargo test -p rv-i18n
CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0 \
  cargo test -p rv-ui main_window_sets_localized_title_and_root_focus_has_role
CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0 \
  cargo test -p rv-ai skills
bash scripts/guardrails.sh
```
Expected: All pass, including 10-locale i18n parity check (Rule 4).

- [ ] **Step 5: Commit Task 4**

```bash
git add messages/ crates/rv-i18n/ crates/rv-ui/ assets/skills/
git commit -m "feat: unify 10-locale app branding, menus, about, playground and skills to Reelvox"
```

---

### Task 5: Update GitHub Actions Workflows, Desktop Packaging, FFmpeg Scripts & Active Documentation

**Files:**
- Modify: `.github/workflows/{bundle.yml,ci.yml,cache-warm.yml}`
- Modify: `.github/actions/linux-deps/action.yml`
- Modify: `scripts/build-ffmpeg/{build.sh,build-windows.sh}`
- Modify: `scripts/build-ffmpeg/tests/{check-build.sh,test-build-scripts.sh,test-configure-stamp.sh,test-verify-negative.sh}`
- Modify: `scripts/build-ffmpeg/LICENSES/{SOURCE_OFFER.md,LAME-NOTICE.md}`
- Modify: `README.md`, `AGENTS.md`, `CLAUDE.md`, `PUBLIC-DOMAIN.md`, `docs/ci.md`, `docs/project-decisions.md`, `licenses/taglib/NOTICE.txt`, `messages/README.md` (if any old references exist)

**Interfaces:**
- Consumes: Task 2 `rv-*` packages, `reelvox` binary, `RV_*` env vars
- Produces: Validated CI/bundle workflows, FFmpeg build scripts/notices, and accurate active documentation.

- [ ] **Step 1: Update `.github/workflows/bundle.yml`, `ci.yml`, `cache-warm.yml`, and `.github/actions/linux-deps/action.yml`**

Exact updates:
- `bundle.yml`:
  - Comments: `rv-audio`, `rv-media`, `RV_RESOURCES_PATH/binaries/`.
  - macOS: `app="release/macos/Reelvox.app"`, `cp target/release/reelvox "$app/Contents/MacOS/reelvox"`, `CFBundleName`/`CFBundleDisplayName` = `Reelvox`, `CFBundleIdentifier` = `dev.reelvox.desktop`, `CFBundleExecutable` = `reelvox`, `-volname "Reelvox"`, DMG path `"release/reelvox-${TRIPLE}.dmg"`.
  - Windows: `stage="release/reelvox-${TRIPLE}"`, `target/release/reelvox.exe` → `$stage/reelvox.exe`, archive `release/reelvox-${TRIPLE}.zip`.
  - Linux: `stage="release/reelvox-${TRIPLE}"`, `target/release/reelvox` → `$stage/reelvox`, archive `release/reelvox-${TRIPLE}.tar.gz`.
- `ci.yml`, `cache-warm.yml`, `linux-deps/action.yml`:
  - `shared-key: reelvox-${{ runner.os }}-${{ runner.arch }}`
  - `MM_FFMPEG_PATH` → `RV_FFMPEG_PATH`, `MM_FFPROBE_PATH` → `RV_FFPROBE_PATH`, `MM_XTASK_BIN` → `RV_XTASK_BIN`
  - `-p mm-ui` → `-p rv-ui`, `crates/mm-ui/tests/rendering.rs` → `crates/rv-ui/tests/rendering.rs`
  - `select(.name == "mm-core")` → `select(.name == "rv-core")`

- [ ] **Step 2: Update `scripts/build-ffmpeg/*` and legal notices**

- `scripts/build-ffmpeg/{build.sh,build-windows.sh}`: `"Music Manage ffmpeg sidecar build information"` → `"Reelvox ffmpeg sidecar build information"`, temp stage dir `mm-ffmpeg-stage.XXXXXX` → `rv-ffmpeg-stage.XXXXXX`.
- `scripts/build-ffmpeg/tests/*.sh`: temp dir prefixes `mm-*` → `rv-*`.
- `scripts/build-ffmpeg/LICENSES/{SOURCE_OFFER.md,LAME-NOTICE.md}` and `licenses/taglib/NOTICE.txt`: replace `Music Manage` with `Reelvox` (do NOT modify upstream `LGPL-*.txt`, `MPL-1.1.txt`, `OPUS-COPYING.txt`, `UTFCPP-LICENSE.txt`, or `CC0-1.0.txt`).

- [ ] **Step 3: Update active documentation**

Update `README.md`, `AGENTS.md`, `CLAUDE.md`, `PUBLIC-DOMAIN.md`, `docs/ci.md`, `docs/project-decisions.md` (and `messages/README.md` if needed):
- Replace `Music Manage` → `Reelvox`, `music-manage` → `reelvox`, `mm-*` → `rv-*`, `mm_*` → `rv_*`, `MM_*` → `RV_*`, `Music Manage.app` → `Reelvox.app`.
- Update `README.md` and `AGENTS.md` commands (`cargo run --bin reelvox`, `cargo test -p rv-ui`, `RV_FFMPEG_PATH`, `RV_RENDERING_DUMP_DIR`, etc.).
- Do NOT modify `docs/desktop-redesign.md`, `docs/README-desktop.md`, `docs/ai-agent-plan.md`, or dated files in `docs/superpowers/` prior to `2026-12-06`.

- [ ] **Step 4: Run workflow linter, FFmpeg script tests, and guardrails**

Run:
```bash
actionlint
bash scripts/build-ffmpeg/tests/test-build-scripts.sh
bash scripts/build-ffmpeg/tests/test-configure-stamp.sh
bash scripts/guardrails.sh
```
Expected: All 4 commands exit 0 with zero warnings.

- [ ] **Step 5: Commit Task 5**

```bash
git add .github/ scripts/build-ffmpeg/ licenses/ README.md AGENTS.md CLAUDE.md PUBLIC-DOMAIN.md docs/ci.md docs/project-decisions.md messages/README.md
git commit -m "chore: update CI workflows, desktop bundles, build scripts and active docs for Reelvox"
```

---

### Task 6: Zero-Residue Audit & Full Verification Gate

**Files:**
- Audit-only (fix any stragglers discovered and commit cleanly if non-empty)

**Interfaces:**
- Consumes: Tasks 1–5 committed on branch
- Produces: Proven zero-residue repository and full verification pass ready for user handoff.

- [ ] **Step 1: Run zero-residue audit across all active tracked files**

Run:
```bash
git grep -niE 'music[-_ ]?manage|musicmanage|音乐管理|音樂管理|إدارة الموسيقى' -- \
  ':!docs/desktop-redesign.md' \
  ':!docs/README-desktop.md' \
  ':!docs/ai-agent-plan.md' \
  ':!docs/superpowers/*' \
  ':!taglib'

git grep -nE '(^|[^a-zA-Z0-9_])(mm-[a-z0-9]|mm_[a-z0-9]|mm\.[a-zA-Z]|MM_[A-Z0-9_])' -- \
  ':!docs/desktop-redesign.md' \
  ':!docs/README-desktop.md' \
  ':!docs/ai-agent-plan.md' \
  ':!docs/superpowers/*' \
  ':!taglib'
```
Expected: **Zero matches** from both commands. If any match appears in an active file, fix it, re-run the grep until empty, and commit the cleanup.

Also verify non-brand invariants survived untouched:
```bash
git submodule status
git grep -n '\[mm:ss' crates/rv-media/ crates/rv-taglib/ crates/plugins/lyrics/messages/
git grep -n 'comm_size' crates/rv-media/src/tests/common.rs
git remote -v
git config --local --get rv.chainedHooksPath || true
! git config --local --get mm.chainedHooksPath
```

- [ ] **Step 2: Run full guardrail self-tests and full verification suite**

Run:
```bash
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0
bash scripts/guardrails.sh --selftest
bash scripts/guardrails.sh --full
```
Expected:
- `--selftest` passes Rules 1–9, shell & Rust mutation self-tests, `cargo fmt --check`, and `actionlint`.
- `--full` passes all Clippy configurations (including `rv-ui` `gpui-fast`/`test-support`, `gpui-pre` `devtools,test-support`, and Windows target if `x86_64-pc-windows-gnu` + `x86_64-w64-mingw32-g++` are installed on host), `cargo machete`, `cargo deny check`, `cargo nextest` workspace + `rv-ui` plugin tests (`--locked`), doctests, offscreen GPU `rendering` tests, `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --workspace`, and FFmpeg script tests.
- If a host-specific optional cross-compile prerequisite (e.g., `x86_64-w64-mingw32-g++` or `x86_64-pc-windows-gnu`) is absent so `--lint` step 4 stops, run every remaining step of `--full` explicitly (`cargo machete`, `cargo deny check`, `cargo nextest` workspace + plugins, doctests, `rendering`, `cargo doc`, FFmpeg script tests) and report the exact missing host tool in the final summary without altering `scripts/guardrails.sh`.

- [ ] **Step 3: Smoke-build the renamed `reelvox` binary**

Run:
```bash
CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0 \
  cargo build --bin reelvox --profile dev-fast
test -x target/dev-fast/reelvox
```
Expected: `target/dev-fast/reelvox` builds cleanly and is executable.

- [ ] **Step 4: Confirm clean working tree**

Run:
```bash
git status -s
git log -n 8 --oneline
```
Expected: Clean working tree, no untracked temporary files, commits cleanly sequenced, and nothing pushed to `origin`.
