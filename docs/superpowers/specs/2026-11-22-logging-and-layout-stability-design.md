# Design Spec: Offline Production Logging & Diagnostics, Anti-Bounce Shell, Uncapped 3-Pane Resizing & Harmonized Top Bars

**Date:** 2026-11-22
**Branch:** `master`
**Status:** Proposed (awaiting user approval)

---

## 1. Intent & Goals

Address four real-world desktop walkthrough findings to bring Music Manage to release-grade native polish and post-release debuggability:

1. **Offline Production Logging & Diagnostics:** Ship a mature, strictly offline local logging system that captures runtime lifecycle, IPC failures (including `provider-error` details), Agent runs, audio/media/task errors, panics, and frontend exceptions without leaking secrets or growing disk usage over time.
2. **Zero Layout Overscroll Bounce:** Eliminate Safari-like elastic rubber-band dragging on the desktop window root and layout chrome so Music Manage behaves like a solid native macOS/Windows app.
3. **Uncapped Right Dock with 3-Pane Minimum Widths:** Remove the hardcoded `520px` ceiling on the Right Dock so users can freely drag it to any width the window supports while preserving minimum usable widths for all three panes (Left, Center, Right).
4. **Harmonized, Jump-Free 3-Pane Top Bars:** Lock all three vertical columns onto a single shared `48px` top-bar baseline so collapsing sidebars or widening the Right Dock never shifts headers vertically or causes multi-line wrapping jitter.

### Non-Goals & Anti-Goals
- **Strictly Offline (No Telemetry / No Network):** Zero remote log shipping, crash upload, analytics, or background network calls.
- **Zero Secret Leakage:** API keys, `Authorization` / `Bearer` / `x-api-key` / `Cookie` values, and unredacted provider keys must never appear in log files, UI technical details, or exported diagnostic ZIPs.
- **No Unbounded Log Growth:** Log files must strictly purge everything older than 3 calendar days (and enforce a hard byte ceiling within those 3 days).

---

## 2. Approaches Considered

### Logging Architecture
- **Approach A (Chosen): Dedicated Rust `mm-app::logging` module (`tracing` + daily JSONL files + 3-day purge + in-process redactor + pure-Rust ZIP diagnostics export).**
  - *Pros:* Works identically in `mm-app` tests and `src-tauri`, zero external network or plugin permissions (`adversarial_config.rs` stays strict), deterministic 3-day date-based deletion, unified sink for both Rust and frontend errors, zero third-party log-viewer bloat.
  - *Trade-off:* Writing a minimal rolling writer + ZIP bundler takes ~300 lines of focused Rust, which is simple and fully unit-testable.
- **Approach B (Rejected): `tauri-plugin-log`.**
  - *Why rejected:* Adds a new Tauri plugin + capability permission surface, only supports fixed file count / size rotation rather than strict calendar "delete all files older than 3 days" semantics, and cannot run inside `mm-app` headless tests without Tauri runtime.
- **Approach C (Rejected): SQLite `logs` table inside `music-manage.db`.**
  - *Why rejected:* Cannot capture startup/DB-open/migration failures or panics, bloats the user library database and WAL, and cannot be inspected directly as plain text/JSONL files when troubleshooting.

### 3-Pane Layout & Top-Bar Stability
- **Approach A (Chosen): Unified `48px` (`TOP_BAR_HEIGHT_PX`) top bar across all 3 zones + inline sidebar reopen controls + CSS `@container` progressive toolbar compaction + dynamic JS/CSS `clamp()` dock sizing.**
  - *Pros:* Pixel-exact continuous hairline across Left/Center/Right at `y = 48px`; zero vertical layout shift when collapsing/expanding either sidebar; zero Row-1 wrapping when dragging the Right Dock wide; pure CSS `container-type: inline-size` keeps toolbar buttons legible without JS resize observers.
- **Approach B (Rejected): Separate floating reopen toolbar above `LibraryHeader` + fixed `flex-wrap`.**
  - *Why rejected:* Already caused vertical jumping when collapsing rails and Row-1 wrapping jitter while dragging the Right Dock.

