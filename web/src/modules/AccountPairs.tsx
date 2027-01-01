import { useMemo, useState } from "react";
import { api, errText } from "../api";
import { askConfirm } from "../components/Ask";
import { DataTable, ReportExcel, type Col } from "../components/DataTable";
import { Modal } from "../components/Modal";
import { Picker } from "../components/Picker";
import { initRange, RangeBar, type Range } from "../components/RangeBar";
import { toast } from "../components/Toast";
import { dmy, money } from "../format";
import { useAccModes } from "../accwarn";
import { DOC_GROUPS, PAIR_KINDS, PAIR_MODES, pairText, SINGLE_KINDS, type PairFinding, type PairRule } from "../pairs";
import { useApp, useLoad } from "../store";
import { vnoCell } from "./Books";

const MISSING_MODES: Record<string, string> = { ask: "Chặn, cho xác nhận ngoại lệ", block: "Chặn" };
const modesFor = (kind: string) => (kind === "account_missing" ? MISSING_MODES : PAIR_MODES);
const modeOf = (r: { kind: string; mode: string }) => (r.kind === "account_missing" && r.mode !== "block" ? "ask" : r.mode);
const modeName = (r: { kind: string; mode: string }) => modesFor(r.kind)[modeOf(r)] ?? r.mode;
const path = (id: number) => `/account-pairs/rules/${id}`;
const bodyOf = (r: PairRule) => ({ kind: r.kind, doc_type: r.doc_type, debit: r.debit, credit: r.credit, mode: r.mode, message: r.message });
export const EMPTY_RULE = { kind: "pair", doc_type: "", debit: "", credit: "", mode: "warn", message: "" };
export function checkRule(f: typeof EMPTY_RULE): string {
  if (f.kind === "pair" && !f.debit.trim() && !f.credit.trim()) return "Nhập đầu số TK Nợ hoặc TK Có.";
  if (f.kind === "pair" && [f.debit, f.credit].some((s) => s.split(",").some((x) => x.trim() && !/^\d{1,8}$/.test(x.trim())))) return "Đầu số tài khoản chỉ gồm chữ số, cách nhau bằng dấu phẩy.";
  if (f.mode !== "allow" && !f.message.trim()) return "Nhập lời báo để người lập biết phải làm gì.";
  return "";
}

function RuleDialog({ onClose, onDone }: { onClose: () => void; onDone: () => void }) {
  const { leafAccounts } = useApp();
  const accs = useMemo(() => leafAccounts.map((a) => ({ value: a.code, code: a.code, name: a.name })), [leafAccounts]);
  const [f, setF] = useState({ ...EMPTY_RULE });
  const [err, setErr] = useState("");
  const add = (k: "debit" | "credit", v: string) => v && setF((x) => ({ ...x, [k]: [...x[k].split(",").map((s) => s.trim()).filter(Boolean), v].join(", ") }));
  const save = async () => {
    const e = checkRule(f);
    if (e) { setErr(e); return; }
    try { await api.post("/account-pairs/rules", { ...f, debit: f.kind === "pair" ? f.debit : "", credit: f.kind === "pair" ? f.credit : "" }); onDone(); } catch (x) { setErr(errText(x)); }
  };
  return (
    <Modal title="Thêm quy tắc cặp tài khoản" onClose={onClose} footer={<><button className="btn ghost" onClick={onClose}>Đóng</button><button className="btn primary" onClick={() => void save()}>Cất</button></>}>
      {err && <div className="alert err" role="alert">{err}</div>}
      <div className="form2">
        <label>Kiểm việc gì</label><select aria-label="Kiểm việc gì" value={f.kind} onChange={(e) => setF({ ...f, kind: e.target.value })}>{Object.entries(PAIR_KINDS).filter(([v]) => !SINGLE_KINDS.includes(v)).map(([v, l]) => <option key={v} value={v}>{l}</option>)}</select>
        <label>Loại chứng từ</label><select aria-label="Loại chứng từ" value={f.doc_type} onChange={(e) => setF({ ...f, doc_type: e.target.value })}>{Object.entries(DOC_GROUPS).map(([v, l]) => <option key={v} value={v}>{l}</option>)}</select>
        {f.kind === "pair" && (["debit", "credit"] as const).map((k) => <Side key={k} name={k === "debit" ? "Đầu số TK Nợ" : "Đầu số TK Có"} value={f[k]} onText={(v) => setF({ ...f, [k]: v })} onPick={(v) => add(k, v)} accs={accs} />)}
        <label>Mức</label><select aria-label="Mức" value={f.mode} onChange={(e) => setF({ ...f, mode: e.target.value })}>{Object.entries(PAIR_MODES).map(([v, l]) => <option key={v} value={v}>{l}</option>)}</select>
        <label>Lời báo</label><input aria-label="Lời báo" value={f.message} maxLength={300} onChange={(e) => setF({ ...f, message: e.target.value })} placeholder="Ví dụ: Chi phí quản lý không ghi đối ứng doanh thu." />
      </div>
      <p className="muted small">Một đầu số gồm cả tài khoản con: 642 là 6421, 6422. Nhiều đầu số cách nhau dấu phẩy; để trống một vế là mọi tài khoản. Quy tắc cho một loại chứng từ đứng trước quy tắc cho mọi loại.</p>
    </Modal>
  );
}
function Side({ name, value, onText, onPick, accs }: { name: string; value: string; onText: (v: string) => void; onPick: (v: string) => void; accs: { value: string; code: string; name: string }[] }) {
  return <><label>{name}</label><div className="cellpair"><input aria-label={name} value={value} placeholder="Mọi tài khoản" onChange={(e) => onText(e.target.value)} /><Picker label={`Chọn ${name}`} items={accs} value="" onChange={onPick} placeholder="Chọn thêm" width={130} /></div></>;
}

