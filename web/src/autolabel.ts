const FIELD = "input:not([type=hidden]), select, textarea";
let seq = 0;

export function linkLabels(root: ParentNode): number {
  let n = 0;
  root.querySelectorAll<HTMLLabelElement>("label:not([for]), label[data-auto]").forEach((l) => {
    const drop = () => { if (l.dataset.auto) { l.removeAttribute("for"); delete l.dataset.auto; } };
    if (l.querySelector(FIELD) || !l.textContent?.trim()) return drop();
    let next = l.nextElementSibling;
    for (let i = 0; next && i < 2 && next.tagName !== "LABEL" && !next.matches(FIELD) && !next.querySelector(FIELD); i++) next = next.nextElementSibling;
    if (!next || next.tagName === "LABEL") return drop();
    const f = next.matches(FIELD) ? (next as HTMLElement) : next.querySelector<HTMLElement>(FIELD);
    if (!f || f.closest("table") !== l.closest("table")) return drop();
    if (f.closest("label")) return drop();
    if (!f.id) f.id = `f${++seq}`;
    if (l.htmlFor === f.id) return;
    l.htmlFor = f.id;
    l.dataset.auto = "1";
    n++;
  });
  return n;
}

export function autoLabels(doc: Document = document): () => void {
  let due = 0;
  const run = () => { due = 0; linkLabels(doc); };
  run();
  const o = new MutationObserver((ms) => { if (!due && ms.some((m) => m.addedNodes.length)) due = requestAnimationFrame(run); });
  o.observe(doc.body, { childList: true, subtree: true });
  return () => { o.disconnect(); if (due) cancelAnimationFrame(due); };
}
