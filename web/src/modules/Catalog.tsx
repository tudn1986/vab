import { toast } from "../components/Toast";
import { fold } from "../places";
import { DateInput } from "../components/DateInput";
import { useMemo, useState } from "react";
import { api, ApiError, errText } from "../api";
import { DataTable, type Col } from "../components/DataTable";
import { Icon } from "../components/Icons";
import { Modal } from "../components/Modal";
import { LoadErr } from "../components/LoadErr";
import { Picker } from "../components/Picker";
import { useApp, useLoad } from "../store";
import { isoToday } from "../format";
import { normalizeTaxCode, taxCodeError, TAX_CODE_HINT, validTaxCode } from "../taxcode";
import { hashQuery } from "../drill";
import { askConfirm, askWide } from "../components/Ask";
import { bankAccName, nextChildCode } from "../bankOpening";
import type { Account, AccObject, ObjectKind } from "../types";
import { ExtFields, checkExt, objectFields, saveExt, useExt, type Data } from "./CatalogMore";
import { MergeDialog } from "./Merge";
import { ObjectSplitDialog, type SplitView } from "./ObjectSplit";
import { BUDGET_KINDS, BudgetDialog, BudgetReportDialog, CategoriesDialog, checkDetail, DATED_KINDS, DetailFields, dimTree, type DimCategory, type DimDetail } from "./DimExtra";

const KIND: Record<string, string> = { asset: "Tài sản", liability: "Nợ phải trả", equity: "Vốn chủ sở hữu", revenue: "Doanh thu", expense: "Chi phí", result_determination: "Xác định kết quả" };
const NATURE: Record<string, string> = { debit: "Dư Nợ", credit: "Dư Có", both: "Lưỡng tính" };
export const TERM_CLASS: Record<string, string> = { "": "Ngắn hạn (mặc định)", long: "Dài hạn (trên 12 tháng)", cash_eq: "Tương đương tiền (kỳ hạn không quá 3 tháng)" };
export const OBJ_KIND: Record<ObjectKind, string> = { customer: "Khách hàng", supplier: "Nhà cung cấp", employee: "Nhân viên", internal_unit: "Đơn vị nội bộ", other: "Đối tượng khác" };
export const ROLES: ObjectKind[] = ["customer", "supplier", "employee", "internal_unit"];
export const DIM_KIND: Record<string, string> = { department: "Phòng ban", expense_item: "Khoản mục chi phí", project: "Công trình, dự án", contract: "Hợp đồng", cost_object: "Đối tượng tập hợp chi phí", statistic: "Mã thống kê" };

export function checkSubAccount(parentCode: string, code: string): string {
  const c = code.trim();
  if (!parentCode) return "Cần chọn tài khoản tổng hợp.";
  if (!/^\d{3,8}$/.test(c)) return "Số tài khoản gồm 3 đến 8 chữ số, không có chữ hay dấu cách.";
  if (!c.startsWith(parentCode) || c.length <= parentCode.length) return `Số tài khoản chi tiết phải bắt đầu bằng ${parentCode} và dài hơn.`;
  return "";
}

function useSave() {
  const [err, setErr] = useState("");
  const [busy, setBusy] = useState(false);
  const run = async (fn: () => Promise<unknown>) => {
    setBusy(true);
    setErr("");
    try { await fn(); toast("Đã cất thay đổi."); return true; } catch (e) { setErr(errText(e)); return false; } finally { setBusy(false); }
  };
  return { err, setErr, busy, run };
}

export function AccountsView() {
  const { accounts, reloadCatalog, bump, catalogError } = useApp();
  const [q, setQ] = useState(hashQuery);
  const [onlyActive, setOnlyActive] = useState(true);
  const [edit, setEdit] = useState<Account | null>(null);
  const [adding, setAdding] = useState<string | null>(null);
  const rows = useMemo(() => {
    const s = fold(q);
    return accounts.filter((a) => (!onlyActive || a.active) && (!s || a.code.startsWith(s) || fold(a.name).includes(s)));
  }, [accounts, q, onlyActive]);
  const cols: Col<Account>[] = [
    { key: "code", title: "Số tài khoản", width: 130, render: (a) => <span style={{ paddingLeft: (a.level - 1) * 14, fontWeight: a.level === 1 ? 600 : 400 }}>{a.code}</span> },
    { key: "name", title: "Tên tài khoản" },
    { key: "nature", title: "Tính chất", width: 110, render: (a) => NATURE[a.nature] },
    { key: "kind", title: "Loại", width: 150, render: (a) => KIND[a.kind] },
    { key: "obj", title: "Theo dõi đối tượng", width: 150, render: (a) => (a.object_kind ? OBJ_KIND[a.object_kind] : "") },
    { key: "active", title: "Trạng thái", width: 110, render: (a) => (a.active ? "Đang theo dõi" : "Ngừng theo dõi") },
  ];
  const done = () => { setEdit(null); setAdding(null); void reloadCatalog(); bump(); };
  return (
    <div className="listpage">
      <LoadErr what="danh mục tài khoản, đối tượng" error={catalogError} onRetry={() => void reloadCatalog()} />
      <div className="toolbar">
        <div className="searchbox"><Icon name="search" size={15} /><input value={q} onChange={(e) => setQ(e.target.value)} placeholder="Tìm số, tên tài khoản" /></div>
        <label className="chk"><input type="checkbox" checked={onlyActive} onChange={(e) => setOnlyActive(e.target.checked)} /> Chỉ tài khoản đang theo dõi</label>
        <div className="spacer" />
        <span className="muted small">{accounts.length} tài khoản. Nhấp đúp để sửa.</span>
        <button className="btn primary" onClick={() => setAdding("")}><Icon name="plus" size={15} /> Thêm tài khoản chi tiết</button>
      </div>
      <DataTable cols={cols} rows={rows} rowKey={(a) => a.id} rowClass={(a) => (a.level === 1 ? "lvl1" : "")} onOpen={setEdit} />
      {adding !== null && <AccountNewDialog parentId={adding} onClose={() => setAdding(null)} onSaved={done} />}
      {edit && <AccountEditDialog acc={edit} onClose={() => setEdit(null)} onSaved={done} onAddChild={() => { setAdding(edit.id); setEdit(null); }} />}
    </div>
  );
}

