---
name: ui-workflow
description: Use when changing how the app looks or is laid out - redesign, restyle, theme, design tokens, CSS, layout, navigation, or UI components and screens. Also use to create or refresh docs/ui/APP-MAP.md. Keeps every existing feature working and verifies the rendered result.
---

# UI Workflow

Follow `token-discipline`. Project UI docs live in `docs/ui/`: `APP-MAP.md` (what the UI contains), `DESIGN-SPEC.md` (tokens and design rules; created per project by `design-spec`, not shipped as a starter), `RULES.md` (redesign rules), `QA.md` (how to verify), `tools/contrast-check.mjs`. A freshly copied `docs/ui/` intentionally has no `DESIGN-SPEC.md` yet. If `docs/ui/` is missing, tell the user to copy `project-template/docs/ui/` from the skills package; do not invent these files.

## Route first

- **A. Small UI change:** one component or screen, at most 3 files, no new navigation or theme work.
- **B. Redesign:** several screens, a new layout or navigation, theme system, or a new design system. This is a large feature: start with `feature-planning` and wait for approval.
- **C. APP-MAP missing** (only `APP-MAP.template.md` exists) or clearly stale: do section C before A or B.
- **Design spec missing (expected on a fresh install) or a custom direction requested:** after APP-MAP is current, use `design-spec` to create/update `docs/ui/DESIGN-SPEC.md` from APP-MAP's purpose/tasks, the existing code's design system, and the user's direction, and wait for its approval before A or B. Do not invent a spec or apply any kit palette, theme set, font, or token naming automatically. Spec approval is not implementation approval.

## Always (A and B)

1. Read `docs/ui/APP-MAP.md` and `docs/ui/DESIGN-SPEC.md` first. Read `RULES.md` and `QA.md` only for B or when verifying.
2. Use the tokens and theme mechanism defined by `DESIGN-SPEC.md` and the existing code. No hardcoded visual values, no second theme mechanism, and no kit-default modes, fonts, or token names.
3. Preserve every feature in APP-MAP §5: routes, handlers, API calls, validation, persistence. A moved button keeps its behavior. Never replace working UI with a static mockup.
4. Keep existing UI copy. New visible text is English (`AGENTS.md` section 1).
5. Never claim a screen is verified unless it was actually run and, for visuals, the screenshot was actually viewed. Otherwise write `Not Verified` and say why.
6. Update `docs/ui/APP-MAP.md` in the same change (screens, features, token location, one line in §11).

## Other design skills

If the `ui-ux-pro-max` skill is installed, use it as research input (not authority):

- Consult external design research only when the user asks for it or a concrete component need (chart type, icons, form validation, focus behavior) cannot be answered from APP-MAP, the project spec/code, and the user's direction. Verify any returned domain/category fits this product's purpose, tasks, and platform; retry once narrower if off-topic, then proceed without forcing a match.
- Existing project facts, `DESIGN-SPEC.md`, and the user's explicit choices win. Use `design-spec` for an approved change of visual direction; suggestions alone cannot override them or introduce token names, theme modes, fonts, or values. If no token fits, add one following the project's existing naming/location and mode coverage, then run `contrast-check.mjs` only if it supports the project's names/selectors.
- Never pass `--persist`, `--tokens`, or `--preview` from another design skill: they create a second token source outside `DESIGN-SPEC.md` and can erode the project's design identity. Add new tokens only for roles that have no token yet (for example chart series colors), covering every mode the project already defines for that role — do not invent additional modes.
- This skill's process still applies: APP-MAP updates, QA tiers, `Verified` statuses, branch safety, and the report format.
- Never install software for it. Its search script needs Python 3; if Python is missing, say so and continue without the external research. Keep queries generic: no secrets, credentials, private data, or local paths.

## A. Small change

1. Restate the change in 3 lines or fewer. Find the existing component, shared styles, and tokens (`rg` first).
2. Implement with existing tokens and shared components. Add a token only if none fits, following the project's existing naming/location and covering every mode the project defines for that role.
3. Check every visual mode the project spec/code defines (QA Tier 1 for that screen if Playwright exists; otherwise a short manual checklist for the user). If tokens changed, run `node docs/ui/tools/contrast-check.mjs <token css file>` only when the tool supports the project's token names/selectors.
4. Update APP-MAP, then report using the `feature-workflow` report format plus a `UI map:` line (`unchanged` or what was updated).

