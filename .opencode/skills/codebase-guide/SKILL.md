---
name: codebase-guide
description: "Use when implementing features, fixing bugs, refactoring, or navigating the SVN Update Assistant repository, especially before editing update-all-SVN.bat or adding the planned desktop app. Consult verified module boundaries, existing implementation patterns, and configured checks before substantial changes."
---

# Codebase Guide

> Last verified on 2026-12-11 (no Git baseline; source files uncommitted/untracked).

## Project Overview

SVN Update Assistant is a single-purpose Windows utility: one batch script updates every
first-level SVN working copy sitting beside it, sequentially, through the user's existing
TortoiseSVN installation (`README.md:5,11-15`). Start with `README.md` for user-facing
behavior; this guide adds only what future agents need when editing.

Not present in this repository: database, API/backend, authentication, tests, CI,
build system, or any UI code. Do not invent them.

## Technology Stack

- Shipped code: Windows batch (`cmd.exe`) only - `update-all-SVN.bat` (28 lines).
- External dependency: TortoiseSVN `TortoiseProc.exe`, hardcoded default path at
  `update-all-SVN.bat:4`; no vendored copy, no installer in repo.
- Kit QA tooling (not app code): `docs/ui/tools/contrast-check.mjs` - Node, no dependencies.
- Documentation: Markdown in `README.md`, `docs/`, `AGENTS.md`.
- No `package.json`, lockfile, manifest, or Makefile exists. The planned desktop app
  in `README.md:104-111` / `docs/SVN-Update-Assistant.md:242-252` is roadmap only.

## Project Structure

```text
update-all-SVN.bat          the entire shipped application
README.md                   user guide: install, usage, auto-start, roadmap
AGENTS.md                   mandatory project coding/workflow policy (wins locally)
docs/SVN-Update-Assistant.md  product notes mirroring README behavior
docs/ui/                    ui-workflow kit docs (DESIGN-SPEC, template, QA) - no UI code yet
.opencode/skills/           workflow skills (how to work), not app modules
```

## Architecture

Placement contract (the core design): the script finds its targets relative to its own
location, not the caller's cwd - `cd /d "%~dp0"` (`update-all-SVN.bat:6`). It must live
in the parent folder of the working copies. Moving the file changes what gets updated.
The script itself is the entry point; there is no launcher code to change.

Verified execution path (`update-all-SVN.bat:1-28`):

```text
double-click / Startup shortcut
  -> setlocal; set TORTOISEPROC (:2-4)
  -> cd /d "%~dp0" (:6)
  -> if TortoiseProc.exe missing: echo path, pause, exit /b 1 (:8-13)
  -> for /d %%D in (*)  [first-level folders only] (:18)
  -> if exist "%%D\.svn": start /wait TortoiseProc /command:update
     /path:"%%D" /closeonend:1 (:19-23)
  -> echo completion text; pause (:26-28)
```

Second, independent path (kit tooling only): `node docs/ui/tools/contrast-check.mjs <css>`
reads `:root[data-theme="dark"|"light"]` blocks and exits 1 on any failed pair
(`docs/ui/tools/contrast-check.mjs:66-111`). Read it only for UI-token work.

## Important Modules

- `update-all-SVN.bat:4` - `TORTOISEPROC`, the single configuration point for the
  TortoiseSVN path. `README.md:76-82` documents editing this line.
- `update-all-SVN.bat:18-24` - discovery + update loop. All behavior changes land here.
- `docs/ui/tools/contrast-check.mjs:1-4` - header example for JS in this repo (single
  instance; see AGENTS.md section 2 for the rule).

## Application Data Flow

No data layer. Flow is: filesystem scan (`for /d (*)` + `.svn` existence test) ->
side effect per folder (TortoiseSVN update dialog, waited on via `start /wait`) ->
console echo. `/closeonend:1` auto-closes the dialog only on a clean update; errors or
conflicts leave it open for review (`docs/SVN-Update-Assistant.md:128`).

## Coding Conventions

Policy lives in `AGENTS.md` sections 1-5 - link it, do not restate or override it.
Verified batch patterns to preserve when editing `update-all-SVN.bat`:

- `setlocal` before variables (`:2`); quoted expansions `"%TORTOISEPROC%"`, `"%%D"` (`:8,22`).
- Validate the external executable before doing any work (`:8-13`).
- Sequential updates via `start /wait` (`:22`) - never parallelize without a deliberate,
  approved behavior change.
- Anchor with `cd /d "%~dp0"` before the folder loop (`:6`).

## Error Handling

Only one failure is handled: missing `TortoiseProc.exe` prints its path, pauses, and
exits with code 1 (`update-all-SVN.bat:8-13`). Per-folder update failures are not
inspected (no `errorlevel` check); the loop continues and the final message prints
regardless (`:18-28`). Do not treat the exit code as a per-project result.

## Development Workflow