function AccountNewDialog({ parentId, onClose, onSaved }: { parentId: string; onClose: () => void; onSaved: () => void }) {
  const { accounts } = useApp();
  const [parent, setParent] = useState(parentId);
  const [f, setF] = useState({ code: "", name: "" });
  const s = useSave();
  const [move, setMove] = useState<{ note: string; date: string } | null>(null);
  const items = useMemo(() => accounts.filter((a) => a.active).map((a) => ({ value: a.id, code: a.code, name: a.name })), [accounts]);
  const p = accounts.find((a) => a.id === parent);
  const save = async () => {
    const e = checkSubAccount(p?.code ?? "", f.code);
    if (e) return s.setErr(e);
    if (!f.name.trim()) return s.setErr("Cần nhập tên tài khoản.");
    if (move && !move.date) return s.setErr("Chọn ngày chuyển số dư.");
    let need = false;
    const ok = await s.run(async () => {
      try { await api.post("/accounts", { parent, code: f.code.trim(), name: f.name.trim(), move_balance: move?.date || null }); }
      catch (x) { if (x instanceof ApiError && x.code === "account_has_balance" && !move) { need = true; setMove({ note: x.message, date: isoToday() }); return; } throw x; }
    });
    if (ok && !need) onSaved();
  };
  return (
    <Modal title="Thêm tài khoản chi tiết" onClose={onClose} footer={<><button className="btn ghost" onClick={onClose}>Đóng</button><button className="btn primary" disabled={s.busy} onClick={save}>Cất</button></>}>
      {s.err && <div className="alert err">{s.err}</div>}
      <div className="form2">
        <label>Tài khoản tổng hợp (*)</label><Picker items={items} value={parent} onChange={(v) => { setParent(v); const pc = accounts.find((a) => a.id === v)?.code ?? ""; if (!f.code) setF({ ...f, code: pc }); }} placeholder="Chọn tài khoản" />
        <label>Số tài khoản (*)</label><input value={f.code} onChange={(e) => setF({ ...f, code: e.target.value })} placeholder={p ? `${p.code}…` : ""} />
        <label>Tên tài khoản (*)</label><input value={f.name} onChange={(e) => setF({ ...f, name: e.target.value })} />
        {move && <><label>Ngày chuyển số dư (*)</label><DateInput aria-label="Ngày chuyển số dư" value={move.date} onChange={(e) => setMove({ ...move, date: e.target.value })} /></>}
      </div>
      {move && <div className="alert warn">{move.note} VAB lập chứng từ chuyển số dư của {p?.code} (theo từng đối tượng) sang TK {f.code.trim()} vào ngày đã chọn; các thiết lập đang dùng {p?.code} (kho, giá vốn, tài sản, tài khoản ngân hàng) cũng chuyển sang TK {f.code.trim()}. Bấm Cất để làm.</div>}
      <p className="muted small">Tài khoản mới nhận tính chất và loại của tài khoản tổng hợp. Sau khi có tài khoản chi tiết, chỉ hạch toán vào tài khoản chi tiết.</p>
    </Modal>
  );
}

