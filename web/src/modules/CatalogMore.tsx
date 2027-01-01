import { toast } from "../components/Toast";
import { MoneyInput } from "../components/MoneyInput";
import { Act } from "../components/Act";
import { fold } from "../places";
import { DateInput } from "../components/DateInput";
import { useEffect, useMemo, useState } from "react";
import { MergeDialog } from "./Merge";
import { REGIME_NAMES } from "../regime";
import { api, errText } from "../api";
import { DataTable, type Col } from "../components/DataTable";
import { Icon } from "../components/Icons";
import { Modal } from "../components/Modal";
import { LoadErr, softEmpty } from "../components/LoadErr";
import { Picker, type PickItem } from "../components/Picker";
import { askConfirm, askWide } from "../components/Ask";
import { useStockCatalog } from "../components/TradeForm";
import { checkUnits, joinUnits, unitRows, type UnitRow } from "../units";
import { ForeignInput } from "../components/ForeignInput";
import { useCurrencies } from "../fx";
import { dmy, fxConvert, minorText, moneyZ, parseMoney, rateParse, rateText, uid } from "../format";
import { useApp, useLoad } from "../store";
import { normalizeTaxCode, taxCodeError } from "../taxcode";
import { resetPrintHeader } from "./Books";
import { hashQuery } from "../drill";
import type { AccObject, ObjectKind, StockItem, Warehouse } from "../types";

export type Data = Record<string, string>;
export interface CatalogKind { code: string; label: string }
export interface CatalogRow { list: string; code: string; name: string; data: Data; active: boolean; updated_at: string }
export interface ExtRow { kind: string; key: string; data: Data; updated_at: string; updated_by: string }

export interface Field { key: string; label: string; type?: "text" | "number" | "money" | "account" | "list" | "select" | "area" | "warehouse" | "employee" | "units" | "dept"; list?: string; options?: [string, string][]; hint?: string; group?: string;
  unused?: boolean }

export const shownFields = (fields: Field[]) => fields.filter((f) => !f.unused);

export const LIST_FIELDS: Record<string, Field[]> = {
  unit: [{ key: "note", label: "Diễn giải" }],
  item_group: [{ key: "parent", label: "Thuộc nhóm", type: "list", list: "item_group" }, { key: "note", label: "Diễn giải" }],
  object_group: [
    { key: "applies", label: "Áp dụng cho", type: "select", options: [["", "Khách hàng và nhà cung cấp"], ["customer", "Khách hàng"], ["supplier", "Nhà cung cấp"]] },
    { key: "parent", label: "Thuộc nhóm", type: "list", list: "object_group" },
    { key: "note", label: "Diễn giải" },
  ],
  payment_term: [
    { key: "days", label: "Số ngày được nợ", type: "number" },
    { key: "discount_days", label: "Hạn hưởng chiết khấu (ngày)", type: "number" },
    { key: "discount_pct", label: "Tỷ lệ chiết khấu (%)", type: "number" },
    { key: "note", label: "Diễn giải" },
  ],
  bank: [{ key: "short_name", label: "Tên viết tắt" }, { key: "swift", label: "Mã SWIFT" }, { key: "address", label: "Địa chỉ hội sở" }],
  asset_category: [
    { key: "life_months", label: "Thời gian sử dụng (tháng)", type: "number" },
    { key: "cost_account", label: "TK nguyên giá", type: "account" },
    { key: "dep_account", label: "TK khấu hao", type: "account" },
    { key: "expense_account", label: "TK chi phí", type: "account" },
    { key: "parent", label: "Thuộc loại", type: "list", list: "asset_category" },
  ],
  tool_category: [
    { key: "alloc_months", label: "Số kỳ phân bổ", type: "number" },
    { key: "account", label: "TK chờ phân bổ", type: "account" },
    { key: "expense_account", label: "TK chi phí", type: "account" },
  ],
  shipping_method: [{ key: "note", label: "Diễn giải" }],
  employee_group: [{ key: "note", label: "Diễn giải" }],
};

const VAT_OPTS: [string, string][] = [["", "Chưa xác định"], ["0", "0%"], ["5", "5%"], ["8", "8%"], ["10", "10%"], ["KCT", "Không chịu thuế"], ["KKKNT", "Không kê khai, tính nộp"]];

export const OBJECT_FIELDS: Field[] = [
  { key: "group", label: "Nhóm", type: "list", list: "object_group", group: "Thông tin chung" },
  { key: "province", label: "Tỉnh, thành phố", group: "Thông tin chung", hint: "Bỏ trống: lấy phần cuối của địa chỉ" },
  { key: "phone", label: "Điện thoại", group: "Thông tin chung" },
  { key: "email", label: "Email", group: "Thông tin chung" },
  { key: "website", label: "Website", group: "Thông tin chung" },
  { key: "legal_rep", label: "Người đại diện pháp luật", group: "Thông tin chung" },
  { key: "contact_name", label: "Người liên hệ", group: "Liên hệ" },
  { key: "contact_title", label: "Chức danh", group: "Liên hệ" },
  { key: "contact_phone", label: "Điện thoại liên hệ", group: "Liên hệ" },
  { key: "contact_email", label: "Email liên hệ", group: "Liên hệ" },
  { key: "payment_term", label: "Điều khoản thanh toán", type: "list", list: "payment_term", group: "Điều khoản" },
  { key: "due_days", label: "Số ngày được nợ", type: "number", group: "Điều khoản" },
  { key: "credit_limit", label: "Số nợ tối đa", type: "money", group: "Điều khoản" },
  { key: "term_class", label: "Kỳ hạn công nợ trên BCTC", type: "select", options: [["", "Ngắn hạn"], ["long", "Dài hạn (trên 12 tháng)"]], hint: "Bảng cân đối kế toán đưa số dư phải thu, phải trả, vay của đối tượng dài hạn vào các chỉ tiêu dài hạn (211, 212, 331, 332, 339).", group: "Điều khoản" },
  { key: "bank_number", label: "Số tài khoản ngân hàng", group: "Tài khoản ngân hàng" },
  { key: "bank_name", label: "Ngân hàng", type: "list", list: "bank", group: "Tài khoản ngân hàng" },
  { key: "bank_branch", label: "Chi nhánh", group: "Tài khoản ngân hàng" },
  { key: "note", label: "Ghi chú", type: "area", group: "Khác" },
];

export const EMPLOYEE_FIELDS: Field[] = [
  { key: "position", label: "Chức danh", group: "Thông tin chung" },
  { key: "dept", label: "Phòng ban", type: "dept", group: "Thông tin chung" },
  { key: "department", label: "Tổ, nhóm nhân viên", type: "list", list: "employee_group", group: "Thông tin chung" },
  { key: "phone", label: "Điện thoại", group: "Thông tin chung" },
  { key: "email", label: "Email", group: "Thông tin chung" },
  { key: "bank_number", label: "Số tài khoản ngân hàng", group: "Tài khoản ngân hàng" },
  { key: "bank_name", label: "Ngân hàng", type: "list", list: "bank", group: "Tài khoản ngân hàng" },
  { key: "bank_branch", label: "Chi nhánh", group: "Tài khoản ngân hàng" },
  { key: "note", label: "Ghi chú", type: "area", group: "Khác" },
];

