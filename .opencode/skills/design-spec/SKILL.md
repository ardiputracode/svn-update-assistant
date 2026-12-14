---
name: design-spec
description: Use when creating or updating docs/ui/DESIGN-SPEC.md from the target project's APP-MAP, existing code, and the user's requested themes, styles, colors, fonts, or visual references. Documents a project-specific design and waits for approval before writing documentation without changing UI code.
---

# Design Spec

Follow `token-discipline`. All `docs/ui/` paths below are relative to the **target project root**, not this skill's directory. This is a design-documentation workflow, not UI implementation.

## Boundary

- Write only `docs/ui/DESIGN-SPEC.md`, and only after the approval gate below. Preserve existing work; never overwrite a spec blindly.
- Do not change source, assets, dependencies, APP-MAP, QA rules, screen statuses, or other project files. Do not install/download fonts or tooling, start the app, create a branch, commit, or push.
- Spec approval does not approve implementation. Later UI work uses `ui-workflow`; large changes still need `feature-planning` approval.

## 1. Read APP-MAP first

1. Read `docs/ui/APP-MAP.md` to learn the product, documented users/context, platform, screens, primary tasks, feature inventory, and existing token/theme/font locations. Do not make the user describe facts already recorded there.
2. If APP-MAP is absent, still an unfilled template, or materially stale, **stop before drafting a design**. Ask the user to run `ui-workflow` section C to create/refresh it without UI code changes, then resume this workflow. If the UI docs are missing, ask them to copy/merge `project-template/docs/ui/` from the skills kit first, preserving existing files.
3. Cross-check only the relevant files APP-MAP points to: routing, shared tokens/themes, fonts, and representative main-screen code. A changed commit hash alone does not prove drift. On a material mismatch, report evidence and return to section C; do not silently repair APP-MAP here.
4. Read any existing `docs/ui/DESIGN-SPEC.md`, then `docs/ui/CREATE-DESIGN-SPEC.md` for the output contract and `RULES.md` / `QA.md` for constraints. If the contract guide or required rules are missing, ask for the missing kit docs rather than inventing replacements.

## 2. Build the brief

- Extract (a) **Observed** design facts from APP-MAP and linked code — existing tokens, theme modes/selectors/storage, fonts/assets, icons, and representative screen patterns — and (b) the user's **Requested** style/theme, colors, fonts, theme modes/default, density, radius, shadows, icons, motion, responsive needs, and screenshot/link references. The kit supplies no default palette, font stack, type/spacing scale, theme set, or token names.
- Use APP-MAP's purpose, users/context, platform, and screen tasks as the rationale for any composition discussion; do not assume every product is a dashboard or force a kit layout pattern. Link screen/feature IDs rather than duplicating the inventory.
- Ask a short, grouped set of questions for consequential gaps or conflicts (brand identity, unknown audience, mandatory font, theme modes). Leave unspecified consequential details **Unknown** or present them as purpose-based options for the user to select; do not fill them with generic kit defaults, and do not treat silence as selection.
- Separate **Observed** (with paths), **Requested**, **Proposed**, and **Unknown**, and tag every concrete value in the proposal with its source. A reference is visual input, not evidence of the app's functionality or permission to copy assets.
- No starter spec is shipped. Use only theme modes, token names, selectors, and storage contracts already defined by the project's spec/code or explicitly requested/approved by the user. If none exists yet, theme modes and token names are explicit decision questions or labelled proposals tied to APP-MAP's purpose and the user's direction — do not assume a dual-theme setup or standard names, and do not silently add or remove modes.
- Record font assets/weights and fallbacks only from observed code/assets or the user's request/approval; note loading/licensing unknowns and do not claim a font is installed or licensed without evidence.

### External research with `ui-ux-pro-max` (when installed)