function AccountEditDialog({ acc, onClose, onSaved, onAddChild }: { acc: Account; onClose: () => void; onSaved: () => void; onAddChild: () => void }) {
  const [f, setF] = useState({ name: acc.name, nature: acc.nature, object_kind: acc.object_kind ?? "", track_fx: acc.track_fx, is_contra: acc.is_contra, dims: acc.dim_required ?? [] });
  const s = useSave();
  const ext = useExt("account");
  const oldTerm = ext.map.get(acc.code)?.term_class ?? "";
  const [term, setTerm] = useState<string | null>(null);
  const termNow = term ?? oldTerm;
  const save = async () => {
    if (!f.name.trim()) return s.setErr("Cần nhập tên tài khoản.");
    if (ext.error && termNow !== oldTerm) return s.setErr("Chưa tải được thông tin thêm của tài khoản, chưa đổi được kỳ hạn. Đóng hộp, bấm Cập nhật rồi mở lại.");
    const how = [f.nature !== acc.nature && "tính chất số dư", (f.object_kind || "") !== (acc.object_kind ?? "") && "cách theo dõi đối tượng"].filter(Boolean).join(" và ");
    if (how && !(await askWide("Đổi cách theo dõi tài khoản", `Đổi ${how} của tài khoản ${acc.code} ${acc.name}. Bút toán đã ghi giữ nguyên như lúc ghi, số dư theo đối tượng VAB cộng lại từ sổ.`, { ok: "Đổi" }))) return;
    if (f.object_kind && f.object_kind !== (acc.object_kind ?? "")) {
      let v: SplitView | null = null;
      try { v = await api.get<SplitView>(`/accounts/${acc.id}/object-split`, { object_kind: f.object_kind }); } catch (e) { return s.setErr(errText(e)); }
      if (v?.blocked) return s.setErr(v.blocked);
      if (v?.balance) { setSplit(v); return; }
    }
    await put();
  };
  const [split, setSplit] = useState<SplitView | null>(null);
  const put = async () => {
    const body = { name: f.name.trim(), nature: f.nature, object_kind: f.object_kind || null, track_fx: f.track_fx, is_contra: f.is_contra, dim_required: f.dims };
    const ok = await s.run(async () => {
      await api.put(`/accounts/${acc.id}`, body);
      if (termNow !== oldTerm) {
        const data: Data = { ...(ext.map.get(acc.code) ?? {}), term_class: termNow };
        if (!termNow) delete data.term_class;
        await saveExt("account", acc.code, data);
      }
    });
    if (ok) onSaved();
  };
  const toggle = async () => {
    if (acc.active && !(await askWide("Ngừng theo dõi", `Ngừng theo dõi tài khoản ${acc.code} ${acc.name}. Mã vẫn còn trên chứng từ đã lập, nhưng không chọn được cho chứng từ mới cho tới khi dùng lại.`, { ok: "Ngừng theo dõi" }))) return;
    if (await s.run(() => api.put(`/accounts/${acc.id}/active`, { active: !acc.active }))) onSaved();
  };
  const dim = (k: string, on: boolean) => setF({ ...f, dims: on ? [...f.dims, k] : f.dims.filter((x) => x !== k) });
  return (
    <Modal title={`Tài khoản ${acc.code}`} onClose={onClose} footer={<>
      <button className="btn ghost" disabled={s.busy} onClick={onAddChild}>Thêm TK chi tiết</button>
      <button className="btn ghost" disabled={s.busy} onClick={toggle}>{acc.active ? "Ngừng theo dõi" : "Theo dõi lại"}</button>
      <div className="spacer" />
      <button className="btn ghost" onClick={onClose}>Đóng</button><button className="btn primary" disabled={s.busy} onClick={save}>Cất</button></>}>
      {split && f.object_kind && <ObjectSplitDialog acc={acc} kind={f.object_kind} kindName={OBJ_KIND[f.object_kind as ObjectKind]} view={split} onClose={() => setSplit(null)} onDone={() => { setSplit(null); void put(); }} />}
      {s.err && <div className="alert err">{s.err}</div>}
      {acc.is_system && <div className="alert warn">Tài khoản theo chế độ kế toán. Nên giữ tên gốc; thêm tài khoản chi tiết khi cần theo dõi riêng.</div>}
      <div className="form2">
        <label>Tên tài khoản</label><input value={f.name} onChange={(e) => setF({ ...f, name: e.target.value })} />
        <label>Tính chất</label>
        <select value={f.nature} onChange={(e) => setF({ ...f, nature: e.target.value as Account["nature"] })}>{Object.entries(NATURE).map(([k, v]) => <option key={k} value={k}>{v}</option>)}</select>
        <label>Theo dõi đối tượng</label>
        <select value={f.object_kind} onChange={(e) => setF({ ...f, object_kind: e.target.value as ObjectKind | "" })}><option value="">Không theo dõi</option>{Object.entries(OBJ_KIND).map(([k, v]) => <option key={k} value={k}>{v}</option>)}</select>
        <label>Kỳ hạn trên BCTC</label>
        <select aria-label="Kỳ hạn trên BCTC" value={termNow} onChange={(e) => setTerm(e.target.value)}>{Object.entries(TERM_CLASS).map(([k, v]) => <option key={k} value={k}>{v}</option>)}</select>
        <label>Bắt buộc nhập</label>
        <div>{Object.entries(DIM_KIND).map(([k, v]) => <label key={k} className="chk"><input type="checkbox" checked={f.dims.includes(k)} onChange={(e) => dim(k, e.target.checked)} /> {v}</label>)}</div>
        <label>Khác</label>
        <div>
          <label className="chk"><input type="checkbox" checked={f.track_fx} onChange={(e) => setF({ ...f, track_fx: e.target.checked })} /> Theo dõi ngoại tệ</label>
          <label className="chk"><input type="checkbox" checked={f.is_contra} onChange={(e) => setF({ ...f, is_contra: e.target.checked })} /> Tài khoản điều chỉnh giảm</label>
        </div>
      </div>
      <p className="muted small">Kỳ hạn trên BCTC: số dư của tài khoản này (và các tài khoản con) được đưa vào chỉ tiêu dài hạn hoặc tương đương tiền của Bảng cân đối kế toán, ví dụ chi phí chờ phân bổ trên 12 tháng (mã 271), tiền gửi kỳ hạn không quá 3 tháng (mã 112). Công nợ theo đối tượng thì đánh dấu dài hạn ở từng đối tượng.</p>
    </Modal>
  );
}

