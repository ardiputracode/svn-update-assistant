# APP-MAP — <App name>

> Living memory of this project's UI. **Fill from the real code, never from assumptions.** Any AI (or human) must read this and DESIGN-SPEC.md before changing UI, and update it in the same change. Keep it factual and short; link to files with paths.
> Last verified against commit `<short-hash>` on <YYYY-MM-DD>.

## 1. Overview
- Purpose: <one sentence>
- Users & context: <who, where, how often>
- Platform: <web / Electron / other> · Run: `<cmd>` · Build: `<cmd>` · Test: `<cmd>`
- Persistence & external services: <localStorage / DB / Firebase / Supabase / Jira / Open WebUI API…>

## 2. Stack
- Framework / language: 
- Styling system (CSS files, modules, Tailwind, etc.): 
- State management: 
- Routing: 
- Notable dependencies: 
- Dev-only tooling (Playwright, axe…): 

## 3. File map
| Path | Role |
|---|---|
| `src/…` | entry point |
| `…` | design tokens / theme (single source of truth) |
| `…` | shared UI components |
| `…` | per-screen code |
| `…` | API / data layer (do not change for UI work) |

## 4. Screens
| Screen / route | Purpose | Primary task | Files | Key components | Redesign status |
|---|---|---|---|---|---|

Redesign status: Not Started / In Progress / Implemented / Tested / Verified / Blocked.

## 5. Feature inventory (regression baseline)
| ID | Feature | Original behavior | Code (handler/API) | UI location now | Status |
|---|---|---|---|---|---|
| F-001 | | | | | Pending |
Statuses: Pending / Verified / Partially / Not Verified / Pre-existing defect. Only mark Verified after an actual test.

## 6. Data, API & persistence
- Endpoints / services used and where called:
- Data shapes the UI depends on:
- Stored keys (localStorage / store / DB) and their owners:
- Auth / permissions rules visible in UI:
- **Do not change:** <list of contracts, schemas, keys>

## 7. Design system & theme
- Spec: `docs/ui/DESIGN-SPEC.md` · Contrast check: `node docs/ui/tools/contrast-check.mjs <token css>`
- Tokens live in: `<path>` · Theme switcher component: `<path>`
- Theme storage key & mechanism: `<key>` · Anti-flash script location: `<path>`
- Fonts: 
- Icon set: 

## 8. UI conventions (how to extend without breaking the design)
- Add a screen: <steps, where registered in routing/nav>
- Add a component: <where, naming, must use tokens only>
- Buttons / forms / tables: <which shared components to reuse>
- Dialog pattern: <component>
- Rules: no hardcoded colors; every theme mode this project defines must be checked; UI text language stays <language>.

## 9. Baseline & known issues
- Pre-existing defects (not caused by redesign): 
- Baseline build/test result before redesign: 
- Current open issues / limitations: 

## 10. Assumptions & decisions
| Date | Decision / assumption | Reason |
|---|---|---|

## 11. Change log
| Date | Change | Files | Features touched | Verified how |
|---|---|---|---|---|
