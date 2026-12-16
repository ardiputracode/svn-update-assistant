# Changelog

All notable changes to this project are documented here.

## Unreleased

## 0.4.5 - 2026-12-16

### Added

- Webhook platform picker (Generic / Discord) in Settings: Discord sends one
  formatted embed per finished project/run; generic JSON behavior is
  unchanged. Legacy `config.json` files without the `platform` field keep
  sending as Generic.

### Changed

- Changed project license from MIT to GNU General Public License v3.0 only
  (GPL-3.0-only). Updated Cargo package license metadata, the `LICENSE`
  file, and project documentation to reflect the new license.
- App credit footer now shows the GPL license (`Licensed under GNU GPL
  v3.0`) alongside the author credit and repository path.

### Notes

- Future distributions will use GPL-3.0-only.
- Previous versions, including 0.4.0, were originally distributed under the
  MIT License. The 0.4.0 release and tag are kept as historical MIT releases.

## 0.4.0 - 2026-12-15

_0.4.0 was distributed under the MIT License._

### Fixed

- Uninstall no longer leaves the app running: the uninstaller now stops any
  running instance first (including a tray-resident one, which ignores a
  graceful close by hiding to the tray), so the program files are removed
  unlocked and no process survives the uninstall. Installer-installed copies
  from before this fix keep the old uninstaller behavior; running the new
  Setup once refreshes it.
- App auto-update from an installer-installed copy: it now silently runs the
  new Setup (verified against `SHA256SUMS.txt`) instead of only replacing
  the exe, so the version in Windows Settings > Apps and the uninstaller
  match the running version — including the 0.3.0 uninstaller prompt, which
  previously never reached updated installs. Portable copies keep the
  self-replace path, and the recorded Windows install version is also
  refreshed at startup for copies updated before this fix.

## 0.3.0 - 2026-12-15

### Added

- Uninstaller opt-in for user data (`installer/svn-update-assistant.iss`):
  uninstalling now asks whether to also delete `config.json` and the
  daily logs from AppData. The checkbox is unticked by default (and
  silent uninstall never asks), so user data is kept unless the user
  opts in; when ticked, the whole `%APPDATA%\svn-update-assistant`
  folder is removed. The app's autostart entry is still always removed.

## 0.2.5 - 2026-12-15

### Fixed

- App update check always failed with HTTP 403: GitHub's edge rejects any
  User-Agent containing "svn", including the app's own product name. The
  updater now sends `UpdateAssistant/<version>`, and a failed check logs a
  snippet of GitHub's response body so the rejection reason is visible.
- Tray and title-bar icon rendered as scrambled static: regenerated
  `assets/icon.ico` (derived from `assets/app.ico`) and pinned the exact
  brand pixels — navy background, orange folder, teal turtle — in
  regression tests so a scrambled derivation cannot pass silently again.

## 0.2.0 - 2026-12-15

### Added

- Custom app branding (`assets/logo.png`, `assets/app.ico`): the exe,
  installer, uninstaller, window/taskbar, and tray now show the new logo,
  and exe Properties show product name, version, and copyright.
- One-click per-user installer (`installer/svn-update-assistant.iss`,
  Inno Setup 6): `SVN-Update-Assistant-Setup-<version>.exe` installs
  without administrator rights, adds Start Menu and optional desktop
  shortcuts, and registers an uninstaller that removes the app's autostart
  entry while keeping `config.json` and logs.
- App self-update (`src/updater.rs`): after every launch (10 seconds,
  toggleable in Settings > Updates) the app checks GitHub Releases,
  downloads the portable exe with a size cap, verifies its SHA-256 against
  `SHA256SUMS.txt`, replaces itself, and relaunches — only after the user
  clicks "Install update", and never while an SVN update is running.
- Release workflow (`.github/workflows/release.yml`): pushing a matching
  `v<version>` tag runs the tests, builds the release exe and installer,
  generates `SHA256SUMS.txt`, and publishes the GitHub Release.