export function ObjectsView({ kind }: { kind: ObjectKind }) {
  const { objects, reloadCatalog, catalogError } = useApp();
  const [q, setQ] = useState(hashQuery);
  const [onlyActive, setOnlyActive] = useState(true);
  const [edit, setEdit] = useState<AccObject | "new" | null>(null);
  const [merging, setMerging] = useState<AccObject | null>(null);
  const ext = useExt("object");
  const rows = useMemo(() => {
    const s = fold(q);
    return objects.filter((o) => (o.kind === kind || o.roles?.some((r) => r.role === kind && r.active)) && (!onlyActive || o.active) && (!s || fold(o.code).includes(s) || fold(o.name).includes(s) || o.tax_code.includes(s)));
  }, [objects, kind, q, onlyActive]);
  const cols: Col<AccObject>[] = [
    { key: "code", title: `Mã ${OBJ_KIND[kind].toLowerCase()}`, width: 140 },
    { key: "name", title: `Tên ${OBJ_KIND[kind].toLowerCase()}` },
    { key: "address", title: "Địa chỉ" },
    { key: "tax_code", title: "Mã số thuế", width: 140 },
    { key: "phone", title: "Điện thoại", width: 130, render: (o) => ext.map.get(o.code)?.phone ?? "" },
    { key: "group", title: kind === "employee" ? "Phòng ban, tổ" : "Nhóm", width: 140, render: (o) => { const d = ext.map.get(o.code); return kind === "employee" ? [d?.dept, d?.department].filter(Boolean).join(" · ") : d?.group ?? ""; } },
    { key: "roles", title: "Vai trò", width: 190, render: (o) => roleText(o) },
    { key: "active", title: "Trạng thái", width: 120, render: (o) => (o.active ? "Đang theo dõi" : "Ngừng theo dõi") },
  ];
  return (
    <div className="listpage">
      <LoadErr what="danh mục tài khoản, đối tượng" error={catalogError} onRetry={() => void reloadCatalog()} />
      <LoadErr what="thông tin thêm của đối tượng, nên chưa mở để sửa được" error={ext.error} onRetry={ext.reload} />
      <div className="toolbar">
        <div className="searchbox"><Icon name="search" size={15} /><input value={q} onChange={(e) => setQ(e.target.value)} placeholder="Tìm mã, tên, mã số thuế" /></div>
        <label className="chk"><input type="checkbox" checked={onlyActive} onChange={(e) => setOnlyActive(e.target.checked)} /> Chỉ đang theo dõi</label>
        <div className="spacer" />
        <button className="btn primary" onClick={() => setEdit("new")}><Icon name="plus" size={15} /> Thêm</button>
      </div>
      <DataTable cols={cols} rows={rows} rowKey={(o) => o.id} onOpen={setEdit} empty={`Chưa có ${OBJ_KIND[kind].toLowerCase()}.`} />
      {edit && !ext.error && <ObjectDialog kind={kind} obj={edit === "new" ? null : edit} data={edit === "new" ? {} : ext.map.get(edit.code) ?? {}} onClose={() => setEdit(null)} onSaved={() => { setEdit(null); ext.reload(); void reloadCatalog(); }} onMerge={edit !== "new" && edit.active ? () => { setMerging(edit); setEdit(null); } : undefined} />}
      {merging && <MergeDialog kind="object" from={merging} candidates={objects.filter((o) => o.active && o.id !== merging.id && (o.kind === merging.kind || o.kind === "other" || merging.kind === "other"))} onClose={() => setMerging(null)} onDone={() => { setMerging(null); void reloadCatalog(); }} />}
    </div>
  );
}

export function roleText(o: AccObject): string {
  const r = new Set<string>([o.kind, ...(o.roles ?? []).filter((x) => x.active).map((x) => x.role)]);
  return [...r].map((k) => OBJ_KIND[k as ObjectKind] ?? k).join(", ");
}

export function sameTaxCode(objects: AccObject[], tax: string, self?: string): AccObject | undefined {
  const t = normalizeTaxCode(tax);
  if (!t || !validTaxCode(t)) return undefined;
  return objects.find((o) => o.id !== self && normalizeTaxCode(o.tax_code) === t);
}

