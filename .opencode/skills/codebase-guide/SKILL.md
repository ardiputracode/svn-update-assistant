---
name: codebase-guide
description: "Use when implementing features, fixing bugs, refactoring, or navigating the SVN Update Assistant repository, especially before editing update-all-SVN.bat, the Rust/Iced GUI in src/, scanner/runner/config modules, or persisted config/log behavior. Consult verified module boundaries, existing implementation patterns, and configured checks before substantial changes."
---

# Codebase Guide

> Last verified against commit `e8f237a` on 2026-12-11 (plus uncommitted changes).

## Project Overview

SVN Update Assistant is a single-purpose Windows utility with two front ends over one
contract: `update-all-SVN.bat` (fallback) and a native Rust/Iced desktop app
(`svn-update-assistant.exe`) update first-level SVN working copies sequentially through
the user's existing TortoiseSVN installation (`README.md:5,11-15`, `README.md:84-93`).
Start with `README.md` for user-facing behavior; this guide adds only what future
agents need when editing.

Not present in this repository: database, API/backend server, authentication, or CI.
Do not invent them. Tests, a Cargo build, and UI code do exist (see below).

## Technology Stack

- Shipped code: Windows batch fallback `update-all-SVN.bat` (35 lines) plus the Rust
  GUI in `src/` (crate in `Cargo.toml:1-32`).
- GUI stack: Rust edition 2021, `rust-version = "1.88"` (`Cargo.toml:4-5`); Iced 0.14
  with `tokio`+`sipper`, serde/serde_json, `dirs`, chrono, reqwest (rustls), tokio
  (`process` included), and `rfd` folder dialogs (`Cargo.toml:16-23`); Windows-only
  `tauri-winrt-notification` toasts (`Cargo.toml:25-26`); `tempfile` dev-dependency
  (`Cargo.toml:28-29`). `Cargo.lock` is committed; `/target/` is gitignored (`.gitignore:1`).
- External dependency: TortoiseSVN `TortoiseProc.exe` already installed by the user;
  default path duplicated at `update-all-SVN.bat:9` and `src/config.rs:14`
  (`DEFAULT_TORTOISEPROC_PATH`). No vendored copy, no installer in repo.
- Documentation: Markdown in `README.md`, `CHANGELOG.md`, `docs/`, `AGENTS.md`.
- No `package.json`, Makefile, or CI configuration exists. There is no web frontend;
  the GUI is native Iced, not Tauri/Electron (`docs/plans/iced-gui.md:10,23-24`).

## Project Structure

```text
update-all-SVN.bat          batch fallback (same update contract as the GUI)
Cargo.toml / Cargo.lock     Rust crate manifest + lockfile
src/main.rs                 Iced shell: App state, boot/update/view (single window)
src/config.rs               persisted config.json model (serde)
src/scanner.rs              first-level + standalone-folder discovery
src/runner.rs               sequential TortoiseProc runner, cancel, inferred status
src/worker.rs               bridges runner events into Iced Tasks (Task::sip/sipper)
src/log.rs                  panel ring buffer + append-only daily log files, pruning
src/notify.rs               Windows toast predicates + sending
src/webhook.rs              generic webhook POST payloads, timeout + one retry
tests/subsystem.rs          PE-subsystem regression test (GUI, not console, binary)
README.md                   user guide: batch + GUI build/usage/data, roadmap
CHANGELOG.md                notable changes
AGENTS.md                   mandatory project coding/workflow policy (wins locally)
docs/SVN-Update-Assistant.md  product notes (identity + roadmap, batch sections)
docs/plans/iced-gui.md      approved/implemented Iced plan and task notes
.opencode/skills/           workflow skills (how to work), not app modules
```

`docs/ui/` (design-kit docs, APP-MAP template, DESIGN-SPEC, contrast checker) no
longer exists in the repository.

## Architecture

Placement contract (batch only): the script finds its targets relative to its own
location, not the caller's cwd - `cd /d "%~dp0"` (`update-all-SVN.bat:11`). It must live
in the parent folder of the working copies. Moving the file changes what gets updated.
The GUI has no such contract: parent folders and individually added single folders are
persisted in config and scanned wherever they live (`src/config.rs:102-119`,
`README.md:104`).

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

GUI execution path: `App::boot` loads config, rescans, and prepares the log store
(`src/main.rs:224-250`); `App::update` handles every `Message` (toolbar, rows,
settings, log panel) and starts runs via `worker::straw`, which streams
`runner::run_all` events back as messages (`src/main.rs:7-18`, `src/worker.rs:23-40`).
`runner` never runs in the UI thread model directly: `main.rs` never spawns
processes itself (`src/runner.rs:7-8`). Toast and webhook side effects are fired
from `update` as tasks so they never block the UI or abort a run
(`src/main.rs:16-18`).

