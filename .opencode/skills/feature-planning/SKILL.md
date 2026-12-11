---
name: feature-planning
description: Use before implementing a large, cross-cutting, risky, or ambiguous feature, including work spanning more than three files, a new module, data model/API/schema changes, or multi-screen UI flows. Produces a concise plan and waits for explicit approval.
---

# Feature Planning

Follow `token-discipline`. This skill creates or updates a plan only. Do not implement the feature, install dependencies, or change production code before the user explicitly approves the plan.

## When to use

Use this skill before coding when one or more applies:

- The likely change touches more than 3 files.
- It adds a module or substantial subsystem.
- It changes a data model, database schema, API contract, or shared interface.
- It spans multiple screens or a multi-step user flow.
- Requirements, acceptance criteria, or important constraints are ambiguous.
- The change has meaningful security, data-integrity, migration, or compatibility risk.

A small, low-risk change touching at most 3 files can go directly through `feature-workflow`.

For a UI redesign, `ui-workflow` section B gives the task template and saves the plan as `docs/plans/ui-redesign.md`.

## Steps

1. **Define the request.** Summarize the goal, measurable done-criteria, and out-of-scope items in 5 lines or fewer. Ask one focused question only if the missing answer changes the design, safety, or scope. Otherwise state a reasonable assumption.
2. **Explore the existing project.** Find the closest existing feature and inspect relevant conventions, interfaces, tests, and configuration. Use the project's codebase guide (normally `codebase-guide`) if present, per `token-discipline`. Keep exploration focused; around 10 relevant file reads is a guideline, not a reason to omit necessary evidence.
3. **Consider options.** Present at most 2 viable approaches with a concise trade-off, then recommend one. Skip the comparison if there is only one sensible approach.
4. **Describe the design.** Cover only applicable items: data model/schema and migration or compatibility impact; public interfaces and API signatures; UI flow and empty/loading/error states; validation, authorization, error handling, performance, and security.
5. **Create ordered tasks.** Use at most 8 tasks. Each task must identify the files or components likely to change and a concrete verification method. Discover test/build commands from the repository; do not invent them.
6. **Record risks and open questions.** List up to 5 material risks or unresolved decisions. Do not pad the list with generic concerns.
7. **Save the plan.** Use the repository's existing plan/spec directory if one exists; otherwise use `docs/plans/<feature-name>.md`. Keep the plan to about 60 lines or fewer. Do not overwrite an unrelated existing plan; inspect a matching plan and update it only when the user is continuing that same feature. Write the plan in English unless the user explicitly asks for Indonesian.
8. **Mark it as draft.** Set `Status: draft` until the user approves. Do not treat silence or a request to “show the plan” as approval.
9. **Stop and wait.** Report the plan path, summarize the goal/design/tasks/risks briefly, and ask the user to approve or request changes. Do not start implementation in this skill.

## Plan template

```markdown
# <Feature name>
Status: draft

## Goal and done-criteria
## Out of scope
## Chosen design
## Alternatives considered
## Interfaces and data changes
## Tasks
- [ ] 1. <task> — files: ... — verify: ...
- [ ] 2. ...
## Risks and open questions
```

## After approval

When the user explicitly approves the plan:

1. Update `Status: approved` in the plan file. (If the user instead starts `feature-workflow` and states the approval there, `feature-workflow` sets this status itself.)
2. Hand implementation to `feature-workflow`.
3. `feature-workflow` must follow the approved tasks in order and mark a task complete only after its verification passes.
4. If a material scope or design change becomes necessary, pause, update the plan, explain the deviation, and obtain approval before proceeding.

## Never

- Write feature/production code or install dependencies.
- Change files other than the plan file.
- Create vague tasks such as “implement backend” without concrete scope and verification.
- Produce an unnecessarily long plan or restart planning from scratch for a small adjustment to an already-approved plan.
