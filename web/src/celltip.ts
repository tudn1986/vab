const CELL = ".grid td, .grid th, .grid input, .grid select, table.compact td, .frow input, .form2 input, .form4 input, .cuttext";

export function cutText(el: HTMLElement): string {
  const cut = el.scrollWidth > el.clientWidth + 1 || el.scrollHeight > el.clientHeight + 2;
  if (!cut) return "";
  if (el instanceof HTMLInputElement) return el.type === "text" || el.type === "" || el.type === "search" ? el.value : "";
  if (el instanceof HTMLSelectElement) return el.selectedOptions[0]?.textContent?.trim() ?? "";
  if (el.querySelector("input, select, button, textarea")) return "";
  return (el.textContent ?? "").replace(/\s+/g, " ").trim();
}

export function cellTips(root: Document = document): () => void {
  const show = (e: Event) => {
    let el = (e.target as HTMLElement | null)?.closest?.<HTMLElement>(CELL) ?? null;
    for (let i = 0; el && i < 3; i++) {
      const own = el.hasAttribute("title") && el.dataset.autotip !== "1";
      if (own && el.title) return;
      const t = cutText(el);
      if (t) { el.title = t; el.dataset.autotip = "1"; return; }
      if (el.dataset.autotip === "1") { el.removeAttribute("title"); delete el.dataset.autotip; }
      el = el.parentElement?.closest<HTMLElement>(CELL) ?? null;
    }
  };
  root.addEventListener("mouseover", show);
  root.addEventListener("focusin", show);
  return () => { root.removeEventListener("mouseover", show); root.removeEventListener("focusin", show); };
}
