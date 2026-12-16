---
name: codebase-guide
description: "Use when implementing features, fixing bugs, refactoring, or navigating the SVN Update Assistant repository, especially before editing update-all-SVN.bat, the Rust/Iced GUI in src/, scanner/runner/config/updater modules, persisted config/log behavior, or the installer/release workflow. Consult verified module boundaries, existing implementation patterns, and configured checks before substantial changes."
---

# Codebase Guide

> Last verified against commit `5053f55` on 2026-12-15.

## Project Overview

SVN Update Assistant is a single-purpose Windows utility with two front ends over one
contract: `update-all-SVN.bat` (the original lightweight workflow) and a native
Rust/Iced desktop app (`svn-update-assistant.exe`) update first-level SVN working
copies sequentially through the user's existing TortoiseSVN installation
(`README.md:5,11-27`). Start with `README.md` for user-facing behavior; this guide adds
only what future agents need when editing.

Not present in this repository: database, API/backend server, or authentication. Do
not invent them. Tests, a Cargo build, UI code, the Inno Setup installer, and a
tag-driven release workflow do exist (see below).

## Technology Stack

- Shipped code: Windows batch script `update-all-SVN.bat` (35 lines) plus the Rust
  GUI in `src/` (crate in `Cargo.toml:1-11`).
- GUI stack: Rust edition 2021, `rust-version = "1.88"` (`Cargo.toml:4-5`); Iced 0.14
  with `tokio`+`sipper`, serde/serde_json, `dirs`, chrono, reqwest (rustls), tokio
  (`process` included), and `rfd` folder dialogs (`Cargo.toml:16-23`); updater deps
  `self-replace`, `sha2`, and `semver` (`Cargo.toml:24-29`); Windows-only
  `tauri-winrt-notification` toasts, `tray-icon` 0.24 (tray icon + menu, default
  features off), and `winreg` 0.56 (per-user Run key) (`Cargo.toml:31-36`);
  `winresource` build-dependency (`Cargo.toml:38-40`) used by `build.rs` to embed the
  icon/version resources; `tempfile` dev-dependency (`Cargo.toml:42-43`).
  `Cargo.lock` is committed; `/target/` is gitignored (`.gitignore:1`). Tray/window
  icon: `assets/icon.ico` (32x32, decoded by `src/icon.rs`); `assets/app.ico` is the
  multi-size source used by `build.rs` and the installer.
- External dependency: TortoiseSVN `TortoiseProc.exe` already installed by the user;
  default path duplicated at `update-all-SVN.bat:9` and `src/config.rs:16`
  (`DEFAULT_TORTOISEPROC_PATH`). No vendored copy; the Inno Setup installer lives in
  `installer/`.
- Documentation: Markdown in `README.md`, `CHANGELOG.md`, `docs/`, `AGENTS.md`.
- No `package.json` or Makefile exists. The only CI is `.github/workflows/release.yml`
  (tag-driven release); there is no pull-request/push test workflow. There is no web
  frontend; the GUI is native Iced, not Tauri/Electron (`docs/plans/iced-gui.md:10`).

## Project Structure

```text
update-all-SVN.bat          batch script: original workflow (same update contract)
Cargo.toml / Cargo.lock     Rust crate manifest + lockfile
build.rs                    Windows icon/version resources via winresource
assets/app.ico              multi-size source icon (exe/installer)
assets/icon.ico             embedded 32x32 tray/window icon (decoded by src/icon.rs)
src/main.rs                 Iced shell: App state, boot/update/view (single window)
src/autostart.rs            HKCU Run entry: Start with Windows + moved-exe self-heal
src/tray.rs                 tray icon, Show/Quit menu, event -> TrayAction bridge
src/icon.rs                 ICO container decode to RGBA (tray/window icons)
src/updater.rs              GitHub Releases check, SHA-256 verify, self-replace
src/config.rs               persisted config.json model (serde)
src/scanner.rs              first-level + standalone-folder discovery
src/runner.rs               sequential TortoiseProc runner, cancel, inferred status
src/worker.rs               bridges runner events into Iced Tasks (Task::sip/sipper)
src/log.rs                  panel ring buffer + append-only daily log files, pruning
src/notify.rs               Windows toast predicates + sending
src/webhook.rs              generic webhook POST payloads, timeout + one retry
tests/subsystem.rs          PE-subsystem regression test (GUI, not console, binary)
installer/                  Inno Setup script + build-installer.ps1
.github/workflows/release.yml  tag-driven test/build/installer/release pipeline
README.md                   user guide: install/update, usage, data, development
CHANGELOG.md                notable changes
AGENTS.md                   mandatory project coding/workflow policy (wins locally)
docs/SVN-Update-Assistant.md  product notes (identity + roadmap, batch sections)
docs/plans/iced-gui.md      approved/implemented Iced plan and task notes
docs/plans/system-tray-and-auto-update-svn.md  approved tray/startup plan
docs/plans/installer-and-auto-update.md  approved installer/app self-update plan
.opencode/skills/           workflow skills (how to work), not app modules
```

`docs/ui/` holds the generic UI kit files (APP-MAP, APP-MAP template,
RULES, QA, contrast checker); `docs/ui/DESIGN-SPEC.md` is per-project and
does not exist yet (created by the `design-spec` skill after approval).

