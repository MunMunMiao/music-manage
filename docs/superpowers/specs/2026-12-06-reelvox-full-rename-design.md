# Reelvox Full Clean-Slate Rename Design

Date: 2026-12-06  
Status: Approved

## 1. Intent & Why

The application currently uses the placeholder name `Music Manage` (`music-manage`, `mm-*`), which does not reflect its identity as a monochrome-pro native desktop audio workbench combining local library management, metadata/CUE editing, audiophile playback and acoustic instrumentation, batch transcoding, and an integrated AI assistant.

We are renaming the application and repository to **Reelvox** (`reelvox`) — evoking the golden era of 20th-century Western analog audio (`Reel`) paired with a modern conversational AI workbench (`Vox`) — and repointing the git `origin` remote to `git@github.com:MunMunMiao/reelvox.git`.

Because the project is pre-release (`0.1.0`), the owner chose a **full clean-slate rename ("from 0, no fallbacks")** rather than carrying legacy `music-manage` / `mm-*` compatibility layers forward.

## 2. Approaches Considered

### Approach A — User-Facing Rename Only (Rejected)
- Rename user-facing brand copy, binary (`reelvox`), desktop bundles, active docs, and default data/keyring paths (optionally with fallback to legacy `music-manage` data/keyring), while keeping all 21 internal workspace crates (`mm-*`), `MM_*` env vars, C++ FFI symbols, and `xtask` rules unchanged.
- **Trade-off**: Smaller diff and preserved `git blame`, but permanently leaves `mm-*` and `MM_*` artifacts across the codebase.

### Approach B — Full Clean-Slate Rename (Selected)
- Rename everything end-to-end across user-facing branding, binary, packaging, runtime persistence, all 21 internal workspace crates (`mm-*` → `rv-*`), native C++ FFI (`mm_taglib` → `rv_taglib`), environment variables (`MM_*` → `RV_*`), `xtask` guardrails, CI workflows, scripts, active documentation, and git `origin`.
- Drop all legacy `music-manage` data-directory and keyring compatibility fallbacks.
- **Trade-off**: Large workspace-wide diff touching Cargo manifests, directory moves, Rust imports, C++ FFI, guardrails, and tests; pays the rename cost once while at `0.1.0` so the codebase starts clean with zero legacy prefix debt.

## 3. Goals, Non-Goals & Anti-Goals

### Goals
1. Repoint `git remote origin` to `git@github.com:MunMunMiao/reelvox.git`.
2. Unify all user-facing brand strings across all 10 locales, native menus, window titles, About/license views, AI prompts, OAuth pages, MCP client identity, and built-in skills to **Reelvox** / `reelvox`.
3. Rename the shipping executable to `reelvox` and update macOS, Windows, and Linux bundle definitions and CI cache keys accordingly.
4. Rename all 21 internal workspace crates from `mm-*` to `rv-*` (moving the 12 top-level crate directories under `crates/`), rename native TagLib FFI from `mm_taglib` / `MM_TAGLIB_*` to `rv_taglib` / `RV_TAGLIB_*`, and rename all active `MM_*` environment variables and build constants to `RV_*`.
5. Cut local persistence (data directory, OS keyring service, SQLite AI/chat namespaces) cleanly to `reelvox` with no legacy fallback branches.
6. Update `xtask` guardrail rules (Rules 1–9), guardrail scripts, `Cargo.lock`, `.config/nextest.toml`, `deny.toml`, `clippy.toml`, `rustfmt.toml`, GitHub Actions workflows, and active documentation (`README.md`, `AGENTS.md`, `CLAUDE.md`, `PUBLIC-DOMAIN.md`, `docs/ci.md`, `docs/project-decisions.md`, `licenses/taglib/NOTICE.txt`, `scripts/build-ffmpeg/LICENSES/*`).
7. Pass all guardrails, self-tests, strict Clippy checks, `cargo deny`, unit/integration/plugin/rendering tests, rustdoc, and FFmpeg build-script verification.

