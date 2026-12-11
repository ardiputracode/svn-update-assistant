# DESIGN-SPEC — Midnight Indigo (Dark) + Cool Neutral (Light)

Single source of truth for visuals. Implement as CSS variables (or the project's existing token/theme system). No hardcoded colors in components. Dark is NOT inverted Light; each theme has its own surfaces, shadows and accent intensity.

All token pairs in section 9 were checked with `docs/ui/tools/contrast-check.mjs` and pass. After changing any token, rerun `node docs/ui/tools/contrast-check.mjs <token css file>` and adjust the token, not the rule, if one fails.

## 1. Identity
Modern, professional, refined, minimal, comfortable for long daily use. Distinctive, not a generic dashboard. Indigo is the one brand color; Sky Blue is a secondary accent; Purple only in the brand gradient. Gradients only for small highlights (logo mark, active indicator, key icon) — never card/page/header backgrounds.

## 2. Tokens — Dark (Midnight Indigo)
```css
:root[data-theme="dark"] {
  color-scheme: dark;
  --bg: #0A0B0F;            --surface: #111318;
  --surface-2: #171A21;     --surface-elevated: #1E222B;   /* popovers, modals, menus */
  --surface-hover: #1B1F27; --surface-selected: rgba(99,102,241,.18);
  --input-bg: #14171F;
  --glass: rgba(17,19,24,.86);

  --text: #F7F9FC; --text-2: #A9B4C6; --text-muted: #7F8B9D; --text-accent: #A5B4FC;
  --text-disabled: #5C6678;           /* exempt from contrast, never for essential info */

  --brand: #4F46E5;          /* button fill, white text 6.3:1 */
  --brand-hover: #4338CA;    /* darker on hover keeps white text AA */
  --brand-active: #3730A3;
  --brand-accent: #818CF8;   /* icons, links, accents, large text */
  --brand-soft: rgba(99,102,241,.18);
  --secondary: #38BDF8;
  --gradient: linear-gradient(135deg,#818CF8,#A78BFA,#38BDF8);
  --focus-ring: rgba(129,140,248,.55);

  --border-subtle: rgba(255,255,255,.075);
  --border: rgba(255,255,255,.13);
  --border-strong: rgba(255,255,255,.20);
  --border-input: #697485;            /* >=3:1 vs input-bg and surfaces (WCAG 1.4.11) */
  --disabled-bg: rgba(255,255,255,.04);

  --success: #34D399; --success-bg: rgba(52,211,153,.12);  --success-border: rgba(52,211,153,.35);
  --warning: #FCD34D; --warning-bg: rgba(252,211,77,.12);  --warning-border: rgba(252,211,77,.35);
  --danger:  #F87171; --danger-bg:  rgba(248,113,113,.12); --danger-border:  rgba(248,113,113,.35);
  --danger-solid: #DC2626;            /* destructive button fill, white text */
  --info:    #38BDF8; --info-bg:    rgba(56,189,248,.12);  --info-border:    rgba(56,189,248,.35);

  --overlay: rgba(0,0,0,.6);
  --shadow-1: 0 1px 2px rgba(0,0,0,.4);
  --shadow-2: 0 8px 24px rgba(0,0,0,.45);
  --shadow-3: 0 16px 48px rgba(0,0,0,.55);
}
```

## 3. Tokens — Light (Cool Neutral)
```css
:root[data-theme="light"] {
  color-scheme: light;
  --bg: #F4F6FB;            --surface: #FFFFFF;
  --surface-2: #EBEFF6;     /* sunken/secondary areas: toolbars, table headers, sidebar */
  --surface-elevated: #FFFFFF;   /* popovers/modals: separated by --shadow-2/3 + border, not by fill */
  --surface-hover: #E2E8F2; --surface-selected: rgba(79,70,229,.09);
  --input-bg: #FFFFFF;      --input-bg-in-card: #F8FAFC;
  --glass: rgba(255,255,255,.88);

  --text: #0F172A; --text-2: #475569;
  --text-muted: #5B6779;    /* was #64748B (4.40:1 on --bg, fails AA). Now ~5.3:1 */
  --text-accent: #4338CA;
  --text-disabled: #94A3B8;

  --brand: #4F46E5;
  --brand-hover: #4338CA;   /* ~7.9:1 with white */
  --brand-active: #3730A3;
  --brand-accent: #4F46E5;
  --brand-soft: rgba(79,70,229,.09);
  --secondary: #38BDF8;     /* icons/decor only, never small text */
  --gradient: linear-gradient(135deg,#4F46E5,#7C3AED,#0284C7);
  --focus-ring: rgba(79,70,229,.35);

  --border-subtle: rgba(15,23,42,.075);
  --border: rgba(15,23,42,.14);
  --border-strong: rgba(15,23,42,.22);
  --border-input: #7C8AA0;            /* >=3:1 vs white and #F8FAFC */
  --disabled-bg: #EEF1F6;

  --success: #047857; --success-bg: #ECFDF5; --success-border: #A7F3D0; --success-icon: #059669;
  --warning: #92400E; --warning-bg: #FEF3C7; --warning-border: #FDE68A;
  --danger:  #B91C1C; --danger-bg:  #FEE2E2; --danger-border:  #FECACA;  /* was #DC2626 (~4.1:1 on bg) */
  --danger-solid: #B91C1C;
  --info:    #0369A1; --info-bg:    #E0F2FE; --info-border:    #BAE6FD;  /* was #0284C7 (~3.5:1 on bg) */

  --overlay: rgba(15,23,42,.45);
  --shadow-1: 0 1px 2px rgba(15,23,42,.08);
  --shadow-2: 0 8px 24px rgba(15,23,42,.12);
  --shadow-3: 0 16px 48px rgba(15,23,42,.18);
}
```
Changes from the original palette (and why): muted text, danger text, info text, button hover and Light elevated surface were adjusted to pass AA / be distinguishable; input borders got a dedicated token to reach 3:1; disabled/selected/hover tokens added.

## 4. Non-color tokens (all themes)
```css
:root {
  --font-sans: "Segoe UI Variable", "Segoe UI", Inter, system-ui, -apple-system, "Helvetica Neue", Arial, sans-serif;
  --font-mono: "Cascadia Code", "Cascadia Mono", ui-monospace, Consolas, monospace;
  --fs-title: 22px; --fs-h2: 17px; --fs-h3: 15px; --fs-body: 14px; --fs-small: 12.5px;
  --fw-regular: 400; --fw-medium: 500; --fw-semibold: 600;
  --lh-tight: 1.25; --lh-body: 1.5;
  --space-1: 4px; --space-2: 8px; --space-3: 12px; --space-4: 16px; --space-5: 20px; --space-6: 24px; --space-8: 32px; --space-10: 40px;
  --radius-sm: 6px; --radius-md: 9px; --radius-lg: 12px; --radius-xl: 16px;
  --control-h-sm: 28px; --control-h: 36px; --control-h-lg: 44px;
  --icon-sm: 14px; --icon: 16px; --icon-lg: 20px;
  --dur-fast: 120ms; --dur: 200ms; --ease: cubic-bezier(.2,.0,.0,1);
}
@media (prefers-reduced-motion: reduce) { *,*::before,*::after { animation-duration:.01ms !important; transition-duration:.01ms !important; } }
```
Use the existing font files if the project already ships one. Segoe UI only exists on Windows, hence the fallback stack.

## 5. Theme mechanics
- Modes: `light` | `dark` | `system`. Stored with the project's existing persistence (localStorage, Electron store, etc.). Default `system`.
- `data-theme` on `<html>` always holds the *resolved* theme (`light`/`dark`); the stored value may be `system`.
- **Anti-flash:** a small inline blocking script in `<head>`, before any CSS paint, resolves the theme and sets `data-theme` + `color-scheme`. For Electron, also set the window `backgroundColor` to match, and `nativeTheme.themeSource` if the project uses it.
```html
<script>
(function(){try{
  var m=localStorage.getItem('theme')||'system';
  var d=m==='dark'||(m==='system'&&matchMedia('(prefers-color-scheme: dark)').matches);
  document.documentElement.dataset.theme=d?'dark':'light';
}catch(e){document.documentElement.dataset.theme='dark';}})();
</script>
```
(Adapt the storage key/mechanism to the project; do not add a second one.)
- In `system` mode, listen to `matchMedia('(prefers-color-scheme: dark)')` `change` and re-resolve live, without reloading, without losing page, input or app state.
- Theme selector: three-option control (Light / Dark / System) with icons + text labels, keyboard accessible, in the app shell (header or sidebar footer).
- Every dynamic surface must read tokens: dialogs, menus, dropdowns, tooltips, charts, tables, toasts, validation, loaders, empty/error states, and JS-created elements. Charts read colors from CSS variables, not constants.

## 6. Color usage rules
- Primary button: fill `--brand`, text white; hover `--brand-hover`; active `--brand-active`. Never white small text on `#6366F1`.
- Inputs: `--input-bg` + `--border-input`; focus = `--brand-accent` border + `--focus-ring` (3px). Inputs inside white cards use `--input-bg-in-card`.
- Status = color + icon + text, never color alone. Status badges: `--x` text on `--x-bg` with `--x-border`.
- Selected/active nav and rows: `--surface-selected` + `--text-accent` + a non-color cue (left bar, check or bold).
- Disabled: `--disabled-bg` + `--text-disabled`, `cursor: not-allowed`; the control must also be truly disabled (not just styled).
- Text on `--secondary` sky blue only in Dark; in Light it is decorative.

## 7. Design principles (applies to every screen)
For each screen ask: what do users see first, what is the primary action, which controls belong together, what is clutter. Then choose a composition that fits that screen (sidebar+content, toolbar+table, split panel, contextual side panel, sticky action bar…). Do not force one pattern everywhere.
- **Navigation:** clear active state, all existing destinations kept, collapses gracefully at small widths.
- **Actions:** one primary action per area, near its content; secondary quieter; destructive visually distinct and confirmed. Frequent actions close to the data they affect.
- **Tables:** search + filters + sort + export grouped in one toolbar above; sensible column order/widths; numbers right-aligned and tabular (`font-variant-numeric: tabular-nums`); consistent dates; sticky header on long tables; row height 36–44px; distinct empty / loading / error / no-results states. Alternative representations (cards, split view) only if no information or capability is lost.
- **Forms:** group related fields; labels always visible and associated; validation message next to the field; required marked; keep entered values on error; same control heights everywhere.
- **Icons:** Lucide or the project's existing set; one size scale and stroke width; icon-only controls get `aria-label` + tooltip; no emoji as UI icons.
- **Density:** desktop-professional; avoid card-inside-card nesting; consistent alignment on the 4px grid.

## 8. Accessibility
WCAG AA text contrast (4.5:1 normal, 3:1 large), 3:1 for control borders and focus indicators. Visible focus on everything focusable. Full keyboard operation, logical tab order, Esc closes dialogs and returns focus. Semantic elements, accessible names, targets ≥ 32px (≥ 24px absolute minimum). Respect `prefers-reduced-motion`. Essential info never only in a tooltip.

## 9. Required contrast pairs (checked by QA script)
For BOTH themes: `--text`, `--text-2`, `--text-muted`, `--text-accent` on `--bg`, `--surface`, `--surface-2`; white on `--brand` / `--brand-hover` / `--danger-solid`; each status text on its own `-bg` and on `--surface`; `--border-input` vs `--input-bg` and vs the surface it sits on (≥ 3:1); `--focus-ring`/`--brand-accent` vs `--surface` (≥ 3:1).
`--text-muted` is for placeholders, captions and metadata only; ordinary secondary body text uses `--text-2`.