## Architecture

Placement contract (batch only): the script finds its targets relative to its own
location, not the caller's cwd - `cd /d "%~dp0"` (`update-all-SVN.bat:11`). It must live
in the parent folder of the working copies. Moving the file changes what gets updated.
The GUI has no such contract: parent folders and individually added single folders are
persisted in config and scanned wherever they live (`src/config.rs:102-119`,
`README.md:104-107`).

Verified batch execution path (`update-all-SVN.bat:1-35`):

```text
double-click / Startup shortcut
  -> setlocal; set TORTOISEPROC (:7-9)
  -> cd /d "%~dp0" (:11)
  -> if TortoiseProc.exe missing: echo path, pause, exit /b 1 (:14-19)
  -> for /d %%D in (*)  [first-level folders only] (:25)
  -> if exist "%%D\.svn": start /wait TortoiseProc /command:update
     /path:"%%D" /closeonend:1 (:26-29)
  -> echo completion text; pause (:33-35)
```

GUI execution path: `main()` pre-loads `AppConfig`, parses `--minimized`, builds the
window icon from the embedded ICO, and fixes the initial window settings (hidden for
an autostart or start-minimized launch; `exit_on_close_request = false`) before Iced
starts (`src/main.rs:103-145`). `App::boot` receives that config plus
`LaunchOptions`, rescans, prepares the log store, creates the tray (`src/tray.rs`),
refreshes the autostart entry (`src/autostart.rs`), arms the one-shot 60 s startup
auto-update, and schedules the app update check (`src/updater.rs`). `App::update`
handles every `Message` (toolbar, rows, settings, log panel, close/tray events, app
updates) and starts runs via `worker::straw`, which streams `runner::run_all` events
back as messages (`src/worker.rs:23-40`). `runner` never runs in the UI thread model
directly: `main.rs` never spawns processes itself (`src/runner.rs:7-8`). Toast and
webhook side effects are fired from `update` as tasks so they never block the UI or
abort a run. App self-update is separate: when `auto_check_updates` is on,
`AppUpdateCheckDue` runs `updater::check_latest`; a newer version is logged/toasted,
and only a user click starts `download_verified` (SHA-256) and `apply_update`
(self-replace + relaunch). Installation is refused while a run is active, quitting,
busy, or when no update is available. `App::subscription` combines
`window::close_requests()` with a tray event stream
(`Subscription::run(tray_action_stream)`); X either hides via `set_mode(Hidden)` or
exits, and tray Quit reuses the Stop cancel flag plus `pending_quit` to close only
after `RunFinished`.

## Important Modules

- `update-all-SVN.bat:9` - `TORTOISEPROC`, the batch configuration point for the
  TortoiseSVN path (`README.md:62,154-162`). The GUI default is a second copy:
  `src/config.rs:16` `DEFAULT_TORTOISEPROC_PATH`; users can override it in Settings.
  Keep the two defaults in sync.
- `update-all-SVN.bat:25-31` - batch discovery + update loop.
- `src/main.rs` - the only Iced-aware module besides `src/worker.rs`: `App` state,
  `Message`, `boot`/`update`/`view`, `LaunchOptions`/`CloseBehavior`/`Page`,
  search/status filter, close/tray/auto-update and app-update state, settings fields
  (`src/main.rs:49-101,259-357`). `view` composes a persistent header (status +
  Stop while running), Projects/Settings tabs (`nav_view`/`page_tab`), the
  active page, and the credit footer on both pages; the log panel exists only
  on the Projects page, below the project table.
  The `#![windows_subsystem = "windows"]` attribute must stay at the very top
  (`src/main.rs:1-5`).
- `src/autostart.rs` - `desired_command` (quoted exe + `--minimized`),
  `needs_update` (case-insensitive comparison), `sync_enabled`/`heal_if_enabled`
  against HKCU `Software\Microsoft\Windows\CurrentVersion\Run`, value
  `SVN Update Assistant`. Registry failures return strings for the log; no admin
  rights. `RUN_KEY_PATH`/`RUN_VALUE_NAME` are the persisted identity.
- `src/tray.rs` - uses the embedded `assets/icon.ico` bytes from `src/icon.rs`,
  builds the tray with a Show/Quit menu, maps left-click/double-click to `Show`, and
  forwards tray-icon's blocking global receivers into a tokio channel for Iced. No
  Iced dependency; `Tray` must stay alive for the app lifetime or the icon disappears.
- `src/icon.rs` - decodes the ICO container (BMP/DIB frames only; PNG frames are
  rejected) into top-down RGBA for the tray and the window icon; no image crate.
  `assets/icon.ico` is a derived 32x32 frame from `assets/app.ico`.
- `src/scanner.rs:30,79,110` - `scan_parent` (first-level `.svn` children),
  `scan_standalone` (the folder itself, or a visible error), `scan_all`.
- `src/runner.rs:148,319-349` - `run_all` (validate-first, sequential, cancel) and
  the `/path:"<folder>"` raw-argument quoting. A clean exit is inferred success
  (`src/runner.rs:412-425`).
