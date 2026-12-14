# System tray resident and auto-update SVN on startup
Status: approved

## Goal and done-criteria
- Phase 1: Settings options `Start with Windows`, `Start minimized`, and `Minimize to tray on close`.
- After logon the app runs hidden with a tray icon; tray Show reopens it, tray Quit really exits it.
- Close (X) hides to tray when enabled; Quit while an update runs cancels the run first, then exits.
- Phase 2: on autostart launch only, 60 s after start, auto-run the existing update for enabled projects.
- Manual launch never auto-updates; all options off = today's behavior; legacy `config.json` still loads.
- `cargo test` and `cargo build --release` pass; no real working copy is updated during verification.

## Out of scope
- App self-update (deferred Phase 3: no release/version infrastructure exists yet; portable exe is replaced manually).
- Daily/interval scheduling, `update-all-SVN.bat` changes, installer, dynamic tray tooltip/status, single-instance guard.

## Chosen design
- New framework-independent modules per placement contract:
  - `src/autostart.rs`: HKCU `...\CurrentVersion\Run` value `SVN Update Assistant` = quoted `current_exe` + `--minimized`; sync on toggle, self-heal on boot if exe moved.
  - Auto-heal: on every boot when `auto_start` is on, compare the registered Run value with the desired command built from `current_exe()` and rewrite it when different (moved exe, stale path, changed args); a pure desired-vs-registered comparison helper keeps this unit-testable without touching the real registry. Limit: a moved exe cannot heal until launched once from the new location; until then the old entry fails silently at logon.
  - `src/tray.rs`: owns `TrayIcon` + Show/Quit menu; maps tray/menu events to plain enums.
- `src/main.rs` only wires messages/view. `main()` pre-loads config and parses `--minimized` before building the app, so initial `window::Settings` are deterministic: `visible = !(arg || start_minimized)`, `exit_on_close_request = false`.
- Subscriptions: `window::close_requests` -> hide via `set_mode(Hidden)` or `window::close` when Quit was requested; tray channel bridged into Iced messages. Show = `set_mode(Windowed)` then `gain_focus`. Tray creation failure falls back to never hiding, so X always exits.
- Quit while running: set cancel flag (existing Stop mechanism, kills current TortoiseProc child), remember pending quit, close after `RunFinished`. First hide shows a log/status hint.
- Phase 2 trigger: one-shot delayed task at boot (60 s sleep) returning an auto-update-due message, gated by: launched via autostart (`--minimized`) AND `auto_update_on_startup` AND not already running AND not quitting. Quitting before the delay cancels it implicitly.
- Hidden runs reuse worker/toast/webhook from `update`. If TortoiseProc shows a conflict/auth dialog it stays visible normally and the sequential runner waits for the user (accepted: dialog appears in taskbar even though main window stays in tray).

## Alternatives considered
- No-tray taskbar minimize: fewer deps, but app stays a taskbar button with no clean Quit path.
- Daily schedule / periodic interval: rejected for now (confirmed startup-only; avoids clock state).
- App self-update first: rejected (no release pipeline, checksum, or rollback today; deferred).

## Interfaces and data changes
- `config.json`: new bools `auto_start`, `start_minimized`, `minimize_to_tray_on_close`, `auto_update_on_startup`; all `#[serde(default)] = false` (no migration).
- CLI: `--minimized` marks an autostart launch (drives the Phase 2 gate). Registry: HKCU Run value create/delete only; no admin rights; visible in Task Manager > Startup apps.
- New Windows-only deps: `tray-icon` (tray + menu) and `winreg` (Run key). New asset: `assets/icon.ico`. No scanner/runner/worker/log/notify/webhook contract changes.

## Tasks
- [x] 1. Verify pinned APIs (Iced 0.14 window/subscription builder, `close_requests`, `set_mode`; tray-icon events + `Icon::from_path`) — files: Cargo.toml probe — verify: `cargo build`.
- [x] 2. Config fields + defaults/legacy-JSON/round-trip tests — files: src/config.rs — verify: `cargo test config`.
- [x] 3. Autostart module: pure command builder (paths with spaces), Run-key sync + auto-heal (desired-vs-registered comparison) — files: src/autostart.rs, Cargo.toml — verify: unit tests for builder/comparison; registry smoke as #[ignore] manual test incl. move-exe-then-relaunch heal case.
- [x] 4. Tray module + icon: tray icon, Show/Quit menu, left-click/double-click = Show — files: src/tray.rs, assets/icon.ico, Cargo.toml — verify: `cargo test`; tray appears in smoke test.
- [x] 5. Main wiring: pre-load/arg parse, initial window Settings, close + tray subscriptions, Show/Hide/Quit with cancel-then-exit, pending-quit state — files: src/main.rs — verify: App transition tests + `cargo test`.
- [x] 6. Settings UI: 4 checkboxes + hints, persist-on-toggle, registry sync with revert on failure, first-hide hint — files: src/main.rs (settings_view/update) — verify: `cargo test`; visual Not Verified unless rendered.
- [x] 7. Auto-update gate: delayed due-message, launch-source/running/quitting guards, enabled-only via existing run path — files: src/main.rs (+ scheduling decision helper) — verify: unit tests per gate; manual launch must not trigger.
- [ ] 8. Docs + full verification: README/codebase-guide notes, `cargo test`, `cargo build --release`, release-exe smoke (logon autostart, tray Show/Quit, close-to-tray, quit-before-60 s cancels, moved-exe relaunch heals autostart, all-off legacy) — files: README.md, .opencode/skills/codebase-guide — verify: auto-update smoke vs real working copies only with explicit approval. Status: docs done; `cargo test` (82 passed, 2 ignored) and `cargo build --release` passed; user visually verified the Projects/Settings page layout on 2026-12-14. Remaining Not Verified: release-exe tray Show/Quit clicks, real logon autostart, close-to-tray, quit-before-60 s cancel, moved-exe heal, all-off legacy launch (auto-update against real working copies only with explicit approval).

## Risks and open questions
- No `.ico` asset exists yet; a simple generated icon is acceptable for MVP.
- Main technical risk: bridging tray-icon's crossbeam receiver into an Iced subscription (Task 1 spike).
- Second launch while hidden duplicates tray icon/config access; single-instance guard deferred.
- Enabling auto-start from a `cargo run` debug exe registers the wrong path, and a moved exe silently breaks autostart until relaunched once from the new location to auto-heal; README must warn about both.
- Auto-update waits indefinitely on a conflict dialog; accepted above, but a stuck dialog stalls the queue.
