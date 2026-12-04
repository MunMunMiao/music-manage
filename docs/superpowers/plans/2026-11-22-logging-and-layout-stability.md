# Implementation Plan: Offline Production Logging & Diagnostics, Anti-Bounce Shell, Uncapped 3-Pane Resizing & Harmonized Top Bars

> **For agentic workers:** REQUIRED SUB-SKILL: Use `superpowers:subagent-driven-development` to implement this plan task-by-task with strict TDD (RED → GREEN → REFACTOR) and independent per-task review.

**Goal:** Deliver (1) a strictly offline, 3-day auto-purging structured JSONL logging & redacted ZIP diagnostics system spanning Rust + Tauri + Frontend + Agent UI + Settings → About, (2) zero rubber-band overscroll bounce on the desktop shell (CSS + macOS `WKWebView`), (3) uncapped Right Dock resizing constrained solely by 3-pane minimum widths (`180px` / `420px` / `320px`), and (4) harmonized `48px` jump-free 3-pane top bars with automated TDD project code constraints.

**Spec:** [docs/superpowers/specs/2026-11-22-logging-and-layout-stability-design.md](../specs/2026-11-22-logging-and-layout-stability-design.md)

**Branch:** `master` (in-place per user preference; implementer model `gemini-4-hydrogen-xhigh`).

## Global Constraints

- **Strictly offline:** Zero network requests, zero remote telemetry, zero new Tauri plugin capabilities (`src-tauri/capabilities/default.json` remains unchanged!).
- **Strict 3-day deletion ("删除 3 天前的所有日志，而不是前 3 天的日志"):** On startup and rotation, delete every `music-manage-YYYY-MM-DD*.jsonl` file with `file_date <= today - 3 days` (keeping ONLY `today`, `today - 1d`, `today - 2d`), plus a `20 MiB` total byte cap across retained files (`5 MiB` per chunk).
- **Zero secret leakage:** Every log record, Agent technical detail, and exported diagnostic ZIP must scrub API keys, `Bearer`, `x-api-key`, `Cookie`, and active provider secrets.
- **Native Sea WCAG 2.1 AA contrast & `>= 32px` hit targets:** Zero raw colors/gradients, zero `text-text-muted` on `--canvas`/`--surface-raised`/`--accent-soft`, zero dead i18n keys (`en`/`zh-CN` 100% parity).
- **Strict TDD:** Every task writes failing tests FIRST, verifies RED, implements minimal GREEN code, and runs full checks.

---

### Task 1: Rust Offline 3-Day Rolling Logger, Redactor, Diagnostics ZIP Export, IPC Types & Dock Width Clamp

**Files:**
- Modify: `docs/superpowers/specs/2026-11-15-ipc-contract.md` (§3, §4.11/app commands, §4.9 settings)
- Modify: `crates/api/src/types.rs`, `src/lib/api/types.ts` (via `npm run gen:api-types`)
- Create: `crates/app/src/logging.rs`
- Create: `crates/app/src/diagnostics.rs`
- Modify: `crates/app/Cargo.toml` (add `tracing`, `tracing-subscriber`, `chrono` — all already in `Cargo.lock`!)
- Modify: `crates/app/src/lib.rs`, `crates/app/src/app.rs`, `crates/app/src/settings.rs`, `crates/app/src/info.rs`, `crates/app/src/host.rs`
- Modify: `crates/app/src/agent_run/runner.rs`, `crates/app/src/agent_run/send.rs`, `crates/app/src/providers/http.rs`, `crates/app/src/media.rs`, `crates/app/src/tasks/worker.rs` (structured `tracing` instrumentation on errors/lifecycle)
- Test: `crates/app/tests/logging_and_diagnostics.rs`, `crates/app/tests/settings.rs`, `crates/app/tests/adversarial_settings.rs`

