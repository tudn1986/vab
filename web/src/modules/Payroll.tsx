import { MonthInput } from "../components/MonthInput";
import { Act } from "../components/Act";
import { linkKey } from "../a11y";
import { vnoCell, VNo } from "./Books";
import { MoneyInput } from "../components/MoneyInput";
import { DateInput } from "../components/DateInput";
import { useEffect, useMemo, useRef, useState } from "react";
import { api, ApiError, errText } from "../api";
import { askConfirm, askReason } from "../components/Ask";
import { DataTable, ReportExcel, type Col } from "../components/DataTable";
import { ExportButtons } from "../components/Export";
import { Icon } from "../components/Icons";
import { Modal } from "../components/Modal";
import { Picker } from "../components/Picker";
import { dmy, isoToday, money, moneyZ, parseMoney, uid } from "../format";
import { useModern } from "../skin";
import { useApp, useLoad } from "../store";
import { PostingPreview } from "../components/PostingPreview";
import { confirmPairs } from "../pairs";
import { InsuranceDialog } from "./PayrollInsurance";
import { PostPayrollDialog } from "./PayrollPost";
import type { AccObject, Me } from "../types";
import { buildHash, parseHash, replaceHash } from "../drill";
import { DependentsPanel } from "./PayrollMore";

export interface Employee {
  id: number; code: string; name: string; group: string; base_salary: number; insurance_salary: number; insured: boolean; unemployment: boolean;
  union_member: boolean; pit_mode: string; tax_code: string; id_number: string; bhxh_no: string; start_date: string; end_date: string | null;
  dependents: number; active: boolean; note: string;
  position?: string; department?: string; department_name?: string; catalog_active?: boolean;
  deduct_elsewhere_from?: string | null;
}
interface RunRow { id: number; month: string; status: string; employees: number; gross: number; net: number; paid: number; voucher_no: string | null }
export interface Line {
  employee_id: number; code: string; name: string; group: string; salary: number; taxable_other: number; exempt_other: number; gross: number;
  emp_bhxh: number; emp_bhyt: number; emp_bhtn: number; union_due: number; pit: number; advance: number; other_deduction: number; net: number; paid: number; warnings: string[];
  version?: number; edited_by?: string | null; edited_at?: string | null;
  suggested_salary?: number | null;
  insured?: boolean; unemployment?: boolean; insurance_salary?: number; er_bhxh?: number; er_tnld?: number; er_bhyt?: number; er_bhtn?: number; er_kpcd?: number;
}
export interface RunView { id: number; month: string; status: string; note: string; voucher_no: string | null; lines: Line[]; totals: { gross: number; net: number; pit: number; cost: number; paid: number; employees: number }; payments: { id: number; date: string; total: number; voucher_no: string; active: boolean }[]; warnings?: string[] }
export interface Setting { region: number; acct_direct: string; acct_production: string; acct_selling: string; acct_admin: string; acct_union_due: string }

export const GROUPS: [string, string][] = [["admin", "Quản lý doanh nghiệp"], ["selling", "Bán hàng"], ["production", "Quản lý phân xưởng"], ["direct", "Trực tiếp sản xuất"]];
export const PIT_MODES: [string, string][] = [["progressive", "Cư trú, hợp đồng từ 3 tháng (lũy tiến)"], ["flat", "Không hợp đồng hoặc dưới 3 tháng (10 %)"], ["nonresident", "Không cư trú (20 %)"]];
const STATUS: Record<string, string> = { draft: "Nháp", posted: "Đã ghi sổ", paid: "Đã trả", cancelled: "Đã hủy", partially_paid: "Trả một phần" };
const GROUP_NAME = Object.fromEntries(GROUPS);

const LINE_WARN: Record<string, string> = {
  below_min_wage: "Lương đóng bảo hiểm thấp hơn lương tối thiểu vùng", net_negative: "Thực lĩnh âm", advance_over_balance: "Trừ tạm ứng nhiều hơn số còn tạm ứng",
  suspended_maternity: "Nghỉ thai sản, tháng này không đóng bảo hiểm", suspended_sick: "Nghỉ ốm từ 14 ngày, tháng này không đóng bảo hiểm", suspended_unpaid: "Nghỉ không lương từ 14 ngày, tháng này không đóng bảo hiểm",
  attendance_differs: "Bảng công khác số trên bảng lương", contract_changed: "Lương hợp đồng đã đổi sau khi lập bảng", partial_month: "Làm không đủ tháng, chưa có bảng công",
  full_unpaid_leave: "Nghỉ không lương cả tháng, chưa có bảng công", insurance_check: "Không làm việc từ 14 ngày, đối chiếu hồ sơ đã khai BHXH", insurance_manual: "Bảo hiểm do kế toán nhập",
};
export const lineWarn = (w: string) => LINE_WARN[w] ?? w;