### Non-Goals
- Designing new app icons (`resources/icons/*` stay unchanged in this task).
- Rewriting historical design records (`docs/desktop-redesign.md`, `docs/README-desktop.md`, `docs/ai-agent-plan.md`, and dated files in `docs/superpowers/` prior to `2026-12-06`).
- Renaming the local checkout parent folder on disk (`/Users/munmunmiao/Documents/web/music-manage`) while the agent session is running inside it (the user may rename the local directory after completion).
- Pushing to the remote GitHub repository automatically.
- Renaming unrelated third-party/structural names (`xtask`, `crates/rig-sqlite-compat`, `taglib/` submodule, `gpui-kit`, `MonoTheme` / `MonoButton` / Monochrome Pro visual system names, `[mm:ss]` / `h:mm:ss` timestamp format strings, `comm_size` WAV/AIFF chunk field).
- Modifying untracked local `.claude/` artifacts.

### Anti-Goals
- Leaving mixed `mm-*` / `rv-*` or `Music Manage` / `Reelvox` strings in active code or active docs.
- Retaining legacy `music-manage` data-dir or keyring fallbacks.
- Relaxing `[workspace.lints]`, `xtask` guardrail rules, or skipping `--selftest` verification.
- Using unguarded global regex replacements that corrupt `[mm:ss]`, `comm_size`, `taglib/`, or upstream license text.

## 4. Detailed Naming Contract

Items marked **[Agent Call]** are sensible defaults chosen for consistency; the user may override any of them before implementation.

### 4.1 Brand, i18n & Packaging
| Surface | Old | New | Notes |
| --- | --- | --- | --- |
| Display brand name | `Music Manage` / `音乐管理` / `音樂管理` / `إدارة الموسيقى` | `Reelvox` | **[Agent Call]** Keep proper brand name `Reelvox` untranslated across all 10 locales (`messages/parts/shell.*.json` and `crates/rv-i18n/src/menu_copy.rs`). Localized menu verbs wrap `Reelvox` (e.g., `关于 Reelvox` / `隐藏 Reelvox` / `退出 Reelvox`, `關於 Reelvox` / `隱藏 Reelvox` / `結束 Reelvox`, `حول Reelvox` / `إخفاء Reelvox` / `إنهاء Reelvox`, `Reelvox について`, `Reelvox 정보`, `Acerca de Reelvox`, `À propos de Reelvox`, `О программе Reelvox`). |
| Binary target (`crates/rv-ui/Cargo.toml`) | `music-manage` | `reelvox` | `target/release/reelvox[.exe]` |
| macOS app bundle | `Music Manage.app` | `Reelvox.app` | `.github/workflows/bundle.yml` |
| macOS `CFBundleName` / `CFBundleDisplayName` | `Music Manage` | `Reelvox` | `Info.plist` in `bundle.yml` |
| macOS `CFBundleExecutable` | `music-manage` | `reelvox` | `Info.plist` in `bundle.yml` |
| macOS `CFBundleIdentifier` | `dev.musicmanage.desktop` | `dev.reelvox.desktop` | **[Agent Call]** Matches previous `dev.<slug>.desktop` convention. |
| macOS DMG volname & artifact | `"Music Manage"` / `music-manage-${TRIPLE}.dmg` | `"Reelvox"` / `reelvox-${TRIPLE}.dmg` | `bundle.yml` |
| Windows & Linux staging & archives | `music-manage-${TRIPLE}[.zip\|.tar.gz]` | `reelvox-${TRIPLE}[.zip\|.tar.gz]` | `bundle.yml` |
| CI `Swatinem/rust-cache` `shared-key` | `music-manage-${{ runner.os }}-${{ runner.arch }}` | `reelvox-${{ runner.os }}-${{ runner.arch }}` | `.github/workflows/ci.yml`, `cache-warm.yml` |
| Git remote `origin` | `git@github.com:MunMunMiao/music-manage.git` | `git@github.com:MunMunMiao/reelvox.git` | User-specified |
| About license row | `"Music Manage · CC0 1.0"` | `"Reelvox · CC0 1.0"` | `crates/rv-ui/src/settings/about.rs` |
| Playground window titles | `"Music Manage · ..."` | `"Reelvox · ..."` | `crates/rv-ui/examples/playground.rs` |

### 4.2 Workspace Crates & Directories
All 12 core/UI crate directories move under `crates/` via `git mv`; the 9 built-in plugins stay under `crates/plugins/<id>/` with their Cargo package names updated:

| Old Directory | New Directory | Old Package / Lib | New Package / Lib |
| --- | --- | --- | --- |
| `crates/mm-core` | `crates/rv-core` | `mm-core` / `mm_core` | `rv-core` / `rv_core` |
| `crates/mm-i18n` | `crates/rv-i18n` | `mm-i18n` / `mm_i18n` | `rv-i18n` / `rv_i18n` |
| `crates/mm-taglib` | `crates/rv-taglib` | `mm-taglib` / `mm_taglib` | `rv-taglib` / `rv_taglib` |
| `crates/mm-db` | `crates/rv-db` | `mm-db` / `mm_db` | `rv-db` / `rv_db` |
| `crates/mm-secrets` | `crates/rv-secrets` | `mm-secrets` / `mm_secrets` | `rv-secrets` / `rv_secrets` |
| `crates/mm-media` | `crates/rv-media` | `mm-media` / `mm_media` | `rv-media` / `rv_media` |
| `crates/mm-audio` | `crates/rv-audio` | `mm-audio` / `mm_audio` | `rv-audio` / `rv_audio` |
| `crates/mm-ai` | `crates/rv-ai` | `mm-ai` / `mm_ai` | `rv-ai` / `rv_ai` |
| `crates/mm-app` | `crates/rv-app` | `mm-app` / `mm_app` | `rv-app` / `rv_app` |
| `crates/mm-ui-kit` | `crates/rv-ui-kit` | `mm-ui-kit` / `mm_ui_kit` | `rv-ui-kit` / `rv_ui_kit` |
| `crates/mm-plugin-api` | `crates/rv-plugin-api` | `mm-plugin-api` / `mm_plugin_api` | `rv-plugin-api` / `rv_plugin_api` |
| `crates/mm-ui` | `crates/rv-ui` | `mm-ui` / `mm_ui` | `rv-ui` / `rv_ui` |
| `crates/plugins/<id>` (9 plugins) | `crates/plugins/<id>` (unchanged) | `mm-plugin-<id>` / `mm_plugin_<id>` | `rv-plugin-<id>` / `rv_plugin_<id>` |

- **[Agent Call]** Prefix is `rv-*` / `rv_*` (matching the 2-letter ergonomics of `mm-*` / `mm_*`, rather than the longer `reelvox-*`).
- Unchanged crates: `xtask`, `crates/rig-sqlite-compat`.
- Crate descriptions in `Cargo.toml` updated from `Music Manage` to `Reelvox`.
- Tier hierarchy and isolation invariants in `xtask/src/rules/dag.rs` remain identical in structure, updated to `rv-*`.

### 4.3 Native C++17 FFI (`crates/rv-taglib`)
- Rename `native/mm_taglib.h` → `native/rv_taglib.h` and `native/mm_taglib.cpp` → `native/rv_taglib.cpp`.
- Rename include guard `MM_TAGLIB_H` → `RV_TAGLIB_H`.
- Rename all C enum/macro constants `MM_TAGLIB_*` → `RV_TAGLIB_*` and all C struct/function symbols `mm_taglib_*` → `rv_taglib_*`.
- Update `crates/rv-taglib/build.rs` to watch `native/rv_taglib.{h,cpp}`, read/emit `RV_TAGLIB_SOURCE_DIR`, and call `build.compile("rv_taglib")`.
- Update `crates/rv-taglib/src/lib.rs` `extern "C"` bindings and safe wrapper comments accordingly. Keep `#![forbid(unsafe_code)]` confinement strictly limited to `crates/rv-taglib` in `xtask/src/rules/unsafe_attr.rs`.

### 4.4 Persistence, Runtime State & Clean-Slate Policy (No Fallbacks)
1. **Default App Data Directory** (`crates/rv-ui/src/shell_bridge.rs`):
   - **[Agent Call]** Collapse the old legacy `base/music-manage-data` nesting and remove the legacy `base/library.db` fallback check so fresh installs use the clean platform directory directly:
     - If `RV_DATA_DIR` is set and non-empty: use `PathBuf::from(dir)`.
     - macOS: `~/Library/Application Support/reelvox`
     - Windows: `%APPDATA%\reelvox` (fallback `%LOCALAPPDATA%\reelvox`, then `reelvox`)
     - Linux: `$XDG_DATA_HOME/reelvox` (fallback `~/.local/share/reelvox`)
   - Update `resolve_data_dir_with` unit tests in `crates/rv-ui/src/tests.rs` to test the clean `RV_DATA_DIR` override and default platform directory behavior (no legacy `music-manage-data` / `library.db` branch).