## Important Modules

- `update-all-SVN.bat:9` - `TORTOISEPROC`, the batch configuration point for the
  TortoiseSVN path (`README.md:78-82`). The GUI default is a second copy:
  `src/config.rs:14` `DEFAULT_TORTOISEPROC_PATH`; users can override it in Settings.
  Keep the two defaults in sync.
- `update-all-SVN.bat:25-31` - batch discovery + update loop.
- `src/main.rs` - the only Iced-aware module besides `src/worker.rs`: `App` state,
  `Message`, `boot`/`update`/`view`, search/status filter, settings fields
  (`src/main.rs:39-48,164-219,221-285`). The `#![windows_subsystem = "windows"]`
  attribute must stay at the very top (`src/main.rs:1-5`).
- `src/scanner.rs:30,79,110` - `scan_parent` (first-level `.svn` children),
  `scan_standalone` (the folder itself, or a visible error), `scan_all`.
- `src/runner.rs:148,319-349` - `run_all` (validate-first, sequential, cancel) and
  the `/path:"<folder>"` raw-argument quoting. A clean exit is inferred success
  (`src/runner.rs:412-425`).
- `src/config.rs:102-186` - `AppConfig` (`config.json`): parent/standalone folders,
  per-project enabled/label, TortoiseProc path, notification mode, webhook, log
  retention. Missing file -> defaults; malformed file -> error, never silently wiped.
- `src/log.rs:38-158` - `LogStore`: bounded (2000-line) panel buffer plus daily
  `svn-update-assistant-YYYY-MM-DD.log` files pruned by retention days.
- `src/notify.rs:14-102` - toast predicates (`should_notify_project`/
  `should_notify_summary`) and `send_toast`; failures are logged, never abort a run.
- `src/webhook.rs:122-152` - `send`: POST with configured timeout (default 5 s in
  `src/config.rs:85-87`), exactly one retry; disabled/empty/unsubscribed is a no-op.
- Every `src/*.rs` file and `tests/subsystem.rs` opens with an English `/** */`
  file header (Purpose/Responsibility/Flow) per AGENTS.md sections 2-3; in
  `src/main.rs` the header follows the windows-subsystem attribute.

## Application Data Flow

No database or server. Batch flow is: filesystem scan (`for /d (*)` + `.svn`
existence test) -> side effect per folder (TortoiseSVN update dialog, waited on via
`start /wait`) -> console echo. `/closeonend:1` auto-closes the dialog only on a clean
update; errors or conflicts leave it open for review (`docs/SVN-Update-Assistant.md:128`).

GUI flow: persisted `AppConfig` -> `scanner::scan_all` merges discovered folders with
saved enabled/label state (`src/main.rs:289-332`) -> `runner` spawns one TortoiseProc
at a time and streams `WorkerEvent`s (`ProjectStarted`/`LogLine`/`ProjectFinished`/
`RunFinished`, `src/runner.rs:108-130`) -> UI updates row status/duration and the log
panel (`src/log.rs`), and fires toast/webhook side effects per finished project/run.
Persisted files are the only stored data: a single `config.json`
(`src/config.rs:145-148`, under `dirs::config_dir()/svn-update-assistant/`) and daily
append-only logs (`src/log.rs:52-55`, under `dirs::data_dir()/svn-update-assistant/logs/`).
Do not assume both live under the same base directory - they use different `dirs`
calls. Config saves are atomic (temp file + rename, `src/config.rs:173-186`).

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
- Keep behavior logic out of the UI: `config`/`scanner`/`runner`/`log`/`notify`/
  `webhook` have no Iced dependency; only `main.rs` (shell) and `worker.rs`
  (Iced `Task::sip` bridge) know about the framework. New logic belongs in the
  framework-independent module, with `main.rs` only wiring messages/view.
- Mirror the batch contract in Rust: validate `TortoiseProc.exe` before spawning
  anything, first-level-only `.svn` discovery, strict sequential updates, and
  `/path:"<folder>"` passed via `raw_arg` on Windows so paths with spaces survive
  (`src/runner.rs:311-345`). Never use plain `arg("/path:<folder>")` on Windows.
- Cancellation is cooperative: the UI sets a shared `AtomicBool`; the runner kills
  the current child and marks not-yet-started projects `Skipped`
  (`src/worker.rs:8-10`, `src/runner.rs:208-230,384-411`). Do not add task-abort plumbing.
- Serde field names are a persisted contract: `NotificationMode` uses stable
  `snake_case` (`src/config.rs:16-32`), the webhook payload uses camelCase
  (`projectName`, `startedAt`, ...; `src/webhook.rs:24-39`). Renaming a serialized
  field breaks existing `config.json` files / webhook receivers.
