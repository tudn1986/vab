import { useMemo, useState } from "react";
import { api, errText } from "../api";
import { DateInput } from "../components/DateInput";
import { Icon } from "../components/Icons";
import { Modal } from "../components/Modal";
import { MoneyInput } from "../components/MoneyInput";
import { Picker } from "../components/Picker";
import { dmy, isoToday, moneyZ, uid } from "../format";
import { useApp } from "../store";
import type { Account } from "../types";

export interface SplitView { account: string; balance: number; lines: number; last_date: string | null; blocked: string }
interface Row { k: string; object: string; side: "D" | "C"; amount: number }
const signed = (r: Row) => (r.side === "D" ? r.amount : -r.amount);
const sideText = (n: number) => `${moneyZ(Math.abs(n)) || "0"}${n ? (n > 0 ? " dư Nợ" : " dư Có") : ""}`;

export function splitError(v: SplitView, rows: { object: string; side: "D" | "C"; amount: number }[], date: string): string {
  const used = rows.filter((r) => r.object || r.amount);
  if (!used.length) return "Nhập ít nhất một đối tượng.";
  if (used.some((r) => !r.object || !r.amount)) return "Mỗi dòng cần đủ đối tượng và số tiền.";
  if (new Set(used.map((r) => r.object)).size !== used.length) return "Một đối tượng chỉ nhập một dòng.";
  const left = v.balance - used.reduce((s, r) => s + (r.side === "D" ? r.amount : -r.amount), 0);
  if (left) return `Còn ${sideText(left)} chưa chia.`;
  if (!date) return "Chọn ngày chia.";
  if (v.last_date && date < v.last_date) return `Ngày chia không sớm hơn ${dmy(v.last_date)}, ngày ghi sổ cuối của số dư này.`;
  return "";
}

export function ObjectSplitDialog({ acc, kind, kindName, view, onClose, onDone }: { acc: Account; kind: string; kindName: string; view: SplitView; onClose: () => void; onDone: () => void }) {
  const { objects } = useApp();
  const pick = useMemo(() => objects.filter((o) => o.active && o.kind === kind).map((o) => ({ value: o.id, code: o.code, name: o.name })), [objects, kind]);
  const start: "D" | "C" = view.balance > 0 ? "D" : "C";
  const blank = (): Row => ({ k: uid(), object: "", side: start, amount: 0 });
  const [rows, setRows] = useState<Row[]>(() => [blank()]);
  const [date, setDate] = useState(() => (view.last_date && view.last_date > isoToday() ? view.last_date : isoToday()));
  const [err, setErr] = useState("");
  const [busy, setBusy] = useState(false);
  const set = (k: string, p: Partial<Row>) => setRows(rows.map((r) => (r.k === k ? { ...r, ...p } : r)));
  const left = view.balance - rows.reduce((s, r) => s + signed(r), 0);
  const bad = splitError(view, rows, date);
  const save = async () => {
    if (bad) { setErr(bad); return; }
    setBusy(true); setErr("");
    try {
      await api.post(`/accounts/${acc.id}/object-split`, { object_kind: kind, date, parts: rows.filter((r) => r.object).map((r) => ({ object: r.object, amount: signed(r) })) });
      onDone();
    } catch (e) { setErr(errText(e)); setBusy(false); }
  };
  return (
    <Modal wide title={`Chia số dư TK ${acc.code} cho từng đối tượng`} onClose={onClose}
      footer={<><button className="btn ghost" onClick={onClose}>Đóng</button><button className="btn primary" disabled={busy || !!bad} title={bad || undefined} onClick={() => void save()}>Ghi chứng từ chia và bật theo dõi</button></>}>
      {err && <div className="alert err" role="alert">{err}</div>}
      <p>TK {acc.code} {acc.name} còn <b>{sideText(view.balance)}</b> ở {view.lines} dòng sổ chưa gắn đối tượng. Chia hết số này cho {kindName.toLowerCase()} rồi mới bật theo dõi được.</p>
      <div className="form2"><label>Ngày chia (*)</label><DateInput aria-label="Ngày chia số dư" value={date} onChange={(e) => setDate(e.target.value)} /></div>
      <table className="grid edit">
        <thead><tr><th>Đối tượng</th><th className="u-w-110">Số dư bên</th><th className="u-w-150">Số tiền</th><th className="u-w-50" /></tr></thead>
        <tbody>{rows.map((r, i) => (
          <tr key={r.k}>
            <td><Picker label={`Đối tượng dòng ${i + 1}`} items={pick} value={r.object} placeholder={`Chọn ${kindName.toLowerCase()}`} onChange={(v) => set(r.k, { object: v })} /></td>
            <td><select aria-label={`Bên dòng ${i + 1}`} value={r.side} onChange={(e) => set(r.k, { side: e.target.value as "D" | "C" })}><option value="D">Nợ</option><option value="C">Có</option></select></td>
            <td><MoneyInput className="num" aria-label={`Số tiền dòng ${i + 1}`} value={r.amount} onValue={(n) => set(r.k, { amount: Math.abs(n) })} /></td>
            <td className="center"><button className="iconbtn" aria-label={`Bỏ dòng ${i + 1}`} title="Bỏ dòng" disabled={rows.length === 1} onClick={() => setRows(rows.filter((x) => x.k !== r.k))}><Icon name="trash" size={14} /></button></td>
          </tr>))}</tbody>
      </table>
      <div className="gridbtns">
        <button className="btn small" onClick={() => setRows([...rows, { ...blank(), side: left < 0 ? "C" : "D", amount: Math.abs(left) }])}><Icon name="plus" size={14} /> Thêm dòng</button>
        <span className={left ? "warn" : "ok"} role="status">{left ? `Còn ${sideText(left)} chưa chia` : "Đã chia hết"}</span>
      </div>
      <p className="muted small">VAB ghi một chứng từ nghiệp vụ khác trong chính TK {acc.code}: phần chưa có đối tượng chuyển sang từng đối tượng. Tổng số dư tài khoản, bút toán đã ghi giữ nguyên. Sổ, báo cáo theo đối tượng đúng từ ngày chia; trước ngày đó phần này vẫn nằm ở dòng chưa gắn đối tượng.</p>
    </Modal>
  );
}