function Scan() {
  const [range, setRange] = useState<Range>(initRange("year"));
  const [rows, setRows] = useState<PairFinding[] | null>(null);
  const [err, setErr] = useState("");
  const [busy, setBusy] = useState(false);
  const run = async () => {
    setBusy(true); setErr("");
    try { setRows(await api.get<PairFinding[]>("/account-pairs/scan", { from: range.from, to: range.to })); } catch (e) { setErr(errText(e)); setRows(null); } finally { setBusy(false); }
  };
  const cols: Col<PairFinding>[] = [
    { key: "m", title: "Mức", width: 120, render: modeName },
    { key: "d", title: "Ngày", width: 95, render: (r) => (r.date ? dmy(r.date) : "") },
    { key: "n", title: "Chứng từ", width: 130, render: (r) => (r.voucher_no ? vnoCell(r) : <span className="muted">Thẻ mặt hàng</span>), text: (r) => r.voucher_no || "Thẻ mặt hàng" },
    { key: "t", title: "Loại", width: 130, render: (r) => (r.doc_type ? DOC_GROUPS[r.doc_type] ?? r.doc_type : "") },
    { key: "p", title: "Cặp tài khoản", width: 150, render: (r) => pairText(r.debit, r.credit) },
    { key: "i", title: "Mặt hàng", width: 110, render: (r) => r.item },
    { key: "a", title: "Số tiền", width: 130, align: "right", render: (r) => money(r.amount), sum: (r) => r.amount },
    { key: "w", title: "Cần xem lại", render: (r) => r.message },
    { key: "g", title: "Diễn giải", render: (r) => r.memo },
  ];
  return (
    <div className="panel">
      <div className="panelhead">Dò chứng từ đã ghi sổ</div>
      <div className="toolbar u-p-8"><RangeBar value={range} onChange={setRange} /><button className="btn" disabled={busy} onClick={() => void run()}>{busy ? "Đang dò…" : "Dò cặp tài khoản"}</button>
        <span className="muted small">Chỉ đọc, không sửa chứng từ nào. Quy tắc mức Cho phép không được dò. Dòng còn ở TK chờ xử lý cũng hiện ở đây.</span></div>
      {err && <div className="alert err" role="alert">{err}</div>}
      {rows && <ReportExcel.Provider value><DataTable cols={cols} rows={rows} rowKey={(r, i) => `${r.voucher_id}${r.item}${i}`} empty="Không có chứng từ hay thẻ mặt hàng nào khớp quy tắc trong kỳ." /></ReportExcel.Provider>}
    </div>
  );
}

