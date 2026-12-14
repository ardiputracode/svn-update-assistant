# RULES — Non-negotiable (stated once)

## Honesty
1. Never fabricate screenshots, test results, or interactions. Never claim a screenshot was inspected if you could not view it.
2. A feature is **Verified** only after an actual test of its behavior. "Component exists / button visible / code compiles / page renders" is not verification.
3. Report limitations honestly (missing deps, no auth, no test data, no vision). If something was not tested, status = Not Verified.
4. Separate pre-existing defects from regressions you introduced.

## Preservation
5. Preserved: all features, workflows, routes/destinations, event handlers, API contracts, data structures, DB schema, validation, permissions, error handling, persistence.
6. May change: DOM structure, layout, component hierarchy, element positions, navigation *presentation* (sidebar/topbar/tabs), grouping, visuals.
   Rule of thumb: the UI structure may change; routes, destinations and behavior may not. A moved button keeps its handler, validation, confirmation and API call.
7. Never replace working functionality with a static mockup. No button that looks alive but does nothing.
8. Keep existing UI copy; do not translate or rewrite it unless a label must change for a layout reason (then log it in APP-MAP §10). New visible text follows the project's language rule (AGENTS.md §1: English).

## Safety
9. Work on branch `ui-redesign` (creating it is deemed requested, AGENTS.md §10). Do not commit/push unless asked. Never reset, discard, or overwrite uncommitted work or unrelated files.
10. No production data or secrets in tests. Use mocks/isolated data. Never print credentials.
11. Backend/API/schema changes only if unavoidable: explain why and the impact first.

## Dependencies
12. Reuse what the project has. No new runtime dependency without justification (why, what it does, why existing ones are insufficient, risk). Dev-only tooling (e.g. Playwright, axe-core) is allowed; keep scripts in `.ui-review/` and add `.ui-review/` to `.gitignore` without overwriting existing rules.

## Decision conflicts — which rule wins
- Visual polish vs. critical defect: max **3 visual iterations per screen**. After that, log remaining cosmetic issues. But *critical* defects (broken feature, console error, horizontal overflow, unreadable text, contrast failure on core text) must be fixed — if they cannot be, final status is PARTIALLY COMPLETED, not silent stop.
- Redesign freedom vs. preservation: preservation wins.
- Ask vs. assume: ask when a missing decision changes behavior, data, or scope; otherwise state the assumption and record it in APP-MAP §10.

## Definition of Done (measurable)
- [ ] Build passes; existing tests no worse than baseline.
- [ ] 0 new console errors; 0 horizontal overflow on all tested screens.
- [ ] Contrast script passes for every token pair in DESIGN-SPEC §9.
- [ ] Every feature ID is Verified, or listed with reason as Not Verified / pre-existing defect.
- [ ] Every theme mode the project defines works; persistence and no-flash verified where the project defines them.
- [ ] `docs/ui/APP-MAP.md` updated to the final state.

Status: **COMPLETED** (all above) / **PARTIALLY COMPLETED** (some open, listed) / **BLOCKED** (critical limitation).