- `src/config.rs:102-138` - `AppConfig` (`config.json`): parent/standalone folders,
  per-project enabled/label, TortoiseProc path, notification mode, webhook, log
  retention, the four startup/tray bools (`auto_start`, `start_minimized`,
  `minimize_to_tray_on_close`, `auto_update_on_startup`; all serde-default false), and
  `auto_check_updates` (serde-default true, so legacy files still check once).
  Missing file -> defaults; malformed file -> error, never silently wiped.
- `src/log.rs:25-159` - `LogStore`: bounded (2000-line) panel buffer plus daily
  `svn-update-assistant-YYYY-MM-DD.log` files pruned by retention days.
- `src/notify.rs:14-102` - toast predicates (`should_notify_project`/
  `should_notify_summary`) and `send_toast`; failures are logged, never abort a run.
- `src/webhook.rs:122-152` - `send`: POST with configured timeout (default 5 s in
  `src/config.rs:83-89`), exactly one retry; disabled/empty/unsubscribed is a no-op.
- `src/updater.rs:21-312` - `check_latest` (GitHub `releases/latest`, semver compare),
  `download_verified` (portable exe + `SHA256SUMS.txt`, 100 MiB cap, SHA-256 check),
  `apply_update` (`self-replace` then relaunch; `--minimized` only for autostart
  launches), and `relaunch_args`. Failures are strings logged by `main.rs`; nothing is
  installed without the Settings click.
- `build.rs` - `winresource` embeds `assets/app.ico` plus product/file version
  strings into the Windows exe; a missing resource compiler only warns.
- `installer/build-installer.ps1` reads the crate version, builds the release exe
  unless `-SkipCargoBuild`, and compiles `installer/svn-update-assistant.iss` into
  `dist\SVN-Update-Assistant-Setup-<version>.exe`. The `.iss` installs per user (no
  UAC), adds shortcuts, and removes only the app's HKCU Run value on uninstall.
- `.github/workflows/release.yml` runs on `v*` tags only: verifies the tag matches
  `Cargo.toml`, runs `cargo test --locked`, builds the release exe, installs Inno
  Setup 6, builds the installer, writes `dist\SHA256SUMS.txt`, and publishes/updates
  the GitHub Release. There is no PR/push workflow.
- Every `src/*.rs` file, `build.rs`, and `tests/subsystem.rs` opens with an English
  `/** */` file header (Purpose/Responsibility/Flow) per AGENTS.md sections 2-3; in
  `src/main.rs` the header follows the windows-subsystem attribute.

## Application Data Flow

No database or server. Batch flow is: filesystem scan (`for /d (*)` + `.svn`
existence test) -> side effect per folder (TortoiseSVN update dialog, waited on via
`start /wait`) -> console echo. `/closeonend:1` auto-closes the dialog only on a clean
update; errors or conflicts leave it open for review (`docs/SVN-Update-Assistant.md:129`).

GUI flow: persisted `AppConfig` -> `scanner::scan_all` merges discovered folders with
saved enabled/label state -> `runner` spawns one TortoiseProc at a time and streams
`WorkerEvent`s (`ProjectStarted`/`LogLine`/`ProjectFinished`/
`RunFinished`, `src/runner.rs:108-130`) -> UI updates row status/duration and the log
panel (`src/log.rs`), and fires toast/webhook side effects per finished project/run.
Resident flow: `main()` decides initial visibility -> boot creates the tray and heals
the Run entry -> `window::close_requests` hides or exits -> tray events reopen/quit ->
on an autostart launch only, a 60 s task sends `AutoUpdateDue`, which reuses
`start_run` for the enabled projects (`trigger = "startup"`). There is no scheduler
or persisted timer; quitting before the delay drops the task.
App update flow (separate from SVN updates): `auto_check_updates` -> 10 s after any
launch, `updater::check_latest` queries GitHub `releases/latest` -> a newer version is
logged/toasted and shown in Settings -> the user clicks **Install update** ->
`download_verified` fetches the portable exe plus `SHA256SUMS.txt`, enforces the size
cap, and verifies SHA-256 -> `apply_update` self-replaces the running exe and
relaunches it (the old process exits). Installation is blocked while an SVN run is
active, quitting, busy, or when no update is available. There is no rollback.
Persisted files are the only stored data: a single `config.json`
(`src/config.rs:171-176`, under `dirs::config_dir()/svn-update-assistant/`) and daily
append-only logs (`src/log.rs:52-55`, under `dirs::data_dir()/svn-update-assistant/logs/`).
Do not assume both live under the same base directory - they use different `dirs`
calls. Config saves are atomic (temp file + rename, `src/config.rs:198-214`).
The Windows Run entry is separate OS state (HKCU), not a file; disabling the setting
deletes only the app's value.

## Coding Conventions

Policy lives in `AGENTS.md` sections 1-5 - link it, do not restate or override it.
Verified batch patterns to preserve when editing `update-all-SVN.bat`:

- `setlocal` before variables (`:7`); quoted expansions `"%TORTOISEPROC%"`, `"%%D"` (`:14,29`).
- Validate the external executable before doing any work (`:13-19`).
- Sequential updates via `start /wait` (`:29`) - never parallelize without a deliberate,
  approved behavior change.
