import { toast } from "../components/Toast";
import { CellLink, useDrillTo } from "../components/Drill";
import { orNone, useReportParams, useSubView } from "../drill";
import { DateInput } from "../components/DateInput";
import { useState } from "react";
import { api, errText } from "../api";
import { askConfirm } from "../components/Ask";
import { DataTable, type Col } from "../components/DataTable";
import { Icon } from "../components/Icons";
import { Modal } from "../components/Modal";
import { isoToday, money } from "../format";
import { useLoad } from "../store";

export interface CashItem { id: string; code: string; name: string; kind: "thu" | "chi" | "ca"; b03: string; note: string; active: boolean; vouchers: number }
export interface CashItemRow { code: string; name: string; kind: string; b03: string; receipts: number; payments: number; vouchers: number }

export const B03_LINES: [string, string][] = [
  ["01", "Thu bán hàng, cung cấp dịch vụ"], ["02", "Chi trả người cung cấp"], ["03", "Chi trả người lao động"],
  ["04", "Chi trả lãi vay"], ["05", "Nộp thuế TNDN"], ["06", "Thu khác từ hoạt động kinh doanh"],
  ["07", "Chi khác cho hoạt động kinh doanh"], ["21", "Chi mua sắm, xây dựng tài sản dài hạn"],
  ["22", "Thu thanh lý, nhượng bán tài sản dài hạn"], ["23", "Chi cho vay, mua công cụ nợ"], ["24", "Thu hồi cho vay"],
  ["25", "Chi góp vốn vào đơn vị khác"], ["26", "Thu hồi vốn góp"], ["27", "Thu lãi cho vay, cổ tức"],
  ["31", "Nhận vốn góp"], ["32", "Trả lại vốn góp"], ["33", "Thu tiền đi vay"], ["34", "Trả nợ gốc vay"],
  ["35", "Trả nợ thuê tài chính"], ["36", "Trả cổ tức, lợi nhuận"],
];
const KIND: Record<string, string> = { thu: "Thu", chi: "Chi", ca: "Thu và chi" };

export function itemsFor(type: string, list: CashItem[], current = ""): CashItem[] {
  const want = type === "PT" || type === "BC" ? "thu" : type === "PC" || type === "BN" ? "chi" : "";
  return list.filter((i) => i.code === current || (i.active && (!want || i.kind === want || i.kind === "ca")));
}

export function checkCashItem(f: { code: string; name: string; kind: string; b03: string }): string {
  if (!f.code.trim() || /\s/.test(f.code.trim()) || f.code.trim().length > 20) return "Mã mục không được để trống, không chứa khoảng trắng, tối đa 20 ký tự.";
  if (!f.name.trim()) return "Cần nhập tên mục.";
  if (!KIND[f.kind]) return "Chọn loại mục: thu, chi hoặc cả hai.";
  if (f.b03 && !B03_LINES.some(([c]) => c === f.b03)) return "Chỉ tiêu B03 không hợp lệ.";
  return "";
}

const b03Name = (c: string) => (c ? `${c} - ${B03_LINES.find(([x]) => x === c)?.[1] ?? ""}` : "Không đưa vào B03");

export function CashItemsView() {
  const [edit, setEdit] = useState<CashItem | "new" | null>(null);
  const [view, setView] = useSubView("catalog", "cashitems", "list");
  const report = view === "report", setReport = (on: boolean) => setView(on ? "report" : "list");
  const list = useLoad(() => api.get<CashItem[]>("/cash-items"), []);
  const cols: Col<CashItem>[] = [
    { key: "code", title: "Mã", width: 110, render: (r) => r.code },
    { key: "name", title: "Tên mục thu, chi", render: (r) => r.name },
    { key: "kind", title: "Loại", width: 100, render: (r) => KIND[r.kind] },
    { key: "b03", title: "Chỉ tiêu B03 (trực tiếp)", width: 300, render: (r) => b03Name(r.b03) },
    { key: "n", title: "Số chứng từ", width: 110, render: (r) => <span className="num">{r.vouchers}</span>, text: (r) => String(r.vouchers) },
    { key: "active", title: "Trạng thái", width: 130, render: (r) => (r.active ? "Đang theo dõi" : "Ngừng theo dõi") },
  ];
  if (report) return <CashItemReport onBack={() => setReport(false)} />;
  return (
    <div className="listpage">
      <div className="toolbar">
        <span className="muted">Chứng từ gắn mục có chỉ tiêu B03 vào đúng chỉ tiêu đó trên báo cáo lưu chuyển tiền tệ trực tiếp.</span>
        <div className="spacer" />
        <button className="btn" onClick={() => setReport(true)}>Tổng hợp thu chi theo mục</button>
        <button className="btn primary" onClick={() => setEdit("new")}><Icon name="plus" size={15} /> Thêm</button>
      </div>
      <DataTable cols={cols} rows={list.data ?? []} rowKey={(r) => r.id} onOpen={(r) => setEdit(r)} loading={list.loading} error={list.error} empty="Chưa có mục thu chi." />
      {edit && <CashItemDialog item={edit === "new" ? null : edit} onClose={() => setEdit(null)} onSaved={() => { setEdit(null); list.reload(); }} />}
    </div>
  );
}