**Requirements:**
1. Wire types & contract:
   - `LogLevel = "info" | "debug"`
   - `DiagnosticSettings { log_level: LogLevel }` added to `Settings` (with `#[serde(default)]` so existing stored settings deserialize cleanly) & `SettingsPatch` (`diagnostics: Option<DiagnosticSettings>`)
   - `FrontendLogLevel = "info" | "warn" | "error"` & `FrontendLogEntry { level: FrontendLogLevel, source: String, message: String, detail: Option<String> }`
   - `LogsStatus { dir: String, retention_days: u32, file_count: u32, total_bytes: u64, log_level: LogLevel }`
   - `DiagnosticsExport { path: String, size_bytes: u64, log_file_count: u32 }`
   - Commands: `app_log_frontend`, `app_logs_status`, `app_reveal_logs_dir`, `app_export_diagnostics`.
2. `crates/app/src/logging.rs`:
   - Daily JSONL files `music-manage-YYYY-MM-DD.jsonl`, split chunks `.1.jsonl`, `.2.jsonl` at `5 MiB` (`MAX_CHUNK_BYTES = 5 * 1024 * 1024`).
   - Strict 3-day retention (`RETENTION_DAYS = 3`): helper `purge_expired_logs(dir, today_utc)` deletes EVERY `music-manage-YYYY-MM-DD*.jsonl` file where `file_date <= today_utc - 3 days` (keeping ONLY `today`, `today - 1`, `today - 2`), leaves unrelated files untouched, and enforces `MAX_TOTAL_BYTES = 20 * 1024 * 1024` by removing oldest chunks first.
   - Central `redact_log_text(text: &str, extra_secrets: &[&str]) -> String` scrubbing `Bearer <tok>`, `Authorization: ...`, `x-api-key: ...`, `Cookie: ...`, `sk-...` / `sk-ant-...` patterns, and any extra provider keys via `mm_mcp::redact_key_material`, capping strings to `2048` chars.
   - Dynamic `AtomicU8` log level (`Info` vs `Debug`) updated immediately when `settings_set` patches `diagnostics.log_level` or `settings_reset` resets it.
   - `install_panic_hook(...)` writing panic location & redacted payload synchronously into the active log file.
   - `tracing_subscriber` layer forwarding `tracing::event!` records to the rolling JSONL writer.
3. `crates/app/src/diagnostics.rs`:
   - Pure-Rust standard ZIP archive builder (stored or DEFLATE via `flate2` if available, valid CRC-32 + local headers + central directory + EOCD) producing `music-manage-diagnostics-YYYYMMDD-HHMMSS.zip` inside `<logs_dir>/exports/` (also auto-purging exports older than 3 days!), containing `summary.json` (versions/OS/arch, log status, worklist & track counts, redacted settings, redacted provider metadata `{ id, name, protocol, defaultModel, keyConfigured }` — ZERO secrets, ZERO base URLs with credentials, ZERO user audio paths) + `logs/music-manage-*.jsonl`.
   - `App::app_log_frontend`, `App::app_logs_status`, `App::app_reveal_logs_dir`, `App::app_export_diagnostics` (note `app_export_diagnostics` also reveals the exported ZIP/folder via `Host::reveal_path` if desktop, or returns `DiagnosticsExport` cleanly in tests!).
4. `crates/app/src/settings.rs`:
   - Raise `MAX_DOCK_WIDTH` from `520` to `4096` (keeping `MIN_DOCK_WIDTH = 320` and `DEFAULT_DOCK_WIDTH = 360`), add `Group::Diagnostics` (`settings.diagnostics`).

**Verification:** `NO_PROXY='127.0.0.1,localhost,::1,[::1]' no_proxy='127.0.0.1,localhost,::1,[::1]' cargo test -p mm-api -p mm-app && cargo clippy -p mm-api -p mm-app --all-targets -- -D warnings`.

---

### Task 2: Tauri Shell Integration (Startup Logging, Panic Hook, macOS WKWebView Anti-Bounce, IPC Commands & TS API/Fixture Layer)

