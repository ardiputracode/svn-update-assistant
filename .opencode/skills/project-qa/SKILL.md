---
name: project-qa
description: Use when the user asks how the current repository works, where code lives, why it behaves a certain way, or what a change would affect, without requesting edits. Read-only and evidence-based.
---

# Project Q&A

Follow `token-discipline`. This skill is strictly read-only: answer from repository evidence and change nothing.

## Rules

1. **Read-only.** Do not edit or create files, install packages, generate artifacts, or run commands that change repository or external state. Read-only commands such as search, `git status`, `git log`, `git blame`, and `git diff --stat` are allowed when relevant.
2. **Locate efficiently.** If the project has a codebase guide (normally `codebase-guide`), load it once, per `token-discipline`. Search for the named symbol, route, string, or behavior, then read the smallest useful ranges. A guideline of about 8 relevant files per question is sufficient for most tasks, but expand when the evidence genuinely requires it.
3. **Use project evidence first.** Do not explain what a framework or library usually does when the repository's implementation can be inspected. Check the actual entry point, callers, configuration, and tests relevant to the question.
4. **Cite evidence precisely.** Support repository-specific claims with `path/to/file:line` references or exact function/type names. Obtain line numbers from the current file; do not invent them. If line numbers are unavailable, cite the file and symbol.
5. **Separate fact from inference.** Label what is directly visible in code separately from a likely explanation or inferred runtime behavior. Do not present an assumption as a fact.
6. **If not found, say so.** State the paths, symbols, or patterns searched and what remains unknown. Never fill gaps with invented project details.
7. **Answer directly.** Start with the answer in 1–3 sentences, then give concise evidence. For flows, show the sequence (for example: route → handler → service → storage). Quote only short code excerpts when they materially clarify the answer.
8. **Handle ambiguity proportionately.** Answer the most likely interpretation and state the assumption if useful. Ask one focused question only when no reliable answer is possible without it.
9. **For “why is it written this way?”** Check nearby comments, tests, README/docs, and relevant Git history when available. Say whether the reason is documented; label any additional explanation as inference.
10. **For change impact questions,** search direct callers/usages and relevant tests, configuration, and documentation. Report direct dependencies and realistic risks; do not modify them.
11. **Stop when evidence is sufficient.** Do not continue exploring merely to make the answer longer. If the answer remains uncertain, explain the uncertainty and the next useful check.

## Never

- Modify files to test a theory.
- Paste entire files or long code blocks.
- Claim a command, test, or runtime behavior was verified when it was not.
- Expose secrets, credentials, `.env` values, or private user data.

If the user asks you to make a change after the explanation, switch to the appropriate planning, feature, or bug-fix workflow.