function ObjectDialog({ kind, obj, data, onClose, onSaved, onMerge }: { kind: ObjectKind; obj: AccObject | null; data: Data; onClose: () => void; onSaved: () => void; onMerge?: () => void }) {
  const { objects } = useApp();
  const base = obj?.kind ?? kind;
  const [suggested, setSuggested] = useState(false);
  const fields = objectFields(kind);
  const [d, setD] = useState<Data>(data);
  const [f, setF] = useState({ code: obj?.code ?? "", name: obj?.name ?? "", tax_code: obj?.tax_code ?? "", address: obj?.address ?? "" });
  const [roles, setRoles] = useState<string[]>(() => {
    const r = new Set<string>((obj?.roles ?? []).filter((x) => x.active).map((x) => x.role));
    if (base !== "other") r.add(base);
    return [...r];
  });
  const s = useSave();
  const save = async () => {
    if (!f.code.trim() || !f.name.trim()) return s.setErr("Cần nhập mã và tên.");
    const te = taxCodeError(f.tax_code);
    if (te) return s.setErr(te);
    const tax = normalizeTaxCode(f.tax_code);
    const twin = sameTaxCode(objects, tax, obj?.id);
    if (twin && !obj && !(await askConfirm("Mã số thuế đã có", `${twin.code} ${twin.name} đã dùng mã số thuế ${tax}. Vẫn tạo mã ${f.code.trim()} mới?`, { ok: "Tạo mã mới" }))) return;
    const ee = checkExt(fields, d);
    if (ee) return s.setErr(ee);
    const rs = base === "other" ? null : roles;
    const ok = obj
      ? await s.run(() => api.put(`/objects/${obj.id}`, { kind: base, name: f.name.trim(), tax_code: tax, address: f.address.trim(), roles: rs, expected: { name: obj.name, tax_code: obj.tax_code, address: obj.address, roles: obj.roles ? obj.roles.filter((x) => x.active).map((x) => x.role) : undefined } }))
      : await s.run(() => api.post("/objects", { kind: base, code: f.code.trim(), name: f.name.trim(), tax_code: tax, address: f.address.trim(), roles: rs }));
    if (!ok) return;
    try { await saveExt("object", obj?.code ?? f.code.trim(), d); } catch (e) { if (!(e instanceof ApiError && e.status === 404)) { s.setErr(`Đã cất đối tượng nhưng chưa cất được thông tin thêm: ${errText(e)}`); return; } }
    onSaved();
  };
  const toggle = async () => {
    if (obj?.active && !(await askWide("Ngừng theo dõi", `Ngừng theo dõi ${obj.code} ${obj.name}. Mã vẫn còn trên chứng từ đã lập, nhưng không chọn được cho chứng từ mới cho tới khi dùng lại.`, { ok: "Ngừng theo dõi" }))) return;
    if (obj && (await s.run(() => api.put(`/objects/${obj.id}/active`, { active: !obj.active })))) onSaved();
  };
  const twin = sameTaxCode(objects, f.tax_code, obj?.id);
  const useTwin = async () => {
    if (!twin) return;
    const have = (twin.roles ?? []).filter((x) => x.active).map((x) => x.role as string);
    const rs = [...new Set([twin.kind as string, ...have, kind as string])].filter((x) => x !== "other");
    if (await s.run(() => api.put(`/objects/${twin.id}/roles`, { roles: rs }))) onSaved();
  };
  return (
    <Modal wide title={obj ? `${OBJ_KIND[base]} ${obj.code}` : `Thêm ${OBJ_KIND[kind].toLowerCase()}`} onClose={onClose} footer={<>
      {obj && <button className="btn ghost" disabled={s.busy} onClick={toggle}>{obj.active ? "Ngừng theo dõi" : "Theo dõi lại"}</button>}
      {onMerge && <button className="btn ghost" disabled={s.busy} onClick={onMerge}>Gộp vào mã khác</button>}
      <div className="spacer" />
      <button className="btn ghost" onClick={onClose}>Đóng</button><button className="btn primary" disabled={s.busy} onClick={save}>Cất</button></>}>
      {s.err && <div className="alert err">{s.err}</div>}
      {twin && <div className="alert warn" role="status">
        Mã số thuế {normalizeTaxCode(f.tax_code)} đã có ở {twin.code} {twin.name} ({roleText(twin)}).
        {!obj && twin.kind !== "other" && ROLES.includes(kind) && !roleText(twin).includes(OBJ_KIND[kind]) && <> <button className="btn small" disabled={s.busy} onClick={useTwin}>Dùng mã đã có, thêm vai trò {OBJ_KIND[kind]}</button></>}
        {!obj && roleText(twin).includes(OBJ_KIND[kind]) && <> <button className="btn small" onClick={onClose}>Dùng mã đã có</button></>}
      </div>}
      <div className="form2">
        <label htmlFor="obj-tax">Mã số thuế</label><input id="obj-tax" value={f.tax_code} autoFocus={!obj} onChange={(e) => setF({ ...f, tax_code: e.target.value })} placeholder={TAX_CODE_HINT}
          onBlur={() => setF((x) => {
            const t = normalizeTaxCode(x.tax_code);
            if (!obj && !x.code.trim() && validTaxCode(t) && !sameTaxCode(objects, t)) { setSuggested(true); return { ...x, tax_code: t, code: t }; }
            return { ...x, tax_code: t };
          })} />
        <label htmlFor="obj-code">Mã (*)</label><div><input id="obj-code" value={f.code} disabled={!!obj} onChange={(e) => { setSuggested(false); setF({ ...f, code: e.target.value }); }} />{suggested && <div className="muted small">Mã đề xuất theo mã số thuế, sửa được.</div>}</div>
        <label>Tên (*)</label><input value={f.name} onChange={(e) => setF({ ...f, name: e.target.value })} />
        <label>Địa chỉ</label><input value={f.address} onChange={(e) => setF({ ...f, address: e.target.value })} />
        {base !== "other" && <>
          <label>Vai trò</label>
          <div>{ROLES.map((r) => <label key={r} className="chk"><input type="checkbox" checked={roles.includes(r)} disabled={r === base} onChange={(e) => setRoles(e.target.checked ? [...roles, r] : roles.filter((x) => x !== r))} /> {OBJ_KIND[r]}</label>)}</div>
        </>}
      </div>
      {base !== "other" && <p className="muted small">Một đối tượng vừa là khách hàng vừa là nhà cung cấp thì tick cả hai vai trò, dùng chung một mã để bù trừ công nợ.</p>}
      <ExtFields fields={fields} data={d} set={setD} />
    </Modal>
  );
}

