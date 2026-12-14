# Project Coding Guidelines

These instructions apply to coding agents that create, modify, or refactor code in this project, including OpenCode and Claude Code. Follow the project's existing architecture and conventions. The actual code is the primary source of truth.

## 1. Language Conventions

1. **Function, variable, class, module, and parameter names:** use clear, descriptive English.
2. **Comments inside source code:** MUST be written in short, clear, natural English.
3. **File, class, and function documentation in source code:** write in English; keep identifiers and technical terms in English.
4. **Error messages and logs:** use English consistently.
5. **All user-visible application text:** MUST be English (including buttons, labels, menus, placeholders, tooltips, dialogs, notifications, validation messages, status text, onboarding, installer, and help text).
6. **All other written output:** plans (`docs/plans/`), handoff notes, changelog entries, commit messages (subject and body), and project documents MUST be written in English, unless the user explicitly asks for Indonesian in that request.

> The code examples in sections 2 and 3 contain English comments on purpose: they show the required comment language.

### User-facing text exceptions

- Do not translate user data, product names, file names, external content, or official terms.
- Follow the project's localization rules when they are explicitly defined.
- Do not change UI outside the scope of the task just to translate text.

## 2. Mandatory File Header Comments (MANDATORY)

**Whenever you create a new source code file, you MUST add an explanatory comment at the top of the file.** The rule also applies to existing project source files that you edit or refactor: if the file has no adequate header, add one; if it already has one, review it and update it so it is accurate.

The header must answer:

- **Purpose:** why does this file exist?
- **Responsibility:** which feature, process, or component does this file handle?
- **Flow / important integration (if relevant):** what are the main dependencies, important inputs/outputs, or side effects?

Requirements:

- Write it **in English**, using the valid comment format for the file's programming language.
- Keep it concise (usually **2–6 lines of explanation**); add detail only when needed.
- Place it as close to the start of the file as possible, **after** a shebang, encoding declaration, copyright/license header, or any special directive that must come first (for example `#Requires`). Do not break the syntax or the mandatory ordering of that language.
- Describe the **actual behavior of the code**, not plans or claims that are not implemented.
- Do not write generic headers such as "Utility file" without describing the concrete responsibility.
- Do not duplicate headers. Update an old header when the file's function changes.
- **Exceptions:** do not insert comments into formats that do not support comments (for example standard JSON), generated/minified code, vendor files, or third-party files. If needed, put the explanation in separate documentation.

### Required example: JavaScript / TypeScript

```javascript
/**
 * Purpose: Managing file synchronization from the source directory to the destination.
 * Responsibility: Validating paths, determining changes, and verifying copy results.
 * Side effects: Creating or updating files in the destination directory.
 */
```

### Required example: PowerShell

```powershell
<#
Purpose: Running the directory synchronization process based on user configuration.
Responsibility: Validating paths, starting the copy, and recording verification results.
Side effects: Changing the contents of the destination directory and generating a log file.
#>
```

## 3. Function, Method, and Logic Comments

### Function documentation

- You MUST document **new or changed** functions/methods that have nontrivial logic, take important parameters, are used by other modules, or have side effects.
- Explain the **purpose/use**, important parameters, the return value (if any), and relevant side effects or error behavior.
- Use the idiomatic documentation format of the language, for example JSDoc, Python docstrings, PowerShell comment-based help, or XML documentation.
- Explanation language: **English**. Identifiers (`sourcePath`, `destinationPath`, `Promise`, `SHA-256`, and so on) stay **English**.
- Very simple functions (for example a one-line getter) do not need long comments when the name makes the intent clear.

### Comments inside code

- Add a comment before **important or non-obvious logic blocks**: security validation, multi-step processes, data processing, algorithm decisions, fallbacks, error handling, cleanup, or external integrations.
- Prefer explaining the **reason and context (why)** over repeating obvious syntax (what).
- Do not comment every line or write repetitive comments.
- When you change logic, **update or remove** comments that no longer match.

### Example: function and inline comments (JavaScript)

```javascript
/**
 * Copying changed files and verifying the integrity of the results.
 * @param {string} sourcePath - Source directory path.
 * @param {string} destinationPath - Destination directory path.
 * @returns {Promise<void>} Resolves after verification succeeds.
 * @throws {Error} If copying or verification fails.
 */
async function syncChangedFiles(sourcePath, destinationPath) {
  // Validate paths before the write operation to prevent an unsafe destination.
  validatePaths(sourcePath, destinationPath);

  // Avoid re-copying if the file contents are already identical.
  const changes = await findChangedFiles(sourcePath, destinationPath);
  await copyFiles(changes);

  // Make sure the file at the destination matches the source after the copy process.
  await verifyHashes(changes);
}
```

## 4. Modularity and Maintainability