export const ITEM_FIELDS: Field[] = [
  { key: "nature", label: "Tính chất", type: "select", options: [["goods", "Vật tư hàng hóa"], ["finished", "Thành phẩm"], ["material", "Nguyên vật liệu"], ["tool", "Công cụ dụng cụ"], ["service", "Dịch vụ"]], group: "Thông tin chung" },
  { key: "group", label: "Nhóm vật tư hàng hóa", type: "list", list: "item_group", group: "Thông tin chung" },
  { key: "default_warehouse", label: "Kho ngầm định", type: "warehouse", group: "Thông tin chung" },
  { key: "warranty", label: "Thời hạn bảo hành", group: "Thông tin chung" },
  { key: "origin", label: "Nguồn gốc", group: "Thông tin chung" },
  { key: "barcode", label: "Mã vạch", group: "Thông tin chung" },
  { key: "purchase_price", label: "Đơn giá mua gần nhất", type: "money", group: "Giá và thuế" },
  { key: "sale_price", label: "Đơn giá bán", type: "money", group: "Giá và thuế" },
  { key: "vat_rate", label: "Thuế suất GTGT", type: "select", options: VAT_OPTS, group: "Giá và thuế" },
  { key: "revenue_account", label: "TK doanh thu", type: "account", group: "Ngầm định" },
  { key: "discount_account", label: "TK giảm giá, chiết khấu", type: "account", group: "Ngầm định" },
  { key: "return_account", label: "TK hàng bán trả lại", type: "account", group: "Ngầm định" },
  { key: "conversions", label: "Đơn vị quy đổi", type: "units", group: "Tồn kho" },
  { key: "lot_tracked", label: "Theo dõi theo số lô", type: "select", options: [["1", "Bắt buộc ghi số lô khi nhập, xuất"]], group: "Tồn kho" },
  { key: "min_stock", label: "Số lượng tồn tối thiểu", type: "number", group: "Tồn kho" },
  { key: "max_stock", label: "Số lượng tồn tối đa", type: "number", group: "Tồn kho" },
  { key: "description", label: "Diễn giải khi mua, bán", type: "area", group: "Khác" },
];

export const WAREHOUSE_FIELDS: Field[] = [
  { key: "address", label: "Địa chỉ" },
  { key: "keeper", label: "Thủ kho", type: "employee" },
  { key: "account", label: "TK kho ngầm định", type: "account" },
  { key: "note", label: "Ghi chú", type: "area" },
];

export const COMPANY_FIELDS: Field[] = [
  { key: "english_name", label: "Tên tiếng Anh", group: "Thông tin chung" },
  { key: "short_name", label: "Tên viết tắt", group: "Thông tin chung" },
  { key: "business_line", label: "Lĩnh vực hoạt động", type: "select", options: [["", "Chưa chọn"], ["trade", "Thương mại"], ["service", "Dịch vụ"], ["production", "Sản xuất"], ["construction", "Xây lắp"]], group: "Thông tin chung" },
  { key: "province", label: "Tỉnh, thành phố", group: "Thông tin chung" },
  { key: "ward", label: "Xã, phường", group: "Thông tin chung" },
  { key: "phone", label: "Điện thoại", group: "Liên hệ" },
  { key: "fax", label: "Fax", group: "Liên hệ" },
  { key: "email", label: "Email", group: "Liên hệ" },
  { key: "website", label: "Website", group: "Liên hệ" },
  { key: "bank_number", label: "Số tài khoản ngân hàng", group: "Liên hệ" },
  { key: "bank_name", label: "Mở tại ngân hàng", group: "Liên hệ" },
  { key: "tax_agent", label: "Đại lý thuế", group: "Đại lý thuế" },
  { key: "tax_agent_tax_code", label: "MST đại lý thuế", group: "Đại lý thuế" },
  { key: "tax_agent_contract", label: "Hợp đồng đại lý thuế", group: "Đại lý thuế" },
];

export function checkExt(fields: Field[], d: Data): string {
  for (const f of shownFields(fields)) {
    const v = (d[f.key] ?? "").trim();
    if (!v) continue;
    if ((f.type === "number" || f.type === "money") && !/^-?\d+([.,]\d+)?$/.test(v.replace(/\./g, f.type === "money" ? "" : "."))) return `${f.label}: nhập số.`;
    if (/email/.test(f.key) && !/^[^@\s]+@[^@\s]+\.[^@\s]+$/.test(v)) return `${f.label} không đúng dạng.`;
    if (v.length > 2000) return `${f.label}: tối đa 2000 ký tự.`;
  }
  return "";
}

export function cleanExt(d: Data): Data {
  const out: Data = {};
  for (const [k, v] of Object.entries(d)) { const t = (v ?? "").trim(); if (t) out[k] = t; }
  return out;
}

export function useSideLists() {
  const r = useLoad(() => api.get<CatalogKind[]>("/catalog/lists").catch(() => [] as CatalogKind[]), []);
  return r.data ?? [];
}

export function useListPick(list: string) {
  const r = useLoad(() => (list ? api.get<CatalogRow[]>(`/catalog/lists/${list}`).catch(() => [] as CatalogRow[]) : Promise.resolve([] as CatalogRow[])), [list]);
  return useMemo<PickItem[]>(() => (r.data ?? []).filter((x) => x.active).map((x) => ({ value: x.code, code: x.code, name: x.name })), [r.data]);
}

function ListPick({ list, value, onChange }: { list: string; value: string; onChange: (v: string) => void }) {
  const items = useListPick(list);
  return <Picker items={items} value={value} onChange={onChange} placeholder="Chọn hoặc để trống" />;
}

function WarehousePick({ value, onChange }: { value: string; onChange: (v: string) => void }) {
  const { warehouses } = useStockCatalog();
  const items = useMemo(() => warehouses.filter((w) => w.active || w.code === value).map((w) => ({ value: w.code, code: w.code, name: w.name })), [warehouses, value]);
  return <Picker items={items} value={value} onChange={onChange} placeholder="Chọn kho" />;
}

function DeptPick({ value, onChange }: { value: string; onChange: (v: string) => void }) {
  const d = useLoad(() => api.get<{ kind: string; code: string; name: string; active: boolean }[]>("/dimensions").catch(() => []), []);
  const items = useMemo(() => (d.data ?? []).filter((x) => x.kind === "department" && (x.active || x.code === value)).map((x) => ({ value: x.code, code: x.code, name: x.name })), [d.data, value]);
  return <Picker items={items} value={value} onChange={onChange} placeholder="Chọn phòng ban" />;
}

function EmployeeName({ id, value, onChange }: { id: string; value: string; onChange: (v: string) => void }) {
  const { objects } = useApp();
  const emps = useMemo(() => objects.filter((o) => o.active && (o.kind === "employee" || o.roles?.some((r) => r.role === "employee" && r.active))), [objects]);
  return (
    <>
      <input id={id} list={id + "-list"} value={value} onChange={(e) => onChange(e.target.value)} placeholder="Chọn hoặc gõ tên" />
      <datalist id={id + "-list"}>{emps.map((o) => <option key={o.id} value={o.name}>{o.code}</option>)}</datalist>
    </>
  );
}

function UnitsEditor({ value, onChange }: { value: string; onChange: (v: string) => void }) {
  const [rows, setRows] = useState<UnitRow[]>(() => unitRows(value));
  const put = (r: UnitRow[]) => { setRows(r); onChange(joinUnits(r)); };
  return (
    <div className="unitrows">
      {rows.map((r, i) => (
        <div key={i} className="unitrow">
          1 <input aria-label={`Đơn vị quy đổi ${i + 1}`} className="u-w-90" value={r.unit} placeholder="thùng" onChange={(e) => put(rows.map((x, k) => (k === i ? { ...x, unit: e.target.value } : x)))} />
          {" = "}<input aria-label={`Hệ số quy đổi ${i + 1}`} className="num u-w-70" value={r.factor} placeholder="24" onChange={(e) => put(rows.map((x, k) => (k === i ? { ...x, factor: e.target.value } : x)))} /> đơn vị tính chính
          <button type="button" className="iconbtn small" aria-label={`Xóa đơn vị quy đổi ${i + 1}`} onClick={() => put(rows.filter((_, k) => k !== i))}><Icon name="trash" size={14} /></button>
        </div>
      ))}
      <button type="button" className="btn small" onClick={() => setRows([...rows, { unit: "", factor: "" }])}><Icon name="plus" size={13} /> Thêm đơn vị quy đổi</button>
    </div>
  );
}