- Inferred success is deliberate: TortoiseProc's GUI exposes no structured result,
  so a clean exit records `Succeeded` (`src/runner.rs:414-418`, `README.md:93`).
  Accurate per-revision/conflict status needs the deferred `svn.exe` CLI mode.

## Error Handling

Batch: only one failure is handled: missing `TortoiseProc.exe` prints its path, pauses,
and exits with code 1 (`update-all-SVN.bat:14-19`). Per-folder update failures are not
inspected (no `errorlevel` check); the loop continues and the final message prints
regardless (`:25-35`). Do not treat the batch exit code as a per-project result.

GUI: missing executable fails every queued project (no spawn) and logs the path
(`src/runner.rs:160-196`); spawn/wait failures become `Failed` for that project
(`src/runner.rs:351-359,428-433`); a non-zero exit becomes `Failed` with the exit code
(`src/runner.rs:419-424`). Scanner problems (missing/not-a-folder parent, standalone
folder without `.svn`) are visible error outcomes, not silent skips
(`src/scanner.rs:30-106`, `src/main.rs:327-331`). A malformed `config.json` is logged
and the app continues with defaults without wiping the file (`src/main.rs:225-235`,
`src/config.rs:150-162`). Toast and webhook failures, and log-write failures, are
logged/status-surfaced only - they must never abort or fail a run
(`src/notify.rs:6-8`, `src/webhook.rs:6-7`, `src/main.rs:334-347`).

## Development Workflow

Commands below were read from `README.md:95-100,136` and `Cargo.toml` - they were not
run during analysis. This task is read-only maintenance; never claim they were run.

- Run the batch fallback: place `update-all-SVN.bat` in the parent folder and
  double-click it (`README.md:25-39`).
- Build/run the GUI (stable Rust, MSVC target, VS C++ build tools + Windows SDK;
  `README.md:95`): `cargo run`, and `cargo build --release` produces
  `target\release\svn-update-assistant.exe` (`README.md:97-99`, `Cargo.toml:9-11`).
- Test: `cargo test` runs the suite (config round-trips, scanning, sequential
  runner/cancel against a compiled stub executable, log retention, webhook delivery
  to a local receiver, and App state transitions - no real working copy is updated;
  `README.md:136`). Manual toast smoke check:
  `cargo test send_real_toast_smoke -- --ignored --nocapture` (`src/notify.rs:187-194`).
  `tests/subsystem.rs:44-55` additionally guards the PE windows-GUI subsystem.
- Running the batch file or clicking Update in the GUI performs real SVN updates -
  get explicit approval before executing either against real working copies.
- No lint, format, or CI commands are defined in repository configuration. Do not
  invent them; if a task needs such a check, state that none exists and verify by
  careful static re-reading plus the configured `cargo test` above.

## Feature Implementation Guide

- Modify batch behavior: edit `update-all-SVN.bat`; model new logic on the existing
  validate-then-loop structure (`:7-31`); preserve quoting and `start /wait`. The file
  now carries the AGENTS.md section 2 English `REM` header (`:2-5`) - keep it accurate
  when you touch the file. Batch behavior changes usually need a mirrored change in
  `src/scanner.rs`/`src/runner.rs` (see parity note in Data Flow).
- Change the default TortoiseSVN location: edit `update-all-SVN.bat:9` and
  `src/config.rs:14` together, then keep `README.md:78-82` in sync. A user's GUI
  Settings override is persisted in `config.json` and does not touch either default.
- GUI behavior: edit the framework-independent module first (`config` for persisted
  settings, `scanner` for discovery, `runner` for execution/cancel, `log` for
  panel/files, `notify`/`webhook` for side effects), then wire `Message`/`update`/
  `view` in `src/main.rs`; use `src/worker.rs` only when event streaming changes.
  Add unit tests in the owning module (`#[cfg(test)]` blocks) following the existing
  stub/tempdir/loopback-receiver patterns (`README.md:136`).
- Not implemented (roadmap, `README.md:158-165`; out of scope in
  `docs/plans/iced-gui.md:8-10`): recursive discovery, built-in scheduling,
  `svn.exe` CLI mode (needed for accurate conflict/revision status). These are
  large features - use `feature-planning` and get approval first (AGENTS.md section 6).
- GUI visual work: the UI is Iced code in `src/main.rs` (`Theme::Dark`, Segoe UI,
  fixed 1150x760 window; `src/main.rs:39-48`) - there are no CSS/design tokens.
  The `docs/ui/` kit is retired for this repository per AGENTS.md section 10;
  follow `ui-workflow` (adapted to Iced) and do not recreate the kit or an APP-MAP.