**Files:**
- Modify: `src-tauri/Cargo.toml` (add `tracing`, `objc2`, `objc2-app-kit`, `objc2-web-kit` under `[target.'cfg(target_os = "macos")'.dependencies]` ONLY if needed — keep `adversarial_config.rs` exact pins & forbidden-plugins checks green!)
- Modify: `src-tauri/src/lib.rs`, `src-tauri/src/startup.rs`, `src-tauri/src/host.rs`, `src-tauri/src/commands/app.rs`, `src-tauri/src/commands/mod.rs`
- Modify: `src-tauri/tests/adversarial_config.rs`, `src-tauri/tests/contract_surface.rs`, `src-tauri/tests/bindings_equivalence.rs` (update command count / macOS `cfg` gate check if needed)
- Regenerate: `src/lib/api/bindings.ts`
- Modify: `src/lib/api/client.ts`, `src/lib/api/tauri-api.ts`, `src/lib/api/hooks.ts`, `src/lib/api/fixture/index.ts`, `src/lib/api/fixture/settings.ts`, `src/lib/api/fixture/info.ts` (or `diagnostics.ts`)
- Test: `tests/api/diagnostics-contract.test.ts`, `tests/api/settings-app.test.ts`

**Requirements:**
1. Initialize `mm_app::logging` in `src-tauri/src/lib.rs` at earliest startup (`app.path().app_log_dir()` with fallback to `<data_dir>/logs`), install the panic hook, emit structured startup/shutdown events, and wire `logs_dir` into `App` / `ShellHost`.
2. On macOS (`#[cfg(target_os = "macos")]`), harden the main `WebviewWindow` in `setup` via `window.with_webview(...)`: disable `WKWebView` `allowsBackForwardNavigationGestures` (`false`) and disable root `NSScrollView` elastic bounce (`NSScrollViewElasticityNone` on enclosing scroll view if present) so macOS trackpad gestures cannot rubber-band the app shell. Verify `platform_specific_tauri_apis_are_cfg_gated` stays green!
3. Export `app_log_frontend`, `app_logs_status`, `app_reveal_logs_dir`, `app_export_diagnostics` in `bindings_builder()` and regenerate `src/lib/api/bindings.ts`.
4. Wire TS client, Tauri wrapper, TanStack Query hooks (`useLogsStatus`, `useRevealLogsDir`, `useExportDiagnostics`, `useLogFrontend`), and Fixture backend (including raising `MAX_DOCK_WIDTH` to `4096` and `diagnostics: { logLevel: "info" }` in `fixture/settings.ts`).

**Verification:** `npm run check && npx vitest run --maxWorkers=2 tests/api/ && NO_PROXY='127.0.0.1,localhost,::1,[::1]' no_proxy='127.0.0.1,localhost,::1,[::1]' cargo test --manifest-path src-tauri/Cargo.toml && cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings`.

---

### Task 3: Anti-Bounce Shell CSS, Uncapped 3-Pane Dynamic Dock Resizing, Harmonized `48px` Top Bars & Project Code Constraints

**Files:**
- Modify: `src/styles/app.css`, `src/styles/workspace-grid.css`
- Modify: `src/components/layout/layout-metrics.ts`, `src/components/layout/window-drag.ts`, `src/app/layout-state.ts`
- Create: `src/app/stores/shell-chrome-context.tsx`
- Modify: `src/components/layout/workspace-grid.tsx`, `src/components/layout/worklists-rail.tsx`, `src/components/library/library-header.tsx`, `src/components/layout/right-dock.tsx`, `src/app/app-shell.tsx`
- Modify: `tests/shell/window-drag-constraints.test.tsx`, `tests/tokens/breakpoints.test.ts`
- Create: `tests/shell/shell-stability-constraints.test.tsx`

**Requirements:**
1. **Strict TDD FIRST:** Write failing constraints in `tests/shell/shell-stability-constraints.test.tsx` (and update `window-drag-constraints.test.tsx` / `breakpoints.test.ts`) verifying:
   - `html, body, #root` have `overflow: hidden` and `overscroll-behavior: none`; `.workspace-grid` and `.workspace-grid__main` have `overflow: clip` and `overscroll-behavior: none` (never `overflow: auto` on `.workspace-grid__main`); inner scroll containers apply `overscroll-behavior: contain`.
   - `TOP_BAR_HEIGHT_PX = 48` (`TOP_BAR_HEIGHT_CLASS = "h-12"`), `CENTER_WIDTH_MIN = 420`, `DOCK_WIDTH_PERSIST_MAX = 4096`, `computeMaxDockWidth`, `computeMaxRailWidth`.
   - All 3 columns (`WorklistsRail` top bar, `LibraryHeader` Row 1, `RightDock` `<header>`) use `TOP_BAR_HEIGHT_CLASS` (`h-12`) with `border-b border-border` and `flex-nowrap` (ZERO `flex-wrap` on `LibraryHeader` Row 1!).
   - Collapsing Left Rail or Right Dock mounts the expand/reopen icon buttons **inline inside `LibraryHeader` Row 1** (with `MAC_TRAFFIC_LIGHTS_INSET_CLASS` on macOS when Left Rail is hidden) instead of injecting a separate strip above `LibraryHeader` (fallback strip renders ONLY when no `LibraryHeader` is mounted, preserving standalone `<AppShell><div /></AppShell>` tests!).
   - Dragging or keyboard-resizing `RightDock` allows widths > `520px` (e.g. `760px` on a `1440px` viewport) and clamps dynamically to `computeMaxDockWidth(viewportWidth, railWidth, leftRailCollapsed)` so Left (`>= 180px`), Center (`>= 420px`), and Right (`>= 320px`) never break their minimums.