export function ExtFields({ fields, data, set }: { fields: Field[]; data: Data; set: (d: Data) => void }) {
  const { leafAccounts } = useApp();
  const acc = useMemo(() => leafAccounts.map((a) => ({ value: a.code, code: a.code, name: a.name })), [leafAccounts]);
  const shown = shownFields(fields);
  const groups = [...new Set(shown.map((f) => f.group ?? ""))];
  const one = (f: Field) => {
    const v = data[f.key] ?? "";
    const ch = (x: string) => set({ ...data, [f.key]: x });
    switch (f.type) {
      case "account": return <Picker items={acc} value={v} onChange={ch} placeholder="Chọn tài khoản" />;
      case "list": return <ListPick list={f.list ?? ""} value={v} onChange={ch} />;
      case "select": return <select id={"ext-" + f.key} value={v} onChange={(e) => ch(e.target.value)}>{(f.options ?? []).map(([k, t]) => <option key={k} value={k}>{t}</option>)}</select>;
      case "area": return <textarea id={"ext-" + f.key} rows={2} value={v} onChange={(e) => ch(e.target.value)} />;
      case "warehouse": return <WarehousePick value={v} onChange={ch} />;
      case "dept": return <DeptPick value={v} onChange={ch} />;
      case "employee": return <EmployeeName id={"ext-" + f.key} value={v} onChange={ch} />;
      case "units": return <UnitsEditor value={v} onChange={ch} />;
      case "money": return <MoneyInput id={"ext-" + f.key} className="num" value={v ? parseMoney(v) : 0} onValue={(n) => ch(n ? String(n) : "")} />;
      default: return <input id={"ext-" + f.key} className={f.type === "number" ? "num" : undefined} value={v} placeholder={f.hint} onChange={(e) => ch(e.target.value)} />;
    }
  };
  const grid = (g: string) => (
    <div className="form2">
      {shown.filter((f) => (f.group ?? "") === g).map((f) => [<label key={f.key + "l"} htmlFor={f.type === "list" || f.type === "account" || f.type === "warehouse" || f.type === "units" || f.type === "dept" ? undefined : "ext-" + f.key}>{f.label}</label>, <div key={f.key}>{one(f)}</div>])}
    </div>
  );
  return (
    <>
      {groups.map((g, i) => {
        if (!g) return <div key="_">{grid(g)}</div>;
        if (i === 0) return <div key={g}><div className="formsection">{g}</div>{grid(g)}</div>;
        const n = shown.filter((f) => (f.group ?? "") === g && (data[f.key] ?? "").trim()).length;
        return (
          <details key={g} className="formfold">
            <summary className="formsection">{g}<span className="muted small">{n ? ` · ${n} ô đã nhập` : " · chưa nhập"}</span></summary>
            {grid(g)}
          </details>
        );
      })}
    </>
  );
}

function useBusy() {
  const [err, setErr] = useState("");
  const [busy, setBusy] = useState(false);
  const run = async (fn: () => Promise<unknown>) => {
    setBusy(true); setErr("");
    try { await fn(); toast("Đã cất thay đổi."); return true; } catch (e) { setErr(errText(e)); return false; } finally { setBusy(false); }
  };
  return { err, setErr, busy, run };
}

export function SideListsView({ list: fixed }: { list?: string } = {}) {
  const kinds = useSideLists();
  const [picked, setKind] = useState("unit");
  const kind = fixed ?? picked;
  const [q, setQ] = useState("");
  const [edit, setEdit] = useState<CatalogRow | "new" | null>(null);
  const list = useLoad(() => api.get<CatalogRow[]>(`/catalog/lists/${kind}`), [kind]);
  const label = kinds.find((k) => k.code === kind)?.label ?? "";
  const fields = LIST_FIELDS[kind] ?? [];
  const rows = (list.data ?? []).filter((r) => { const s = fold(q); return !s || fold(r.code).includes(s) || fold(r.name).includes(s); });
  const cols: Col<CatalogRow>[] = [
    { key: "code", title: "Mã", width: 130 },
    { key: "name", title: "Tên" },
    ...fields.filter((f) => f.type !== "area").slice(0, 3).map((f) => ({ key: f.key, title: f.label, width: 150, render: (r: CatalogRow) => r.data[f.key] ?? "" })),
    { key: "active", title: "Trạng thái", width: 120, render: (r) => (r.active ? "Đang theo dõi" : "Ngừng theo dõi") },
  ];
  if (list.error && /404|không tìm/i.test(list.error) && kinds.length === 0) return <div className="alert warn">Lõi VAB đang chạy chưa có danh mục phụ (cần lõi lô 101f trở lên).</div>;
  return (
    <div className="sideview">
      {!fixed && <div className="sidenav">
        {kinds.map((k) => <button key={k.code} className={k.code === kind ? "on" : ""} onClick={() => { setKind(k.code); setQ(""); }}>{k.label}</button>)}
      </div>}
      <div className="listpage grow">
        <div className="toolbar">
          <div className="searchbox"><Icon name="search" size={15} /><input value={q} onChange={(e) => setQ(e.target.value)} placeholder={`Tìm trong ${label.toLowerCase()}`} /></div>
          <div className="spacer" />
          <span className="muted small">{rows.length} dòng. Nhấp đúp để sửa.</span>
          <button className="btn primary" onClick={() => setEdit("new")}><Icon name="plus" size={15} /> Thêm</button>
        </div>
        <DataTable cols={cols} rows={rows} rowKey={(r) => r.code} onOpen={setEdit} loading={list.loading} error={list.error} empty={`Chưa có ${label.toLowerCase()}.`} />
      </div>
      {edit && <SideListDialog kind={kind} label={label} row={edit === "new" ? null : edit} onClose={() => setEdit(null)} onSaved={() => { setEdit(null); list.reload(); }} />}
    </div>
  );
}

function SideListDialog({ kind, label, row, onClose, onSaved }: { kind: string; label: string; row: CatalogRow | null; onClose: () => void; onSaved: () => void }) {
  const fields = LIST_FIELDS[kind] ?? [];
  const [f, setF] = useState({ code: row?.code ?? "", name: row?.name ?? "", active: row?.active ?? true });
  const [d, setD] = useState<Data>(row?.data ?? {});
  const s = useBusy();
  const save = async () => {
    if (!f.code.trim() || !f.name.trim()) return s.setErr("Cần nhập mã và tên.");
    if (/\s/.test(f.code.trim())) return s.setErr("Mã không có khoảng trắng.");
    const e = checkExt(fields, d);
    if (e) return s.setErr(e);
    const data = cleanExt(d);
    const ok = row
      ? await s.run(() => api.put(`/catalog/lists/${kind}/${encodeURIComponent(row.code)}`, { name: f.name.trim(), data, active: f.active }))
      : await s.run(() => api.post(`/catalog/lists/${kind}`, { code: f.code.trim(), name: f.name.trim(), data }));
    if (ok) onSaved();
  };
  const remove = async () => {
    if (!row || !(await askConfirm("Xóa", `Xóa ${row.code} khỏi ${label.toLowerCase()}? Các đối tượng, mặt hàng đang ghi mã này vẫn giữ chữ đã ghi.`, { ok: "Xóa", danger: true }))) return;
    if (await s.run(() => api.del(`/catalog/lists/${kind}/${encodeURIComponent(row.code)}`))) onSaved();
  };
  return (
    <Modal title={row ? `${label} ${row.code}` : `Thêm ${label.toLowerCase()}`} onClose={onClose} footer={<>
      {row && <button className="btn ghost" disabled={s.busy} onClick={remove}>Xóa</button>}
      <div className="spacer" />
      <button className="btn ghost" onClick={onClose}>Đóng</button><button className="btn primary" disabled={s.busy} onClick={save}>Cất</button></>}>
      {s.err && <div className="alert err">{s.err}</div>}
      <div className="form2">
        <label>Mã (*)</label><input value={f.code} disabled={!!row} autoFocus={!row} onChange={(e) => setF({ ...f, code: e.target.value })} />
        <label>Tên (*)</label><input value={f.name} onChange={(e) => setF({ ...f, name: e.target.value })} />
      </div>
      <ExtFields fields={fields} data={d} set={setD} />
      {row && <label className="chk u-mt-10"><input type="checkbox" checked={!f.active} onChange={(e) => setF({ ...f, active: !e.target.checked })} /> Ngừng theo dõi</label>}
    </Modal>
  );
}