- Consult the `ui-ux-pro-max` skill only when the user asks for research/references or a concrete component need cannot be answered from APP-MAP, existing code/spec, and the user's direction. Build ONE design-system query from APP-MAP (purpose + documented users/context/tasks + requested style/colors/fonts) and run that skill's search without writing files. Add targeted domain searches (`color`, `typography`, `style`, `chart`, `ux`, `icons`) or a stack search (`--stack` from APP-MAP §2) only for that concrete need.
- Quality-control each result: verify the returned domain/category and top match fit this product and platform. If empty or off-topic, retry once with a narrower query; if it still fails, record "no verified match" instead of forcing a result.
- Never run its `--persist`, `--tokens`, `--preview`, or `--page` modes, and never install software for it. Its search script needs Python 3 (`python --version` on Windows, `python3 --version` elsewhere); if Python is unavailable, note that and continue without the external research. Keep queries generic: no secrets, credentials, private data, or local paths.
- Treat findings as **Proposed** input only. Observed project facts and the user's explicit requests win conflicts. Only if the user explicitly adopts a finding, translate it into the project's existing token names/selectors and defined theme modes (or modes the user approves) and verify it (section 5); external findings never introduce token names, theme modes, fonts, or values by themselves. `DESIGN-SPEC.md` stays the single authority.

## 3. Propose and wait

Present in chat, before writing any file:

1. A brief product/task summary from APP-MAP, followed by the requested direction and unresolved questions.
2. A concrete preview limited to the dimensions being decided, with each value tagged Observed, Requested, Reference, or Proposed: only the palette/token roles, fonts, spacing/density/radius/shadows, key-screen compositions and responsive behavior, component states, icons, and motion that the project already has, the user requested, or you present as labelled purpose-based proposals for selection. Do not present a generic palette, font stack, type/spacing scale, theme set, or token naming scheme as a default.
3. Compatibility: existing token/theme contracts kept unless the user explicitly approves a migration; proposed value changes, new roles, modes, names, or migrations and affected code paths. If no contract exists yet, proposed names/modes are new decisions for approval, not kit standards.
4. The exact destination `docs/ui/DESIGN-SPEC.md`, whether it is a new file or an update/replacement, the intended changes to an existing spec, verification limits, and whether `ui-ux-pro-max` research was used or skipped (and why).

**Stop and ask for explicit approval of this proposal and file operation.** An initial request to create a spec, silence, or a general acknowledgement is not approval of an unseen design. If scope, visual values, fonts, theme modes, or token contracts change materially, present the revision and wait again. Keep unapproved drafts in chat, not files.

## 4. Write the approved spec

1. Recheck the destination against what you read; if it changed, reconcile with the user before editing.
2. Follow `docs/ui/CREATE-DESIGN-SPEC.md`'s output contract as adapted to this project's defined modes and dimensions: omit or mark not-applicable headings the project does not use rather than inventing a Dark/Light split, and keep remaining headings compatible with existing UI-doc references. Include concrete values only from Observed/Requested/Reference sources or user-approved proposals, with usage rules — not mood words, generic defaults, or a bare list of hex codes.
3. Record approved decisions, evidence paths, unknowns, and any migration needs without presenting them as implemented facts. Do not alter feature behavior, routes, handlers, or existing UI copy.
4. Keep a single design authority: `docs/ui/DESIGN-SPEC.md`. `ui-ux-pro-max` (when consulted) and other optional design skills may suggest ideas, but must not write another system with `--persist` / `--tokens` / `--preview` or install software.

## 5. Check and report

- Run `node docs/ui/tools/contrast-check.mjs docs/ui/DESIGN-SPEC.md` only as evidence for pairs the project spec defines and only when the project already uses the token names/selectors the tool understands; it can read CSS blocks in Markdown without creating a CSS file. Never rename project tokens solely to satisfy the tool.
- Check the expected tokens/pairs in every theme mode the project spec defines. A zero exit code with missing/unparsable-token warnings is **not** complete verification. Report unsupported custom pairs/selectors and missing tooling as `Not Verified`, with the reason.
- Record actual results in the spec's verification section. On failure, report the pairs and propose a correction; obtain revised approval for design changes rather than weakening checks.
- Token contrast checks do not verify rendered UI, font loading, keyboard behavior, theme persistence, or responsive layouts. Leave those `Not Verified` until implementation is actually tested; do not advance APP-MAP statuses.
- Report the written path (or pending approval/blocker), approval outcome, compatibility/migration notes, checks run, and remaining limits. Stop; do not start UI implementation.
