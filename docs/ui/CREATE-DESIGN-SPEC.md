# Create a project-specific design spec

Use the `design-spec` skill to create or update `docs/ui/DESIGN-SPEC.md` from the real app and your visual preferences. No starter spec is shipped: on a fresh install `docs/ui/` has no `DESIGN-SPEC.md` until this skill creates it in the target project after approval.

All paths in this guide are relative to the target project root. This guide ships from `project-template/docs/ui/` in the skills kit; it is not another design-token source.

## Before starting

- Install the kit's skills and copy/merge its UI docs into `docs/ui/`, preserving existing project files.
- A filled, current `docs/ui/APP-MAP.md` is required. If missing or stale, run this first:

```text
Use the ui-workflow skill, section C: create or refresh docs/ui/APP-MAP.md from the code. Do not change UI code.
```

Review APP-MAP's screens and feature list before continuing. `design-spec` reads it automatically; you do not need to repeat the application's description in every prompt. Unknown users or brand requirements still need your input.

## Ready-to-use prompt

Replace the preferences with your own direction, or delete lines for decisions the project already defines in code/spec. The kit supplies no default style, colors, fonts, density, or theme modes:

```text
Use the design-spec skill to create or update docs/ui/DESIGN-SPEC.md.

My preferences (or "keep the project's existing ..."):
- Style: <your direction, or leave blank to keep/derive from the project>
- Colors: <your direction or references, or leave blank>
- Fonts: <existing project fonts or your explicit choice, or leave blank>
- Density/details: <only what you want changed, or leave blank>
- Themes: <modes the project already uses, or modes you explicitly choose>
- References: <screenshots, links, or existing brand assets, or "none">

Learn the application from docs/ui/APP-MAP.md and the relevant code it links to.
Ask grouped questions for important missing decisions; do not fill them with generic defaults.
Present the design and exact file changes for approval before writing.
Do not change UI code or start implementation.
```

References may be screenshots, links, or existing brand assets. Explain which qualities to use (for example typography or density); a reference does not authorize copying its assets or inventing product features. If a reference cannot be inspected, say so rather than claiming it was seen.

Approval follow-up, after reviewing the proposal:

```text
I approve the proposed design and the stated creation/update of docs/ui/DESIGN-SPEC.md.
Write that spec only, run the available token contrast check, and report what remains unverified.
Do not implement UI changes.
```

An approval covers the presented proposal, not later material changes. Review an existing spec's proposed replacement or diff carefully before approving.

## External research with ui-ux-pro-max (when installed)

Only when you ask for research/references or a concrete need cannot be answered from APP-MAP, existing code/spec, and your direction, and if the `ui-ux-pro-max` skill is installed (globally or in the project), `design-spec` may consult it:

1. Build ONE design-system query from APP-MAP — product type + documented users/context (for example "inventory operations dashboard compact emerald") plus your requested style, colors, and fonts — and run that skill's search in a non-writing mode.
2. Add targeted searches only for a concrete need: `--domain color` / `typography` / `style` / `chart` / `ux` / `icons`, or `--stack` with the stack from APP-MAP §2. Check that the returned domain/category and top match actually fit this product and platform; if empty or off-topic, retry once narrower, then record "no verified match" instead of forcing a result.
3. Never use its file-writing modes: no `--persist`, `--tokens`, `--preview`, or `--page`, and no second `design-system/` folder. Its search script needs Python 3; the agent must never install software for it. If Python is missing, the research is skipped and reported as such — the spec proposal still proceeds from APP-MAP and your brief.
4. Keep queries generic (product type, style keywords, colors, fonts): never include secrets, credentials, private data, or local paths.

Results enter the proposal as **Proposed** input only. Observed project facts and your explicit choices win conflicts. Only ideas you explicitly adopt are translated into the project's existing token names/selectors and defined theme modes (or modes you approve) and contrast-checked (§9); research never introduces token names, modes, fonts, or values by itself. `DESIGN-SPEC.md` remains the single design authority. If `ui-ux-pro-max` is not installed or research was not requested, nothing changes: skip this section and note it.

## Output contract

The spec must be actionable for a later `ui-workflow` session. Keep the section **1–9** structure below, adapted to this project: use only the theme modes and design dimensions the project already has or you explicitly approve, and omit or mark not-applicable any heading that would invent a Dark/Light split, font, or scale the project does not use. Preserve valid project-specific content when updating an existing spec; do not replace it merely to match this contract's wording.

Under the title, record the approved direction, its approval in this session, and that UI implementation is pending. Separate observed code facts, user requirements, approved proposals, and unresolved unknowns. Cite APP-MAP and relevant source paths; do not invent dates, evidence, or test results.

