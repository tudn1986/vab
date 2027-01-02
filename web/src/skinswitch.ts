import { askChoice } from "./components/Ask";
import { toast } from "./components/Toast";
import { setSkin, SKIN_NAME, type Skin } from "./skin";
import { useApp } from "./store";

export function useSwitchSkin(): (to: Skin) => Promise<void> {
  const { unsaved, work } = useApp();
  return async (to) => {
    const msg = unsaved();
    if (msg) {
      const r = await askChoice(`Chuyển sang ${SKIN_NAME[to]} khi chưa cất?`, `${msg} Đổi giao diện thì phần này sẽ mất.`, { ok: "Bỏ phần chưa cất", alt: work.canDraft() ? "Cất trước" : undefined, cancel: "Ở lại", danger: true });
      if (r === null) return;
      if (r === "alt" && !(await work.saveDrafts())) return;
    }
    work.settle();
    const e = await setSkin(to);
    if (e) toast(e, "err");
  };
}