2. Implement CSS (`container-type: inline-size` on `.workspace-grid` and `.workspace-grid__main` with `@container workspace-main (inline-size < 680px)` compacting secondary Row-1 toolbar labels smoothly without wrapping!), dynamic resize math, inline reopen chrome, and `48px` harmonized headers.

**Verification:** `npm run check && npx vitest run --maxWorkers=2 tests/shell/ tests/layout/ tests/tokens/ tests/app-shell.test.tsx tests/library/worklist-header-and-empty.test.tsx tests/acceptance/ tests/a11y/ && cargo test --manifest-path src-tauri/Cargo.toml --test adversarial_config`.

---

### Task 4: Frontend Error Bridge, Agent `ErrorRow` Technical Details, `Settings → About` Diagnostics Card & Full-Stack Verification

**Files:**
- Create: `src/lib/frontend-logger.ts`
- Modify: `src/main.tsx`, `src/app/app-shell.tsx` (mount React `ErrorBoundary` + global `error` / `unhandledrejection` bridge calling `appLogFrontend` with rate limiting & dedup)
- Modify: `src/components/dock/agent/message-stream.tsx` (collapsible `"Technical details"` on `ErrorRow` showing HTTP status + scrubbed `error.debug` + Copy button)
- Modify: `src/components/settings/about/about-section.tsx` (add `"Logs & Diagnostics"` card: Log level `Info`/`Debug` toggle, 3-day retention & file/byte status, `"Open logs folder"` button, `"Export diagnostic bundle (.zip)"` button)
- Modify: `messages/parts/agent.{en,zh-CN}.json`, `messages/parts/settings.{en,zh-CN}.json` (100% `en`/`zh-CN` parity, zero dead keys)
- Test: `tests/shell/frontend-logger.test.tsx`, `tests/agent-panel/agent-project-redesign.test.tsx`, `tests/settings/settings-dialog.test.tsx`

**Requirements:**
1. **Strict TDD FIRST:** Write failing tests covering:
   - `frontend-logger.ts`: forwards `window.error`, `unhandledrejection`, and `ErrorBoundary` crashes to `api.appLogFrontend`, rate-limits bursts, and never throws recursively if logging fails.
   - `ErrorRow`: renders collapsible `"Technical details"` closed by default, opens to display HTTP status (when present) and scrubbed `error.debug`, copies details cleanly, and passes Light/Dark `axe-core`.
   - `AboutSection`: displays 3-day retention & log stats, switches log level `Info`/`Debug` via `settingsSet`, triggers `appRevealLogsDir`, triggers `appExportDiagnostics` with success/error toast feedback, and passes Light/Dark `axe-core` & `target-size`.
2. **Full-Stack Final Verification (RUN AFTER FINAL EDIT):**
   - `npm run i18n:compile && npm run check && npm test && npm run build`
   - `NO_PROXY='127.0.0.1,localhost,::1,[::1]' no_proxy='127.0.0.1,localhost,::1,[::1]' cargo test --workspace`
   - `NO_PROXY='127.0.0.1,localhost,::1,[::1]' no_proxy='127.0.0.1,localhost,::1,[::1]' cargo test --manifest-path src-tauri/Cargo.toml`
   - `cargo clippy --workspace --all-targets -- -D warnings && cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings`
   - `git diff --check`