## Unreleased

### Added

- `update-all-SVN.bat`: one-click utility that sequentially updates every
  first-level SVN working copy beside the script through the existing
  TortoiseSVN installation, keeping conflict dialogs open for review.
- `README.md` and `docs/SVN-Update-Assistant.md`: user guide and product
  notes covering setup, the placement contract, Windows Startup auto-start,
  and the desktop-app roadmap.
- `AGENTS.md` and the project workflow skills under `.opencode/skills/`,
  including `codebase-guide` for repository knowledge.

### Added

- Rust + Iced desktop app (`src/`, `Cargo.toml`): pick parent folders and
  update their first-level SVN working copies sequentially through
  TortoiseProc (`/command:update /path:"<folder>" /closeonend:1`), with
  the same validate-executable-first contract as the `.bat` file.
- "Add Folder" support: individually added working-copy folders are
  remembered across restarts; folders without `.svn` show a visible
  error instead of becoming projects.
- Project list with enable/disable checkboxes, search and status filter,
  per-project status/last-run/duration, and single-project updates.
- Live log panel (Copy/Export/Clear, stick-to-bottom) backed by
  append-only daily log files with configurable retention pruning.
- Windows toast notifications per finished project and per run
  (every / failures only / summary only / failures + summary / off).
- Generic webhook POSTs (`project_finished`, `run_finished`) with
  camelCase JSON payloads, timeout, and exactly one retry.
- System tray residency (`src/tray.rs`): the app can stay running in the
  tray with Show/Quit actions; if the tray cannot be created, the window
  never hides and closing it exits as before.
- Windows autostart (`src/autostart.rs`): optional per-user Run-key entry
  that launches the app minimized at sign-in, with boot-time self-heal when
  the executable was moved.
- Startup auto-update: after an autostart launch only, enabled projects
  update once, 60 seconds after start; quitting earlier cancels it.
- Credit footer in the GUI and a Credits section in `README.md`.
- `LICENSE`: MIT license file, matching the `license` field in `Cargo.toml`.

### Changed

- Desktop GUI layout: separate Projects and Settings pages behind top
  tabs; the project table and the log panel live on the Projects page
  only, Settings is a standalone full-height page, and Stop stays in the
  header while an update is running.
- `README.md`: documented the desktop GUI (build, usage, config and log
  locations, notification modes, webhook payload, tests) and marked the
  completed roadmap items.
- `README.md`: License section now points to the `LICENSE` file instead of a
  placeholder.
- `docs/SVN-Update-Assistant.md`: refreshed app identity and roadmap to the
  current `svn-update-assistant.exe` Rust/Iced GUI plus batch fallback.
- `AGENTS.md` (section 10) and `.opencode/skills/ui-workflow/SKILL.md`: the
  `docs/ui/` design kit is retired for this repository; UI rules now describe
  the native Iced UI in `src/main.rs` instead of CSS tokens/APP-MAP files.

### Fixed

- The executable is now a Windows GUI-subsystem binary
  (`#![windows_subsystem = "windows"]`), so double-clicking it no longer
  opens a terminal window.
- Working-copy paths containing spaces are passed as
  `/path:"<folder>"` (via `raw_arg`), matching the `.bat` file;
  previously TortoiseProc received a truncated path and reported
  "None of the targets are working copies".

### Improved

- Text readability: Segoe UI as the default font and larger small-text
  sizes throughout the lists, log panel, and settings hints.
- Automated coverage: 82 unit tests plus a PE-subsystem regression test
  (`tests/subsystem.rs`) covering config, scanning, the sequential
  runner/cancel against a stub executable, log retention, webhooks,
  notifications, tray icon/menu handling, autostart command comparison,
  and App state transitions (close-to-tray, quit, startup auto-update).

### Removed

- `docs/ui/` design-kit documentation removed from the repository.