export const ACT = { use: 1, create: 2, edit: 4, del: 8, post: 64, unpost: 128 };
export const may = (me: Pick<Me, "is_admin"> & { grants?: Me["grants"] }, fn: "employees" | "attendance" | "payroll" | "pit_reports", bit: number) =>
  me.is_admin || !me.grants || me.grants.some((g) => g.function === fn && (g.actions & bit) === bit);

export function buildEmployee(f: { code: string; name: string; group: string; base_salary: number; insurance_salary: number; insured: boolean; unemployment: boolean; union_member: boolean; pit_mode: string; tax_code: string; start_date: string; note: string; deduct_elsewhere_from?: string; id_number?: string }) {
  if (!f.code.trim()) return "Nhập mã nhân viên.";
  if (!f.name.trim()) return "Nhập họ và tên.";
  if (!f.start_date) return "Nhập ngày vào làm.";
  if (f.insured && !(f.insurance_salary > 0)) return "Người tham gia bảo hiểm cần lương đóng bảo hiểm.";
  return { ...f, code: f.code.trim(), name: f.name.trim(), tax_code: f.tax_code.trim(), note: f.note.trim(), ...(f.id_number === undefined ? {} : { id_number: f.id_number.trim() }) };
}

export function withoutPayroll(objects: AccObject[], have: string[]): { value: string; code: string; name: string }[] {
  const set = new Set(have);
  return objects.filter((o) => o.active && (o.kind === "employee" || !!o.roles?.some((r) => r.role === "employee" && r.active)) && !set.has(o.code)).map((o) => ({ value: o.code, code: o.code, name: o.name }));
}