---

## 3. Detailed Design

### 3.1 Offline Structured Rolling Logging (`crates/app/src/logging.rs` & `src-tauri`)

- **Storage Location:**
  - Desktop runtime: platform log directory via `app.path().app_log_dir()` (macOS `~/Library/Logs/app.musicmanage.desktop/`, Windows `%LOCALAPPDATA%/app.musicmanage.desktop/logs`), fallback to `<data_dir>/logs` if unavailable.
  - Headless/test runtime: `<data_dir>/logs`.
- **File Naming & Format:**
  - Structured **JSONL** (one UTF-8 JSON object per line: `{ ts, level, target, source, event, op, code, durationMs, message, fields }`), making logs both grep-friendly and machine-parseable.
  - Daily files named `music-manage-YYYY-MM-DD.jsonl` (UTC calendar date). If a single day's active file exceeds **`5 MiB`**, roll to `music-manage-YYYY-MM-DD.1.jsonl`, `.2.jsonl`, etc.
- **Strict 3-Day Retention Rule ("Delete ALL logs older than 3 days"):**
  - Let `today` be the current UTC calendar date.
  - Retained date window is **only the latest 3 days**: `today`, `today - 1 day`, and `today - 2 days` (i.e., `file_date >= today - 2 days`).
  - **Deletion rule:** Every managed log file (`music-manage-YYYY-MM-DD*.jsonl`) with `file_date <= today - 3 days` (strictly older than the 3-day window — e.g., on `2026-11-22`, keep `2026-11-22`, `2026-11-21`, `2026-11-20` and **delete** `2026-11-19` and every earlier file) is deleted immediately.
  - **Safety Byte Cap (Defense-in-Depth):** Across the retained 3-day files, enforce a **`20 MiB` total ceiling**; if a runaway loop within those 3 days exceeds `20 MiB`, delete oldest rotated chunks first so disk usage can never grow unbounded.
  - **When Cleanup Runs:**
    1. Immediately on app startup before emitting startup logs.
    2. Whenever the date rolls over or a chunk rotates during runtime.
- **Redaction Invariant (Zero Secret Leakage):**
  - Every log line and diagnostic payload passes through a central redactor before touching disk:
    - Masks `Authorization: ...`, `Bearer <token>`, `x-api-key: ...`, `Cookie: ...`, and common API key token patterns (`sk-...`, `sk-ant-...`, etc.).
    - Scrubs any active provider key passed into error paths via `mm_mcp::redact_key_material`.
    - Caps single message / detail strings to `2,048` characters so huge upstream responses cannot blow up a line.
- **Log Levels:**
  - Configurable `LogLevel = "info" | "debug"` persisted in `Settings` (or `diagnostics.logLevel`, default `"info"`), applied dynamically at runtime without restart.
- **Instrumentation Coverage:**
  - **Lifecycle & Crash:** App startup (version/OS/arch/data-dir/sidecar availability), shutdown & quit-guard transitions, global `std::panic::set_hook` writing fatal panic backtrace/location to the active log file synchronously.
  - **IPC & Provider Calls:** Command failures (code, op, duration, scrubbed `debug` detail) and slow/important operations; `provider-error` / `auth-failed` / `network-error` / `rate-limited` record HTTP status & scrubbed upstream body.
  - **Agent, Tasks & Media:** Agent run start/finish/error/cancel, tool execution errors & duration, background task start/completion/failure, media streaming/transcode/CUE failures.
  - **Frontend Error Bridge:** New IPC command `app_log_frontend(entry: FrontendLogEntry)` (rate-limited & length-capped, validated level/category) called by global `window.addEventListener("error")`, `window.addEventListener("unhandledrejection")`, React `ErrorBoundary`, and unexpected frontend IPC/query errors.