| Section | Required content |
|---|---|
| 1. Identity | Product/task context from APP-MAP, requested style, brand roles, design principles, and specific anti-patterns to avoid. Unknown audience/brand facts stay labelled unknown. |
| 2. Tokens by defined mode | For each theme mode the project already uses or you explicitly approve: concrete semantic color values and CSS token blocks for backgrounds, surfaces, text, brand/action colors, borders, focus, status, overlays, and interaction states, with each role explained. One mode means one block; do not invent a Dark/Light pair. |
| 3. Token roles, names, and selectors | The token names/selectors the project uses or you approve, context-specific tokens, and any old-to-new mapping. Do not impose kit standard names. |
| 4. Non-color tokens | Only the dimensions this project has or you approve: font families, weights, sizes, line heights, fallbacks, spacing scale, control/icon sizes, radii, shadows/elevation, motion durations/easing, and reduced-motion behavior. Note font files/loading/licensing evidence or unknowns; mark unused dimensions not applicable. |
| 5. Theme mechanics | Only for modes the project defines or you approve: supported modes/default and existing selector, storage, switching, and anti-flash contracts, with real paths. Omit mechanisms the project does not have; describe required changes as pending implementation and do not add a second mechanism. |
| 6. Color and component usage | Foreground/background pairings, primary/secondary/destructive actions, inputs, navigation, tables, dialogs, badges, and relevant hover/active/focus/disabled/loading/empty/error/success states. State which components are not applicable. |
| 7. Layout and screen principles | Navigation, hierarchy, grouping, content widths, density, responsive breakpoints/behavior, and composition recommendations tied to key APP-MAP screens/tasks. Keep all existing destinations and features. |
| 8. Accessibility | Text/non-text contrast requirements, visible keyboard focus, labels, non-color state cues, target sizes suited to the platform, reflow/zoom, and reduced motion. These are requirements, not claims of conformance. |
| 9. Contrast pairs and verification | Foreground/background pairs, token coverage, actual check commands/results, failures/warnings, and remaining manual checks. Distinguish token checks from unverified rendered behavior. |
| 10. Compatibility and decisions | Evidence paths, requested vs proposed choices, approved decisions, unknowns, old-to-new token mapping if needed, affected files for later implementation, and migration risks. Do not duplicate APP-MAP's feature inventory. |

### Compatibility rules

- Reuse the existing semantic token names and theme selectors where possible; a custom visual identity normally changes values, not the token API. New roles need values in every mode the project defines for that role.
- Theme modes are not kit defaults. Use the modes already in the project's contract, or modes you explicitly choose and approve; record the decision. Approval must not silently add or remove modes.
- If the existing project uses a different token/theme system, document the mapping and any required migration for approval. Do not create a competing implementation or claim that unrecognized selectors/tokens were checked by the bundled tool.
- Keep exact requested brand colors as identity/accent values where possible. If they cannot provide accessible text/button pairings, propose separate accessible action shades or foregrounds and obtain approval instead of silently changing the request.
- Reuse the project's icon set and existing font assets where they fit the brief. Requested new fonts/assets remain pending until an authorized implementation supplies them; do not download/install them in this workflow.
- External suggestions (including `ui-ux-pro-max` results) never override your explicit choices or the project policy; present conflicts for a decision instead of adopting them silently.

### Verification boundary

Run the bundled tool only as evidence for the pairs in §9 and only when this project already uses the token names/selectors it understands (for its standard names and `[data-theme="dark"]` / `[data-theme="light"]` blocks):

```text
node docs/ui/tools/contrast-check.mjs docs/ui/DESIGN-SPEC.md
```

The tool reads CSS token blocks directly from the Markdown file and checks a fixed set of pairs; missing or unsupported values produce warnings that must not be mistaken for full coverage. Define §9 from this project's pairs and modes — do not shape project token names to fit the tool — and record checks for custom pairings or changed foreground roles separately. A passing exit code alone is not enough when warnings remain.

Do not copy any example or fixture's passing-contrast claim onto a new palette. Record only checks actually run against the new values. Contrast of rendered overlays, font loading, focus behavior, theme persistence, no-flash, responsiveness, and feature behavior remain **Not Verified** until tested in the implemented app.

## After the spec

Spec approval is not implementation approval. Review the written spec, then request `ui-workflow` separately. For a full redesign, continue with the planning phase in `docs/ui/UI-REDESIGN-SESSIONS.md`; its large-feature approval gate still applies.
