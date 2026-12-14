# UI Redesign: one session per phase

Step-by-step guide for redesigning a whole app with the `ui-workflow` skill. For a single small UI change you do not need this: see "UI change or redesign" in the skills package README.

## Before you start

1. The nine skills are installed (project-level `.opencode/skills/` or global), and a new OpenCode session was started so the skill list is refreshed.
2. `docs/ui/` is copied into your project from `project-template/docs/ui/`.
3. The project's `AGENTS.md` is `templates/AGENTS.project.md` (or merged with your own).
4. Commit your own work first if you want a clean checkpoint. The agent creates the `ui-redesign` branch; it must leave uncommitted work alone and must not stash, reset, or clean the working tree. If the project is not a Git repository, make a backup copy before starting.

## The sequence

Local or small-context models lose the rules in a long session, so a redesign is split into short sessions. Persistent memory between sessions is the files, not the chat: `docs/ui/APP-MAP.md` (what the UI contains, status per screen), `docs/plans/ui-redesign.md` (tasks with checkboxes) and, if a session stopped mid-task, `.opencode/handoff.md`. Start every session in **Build** mode from the repository root.

Optional before Session 1: create `codebase-guide` with the Create prompt (see "Keeping codebase-guide current" in the skills package README). Optional after the last session: run the Update prompt in its own session.

**Session 1 — Inspect (APP-MAP, no UI code changes)**

```text
Use the ui-workflow skill, section C: create docs/ui/APP-MAP.md from the code. Do not change UI code.
```

Before continuing, check APP-MAP §5 (feature list) yourself. Missing features here mean missing regression tests later. Ask the agent to add anything it missed.

**Separate session — Design spec (after Inspect, before Plan; only if missing or a new direction is requested)**

A fresh `docs/ui/` copy ships no `DESIGN-SPEC.md`. Skip this session only if the project already has an approved spec to keep. Otherwise use `design-spec` now for the theme, palette, typography, or other visual preferences: it reads APP-MAP, presents a concrete direction, and writes only `docs/ui/DESIGN-SPEC.md` after explicit approval. Brief/approval prompts and the spec contract are in `docs/ui/CREATE-DESIGN-SPEC.md`. Spec approval does not approve redesign implementation; continue with the planning gate below.

**Session 2 — Plan**

```text
Use the ui-workflow skill, section B: redesign the whole app. Start with feature-planning and save the plan to docs/plans/ui-redesign.md. Do not implement anything yet. APP-MAP.md already exists from Session 1. Use one screens task with the per-screen checklist in APP-MAP section 4; do not create one task per screen. Define the screens task as complete only when every screen in APP-MAP section 4 is Verified.
```

Read the plan (max 8 tasks: baseline, tokens + themes, app shell + navigation, screens, regression + QA, close-out). The inspect/APP-MAP step is already done, so it can be marked complete or omitted. The screens are a single task here; they are worked one per session in the next step. Request changes, or approve in the next session.

**Sessions 3, 4, 5, ... — one plan task per session**

```text
The plan is approved. Use feature-workflow to implement task <N> only, following ui-workflow. Stop after its verification and report.
```

Typical order: baseline → tokens/theme mechanics as the approved spec defines them → app shell and navigation → screens (below) → regression. The agent ticks a task only after its verification passes. The screens task is the exception: it stays unticked until every screen is Verified.

**Screens — one screen per session**

The screens task is repeated once per screen. The screen list and each screen's status are in `docs/ui/APP-MAP.md` §4.

```text
The plan is approved. Use feature-workflow to implement the screens task (task <N>) in docs/plans/ui-redesign.md for the screen "<screen name>" only, following ui-workflow. Update this screen's status in docs/ui/APP-MAP.md section 4, but do not tick the screens task in the plan until every screen in APP-MAP section 4 is Verified. Stop after its verification and report.
```

Replace `<screen name>` with the name exactly as listed in APP-MAP §4, and `<N>` with the task number in the plan. Always name the screen explicitly: the skills do not define an automatic "first unverified screen" fallback. If the plan uses screen groups (`screens group A` / `screens group B`) instead of one screens task, name the group instead and apply the same tick rule to that task.

Use the same prompt for the next screen in a new session. A normal break between screens does not need a handoff note; the plan and APP-MAP hold the state. If a session stops mid-screen or the Loop Guard fires, use `handoff` in WRITE mode, then READ in the next session.

**Last session — Regression and close-out**

```text
Use ui-workflow: finish the remaining plan tasks. Tick the screens task only after every screen in APP-MAP section 4 is Verified. Click-test every feature ID in docs/ui/APP-MAP.md section 5, run QA Tier 2 on the critical screens, update APP-MAP, then give the compact final report from docs/ui/QA.md.
```

**Starting a new session after a break**

```text
Read docs/plans/ui-redesign.md and docs/ui/APP-MAP.md. Continue with the next unchecked task using ui-workflow. Do not re-explore the whole project.
```

If the previous session stopped on a failure (Loop Guard), use instead: `Use the handoff skill in READ mode and continue from .opencode/handoff.md.`

Tips:

- **Checkpoint per task or screen.** After you have reviewed a task or screen, commit it yourself: `@git-commit-push Commit the current task changes. Do not push.` That gives you a rollback point per phase.
- **Context.** If a session slows down or the agent forgets rules, run `/compact` or open a new session with the "after a break" prompt above.
- **Model choice.** Inspection (session 1) and regression (last session) benefit most from a stronger model; the middle sessions are mostly mechanical and run fine on a local model.
- **No browser or no vision.** The agent marks screens `Not Verified` instead of pretending. Open the screenshots in `.ui-review/screenshots/` yourself.
- **Small project** (a single-page web app): you can merge tokens, shell and screens into one session and use QA Tier 1 only.