function EmployeeDialog({ emp, have, onClose }: { emp: Employee | null; have: string[]; onClose: () => void }) {
  const { bump, objects, me } = useApp();
  const canSave = may(me, "employees", emp ? ACT.edit : ACT.create);
  const fromCatalog = useMemo(() => withoutPayroll(objects, have), [objects, have]);
  const [f, setF] = useState({
    code: emp?.code ?? "", name: emp?.name ?? "", group: emp?.group ?? "admin", base_salary: emp?.base_salary ?? 0, insurance_salary: emp?.insurance_salary ?? 0,
    insured: emp?.insured ?? true, unemployment: emp?.unemployment ?? true, union_member: emp?.union_member ?? false, pit_mode: emp?.pit_mode || "progressive",
    tax_code: emp?.tax_code ?? "", start_date: emp?.start_date ?? isoToday(), note: emp?.note ?? "", deduct_elsewhere_from: emp?.deduct_elsewhere_from ?? "",
    id_number: emp?.id_number ?? "",
    ...(emp ? { bhxh_no: emp.bhxh_no, end_date: emp.end_date } : {}),
  });
  const [err, setErr] = useState("");
  const [busy, setBusy] = useState(false);
  const save = async () => {
    const b = buildEmployee(f);
    if (typeof b === "string") { setErr(b); return; }
    setBusy(true); setErr("");
    try { if (emp) await api.put(`/payroll/employees/${emp.id}`, b); else await api.post("/payroll/employees", b); bump(); onClose(); } catch (e) { setErr(errText(e)); } finally { setBusy(false); }
  };
  return (
    <Modal wide title={emp ? `Hồ sơ lương ${emp.code}` : "Thêm nhân viên vào bảng lương"} onClose={onClose}
      footer={<><button className="btn ghost" onClick={onClose}>Đóng</button>{canSave && <button className="btn primary" disabled={busy} onClick={save}>Cất</button>}</>}>
      {err && <div className="alert err" role="alert">{err}</div>}
      <div className="form2">
        {!emp && fromCatalog.length > 0 && <><label>Lấy từ danh mục</label><Picker label="Nhân viên trong danh mục" items={fromCatalog} value={fromCatalog.some((x) => x.value === f.code) ? f.code : ""} placeholder="Chọn nhân viên đã có mã, chưa có hồ sơ lương" onChange={(v) => { const o = objects.find((x) => x.code === v); if (o) setF({ ...f, code: o.code, name: o.name, tax_code: o.tax_code ?? "" }); }} /></>}
        <label>Mã nhân viên (*)</label><input aria-label="Mã nhân viên" value={f.code} readOnly={!!emp} onChange={(e) => setF({ ...f, code: e.target.value })} />
        <label>Họ và tên (*)</label><input aria-label="Họ và tên" value={f.name} onChange={(e) => setF({ ...f, name: e.target.value })} />
        {emp && <><label>Chức danh, phòng ban</label><div>{[emp.position, emp.department_name || emp.department].filter(Boolean).join(", ") || <span className="muted">Chưa nhập ở danh mục</span>} <button type="button" className="btn small ghost" title="Sửa chức danh, phòng ban, tài khoản ngân hàng ở danh mục nhân viên" onClick={() => { location.hash = buildHash("catalog", "employee", { q: emp.code }); }}>Mở ở danh mục</button></div></>}
        <label>Bộ phận</label><select aria-label="Bộ phận" value={f.group} onChange={(e) => setF({ ...f, group: e.target.value })}>{GROUPS.map(([v, l]) => <option key={v} value={v}>{l}</option>)}</select>
        <label>Ngày vào làm (*)</label><DateInput aria-label="Ngày vào làm" value={f.start_date} onChange={(e) => setF({ ...f, start_date: e.target.value })} />
        <label>Lương cơ bản</label><MoneyInput className="num" aria-label="Lương cơ bản" value={f.base_salary} onValue={(n) => setF({ ...f, base_salary: n })} />
        <label>Lương đóng bảo hiểm</label><MoneyInput className="num" aria-label="Lương đóng bảo hiểm" value={f.insurance_salary} onValue={(n) => setF({ ...f, insurance_salary: n })} />
        <label>Bảo hiểm</label>
        <div>
          <label className="chk"><input type="checkbox" checked={f.insured} onChange={(e) => setF({ ...f, insured: e.target.checked })} /> BHXH, BHYT</label>{" "}
          <label className="chk"><input type="checkbox" checked={f.unemployment} onChange={(e) => setF({ ...f, unemployment: e.target.checked })} /> BHTN</label>{" "}
          <label className="chk"><input type="checkbox" checked={f.union_member} onChange={(e) => setF({ ...f, union_member: e.target.checked })} /> Đoàn viên công đoàn</label>
        </div>
        <label>Thuế TNCN</label><select aria-label="Cách tính thuế TNCN" value={f.pit_mode} onChange={(e) => setF({ ...f, pit_mode: e.target.value })}>{PIT_MODES.map(([v, l]) => <option key={v} value={v}>{l}</option>)}</select>
        <label>Giảm trừ bản thân ở nơi khác từ tháng</label><div><MonthInput aria-label="Giảm trừ bản thân ở nơi khác từ tháng" value={f.deduct_elsewhere_from} onChange={(e) => setF({ ...f, deduct_elsewhere_from: e.target.value })} />{f.deduct_elsewhere_from && <> <button type="button" className="btn small" onClick={() => setF({ ...f, deduct_elsewhere_from: "" })}>Bỏ</button></>}<div className="muted small">Người này đã đăng ký giảm trừ bản thân ở nơi khác: từ tháng này bảng lương không giảm trừ bản thân, người phụ thuộc vẫn giảm trừ.</div></div>
        <label>Mã số thuế cá nhân</label><input aria-label="Mã số thuế cá nhân" value={f.tax_code} onChange={(e) => setF({ ...f, tax_code: e.target.value })} />
        <label>Số định danh cá nhân</label><div><input aria-label="Số định danh cá nhân" value={f.id_number} onChange={(e) => setF({ ...f, id_number: e.target.value })} /><div className="muted small">Chưa có mã số thuế thì tờ khai dùng số định danh 12 số này làm mã số thuế.</div></div>
        <label>Ghi chú</label><input aria-label="Ghi chú" value={f.note} onChange={(e) => setF({ ...f, note: e.target.value })} />
      </div>
      {emp && <DependentsPanel empId={emp.id} onChange={bump} />}
    </Modal>
  );
}

export function EmployeesView() {
  const { me } = useApp();
  const list = useLoad(() => api.get<Employee[]>("/payroll/employees"), []);
  const [edit, setEdit] = useState<Employee | null | "new">(null);
  const cols: Col<Employee>[] = [
    { key: "c", title: "Mã", width: 100, render: (e) => <a className="link" role="button" tabIndex={0} onKeyDown={linkKey} onClick={() => setEdit(e)}>{e.code}</a> },
    { key: "n", title: "Họ và tên", render: (e) => e.name },
    { key: "p", title: "Chức danh, phòng ban", width: 200, render: (e) => [e.position, e.department_name || e.department].filter(Boolean).join(", ") },
    { key: "g", title: "Bộ phận", width: 170, render: (e) => GROUP_NAME[e.group] ?? e.group },
    { key: "b", title: "Lương cơ bản", width: 130, align: "right", render: (e) => money(e.base_salary) },
    { key: "i", title: "Lương đóng BH", width: 130, align: "right", render: (e) => (e.insured ? money(e.insurance_salary) : "Không đóng") },
    { key: "d", title: "Người phụ thuộc", width: 120, align: "center", render: (e) => e.dependents || "" },
    { key: "s", title: "Tình trạng", width: 110, render: (e) => (e.end_date ? <span className="badge cancelled">Nghỉ từ {dmy(e.end_date)}</span> : e.catalog_active === false ? <span className="badge draft" title="Nhân viên đã ngừng theo dõi trong danh mục nhưng hồ sơ lương chưa có ngày nghỉ">Ngừng ở danh mục</span> : <span className="badge posted">Đang làm</span>) },
  ];
  return (
    <div className="listpage">
      <div className="toolbar">{may(me, "employees", ACT.create) && <button className="btn primary" onClick={() => setEdit("new")}><Icon name="plus" size={15} /> Thêm nhân viên</button>}<div className="spacer" /></div>
      <DataTable cols={cols} rows={list.data ?? []} rowKey={(e) => String(e.id)} loading={list.loading} error={list.error} onOpen={setEdit} empty="Chưa có nhân viên trong bảng lương" />
      {edit && <EmployeeDialog emp={edit === "new" ? null : edit} have={(list.data ?? []).map((e) => e.code)} onClose={() => setEdit(null)} />}
    </div>
  );
}