- Anchor with `cd /d "%~dp0"` before the folder loop (`:11`).

Verified Rust patterns to preserve when editing `src/`:

- English `/** */` file header (Purpose/Responsibility/Flow) at the top of every
  `src/*.rs` file and `tests/subsystem.rs`, plus doc comments on nontrivial public
  functions (AGENTS.md sections 2-3). In `src/main.rs` the header comes after
  `#![windows_subsystem = "windows"]`, which must remain the first line.
- Keep behavior logic out of the UI: `config`/`autostart`/`tray`/`icon`/`updater`/
  `scanner`/`runner`/`log`/`notify`/`webhook` have no Iced dependency; only `main.rs`
  (shell) and `worker.rs` (Iced `Task::sip` bridge) know about the framework. New logic
  belongs in the framework-independent module, with `main.rs` only wiring
  messages/view.
- Mirror the batch contract in Rust: validate `TortoiseProc.exe` before spawning
  anything, first-level-only `.svn` discovery, strict sequential updates, and
  `/path:"<folder>"` passed via `raw_arg` on Windows so paths with spaces survive
  (`src/runner.rs:311-345`). Never use plain `arg("/path:<folder>")` on Windows.
- Cancellation is cooperative: the UI sets a shared `AtomicBool`; the runner kills
  the current child and marks not-yet-started projects `Skipped`
  (`src/worker.rs:8-10`, `src/runner.rs:208-230,384-411`). Do not add task-abort plumbing.
- Tray/quit semantics are deliberate: X hides only when the tray exists AND
  `minimize_to_tray_on_close` is on (`close_behavior`); otherwise it exits. Tray Quit
  and window exit share `request_quit`, which sets the Stop cancel flag and
  `pending_quit` while a run is active, then closes after `RunFinished`. Do not close
  the window first or drop the worker.
- Page navigation is layout-only: `Page::Projects` shows folders/table/log;
  `Page::Settings` is a standalone full-height page without the log panel. The
  header (status + Stop while running) and the credit footer stay on both
  pages. Switching pages must never discard App-owned text-field state; do not
  reintroduce the old inline settings section between table and log or the
  former 280 px settings cap.
- Startup auto-update is one-shot and opt-in: only `launch.autostart_launch`
  (`--minimized` from the Run entry) plus `config.auto_update_on_startup`, not already
  running, and not pending quit. `AUTO_UPDATE_DELAY` is 60 s; manual launches must
  never auto-update. The `auto_update_handled` flag prevents a second evaluation.
- The four startup/tray config bools are persisted contracts with
  `#[serde(default)]`; keep them default-false so old `config.json` files load
  unchanged. `auto_check_updates` is a separate serde-default-true contract. Setting
  changes save immediately; autostart uses the registry write as a precondition and
  reverts (`auto_start` unchanged) on failure.
- App self-update is user-confirmed and fail-safe: checking may run automatically, but
  `apply_update` is reachable only through `InstallAppUpdate`; it is blocked while
  `is_running`, `pending_quit`, `app_update_busy`, or no update exists. Keep SHA-256
  verification before `self-replace`, and keep the release asset names
  (`svn-update-assistant.exe`, `SHA256SUMS.txt`) stable. Relaunch passes
  `--minimized` only for a real autostart launch.
- Serde field names are a persisted contract: `NotificationMode` uses stable
  `snake_case` (`src/config.rs:18-34`), the webhook payload uses camelCase
  (`projectName`, `startedAt`, ...; `src/webhook.rs:24-39`). Renaming a serialized
  field breaks existing `config.json` files / webhook receivers.
- Inferred success is deliberate: TortoiseProc's GUI exposes no structured result,
  so a clean exit records `Succeeded` (`src/runner.rs:414-418`, `README.md:119`).
  Accurate per-revision/conflict status needs the deferred `svn.exe` CLI mode.

## Error Handling

Batch: only one failure is handled: missing `TortoiseProc.exe` prints its path, pauses,
and exits with code 1 (`update-all-SVN.bat:14-19`). Per-folder update failures are not
inspected (no `errorlevel` check); the loop continues and the final message prints
regardless (`:25-35`). Do not treat the batch exit code as a per-project result.

GUI: a missing executable is caught by `App::start_run` before any run starts
(it logs the path and stays idle, no spawn; `src/main.rs:643-655`); calling
`runner::run_all` directly likewise fails every queued project without spawning
(`src/runner.rs:160-196`); spawn/wait failures become `Failed` for that project
(`src/runner.rs:351-359,428-433`); a non-zero exit becomes `Failed` with the exit code
(`src/runner.rs:419-424`). Scanner problems (missing/not-a-folder parent, standalone
folder without `.svn`) are visible error outcomes, not silent skips
(`src/scanner.rs:30-106`, `App::rescan_projects`). A malformed `config.json` is logged
and the app continues with defaults without wiping the file (`App::boot`,
`src/config.rs:178-191`). Toast and webhook failures, and log-write failures, are
logged/status-surfaced only - they must never abort or fail a run
(`src/notify.rs:6-8`, `src/webhook.rs:6-7`). App-update failures (check, download,
checksum, self-replace, relaunch) are logged and shown in the Settings status only;
they never start or abort an SVN run, and a failed download leaves the current exe
untouched (`src/updater.rs:259-311`). A failed tray creation is logged and
`tray = None`, so X always exits and a hidden start is forced visible
(`Message::WindowIdDiscovered`); a failed autostart write keeps the previous
`auto_start` value and checkbox, logs the error, and never silently claims success.