export interface DimValue { id: string; kind: string; code: string; name: string; note: string; active: boolean }

export function DimensionsView({ kind: fixed }: { kind?: string } = {}) {
  const [picked, setKind] = useState("department");
  const kind = fixed ?? picked;
  const [edit, setEdit] = useState<DimValue | "new" | null>(null);
  const [onlyActive, setOnlyActive] = useState(true);
  const [cats, setCats] = useState(false);
  const list = useLoad(() => api.get<DimValue[]>("/dimensions"), []);
  const det = useLoad(() => api.get<DimDetail[]>("/dimension-details", { kind }), [kind]);
  const detOf = useMemo(() => new Map((det.data ?? []).map((d) => [d.id, d])), [det.data]);
  const tree = dimTree((list.data ?? []).filter((d) => d.kind === kind), (d) => detOf.get(d.id)?.parent ?? "");
  const level = new Map(tree.map((t) => [t.d.id, t.level]));
  const rows = tree.map((t) => t.d).filter((d) => !onlyActive || d.active);
  const cols: Col<DimValue>[] = [
    { key: "code", title: "Mã", width: 170, render: (d) => <span style={{ paddingLeft: (level.get(d.id) ?? 0) * 16 }}>{d.code}</span> },
    { key: "name", title: "Tên" },
    ...(kind === "expense_item" ? [] : [{ key: "category", title: "Phân loại", width: 170, render: (d: DimValue) => detOf.get(d.id)?.category_name ?? "" }]),
    ...(DATED_KINDS.includes(kind) ? [{ key: "dates", title: "Thời gian", width: 190, render: (d: DimValue) => { const x = detOf.get(d.id); return x && (x.start_date || x.end_date) ? `${x.start_date ? dmyShort(x.start_date) : "…"} – ${x.end_date ? dmyShort(x.end_date) : "…"}` : ""; } }] : []),
    { key: "note", title: "Ghi chú" },
    { key: "active", title: "Trạng thái", width: 120, render: (d) => (d.active ? "Đang theo dõi" : "Ngừng theo dõi") },
  ];
  return (
    <div className="listpage">
      <div className="toolbar">
        {!fixed && <select aria-label="Loại" value={kind} onChange={(e) => setKind(e.target.value)}>{Object.entries(DIM_KIND).map(([k, v]) => <option key={k} value={k}>{v}</option>)}</select>}
        <label className="chk"><input type="checkbox" checked={onlyActive} onChange={(e) => setOnlyActive(e.target.checked)} /> Chỉ đang theo dõi</label>
        <div className="spacer" />
        {kind !== "expense_item" && <button className="btn ghost" onClick={() => setCats(true)}>Phân loại</button>}
        <button className="btn primary" onClick={() => setEdit("new")}><Icon name="plus" size={15} /> Thêm</button>
      </div>
      <DataTable cols={cols} rows={rows} rowKey={(d) => d.id} onOpen={setEdit} loading={list.loading} error={list.error} empty={`Chưa có ${DIM_KIND[kind].toLowerCase()}.`} />
      {edit && <DimDialog kind={kind} dim={edit === "new" ? null : edit} detail={edit === "new" ? undefined : detOf.get(edit.id)} all={(list.data ?? []).filter((d) => d.kind === kind)} items={(list.data ?? []).filter((d) => d.kind === "expense_item" && d.active)} onClose={() => setEdit(null)} onSaved={() => { setEdit(null); list.reload(); det.reload(); }} />}
      {cats && <CategoriesDialog kind={kind} label={DIM_KIND[kind]} onClose={() => { setCats(false); det.reload(); }} />}
    </div>
  );
}

