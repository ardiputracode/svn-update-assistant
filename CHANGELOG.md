# Changelog

All notable changes to this project are documented here.

## Unreleased

### Added

- `update-all-SVN.bat`: one-click utility that sequentially updates every
  first-level SVN working copy beside the script through the existing
  TortoiseSVN installation, keeping conflict dialogs open for review.
- `README.md` and `docs/SVN-Update-Assistant.md`: user guide and product
  notes covering setup, the placement contract, Windows Startup auto-start,
  and the planned desktop-app roadmap.
- `AGENTS.md` and the project workflow skills under `.opencode/skills/`,
  including `codebase-guide` for repository knowledge.
- `docs/ui/` design documentation from the skills kit, including
  `DESIGN-SPEC.md`, the `APP-MAP` template, and the WCAG contrast checker
  at `docs/ui/tools/contrast-check.mjs`.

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
- Credit footer in the GUI and a Credits section in `README.md`.

### Changed

- `README.md`: documented the desktop GUI (build, usage, config and log
  locations, notification modes, webhook payload, tests) and marked the
  completed roadmap items.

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
- Automated coverage: 67 unit tests plus a PE-subsystem regression test
  (`tests/subsystem.rs`) covering config, scanning, the sequential
  runner/cancel against a stub executable, log retention, webhooks,
  notifications, and App state transitions.

### Removed

- `docs/ui/` design-kit documentation removed from the repository.