export type ExtKind = "object" | "item" | "warehouse" | "account" | "asset";
export function useExt(kind: ExtKind) {
  const r = useLoad(() => api.get<ExtRow[]>(`/catalog/ext/${kind}`).catch(softEmpty<ExtRow[]>([])), [kind]);
  const map = useMemo(() => new Map((r.data ?? []).map((x) => [x.key, x.data])), [r.data]);
  return { map, reload: r.reload, error: r.error };
}

export async function saveExt(kind: ExtKind, key: string, data: Data): Promise<void> {
  await api.put(`/catalog/ext/${kind}/${encodeURIComponent(key)}`, { data: cleanExt(data) });
}

export function objectFields(kind: ObjectKind): Field[] {
  return kind === "employee" ? EMPLOYEE_FIELDS : OBJECT_FIELDS;
}

export const METHOD: Record<string, string> = { moving_average: "Bình quân tức thời", period_average: "Bình quân cuối kỳ", fifo: "Nhập trước xuất trước", specific: "Đích danh" };
const NATURE: Record<string, string> = Object.fromEntries(ITEM_FIELDS[0].options ?? []);

export function ItemsCatalogView() {
  const { items, reload, loading, error } = useStockCatalog();
  const ext = useExt("item");
  const [q, setQ] = useState(hashQuery);
  const [group, setGroup] = useState("");
  const [onlyActive, setOnlyActive] = useState(true);
  const [edit, setEdit] = useState<StockItem | "new" | null>(null);
  const [merging, setMerging] = useState<StockItem | null>(null);
  const groups = useListPick("item_group");
  const rows = items.filter((r) => {
    const s = fold(q);
    const d = ext.map.get(r.code) ?? {};
    return (!onlyActive || r.active) && (!group || d.group === group) && (!s || fold(r.code).includes(s) || fold(r.name).includes(s) || (d.barcode ?? "").includes(s));
  });
  const cols: Col<StockItem>[] = [
    { key: "c", title: "Mã", width: 120, render: (r) => r.code },
    { key: "n", title: "Tên", render: (r) => r.name },
    { key: "t", title: "Tính chất", width: 140, render: (r) => NATURE[ext.map.get(r.code)?.nature ?? "goods"] ?? "" },
    { key: "g", title: "Nhóm", width: 130, render: (r) => ext.map.get(r.code)?.group ?? "" },
    { key: "u", title: "ĐVT", width: 70, render: (r) => r.unit },
    { key: "m", title: "Cách tính giá", width: 160, render: (r) => METHOD[r.method] ?? r.method },
    { key: "i", title: "TK kho", width: 80, render: (r) => r.inventory_account },
    { key: "a", title: "Trạng thái", width: 120, render: (r) => (r.active ? "Đang theo dõi" : "Ngừng theo dõi") },
    { key: "e", title: "", width: 60, render: (r) => <button className="btn ghost small" aria-label={`Sửa mặt hàng ${r.code}`} onClick={(e) => { e.stopPropagation(); setEdit(r); }}>Sửa</button> },
  ];
  return (
    <div className="listpage">
      <LoadErr what="danh mục vật tư, hàng hóa" error={error} onRetry={reload} />
      <LoadErr what="thông tin thêm của danh mục, nên chưa mở để sửa được" error={ext.error} onRetry={ext.reload} />
      <div className="toolbar">
        <div className="searchbox"><Icon name="search" size={15} /><input value={q} onChange={(e) => setQ(e.target.value)} placeholder="Tìm mã, tên, mã vạch" /></div>
        <select aria-label="Lọc nhóm" value={group} onChange={(e) => setGroup(e.target.value)}><option value="">Tất cả nhóm</option>{groups.map((g) => <option key={g.value} value={g.value}>{g.name}</option>)}</select>
        <label className="chk"><input type="checkbox" checked={onlyActive} onChange={(e) => setOnlyActive(e.target.checked)} /> Chỉ đang theo dõi</label>
        <div className="spacer" />
        <span className="muted small">{rows.length} mặt hàng. Bấm Sửa hoặc nhấp đúp để sửa.</span>
        <button className="btn primary" onClick={() => setEdit("new")}><Icon name="plus" size={15} /> Thêm</button>
      </div>
      <DataTable cols={cols} rows={rows} rowKey={(r) => r.code} onOpen={setEdit} loading={loading} empty={error ? "Chưa tải được danh mục." : "Chưa có vật tư, hàng hóa."} />
      {edit && !ext.error && <ItemDialog item={edit === "new" ? null : edit} data={edit === "new" ? {} : ext.map.get(edit.code) ?? {}} onClose={() => setEdit(null)} onSaved={() => { setEdit(null); reload(); ext.reload(); }} onMerge={edit !== "new" && edit.active && edit.method !== "specific" ? () => { setMerging(edit); setEdit(null); } : undefined} />}
      {merging && <MergeDialog kind="item" from={merging} candidates={items.filter((i) => i.active && i.code !== merging.code && i.method !== "specific" && i.unit.trim().toLowerCase() === merging.unit.trim().toLowerCase())} onClose={() => setMerging(null)} onDone={() => { setMerging(null); reload(); }} />}
    </div>
  );
}

export const NATURE_STOCK: Record<string, string[]> = { goods: ["156", "152", "153", "151", "157", "158"], material: ["152", "151", "157", "158"], tool: ["153", "151", "157", "158"], finished: ["155", "157", "158"] };
type Leaf = { code: string }[];
export function leafFor(p: string, leaf: Leaf): string {
  const all = leaf.filter((a) => a.code.startsWith(p));
  return all.length === 1 ? all[0].code : all.some((a) => a.code === p) ? p : "";
}
export const stockAccountOf = (nature: string, leaf: Leaf) => leafFor((NATURE_STOCK[nature] ?? NATURE_STOCK.goods)[0], leaf);

