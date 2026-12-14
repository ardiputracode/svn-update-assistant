# docs/ui — UI documentation (from opencode-skills-kit)

This folder holds the UI design system and QA reference for the project. It is copied here from `project-template/docs/ui/` when you install the OpenCode skills kit.

## Files

| File | Purpose |
|---|---|
| `DESIGN-SPEC.md` (per project, not shipped) | Design authority for the target project: tokens, theme mechanics, anti-flash script, token pair list. Created in `docs/ui/` by the `design-spec` skill after APP-MAP is current and the proposal is approved; its absence on a fresh copy is expected. |
| `CREATE-DESIGN-SPEC.md` | Ready-to-use brief/approval prompts and output contract for `design-spec`: learn from APP-MAP, propose a requested theme/color/font direction, approve, then write the spec only. |
| `RULES.md` | Non-negotiable UI rules: honesty, preservation, safety, dependencies, decision conflicts, Definition of Done. |
| `QA.md` | Verification and report: QA Tier 1 / Tier 2, theme tests, contrast check, regression. |
| `APP-MAP.template.md` | Template for the project's `APP-MAP.md` — UI inventory, screen statuses, feature IDs, regression baseline. |
| `UI-REDESIGN-SESSIONS.md` | Standalone one-session-per-phase redesign guide (used by `ui-workflow` section B): plan-approval, per-screen checklist, handoff between sessions. |
| `tools/contrast-check.mjs` | WCAG contrast check from the CSS tokens. Node only, no dependencies. Run after any token change: `node docs/ui/tools/contrast-check.mjs <path to the CSS file(s) holding the tokens>`. |

## How it ships

The `docs/ui/` folder is not part of any skill. It is copied into your project from the kit's `project-template/docs/ui/` so it is not mistaken for a skill and so the Update task never audits or edits it.

The `design-spec` skill references `docs/ui/CREATE-DESIGN-SPEC.md`; `ui-workflow` references `docs/ui/UI-REDESIGN-SESSIONS.md`. Both use `docs/ui/tools/contrast-check.mjs`. The README in this kit repo uses the kit-internal path `project-template/docs/ui/...`; in your project the path is always `docs/ui/...`.