function CashItemDialog({ item, onClose, onSaved }: { item: CashItem | null; onClose: () => void; onSaved: () => void }) {
  const [f, setF] = useState({ code: item?.code ?? "", name: item?.name ?? "", kind: item?.kind ?? "chi", b03: item?.b03 ?? "", note: item?.note ?? "", active: item?.active ?? true });
  const [err, setErr] = useState("");
  const [busy, setBusy] = useState(false);
  const run = async (fn: () => Promise<unknown>) => {
    setBusy(true); setErr("");
    try { await fn(); toast("Đã cất thay đổi."); onSaved(); } catch (e) { setErr(errText(e)); } finally { setBusy(false); }
  };
  const save = () => {
    const e = checkCashItem(f);
    if (e) return setErr(e);
    void run(() => api.post("/cash-items", { ...f, id: item?.id ?? null, code: f.code.trim(), name: f.name.trim() }));
  };
  const del = async () => {
    if (!item || !(await askConfirm("Xóa mục thu chi", `Xóa mục ${item.code}? Chỉ xóa được mục chưa gắn chứng từ.`, { ok: "Xóa", danger: true }))) return;
    void run(() => api.del(`/cash-items/${encodeURIComponent(item.code)}`));
  };
  return (
    <Modal title={item ? `Mục thu chi ${item.code}` : "Thêm mục thu chi"} onClose={onClose} footer={<>
      {item && <button className="btn ghost danger" disabled={busy} onClick={() => void del()}>Xóa</button>}
      <div className="spacer" />
      <button className="btn ghost" onClick={onClose}>Đóng</button><button className="btn primary" disabled={busy} onClick={save}>Cất</button></>}>
      {err && <div className="alert err">{err}</div>}
      <div className="form2">
        <label>Mã (*)</label><input value={f.code} autoFocus={!item} onChange={(e) => setF({ ...f, code: e.target.value })} />
        <label>Tên (*)</label><input value={f.name} onChange={(e) => setF({ ...f, name: e.target.value })} />
        <label>Loại</label>
        <select value={f.kind} onChange={(e) => setF({ ...f, kind: e.target.value as CashItem["kind"] })}><option value="thu">Thu</option><option value="chi">Chi</option><option value="ca">Thu và chi</option></select>
        <label>Chỉ tiêu B03</label>
        <select aria-label="Chỉ tiêu B03" value={f.b03} onChange={(e) => setF({ ...f, b03: e.target.value })}>
          <option value="">Không đưa vào B03 (chỉ để quản trị)</option>
          {B03_LINES.map(([c, n]) => <option key={c} value={c}>{c} - {n}</option>)}
        </select>
        <label>Ghi chú</label><input value={f.note} onChange={(e) => setF({ ...f, note: e.target.value })} />
        <label>Trạng thái</label>
        <label className="chk"><input type="checkbox" checked={f.active} onChange={(e) => setF({ ...f, active: e.target.checked })} /> Đang theo dõi</label>
      </div>
    </Modal>
  );
}

export function CashItemReport({ onBack }: { onBack: () => void }) {
  const today = isoToday();
  const [p, setP] = useReportParams("cashitems");
  const from = p.from || `${today.slice(0, 7)}-01`, to = p.to || today;
  const setFrom = (v: string) => v && setP({ from: v }), setTo = (v: string) => v && setP({ to: v });
  const lines = useDrillTo("Tổng hợp thu chi theo mục")("reports", "lines", "cashlines");
  const open = (x: CashItemRow, side: "d" | "c") => lines && (() => lines({ cash_item: orNone(x.code), from, to, rk: "custom", side }, { name: `${side === "d" ? "Tổng thu" : "Tổng chi"} mục ${x.code || "chưa gắn"}`, value: side === "d" ? x.receipts : x.payments }));
  const r = useLoad(() => api.get<CashItemRow[]>("/cash-items/summary", { from, to }), [from, to]);
  const rows = r.data ?? [];
  const cols: Col<CashItemRow>[] = [
    { key: "code", title: "Mã mục", width: 110, render: (x) => x.code },
    { key: "name", title: "Tên mục", render: (x) => x.name },
    { key: "b03", title: "Chỉ tiêu B03", width: 110, render: (x) => x.b03 },
    { key: "rec", title: "Tổng thu", width: 150, render: (x) => <span className="num"><CellLink open={!!x.receipts && open(x, "d")} title="Xem các chứng từ thu">{money(x.receipts)}</CellLink></span>, text: (x) => String(x.receipts) },
    { key: "pay", title: "Tổng chi", width: 150, render: (x) => <span className="num"><CellLink open={!!x.payments && open(x, "c")} title="Xem các chứng từ chi">{money(x.payments)}</CellLink></span>, text: (x) => String(x.payments) },
    { key: "n", title: "Số chứng từ", width: 110, render: (x) => <span className="num">{x.vouchers}</span>, text: (x) => String(x.vouchers) },
  ];
  const sum = (k: "receipts" | "payments") => rows.reduce((s, x) => s + x[k], 0);
  return (
    <div className="listpage">
      <div className="toolbar">
        <button className="btn ghost" onClick={onBack}>Danh mục mục thu chi</button>
        <label>Từ <DateInput value={from} onChange={(e) => setFrom(e.target.value)} /></label>
        <label>Đến <DateInput value={to} onChange={(e) => setTo(e.target.value)} /></label>
        <div className="spacer" />
        <span className="muted">Tiền mặt, tiền gửi của chứng từ đã ghi sổ; không kể chuyển tiền giữa quỹ và ngân hàng.</span>
      </div>
      <DataTable cols={cols} rows={rows} rowKey={(x) => x.code || "_"} onOpen={lines && ((x) => (x.payments > x.receipts ? open(x, "c") : open(x, "d"))?.())} openCol="code" openTitle="Xem các chứng từ của mục" loading={r.loading} error={r.error} empty="Không có thu chi trong kỳ." />
      <div className="muted u-p-8">Cộng: thu {money(sum("receipts"))}, chi {money(sum("payments"))}</div>
    </div>
  );
}