Commands below were read from `README.md`, `docs/ui/README.md:14`, and
`docs/ui/tools/contrast-check.mjs:2` - they were not run during analysis.

- Run the app: place `update-all-SVN.bat` in the parent folder and double-click it
  (`README.md:25-39`). Running it performs real SVN updates - get explicit approval
  before executing it against real working copies.
- Contrast check (UI token work only; no token CSS exists yet):
  `node docs/ui/tools/contrast-check.mjs <path to token CSS file(s)>`.
- No build, lint, or test commands are defined anywhere. Do not invent them; if a task
  needs checks, state that none exist and verify by careful static re-reading.

## Feature Implementation Guide

- Modify batch behavior: edit `update-all-SVN.bat` only; model new logic on the
  existing validate-then-loop structure (`:8-24`); preserve quoting and `start /wait`.
  Add the AGENTS.md section 2 header (English `REM` lines) when you touch this file -
  it currently has none (see Pitfalls).
- Change the TortoiseSVN location: edit line 4 only, then keep `README.md:76-82` in sync.
- GUI app, recursive discovery, scheduling, logging (`README.md:106-111`): not
  implemented; no stack is chosen. This is a large feature - use `feature-planning`
  and get approval before scaffolding anything (AGENTS.md section 6 table).
- UI work: no UI exists. Before any UI change, follow `ui-workflow` and AGENTS.md
  section 10: create `docs/ui/APP-MAP.md` from `docs/ui/APP-MAP.template.md` first
  (only the template exists), use tokens from `docs/ui/DESIGN-SPEC.md`, and run the
  contrast check after token changes.

## Debugging Guide

- "TortoiseProc.exe not found": check the path at `update-all-SVN.bat:4` against the
  actual install (`README.md:20`).
- Wrong folders updated: the script works from its own folder (`%~dp0`, `:6`) - check
  where the `.bat` file actually sits, not where it was launched from.
- A folder was skipped: it is not a direct subfolder, or it has no `.svn` child (`:18-19`).
  Discovery is deliberately not recursive (`README.md:60-62`).
- Dialog stayed open: the update had errors or conflicts - `/closeonend:1` only
  auto-closes clean updates (`:22`).
- Script appears hung: `start /wait` serializes updates and final `pause` (`:28`) waits
  for a keypress. Both are by design; `pause` also blocks unattended/Startup runs.

## Common Pitfalls

- Code/policy conflict (pre-existing, do not copy): console text at
  `update-all-SVN.bat:9,15,27` is Indonesian and the file has no header comment,
  contrary to `AGENTS.md` sections 1.4, 1.5, and 2. When editing the file, use English
  for new/changed text and add the section 2 header; flag the pre-existing lines rather
  than silently endorsing them.
- Docs describe `SVNUpdateAssistant.exe`, `package.json`, and build `productName`
  (`docs/SVN-Update-Assistant.md:14-20`, `README.md:100,106`) - none of these exist in
  the repo. Verify before building on that identity.
- `docs/ui/` is kit template documentation, not an implemented design system:
  `APP-MAP.md` itself does not exist yet (template only).
- `.svn` test is `if exist "%%D\.svn"` (file or folder, `:19`); first-level-only scan
  is `for /d %%D in (*)` (`:18`). Changing either changes the product contract.
- Exit code signals only "TortoiseProc.exe missing"; the completion message is
  unconditional (`:26-28`).
- No license file exists; `README.md:119` is a placeholder.
- At verification time the repo had no commits (all files untracked) - check
  `git status` before assuming any history or baseline exists.

## Important Files Reference

| Path | Read it when |
|---|---|
| `update-all-SVN.bat` | Any behavior change; the only shipped code |
| `README.md`, `docs/SVN-Update-Assistant.md` | User-facing behavior, scripts flowcharts, roadmap scope |
| `AGENTS.md` | Always before coding; sections 1-5 win over workflow skills |
| `docs/ui/DESIGN-SPEC.md`, `docs/ui/APP-MAP.template.md` | Before starting any UI work (not for batch edits) |
| `docs/ui/tools/contrast-check.mjs` | Verifying UI token contrast |

## AI Agent Instructions

1. Follow `AGENTS.md` sections 1-5 for every code change; use its section 6 table to
   pick the workflow skill (`feature-workflow`, `bugfix-workflow`, etc.).
2. Load this guide once for project knowledge; if it contradicts code you read, the
   code wins - report the drift (AGENTS.md section 7).
3. Keep edits to `update-all-SVN.bat` minimal; preserve `setlocal`, quoting, `%~dp0`
   anchoring, upfront validation, and `start /wait` sequencing.
4. Never run `update-all-SVN.bat` against real working copies without explicit approval.
5. Treat roadmap items (GUI, recursion, scheduling) as unimplemented until code exists.
6. For UI tasks, read `docs/ui/DESIGN-SPEC.md` and create `docs/ui/APP-MAP.md` per
   AGENTS.md section 10 before changing anything visual.