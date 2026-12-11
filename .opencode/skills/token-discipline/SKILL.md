---
name: token-discipline
description: Apply at the start of coding, debugging, refactoring, and code-review tasks. Keep repository exploration, edits, command output, verification, and retries focused and evidence-based.
---

# Token Discipline

Efficiency guardrails, not permission to skip necessary evidence or verification. The user's scope, repository instructions (`AGENTS.md`), and safety constraints come first. Load this skill before reading source code. This is the single source of truth for the Loop Guard; other skills refer to it and do not redefine its limits.

## Search and read

1. Search for the symbol, route, error text, test, or config (`rg`, `grep`, IDE search) before opening files.
2. If the project has a codebase guide skill (normally `codebase-guide`), load it once, and only for tasks that read or change code; skip it for commits, handoffs, and trivial edits. Follow its pointers on when to read specialized skills or references. Treat it as navigation, not proof: if it conflicts with code you read, trust the code and report the drift so the guide can be updated. Do not assume it exists.
3. Read the smallest useful ranges. Read a whole file when it is short or when editing it requires full context.
4. Skip lockfiles, build output, dependency folders (`node_modules`, `vendor`, `.venv`), minified/generated files, binaries, and large fixtures unless directly relevant.
5. Never read or print `.env` contents, credentials, private keys, or tokens. If config structure matters, inspect only non-secret keys and redact values.
6. Do not re-read unchanged files or repeat a search without new evidence or a changed hypothesis. Avoid more than two near-identical searches/reads.
7. Stop exploring once the implementation, callers, and verification path are understood. Expand only when evidence is incomplete or the blast radius is broader.

## Editing

8. Make the smallest targeted change; prefer a focused patch over a rewrite. Match nearby conventions.
9. No drive-by refactors, renames, or dependency upgrades. Add a dependency only after explaining the need and getting approval.
10. Stay inside the user's scope. Ask before expanding into unrelated files or behavior.
11. Write or change multi-line text files with the edit/write tools, not with shell heredocs, redirects, or `-replace` (PowerShell quoting and default encodings often corrupt them). Keep the file's existing encoding and line endings, and check `git diff` afterwards.

## Commands and verification

12. In PowerShell 5.1, do not use `&&` or `||`, and do not chain dependent steps with `;` (it continues after a failure). Run commands one at a time and check the result (`$LASTEXITCODE` for native programs) before continuing, especially commit before push.
13. Discover test/build/lint commands from manifests, scripts, `Makefile`, CI config, `AGENTS.md`, or docs. Never invent commands.
14. Run the narrowest relevant check first; broaden only when the changed surface or risk requires it.
15. Keep output small: the relevant error and a short tail, not full logs.
16. Do not start long-running servers, watch modes, or interactive processes unless asked. If a command hangs, stop it once, report, and do not poll.
17. Never run destructive commands or modify production data without explicit approval.

## Reasoning and reporting

18. Keep plans concise and separate facts from hypotheses. Think carefully for architecture, root cause, security, or data integrity; stay brief for mechanical edits. Do not re-derive decisions already in an approved plan or handoff note unless new evidence contradicts them.
19. In long tasks, write a compact state note at a checkpoint: goal, done, key decisions, next step.
20. Final report: what changed, files touched, checks run with results, remaining limits. Never claim a check passed if it was not run.

## Loop Guard

Prevents unproductive retries. It never prohibits verifying after a fix.

**Definitions**

- A **fix attempt** is one materially different code/config change followed by the relevant check. The initial reproduction or diagnostic run is not a fix attempt.
- Re-running the same check after a meaningful change is expected, not a retry.
- Re-running with no change in code, input, or diagnosis is an unjustified retry.

**Limit:** at most **3 fix attempts per distinct problem**.

**Stop signals** (stop when any applies)

- Three materially different fix attempts failed for the same problem.
- You are reverting and reapplying the same edit (A → B → A) without new evidence.
- The same lines are edited repeatedly without a clearer diagnosis.
- The diff keeps growing while the failure and evidence stay the same.
- A needed decision, permission, environment, or external dependency is unavailable.

**When a stop signal fires**

1. Stop changing code. Do not hide the failure by deleting tests, weakening types/lint, swallowing exceptions, or disabling checks.
2. If the `handoff` skill is available and another session/model can usefully continue, use its WRITE mode. Otherwise report: goal, attempts and results, best unverified hypothesis, and the exact information or decision needed.
3. Wait for the user or the next model. Do not continue with speculative variations.
