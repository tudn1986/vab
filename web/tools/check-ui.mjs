#!/usr/bin/env node
import { readdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join, relative } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const WEB = join(dirname(fileURLToPath(import.meta.url)), "..");
const strip = (s) => s.replace(/\/\*[\s\S]*?\*\//g, (m) => m.replace(/[^\n]/g, " "));
const SHORT = new Set(["padding", "margin", "border", "background", "font", "outline", "flex", "overflow", "border-radius"]);

export function blocks(css) {
  const s = strip(css), out = [];
  const walk = (i, end, ctx) => {
    while (i < end) {
      if (/\s/.test(s[i])) { i++; continue; }
      let j = i;
      while (j < end && s[j] !== "{" && s[j] !== ";") j++;
      if (j >= end) break;
      if (s[j] === ";") { i = j + 1; continue; }
      const sel = s.slice(i, j).trim().replace(/\s+/g, " ");
      let d = 1, k = j + 1;
      while (d && k < end) { if (s[k] === "{") d++; else if (s[k] === "}") d--; k++; }
      if (/^@(media|container|supports)/.test(sel)) walk(j + 1, k - 1, ctx + sel);
      else if (!sel.startsWith("@")) out.push({ ctx, sel, props: [...s.slice(j + 1, k - 1).matchAll(/([-a-zA-Z]+)\s*:([^;{}]*)/g)].map((m) => m[1]), line: s.slice(0, i).split("\n").length });
      i = k;
    }
  };
  walk(0, s.length, "");
  return out;
}

export function duplicates(css) {
  const seen = new Map(), bad = [];
  for (const b of blocks(css)) {
    const key = `${b.ctx}|${b.sel}`, was = seen.get(key) ?? [];
    for (const w of was) {
      const hit = b.props.filter((p) => w.props.some((q) => p === q || (SHORT.has(p) && q.startsWith(p + "-") && !(p === "border" && q === "border-radius"))));
      if (hit.length) bad.push(`dòng ${b.line}: ${b.sel} khai lại ${[...new Set(hit)].join(", ")} (đã có ở dòng ${w.line})`);
    }
    seen.set(key, [...was, b]);
  }
  return bad;
}

export function rawValues(css) {
  const s = strip(css), a = s.indexOf(":root {"), from = a < 0 ? 0 : s.indexOf("}", a) + 1, bad = [];
  const at = (i) => s.slice(0, i).split("\n").length;
  const inPrint = (i) => { const h = s.lastIndexOf("@media print", i); if (h < 0) return false; let d = 0; for (let k = s.indexOf("{", h); k < i; k++) { if (s[k] === "{") d++; else if (s[k] === "}" && --d === 0) return false; } return d > 0; };
  for (const m of s.slice(from).matchAll(/:[^;{}]*?(#[0-9a-fA-F]{3,8}\b|\brgba?\()/g)) bad.push(`dòng ${at(from + m.index)}: màu ${m[1]} viết thẳng, dùng biến ở :root`);
  for (const m of s.slice(from).matchAll(/font-size:\s*(\d[\d.]*px)/g)) if (!inPrint(from + m.index)) bad.push(`dòng ${at(from + m.index)}: cỡ chữ ${m[1]} viết thẳng, dùng var(--fs-1..5)`);
  for (const m of s.slice(from).matchAll(/z-index:\s*(\d{1,})/g)) if (m[1] !== "0") bad.push(`dòng ${at(from + m.index)}: z-index ${m[1]} viết thẳng, dùng var(--z-…)`);
  return bad;
}

export function missingVars(css) {
  const s = strip(css), has = new Set([...s.matchAll(/(--[\w-]+)\s*:/g)].map((m) => m[1]));
  return [...new Set([...s.matchAll(/var\((--[\w-]+)\)/g)].map((m) => m[1]).filter((v) => !has.has(v)))].map((v) => `biến ${v} chưa khai`);
}

const lum = (h) => { const c = [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16) / 255).map((x) => (x <= 0.04045 ? x / 12.92 : ((x + 0.055) / 1.055) ** 2.4)); return 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]; };
export const contrast = (a, b) => { const [x, y] = [lum(a), lum(b)].sort((p, q) => q - p); return (x + 0.05) / (y + 0.05); };
export const PAIRS = [
  ...["surface", "surface-1", "surface-2", "bg", "surface-3", "accent-l", "row-sel"].flatMap((b) => ["text", "text-2", "muted"].map((t) => [t, b, 4.5])),
  ...["surface", "surface-1", "surface-2"].flatMap((b) => ["faint", "link", "accent-d"].map((t) => [t, b, 4.5])),
  ["accent-d", "accent-l", 4.5], ["accent-d", "bg", 4.5], ["danger-t", "danger-bg", 4.5], ["warn-t", "warn-bg", 4.5], ["ok-t", "ok-bg", 4.5], ["info-t", "info-bg", 4.5], ["link", "info-bg", 4.5], ["violet-t", "violet-bg", 4.5],
  ["on-dark", "side", 4.5], ["on-dark-2", "side", 4.5], ["on-dark", "side-hi", 4.5], ["on-dark", "accent-btn", 4.5], ["on-dark", "danger-fill", 4.5], ["on-dark", "danger-t", 4.5], ["on-dark", "ok-t", 4.5],
  ["accent", "surface", 3], ["accent", "surface-2", 3], ["accent", "bg", 3], ["focus-dark", "side", 3], ["focus-dark", "side-hi", 3],
];
export const MODERN_PAIRS = [
  ...["m-surface", "m-surface-2", "m-bg", "m-accent-soft"].flatMap((b) => ["m-text", "m-text-2"].map((t) => [t, b, 4.5])),
  ...["m-surface", "m-surface-2", "m-bg", "m-neutral-soft"].map((b) => ["m-text-3", b, 4.5]),
  ["m-text", "m-ro", 4.5], ["m-text", "m-calc", 4.5], ["m-accent", "m-surface", 4.5], ["m-accent", "m-accent-soft", 4.5], ["m-info", "m-surface", 4.5], ["m-info", "m-sel", 4.5], ["m-info", "m-surface-2", 4.5],
  ...["ok", "warn", "danger", "info", "special", "neutral"].map((k) => [`m-${k}`, `m-${k}-soft`, 4.5]), ["m-ok", "m-surface", 4.5], ["m-warn", "m-surface", 4.5],
  ["m-on-accent", "m-accent", 4.5], ["m-on-accent", "m-accent-hover", 4.5], ["m-on-accent", "m-danger", 4.5], ["m-on-accent", "m-ok", 4.5], ["m-on-accent", "m-neutral", 4.5],
  ["m-line-ctl", "m-surface", 3], ["m-focus", "m-surface", 3], ["m-focus", "m-sel", 3], ["m-chart-1", "m-surface", 3], ["m-chart-3", "m-surface", 3], ["m-chart-4", "m-surface", 3],
];
const CLASSIC_ONLY = new Set(["on-dark-2", "side-hi", "focus-dark"]);
export function varsOf(css) {
  const raw = Object.fromEntries([...strip(css).matchAll(/--([\w-]+):\s*(#[0-9a-fA-F]{6}\b|var\(--[\w-]+\))/g)].map((m) => [m[1], m[2]]));
  const get = (k, d = 0) => { const x = raw[k]; const m = x && /^var\(--([\w-]+)\)$/.exec(x); return m && d < 5 ? get(m[1], d + 1) : x; };
  return Object.fromEntries(Object.keys(raw).map((k) => [k, get(k)]));
}

export function outsideSkin(css) {
  return blocks(css).flatMap((b) => b.sel.split(/,(?![^(]*\))/).map((x) => x.trim()).filter((x) => !/^(html)?\.skin-modern(\b|$)/.test(x)).map((x) => `dòng ${b.line}: ${x} không nằm dưới .skin-modern`));
}

export function lowContrast(css, pairs = PAIRS) {
  const v = varsOf(css), bad = [];
  for (const [t, b, min] of pairs) {
    if (!v[t] || !v[b]) { bad.push(`thiếu biến --${v[t] ? b : t}`); continue; }
    const c = contrast(v[t], v[b]);
    if (c < min) bad.push(`--${t} trên --${b}: ${c.toFixed(2)}:1, cần từ ${min}:1`);
  }
  return bad;
}

const list = (d) => readdirSync(d, { withFileTypes: true }).flatMap((f) => (f.isDirectory() ? list(join(d, f.name)) : [join(d, f.name)]));
export function inlineStyles(src) {
  const by = {};
  for (const f of list(src)) if (/\.tsx$/.test(f)) { const n = (readFileSync(f, "utf8").match(/style=\{\{/g) ?? []).length; if (n) by[relative(src, f).replace(/\\/g, "/")] = n; }
  return { total: Object.values(by).reduce((s, n) => s + n, 0), by };
}

export function check(web = WEB) {
  const css = readFileSync(join(web, "src/styles.css"), "utf8"), util = readFileSync(join(web, "src/util.css"), "utf8");
  const tokens = readFileSync(join(web, "src/modern/styles/tokens.css"), "utf8"), skin = readFileSync(join(web, "src/modern/styles/modern.css"), "utf8");
  const budget = JSON.parse(readFileSync(join(web, "tools/ui-budget.json"), "utf8"));
  const now = inlineStyles(join(web, "src"));
  const bad = [
    ...duplicates(css).map((x) => `Lớp trùng tên. styles.css ${x}`), ...duplicates(util).map((x) => `Lớp trùng tên. util.css ${x}`),
    ...rawValues(css).map((x) => `styles.css ${x}`), ...missingVars(css + util).map((x) => `styles.css: ${x}`), ...lowContrast(css).map((x) => `Tương phản thấp. ${x}`),
    ...duplicates(skin).map((x) => `Lớp trùng tên. modern.css ${x}`), ...outsideSkin(skin).map((x) => `modern.css ${x}`), ...outsideSkin(tokens).map((x) => `tokens.css ${x}`), ...rawValues(skin).map((x) => `modern.css ${x}`), ...missingVars(css + tokens + skin).map((x) => `modern.css: ${x}`),
    ...lowContrast(css + tokens, MODERN_PAIRS).map((x) => `Tương phản thấp ở Modern. ${x}`), ...lowContrast(css + tokens, PAIRS.filter(([t, b]) => !CLASSIC_ONLY.has(t) && !CLASSIC_ONLY.has(b))).map((x) => `Tương phản thấp ở lớp cầu nối. ${x}`),
  ];
  if (now.total > budget.inlineStyles) bad.push(`Số chỗ viết kiểu thẳng tăng từ ${budget.inlineStyles} lên ${now.total}. Dùng lớp có sẵn ở util.css hoặc styles.css.`);
  return { bad, now, budget };
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const r = check();
  if (r.bad.length) { console.error(`Giao diện có ${r.bad.length} chỗ sai quy tắc (xem DESIGN.md):\n- ${r.bad.join("\n- ")}`); process.exit(1); }
  if (process.argv.includes("--update") && r.now.total < r.budget.inlineStyles) writeFileSync(join(WEB, "tools/ui-budget.json"), JSON.stringify({ inlineStyles: r.now.total }) + "\n");
  console.log(`Giao diện đúng quy tắc: không lớp trùng tên, không màu viết thẳng, ${r.now.total} chỗ viết kiểu thẳng (mốc ${r.budget.inlineStyles}).`);
}