## B. Redesign

Plan first with `feature-planning` at `docs/plans/ui-redesign.md` (max 8 tasks). Suggested tasks: 1 inspect + APP-MAP, 2 baseline, 3 tokens + themes, 4 app shell + navigation, 5 screens (one task; per-screen checklist lives in APP-MAP §4 status column), 6 regression + QA, 7 close-out. After approval, implement through `feature-workflow`, **one task per session**; the screens task stays unticked until every screen in APP-MAP §4 is Verified, and each screen gets its own session. Use `handoff` when switching sessions or models. A standalone session-by-session guide is in `docs/ui/UI-REDESIGN-SESSIONS.md` (shipped from `project-template/docs/ui/` in this kit).

Phases:

1. **Safety.** `git status`; leave uncommitted work alone. Create branch `ui-redesign` once (deemed requested, `AGENTS.md` section 10). No commit or push unless asked. If the project is not a Git repo, ask the user for a backup copy first. Add `.ui-review/` to `.gitignore` without overwriting existing rules.
2. **Inspect.** Section C. Ask the user to review the feature list (APP-MAP §5) before continuing.
3. **Baseline.** Run the app and the existing build/tests. Record pre-existing problems in APP-MAP §9 so they are not blamed on the redesign. Capture "before" screenshots into `.ui-review/before/` if tooling allows.
4. **Design system.** Implement only the tokens and theme mechanics already defined in the approved spec/existing code (modes, selectors, storage, persistence, anti-flash, or switching, where the project has them). Run `contrast-check.mjs` only when it supports the project's names/selectors and defined pairs, and test persistence/switching only for modes the project defines. If a custom direction is needed, it should already be approved via `design-spec` from APP-MAP/code and the user's direction; do not invent a palette, theme set, or font mid-redesign.
5. **Screens.** App shell and navigation first, then screen by screen. For each: decide the composition from the screen's purpose and primary task in APP-MAP and the project spec's screen principles where present, implement, reconnect all handlers, run QA Tier 1, fix, set its status in APP-MAP §4. Rethink layout and grouping; do not just recolor.
6. **Regression.** Click-test every feature ID in APP-MAP §5, run build/lint/tests, QA Tier 2 on critical screens.
7. **Close-out.** Final APP-MAP (refresh its stamp), compact report in the `QA.md` format, status COMPLETED / PARTIALLY COMPLETED / BLOCKED.

Limits: at most 3 visual iterations per screen; they are not "fix attempts" in the Loop Guard. Critical defects (broken feature, new console error, horizontal overflow, unreadable text) must be fixed; if the Loop Guard fires, stop and use `handoff` (WRITE). Remaining cosmetic issues go to APP-MAP §9.

## C. Create or refresh APP-MAP

1. Copy `docs/ui/APP-MAP.template.md` to `docs/ui/APP-MAP.md` (keep the template file).
2. Fill it only from code you read: entry points, routing and navigation, screens, forms, tables, handlers, API calls, persistence, styling system, run/build/test commands. Use `rg` first and read small ranges; the `codebase-guide` skill helps but the code wins.
3. List features as F-001, F-002, ... with the handler or API call behind each. Write `unknown` instead of guessing.
4. Fill the stamp under the H1 (`> Last verified against commit <short-hash> on <YYYY-MM-DD>.`) from `git rev-parse --short HEAD` and the local date; advance it only after the whole file was checked against the code.
5. Do not change UI code in this step.

## Tooling and environment

- Dev-only tooling (Playwright, axe-core) is allowed for this skill; runtime dependencies still need approval. `contrast-check.mjs` needs only Node.
- If a browser cannot run or screenshots cannot be viewed, mark the affected items `Not Verified` and ask the user to inspect `.ui-review/screenshots/`.
- On Windows/PowerShell: create test scripts with the write tool (no heredocs), run commands one at a time, and check the result before continuing.
- Never test destructive actions on real data; use mocks or test data.

## Never

- Call a recolor a redesign (section B), or remove a feature to simplify the layout.
- Mark a feature Verified without testing its behavior.
- Hardcode visual values the project draws from tokens, add a second theme mechanism, impose kit theme modes/fonts/token names, or rewrite existing UI copy.
- Commit, push, or alter Git history unless the user explicitly asks.