function PayDialog({ run, onClose, onDone }: { run: RunView; onClose: () => void; onDone: (r: RunView) => void }) {
  const { leafAccounts } = useApp();
  const accPick = useMemo(() => leafAccounts.filter((a) => /^11[12]/.test(a.code)).map((a) => ({ value: a.code, code: a.code, name: a.name })), [leafAccounts]);
  const [account, setAccount] = useState(accPick[0]?.value ?? "1111");
  const [date, setDate] = useState(isoToday());
  const [err, setErr] = useState("");
  const left = run.totals.net - run.totals.paid;
  const pay = async () => {
    setErr("");
    try {
      if (!(await confirmPairs("POST", `/payroll/runs/${run.id}/pay`, { account, date }))) return;
      onDone(await api.post<RunView>(`/payroll/runs/${run.id}/pay`, { account, date })); onClose(); } catch (e) { setErr(errText(e)); }
  };
  return (
    <Modal title={`Trả lương tháng ${run.month}`} onClose={onClose} footer={<><button className="btn ghost" onClick={onClose}>Đóng</button><button className="btn primary" data-nosave="" onClick={pay}>Lập chứng từ chi</button></>}>
      {err && <div className="alert err" role="alert">{err}</div>}
      <div className="form2">
        <label>Trả bằng</label><Picker items={accPick} value={account} onChange={setAccount} />
        <label>Ngày chi</label><DateInput aria-label="Ngày chi" value={date} onChange={(e) => setDate(e.target.value)} />
      </div>
      <p>Số còn phải trả: <b>{moneyZ(left)}</b> cho {run.lines.filter((l) => l.net > l.paid).length} người.</p>
      <PostingPreview path={`/payroll/runs/${run.id}/pay`} body={account ? { account, date } : "chọn tài khoản trả lương."} />
    </Modal>
  );
}

interface Typed { salary: number; version?: number }

