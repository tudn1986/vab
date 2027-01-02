import { useEffect, useMemo, useState } from "react";
import { api, errText } from "../api";
import { askConfirm } from "./Ask";
import { useApp, useLoad } from "../store";
import { dmy } from "../format";

export interface ClosingPair { from: string[]; to: string; memo: string }
export interface ClosingRulesView {
  pairs: ClosingPair[]; defaults: ClosingPair[]; result: string; retained: string;
  custom: boolean; updated_by: string | null; updated_at: string | null;
}
export interface PairRow { id: string; from: string; to: string; memo: string }

let seq = 0;
const nid = () => `p${++seq}`;

export function pairsToRows(p: ClosingPair[]): PairRow[] {
  return p.map((x) => ({ id: nid(), from: x.from.join(", "), to: x.to, memo: x.memo }));
}

export function rowsToPairs(rows: PairRow[]): { pairs: ClosingPair[]; error: string } {
  const pairs: ClosingPair[] = [];
  for (let i = 0; i < rows.length; i++) {
    const r = rows[i];
    const from = r.from.split(/[\s,;]+/).map((s) => s.trim()).filter(Boolean);
    const to = r.to.trim();
    const memo = r.memo.trim();
    if (!from.length && !to && !memo) continue;
    const n = i + 1;
    if (!from.length) return { pairs, error: `Dòng ${n}: hãy nhập TK chuyển đi.` };
    const badCode = from.find((f) => !/^[5-8][0-9A-Za-z]*$/.test(f));
    if (badCode) return { pairs, error: `Dòng ${n}: TK ${badCode} không phải loại 5–8.` };
    if (!to) return { pairs, error: `Dòng ${n}: hãy nhập TK nhận.` };
    if (!memo) return { pairs, error: `Dòng ${n}: hãy nhập diễn giải.` };
    pairs.push({ from, to, memo });
  }
  if (!pairs.length) return { pairs, error: "Hãy nhập ít nhất một cặp kết chuyển." };
  return { pairs, error: "" };
}

export function sameAs(a: ClosingPair[], b: ClosingPair[]): boolean {
  return JSON.stringify(a) === JSON.stringify(b);
}

const stampOf = (r: ClosingRulesView) => JSON.stringify([r.pairs, r.custom, r.updated_at]);

export function splitTargets(rows: PairRow[], leaves: string[]): { line: number; to: string; children: string[] }[] {
  return rows.flatMap((r, i) => {
    const to = r.to.trim();
    const children = to && !leaves.includes(to) ? leaves.filter((c) => c.startsWith(to)) : [];
    return children.length > 1 ? [{ line: i + 1, to, children }] : [];
  });
}

