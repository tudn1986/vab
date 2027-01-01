import { tipText, useAccWarn } from "../accwarn";
import { useMemo, useState } from "react";
import { accountPick } from "../accpick";
import { api, ApiError, errText } from "../api";
import { Modal } from "../components/Modal";
import { Picker } from "../components/Picker";
import { PostingPreview } from "../components/PostingPreview";
import { confirmPairs } from "../pairs";
import { useApp, useLoad } from "../store";
import type { RunView, Setting } from "./Payroll";

export const PAY_GROUPS: [string, "acct_direct" | "acct_production" | "acct_selling" | "acct_admin", string][] = [
  ["direct", "acct_direct", "Trực tiếp sản xuất"], ["production", "acct_production", "Quản lý phân xưởng"],
  ["selling", "acct_selling", "Bán hàng"], ["admin", "acct_admin", "Quản lý doanh nghiệp"],
];

export function PostPayrollDialog({ run, onClose, onDone }: { run: RunView; onClose: () => void; onDone: (r: RunView) => void }) {
  const { leafAccounts } = useApp();
  const set = useLoad(() => api.get<Setting>("/payroll/setting"), []).data;
  const [f, setF] = useState<Record<string, string>>({});
  const [err, setErr] = useState("");
  const [busy, setBusy] = useState(false);
  const [doubts, setDoubts] = useState<string[]>(run.warnings ?? []);
  const [seen, setSeen] = useState(false);
  const picks = useMemo(() => accountPick(leafAccounts, /^(154|62|64)/, /^(1[1-4]|151|152|153|155|156|157|158|2[1-3]|3|4|5|7|911)/), [leafAccounts]);
  const used = new Set(run.lines.map((l) => l.group).filter(Boolean));
  const groups = PAY_GROUPS.filter(([g]) => !used.size || used.has(g));
  const path = `/payroll/runs/${run.id}/post`;
  const body = Object.fromEntries(PAY_GROUPS.map(([, k]) => [k, f[k] ?? ""]));
  const aw = useAccWarn();
  const look = { ...body, acknowledge_warnings: true };
  const post = async () => {
    if (doubts.length > 0 && !seen) { setErr("Đánh dấu đã xem các chỗ cần xem lại, hoặc đóng để sửa bảng lương."); return; }
    setBusy(true); setErr("");
    try {
      if (!(await confirmPairs("POST", path, look))) return;
      onDone(await api.post<RunView>(path, { ...body, acknowledge_warnings: seen }));
      onClose();
    } catch (e) {
      const more = e instanceof ApiError && e.details?.can_confirm ? (e.details.warnings as string[] | undefined) : undefined;
      if (more) { setDoubts(more); setSeen(false); }
      setErr(more ? "Bảng lương vừa có thêm chỗ cần xem lại. Xem rồi đánh dấu lại." : errText(e));
    } finally { setBusy(false); }
  };
  return (
    <Modal wide title={`Ghi sổ bảng lương tháng ${run.month}`} onClose={onClose}
      footer={<><button className="btn ghost" onClick={onClose}>Đóng</button><button className="btn primary" disabled={busy} onClick={post}>Ghi sổ lương</button></>}>
      {err && <div className="alert err" role="alert">{err}</div>}
      {doubts.length > 0 && <div className="alert warn"><b>Chỗ cần xem lại:</b><ul>{doubts.map((d) => <li key={d}>{d}</li>)}</ul><label className="chk"><input type="checkbox" checked={seen} onChange={(e) => setSeen(e.target.checked)} /> Đã xem, vẫn ghi sổ</label></div>}
      <div className="form2">
        {groups.map(([g, k, label]) => <PickRow key={g} label={`TK chi phí: ${label.toLowerCase()}`} items={picks} value={f[k] ?? ""} placeholder={set?.[k] ?? ""} warn={f[k] ? aw.found.filter((x) => x.debit === f[k] && x.field === "debit").map(tipText).slice(0, 1).join("") : ""} onChange={(v) => setF({ ...f, [k]: v })} />)}
      </div>
      <p className="muted small">Bỏ trống thì lấy tài khoản ở Thiết lập lương. Tài khoản chọn ở đây chỉ dùng cho lần ghi sổ này.</p>
      <PostingPreview path={path} body={look} onFindings={aw.setFound} />
    </Modal>
  );
}
function PickRow({ label, ...p }: { label: string; items: Parameters<typeof Picker>[0]["items"]; value: string; placeholder: string; warn?: string; onChange: (v: string) => void }) {
  return <><label>{label}</label><Picker label={label} {...p} /></>;
}