function RunDetail({ id, onClose }: { id: number; onClose: () => void }) {
  const { bump, dataRev, me } = useApp();
  const [can] = useState(() => ({ edit: may(me, "payroll", ACT.edit), del: may(me, "payroll", ACT.del), post: may(me, "payroll", ACT.post), unpost: may(me, "payroll", ACT.unpost) }));
  const M = useModern();
  const [tab, setTab] = useState("lines");
  const [run, setRun] = useState<RunView | null>(null);
  const [err, setErr] = useState("");
  const [busy, setBusy] = useState(false);
  const [edits, setEdits] = useState<Record<number, Typed>>({});
  const [paying, setPaying] = useState(false);
  const [posting, setPosting] = useState(false);
  const [insuring, setInsuring] = useState<Line | null>(null);
  useEffect(() => { api.get<RunView>(`/payroll/runs/${id}`).then(setRun, (e) => setErr(errText(e))); }, [id, dataRev]);
  const act = async (fn: () => Promise<RunView | null>): Promise<boolean> => {
    setBusy(true); setErr("");
    try { const r = await fn(); if (r) setRun(r); bump(); return true; } catch (e) { setErr(errText(e)); return false; } finally { setBusy(false); }
  };
  const saveLines = async () => {
    let r: RunView | null = null;
    for (const [emp, t] of Object.entries(edits)) {
      const l = run!.lines.find((x) => x.employee_id === Number(emp));
      if (l) {
        try {
          r = await api.put<RunView>(`/payroll/runs/${id}/lines/${emp}`, { salary: t.salary, taxable_other: l.taxable_other, exempt_other: l.exempt_other, advance: l.advance, expected_version: t.version ?? null });
        } catch (e) {
          if (e instanceof ApiError && e.code === "version_conflict") await api.get<RunView>(`/payroll/runs/${id}`).then(setRun, () => {});
          else if (r) setRun(r);
          throw e;
        }
      }
      setEdits(({ [Number(emp)]: _done, ...rest }) => rest);
    }
    return r;
  };
  const drop = (emp: number) => setEdits(({ [emp]: _gone, ...rest }) => rest);
  const changedUnder = (l: Line) => { const t = edits[l.employee_id]; return t !== undefined && t.version !== undefined && l.version !== undefined && t.version !== l.version; };
  const saveSalaries = () => act(saveLines);
  const type = (l: Line, salary: number) => setEdits((s) => ({ ...s, [l.employee_id]: { salary, version: s[l.employee_id] ? s[l.employee_id].version : l.version } }));
  if (!run) return <Modal wide title="Bảng lương" onClose={onClose}>{err ? <div className="alert err">{err}</div> : <p className="muted">Đang tải…</p>}</Modal>;
  const draft = run.status === "draft";
  const runWarns = draft ? run.warnings ?? [] : [];
  const edited = Object.keys(edits).length > 0;
  const cols: Col<Line>[] = [
    { key: "c", title: "Mã", width: 80, render: (l) => l.code },
    { key: "n", title: "Họ và tên", render: (l) => <>{l.name}{l.warnings.length > 0 && <div className="small bad">{l.warnings.map(lineWarn).join("; ")}</div>}
      {draft && l.suggested_salary != null && <div className="small">Lương theo ngày làm việc: <b>{moneyZ(l.suggested_salary)}</b>{can.edit && <> <button type="button" className="btn small" aria-label={`Lấy số đề nghị cho ${l.code}`} onClick={() => type(l, l.suggested_salary!)}>Lấy số này</button></>}</div>}
      {changedUnder(l) && <div className="small bad" role="status">{l.edited_by ?? "Người khác"} vừa sửa lương dòng này thành {moneyZ(l.salary)}. <button type="button" className="btn small" onClick={() => drop(l.employee_id)}>Xem bản mới</button> <button type="button" className="btn small" onClick={() => setEdits({ ...edits, [l.employee_id]: { ...edits[l.employee_id], version: l.version } })}>Giữ số tôi nhập</button></div>}</> },
    { key: "s", title: "Lương", width: 130, align: "right", render: (l) => (draft && can.edit
      ? <input className="num u-w-120" aria-label={`Lương ${l.code}`} value={moneyZ(edits[l.employee_id]?.salary ?? l.salary)} onChange={(e) => type(l, parseMoney(e.target.value))} />
      : moneyZ(l.salary)), sum: (l) => l.salary },
    { key: "g", title: "Tổng thu nhập", width: 125, align: "right", render: (l) => moneyZ(l.gross), sum: (l) => l.gross },
    { key: "bh", title: "BH người lao động", width: 125, align: "right", render: (l) => <>{moneyZ(l.emp_bhxh + l.emp_bhyt + l.emp_bhtn)}{draft && can.edit && <div><button type="button" className="btn small" aria-label={`Bảo hiểm của ${l.code}`} disabled={busy || edited} title={edited ? "Lưu lương đã sửa trước" : "Bỏ tính hoặc nhập số bảo hiểm tháng này"} onClick={() => setInsuring(l)}>Sửa</button></div>}</>, sum: (l) => l.emp_bhxh + l.emp_bhyt + l.emp_bhtn },
    { key: "pit", title: "Thuế TNCN", width: 110, align: "right", render: (l) => moneyZ(l.pit), sum: (l) => l.pit },
    { key: "o", title: "Khấu trừ khác", width: 110, align: "right", render: (l) => moneyZ(l.union_due + l.advance + l.other_deduction), sum: (l) => l.union_due + l.advance + l.other_deduction },
    { key: "net", title: "Thực lĩnh", width: 125, align: "right", render: (l) => <b>{moneyZ(l.net)}</b>, sum: (l) => l.net },
    { key: "paid", title: "Đã trả", width: 115, align: "right", render: (l) => money(l.paid), sum: (l) => l.paid },
  ];
  const live = !draft && run.status !== "cancelled";
  const unpaid = live && run.totals.paid < run.totals.net;
  const part = {
    xoa: <button className="btn danger" disabled={busy} onClick={() => act(async () => { if (await askConfirm("Xóa bảng lương", `Xóa bảng lương nháp tháng ${run.month}.`, { ok: "Xóa", danger: true })) { await api.del(`/payroll/runs/${id}`); onClose(); } return null; })}>Xóa</button>,
    huy: <button className="btn" disabled={busy} onClick={() => act(async () => { const reason = await askReason("Hủy bảng lương", "Hủy chứng từ hạch toán lương. Phải hủy các lần trả lương trước. Nhập lý do.", { ok: "Hủy" }); return reason ? api.post<RunView>(`/payroll/runs/${id}/cancel`, { reason }) : null; })}>Hủy ghi sổ</button>,
    xl: <button className="btn" onClick={() => api.download(`/payroll/runs/${id}/export`, `bang-luong-${run.month}.xlsx`).catch((e) => setErr(errText(e)))}><Icon name="report" size={15} /> Xuất Excel</button>,
    luu: <button className="btn" disabled={busy} onClick={saveSalaries}>Lưu lương đã sửa</button>,
    cc: <button className="btn" disabled={busy || edited} onClick={() => act(() => api.post<RunView>(`/payroll/runs/${id}/apply-attendance`, {}))}>Lấy chấm công</button>,
    tl: <button className="btn" disabled={busy} onClick={() => act(() => api.post<RunView>(`/payroll/runs/${id}/recalc`, {}))}>Tính lại</button>,
    gs: <button className="btn primary" disabled={busy || edited} onClick={() => setPosting(true)}>Ghi sổ</button>,
    tr: <button className="btn primary" data-nosave="" onClick={() => setPaying(true)}>Trả lương</button>,
    table: <ReportExcel.Provider value><DataTable cols={cols} rows={run.lines} rowKey={(l) => String(l.employee_id)} empty="Bảng lương chưa có ai" /></ReportExcel.Provider>,
    pays: <table className="grid compact u-mt-4">
            <thead><tr><th>Chứng từ</th><th>Ngày</th><th className="right">Số tiền</th><th>Tình trạng</th><th /></tr></thead>
            <tbody>
              {run.payments.map((p) => (
                <tr key={p.id} className={p.active ? undefined : "muted"}>
                  <td><VNo no={p.voucher_no} /></td><td>{dmy(p.date)}</td><td className="right">{moneyZ(p.total)}</td><td>{p.active ? "Còn hiệu lực" : "Đã hủy"}</td>
                  <td>{p.active && can.unpost && <button className="btn small" disabled={busy} onClick={() => act(async () => {
                    const reason = await askReason("Hủy lần trả lương", `Hủy chứng từ chi ${p.voucher_no} (${moneyZ(p.total)}): lõi lập bút toán đảo, số đã trả của từng người giảm tương ứng. Nhập lý do.`, { ok: "Hủy lần trả" });
                    return reason ? api.post<RunView>(`/payroll/payments/${p.id}/cancel`, { reason }) : null;
                  })}>Hủy lần trả</button>}</td>
                </tr>
              ))}
            </tbody>
          </table>,
  };
  const notice = runWarns.length > 0 && <div className="alert warn"><b>Xem lại trước khi ghi sổ:</b><ul>{runWarns.map((w) => <li key={w}>{w}</li>)}</ul></div>;
  const dialogs = (
    <>
      {posting && <PostPayrollDialog run={run} onClose={() => setPosting(false)} onDone={(r) => { setRun(r); bump(); }} />}
      {insuring && <InsuranceDialog run={run} line={insuring} onClose={() => setInsuring(null)} onDone={(r) => { setRun(r); bump(); }} />}
      {paying && <PayDialog run={run} onClose={() => setPaying(false)} onDone={(r) => { setRun(r); bump(); }} />}
    </>
  );

  if (M) {
    const left = run.totals.net - run.totals.paid;
    const save = async () => (edited ? act(saveLines) : true);
    return (
      <M.Form vm={{
        cls: "m-payroll", name: `Bảng lương tháng ${run.month.split("-").reverse().join("/")}`, no: run.voucher_no ?? "",
        badge: <span className={"badge " + (draft ? "draft" : run.status === "cancelled" ? "cancelled" : "posted")}>{STATUS[run.status] ?? run.status}</span>,
        state: edited ? `${Object.keys(edits).length} người đã sửa lương, chưa lưu` : undefined, tools: part.xl,
        fields: [], sum: { label: "", value: null },
        above: (
          <>
          <div className="m-stats">
            {([["Số người", String(run.totals.employees)], ["Tổng thu nhập", moneyZ(run.totals.gross)], ["Thuế TNCN", moneyZ(run.totals.pit)], ["Chi phí doanh nghiệp", moneyZ(run.totals.cost)], ["Thực lĩnh", moneyZ(run.totals.net)], ["Còn phải trả", moneyZ(live ? left : run.totals.net)]] as [string, string][]).map(([l, v]) => <div key={l}><span>{l}</span><b>{v}</b></div>)}
          </div>
          {notice}
          </>
        ),
        tabs: [{ id: "lines", label: `Bảng lương (${run.lines.length})` }, { id: "post", label: "Bút toán" }, { id: "pays", label: `Các lần trả${run.payments.length ? ` (${run.payments.length})` : ""}` }], tab, setTab,
        panes: () => (
          <>
            <div className={"vgrid" + (tab === "lines" ? "" : " m-hide")} data-tab="lines">{part.table}</div>
            {tab === "post" && <div className="vgrid" data-tab="post">{draft
              ? <PostingPreview path={`/payroll/runs/${id}/post`} body={edited ? "lưu lương đã sửa trước." : { acknowledge_warnings: true }} note="Theo tài khoản ở Thiết lập lương. Khi bấm Ghi sổ, đổi được tài khoản cho riêng lần này." />
              : <p className="gridnote">{run.voucher_no ? <>Bút toán lương đã ghi ở chứng từ <VNo no={run.voucher_no} />.</> : "Bảng lương này không còn bút toán trên sổ."}</p>}</div>}
            {tab === "pays" && <div className="vgrid" data-tab="pays">{run.payments.length ? part.pays : <p className="gridnote">Chưa trả lần nào.{draft ? " Ghi sổ bảng lương rồi mới trả được." : ""}</p>}</div>}
          </>
        ),
        actions: draft && can.edit && tab === "lines" ? <>{part.cc}{part.tl}</> : undefined,
        hint: draft && can.edit && tab === "lines" ? "Sửa ô Lương rồi bấm Lưu lương đã sửa: máy chủ tính lại bảo hiểm, thuế, thực lĩnh." : undefined,
        editing: draft && can.edit, dirty: edited, busy, err, what: `Lương đã sửa của tháng ${run.month}`, leave: onClose, saveDraft: save,
        note: edited ? "Lưu lương đã sửa rồi mới ghi sổ được" : undefined,
        undo: live && can.unpost && part.huy, dialogs,
        over: { own: true, save: () => { if (edited) void save(); }, noSave: "" },
        foot: <>{draft && can.del && part.xoa}{draft && edited && part.luu}{draft && can.post && part.gs}{unpaid && can.post && part.tr}</>,
      }} />
    );
  }
  return (
    <Modal wide="xl" title={`Bảng lương tháng ${run.month} · ${STATUS[run.status] ?? run.status}${run.voucher_no ? " · " + run.voucher_no : ""}`} onClose={onClose} changed={edited}
      footer={<>
        {draft && can.del && part.xoa}
        {live && can.unpost && part.huy}
        {part.xl}
        <span className="spacer" />
        {draft && edited && part.luu}
        {draft && can.edit && part.cc}
        {draft && can.edit && part.tl}
        {draft && can.post && part.gs}
        {unpaid && can.post && part.tr}
      </>}>
      {err && <div className="alert err" role="alert">{err}</div>}
      <div className="balstrip">
        <span>{run.totals.employees} người</span><span>Tổng thu nhập <b>{moneyZ(run.totals.gross)}</b></span><span>Thuế TNCN <b>{moneyZ(run.totals.pit)}</b></span>
        <span>Thực lĩnh <b>{moneyZ(run.totals.net)}</b></span><span>Tổng chi phí doanh nghiệp <b>{moneyZ(run.totals.cost)}</b></span>
      </div>
      {notice}
      {part.table}
      {run.payments.length > 0 && (
        <div className="small u-mt-8">
          <b>Các lần trả lương</b>
          {part.pays}
        </div>
      )}
      {draft && can.edit && <p className="muted small">Sửa ô Lương rồi bấm Lưu lương đã sửa; lõi tính lại bảo hiểm, thuế và thực lĩnh. Bảng lương nháp chưa ghi sổ.</p>}
      {dialogs}
    </Modal>
  );
}

