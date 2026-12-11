---
name: ui-workflow
description: Use when changing how the Iced GUI looks or is laid out - redesign, restyle, theme, layout, navigation, or UI components and screens in src/main.rs. Keeps every existing feature working and verifies the rendered result.
---

# UI Workflow

Follow `token-discipline` and `AGENTS.md` section 10. This repository has no web/CSS UI and no `docs/ui/` design kit: that kit (APP-MAP, DESIGN-SPEC, RULES, QA, contrast checker) is retired here and must not be recreated. The UI is the native Iced app in `src/main.rs` (`Theme::Dark`, Segoe UI). There is no maintained APP-MAP file; `src/main.rs` (`App`, `Message`, `update`, `view`) plus the Desktop GUI section of `README.md` and the `codebase-guide` skill are the UI map. Read the `codebase-guide` skill first; the code wins if anything contradicts it.

## Route first

- **A. Small UI change:** one component or screen area, at most 3 files, no new navigation or theme work.
- **B. Redesign:** several areas, a new layout or navigation, or a theme change. This is a large feature: start with `feature-planning` and wait for approval.

## Always (A and B)

1. Read the `codebase-guide` skill and the relevant `update`/`view` sections in `src/main.rs` (use `rg` first).
2. Use the existing Iced theme and widget/style helpers in `src/main.rs` (for example `Theme::Dark`, `muted_text_style`, `error_text_style`). No second theme mechanism, no CSS/token system.
3. Preserve every existing feature and handler: parent/standalone folder management, Rescan, enable checkboxes, search/status filter, Update All/Selected/Single, Stop/cancel, Settings (TortoiseProc path, notification mode, webhook + Test, log retention), and the log panel (Copy/Export/Clear, stick-to-bottom). A moved or restyled control keeps its behavior. Never replace working UI with a static mockup.
4. Keep existing UI copy. New visible text is English (`AGENTS.md` section 1).
5. Never claim a screen is verified unless it was actually run and the rendered result was actually viewed. Otherwise write `Not Verified` and say why.
6. If you add, move, or remove a feature/control, update `codebase-guide` and `README.md` (Desktop GUI) in the same change when they describe it.

## Other design skills

A separate design skill (for example `ui-ux-pro-max`) may be installed. Treat it as optional input, not authority:

- The existing Iced theme in `src/main.rs` wins. Ideas for palettes, fonts, or layouts are suggestions, not a second design system.
- Never pass `--persist` or `--tokens` from another design skill: they create a second token source outside the Iced theme.
- This skill's process still applies: feature preservation, honest `Verified`/`Not Verified` statuses, branch safety, and the report format.
- Never install software for it. If it needs a missing runtime, say so and continue without it.

## A. Small change

1. Restate the change in 3 lines or fewer. Find the existing widget, styles, and handlers (`rg` first).
2. Implement with the existing theme/helpers and shared widgets. Extend a style helper only if none fits.
3. Verify: run `cargo test` (and `cargo build --release` when the binary is affected). Launch the app only with approval, using stub/disposable folders — never run an update against real working copies without explicit approval. Mark visual results `Not Verified` unless actually viewed.
4. Update `codebase-guide`/`README.md` if the described UI changed, then report using the `feature-workflow` report format plus a `UI map:` line (`unchanged` or what was updated).

## B. Redesign

Plan first with `feature-planning` at `docs/plans/ui-redesign.md` (max 8 tasks). Suggested tasks: 1 inspect `src/main.rs` UI, 2 baseline (`cargo test` + launch checklist), 3 theme/layout shell, 4 screen areas one by one, 5 regression + QA, 6 close-out. After approval, implement through `feature-workflow`, **one task per session**. Use `handoff` when switching sessions or models.

Phases:

1. **Safety.** `git status`; leave uncommitted work alone. Create branch `ui-redesign` once (deemed requested, `AGENTS.md` section 10). No commit or push unless asked. If screenshots/QA scripts are captured, put them in `.ui-review/` and add that folder to `.gitignore` without overwriting existing rules.
2. **Inspect.** Inventory the current Iced UI from `src/main.rs` (toolbar, folders, search/filter, project rows, settings, log panel) and ask the user to confirm the feature list above before continuing.
3. **Baseline.** Run the configured tests (`cargo test`) and record pre-existing problems so they are not blamed on the redesign.
4. **Theme/layout.** Work within the existing Iced theme in `src/main.rs`; do not add CSS, a second theme mechanism, or web tooling.
5. **Screens.** App shell first, then area by area. For each: implement, reconnect all handlers, verify with `cargo test` plus an approved launch check, fix defects. Rethink layout and grouping; do not just recolor.
6. **Regression.** Click-test every feature listed under Always (3), run `cargo test` (and `cargo build --release` if the binary changed).
7. **Close-out.** Compact report with `Verified` / `Not Verified` per area, status COMPLETED / PARTIALLY COMPLETED / BLOCKED.

Limits: at most 3 visual iterations per screen; they are not "fix attempts" in the Loop Guard. Critical defects (broken feature, unreadable text) must be fixed; if the Loop Guard fires, stop and use `handoff` (WRITE). Remaining cosmetic issues go in the report.

## Tooling and environment

- Configured checks are `cargo test` and `cargo build --release` (see `README.md`). Runtime dependencies still need approval per `AGENTS.md` section 7.
- Browser tooling (Playwright, axe-core, contrast-check.mjs) does not apply to this native Iced UI unless the user explicitly asks for it.
- If the rendered UI cannot be viewed, mark affected items `Not Verified` and ask the user to inspect it.
- On Windows/PowerShell: create test scripts with the write tool (no heredocs), run commands one at a time, and check the result before continuing.
- Never test destructive actions on real data; use mocks, stubs, or disposable folders. Never run a real update without explicit approval.

## Never

- Call a recolor a redesign (section B), or remove a feature to simplify the layout.
- Mark a feature Verified without testing its behavior.
- Add a second theme mechanism, recreate the retired `docs/ui/` kit, or rewrite existing UI copy.
- Commit, push, or alter Git history unless the user explicitly asks.