2. **OS Keyring Service** (`crates/rv-secrets/src/secret_store.rs`):
   - `DEFAULT_KEYRING_SERVICE = "reelvox"` (no fallback read of `"music-manage"`).
   - Keep `DEFAULT_KEYRING_USER = "master-key"`.
   - Keep existing `v1:safe:` error messaging if unrelated to the app name (it describes an envelope format), or leave cipher envelope versioning untouched.
3. **SQLite AI / Chat Persistence Namespaces**:
   - `crates/rv-ai/src/compaction.rs`: `CHECKPOINT_NAMESPACE = "reelvox:context-compaction"` and `strategy_key` prefix `"reelvox:compaction:v2-cjk:..."`.
   - `crates/plugins/chat/src/lib.rs`: `CONTEXT_METER_NAMESPACE = "reelvox:context-meter"`.
4. **AI Assistant, MCP, OAuth & Skills**:
   - `crates/rv-ai/src/agent.rs`: system prompt identifies `"Reelvox desktop assistant"`.
   - `crates/rv-ai/src/mcp.rs`: `rig_rmcp::client_config("reelvox", "0.1.0")`.
   - `crates/rv-ai/src/oauth.rs`: `"client_name": format!("Reelvox ({})", self.server_name)` and completion HTML `"You may return to Reelvox."`.
   - `assets/skills/*/SKILL.md` (all 7 skills): `owner: reelvox`.
5. **Runtime IPC, Internal URI Scheme, Threads, Atomic Staging Files & Internal UI Identifiers**:
   - Internal media URI scheme (`crates/rv-db`, `crates/rv-app`, `crates/rv-ui` + tests): **[Agent Call]** `mm-media://` → `rv-media://` (`rv-media://cover/{id}`, `rv-media://audio/{id}`, `rv-media://stream/{id}`), replacing the hardcoded 11-byte slice `src.get(..11)` in `crates/rv-ui/src/state/cover_images.rs` with `const MEDIA_SCHEME_PREFIX: &str = "rv-media://"; src.get(..MEDIA_SCHEME_PREFIX.len())`.
   - Windows FFmpeg named pipe (`crates/rv-audio/src/decoder/ffmpeg.rs`): `\\.\pipe\reelvox-ffmpeg-{pid}-{id}`.
   - Audio thread names (`crates/rv-audio`): `rv-audio-{ffmpeg,feed,output,drain,decode}`.
   - Atomic staging files (`crates/rv-media`, `crates/plugins/properties`): `.rv-tmp-*`, `.rv-reserve`, `.rv-lrc-*`, `.rv-edit-*`, `.rv-edit-cue-*`, `.rv-undo-cue-*`, `.rv-cover-*`.
   - GPUI action namespace (`crates/rv-ui/src/actions.rs`): `gpui_kit::actions!(rv_ui, [...])`.
   - Chat code-block renderer key (`crates/plugins/chat/src/message_list.rs`): `"rv-code-block"`.
   - Temp directory prefixes in tests and build scripts (`mm-*` → `rv-*`).

### 4.5 Environment Variables & Compile-Time Env Keys (`MM_*` → `RV_*`)
Every active `MM_*` env var switches cleanly to `RV_*` with no fallback reads:
- `RV_DATA_DIR` (`crates/rv-ui/src/shell_bridge.rs`)
- `RV_FFMPEG_PATH`, `RV_FFPROBE_PATH`, `RV_RESOURCES_PATH` (`crates/rv-media`, `crates/rv-audio`, `.github/workflows/{ci,cache-warm,bundle}.yml`, `.github/actions/linux-deps/action.yml`, docs)
- `RV_TAGLIB_SOURCE_DIR` (`crates/rv-taglib/build.rs`, `crates/rv-taglib/src/lib.rs`, `crates/rv-media`)
- `RV_RENDERING_DUMP_DIR` (`crates/rv-ui/tests/rendering.rs`, docs)
- `RV_XTASK_BIN` (`scripts/guardrails.sh`, `.github/workflows/ci.yml`)
- `RV_RUSTC_VERSION` (`crates/rv-core/build.rs`, `crates/rv-core/src/health.rs`)
- `RV_OAUTH_LOOPBACK_AUTO_FOLLOW` (`crates/rv-app/src/shell.rs`)
- `RV_BENCH_SECS` (`crates/rv-audio/tests/perf_and_stress.rs`)
- `RV_AUDIO_DECODER_INHERITED_PIPES`, `RV_AUDIO_DECODER_PIPE_DESCENDANT` (`crates/rv-audio/src/decoder/ffmpeg/tests.rs`)
- `RV_TEST_VERSION_PIPE_DIR`, `RV_TEST_VERSION_PIPE_HOLDER` (`crates/rv-media/src/binaries.rs`)