export function PayrollRuns() {
  const { bump, me } = useApp();
  const list = useLoad(() => api.get<RunRow[]>("/payroll/runs"), []);
  const [open, setOpenState] = useState<number | null>(null);
  const setOpen = (id: number | null, thang?: string) => {
    setOpenState(id);
    const h = parseHash(location.hash);
    if (h.mod !== "payroll") return;
    const { thang: _t, bang: _b, ...rest } = h.params;
    replaceHash(buildHash("payroll", "runs", id === null ? rest : { ...rest, thang: thang ?? "", bang: String(id) }));
  };
  const asked = useRef(false);
  useEffect(() => {
    if (asked.current || !list.data) return;
    asked.current = true;
    const h = parseHash(location.hash);
    if (h.mod !== "payroll" || (h.tab && h.tab !== "runs") || !(h.params.thang || h.params.bang)) return;
    const live = (r: RunRow) => r.status !== "cancelled";
    const hit = list.data.find((r) => String(r.id) === h.params.bang) ?? list.data.find((r) => r.month === h.params.thang && live(r)) ?? list.data.find((r) => r.month === h.params.thang);
    if (hit) setOpen(hit.id, hit.month);
  }, [list.data]); // eslint-disable-line react-hooks/exhaustive-deps
  const [month, setMonth] = useState(isoToday().slice(0, 7));
  const [err, setErr] = useState("");
  const [idem, setIdem] = useState(uid);
  const create = async () => {
    setErr("");
    try { const r = await api.post<RunView>("/payroll/runs", { month }, idem + month); setIdem(uid()); bump(); setOpen(r.id, r.month); } catch (e) { setErr(errText(e)); }
  };
  const cols: Col<RunRow>[] = [
    { key: "m", title: "Tháng", width: 90, render: (r) => r.month },
    { key: "s", title: "Tình trạng", width: 120, render: (r) => STATUS[r.status] ?? r.status },
    { key: "e", title: "Số người", width: 90, align: "center", render: (r) => r.employees },
    { key: "g", title: "Tổng thu nhập", width: 140, align: "right", render: (r) => moneyZ(r.gross) },
    { key: "n", title: "Thực lĩnh", width: 140, align: "right", render: (r) => moneyZ(r.net) },
    { key: "p", title: "Đã trả", width: 140, align: "right", render: (r) => money(r.paid) },
    { key: "v", title: "Chứng từ", render: (r) => vnoCell(r), text: (r) => r.voucher_no ?? "" },
  ];
  return (
    <div className="listpage">
      <div className="toolbar">
        <label className="tlabel">Tháng</label><MonthInput aria-label="Tháng lương" value={month} onChange={(e) => e.target.value && setMonth(e.target.value)} />
        {may(me, "payroll", ACT.create) && <button className="btn primary" onClick={create}><Icon name="plus" size={15} /> Lập bảng lương</button>}
        <div className="spacer" /><ExportButtons />
      </div>
      {err && <div className="alert err" role="alert">{err}</div>}
      <DataTable cols={cols} rows={list.data ?? []} rowKey={(r) => String(r.id)} loading={list.loading} error={list.error} onOpen={(r) => setOpen(r.id, r.month)} openCol="m" openTitle="Xem bảng lương" empty="Chưa có bảng lương" />
      {open !== null && <RunDetail id={open} onClose={() => setOpen(null)} />}
    </div>
  );
}

