# QA — Verification & Report

Verify the **rendered** app, not the source. Use Playwright if present or addable as a dev dependency (for Electron: `_electron.launch()`). Keep scripts in `.ui-review/`, screenshots in `.ui-review/screenshots/`, baseline in `.ui-review/before/`. If you cannot run a browser or view images, say so and mark the affected items Not Verified.

Naming: `<screen>__<theme>__<size>__<state>.png`

## Tier 1 — every screen (run after each screen is redesigned)
- Themes: Light and Dark. Size: 1280×800.
- Checks (automated):
  - `document.documentElement.scrollWidth <= document.documentElement.clientWidth`
  - no console errors / uncaught exceptions / failed critical requests
  - no clipped or overlapping interactive elements
  - every interactive element has an accessible name; focus is visible on the primary control
- Click-test every moved/reorganized control against its feature ID.
- Compare with the "before" screenshot: nothing disappeared.

## Tier 2 — critical screens only (main workflow screens, forms, data tables)
- Add: minimum supported window size and 1920×1080.
- Add states where applicable: dialog open, dropdown open, empty, loading, error, validation, table with data, no-results, hover on primary button, keyboard focus.
- Add axe-core if available (else computed-style + manual checks).

## Theme tests (once, app-wide)
1. Select each of Light / Dark / System; reload → selection restored, correct appearance, **no flash** (screenshot immediately after load or check `data-theme` before first paint).
2. System: emulate `colorScheme: 'light'` then `'dark'` → appearance follows live; current page and typed input preserved.
3. Open a dialog, dropdown, tooltip, toast and a dynamically rendered list in both themes → all themed.

## Contrast check (run after any token change, both themes)
`node docs/ui/tools/contrast-check.mjs <path to the CSS file(s) holding the tokens>` — needs only Node, no browser. It reads `:root[data-theme="dark"]` and `[data-theme="light"]`, checks every pair in DESIGN-SPEC §9 and exits 1 on any FAIL. Fix the token and rerun. For computed styles of dynamic components, verify manually in the browser.

## Regression
- Run existing build, lint, tests; compare with the baseline in APP-MAP §9.
- Click-test **every** feature ID in APP-MAP §5 (forms, validation, search/filter/sort/pagination, import/export, API calls using mocks or test data, persistence after reload). Never test destructive actions on real data.
- Status per feature: `Verified` / `Partially` / `Not Verified (reason)` / `Pre-existing defect`.

## Visual review loop
Capture → inspect (composition, hierarchy, spacing, alignment, typography, contrast, table/form/toolbar quality, hover/focus) → list concrete problems → fix → recapture → reinspect. Max 3 iterations per screen (see RULES.md for critical-defect exception).

## Final report format (compact — tables and lists, no narrative)
1. **Status:** COMPLETED / PARTIALLY COMPLETED / BLOCKED + one-line reason.
2. **What changed:** ≤ 10 bullets (shell, navigation, per-screen composition, tokens, theme).
3. **Files:** created / modified / removed (paths only, one line each).
4. **Coverage:**

| Screen | Light | Dark | System L/D | Min size | Features verified |
|---|---|---|---|---|---|

5. **Checks:** build / lint / tests / console errors / overflow / contrast / axe / theme persistence / no-flash — each Pass / Fail / Not run (+ command used).
6. **Features:** total N · Verified N · Partially N · Not Verified N · Regressions N (list them).
7. **Open issues & limitations:** list, each with screen/component and reason.
8. **APP-MAP updated:** yes/no (must be yes).