## Development Workflow

Commands below were read from `README.md:235-276` and `Cargo.toml`; they were not
run as part of this skill audit. The full release-exe smoke (tray Show/Quit clicks,
real logon autostart, close-to-tray, quit-before-60 s cancel, moved-exe heal, and a
real app self-update install/relaunch) must be reported as Not Verified unless
actually performed; launching the app or running updates against real working copies
needs explicit approval.

- Run the batch script: place `update-all-SVN.bat` in the parent folder and
  double-click it (`README.md:121-134`).
- Build/run the GUI (stable Rust, MSVC target, VS C++ build tools + Windows SDK;
  `README.md:65-69`): `cargo run`, and `cargo build --release` produces
  `target\release\svn-update-assistant.exe` (`README.md:237-251`, `Cargo.toml:9-11`).
- Test: `cargo test --locked` runs the suite (config round-trips, scanning, sequential
  runner/cancel against a compiled stub executable, log retention, webhook delivery
  to a local receiver, notifications, tray icon decode/menu/click mapping, autostart
  command comparison, app-update parsing/checksum verification, and App state
  transitions for close/tray/auto-update - no real working copy is updated;
  `README.md:253-266`). Manual toast smoke check:
  `cargo test send_real_toast_smoke -- --ignored --nocapture` (`src/notify.rs`).
  Manual registry smoke (writes/removes a test-only HKCU Run value; no autostart
  value is touched): `cargo test registry_sync_smoke -- --ignored --nocapture`.
  `tests/subsystem.rs:45-55` additionally guards the PE windows-GUI subsystem.
- Running the batch file or clicking Update in the GUI performs real SVN updates -
  get explicit approval before executing either against real working copies. Do not
  create the real tray icon in automated tests; `Tray::test_stub` fakes availability.
- Build the installer (requires Inno Setup 6):
  `powershell -ExecutionPolicy Bypass -File .\installer\build-installer.ps1`
  (`README.md:268-274`). It reads the version from `Cargo.toml`, builds the release
  exe unless `-SkipCargoBuild` is passed, and writes
  `dist\SVN-Update-Assistant-Setup-<version>.exe`.
- Release: push a `v<version>` tag matching `Cargo.toml`; the release workflow runs
  `cargo test --locked`, builds the exe/installer, writes `dist\SHA256SUMS.txt`, and
  publishes the GitHub Release (`README.md:276`). A tag push publishes publicly - get
  explicit approval and never invent a version bump.
- No lint gate is configured (`cargo fmt`/rustfmt is available but not enforced).
  `.github/workflows/release.yml` runs `cargo test --locked` and release builds only
  on `v*` tags, not on PRs or pushes. Do not invent gates; state what was actually
  run (`cargo test`, `cargo build --release`) in the report.

## Feature Implementation Guide

- Modify batch behavior: edit `update-all-SVN.bat`; model new logic on the existing
  validate-then-loop structure (`:7-31`); preserve quoting and `start /wait`. The file
  now carries the AGENTS.md section 2 English `REM` header (`:2-5`) - keep it accurate
  when you touch the file. Batch behavior changes usually need a mirrored change in
  `src/scanner.rs`/`src/runner.rs` (see parity note in Data Flow).
- Change the default TortoiseSVN location: edit `update-all-SVN.bat:9` and
  `src/config.rs:16` together, then keep `README.md:62,154-162` in sync. A user's GUI
  Settings override is persisted in `config.json` and does not touch either default.
- GUI behavior: edit the framework-independent module first (`config` for persisted
  settings, `autostart` for the Run key, `tray` for icon/menu/events, `icon` for ICO
  decoding, `updater` for releases/self-update, `scanner` for discovery, `runner` for
  execution/cancel, `log` for panel/files, `notify`/`webhook` for side effects), then
  wire `Message`/`update`/`view` in `src/main.rs`; use `src/worker.rs` only when event
  streaming changes. Add unit tests in the owning module (`#[cfg(test)]` blocks)
  following the existing stub/tempdir/loopback-receiver patterns
  (`README.md:253-266`).
- App self-update and packaging: keep the release contract (`v<version>` tag,
  `svn-update-assistant.exe`, `SHA256SUMS.txt`, Setup exe) and the
  `auto_check_updates` field; put protocol logic in `src/updater.rs`, wire only
  messages/status in `main.rs`, and keep the install guard. Bump `Cargo.toml` once:
  `build.rs`, the installer, the updater's `CARGO_PKG_VERSION`, and the release
  workflow all derive from it. The Inno `AppId` is a fixed identity - never change it.