export function ClosingRulesEditor({ onSaved, startOpen }: { onSaved?: () => void; startOpen?: boolean }) {
  const v = useLoad(() => api.get<ClosingRulesView>("/closing/rules"), []);
  const [rows, setRows] = useState<PairRow[]>([]);
  const [open, setOpen] = useState(!!startOpen);
  const [err, setErr] = useState("");
  const [msg, setMsg] = useState("");
  const [busy, setBusy] = useState(false);
  const [cur, setCur] = useState<ClosingRulesView | null>(null);
  const [dirty, setDirty] = useState(false);
  const [newer, setNewer] = useState(false);
  const { leafAccounts } = useApp();
  const split = useMemo(() => splitTargets(rows, leafAccounts.map((a) => a.code)), [rows, leafAccounts]);
  const fill = (r: ClosingRulesView) => { setCur(r); setRows(pairsToRows(r.pairs)); setDirty(false); setNewer(false); };
  useEffect(() => {
    if (!v.data) return;
    if (!cur) fill(v.data);
    else if (stampOf(v.data) === stampOf(cur)) return;
    else if (dirty) setNewer(true);
    else fill(v.data);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [v.data]);
  const reload = async () => {
    if (dirty && !(await askConfirm("Tải lại cặp kết chuyển", "Lấy các cặp vừa được lưu về màn hình. Phần đang sửa chưa lưu sẽ mất.", { ok: "Tải lại", danger: true }))) return;
    if (v.data) fill(v.data);
  };

  const edit = (fn: (rs: PairRow[]) => PairRow[]) => { setRows(fn); setDirty(true); };
  const set = (id: string, k: keyof PairRow, val: string) => edit((rs) => rs.map((r) => (r.id === id ? { ...r, [k]: val } : r)));
  const move = (i: number, d: number) => edit((rs) => {
    const j = i + d;
    if (j < 0 || j >= rs.length) return rs;
    const c = rs.slice();
    [c[i], c[j]] = [c[j], c[i]];
    return c;
  });
  const done = (r: ClosingRulesView, text: string) => {
    fill(r);
    setMsg(text);
    onSaved?.();
  };
  const save = async () => {
    setErr(""); setMsg("");
    const { pairs, error } = rowsToPairs(rows);
    if (error) { setErr(error); return; }
    setBusy(true);
    try { done(await api.put<ClosingRulesView>("/closing/rules", { pairs }), "Đã lưu cặp kết chuyển. Lần kết chuyển sau dùng các cặp này."); }
    catch (e) { setErr(errText(e)); } finally { setBusy(false); }
  };
  const reset = async () => {
    const ok = await askConfirm("Về mặc định", "Dùng lại các cặp kết chuyển mặc định của chế độ kế toán. Bút toán kết chuyển đã ghi không đổi.", { ok: "Về mặc định" });
    if (!ok) return;
    setErr(""); setMsg(""); setBusy(true);
    try { done(await api.put<ClosingRulesView>("/closing/rules", { pairs: [], reset: true }), "Đã về cặp kết chuyển mặc định."); }
    catch (e) { setErr(errText(e)); } finally { setBusy(false); }
  };
  const d = cur;
  return (
    <div className="panel">
      <div className="panelhead">
        Cặp kết chuyển
        {d && <span className="muted small u-ml-8">{d.custom ? `đã sửa${d.updated_by ? ` bởi ${d.updated_by}` : ""}${d.updated_at ? ` ngày ${dmy(d.updated_at.slice(0, 10))}` : ""}` : "mặc định"}</span>}
        <div className="spacer" />
        <button className="btn" onClick={() => setOpen((o) => !o)}>{open ? "Thu gọn" : "Xem, sửa"}</button>
      </div>
      {open && (
        <div className="u-p-12">
          <p className="muted small u-mt-0">
            Các cặp chạy theo thứ tự từ trên xuống. Số dư mọi tài khoản bắt đầu bằng mã ở cột "TK chuyển đi" chuyển sang "TK nhận";
            sau đó các tài khoản loại 5–8 còn số dư kết chuyển sang TK {d?.result ?? "911"}, rồi lãi (lỗ) sang TK {d?.retained ?? "4212"}.
          </p>
          {v.error && <div className="alert err" role="alert">{v.error}</div>}
          {newer && <div className="alert warn" role="status">Cặp kết chuyển vừa được người khác lưu. Phần đang sửa ở đây vẫn giữ nguyên; bấm Lưu là ghi đè các cặp đó. <button className="btn small" onClick={() => void reload()}>Tải lại</button></div>}
          {split.map((s) => <div key={s.line} className="alert warn">Dòng {s.line}: TK {s.to} có tài khoản con ({s.children.join(", ")}). Chọn một tài khoản con làm TK nhận, nếu không sẽ không kết chuyển được.</div>)}
          {err && <div className="alert err" role="alert">{err}</div>}
          {msg && <div className="alert ok">{msg}</div>}
          <table className="grid edit compact">
            <thead><tr><th className="u-w-40">#</th><th>TK chuyển đi (cách nhau bởi dấu phẩy)</th><th className="u-w-110">TK nhận</th><th>Diễn giải</th><th className="u-w-120" /></tr></thead>
            <tbody>
              {rows.map((r, i) => (
                <tr key={r.id}>
                  <td>{i + 1}</td>
                  <td><input aria-label={`TK chuyển đi dòng ${i + 1}`} value={r.from} onChange={(e) => set(r.id, "from", e.target.value)} /></td>
                  <td><input aria-label={`TK nhận dòng ${i + 1}`} value={r.to} onChange={(e) => set(r.id, "to", e.target.value)} /></td>
                  <td><input aria-label={`Diễn giải dòng ${i + 1}`} value={r.memo} onChange={(e) => set(r.id, "memo", e.target.value)} /></td>
                  <td>
                    <button className="btn small" title="Lên" disabled={i === 0} onClick={() => move(i, -1)}>↑</button>{" "}
                    <button className="btn small" title="Xuống" disabled={i === rows.length - 1} onClick={() => move(i, 1)}>↓</button>{" "}
                    <button className="btn small" title="Xóa dòng" onClick={() => edit((rs) => rs.filter((x) => x.id !== r.id))}>✕</button>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
          <div className="toolbar u-p-0 u-mt-8">
            <button className="btn" onClick={() => edit((rs) => [...rs, { id: nid(), from: "", to: "", memo: "" }])}>Thêm cặp</button>
            <div className="spacer" />
            {d?.custom && <button className="btn" disabled={busy} onClick={reset}>Về mặc định</button>}
            <button className="btn primary" disabled={busy || !d} onClick={save}>Lưu</button>
          </div>
        </div>
      )}
    </div>
  );
}