export function ItemDialog({ item, data, onClose, onSaved, onMerge }: { item: StockItem | null; data: Data; onClose: () => void; onSaved: () => void; onMerge?: () => void }) {
  const { leafAccounts } = useApp();
  const accPick = useMemo(() => leafAccounts.map((a) => ({ value: a.code, code: a.code, name: a.name })), [leafAccounts]);
  const units = useListPick("unit");
  const [f, setF] = useState({ code: item?.code ?? "", name: item?.name ?? "", unit: item?.unit ?? "", method: item?.method ?? "moving_average", inv: item?.inventory_account ?? stockAccountOf("goods", leafAccounts), cogs: item?.cogs_account ?? leafFor("632", leafAccounts) });
  const [d, setD] = useState<Data>({ nature: "goods", ...data });
  const [invTouched, setInvTouched] = useState(!!item);
  const nature = String(d.nature ?? "goods");
  useEffect(() => { if (!invTouched) setF((x) => ({ ...x, inv: stockAccountOf(nature, leafAccounts) })); }, [nature, invTouched, leafAccounts]);
  const oddStock = f.inv && nature !== "service" && !(NATURE_STOCK[nature] ?? ["15"]).some((p) => f.inv.startsWith(p));
  const s = useBusy();
  const save = async () => {
    if (!f.code.trim() || !f.name.trim()) return s.setErr("Cần nhập mã và tên.");
    if (!f.unit.trim()) return s.setErr("Cần nhập đơn vị tính.");
    if (!f.inv || !f.cogs) return s.setErr("Chọn TK kho và TK giá vốn.");
    const e = checkExt(ITEM_FIELDS, d) || checkUnits(d.conversions, f.unit);
    if (e) return s.setErr(e);
    const body = { name: f.name.trim(), unit: f.unit.trim(), method: f.method, inventory_account: f.inv, cogs_account: f.cogs };
    const ok = await s.run(async () => {
      if (item) await api.put(`/stock/items/${encodeURIComponent(item.code)}`, body);
      else await api.post("/stock/items", { ...body, code: f.code.trim() });
      await saveExt("item", item?.code ?? f.code.trim(), d);
    });
    if (ok) onSaved();
  };
  const toggle = async () => {
    if (item?.active && !(await askWide("Ngừng theo dõi", `Ngừng theo dõi vật tư, hàng hóa ${item.code} ${item.name}. Mã vẫn còn trên chứng từ đã lập, nhưng không chọn được cho chứng từ mới cho tới khi dùng lại.`, { ok: "Ngừng theo dõi" }))) return;
    if (item && (await s.run(() => api.put(`/stock/items/${encodeURIComponent(item.code)}/active`, { active: !item.active })))) onSaved();
  };
  return (
    <Modal wide title={item ? `Vật tư hàng hóa ${item.code}` : "Thêm vật tư hàng hóa"} onClose={onClose} footer={<>
      {item && <button className="btn ghost" disabled={s.busy} onClick={toggle}>{item.active ? "Ngừng theo dõi" : "Theo dõi lại"}</button>}
      {onMerge && <button className="btn ghost" disabled={s.busy} onClick={onMerge}>Gộp vào mã khác</button>}
      <div className="spacer" />
      <button className="btn ghost" onClick={onClose}>Đóng</button><button className="btn primary" disabled={s.busy} onClick={save}>Cất</button></>}>
      {s.err && <div className="alert err">{s.err}</div>}
      <div className="form2">
        <label>Mã (*)</label><input value={f.code} disabled={!!item} autoFocus={!item} onChange={(e) => setF({ ...f, code: e.target.value })} />
        <label>Tên (*)</label><input value={f.name} onChange={(e) => setF({ ...f, name: e.target.value })} />
        <label>Đơn vị tính (*)</label>
        <div className="row"><input value={f.unit} list="vab-units" onChange={(e) => setF({ ...f, unit: e.target.value })} placeholder="cái, kg, hộp" /><datalist id="vab-units">{units.map((u) => <option key={u.value} value={u.name} />)}</datalist></div>
        <label>Cách tính giá xuất</label>
        <select aria-label="Cách tính giá xuất" disabled={!!item?.has_moves} title={item?.has_moves ? "Mặt hàng đã có phát sinh kho nên không đổi được cách tính giá" : undefined} value={f.method} onChange={(e) => setF({ ...f, method: e.target.value })}>{Object.keys(METHOD).map((m) => <option key={m} value={m}>{METHOD[m]}</option>)}</select>
        <label>TK kho</label><div><Picker label="TK kho" items={accPick} value={f.inv} onChange={(v) => { setInvTouched(true); setF({ ...f, inv: v }); }} />{oddStock && <div className="warn small">Tính chất {String(NATURE[nature] ?? "").toLowerCase()} thường theo dõi ở TK {(NATURE_STOCK[nature] ?? []).slice(0, 1)}.</div>}</div>
        <label>TK giá vốn</label><Picker label="TK giá vốn" items={accPick} value={f.cogs} onChange={(v) => setF({ ...f, cogs: v })} />
      </div>
      {item && <p className="muted small">{item.has_moves ? "Mặt hàng đã có phát sinh kho nên khóa cách tính giá; cần cách khác thì tạo mã mới." : "Cách tính giá chỉ đổi được khi mặt hàng chưa có phát sinh kho."} Đổi TK kho chỉ áp dụng cho chứng từ lập sau.</p>}
      <ExtFields fields={ITEM_FIELDS} data={d} set={setD} />
    </Modal>
  );
}

export function WarehousesCatalogView() {
  const { warehouses, reload, loading, error } = useStockCatalog();
  const ext = useExt("warehouse");
  const [edit, setEdit] = useState<Warehouse | "new" | null>(null);
  const cols: Col<Warehouse>[] = [
    { key: "c", title: "Mã kho", width: 130, render: (r) => r.code },
    { key: "n", title: "Tên kho", render: (r) => r.name },
    { key: "d", title: "Địa chỉ", render: (r) => ext.map.get(r.code)?.address ?? "" },
    { key: "k", title: "Thủ kho", width: 160, render: (r) => ext.map.get(r.code)?.keeper ?? "" },
    { key: "a", title: "Trạng thái", width: 120, render: (r) => (r.active ? "Đang theo dõi" : "Ngừng theo dõi") },
    { key: "e", title: "", width: 60, render: (r) => <button className="btn ghost small" aria-label={`Sửa kho ${r.code}`} onClick={(e) => { e.stopPropagation(); setEdit(r); }}>Sửa</button> },
  ];
  return (
    <div className="listpage">
      <LoadErr what="danh mục kho" error={error} onRetry={reload} />
      <LoadErr what="thông tin thêm của danh mục, nên chưa mở để sửa được" error={ext.error} onRetry={ext.reload} />
      <div className="toolbar"><div className="spacer" /><span className="muted small">Bấm Sửa hoặc nhấp đúp để sửa.</span><button className="btn primary" onClick={() => setEdit("new")}><Icon name="plus" size={15} /> Thêm kho</button></div>
      <DataTable cols={cols} rows={warehouses} rowKey={(r) => r.code} onOpen={setEdit} loading={loading} empty={error ? "Chưa tải được danh mục." : "Chưa có kho."} />
      {edit && !ext.error && <WarehouseDialog wh={edit === "new" ? null : edit} data={edit === "new" ? {} : ext.map.get(edit.code) ?? {}} onClose={() => setEdit(null)} onSaved={() => { setEdit(null); reload(); ext.reload(); }} />}
    </div>
  );
}

export function WarehouseDialog({ wh, data, onClose, onSaved }: { wh: Warehouse | null; data: Data; onClose: () => void; onSaved: () => void }) {
  const [f, setF] = useState({ code: wh?.code ?? "", name: wh?.name ?? "" });
  const [d, setD] = useState<Data>(data);
  const s = useBusy();
  const save = async () => {
    if (!f.code.trim() || !f.name.trim()) return s.setErr("Cần nhập mã và tên kho.");
    const ok = await s.run(async () => {
      if (wh) await api.put(`/stock/warehouses/${encodeURIComponent(wh.code)}`, { name: f.name.trim() });
      else await api.post("/stock/warehouses", { code: f.code.trim(), name: f.name.trim() });
      await saveExt("warehouse", wh?.code ?? f.code.trim(), d);
    });
    if (ok) onSaved();
  };
  const toggle = async () => {
    if (wh?.active && !(await askWide("Ngừng theo dõi", `Ngừng theo dõi kho ${wh.code} ${wh.name}. Mã vẫn còn trên chứng từ đã lập, nhưng không chọn được cho chứng từ mới cho tới khi dùng lại.`, { ok: "Ngừng theo dõi" }))) return;
    if (wh && (await s.run(() => api.put(`/stock/warehouses/${encodeURIComponent(wh.code)}/active`, { active: !wh.active })))) onSaved();
  };
  return (
    <Modal title={wh ? `Kho ${wh.code}` : "Thêm kho"} onClose={onClose} footer={<>
      {wh && <button className="btn ghost" disabled={s.busy} onClick={toggle}>{wh.active ? "Ngừng theo dõi" : "Theo dõi lại"}</button>}
      <div className="spacer" />
      <button className="btn ghost" onClick={onClose}>Đóng</button><button className="btn primary" disabled={s.busy} onClick={save}>Cất</button></>}>
      {s.err && <div className="alert err">{s.err}</div>}
      <div className="form2">
        <label>Mã kho (*)</label><input value={f.code} disabled={!!wh} autoFocus={!wh} onChange={(e) => setF({ ...f, code: e.target.value })} />
        <label>Tên kho (*)</label><input value={f.name} onChange={(e) => setF({ ...f, name: e.target.value })} />
      </div>
      <ExtFields fields={WAREHOUSE_FIELDS} data={d} set={setD} />
    </Modal>
  );
}