- Startup/tray behavior: keep `LaunchOptions`/`CloseBehavior` pure where possible,
  `settings_view` toggles persisted immediately, and autostart writes gated on
  success. The tray subscription must stay stable (`Subscription::run` with a
  function pointer) and forward tray-icon's global blocking channels; `Tray` is
  state-owned so it lives for the app lifetime. Close/quit and the one-shot
  auto-update gate are described in Coding Conventions; change them together with the
  tests in `src/main.rs` (`close_behavior_*`, `auto_update_*`, `close_*`).
- Page layout: `view()` composes header + tabs (`nav_view`/`page_tab`, active
  tab via `button::primary`), then the active `Page`; `log_view` belongs only
  to Projects, below the table. Moving a control between pages keeps its
  handler (AGENTS.md section 10); page-switch behavior is covered by
  `page_selection_*` tests in `src/main.rs`.
- Not implemented (roadmap, `docs/SVN-Update-Assistant.md:243-253`): built-in scheduled
  updates, recursive working-copy discovery, and `svn.exe` CLI mode (needed for
  accurate conflict/revision status); the GUI, installer, and app self-update are
  implemented. These remaining items are large features - use `feature-planning` and
  get approval first (AGENTS.md section 6).
- GUI visual work: the UI is Iced code in `src/main.rs` (`Theme::Dark`, Segoe UI,
  fixed 1150x760 window; `src/main.rs:119-143`) - there are no CSS/design tokens
  in the code. Follow AGENTS.md section 10 and `ui-workflow`: read
  `docs/ui/APP-MAP.md` (and `docs/ui/DESIGN-SPEC.md` once it exists) before
  changing the UI, and update APP-MAP in the same change.

## Debugging Guide

- "TortoiseProc.exe not found": batch - check `update-all-SVN.bat:9`; GUI - check the
  Settings path / `tortoise_proc_path` in `config.json` (`src/config.rs:113-114`)
  against the actual install (`README.md:62`). At GUI boot a missing path is only a log
  warning; at run start `App::start_run` logs the path and stays idle without
  spawning (`src/main.rs:643-655`), while `runner::run_all` itself fails every
  queued project (`src/runner.rs:160-196`).
- Wrong folders updated (batch): the script works from its own folder (`%~dp0`, `:11`)
  - check where the `.bat` file actually sits, not where it was launched from.
  In the GUI, check the persisted parent/standalone folders instead; Rescan rebuilds
  rows from `scan_all` (`App::rescan_projects`).
- A folder was skipped / shows an error: under a parent it must be a direct child
  containing `.svn` (file or folder); an individually added folder must itself
  contain `.svn` or it becomes a visible error row, not a project
  (`src/scanner.rs:30-106`). Discovery is deliberately not recursive
  (`README.md:16,105-107`).
- Dialog stayed open: the update had errors or conflicts - `/closeonend:1` only
  auto-closes clean updates (`update-all-SVN.bat:29`).
- "None of the targets are working copies" for a path with spaces: the `/path:` value
  must stay quoted as `/path:"<folder>"` via `raw_arg`; plain argv quoting truncates
  at the first space (`src/runner.rs:311-345`). The runner tests assert this against
  a stub executable that mimics TortoiseProc's own parsing (`src/runner.rs:507-524`).
- A project shows `Succeeded` but a conflict occurred: GUI success is inferred from
  a clean process exit; conflicts keep the TortoiseProc dialog (and process) open
  rather than producing a failed exit (`src/runner.rs:7-10,414-418`). Do not "fix"
  this without the deferred `svn.exe` mode.
- Stop does not end the run instantly: Stop only sets the cancel flag; the runner
  kills the current child, marks the rest `Skipped`, and the run ends via the
  `RunFinished` event (`Message::Stop` in `App::update`, `src/runner.rs:208-230,384-411`).
- X does not hide the window: close-to-tray requires BOTH a successfully created tray
  and **Minimize to tray on close**. Check the log for "System tray unavailable" and
  the Settings "System tray" line; with no tray, X must exit and a hidden start is
  forced visible (`Message::WindowIdDiscovered`).
- App will not exit after Quit while updating: expected cancel-then-exit; the window
  closes after `RunFinished` and only when the runner has stopped the current child.
  If a TortoiseProc conflict/auth dialog is open, the runner waits for the user
  until Stop/Quit sets the cancel flag, which kills the child
  (`src/runner.rs:393-410`).
- Start with Windows does nothing: inspect HKCU
  `Software\Microsoft\Windows\CurrentVersion\Run`, value `SVN Update Assistant`.
  It stores the exe that was running when enabled (a `cargo run` debug path is a common
  mistake). Moving the exe leaves a stale value; launch the new exe once with
  `auto_start` still on so boot auto-heals it. Enabling/disabling failures are logged
  and keep the old setting (`src/autostart.rs`).
- Startup auto-update did not run: it only triggers on a `--minimized` autostart
  launch, with **Auto-update on startup** enabled, exactly once, after 60 s, and not
  while a run is active or a quit is pending. Manual launches never trigger it. Check
  the log for "scheduled" / "due" / "skipped" and for a missing TortoiseProc path.
- App update check failed / no update offered: the check runs 10 s after launch only
  when **Automatically check for app updates** is on (default), and **Check now** uses
  the same path. Look for `App update check failed: ...` or the HTTP status in the
  log; `releases/latest` must expose `svn-update-assistant.exe` and
  `SHA256SUMS.txt`. A download is refused on checksum mismatch or above the 100 MiB
  cap. **Install update** is disabled while an SVN run is active, quitting, busy, or
  when no newer version was found. Self-replace needs a writable exe location; there
  is no rollback.