export function AccountPairsView() {
  const { me } = useApp();
  const list = useLoad(() => api.get<PairRule[]>("/account-pairs/rules"), []);
  const [adding, setAdding] = useState(false);
  const wait = useAccModes();
  const can = me.is_admin || !me.grants || me.grants.some((g) => g.function === "account_override" && (g.actions & 32) !== 0);
  const put = async (r: PairRule, mode: PairRule["mode"]) => {
    try { await api.put(path(r.id), { ...bodyOf(r), mode }); toast("Đã đổi mức, áp dụng cho chứng từ ghi sổ từ bây giờ."); list.reload(); } catch (e) { toast(errText(e), "err"); }
  };
  const del = async (r: PairRule) => {
    if (!(await askConfirm("Xóa quy tắc", `Xóa quy tắc ${pairText(r.debit, r.credit) || PAIR_KINDS[r.kind]}.`, { ok: "Xóa", danger: true }))) return;
    try { await api.del(path(r.id)); list.reload(); } catch (e) { toast(errText(e), "err"); }
  };
  const cols: Col<PairRule>[] = [
    { key: "k", title: "Kiểm việc gì", width: 260, render: (r) => PAIR_KINDS[r.kind] ?? r.kind },
    { key: "p", title: "Cặp tài khoản", width: 170, render: (r) => (r.kind === "pair" ? pairText(r.debit, r.credit) : "") },
    { key: "d", title: "Loại chứng từ", width: 160, render: (r) => DOC_GROUPS[r.doc_type] ?? r.doc_type },
    { key: "m", title: "Mức", width: 150, render: (r) => (can ? <select aria-label={`Mức của quy tắc ${PAIR_KINDS[r.kind] ?? r.kind} ${pairText(r.debit, r.credit)}`} value={modeOf(r)} onChange={(e) => void put(r, e.target.value as PairRule["mode"])}>{Object.entries(modesFor(r.kind)).map(([v, l]) => <option key={v} value={v}>{l}</option>)}</select> : modeName(r)), text: modeName },
    { key: "w", title: "Lời báo", render: (r) => r.message },
    { key: "u", title: "Sửa lần cuối", width: 170, render: (r) => (r.updated_by ? `${r.updated_by}, ${dmy(r.updated_at.slice(0, 10))}` : r.builtin ? "Có sẵn" : "") },
    { key: "x", title: "", width: 60, noExport: true, render: (r) => (can && !r.builtin ? <button className="btn ghost small" onClick={() => void del(r)}>Xóa</button> : null) },
  ];
  return (
    <div className="listpage">
      <div className="panel u-p-4-12">
        <p className="muted small">Mức do kế toán trưởng quyết định. <b>Cho phép</b>: không báo. <b>Cảnh báo tại ô</b>: ô tài khoản tô vàng và có lời nhắc, ghi sổ bình thường. <b>Hỏi lại khi ghi</b>: thêm hộp hỏi lại trước khi ghi. <b>Chặn</b>: không ghi sổ. Đổi mức không ảnh hưởng chứng từ đã ghi. Quyền dùng tài khoản khác mặc định trên chứng từ cấp ở Vai trò và quyền, dòng Đổi tài khoản trên chứng từ.</p>
        <p className="muted small">Ô tài khoản bỏ trống mà không suy ra được thì không ghi sổ. Quy tắc Bỏ trống tài khoản có hai mức: <b>Chặn, cho xác nhận ngoại lệ</b> thì người lập có thể xác nhận từng lần để dòng tạm vào TK chờ xử lý (Nợ {wait.debit}, Có {wait.credit}), chứng từ mang dấu và nhật ký ghi tên người xác nhận; <b>Chặn</b> thì luôn phải chọn tài khoản. TK có nhiều tài khoản chi tiết và mặt hàng tồn ở nhiều TK kho thì luôn phải chọn. Đổi hai TK chờ ở Danh mục, Tài khoản ngầm định. Các dòng còn chờ hiện ở phần Dò chứng từ đã ghi sổ bên dưới.</p>
      </div>
      <div className="toolbar"><div className="spacer" />{can && <button className="btn primary" onClick={() => setAdding(true)}>Thêm quy tắc</button>}</div>
      <DataTable cols={cols} rows={list.data ?? []} rowKey={(r) => String(r.id)} loading={list.loading} error={list.error} noExport empty="Chưa có quy tắc nào." />
      <Scan />
      {adding && <RuleDialog onClose={() => setAdding(false)} onDone={() => { setAdding(false); list.reload(); }} />}
    </div>
  );
}