export interface CompanyView { name: string; tax_code: string; address: string; regime: string; rule_package: string; fy_start_month: number; books_start_date: string; functional_currency: string; foreign_enabled: boolean; vat_method: string; vat_period: string; extra: Data }
const REGIME = REGIME_NAMES;
const VAT_METHOD: Record<string, string> = { deduction: "Khấu trừ", direct: "Trực tiếp trên doanh thu", direct_revenue: "Trực tiếp trên doanh thu" };
const VAT_PERIOD: Record<string, string> = { month: "Tháng", quarter: "Quý" };

export function checkTaxCode(s: string): string {
  return taxCodeError(s);
}

export function CompanyInfoView() {
  const { me } = useApp();
  const c = useLoad(() => api.get<CompanyView>("/company"), []);
  const [f, setF] = useState<{ name: string; tax_code: string; address: string; foreign_enabled: boolean } | null>(null);
  const [d, setD] = useState<Data>({});
  const [msg, setMsg] = useState("");
  const s = useBusy();
  const v = c.data;
  if (c.error) return <div className="alert warn">{/404|không tìm/i.test(c.error) ? "Lõi VAB đang chạy chưa có màn hình thông tin doanh nghiệp (cần lõi lô 101f trở lên)." : c.error}</div>;
  if (!v) return <div className="muted">Đang tải…</div>;
  const form = f ?? { name: v.name, tax_code: v.tax_code, address: v.address, foreign_enabled: v.foreign_enabled };
  const data = f ? d : v.extra;
  const edit = (p: Partial<typeof form>) => { if (!f) setD(v.extra); setF({ ...form, ...p }); };
  const editD = (x: Data) => { if (!f) setF(form); setD(x); };
  const canEdit = me.is_admin || me.grants.some((g) => g.function === "settings" && (g.actions & 4) !== 0);
  const save = async () => {
    setMsg("");
    if (!form.name.trim()) return s.setErr("Cần nhập tên doanh nghiệp.");
    const e = checkTaxCode(form.tax_code) || checkExt(COMPANY_FIELDS, data);
    if (e) return s.setErr(e);
    if (await s.run(() => api.put("/company", { name: form.name.trim(), tax_code: normalizeTaxCode(form.tax_code), address: form.address.trim(), extra: cleanExt(data), ...(form.foreign_enabled !== v.foreign_enabled ? { foreign_enabled: form.foreign_enabled } : {}) }))) {
      setF(null); setMsg("Đã cất thông tin doanh nghiệp."); resetPrintHeader(); c.reload();
    }
  };
  return (
    <div className="listpage">
      <div className="toolbar">
        <div className="tlabel">Thông tin in trên chứng từ, sổ sách và báo cáo. Sửa trực tiếp các ô rồi bấm Cất.</div>
        <div className="spacer" />
        <Act note={f ? "Có thay đổi chưa cất" : "Sửa trực tiếp các ô rồi cất. In trên chứng từ, sổ sách, báo cáo"}>{f && <button className="btn ghost" onClick={() => { setF(null); s.setErr(""); }}>Hủy thay đổi</button>}
        {canEdit && <button className="btn primary" disabled={!f || s.busy} onClick={save}>Cất</button>}</Act>
      </div>
      {s.err && <div className="alert err">{s.err}</div>}
      {msg && <div className="alert ok">{msg}</div>}
      <div className="dashrow">
        <div className="panel">
          <div className="panelhead">Doanh nghiệp</div>
          <div className="form2">
            <label>Tên doanh nghiệp (*)</label><input value={form.name} disabled={!canEdit} onChange={(e) => edit({ name: e.target.value })} />
            <label>Mã số thuế</label><input value={form.tax_code} disabled={!canEdit} onChange={(e) => edit({ tax_code: e.target.value })} />
            <label>Địa chỉ</label><input value={form.address} disabled={!canEdit} onChange={(e) => edit({ address: e.target.value })} />
          </div>
          <ExtFields fields={COMPANY_FIELDS} data={data} set={editD} />
        </div>
        <div className="panel">
          <div className="panelhead">Chế độ kế toán đang dùng</div>
          <div className="form2">
            <label>Chế độ kế toán</label><div>{REGIME[v.regime] ?? v.regime}</div>
            <label>Năm tài chính bắt đầu</label><div>Tháng {v.fy_start_month}</div>
            <label>Ngày bắt đầu hạch toán</label><div>{dmy(v.books_start_date)}</div>
            <label>Đồng tiền hạch toán</label><div>{v.functional_currency}</div>
            <label>Có phát sinh ngoại tệ</label>
            <div><input type="checkbox" aria-label="Có phát sinh ngoại tệ" checked={form.foreign_enabled} disabled={!canEdit} onChange={(e) => edit({ foreign_enabled: e.target.checked })} /> {form.foreign_enabled ? "Có (chứng từ có ô loại tiền và tỷ giá)" : "Không"}</div>
            <label>Phương pháp tính thuế GTGT</label><div>{VAT_METHOD[v.vat_method] ?? v.vat_method}</div>
            <label>Kỳ kê khai GTGT</label><div>{VAT_PERIOD[v.vat_period] ?? v.vat_period}</div>
          </div>
          <p className="muted small">Trừ tùy chọn ngoại tệ, các thông số này đã dùng để ghi sổ nên không đổi ở đây. Đã có chứng từ ngoại tệ thì không tắt được tùy chọn ngoại tệ. Muốn đổi chế độ kế toán hoặc ngày bắt đầu, tạo tệp dữ liệu mới.</p>
        </div>
      </div>
    </div>
  );
}

export interface NumberRuleView { code: string; name: string; pattern: string; reset: string; start_value: number; active: boolean; voucher_types: { voucher_type: string; name: string }[]; counters: { bucket: string; next_value: number }[] }
const RESET: Record<string, string> = { never: "Không đặt lại", year: "Đặt lại mỗi năm", month: "Đặt lại mỗi tháng" };

export function previewNumber(pattern: string, date: string, seq: number): { text: string; error: string } {
  const [y = "2026", m = "01"] = date.split("-");
  let out = "";
  let hasSeq = false;
  for (let i = 0; i < pattern.length; i++) {
    const c = pattern[i];
    if (c !== "{") { if (c === "}") return { text: "", error: "Thừa dấu }." }; out += c; continue; }
    const j = pattern.indexOf("}", i);
    if (j < 0) return { text: "", error: "Thiếu dấu }." };
    const t = pattern.slice(i + 1, j);
    i = j;
    if (t === "yyyy") out += y;
    else if (t === "yy") out += y.slice(2);
    else if (t === "mm") out += m;
    else if (/^seq:\d+$/.test(t)) {
      const n = Number(t.slice(4));
      if (n < 1 || n > 10) return { text: "", error: "Độ rộng {seq:n} từ 1 đến 10." };
      if (hasSeq) return { text: "", error: "Chỉ có một {seq:n}." };
      hasSeq = true;
      out += String(seq).padStart(n, "0");
    } else return { text: "", error: `Không hiểu {${t}}. Dùng {yyyy}, {yy}, {mm}, {seq:n}.` };
  }
  if (!hasSeq) return { text: "", error: "Mẫu cần có {seq:n} (phần số tăng dần)." };
  return { text: out, error: "" };
}