- Installer build fails: Inno Setup 6 (`iscc`) must be installed or the build must run
  in CI. The script expects `target\release\svn-update-assistant.exe` unless it builds
  it, and derives the version from `Cargo.toml`; a release tag must match that version.
- Tray icon missing: creation failure is logged; the app then never hides. The icon
  is the embedded `assets/icon.ico`, decoded by `src/icon.rs` and used by
  `src/tray.rs`; a malformed asset is a build-time include but a decode error only
  disables the tray, not the app.
- Settings did not persist / config error at boot: check `config.json` under
  `dirs::config_dir()/svn-update-assistant/` (`src/config.rs:171-176`); a malformed
  file logs an error and the app continues with defaults rather than overwriting it
  (`App::boot`). Daily logs live under the separate `dirs::data_dir()` base
  (`src/log.rs:52-55`); Clear only clears the panel, not the files
  (`src/log.rs:119-121`).
- Exe opens a terminal window: `#![windows_subsystem = "windows"]` was moved/removed
  from the top of `src/main.rs:1-5`; `tests/subsystem.rs` guards this.
- Batch script appears hung: `start /wait` serializes updates and final `pause`
  (`update-all-SVN.bat:35`) waits for a keypress. Both are by design; `pause` also
  blocks unattended/Startup runs.

## Common Pitfalls

- `docs/ui/` is the generic UI kit (AGENTS.md section 10): `APP-MAP.md` is the
  maintained UI map and must be read before UI changes and updated in the same
  change; `DESIGN-SPEC.md` does not exist yet and is created only by the
  `design-spec` skill after approval. The implementation is still the Iced UI
  in `src/main.rs` — this repo has no CSS/token file, so the kit's
  `contrast-check.mjs` has no token source to run against (APP-MAP section 7).
- Product identity is `svn-update-assistant.exe` (`README.md:13`,
  `Cargo.toml:9-11`); there is no npm `package.json` or `SVNUpdateAssistant.exe`.
- The batch/Rust parity contract is load-bearing: `.svn` test is
  `if exist "%%D\.svn"` (file or folder, `update-all-SVN.bat:26`,
  `src/scanner.rs:57`); first-level-only scan is `for /d %%D in (*)` (`:25`) /
  `scan_parent` (`src/scanner.rs:30`). The one deliberate GUI extension is
  individually added folders validated by `scan_standalone` (`src/scanner.rs:79-106`).
  Changing discovery in one front end without the other breaks parity.
- Batch exit code signals only "TortoiseProc.exe missing"; the completion message is
  unconditional (`update-all-SVN.bat:33-34`). In the GUI, `Succeeded` likewise only
  means a clean TortoiseProc exit (inferred), not a verified conflict-free update.
- Two TortoiseProc defaults must stay in sync: `update-all-SVN.bat:9` and
  `src/config.rs:16`. A user-changed GUI Settings path overrides the Rust default
  via `config.json` only.
- License: the `LICENSE` file (GPL-3.0-only) matches `Cargo.toml:7` (`license = "GPL-3.0-only"`);
  `README.md:288-290` links to it.
- `src/main.rs` must keep `#![windows_subsystem = "windows"]` as its first line
  (`src/main.rs:1-5`); diagnostics go to the in-app log/daily file, not stdout/stderr.
  `tests/subsystem.rs:45-55` fails if the built exe becomes a console binary.
- Config and logs use different `dirs` bases (`dirs::config_dir()` in
  `src/config.rs:171-176` vs `dirs::data_dir()` in `src/log.rs:53`);
  `README.md:178-185` describes both under `%APPDATA%`. Trust the code paths when
  debugging locations.
- Startup/tray state is intentionally narrow: one tray icon, no single-instance guard
  (a second launch duplicates the icon and both processes can touch `config.json`),
  no dynamic tooltip/status, and no daily/interval scheduler. Do not add these
  silently; single-instance and scheduled SVN updates remain out of scope in
  `docs/plans/installer-and-auto-update.md`, and dynamic tray tooltip/status in
  `docs/plans/system-tray-and-auto-update-svn.md` (both Out of scope).
- Autostart stores an absolute exe path, so it is environment-specific: `cargo run`
  registers the debug binary, and a moved portable exe cannot heal until manually
  launched once from the new location. The app can only rewrite the HKCU value at
  boot; it cannot fix a stale entry before it is started.
- The tray icon and close handling are independent settings: creating the tray does
  not change X behavior unless **Minimize to tray on close** is on. Conversely,
  turning the setting on with no tray must still exit from X. Test both branches
  (`close_behavior_requires_both_tray_and_setting`).
- The startup auto-update is not a recurring schedule: it fires once per autostart
  process, 60 s after boot, and is cancelled by quitting. Do not persist a "last run"
  timestamp or promote it to a general scheduler without an approved plan. Do not
  confuse it with `auto_check_updates`, which only checks GitHub Releases.