export function PayrollSettingView() {
  const { leafAccounts, me } = useApp();
  const s = useLoad(() => api.get<Setting>("/payroll/setting"), []);
  const [f, setF] = useState<Setting | null>(null);
  const [msg, setMsg] = useState("");
  useEffect(() => setF(s.data), [s.data]);
  const pick = useMemo(() => leafAccounts.filter((a) => /^(6|3382|622|627|641|642|154)/.test(a.code)).map((a) => ({ value: a.code, code: a.code, name: a.name })), [leafAccounts]);
  if (!f) return <p className="muted">{s.error || "Đang tải…"}</p>;
  const save = async () => { setMsg(""); try { setF(await api.put<Setting>("/payroll/setting", f)); setMsg("Đã lưu."); } catch (e) { setMsg(errText(e)); } };
  return (
    <div className="listpage u-maxw-640">
      <div className="form2">
        <label>Vùng lương tối thiểu</label><select aria-label="Vùng" value={f.region} onChange={(e) => setF({ ...f, region: Number(e.target.value) })}>{[1, 2, 3, 4].map((r) => <option key={r} value={r}>Vùng {r}</option>)}</select>
        <label>TK chi phí: quản lý doanh nghiệp</label><Picker items={pick} value={f.acct_admin} onChange={(v) => setF({ ...f, acct_admin: v })} />
        <label>TK chi phí: bán hàng</label><Picker items={pick} value={f.acct_selling} onChange={(v) => setF({ ...f, acct_selling: v })} />
        <label>TK chi phí: quản lý phân xưởng</label><Picker items={pick} value={f.acct_production} onChange={(v) => setF({ ...f, acct_production: v })} />
        <label>TK chi phí: trực tiếp sản xuất</label><Picker items={pick} value={f.acct_direct} onChange={(v) => setF({ ...f, acct_direct: v })} />
        <label>TK kinh phí công đoàn</label><Picker items={pick} value={f.acct_union_due} onChange={(v) => setF({ ...f, acct_union_due: v })} />
      </div>
      <div className="gridbtns"><Act note={"Áp dụng cho các lần ghi sổ lương sau, bảng lương đã ghi không đổi"}>{may(me, "payroll", ACT.edit) && <button className="btn primary" onClick={save}>Lưu</button>}{msg && <span>{msg}</span>}</Act></div>
    </div>
  );
}