export function NumberRulesView() {
  const list = useLoad(() => api.get<NumberRuleView[]>("/number-rules"), []);
  const [edit, setEdit] = useState<NumberRuleView | null>(null);
  const cols: Col<NumberRuleView>[] = [
    { key: "code", title: "Mã quy tắc", width: 110 },
    { key: "name", title: "Tên" },
    { key: "types", title: "Loại chứng từ", render: (r) => r.voucher_types.map((t) => t.voucher_type).join(", ") },
    { key: "pattern", title: "Mẫu số", width: 170, render: (r) => <code>{r.pattern}</code> },
    { key: "reset", title: "Đặt lại", width: 140, render: (r) => RESET[r.reset] ?? r.reset },
    { key: "next", title: "Số tiếp theo", width: 150, render: (r) => { const c = r.counters[r.counters.length - 1]; return previewNumber(r.pattern, new Date().toISOString().slice(0, 10), c?.next_value ?? r.start_value).text; } },
  ];
  if (list.error && /404|không tìm/i.test(list.error)) return <div className="alert warn">Lõi VAB đang chạy chưa có danh sách quy tắc đánh số (cần lõi lô 101f trở lên).</div>;
  return (
    <div className="listpage">
      <div className="toolbar"><div className="tlabel">Số chứng từ tự tăng theo từng loại chứng từ. Nhấp đúp để sửa mẫu.</div><div className="spacer" /></div>
      <DataTable cols={cols} rows={list.data ?? []} rowKey={(r) => r.code} onOpen={setEdit} loading={list.loading} error={list.error} />
      {edit && <NumberRuleDialog rule={edit} onClose={() => setEdit(null)} onSaved={() => { setEdit(null); list.reload(); }} />}
    </div>
  );
}

function NumberRuleDialog({ rule, onClose, onSaved }: { rule: NumberRuleView; onClose: () => void; onSaved: () => void }) {
  const [f, setF] = useState({ pattern: rule.pattern, reset: rule.reset });
  const s = useBusy();
  const today = new Date().toISOString().slice(0, 10);
  const pv = previewNumber(f.pattern, today, rule.counters[rule.counters.length - 1]?.next_value ?? rule.start_value);
  const save = async () => {
    if (pv.error) return s.setErr(pv.error);
    if (f.reset !== "never" && f.reset === "month" && !/\{mm\}/.test(f.pattern)) return s.setErr("Đặt lại mỗi tháng thì mẫu cần có {mm} để số không trùng giữa các tháng.");
    if (f.reset === "year" && !/\{yy(yy)?\}/.test(f.pattern)) return s.setErr("Đặt lại mỗi năm thì mẫu cần có {yyyy} hoặc {yy}.");
    if (await s.run(() => api.put(`/number-rules/${encodeURIComponent(rule.code)}`, { pattern: f.pattern, reset: f.reset }))) onSaved();
  };
  return (
    <Modal title={`Quy tắc đánh số ${rule.code}`} onClose={onClose} footer={<><div className="spacer" /><button className="btn ghost" onClick={onClose}>Đóng</button><button className="btn primary" disabled={s.busy} onClick={save}>Cất</button></>}>
      {s.err && <div className="alert err">{s.err}</div>}
      <div className="form2">
        <label>Loại chứng từ</label><div>{rule.voucher_types.map((t) => `${t.voucher_type} (${t.name})`).join(", ") || "Chưa gắn loại chứng từ"}</div>
        <label>Mẫu số</label><input value={f.pattern} onChange={(e) => setF({ ...f, pattern: e.target.value })} />
        <label>Đặt lại số</label><select value={f.reset} onChange={(e) => setF({ ...f, reset: e.target.value })}>{Object.entries(RESET).map(([k, t]) => <option key={k} value={k}>{t}</option>)}</select>
        <label>Ví dụ</label><div>{pv.error ? <span className="errc">{pv.error}</span> : <b>{pv.text}</b>}</div>
      </div>
      <p className="muted small">{"{yyyy}"} năm 4 số, {"{yy}"} năm 2 số, {"{mm}"} tháng, {"{seq:5}"} số thứ tự 5 chữ số. Ví dụ PT{"{yy}{mm}"}-{"{seq:4}"}.</p>
      {rule.counters.length > 0 && <p className="muted small">Số đang chờ cấp: {rule.counters.map((c) => `${c.bucket || "chung"}: ${c.next_value}`).join("; ")}.</p>}
    </Modal>
  );
}

export interface OpeningInvoiceRow { id: number; account: string; object_code: string; object_name: string; invoice_no: string; invoice_date: string; due_date: string; amount: number; note: string; currency?: string | null; original?: number | null; rate?: string | null }
export interface InvLine { k: string; obj: string; no: string; date: string; due: string; amount: number; note: string; cur?: string; original?: number; rate?: string }

export function withConverted(l: InvLine, p: Partial<InvLine>, minor: number): InvLine {
  const next = { ...l, ...p };
  const dong = (x: InvLine) => fxConvert(x.original ?? 0, minor, rateParse(x.rate ?? ""));
  if (next.cur && (l.amount === 0 || l.amount === dong(l)) && dong(next)) next.amount = dong(next);
  return next;
}

export function checkInvoiceLines(lines: InvLine[], objCodes: Set<string>, booksStart: string): string {
  const seen = new Set<string>();
  for (const [i, l] of lines.entries()) {
    const n = i + 1;
    if (!l.obj) return `Dòng ${n}: chọn đối tượng.`;
    if (!objCodes.has(l.obj)) return `Dòng ${n}: không có đối tượng ${l.obj}.`;
    if (!l.no.trim()) return `Dòng ${n}: nhập số hóa đơn.`;
    if (!/^\d{4}-\d{2}-\d{2}$/.test(l.date)) return `Dòng ${n}: nhập ngày hóa đơn.`;
    if (booksStart && l.date > booksStart) return `Dòng ${n}: ngày hóa đơn phải không sau ngày bắt đầu hạch toán (${dmy(booksStart)}).`;
    if (l.due && l.due < l.date) return `Dòng ${n}: hạn thanh toán trước ngày hóa đơn.`;
    if (l.cur && !(l.original && l.original > 0)) return `Dòng ${n}: nhập số còn nợ theo ${l.cur}.`;
    if (l.cur && !(Number(rateParse(l.rate ?? "")) > 0)) return `Dòng ${n}: nhập tỷ giá ${l.cur}.`;
    if (!(l.amount > 0)) return `Dòng ${n}: số còn nợ phải lớn hơn 0.`;
    const key = `${l.obj}|${l.no.trim()}|${l.date}`;
    if (seen.has(key)) return `Dòng ${n}: trùng hóa đơn ${l.no} của ${l.obj}.`;
    seen.add(key);
  }
  return "";
}

export function invoiceRecon(lines: { obj: string; amount: number }[], balances: Map<string, number>): { obj: string; invoices: number; balance: number; diff: number }[] {
  const sum = new Map<string, number>();
  for (const l of lines) sum.set(l.obj, (sum.get(l.obj) ?? 0) + l.amount);
  const keys = new Set([...sum.keys(), ...balances.keys()]);
  return [...keys].sort().map((obj) => { const invoices = sum.get(obj) ?? 0; const balance = balances.get(obj) ?? 0; return { obj, invoices, balance, diff: invoices - balance }; }).filter((r) => r.diff !== 0);
}