- App self-update is not an SVN update: installing replaces the exe and relaunches the
  app, is blocked while a run is active, and has no rollback. Keep the two settings
  (`auto_check_updates` vs `auto_update_on_startup`), UI sections, and logs separate.
- Release assets are a contract: the updater requires
  `svn-update-assistant.exe` and `SHA256SUMS.txt` in `releases/latest`; users also get
  the Setup exe. A tag that does not match `Cargo.toml`, or a missing asset, breaks
  the release/update flow (`src/updater.rs:21-30,77-106`,
  `.github/workflows/release.yml`).
- The log panel is Projects-page only by design; lines are still buffered and
  written to the daily files while the user is on Settings. Do not squeeze the
  log into Settings or re-add a fixed-height cap to `settings_view` — the page
  intentionally owns the full height and scrolls (`Length::Fill`).

## Important Files Reference

| Path | Read it when |
|---|---|
| `update-all-SVN.bat` | Batch script (original workflow); the parity contract the GUI mirrors |
| `src/main.rs`, `src/worker.rs` | Iced shell, messages/view, and runner event streaming |
| `src/autostart.rs`, `src/tray.rs`, `src/icon.rs` | Windows Run entry + self-heal; tray icon/menu/events; ICO decoding |
| `assets/app.ico`, `assets/icon.ico` | Multi-size brand source; derived 32x32 tray/window icon |
| `src/config.rs`, `src/scanner.rs` | Persisted settings/schema (incl. startup/tray bools and `auto_check_updates`); working-copy discovery |
| `src/runner.rs` | Sequential execution, cancel, inferred status, path quoting |
| `src/log.rs`, `src/notify.rs`, `src/webhook.rs` | Logs/retention; toasts; webhook payloads |
| `src/updater.rs`, `build.rs` | GitHub Releases self-update (checksum/self-replace); exe icon/version resources |
| `installer/`, `.github/workflows/release.yml` | Per-user Inno installer and tag-driven release pipeline |
| `tests/subsystem.rs` | GUI-subsystem regression guard for the built exe |
| `Cargo.toml` | Crate, bin name, version, dependencies, Rust version, release profile |
| `README.md`, `docs/SVN-Update-Assistant.md` | User-facing behavior and product/roadmap notes |
| `docs/plans/iced-gui.md` | Implemented Iced plan: scope, out-of-scope items, task verification notes |
| `docs/plans/system-tray-and-auto-update-svn.md` | Approved tray/autostart/startup-auto-update plan and task checks |
| `docs/plans/installer-and-auto-update.md` | Approved installer/app self-update plan; release asset contract |
| `docs/ui/APP-MAP.md` | UI map; read before UI changes and update in the same change |
| `AGENTS.md` | Always before coding; sections 1-5 win over workflow skills |

## AI Agent Instructions

1. Follow `AGENTS.md` sections 1-5 for every code change; use its section 6 table to
   pick the workflow skill (`feature-workflow`, `bugfix-workflow`, etc.).
2. Load this guide once for project knowledge; if it contradicts code you read, the
   code wins - report the drift (AGENTS.md section 7).
3. Keep batch edits minimal; preserve `setlocal`, quoting, `%~dp0` anchoring, upfront
   validation, and `start /wait` sequencing. Keep the English `REM` header accurate.
4. Preserve batch/GUI parity: first-level `.svn` discovery, validate-first, sequential
   `/command:update /path:"<folder>" /closeonend:1`, inferred success. Change both
   front ends together unless the task is explicitly one-front-end only.
5. Put logic in the framework-independent Rust module that owns it; wire only
   messages/view in `src/main.rs`. Keep `#![windows_subsystem = "windows"]` first in
   `src/main.rs`, `raw_arg` path quoting in `src/runner.rs`, and the two
   TortoiseProc defaults (`update-all-SVN.bat:9`, `src/config.rs:16`) in sync.
6. Never run `update-all-SVN.bat`, or a GUI Update against real working copies,
   without explicit approval. Verify with `cargo test` (stub executable, temp
   folders, loopback webhook receiver) instead of real updates.
7. Treat roadmap items (recursive discovery, scheduling, `svn.exe` CLI mode) as
   unimplemented until code exists; the GUI, installer, and app self-update are
   implemented (`docs/SVN-Update-Assistant.md:243-253`).
8. For UI tasks, follow AGENTS.md section 10 and `ui-workflow`: read
   `docs/ui/APP-MAP.md` first (and `DESIGN-SPEC.md` once it exists), edit the
   Iced view in `src/main.rs`, and update APP-MAP in the same change.
9. Preserve the startup/tray and update invariants: X exits unless the tray exists AND
   `minimize_to_tray_on_close` is on; tray Quit cancels a running update first; only
   `--minimized` autostart launches may auto-update (after 60 s, enabled projects
   only); a registry failure must leave `auto_start` unchanged; the four startup/tray
   config bools stay serde-default false and `auto_check_updates` stays
   serde-default true; an app update installs only after a user click and is blocked
   while a run is active.
10. Keep the release contract stable: tag `v<Cargo.toml version>`, portable
    `svn-update-assistant.exe`, `SHA256SUMS.txt`, and the Setup exe. The release
    workflow runs only on tags, so do not claim pull-request CI.