- **User-Facing Troubleshooting & Export:**
  - **Agent `ErrorRow` (`src/components/dock/agent/message-stream.tsx`):** When `entry.error.debug` or `entry.error.params.status` is present, render a collapsible `"Technical details"` disclosure (closed by default to keep chat clean) showing the HTTP status + scrubbed upstream detail and a `>= 32px` **Copy** button.
  - **`Settings → About` Diagnostics Card (`src/components/settings/about/about-section.tsx`):**
    - **Log level toggle:** `Info (Standard)` / `Debug (Verbose)`.
    - **Log status summary:** Retained window (`Latest 3 days`), file count & total size (`app_logs_status`).
    - **Open logs folder** (`app_reveal_logs_dir`): Reveals the log directory in Finder / Explorer (reusing the same safe OS reveal helper as `app_reveal_data_dir`).
    - **Export diagnostic bundle (`.zip`)** (`app_export_diagnostics`): Writes `music-manage-diagnostics-YYYYMMDD-HHMMSS.zip` into the logs/exports folder (and reveals it in Finder / Explorer), containing:
      - `summary.json` (`AppInfo` versions/OS/arch, log retention status, worklist count & total track count, redacted `Settings` with no secrets/paths, redacted provider metadata `{ id, name, protocol, defaultModel, keyConfigured }` — NO keys, NO base URLs with embedded credentials, NO user audio file paths)
      - `logs/music-manage-*.jsonl` (all currently retained <= 3-day log files, already redacted).

### 3.2 Anti-Bounce Native Shell (Zero Layout Rubber-Band)

- **CSS Root & Layout Lock (`src/styles/app.css`, `src/styles/workspace-grid.css`):**
  - `html, body, #root`: `height: 100%; overflow: hidden; overscroll-behavior: none;`
  - `.workspace-grid`, `.workspace-grid__left-center`, `.workspace-grid__body`, `.workspace-grid__main`: `overflow: clip; overscroll-behavior: none;` (using `overflow: clip` so layout containers never become accidental scrollports!).
  - Real scrollable content regions (virtual track table `[data-testid="library-track-scroll"]`, `WorklistsRail` list, `RightDock` active panel container, dialog bodies): `overscroll-behavior: contain;` (preventing scroll chaining into the window root).
- **macOS Native `WKWebView` Hardening (`src-tauri/src/lib.rs`, `#[cfg(target_os = "macos")]`):**
  - On window setup via `window.with_webview(...)`, disable `WKWebView`'s `allowsBackForwardNavigationGestures` (preventing accidental 2-finger horizontal swipe navigation) and disable root `NSScrollView` vertical/horizontal elasticity (`NSScrollViewElasticityNone`) if an enclosing scroll view is attached, guaranteeing zero Safari rubber-band bounce at the OS layer as well.
- **TDD Constraint Test:** Add CSS + DOM code constraint tests asserting `html, body, #root` declare `overflow: hidden` and `overscroll-behavior: none`, and `.workspace-grid__main` never uses `overflow: auto` or omits `overscroll-behavior: none`.

### 3.3 Uncapped Right Dock with 3-Pane Minimum Widths

- **Metrics Single Source of Truth (`src/components/layout/layout-metrics.ts`):**
  - `RAIL_WIDTH_MIN = 180`, `RAIL_WIDTH_DEFAULT = 216`, `RAIL_WIDTH_MAX = 280`
  - `CENTER_WIDTH_MIN = 420` (new constant guaranteeing Center table/header/player always remain usable)
  - `DOCK_WIDTH_MIN = 320`, `DOCK_WIDTH_DEFAULT = 360`
  - `DOCK_WIDTH_PERSIST_MAX = 4096` (sanity guardrail only — replaces `DOCK_WIDTH_MAX = 520` hard UI cap)
  - Helper `computeMaxDockWidth(viewportWidth, railWidth, leftRailCollapsed)`:
    `Math.max(DOCK_WIDTH_MIN, Math.floor(viewportWidth - (leftRailCollapsed ? 0 : railWidth) - CENTER_WIDTH_MIN))`
  - Helper `computeMaxRailWidth(viewportWidth, dockWidth, dockCollapsed)` (likewise ensures dragging Left Rail also respects `CENTER_WIDTH_MIN` and `DOCK_WIDTH_MIN`!).