export function OpeningInvoices({ view, canEdit }: { view: { date: string; lines: { account_code: string; object_code?: string | null; side: string; amount: number; balancing?: boolean }[] } | null; canEdit: boolean }) {
  const { leafAccounts, objects } = useApp();
  const tracked = useMemo(() => leafAccounts.filter((a) => a.object_kind && /^[1-4]/.test(a.code)), [leafAccounts]);
  const [acc, setAcc] = useState(() => tracked.find((a) => a.code.startsWith("131"))?.code ?? tracked[0]?.code ?? "");
  const all = useLoad(() => api.get<OpeningInvoiceRow[]>("/opening/invoices"), []);
  const [lines, setLines] = useState<InvLine[] | null>(null);
  const [msg, setMsg] = useState("");
  const s = useBusy();
  const a = tracked.find((x) => x.code === acc);
  const objPick = useMemo(() => objects.filter((o) => o.active && (!a?.object_kind || o.kind === a.object_kind || o.roles?.some((r) => r.role === a.object_kind && r.active))).map((o) => ({ value: o.code, code: o.code, name: o.name })), [objects, a]);
  const objCodes = useMemo(() => new Set(objects.map((o: AccObject) => o.code)), [objects]);
  const saved = useMemo(() => (all.data ?? []).filter((r) => r.account === acc).map((r) => ({ k: uid(), obj: r.object_code, no: r.invoice_no, date: r.invoice_date, due: r.due_date, amount: r.amount, note: r.note, cur: r.currency ?? "", original: r.original ?? 0, rate: rateText(r.rate) })), [all.data, acc]);
  const rows = lines ?? saved;
  const { on: fxOn, list: curs, minorOf } = useCurrencies();
  const withFx = (fxOn && curs.length > 0) || rows.some((l) => l.cur);
  const balances = useMemo(() => {
    const m = new Map<string, number>();
    for (const l of view?.lines ?? []) {
      if (l.account_code !== acc || !l.object_code || l.balancing) continue;
      m.set(l.object_code, (m.get(l.object_code) ?? 0) + (l.side === "debit" ? l.amount : -l.amount));
    }
    const credit = [...m.values()].reduce((x, y) => x + y, 0) < 0;
    return new Map([...m].map(([k, v]) => [k, credit ? -v : v]));
  }, [view, acc]);
  const recon = invoiceRecon(rows, balances);
  if (all.error && /404|không tìm/i.test(all.error)) return <div className="alert warn">Lõi VAB đang chạy chưa có công nợ đầu kỳ theo hóa đơn (cần lõi lô 101f trở lên).</div>;
  const set = (k: string, p: Partial<InvLine>) => setLines(rows.map((l) => (l.k === k ? withConverted(l, p, minorOf(p.cur ?? l.cur ?? "")) : l)));
  const add = () => setLines([...rows, { k: uid(), obj: "", no: "", date: view?.date ?? "", due: "", amount: 0, note: "" }]);
  const del = (k: string) => setLines(rows.filter((l) => l.k !== k));
  const total = rows.reduce((x, l) => x + l.amount, 0);
  const save = async () => {
    setMsg("");
    const e = checkInvoiceLines(rows, objCodes, view?.date ?? "");
    if (e) return s.setErr(e);
    const body = { account: acc, lines: rows.map((l) => ({ object_code: l.obj, invoice_no: l.no.trim(), invoice_date: l.date, due_date: l.due, amount: l.amount, note: l.note.trim(), ...(l.cur ? { currency: l.cur, original: l.original, rate: rateParse(l.rate ?? "") } : {}) })) };
    if (await s.run(() => api.put("/opening/invoices", body))) { setLines(null); setMsg(`Đã cất ${rows.length} hóa đơn công nợ đầu kỳ của TK ${acc}.`); all.reload(); }
  };
  return (
    <div className="listpage">
      <div className="toolbar">
        <label className="tlabel">Tài khoản</label>
        <select aria-label="Tài khoản" value={acc} onChange={(e) => { const v = e.target.value; void (async () => { if (lines && !(await askConfirm("Đổi tài khoản", "Bỏ các thay đổi chưa cất?", { ok: "Bỏ thay đổi" }))) return; setLines(null); setAcc(v); })(); }}>{tracked.map((x) => <option key={x.code} value={x.code}>{x.code} {x.name}</option>)}</select>
        <div className="spacer" />
        <span className="muted small">{rows.length} hóa đơn · tổng {moneyZ(total)}</span>
        {canEdit && <button className="btn" onClick={add}><Icon name="plus" size={15} /> Thêm dòng</button>}
        <Act note={lines ? "Có thay đổi chưa cất" : <>{rows.length} hóa đơn, tổng <b>{moneyZ(total)}</b></>}>{canEdit && <button className="btn primary" disabled={!lines || s.busy} onClick={() => void save()}>Cất</button>}</Act>
      </div>
      <p className="muted small">Nhập từng hóa đơn còn nợ tại ngày bắt đầu hạch toán để theo dõi tuổi nợ, hạn thanh toán và đối trừ chứng từ. Tổng theo đối tượng nên bằng số dư đầu kỳ đã nhập ở tab công nợ.</p>
      {s.err && <div className="alert err">{s.err}</div>}
      {msg && <div className="alert ok">{msg}</div>}
      <div className="gridwrap">
        <table className="grid edit">
          <thead><tr><th className="u-w-36">#</th><th className="u-w-220">Đối tượng</th><th className="u-w-130">Số hóa đơn</th><th className="u-w-140">Ngày hóa đơn</th><th className="u-w-140">Hạn thanh toán</th>{withFx && <><th className="u-w-90">Loại tiền</th><th className="num u-w-130">Nguyên tệ</th><th className="num u-w-100">Tỷ giá</th></>}<th className="num u-w-150">Số còn nợ</th><th>Ghi chú</th><th className="u-w-36" /></tr></thead>
          <tbody>
            {rows.map((l, i) => (
              <tr key={l.k}>
                <td>{i + 1}</td>
                <td>{canEdit ? <Picker items={objPick} value={l.obj} onChange={(v) => set(l.k, { obj: v })} placeholder="Chọn đối tượng" /> : l.obj}</td>
                <td><input value={l.no} disabled={!canEdit} onChange={(e) => set(l.k, { no: e.target.value })} /></td>
                <td><DateInput value={l.date} disabled={!canEdit} onChange={(e) => set(l.k, { date: e.target.value })} /></td>
                <td><DateInput value={l.due} disabled={!canEdit} onChange={(e) => set(l.k, { due: e.target.value })} /></td>
                {withFx && <>
                  <td><select aria-label="Loại tiền" value={l.cur ?? ""} disabled={!canEdit} onChange={(e) => set(l.k, e.target.value ? { cur: e.target.value } : { cur: "", original: 0, rate: "" })}>
                    <option value="">VND</option>{l.cur && !curs.some((c) => c.code === l.cur) && <option value={l.cur}>{l.cur}</option>}{curs.map((c) => <option key={c.code} value={c.code}>{c.code}</option>)}
                  </select></td>
                  <td>{l.cur && (canEdit ? <ForeignInput label="Số còn nợ nguyên tệ" minor={minorOf(l.cur)} value={l.original ?? 0} onValue={(n) => set(l.k, { original: n })} /> : minorText(l.original ?? 0, minorOf(l.cur)))}</td>
                  <td>{l.cur && <input className="num" aria-label="Tỷ giá" value={l.rate ?? ""} disabled={!canEdit} onChange={(e) => set(l.k, { rate: e.target.value })} />}</td>
                </>}
                <td><input className="num" value={l.amount ? moneyZ(l.amount) : ""} disabled={!canEdit} onChange={(e) => set(l.k, { amount: parseMoney(e.target.value) })} /></td>
                <td><input value={l.note} disabled={!canEdit} onChange={(e) => set(l.k, { note: e.target.value })} /></td>
                <td>{canEdit && <button className="iconbtn" aria-label="Xóa dòng" title="Xóa dòng" onClick={() => del(l.k)}><Icon name="trash" size={14} /></button>}</td>
              </tr>
            ))}
            {rows.length === 0 && <tr><td colSpan={withFx ? 11 : 8} className="muted">Chưa có hóa đơn. Bấm Thêm dòng.</td></tr>}
          </tbody>
        </table>
      </div>
      {recon.length > 0 && (
        <div className="panel">
          <div className="panelhead">Chênh lệch giữa hóa đơn và số dư đầu kỳ của TK {acc}</div>
          <table className="grid"><thead><tr><th>Đối tượng</th><th className="num">Tổng hóa đơn</th><th className="num">Số dư đầu kỳ</th><th className="num">Chênh lệch</th></tr></thead>
            <tbody>{recon.map((r) => <tr key={r.obj}><td>{r.obj}</td><td className="num">{moneyZ(r.invoices)}</td><td className="num">{moneyZ(r.balance)}</td><td className="num errc">{moneyZ(r.diff)}</td></tr>)}</tbody>
          </table>
        </div>
      )}
    </div>
  );
}
