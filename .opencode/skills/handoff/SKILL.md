---
name: handoff
description: Use when the user asks to transfer work to another model/session, or when the Loop Guard requires work to stop. WRITE creates a concise .opencode/handoff.md; READ resumes from that note without unnecessary re-exploration.
---

# Handoff

Follow `token-discipline`. This skill has two modes. Use only the mode requested or required by the current situation.

## Mode 1: WRITE — prepare the handoff

### Trigger

Use WRITE when the user asks for a handoff/model switch, or when a `token-discipline` Loop Guard stop signal requires work to pause and another model/session can usefully continue.

### Steps

1. Stop feature/bug-fix edits. Do not revert, stash, reset, clean, or otherwise alter the working tree to make it look tidy.
2. Run `git status --short` and `git diff --stat` once if the current directory is a Git repository and the commands are safe/available. If not, record that the Git state could not be collected.
3. Inspect only the relevant diff or error details needed to describe the current state. Do not paste large logs or code.
4. Create or update `.opencode/handoff.md` (about 50 lines or fewer). Create the `.opencode` directory if it does not exist. Preserve useful prior history when updating an existing note; do not erase failed attempts.
5. Redact secrets and credential-bearing values from errors, paths, URLs, logs, and examples. Never include `.env` contents, tokens, private keys, or passwords.
6. Use this template, omitting sections that genuinely do not apply. Write the note in English unless the user explicitly asks for Indonesian:

```markdown
# Handoff
Status: open
Skill in use: <feature-workflow | bugfix-workflow | project-qa | other>
Plan file: <path or none>

## Goal and done-criteria
## User decisions and constraints
## Done so far
## Files changed
- <path> — <what changed; mark uncertain/experimental work>
## Current state or failure
- Check: <exact command, if safe to record>
- Result/error: <concise, redacted summary>
- Failure class: <A/B/C/D or unknown>
## Attempts
1. <change/check/result>
2. <change/check/result>
## Unverified hypothesis
## Next recommended step
## Do not touch / pending approval
```

7. Tell the user where the note is, summarize the current state, and explain how the next session can continue.

## Mode 2: READ — resume from the handoff

### Steps

1. Read `.opencode/handoff.md` and the referenced plan file, if present. If the note is missing or unreadable, say so and ask whether to reconstruct the state; do not pretend it was read.
2. **Check the recorded status before resuming.** If it is `Status: resolved`, summarize the recorded outcome and do not resume implementation unless the user's current message explicitly asks to reopen or continue the work. If the status is missing or unrecognized, report that uncertainty and ask whether to continue; do not assume approval or an open task.
3. For an open handoff, check `git status --short` and `git diff --stat` once when in a Git repository. Compare the current state with the note and identify any differences.
4. Do not re-explore the whole codebase by default. Re-open only files needed to validate stale, missing, or contradictory information.
5. Treat earlier hypotheses as unverified. If a recorded failing check is safe, relevant, and not long-running/destructive, run it once to confirm the current state. Do not repeat an attempt already listed in the note without a material new change or new evidence.
6. Review prior edits before continuing. Keep edits that fit the user's request and approved plan. If an edit appears unsafe or out of scope, explain the concern and ask before reverting it. Never run `git reset`, `git checkout`, `git stash`, or cleanup commands on your own.
7. Continue with the skill named in the note, respecting its approval gates and the `token-discipline` Loop Guard. A handoff note is context, not authorization to resume work that the user has not asked to reopen.
8. When work is completed or must stop again, update the note with the new state and set `Status: resolved` or `Status: open` as appropriate. Preserve the attempt history honestly.

## Never

- Commit the handoff note. It is temporary working context; suggest adding `.opencode/handoff.md` to `.gitignore`.
- Rewrite failed attempts to make progress look better.
- Include secrets or long raw logs.
- Reset, stash, clean, or silently revert the user's working tree.
- Treat a handoff note as user approval for a pending design, destructive action, dependency install, commit, push, or deployment.
