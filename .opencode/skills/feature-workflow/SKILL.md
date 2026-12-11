---
name: feature-workflow
description: Use when adding or extending a feature, endpoint, UI component, command, or configuration option. Implements small low-risk changes directly and routes larger or ambiguous work through an approved feature plan.
---

# Feature Workflow

Follow `token-discipline` throughout. This workflow is for feature work, not independent bug reports.

## 1. Select the right path before editing

Use `feature-planning` first, and wait for explicit approval, if any of these apply:

- The likely change touches more than 3 files.
- It adds a module or substantial subsystem.
- It changes a data model, database schema, API contract, or shared interface.
- It spans multiple screens or a multi-step UI flow.
- Requirements or acceptance criteria are materially ambiguous.
- It carries meaningful security, data-integrity, migration, or compatibility risk.

For a low-risk change touching at most 3 files, continue with this workflow using a brief plan. Do not force a planning phase for a genuinely small change.

If a matching plan already exists, read it. Follow it only if its scope matches the request and it is approved:

- `Status: approved` in the file means approved.
- If the file says `Status: draft` but the user's current message explicitly states the plan is approved (for example, "The plan is approved. Use feature-workflow to implement it."), set `Status: approved` in the plan file yourself, then proceed. This is the only edit allowed before implementation starts.
- Silence, a request to "show the plan", or feedback on the plan is not approval. If the plan is still `draft` and no approval was stated, stop and ask.

If `feature-planning` is unavailable for work that requires it, present the concise plan and wait for approval rather than bypassing the gate.

## 2. Define and inspect

1. Restate the input, expected behavior, output, and out-of-scope items in 3 lines or fewer. Ask one focused question only if the missing detail blocks safe implementation; otherwise state an assumption.
2. Write concrete done-criteria before coding (tests, commands, or reproducible manual checks).
3. Search for the closest existing feature, related routes/components, shared helpers, types, registrations, callers, and tests. Use the project's codebase guide (normally `codebase-guide`) if present, per `token-discipline`.
4. Reuse existing helpers, components, utilities, constants, types, and project conventions before creating new ones.
5. **Re-evaluate the path now that you have inspected the code.** If the real change turns out to touch more than 3 files, add a module, change a shared interface/schema/API contract, or carry the risks listed in section 1, stop before editing and switch to `feature-planning`. Say why the estimate changed.
6. For a small change that stays on this path, keep the implementation plan to 10 lines or fewer: files, reuse, pattern, and verification.

## 3. Implement in small slices

1. Work in a safe order: core behavior, wiring/registration, then edge cases and UI states. If scope grows past the section 1 thresholds mid-implementation, pause, keep the working tree as is, and switch to `feature-planning` instead of continuing.
2. Make focused edits and preserve existing contracts unless the approved requirement says to change them.
3. Validate inputs at trust boundaries. Preserve authentication, authorization, privacy, and data-integrity controls.
4. Do not hardcode secrets or bypass the repository's configuration mechanism.
5. Do not add a dependency without explaining the need and obtaining approval.
6. Add or update tests following the nearest existing test style. Cover the happy path and the most important edge cases when a test framework exists.
7. Do not edit generated files when the source can be changed and regenerated. Explain the regeneration step if relevant.
8. Update only the documentation or changelog the repository normally maintains for this kind of change.
9. If the change touches UI (screens, components, styles, themes), also follow `ui-workflow` and keep `docs/ui/APP-MAP.md` current.

## 4. Verify incrementally

1. Discover test, typecheck, lint, and build commands from the repository. Do not guess commands.
2. Run the narrowest relevant check after each meaningful implementation slice.
3. Run broader checks only when the changed surface, shared contract, or risk warrants them.
4. Do not claim verification that was not performed. If a check cannot run, explain why and provide a useful manual check when possible.

## 5. When verification fails

Use this path when the failure is likely caused by the feature just implemented. Start from your own diff rather than launching a repository-wide bug hunt.

1. Read `git diff --stat`, then inspect only the changed lines/files relevant to the failure. Do not discard, stash, reset, or revert work to create a clean comparison.
2. Classify the failure:
   - **A — New-code defect:** incorrect logic, typo, missing wiring/registration, wrong type, or import.
   - **B — Contract regression:** the change broke an existing caller, signature, behavior, shared state, or configuration contract.
   - **C — Outdated expectation:** the test expectation conflicts with an intentional behavior specified by the user or approved plan.
   - **D — Unrelated/pre-existing:** the failure does not involve the changed code or feature contract.
3. Respond by class:
   - **A:** correct the new code.
   - **B:** preserve the old contract where possible; change callers only when the contract change is intended and in scope. Search for affected callers before editing them.
   - **C:** update the test only when the requirement or approved plan clearly changes the expected behavior. Explain the change.
   - **D:** do not fix it as part of this feature. Record it, tell the user, and offer to handle it with `bugfix-workflow` as a separate task. Continue only if the feature can be safely verified independently.
4. Re-run the same failing check after a meaningful fix. This is expected verification, not an unchanged retry.
5. Apply the `token-discipline` Loop Guard (limits, stop signals, and stop procedure are defined there). Record each fix attempt briefly: `Attempt N — class: ... — change: ... — result: ...`.
6. When the Loop Guard fires, stop and follow its stop procedure (`handoff` WRITE if available).
7. If a fix requires files or behavior outside the approved scope, pause and ask before expanding the change.
8. If an approved plan exists, tick a task only after its verification passes. Add a short fix note when the task required a correction.

## 6. Report

- **Added/changed:** one-line summary of the feature.
- **Files:** created and changed paths.
- **Try it:** how to use or exercise the feature.
- **Verified:** exact checks run and results; state what was not run.
- **Codebase guide:** only if the project has one. Write `unchanged`, or `may need an update` with the affected area when the feature changed structure, modules, schema, public contracts, conventions, or documented commands, so the update workflow can be run. Omit this line when there is no guide.
- **UI map:** only if the change touched UI and the project has `docs/ui/APP-MAP.md`. Write `unchanged` or what was updated.
- **Follow-ups:** known gaps or risks, if any.

## Never

- Bypass the planning/approval gate for large or cross-cutting work.
- Expand scope or perform speculative refactors.
- Weaken tests, lint, type strictness, authentication, or authorization to make a check pass.
- Commit, push, deploy, or alter Git history unless the user explicitly asks for that specific action.