1. **Single Responsibility:** aim for one main responsibility per function/class/module; split only when it genuinely improves clarity.
2. **Separation of Concerns:** separate UI, business logic, data access, configuration, and external integrations where relevant.
3. **Low Coupling, High Cohesion:** minimize hidden dependencies and global state; put related code in the appropriate module.
4. **DRY, with judgment:** reuse existing functions/helpers; extract real duplication, do not create unnecessary abstractions.
5. **Readability:** prefer descriptive names, simple flow, and structure other developers can follow.
6. **Clear Contracts:** make inputs, outputs, side effects, and failure modes easy to understand; keep existing APIs stable.
7. **Testability:** separate core logic from I/O when it helps testing; add or update tests when behavior changes.
8. **Safe Refactoring:** avoid changes unrelated to the request and do not break behavior that already works.
9. **Accurate Documentation:** keep comments/headers in sync with the real implementation, not only with old documentation.
10. **Avoid Overengineering:** do not split every function into its own file without a reason; choose the simplest solution that stays maintainable.

## 5. Mandatory Review Before Finishing

Before reporting the work as done, check the source files you **created or changed**:

- [ ] There is an **explanatory header at the top** of every file that can hold comments; the header describes the actual purpose and responsibility.
- [ ] Relevant functions/methods have **English** documentation with parameters, output, and side effects as needed.
- [ ] Nontrivial logic blocks have **English** explanatory comments, without excessive commenting.
- [ ] Identifier names, error messages, logs, and user-visible application text use **English** according to the rules.
- [ ] The structure is modular and maintainable without overengineering.
- [ ] Outdated or incorrect old comments were fixed or removed.
- [ ] Relevant tests/checks were run when available; report verification limits honestly.

**Do not consider a task done just because the code runs: the required file headers and comments are part of the deliverable.**

## 6. Workflow Skills and Rule Priority

This project uses nine workflow skills: `token-discipline`, `project-qa`, `feature-planning`, `feature-workflow`, `bugfix-workflow`, `handoff`, `git-commit-push`, `design-spec`, and `ui-workflow`. Sections 6–10 govern how to use them.

- **Sections 1–5 apply in every workflow** and win over any skill or rule in sections 6–10, unless the user explicitly says otherwise.
- File headers, function documentation, and comments (sections 2–3) in files that are actually created or changed are part of the deliverable, not scope creep. Do not touch other files just to add headers or comments. When editing a source file, read the top of the file so the header can be checked.
- The section 5 review must be run by `feature-workflow` and `bugfix-workflow` before reporting done, and its result goes into the final report. `project-qa` is read-only and changes no files. `git-commit-push` does not edit source code: if a file about to be committed violates sections 2–3, report it and ask first; do not edit or commit silently.
- The modularity principles (section 4) apply to code that is created or changed; do not refactor unrelated code.
- If a skill is not available in this session, still follow sections 7–10.

### Choosing a skill

| Task | Skill |
|---|---|
| Question about how the project works (no edits) | `project-qa` |
| Large, cross-module, risky, or unclear feature (thresholds are in the skill) | `feature-planning`, then wait for approval |
| Small low-risk feature, or implementing an approved plan | `feature-workflow` |
| Create/update a design spec from APP-MAP and requested style, colors, fonts, or references (documentation only; approve before writing) | `design-spec` |
| Changing the look: redesign, theme, layout, CSS, UI components (large redesign: `feature-planning` first) | `ui-workflow` |
| Bug, error, crash, failing test | `bugfix-workflow` |
| Switching model/session or resuming work | `handoff` (WRITE / READ) |
| Changelog, commit, push, only when explicitly requested | `git-commit-push` (not shown in the skill list; load by ID) |

Creating or updating project-knowledge skills (`codebase-guide` and similar) is done with the prompts `TASK_Analyze_Codebase_and_Generate_SKILL_v5_7.md` or `TASK_Update_Existing_Skills_from_Code_Changes_v5_7.md` from the `tasks/` folder of the skills kit repository (these files are not in this project). They run only on the user's explicit request, in a separate session (never combined with `ui-workflow` or other work). The creation prompt stops at its Phase 3.5 approval gate and writes no skill file before the user approves the proposed inventory. They are not skills.

## 7. Exploration and Execution Efficiency

The full version is in the `token-discipline` skill.

- Search first (`rg`/grep) before opening files. Read small ranges. Do not re-read unchanged files or repeat searches without new evidence.
- Never read or print `.env`, credentials, keys, or tokens.
- If the project has a `codebase-guide` skill, load it once before exploring code for tasks that need project knowledge, then follow its guidance about specialized skills or references. Do not load it for commits, handoffs, or trivial edits. If its content contradicts the code you read, the code is right: report the drift and suggest running the update-skill workflow.
- Make the smallest change that solves the problem. No incidental refactors, no new dependencies without approval, no scope expansion without asking.
- Find test/build/lint commands in the repo (manifest, scripts, Makefile, CI); do not invent commands. Run the narrowest check first and limit output.
- No long-running servers or watch mode unless requested. No destructive commands, deployments, or production data changes without explicit approval.
- Do not claim a check passed if it was not run.