function DimDialog({ kind, dim, detail, all, items, onClose, onSaved }: { kind: string; dim: DimValue | null; detail?: DimDetail; all: DimValue[]; items: DimValue[]; onClose: () => void; onSaved: () => void }) {
  const [f, setF] = useState({ code: dim?.code ?? "", name: dim?.name ?? "", note: dim?.note ?? "" });
  const [x, setX] = useState({ parent: detail?.parent ?? "", category: detail?.category ?? "", start_date: detail?.start_date ?? "", end_date: detail?.end_date ?? "" });
  const [sub, setSub] = useState<"budget" | "report" | null>(null);
  const cats = useLoad(() => (kind === "expense_item" ? Promise.resolve([] as DimCategory[]) : api.get<DimCategory[]>("/dimension-categories", { kind })), [kind]);
  const s = useSave();
  const hasDetail = kind !== "expense_item";
  const save = async () => {
    if (!f.code.trim() || !f.name.trim()) return s.setErr("Cần nhập mã và tên.");
    const e = hasDetail ? checkDetail({ code: f.code, ...x }) : "";
    if (e) return s.setErr(e);
    const ok = await s.run(async () => {
      const id = dim ? (await api.put(`/dimensions/${dim.id}`, { name: f.name.trim(), note: f.note.trim() }), dim.id)
        : (await api.post<{ id: string }>("/dimensions", { kind, code: f.code.trim(), name: f.name.trim(), note: f.note.trim() })).id;
      const changed = !detail ? !!(x.parent || x.category || x.start_date || x.end_date)
        : x.parent !== detail.parent || x.category !== detail.category || x.start_date !== detail.start_date || x.end_date !== detail.end_date;
      if (hasDetail && changed) await api.put(`/dimensions/${id}/detail`, x);
    });
    if (ok) onSaved();
  };
  const toggle = async () => {
    if (dim?.active && !(await askWide("Ngừng theo dõi", `Ngừng theo dõi ${dim.code} ${dim.name}. Mã vẫn còn trên chứng từ đã lập, nhưng không chọn được cho chứng từ mới cho tới khi dùng lại.`, { ok: "Ngừng theo dõi" }))) return;
    if (dim && (await s.run(() => api.put(`/dimensions/${dim.id}/active`, { active: !dim.active })))) onSaved();
  };
  return (
    <Modal title={dim ? `${DIM_KIND[dim.kind]} ${dim.code}` : `Thêm ${DIM_KIND[kind].toLowerCase()}`} onClose={onClose} footer={<>
      {dim && <button className="btn ghost" disabled={s.busy} onClick={toggle}>{dim.active ? "Ngừng theo dõi" : "Theo dõi lại"}</button>}
      {dim && BUDGET_KINDS.includes(kind) && <button className="btn ghost" onClick={() => setSub("budget")}>Dự toán</button>}
      {dim && BUDGET_KINDS.includes(kind) && <button className="btn ghost" onClick={() => setSub("report")}>Thực hiện dự toán</button>}
      <div className="spacer" />
      <button className="btn ghost" onClick={onClose}>Đóng</button><button className="btn primary" disabled={s.busy} onClick={save}>Cất</button></>}>
      {s.err && <div className="alert err">{s.err}</div>}
      <div className="form2">
        <label>Mã (*)</label><input value={f.code} disabled={!!dim} autoFocus={!dim} onChange={(e) => setF({ ...f, code: e.target.value })} />
        <label>Tên (*)</label><input value={f.name} onChange={(e) => setF({ ...f, name: e.target.value })} />
        <label>Ghi chú</label><input value={f.note} onChange={(e) => setF({ ...f, note: e.target.value })} />
        {hasDetail && <DetailFields kind={kind} code={f.code} f={x} set={(p) => setX({ ...x, ...p })} parents={all} cats={cats.data ?? []} />}
      </div>
      {dim && sub === "budget" && <BudgetDialog dim={dim} items={items} onClose={() => setSub(null)} />}
      {dim && sub === "report" && <BudgetReportDialog dim={dim} onClose={() => setSub(null)} />}
    </Modal>
  );
}

const dmyShort = (iso: string) => iso.split("-").reverse().join("/");

export interface BankAccountRow { id: string; code: string; bank_name: string; branch: string; number: string; holder: string; gl_account: string; active: boolean; note: string }

export function BankAccountsView() {
  const [edit, setEdit] = useState<BankAccountRow | "new" | null>(null);
  const list = useLoad(() => api.get<BankAccountRow[]>("/bank-accounts"), []);
  const cols: Col<BankAccountRow>[] = [
    { key: "code", title: "Mã", width: 120 },
    { key: "number", title: "Số tài khoản", width: 170 },
    { key: "bank_name", title: "Ngân hàng" },
    { key: "branch", title: "Chi nhánh" },
    { key: "gl_account", title: "TK kế toán", width: 110 },
    { key: "active", title: "Trạng thái", width: 120, render: (b) => (b.active ? "Đang theo dõi" : "Ngừng theo dõi") },
  ];
  return (
    <div className="listpage">
      <div className="toolbar"><div className="spacer" /><button className="btn primary" onClick={() => setEdit("new")}><Icon name="plus" size={15} /> Thêm</button></div>
      <DataTable cols={cols} rows={list.data ?? []} rowKey={(b) => b.id} onOpen={setEdit} loading={list.loading} error={list.error} empty="Chưa có tài khoản ngân hàng." />
      {edit && <BankDialog bank={edit === "new" ? null : edit} onClose={() => setEdit(null)} onSaved={() => { setEdit(null); list.reload(); }} />}
    </div>
  );
}