- **CSS Grid Enforcement (`src/styles/workspace-grid.css`):**
  - Declare `container-type: inline-size` on `.workspace-grid`.
  - Track effective rail width `--rail-effective-width` (`0px` when `[data-rail-collapsed="true"]`, else `var(--rail-width, 216px)`).
  - Clamp the Right Dock column dynamically via CSS so window shrinks never crush the Center pane below `420px`:
    `--dock-max-width: max(320px, calc(100cqi - var(--rail-effective-width, 216px) - 420px));`
    `--dock-rendered-width: clamp(320px, var(--dock-effective-width, var(--dock-width, 360px)), var(--dock-max-width));`
    `grid-template-columns: minmax(0, 1fr) var(--dock-rendered-width);`
  - Temporary `⤢` expand (`[data-dock-expanded="true"]`) uses `--dock-effective-width: max(var(--dock-width, 360px), 50cqi);` (automatically bounded by `--dock-max-width`!).
- **Interactive Dragging & Keyboard Resize (`right-dock.tsx`, `worklists-rail.tsx`, `layout-state.ts`):**
  - `RightDock` measures live `.workspace-grid` width on pointer/keyboard resize and clamps to `[DOCK_WIDTH_MIN, computeMaxDockWidth(...)]`, updating `aria-valuemax` dynamically.
  - `crates/app/src/settings.rs` & `src/lib/api/fixture/settings.ts`: raise `MAX_DOCK_WIDTH` persistence ceiling from `520` to `4096` (matching `DOCK_WIDTH_PERSIST_MAX`), keeping `MIN_DOCK_WIDTH = 320`.

### 3.4 Harmonized `48px` 3-Pane Top Bars (Zero Vertical Shift / Zero Wrapping)

- **Shared Constant (`layout-metrics.ts` & `window-drag.ts`):**
  - `TOP_BAR_HEIGHT_PX = 48` (`TOP_BAR_HEIGHT_CLASS = "h-12"` — replaces the misaligned `38px` rail strip vs `48px` dock header vs variable-height wrapping `LibraryHeader`).
- **Continuous `y = 48px` Horizontal Hairline Across All 3 Columns:**
  1. **Left Rail (`WorklistsRail`):** Fixed `h-12` (`48px`), `shrink-0`, `flex-nowrap`, `border-b border-border`, `WINDOW_DRAG_REGION_PROPS`, macOS traffic-light clearance on left (`76px`), right-aligned `Collapse sidebar` button.
  2. **Center Workspace (`LibraryHeader` + `WorkspaceGrid`):**
     - **Eliminate the separate `showReopenStrip` bar above `LibraryHeader`!** Instead, pass optional `leadingChrome` (expand-rail / overlay-rail button) and `trailingChrome` (reopen-dock button) via a lightweight shell context (`ShellChromeContext` or prop) directly into `LibraryHeader` Row 1!
     - **Row 1:** Fixed `h-12` (`48px`), `shrink-0`, **`flex-nowrap`** (NEVER wraps!), `border-b border-border`, `WINDOW_DRAG_REGION_PROPS`. When Left Rail is hidden on macOS, Row 1 applies `MAC_TRAFFIC_LIGHTS_INSET_CLASS` (`pl-[76px]`) so the expand-rail button sits cleanly to the right of the traffic lights with zero vertical jump!
     - **Progressive Toolbar Compaction via CSS Container Query:** Mark `.workspace-grid__main` with `container-type: inline-size` (`container-name: workspace-main`). When `workspace-main` narrows (`< 680px` as the user widens Right Dock), secondary Row-1 toolbar buttons (`Duplicates`, `Filter`, `Columns`) hide their text label via `.sr-only` (keeping icon + `aria-label` + `title` + `>= 32px` hit target) while `+ Add files` and truncated Worklist title stay visible — guaranteeing Row 1 **never overflows and never changes height** down to `CENTER_WIDTH_MIN = 420px`!
     - **Row 2 (Search & Filter Sub-bar):** Fixed `min-h-11` (`44px`) single-line strip directly below Row 1's hairline, keeping the track table start offset 100% static.
  3. **Right Dock (`RightDock`):** Fixed `h-12` (`48px`), `shrink-0`, `flex-nowrap`, `border-b border-border`, `WINDOW_DRAG_REGION_PROPS` — exact `48px` height matching Left Rail and Center Row 1 pixel-for-pixel!
