import { useAccWarn } from "../accwarn";
import { DateInput } from "../components/DateInput";
import { useMemo, useState } from "react";
import { api, errText } from "../api";
import { Modal } from "../components/Modal";
import { Picker, type PickItem } from "../components/Picker";
import { dmy, moneyZ, uid } from "../format";
import { useApp } from "../store";
import type { FormField } from "../modern/types";

export interface AssetIncrease { date: string; source_account: string; object_code: string; amount: number; voucher_id: string; voucher_no: string | null; created_by: string }
export interface IncreaseForm { on: boolean; source: string; object: string; date: string }

export const SOURCE_HINT = "331 mua chịu, 1111, 1121 trả tiền ngay, 241 xây dựng xong, 411 nhận góp vốn, 3411 đi vay, 1531 công cụ đưa vào dùng, 711 được biếu tặng";

export function buildIncrease(f: IncreaseForm, costAccount: string, mustPick = false): { body?: object; error?: string } {
  if (!f.source && mustPick) return { error: "Chọn TK ghi Có (nguồn hình thành tài sản)." };
  if (costAccount && f.source === costAccount) return { error: "TK ghi Có không được trùng TK nguyên giá." };
  if (/^331/.test(f.source) && !f.object) return { error: "Mua chịu qua TK 331 cần chọn nhà cung cấp." };
  return { body: { source_account: f.source, object_code: f.object, date: f.date || null, memo: "" } };
}

export function useIncreasePicks() {
  const { leafAccounts, objects } = useApp();
  const accounts: PickItem[] = useMemo(() => leafAccounts.filter((a) => /^(11|15|24|33|34|41|71)/.test(a.code)).map((a) => ({ value: a.code, code: a.code, name: a.name })), [leafAccounts]);
  const objs: PickItem[] = useMemo(() => [{ value: "", code: "", name: "Không chọn" }, ...objects.filter((o) => o.active).map((o) => ({ value: o.code, code: o.code, name: o.name, hint: o.tax_code }))], [objects]);
  return { accounts, objs };
}

function useIncreaseCtl(f: IncreaseForm, set: (f: IncreaseForm) => void) {
  const { accounts, objs } = useIncreasePicks();
  const aw = useAccWarn();
  return {
    on: <label className="check"><input type="checkbox" aria-label="Lập chứng từ ghi tăng" checked={f.on} onChange={(e) => set({ ...f, on: e.target.checked })} /> Lập chứng từ Nợ TK nguyên giá / Có TK nguồn khi cất thẻ</label>,
    source: <Picker label="TK ghi Có" items={accounts} value={f.source} warn={aw.cell({ fields: ["credit"], code: f.source, side: "credit", what: "TK ghi Có" })} onChange={(v) => set({ ...f, source: v })} placeholder="331, 1121, 241…" />,
    object: <Picker items={objs} value={f.object} onChange={(v) => set({ ...f, object: v })} placeholder="Nhà cung cấp (khi Có 331)" />,
    date: <DateInput aria-label="Ngày ghi tăng" value={f.date} onChange={(e) => set({ ...f, date: e.target.value })} />,
  };
}

export function IncreaseFields({ f, set }: { f: IncreaseForm; set: (f: IncreaseForm) => void }) {
  const c = useIncreaseCtl(f, set);
  return (
    <>
      <label>Hạch toán ghi tăng</label>
      {c.on}
      {f.on && <>
        <label>TK ghi Có</label>{c.source}
        <label>Đối tượng</label>{c.object}
        <label>Ngày ghi tăng</label>{c.date}
      </>}
    </>
  );
}

export function useIncreaseRows(f: IncreaseForm, set: (f: IncreaseForm) => void): FormField[] {
  const c = useIncreaseCtl(f, set);
  return [
    { f: "incOn", label: "Ghi tăng", title: "Hạch toán ghi tăng", col: 1, node: c.on },
    ...(f.on ? [
      { f: "incSrc", label: "TK ghi Có", col: 1 as const, node: c.source },
      { f: "incObj", label: "Đối tượng", col: 1 as const, node: c.object },
      { f: "incDate", label: "Ngày ghi tăng", col: 1 as const, node: c.date },
    ] : []),
  ];
}

export function IncreaseDialog({ asset, onClose, onDone }: { asset: { id: number; code: string; name: string; cost: number; cost_account: string; in_service: string }; onClose: () => void; onDone: () => void }) {
  const [f, setF] = useState<IncreaseForm>({ on: true, source: "", object: "", date: asset.in_service });
  const [err, setErr] = useState("");
  const [busy, setBusy] = useState(false);
  const idem = useState(uid)[0];
  const aw = useAccWarn();
  const save = async () => {
    const b = buildIncrease(f, asset.cost_account, aw.mustPick);
    if (b.error) { setErr(b.error); return; }
    setBusy(true); setErr("");
    try { await api.post(`/assets/${asset.id}/increase`, b.body, idem); onDone(); } catch (e) { setErr(errText(e)); } finally { setBusy(false); }
  };
  return (
    <Modal title={`Ghi tăng ${asset.code} - ${asset.name}`} onClose={onClose}
      footer={<><button className="btn ghost" onClick={onClose}>Đóng</button><button className="btn primary" data-nosave="" disabled={busy} onClick={save}>Ghi tăng</button></>}>
      {err && <div className="alert err" role="alert">{err}</div>}
      <p>Lập chứng từ Nợ TK {asset.cost_account} / Có TK nguồn, số tiền <b>{moneyZ(asset.cost)}</b>.</p>
      <div className="form2"><IncreaseFields f={f} set={(x) => setF({ ...x, on: true })} /></div>
      <p className="muted small">{SOURCE_HINT}.</p>
    </Modal>
  );
}

export function increaseText(i: AssetIncrease): string {
  return `Đã ghi tăng ngày ${dmy(i.date)}: Có TK ${i.source_account}${i.object_code ? ` (${i.object_code})` : ""}, ${moneyZ(i.amount)}${i.voucher_no ? `, chứng từ ${i.voucher_no}` : ""}`;
}