## 8. Loop Guard

- At most 3 substantially different fix attempts per problem. Re-running a check after a real change is fine; repeating without a change is not. Fixing a header or comment is not a fix attempt.
- Stop when: 3 attempts fail, the same edit is flip-flopped (A → B → A), the diff grows without progress, or a required decision/permission is missing.
- When stopping: make no further code changes, do not delete or weaken tests to make them pass, then use the `handoff` skill (WRITE) or report the goal, attempts, hypotheses, and what is needed.

## 9. Git

- Do only the Git actions the user requested: "commit" is not permission to push, and "update the changelog" is not permission to commit. Edit the changelog only when asked or required by project policy.
- Do not run `git add .` or `git add -A`. Do not force-push, amend, rebase, or reset unless explicitly asked.
- Do not stage `.opencode/handoff.md`.
- Write commit messages in English with a subject and a body (a change summary plus `Added:`, `Fixed:`, `Improved:` bullets taken from the staged diff), unless the change is trivial or the user explicitly asks for Indonesian.

## 10. UI Work Rules

Applies to every UI, CSS, or layout change, including redesigns through the `ui-workflow` skill (supporting files are in `docs/ui/`). Sections 1–5 still win if they conflict with this section.

- Before **any UI/CSS/layout change**, read `docs/ui/APP-MAP.md` and `docs/ui/DESIGN-SPEC.md`. If `APP-MAP.md` does not exist yet (only `APP-MAP.template.md`), fill it from the actual code before changing the UI.
- For a missing or custom design spec, use `design-spec` after APP-MAP is current. The kit ships no starter `DESIGN-SPEC.md`, so its absence on a fresh install is expected until `design-spec` creates it in this project. It reads APP-MAP, proposes the design and exact file changes, and waits for explicit approval before writing only `docs/ui/DESIGN-SPEC.md` (see `docs/ui/CREATE-DESIGN-SPEC.md`). This documentation-only step does not authorize UI changes or trigger redesign branch/build/rendered-QA requirements; implementation still follows the normal approval and verification rules.
- Use the existing design tokens (CSS variables). Do not hardcode colors and do not add a second theme mechanism.
- When `ui-ux-pro-max` is installed, consult it as research input only when the user asks for research/references or a concrete need cannot be answered from APP-MAP, the project spec/code, and the user's direction. It is never authority: existing project facts, `DESIGN-SPEC.md`, and the user's explicit choices win, and only user-adopted suggestions are translated into the project's existing token names/selectors and defined theme modes and contrast-checked. Research must never introduce kit-default token names, theme modes, fonts, or values, and `--persist`/`--tokens`/`--preview` must never create a second token source. Its search script needs Python 3; never install software for it - if missing, note it and continue. Keep queries generic (no secrets, private data, or local paths).
- Follow the conventions in APP-MAP §8 for new screens/components.
- Do not break any feature in APP-MAP §5. If you add, move, or remove a feature/screen, update APP-MAP in the same change.
- A new runtime dependency needs justification (reason, function, why existing ones are not enough, risk) and approval per section 7. Dev dependencies for QA (Playwright, axe-core) are considered approved when the user asks for a redesign through `ui-workflow`.
- After the change: run the build, check every visual mode this project defines, then add one line to APP-MAP §11 (change log).
- A large redesign is a large feature: start with `feature-planning`, work one task or phase per session, and use `handoff` when switching sessions or models.

### UI text and language

- Keep existing UI text as it is; do not translate or rewrite it just because of the redesign (per the exception in section 1). If a label must change for layout reasons, record it in APP-MAP §10.
- **New** UI text must be English (section 1.5), even if the existing text on that screen uses another language.

### Git during a redesign

- Do the redesign on a new branch (`ui-redesign`); creating this branch is considered requested when the user asks for a redesign through `ui-workflow`. Commits and pushes still happen only when explicitly requested (section 9).
- Put the `.ui-review/` folder (QA scripts and screenshots) in `.gitignore` without overwriting existing rules.

### Code and documentation

- Source files created or changed during the redesign still require headers, function documentation, and comments per sections 2–3, and the section 5 review before reporting done.
- Kit documentation files (`docs/ui/*.md`) do not need code headers.
- The section 8 Loop Guard applies. The visual iteration limit (max 3 per screen, except critical defects) follows `docs/ui/RULES.md`.