- **TDD Project Code Constraints:**
  - Extend `tests/shell/window-drag-constraints.test.tsx` (and/or add `tests/layout/shell-stability-constraints.test.tsx`) to enforce:
    - All 3 top bars share `TOP_BAR_HEIGHT_CLASS` (`h-12` = `48px`),
    - `LibraryHeader` Row 1 never uses `flex-wrap`,
    - No separate top reopen strip pushes `LibraryHeader` down when Left Rail or Right Dock collapses,
    - `html, body, #root` lock `overflow: hidden` + `overscroll-behavior: none`,
    - Right Dock resize has no `520px` hard cap and respects `RAIL_WIDTH_MIN` / `CENTER_WIDTH_MIN` / `DOCK_WIDTH_MIN`.

---

## 4. IPC & Contract Changes Summary

- New wire types & commands (synced across `docs/superpowers/specs/2026-11-15-ipc-contract.md`, `crates/api`, `crates/app`, `src-tauri`, `bindings.ts`, `client.ts`, `tauri-api.ts`, `hooks.ts`, `fixture/`):
  - `LogLevel = "info" | "debug"` (added to `Settings` / `SettingsPatch` under optional `diagnostics` or `DiagnosticSettings { logLevel }` with backward-compatible default `"info"`).
  - `FrontendLogEntry { level: "warn" | "error" | "info", source: string, message: string, detail: string | null }` -> command `app_log_frontend(entry)`.
  - `LogsStatus { dir: string, retentionDays: number, fileCount: number, totalBytes: number, logLevel: LogLevel }` -> command `app_logs_status()`.
  - `app_reveal_logs_dir()` -> opens log directory in Finder / Explorer.
  - `DiagnosticsExport { path: string, sizeBytes: number, logFileCount: number }` -> command `app_export_diagnostics()`.
- Updated `LayoutSettings` clamp in `crates/app/src/settings.rs`: `dock_width` clamped to `320..=4096` (up from `320..=520`).
- Zero changes to `src-tauri/capabilities/default.json` (all new commands are app-defined Tauri commands, requiring no additional plugin permissions!).

---

## 5. Verification Strategy (Strict TDD)

- **Rust unit & integration tests (RED → GREEN):**
  - 3-day log retention purge test (explicitly asserting `today`, `today-1d`, `today-2d` kept; `today-3d`, `today-4d`, `today-30d` deleted; non-log files in dir untouched; `20 MiB` total byte cap eviction).
  - Redaction tests (API keys, `Bearer`, `x-api-key`, `Cookie`, truncated/escaped provider keys never written to JSONL or ZIP).
  - Diagnostic ZIP export tests (valid ZIP readable back, contains `summary.json` + retained logs, zero secrets & zero track paths).
  - `settings` tests confirming `dock_width` > `520` (e.g. `800`) persists without truncation while `< 320` clamps to `320`.
- **Frontend tests (RED → GREEN):**
  - `tests/shell/shell-stability-constraints.test.tsx`: anti-bounce CSS rules, harmonized `h-12` 3-pane top bars, zero `flex-wrap` on Row 1, zero vertical shift on rail/dock collapse, uncapped Right Dock drag respecting 3-pane min widths (`180 / 420 / 320`).
  - `tests/agent-panel/`: `ErrorRow` collapsible technical details (HTTP status + scrubbed `debug` + copy button + `axe-core`).
  - `tests/settings/`: `AboutSection` Diagnostics & Logs card (level toggle, open logs folder, export diagnostics ZIP, Light/Dark `axe-core`).
  - Full regression: `npm run i18n:compile && npm run check && npm test && npm run build`, `cargo test --workspace`, `cargo test --manifest-path src-tauri/Cargo.toml`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings`, plus macOS `.app` build & walkthrough verification.