### 4.6 Guardrails, Configs, Scripts & Active Docs
- **`xtask/src/rules/*`**: Update all 9 rule definitions, allowlists/paths, diagnostics messages, and synthetic test fixtures (`dag.rs`, `unsafe_attr.rs`, `ui_roots.rs`, `ui_drift.rs`, `component.rs`, `contract.rs`, `process.rs`, `i18n.rs`, `design_tokens.rs`, `mod.rs`) from `mm-*`/`mm_*` to `rv-*`/`rv_*`.
- **Scripts & Git Hooks**: `scripts/guardrails.sh`, `scripts/guardrails/toolchain_parity.sh`, `scripts/install-git-hooks.sh`, `.githooks/run-chained`, `scripts/build-ffmpeg/build.sh`, `scripts/build-ffmpeg/build-windows.sh`, `scripts/build-ffmpeg/tests/*`, `scripts/build-ffmpeg/LICENSES/{SOURCE_OFFER.md,LAME-NOTICE.md}`.
  - **[Agent Call]** Rename git hook config key `mm.chainedHooksPath` → `rv.chainedHooksPath` in `.githooks/run-chained` and `scripts/install-git-hooks.sh` (no fallback in committed scripts). When applying the local `.git/config` update for `origin`, also copy this clone's existing `mm.chainedHooksPath` value to `rv.chainedHooksPath` and unset `mm.chainedHooksPath` so the user's active global hooks keep firing without interruption.
- **Configs & CI**: Root `Cargo.toml`, `Cargo.lock` (regenerated so `--locked` succeeds), `.config/nextest.toml`, `deny.toml`, `clippy.toml`, `rustfmt.toml`, `.github/workflows/{ci.yml,bundle.yml,cache-warm.yml}`, `.github/actions/linux-deps/action.yml`.
- **Active Docs & Legal Notices**: `README.md`, `AGENTS.md`, `CLAUDE.md`, `PUBLIC-DOMAIN.md`, `docs/ci.md`, `docs/project-decisions.md`, `licenses/taglib/NOTICE.txt`, `messages/README.md` (if any references).

## 5. Constraints & Verification Plan

1. **Workspace hygiene**: Run `cargo` commands with `CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0` to keep `target/` lean.
2. **Git history preservation**: Use `git mv` for crate directory moves and native FFI file renames (`mm_taglib.*` → `rv_taglib.*`) so git tracks renames cleanly.
3. **Zero-residue audit**: After edits, run `git grep` checks across all active tracked files (excluding dated historical docs under `docs/` and legitimate non-brand matches such as `[mm:ss]`, `h:mm:ss`, `comm_size`, `taglib/`) to confirm zero stray `Music Manage`, `music-manage`, `musicmanage`, `音乐管理`, `音樂管理`, `إدارة الموسيقى`, `mm-*`, `mm_*`, `mm.*`, or `MM_*` references remain.
4. **Full verification gates**:
   - `git remote -v` confirms `origin` points to `git@github.com:MunMunMiao/reelvox.git`.
   - `bash scripts/guardrails.sh --selftest` passes (Rules 1–9 + mutation self-tests + `cargo fmt --check` + `actionlint`).
   - `bash scripts/guardrails.sh --full` passes (all strict Clippy profiles including Windows target if host has `mingw-w64`, `cargo machete`, `cargo deny`, `cargo nextest` workspace + plugin tests, doctests, offscreen GPU `rendering` tests, `cargo doc -D warnings`, and FFmpeg build-script tests). If any optional cross-target toolchain is missing locally, report it explicitly rather than skipping silently.

## 6. Left to the Builder

- Exact ordering of mechanical refactor stages (e.g., `git mv` crate dirs → manifests & `xtask` → Rust/C++ source & tests → i18n/skills/workflows/scripts/docs → `Cargo.lock` regeneration → zero-residue audit → verification gates).
- Exact safe scripting vs manual editing strategy for replacing `mm_*` / `mm-*` / `MM_*` with word-boundary guards so non-brand tokens (`[mm:ss]`, `comm_size`, etc.) are never altered.
- How to group commits (e.g., committing this spec doc first, then the implementation commits, or a clean sequence after tests pass).
