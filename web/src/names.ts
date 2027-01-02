const CTL = "input:not([type='hidden']):not([aria-hidden='true']), select, textarea";
type Ctl = HTMLInputElement | HTMLSelectElement | HTMLTextAreaElement;
const clean = (t?: string | null) => (t ?? "").replace(/\(\*\)|\*/g, "").replace(/\s+/g, " ").trim();

export function nameOf(e: Ctl): string {
  const td = e.closest("td");
  if (td) {
    const tr = td.parentElement as HTMLTableRowElement, head = tr.closest("table")?.tHead?.rows[0]?.cells[td.cellIndex];
    const t = clean(head?.textContent);
    return t ? `${t} dòng ${[...(tr.parentElement?.children ?? [])].indexOf(tr) + 1}` : "";
  }
  for (let x: Element | null = e; x && !x.matches(".form2, .toolbar, .frow, .field, .modalbody, .pagebody"); x = x.parentElement) {
    for (let p = x.previousElementSibling; p; p = p.previousElementSibling) {
      if (p.tagName === "LABEL") return clean(p.textContent);
      if (p.matches(CTL) || p.querySelector(CTL)) break;
    }
  }
  return "";
}
export function nameAll(root: ParentNode) {
  for (const e of root.querySelectorAll<Ctl>(CTL)) {
    if (e.getAttribute("aria-label") || e.getAttribute("aria-labelledby") || e.labels?.length) continue;
    const t = nameOf(e) || clean(e.title) || clean(e.getAttribute("placeholder"));
    if (t) e.setAttribute("aria-label", t);
  }
}
export function watchNames(): () => void {
  let t = 0;
  const run = () => { t = 0; nameAll(document); };
  const mo = new MutationObserver(() => { if (!t) t = window.setTimeout(run, 120); });
  mo.observe(document.body, { childList: true, subtree: true });
  run();
  return () => { mo.disconnect(); clearTimeout(t); };
}