export function BankDialog({ bank, onClose, onSaved }: { bank: BankAccountRow | null; onClose: () => void; onSaved: () => void }) {
  const { leafAccounts, accounts, reloadCatalog, bump } = useApp();
  const gls = useMemo(() => leafAccounts.filter((a) => a.code.startsWith("112")).map((a) => ({ value: a.code, code: a.code, name: a.name })), [leafAccounts]);
  const parents = useMemo(() => accounts.filter((a) => a.active && a.code.startsWith("112")).map((a) => ({ value: a.code, code: a.code, name: a.name })), [accounts]);
  const [f, setF] = useState({ code: bank?.code ?? "", number: bank?.number ?? "", bank_name: bank?.bank_name ?? "", branch: bank?.branch ?? "", holder: bank?.holder ?? "", note: bank?.note ?? "", gl: bank?.gl_account ?? gls[0]?.value ?? "" });
  const [sub, setSub] = useState({ on: false, parent: parents.some((x) => x.code === "1121") ? "1121" : "112" });
  const [move, setMove] = useState<{ note: string; date: string } | null>(null);
  const subCode = sub.on ? nextChildCode(sub.parent, accounts.map((a) => a.code)) : "";
  const s = useSave();
  const save = async () => {
    if (!f.code.trim() || !f.number.trim() || !f.bank_name.trim()) return s.setErr("Cần nhập mã, số tài khoản và tên ngân hàng.");
    const b = { number: f.number.trim(), bank_name: f.bank_name.trim(), branch: f.branch.trim(), holder: f.holder.trim(), note: f.note.trim() };
    if (bank) { if (await s.run(() => api.put(`/bank-accounts/${bank.id}`, b))) onSaved(); return; }
    let gl = f.gl;
    if (sub.on) {
      const parent = accounts.find((a) => a.code === sub.parent);
      if (!parent || !subCode) return s.setErr("Chọn TK tổng hợp 112x để mở TK con.");
      let need = false;
      const made = await s.run(async () => {
        try { await api.post("/accounts", { parent: parent.id, code: subCode, name: bankAccName(b.bank_name, b.number), move_balance: move?.date || null }); }
        catch (x) { if (x instanceof ApiError && x.code === "account_has_balance" && !move) { need = true; setMove({ note: x.message, date: isoToday() }); return; } throw x; }
      });
      if (!made || need) return;
      gl = subCode;
      setSub({ ...sub, on: false });
      setF({ ...f, gl });
      await reloadCatalog(); bump();
    }
    if (await s.run(() => api.post("/bank-accounts", { ...b, code: f.code.trim(), gl_account: gl }))) onSaved();
  };
  const toggle = async () => {
    if (bank?.active && !(await askWide("Ngừng theo dõi", `Ngừng theo dõi tài khoản ngân hàng ${bank.code}. Mã vẫn còn trên chứng từ đã lập, nhưng không chọn được cho chứng từ mới cho tới khi dùng lại.`, { ok: "Ngừng theo dõi" }))) return;
    if (bank && (await s.run(() => api.put(`/bank-accounts/${bank.id}/active`, { active: !bank.active })))) onSaved();
  };
  return (
    <Modal title={bank ? `Tài khoản ngân hàng ${bank.code}` : "Thêm tài khoản ngân hàng"} onClose={onClose} footer={<>
      {bank && <button className="btn ghost" disabled={s.busy} onClick={toggle}>{bank.active ? "Ngừng theo dõi" : "Theo dõi lại"}</button>}
      <div className="spacer" />
      <button className="btn ghost" onClick={onClose}>Đóng</button><button className="btn primary" disabled={s.busy} onClick={save}>Cất</button></>}>
      {s.err && <div className="alert err">{s.err}</div>}
      <div className="form2">
        <label>Mã (*)</label><input value={f.code} disabled={!!bank} onChange={(e) => setF({ ...f, code: e.target.value })} />
        <label>Số tài khoản (*)</label><input value={f.number} onChange={(e) => setF({ ...f, number: e.target.value })} />
        <label>Ngân hàng (*)</label><input value={f.bank_name} onChange={(e) => setF({ ...f, bank_name: e.target.value })} />
        <label>Chi nhánh</label><input value={f.branch} onChange={(e) => setF({ ...f, branch: e.target.value })} />
        <label>Chủ tài khoản</label><input value={f.holder} onChange={(e) => setF({ ...f, holder: e.target.value })} />
        <label>TK kế toán</label>{bank ? <input value={f.gl} disabled /> : sub.on ? <input value={subCode ? `${subCode} (mở mới dưới ${sub.parent})` : ""} disabled /> : <Picker items={gls} value={f.gl} onChange={(v) => setF({ ...f, gl: v })} />}
        {!bank && <><label /><label className="check"><input type="checkbox" checked={sub.on} onChange={(e) => { setSub({ ...sub, on: e.target.checked }); setMove(null); }} /> Mở TK con 112x riêng cho tài khoản này</label></>}
        {!bank && sub.on && <><label>TK tổng hợp</label><Picker items={parents} value={sub.parent} onChange={(v) => { setSub({ ...sub, parent: v }); setMove(null); }} /></>}
        {move && <><label>Ngày chuyển số dư (*)</label><DateInput value={move.date} onChange={(e) => setMove({ ...move, date: e.target.value })} /></>}
        <label>Ghi chú</label><input value={f.note} onChange={(e) => setF({ ...f, note: e.target.value })} />
      </div>
      {move && <div className="alert warn">{move.note} VAB chuyển số dư của {sub.parent} sang TK {subCode} vào ngày đã chọn rồi mới gắn tài khoản ngân hàng. Bấm Cất để làm.</div>}
      {!bank && <p className="muted small">Mỗi tài khoản ngân hàng nên có một TK 112x riêng để nhập số dư đầu kỳ và xem sổ tiền gửi theo từng tài khoản. Tên TK con: {bankAccName(f.bank_name || "{ngân hàng}", f.number || "{số TK}")}.</p>}
    </Modal>
  );
}