## Debugging Guide

- "TortoiseProc.exe not found": batch - check `update-all-SVN.bat:9`; GUI - check the
  Settings path / `tortoise_proc_path` in `config.json` (`src/config.rs:112`) against
  the actual install (`README.md:20`). At GUI boot a missing path is only a log
  warning; at run start it fails every queued project (`src/main.rs:243-248`,
  `src/runner.rs:160-196`).
- Wrong folders updated (batch): the script works from its own folder (`%~dp0`, `:11`)
  - check where the `.bat` file actually sits, not where it was launched from.
  In the GUI, check the persisted parent/standalone folders instead; Rescan rebuilds
  rows from `scan_all` (`src/main.rs:289-332`).
- A folder was skipped / shows an error: under a parent it must be a direct child
  containing `.svn` (file or folder); an individually added folder must itself
  contain `.svn` or it becomes a visible error row, not a project
  (`src/scanner.rs:30-106`). Discovery is deliberately not recursive (`README.md:60-62`).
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
  `RunFinished` event (`src/main.rs:666-673`, `src/runner.rs:208-230,384-411`).
- Settings did not persist / config error at boot: check `config.json` under
  `dirs::config_dir()/svn-update-assistant/` (`src/config.rs:145-148`); a malformed
  file logs an error and the app continues with defaults rather than overwriting it
  (`src/main.rs:225-235`). Daily logs live under the separate `dirs::data_dir()` base
  (`src/log.rs:52-55`); Clear only clears the panel, not the files (`src/log.rs:118-121`).
- Exe opens a terminal window: `#![windows_subsystem = "windows"]` was moved/removed
  from the top of `src/main.rs:1-5`; `tests/subsystem.rs` guards this.
- Batch script appears hung: `start /wait` serializes updates and final `pause`
  (`update-all-SVN.bat:35`) waits for a keypress. Both are by design; `pause` also
  blocks unattended/Startup runs.

## Common Pitfalls

- `docs/ui/` kit retired: AGENTS.md section 10 and the `ui-workflow` skill no
  longer reference APP-MAP/DESIGN-SPEC/RULES/QA files (they were removed with the
  kit). Do not recreate them; the Iced UI in `src/main.rs` plus this guide and
  `README.md` are the UI map.
- Product identity is `svn-update-assistant.exe` (`README.md:149-156`,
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
  `src/config.rs:14`. A user-changed GUI Settings path overrides the Rust default
  via `config.json` only.
- License: the `LICENSE` file (MIT) matches `Cargo.toml:7` (`license = "MIT"`);
  `README.md:175-177` links to it.
- `src/main.rs` must keep `#![windows_subsystem = "windows"]` as its first line
  (`src/main.rs:1-5`); diagnostics go to the in-app log/daily file, not stdout/stderr.
  `tests/subsystem.rs:44-55` fails if the built exe becomes a console binary.
- Config and logs use different `dirs` bases (`dirs::config_dir()` in
  `src/config.rs:146` vs `dirs::data_dir()` in `src/log.rs:53`); `README.md:110-115`
  describes both under `%APPDATA%`. Trust the code paths when debugging locations.

## Important Files Reference

| Path | Read it when |
|---|---|
| `update-all-SVN.bat` | Batch fallback behavior; the parity contract the GUI mirrors |
| `src/main.rs`, `src/worker.rs` | Iced shell, messages/view, and runner event streaming |
| `src/config.rs`, `src/scanner.rs` | Persisted settings/schema; working-copy discovery |
| `src/runner.rs` | Sequential execution, cancel, inferred status, path quoting |
| `src/log.rs`, `src/notify.rs`, `src/webhook.rs` | Logs/retention; toasts; webhook payloads |
| `tests/subsystem.rs` | GUI-subsystem regression guard for the built exe |
| `Cargo.toml` | Crate, bin name, dependencies, Rust version |
| `README.md`, `docs/SVN-Update-Assistant.md` | User-facing behavior and product/roadmap notes |
| `docs/plans/iced-gui.md` | Implemented Iced plan: scope, out-of-scope items, task verification notes |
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
   TortoiseProc defaults (`update-all-SVN.bat:9`, `src/config.rs:14`) in sync.
6. Never run `update-all-SVN.bat`, or a GUI Update against real working copies,
   without explicit approval. Verify with `cargo test` (stub executable, temp
   folders, loopback webhook receiver) instead of real updates.
7. Treat roadmap items (recursion, scheduling, `svn.exe` CLI mode) as unimplemented
   until code exists; the GUI itself is implemented.
8. For UI tasks, edit the Iced view in `src/main.rs` following AGENTS.md section 10
   and `ui-workflow`; do not recreate the retired `docs/ui/` kit.