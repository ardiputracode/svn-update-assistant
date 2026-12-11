// Purpose: compute WCAG contrast ratios from CSS tokens (no browser, no dependencies).
// Usage: node docs/ui/tools/contrast-check.mjs <file.css> [file2.css ...]
// Reads the :root[data-theme="dark"] and :root[data-theme="light"] blocks and checks the token pairs
// from DESIGN-SPEC section 9. Exit code 1 if any pair fails; missing tokens are skipped (WARN).
import { readFileSync } from 'node:fs';

const files = process.argv.slice(2);
if (files.length === 0) {
  console.error('Usage: node contrast-check.mjs <file.css> [file2.css ...]');
  process.exit(2);
}
const css = files.map((f) => readFileSync(f, 'utf8')).join('\n').replace(/\/\*[\s\S]*?\*\//g, '');

// Collect --name: value; tokens from every matching theme block.
function readTheme(theme) {
  const re = new RegExp(`\\[data-theme=["']${theme}["']\\]\\s*\\{([^}]*)\\}`, 'g');
  const vars = {};
  for (const m of css.matchAll(re)) {
    for (const d of m[1].matchAll(/(--[\w-]+)\s*:\s*([^;]+);/g)) vars[d[1]] = d[2].trim();
  }
  return vars;
}

// Parse #rgb, #rrggbb, #rrggbbaa, rgb() and rgba().
function parseColor(value) {
  if (!value) return null;
  let m = value.match(/^#([0-9a-f]{3,8})$/i);
  if (m) {
    let h = m[1];
    if (h.length === 3 || h.length === 4) h = [...h].map((c) => c + c).join('');
    return {
      r: parseInt(h.slice(0, 2), 16),
      g: parseInt(h.slice(2, 4), 16),
      b: parseInt(h.slice(4, 6), 16),
      a: h.length === 8 ? parseInt(h.slice(6, 8), 16) / 255 : 1,
    };
  }
  m = value.match(/^rgba?\(\s*([\d.]+)[,\s]+([\d.]+)[,\s]+([\d.]+)(?:[,\s/]+([\d.]+%?))?\s*\)$/i);
  if (m) {
    const a = m[4] === undefined ? 1 : m[4].endsWith('%') ? parseFloat(m[4]) / 100 : parseFloat(m[4]);
    return { r: +m[1], g: +m[2], b: +m[3], a };
  }
  return null;
}

// Blend a semi-transparent color over a base color.
const over = (fg, bg) => ({
  r: fg.r * fg.a + bg.r * (1 - fg.a),
  g: fg.g * fg.a + bg.g * (1 - fg.a),
  b: fg.b * fg.a + bg.b * (1 - fg.a),
  a: 1,
});
const lin = (c) => {
  const v = c / 255;
  return v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4;
};
const lum = (c) => 0.2126 * lin(c.r) + 0.7152 * lin(c.g) + 0.0722 * lin(c.b);
const ratio = (a, b) => {
  const [hi, lo] = [lum(a), lum(b)].sort((p, q) => q - p);
  return (hi + 0.05) / (lo + 0.05);
};

const WHITE = { r: 255, g: 255, b: 255, a: 1 };
let failures = 0;

for (const theme of ['dark', 'light']) {
  const v = readTheme(theme);
  if (Object.keys(v).length === 0) {
    console.log(`[${theme}] FAIL: no tokens found for data-theme="${theme}"`);
    failures++;
    continue;
  }
  const get = (name) => (name === '#fff' ? WHITE : parseColor(v[name]));
  const bgs = ['--bg', '--surface', '--surface-2'];
  const checks = []; // [label, fgToken, bgToken, minimum]

  for (const t of ['--text', '--text-2', '--text-muted', '--text-accent']) {
    for (const b of bgs) checks.push([`${t} on ${b}`, t, b, 4.5]);
  }
  for (const b of ['--brand', '--brand-hover', '--danger-solid']) checks.push([`white on ${b}`, '#fff', b, 4.5]);
  for (const s of ['success', 'warning', 'danger', 'info']) {
    checks.push([`--${s} on --${s}-bg`, `--${s}`, `--${s}-bg`, 4.5]);
    checks.push([`--${s} on --surface`, `--${s}`, '--surface', 4.5]);
  }
  checks.push(['--border-input vs --input-bg (non-text)', '--border-input', '--input-bg', 3]);
  checks.push(['--border-input vs --surface (non-text)', '--border-input', '--surface', 3]);
  if (v['--input-bg-in-card']) {
    checks.push(['--border-input vs --input-bg-in-card (non-text)', '--border-input', '--input-bg-in-card', 3]);
  }
  checks.push(['--brand-accent vs --surface (non-text/focus)', '--brand-accent', '--surface', 3]);

  console.log(`\n== ${theme} ==`);
  const base = get('--surface') || get('--bg') || WHITE;
  for (const [label, fgToken, bgToken, min] of checks) {
    const fg = get(fgToken);
    let bg = get(bgToken);
    if (!fg || !bg) {
      console.log(`WARN  ${label}: token missing or unparsable`);
      continue;
    }
    // Semi-transparent backgrounds are blended over --surface (or --bg if --surface is missing).
    if (bg.a < 1) bg = over(bg, base);
    const solidFg = fg.a < 1 ? over(fg, bg) : fg;
    const r = ratio(solidFg, bg);
    const ok = r >= min;
    if (!ok) failures++;
    console.log(`${ok ? 'PASS' : 'FAIL'}  ${r.toFixed(2).padStart(5)}:1 (min ${min})  ${label}`);
  }
}
console.log(failures ? `\n${failures} failure(s)` : '\nAll checks passed');
process.exit(failures ? 1 : 0);
