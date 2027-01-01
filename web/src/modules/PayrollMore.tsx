import { MonthInput } from "../components/MonthInput";
import { PersonYearDialog } from "./PersonYear";
import { useDrillTo } from "../components/Drill";
import { canScreen, useReportParams } from "../drill";
import { linkKey } from "../a11y";
import { MoneyInput } from "../components/MoneyInput";
import { DateInput } from "../components/DateInput";
import { Fragment, useMemo, useState, type ReactNode } from "react";
import { api, errText } from "../api";
import { askConfirm } from "../components/Ask";
import { DataTable, ReportExcel, type Col } from "../components/DataTable";
import { Icon } from "../components/Icons";
import { Modal } from "../components/Modal";
import { Picker } from "../components/Picker";
import { dmy, isoToday, money, moneyZ, parseMoney, uid } from "../format";
import { useApp, useLoad } from "../store";
import { normalizeTaxCode, taxCodeError } from "../taxcode";
import { ACT, may, type Employee } from "./Payroll";
import { COMPANY_WIDE, RESPONSIBILITY } from "./TaxEdit";

const thisMonth = () => isoToday().slice(0, 7);
const dec = (s: string) => s.trim().replace(",", ".");
const isNum = (s: string) => s.trim() === "" || /^\d+([.,]\d+)?$/.test(s.trim());

function useEmployees() {
  const l = useLoad(() => api.get<Employee[]>("/payroll/employees"), []);
  const items = useMemo(() => (l.data ?? []).map((e) => ({ value: String(e.id), code: e.code, name: e.name })), [l.data]);
  return { list: l.data ?? [], items };
}

export interface Attendance {
  employee_id: number; code: string; name: string; month: string; std_days: string; worked_days: string; paid_leave_days: string;
  ot_weekday_hours: string; ot_rest_hours: string; ot_holiday_hours: string; night_hours: string; note: string; warnings: string[];
  extra_taxable?: number; extra_exempt?: number; base_salary?: number; hourly?: number; salary?: number; ot_taxable?: number; ot_exempt?: number;
}
export interface AttForm { std: string; worked: string; leave: string; otw: string; otr: string; oth: string; night: string; taxable: number; exempt: number; note: string }

export function buildAttendance(employee_id: number, month: string, f: AttForm) {
  if (!employee_id) return "Chọn nhân viên.";
  if (!/^\d{4}-\d{2}$/.test(month)) return "Chọn tháng.";
  for (const [v, n] of [[f.std, "Công chuẩn"], [f.worked, "Ngày công"], [f.leave, "Nghỉ có lương"], [f.otw, "Làm thêm ngày thường"], [f.otr, "Làm thêm ngày nghỉ"], [f.oth, "Làm thêm ngày lễ"], [f.night, "Giờ làm đêm"]] as const)
    if (!isNum(v)) return `${n} phải là số.`;
  if (!(Number(dec(f.std)) > 0)) return "Nhập số ngày công chuẩn của tháng.";
  if (f.worked.trim() === "") return "Nhập số ngày công thực tế.";
  if (Number(dec(f.worked)) + Number(dec(f.leave || "0")) > Number(dec(f.std)) + 0.0001) return "Ngày công cộng nghỉ có lương vượt công chuẩn.";
  const o = (s: string) => (s.trim() === "" ? "0" : dec(s));
  return {
    employee_id, month, std_days: dec(f.std), worked_days: dec(f.worked), paid_leave_days: o(f.leave), ot_weekday_hours: o(f.otw), ot_rest_hours: o(f.otr),
    ot_holiday_hours: o(f.oth), night_hours: o(f.night), extra_taxable: f.taxable || 0, extra_exempt: f.exempt || 0, note: f.note.trim(),
  };
}

function AttendanceDialog({ month, row, onClose, onSaved }: { month: string; row: Attendance | null; onClose: () => void; onSaved: () => void }) {
  const { me } = useApp();
  const pay = may(me, "payroll", ACT.use);
  const emps = useEmployees();
  const [emp, setEmp] = useState(row ? String(row.employee_id) : "");
  const [f, setF] = useState<AttForm>({
    std: row?.std_days ?? "26", worked: row?.worked_days ?? "", leave: row?.paid_leave_days ?? "", otw: row?.ot_weekday_hours ?? "", otr: row?.ot_rest_hours ?? "",
    oth: row?.ot_holiday_hours ?? "", night: row?.night_hours ?? "", taxable: row?.extra_taxable ?? 0, exempt: row?.extra_exempt ?? 0, note: row?.note ?? "",
  });
  const [err, setErr] = useState("");
  const save = async () => {
    const b = buildAttendance(Number(emp), month, f);
    if (typeof b === "string") { setErr(b); return; }
    try { await api.put("/payroll/attendance", b); onSaved(); onClose(); } catch (e) { setErr(errText(e)); }
  };
  const t = (k: keyof AttForm, label: string) => <><label>{label}</label><input className="num" aria-label={label} value={f[k] as string} onChange={(e) => setF({ ...f, [k]: e.target.value })} /></>;
  return (
    <Modal title={`Chấm công tháng ${month}`} onClose={onClose} footer={<><button className="btn ghost" onClick={onClose}>Đóng</button><button className="btn primary" onClick={save}>Cất</button></>}>
      {err && <div className="alert err" role="alert">{err}</div>}
      <div className="form2">
        <label>Nhân viên</label>{row ? <span>{row.code} {row.name}</span> : <Picker items={emps.items} value={emp} onChange={setEmp} placeholder="Chọn nhân viên" />}
        {t("std", "Công chuẩn")}{t("worked", "Ngày công thực tế")}{t("leave", "Nghỉ có lương (ngày)")}
        {t("otw", "Làm thêm ngày thường (giờ)")}{t("otr", "Làm thêm ngày nghỉ (giờ)")}{t("oth", "Làm thêm ngày lễ (giờ)")}{t("night", "Làm đêm (giờ)")}
        {pay && <><label>Phụ cấp chịu thuế</label><MoneyInput className="num" aria-label="Phụ cấp chịu thuế" value={f.taxable} onValue={(n) => setF({ ...f, taxable: n })} />
        <label>Phụ cấp không chịu thuế</label><MoneyInput className="num" aria-label="Phụ cấp không chịu thuế" value={f.exempt} onValue={(n) => setF({ ...f, exempt: n })} /></>}
        <label>Ghi chú</label><input aria-label="Ghi chú" value={f.note} onChange={(e) => setF({ ...f, note: e.target.value })} />
      </div>
      <p className="muted small">Lõi tính lương theo ngày công, tiền làm thêm giờ (phần chênh không chịu thuế) và cảnh báo nếu vượt giới hạn giờ làm thêm.</p>
    </Modal>
  );
}

export function AttendanceScreen() {
  const { me } = useApp();
  const pay = may(me, "payroll", ACT.use), canEdit = may(me, "attendance", ACT.edit);
  const [month, setMonth] = useState(thisMonth());
  const l = useLoad(() => api.get<Attendance[]>(`/payroll/attendance?month=${month}`), [month]);
  const [edit, setEdit] = useState<Attendance | null | "new">(null);
  const [err, setErr] = useState("");
  const del = async (r: Attendance) => {
    if (!(await askConfirm("Xóa chấm công", `Xóa chấm công tháng ${month} của ${r.code} ${r.name}.`, { ok: "Xóa", danger: true }))) return;
    try { await api.del(`/payroll/attendance/${month}/${r.employee_id}`); l.reload(); } catch (e) { setErr(errText(e)); }
  };
  const cols: Col<Attendance>[] = [
    { key: "c", title: "Mã", width: 90, render: (r) => (canEdit ? <a className="link" role="button" tabIndex={0} onKeyDown={linkKey} onClick={() => setEdit(r)}>{r.code}</a> : r.code) },
    { key: "n", title: "Họ và tên", render: (r) => <>{r.name}{r.warnings.length > 0 && <div className="small bad">{r.warnings.join("; ")}</div>}</> },
    { key: "s", title: "Công chuẩn", width: 90, align: "right", render: (r) => r.std_days },
    { key: "w", title: "Ngày công", width: 90, align: "right", render: (r) => r.worked_days },
    { key: "l", title: "Nghỉ có lương", width: 100, align: "right", render: (r) => r.paid_leave_days },
    { key: "o", title: "Giờ làm thêm", width: 100, align: "right", render: (r) => String(Number(r.ot_weekday_hours) + Number(r.ot_rest_hours) + Number(r.ot_holiday_hours)) },
    ...(pay ? ([["sal", "Lương theo công", 130, (r) => r.salary ?? 0], ["ot", "Tiền làm thêm", 120, (r) => (r.ot_taxable ?? 0) + (r.ot_exempt ?? 0)], ["x", "Phụ cấp", 110, (r) => (r.extra_taxable ?? 0) + (r.extra_exempt ?? 0)]] as [string, string, number, (r: Attendance) => number][])
      .map(([key, title, width, of]): Col<Attendance> => ({ key, title, width, align: "right", render: (r) => moneyZ(of(r)), sum: of })) : []),
    { key: "d", title: "", width: 40, render: (r) => canEdit && <button className="iconbtn small" title="Xóa" aria-label={`Xóa chấm công ${r.code}`} onClick={() => del(r)}><Icon name="trash" size={14} /></button> },
  ];
  return (
    <div className="listpage">
      <div className="toolbar">
        <label className="tlabel">Tháng</label><MonthInput aria-label="Tháng chấm công" value={month} onChange={(e) => e.target.value && setMonth(e.target.value)} />
        {canEdit && <button className="btn primary" onClick={() => setEdit("new")}><Icon name="plus" size={15} /> Chấm công</button>}
        <div className="spacer" />
      </div>
      {err && <div className="alert err" role="alert">{err}</div>}
      <DataTable cols={cols} rows={l.data ?? []} rowKey={(r) => String(r.employee_id)} loading={l.loading} error={l.error} onOpen={canEdit ? setEdit : undefined} empty="Chưa chấm công tháng này" sumLabel="Cộng" />
      {pay && <p className="muted small">Sau khi chấm công, mở bảng lương tháng và bấm Lấy chấm công để đưa lương theo công, làm thêm và phụ cấp vào bảng lương nháp.</p>}
      {edit && <AttendanceDialog month={month} row={edit === "new" ? null : edit} onClose={() => setEdit(null)} onSaved={l.reload} />}
    </div>
  );
}

interface AdvanceRow { employee_id: number; code: string; name: string; balance: number; oldest_date: string | null; last_date: string | null; age_days: number | null; overdue: boolean }
interface AdvanceRegister { date: string; overdue_days: number; total: number; overdue_total: number; rows: AdvanceRow[] }

export function buildAdvance(f: { employee: string; account: string; amount: number; date: string; memo: string }) {
  if (!Number(f.employee)) return "Chọn nhân viên.";
  if (!/^11[12]/.test(f.account)) return "Chọn tài khoản tiền mặt hoặc tiền gửi.";
  if (!(f.amount > 0)) return "Nhập số tiền.";
  if (!f.date) return "Nhập ngày.";
  return { employee_id: Number(f.employee), account: f.account, amount: f.amount, date: f.date, memo: f.memo.trim() };
}

function AdvanceDialog({ refund, pre, onClose, onDone }: { refund: boolean; pre?: AdvanceRow; onClose: () => void; onDone: (no: string) => void }) {
  const { leafAccounts } = useApp();
  const emps = useEmployees();
  const accPick = useMemo(() => leafAccounts.filter((a) => /^11[12]/.test(a.code)).map((a) => ({ value: a.code, code: a.code, name: a.name })), [leafAccounts]);
  const [f, setF] = useState({ employee: pre ? String(pre.employee_id) : "", account: accPick[0]?.value ?? "1111", amount: refund && pre ? pre.balance : 0, date: isoToday(), memo: "" });
  const [err, setErr] = useState("");
  const [busy, setBusy] = useState(false);
  const idem = useState(uid)[0];
  const save = async () => {
    const b = buildAdvance(f);
    if (typeof b === "string") { setErr(b); return; }
    setBusy(true); setErr("");
    try { const r = await api.post<{ voucher_no: string }>(refund ? "/payroll/advances/refund" : "/payroll/advances", b, idem); onDone(r.voucher_no); onClose(); } catch (e) { setErr(errText(e)); } finally { setBusy(false); }
  };
  return (
    <Modal title={refund ? "Thu hoàn tạm ứng" : "Chi tạm ứng cho nhân viên"} onClose={onClose}
      footer={<><button className="btn ghost" onClick={onClose}>Đóng</button><button className="btn primary" data-nosave="" disabled={busy} onClick={save}>{refund ? "Lập phiếu thu" : "Lập phiếu chi"}</button></>}>
      {err && <div className="alert err" role="alert">{err}</div>}
      <div className="form2">
        <label>Nhân viên</label><Picker items={emps.items} value={f.employee} onChange={(v) => setF({ ...f, employee: v })} placeholder="Chọn nhân viên" />
        <label>{refund ? "Thu vào" : "Chi từ"}</label><Picker items={accPick} value={f.account} onChange={(v) => setF({ ...f, account: v })} />
        <label>Số tiền</label><MoneyInput className="num" aria-label="Số tiền" value={f.amount} onValue={(n) => setF({ ...f, amount: n })} />
        <label>Ngày</label><DateInput aria-label="Ngày" value={f.date} onChange={(e) => setF({ ...f, date: e.target.value })} />
        <label>Diễn giải</label><input aria-label="Diễn giải" value={f.memo} onChange={(e) => setF({ ...f, memo: e.target.value })} />
      </div>
      <p className="muted small">{refund ? "Ghi Nợ tiền, Có 141 theo nhân viên." : "Ghi Nợ 141 theo nhân viên, Có tiền. Số còn tạm ứng được trừ vào lương khi lập bảng lương."}</p>
    </Modal>
  );
}

export function AdvancesScreen() {
  const { bump, me } = useApp();
  const canPay = may(me, "payroll", ACT.post);
  const [p, setP] = useReportParams("payadv");
  const date = p.to || isoToday();
  const setDate = (v: string) => setP({ to: v });
  const book = useDrillTo("Sổ theo dõi tạm ứng")("reports", "lines");
  const openBook = book && ((r: AdvanceRow) => book({ account: "141", object: r.code, from: `${date.slice(0, 4)}-01-01`, to: date, rk: "custom" }, { name: `Còn tạm ứng của ${r.name}`, value: r.balance }));
  const [days, setDays] = useState("30");
  const l = useLoad(() => api.get<AdvanceRegister>(`/payroll/advances?date=${date}&overdue_days=${Number(days) || 30}`), [date, days]);
  const [dlg, setDlg] = useState<{ refund: boolean; pre?: AdvanceRow } | null>(null);
  const [note, setNote] = useState("");
  const cols: Col<AdvanceRow>[] = [
    { key: "c", title: "Mã", width: 90, render: (r) => r.code },
    { key: "n", title: "Nhân viên", render: (r) => r.name },
    { key: "o", title: "Ứng từ ngày", width: 110, render: (r) => (r.oldest_date ? dmy(r.oldest_date) : "") },
    { key: "a", title: "Số ngày", width: 80, align: "right", render: (r) => r.age_days ?? "" },
    { key: "b", title: "Còn phải thu", width: 140, align: "right", render: (r) => <span className={r.overdue ? "bad" : ""}>{moneyZ(r.balance)}</span>, sum: (r) => r.balance },
    { key: "x", title: "", width: 110, render: (r) => (r.balance > 0 && r.employee_id > 0 && canPay ? <button className="btn small" onClick={() => setDlg({ refund: true, pre: r })}>Thu hoàn ứng</button> : null) },
  ];
  return (
    <div className="listpage">
      <div className="toolbar">
        <label className="tlabel">Đến ngày</label><DateInput aria-label="Đến ngày" value={date} onChange={(e) => e.target.value && setDate(e.target.value)} />
        <label className="tlabel">Quá hạn sau</label><input className="num u-w-60" aria-label="Số ngày quá hạn" value={days} onChange={(e) => setDays(e.target.value)} /><span className="small">ngày</span>
        {canPay && <><button className="btn primary" onClick={() => setDlg({ refund: false })}><Icon name="plus" size={15} /> Chi tạm ứng</button>
        <button className="btn" onClick={() => setDlg({ refund: true })}>Thu hoàn ứng</button></>}
        <div className="spacer" />
        <button className="btn" onClick={() => api.download("/payroll/advances/export", `so-tam-ung-${date}.xlsx`, { date, overdue_days: Number(days) || 30 }).catch((e) => setNote(errText(e)))}><Icon name="report" size={15} /> Xuất Excel</button>
      </div>
      {note && <div className="alert ok" role="status">{note}</div>}
      {l.data && <div className="balstrip"><span>Tổng còn tạm ứng <b>{moneyZ(l.data.total)}</b></span><span>Quá hạn <b className={l.data.overdue_total ? "bad" : ""}>{moneyZ(l.data.overdue_total)}</b></span></div>}
      <ReportExcel.Provider value><DataTable cols={cols} rows={l.data?.rows ?? []} rowKey={(r) => r.code} loading={l.loading} error={l.error} onOpen={openBook} openCol="c" openTitle="Xem các lần tạm ứng, hoàn ứng của nhân viên" empty="Không có ai còn tạm ứng" sumLabel="Cộng" /></ReportExcel.Provider>
      {dlg && <AdvanceDialog refund={dlg.refund} pre={dlg.pre} onClose={() => setDlg(null)} onDone={(no) => { setNote(`Đã lập chứng từ ${no}.`); bump(); l.reload(); }} />}
    </div>
  );
}

interface Leave { id: number; employee_id: number; code: string; name: string; kind: string; kind_label: string; from_date: string; to_date: string; note: string; warnings: string[]; months: { month: string; working_days: number; total_days: number; suspended: boolean }[] }
export const LEAVE_KINDS: [string, string][] = [["sick", "Nghỉ ốm đau"], ["maternity", "Nghỉ thai sản"], ["unpaid", "Nghỉ không lương"]];

export function buildLeave(f: { employee: string; kind: string; from: string; to: string; note: string }) {
  if (!Number(f.employee)) return "Chọn nhân viên.";
  if (!LEAVE_KINDS.some(([k]) => k === f.kind)) return "Chọn loại nghỉ.";
  if (!f.from || !f.to) return "Nhập ngày bắt đầu và ngày kết thúc.";
  if (f.to < f.from) return "Ngày kết thúc phải sau ngày bắt đầu.";
  return { employee_id: Number(f.employee), kind: f.kind, from_date: f.from, to_date: f.to, note: f.note.trim() };
}

function LeaveDialog({ onClose, onSaved }: { onClose: () => void; onSaved: () => void }) {
  const emps = useEmployees();
  const [f, setF] = useState({ employee: "", kind: "sick", from: isoToday(), to: isoToday(), note: "" });
  const [err, setErr] = useState("");
  const idem = useState(uid)[0];
  const save = async () => {
    const b = buildLeave(f);
    if (typeof b === "string") { setErr(b); return; }
    try { await api.post("/payroll/leaves", b, idem); onSaved(); onClose(); } catch (e) { setErr(errText(e)); }
  };
  return (
    <Modal title="Ghi nhận nghỉ dài ngày" onClose={onClose} footer={<><button className="btn ghost" onClick={onClose}>Đóng</button><button className="btn primary" onClick={save}>Cất</button></>}>
      {err && <div className="alert err" role="alert">{err}</div>}
      <div className="form2">
        <label>Nhân viên</label><Picker items={emps.items} value={f.employee} onChange={(v) => setF({ ...f, employee: v })} placeholder="Chọn nhân viên" />
        <label>Loại nghỉ</label><select aria-label="Loại nghỉ" value={f.kind} onChange={(e) => setF({ ...f, kind: e.target.value })}>{LEAVE_KINDS.map(([v, l]) => <option key={v} value={v}>{l}</option>)}</select>
        <label>Từ ngày</label><DateInput aria-label="Từ ngày" value={f.from} onChange={(e) => setF({ ...f, from: e.target.value })} />
        <label>Đến ngày</label><DateInput aria-label="Đến ngày" value={f.to} onChange={(e) => setF({ ...f, to: e.target.value })} />
        <label>Ghi chú</label><input aria-label="Ghi chú" value={f.note} onChange={(e) => setF({ ...f, note: e.target.value })} />
      </div>
      <p className="muted small">Tháng nào nghỉ từ 14 ngày làm việc trở lên thì lõi tạm dừng đóng bảo hiểm và đưa vào báo cáo tăng giảm lao động.</p>
    </Modal>
  );
}

export function LeavesScreen() {
  const { me } = useApp();
  const canEdit = may(me, "attendance", ACT.edit);
  const [month, setMonth] = useState("");
  const l = useLoad(() => api.get<Leave[]>(`/payroll/leaves${month ? `?month=${month}` : ""}`), [month]);
  const [adding, setAdding] = useState(false);
  const [err, setErr] = useState("");
  const del = async (r: Leave) => {
    if (!(await askConfirm("Xóa nghỉ dài ngày", `Xóa ${r.kind_label.toLowerCase()} của ${r.code} từ ${dmy(r.from_date)} đến ${dmy(r.to_date)}.`, { ok: "Xóa", danger: true }))) return;
    try { await api.del(`/payroll/leaves/${r.id}`); l.reload(); } catch (e) { setErr(errText(e)); }
  };
  const cols: Col<Leave>[] = [
    { key: "c", title: "Mã", width: 90, render: (r) => r.code },
    { key: "n", title: "Nhân viên", render: (r) => <>{r.name}{r.warnings.length > 0 && <div className="small bad">{r.warnings.join("; ")}</div>}</> },
    { key: "k", title: "Loại nghỉ", width: 140, render: (r) => r.kind_label },
    { key: "f", title: "Từ ngày", width: 100, render: (r) => dmy(r.from_date) },
    { key: "t", title: "Đến ngày", width: 100, render: (r) => dmy(r.to_date) },
    { key: "m", title: "Tạm dừng đóng BH", width: 170, render: (r) => r.months.filter((m) => m.suspended).map((m) => m.month).join(", ") },
    { key: "d", title: "", width: 40, render: (r) => canEdit && <button className="iconbtn small" title="Xóa" aria-label={`Xóa nghỉ ${r.code}`} onClick={() => del(r)}><Icon name="trash" size={14} /></button> },
  ];
  return (
    <div className="listpage">
      <div className="toolbar">
        <label className="tlabel">Tháng</label><MonthInput aria-label="Lọc tháng" value={month} onChange={(e) => setMonth(e.target.value)} />
        {month && <button className="btn small" onClick={() => setMonth("")}>Tất cả</button>}
        {canEdit && <button className="btn primary" onClick={() => setAdding(true)}><Icon name="plus" size={15} /> Ghi nhận nghỉ</button>}
        <div className="spacer" />
        <button className="btn" onClick={() => api.download("/payroll/leaves/export", "so-nghi-dai-ngay.xlsx", month ? { month } : undefined).catch((e) => setErr(errText(e)))}><Icon name="report" size={15} /> Xuất Excel</button>
      </div>
      {err && <div className="alert err" role="alert">{err}</div>}
      <ReportExcel.Provider value><DataTable cols={cols} rows={l.data ?? []} rowKey={(r) => String(r.id)} loading={l.loading} error={l.error} empty="Chưa có ai nghỉ dài ngày" /></ReportExcel.Provider>
      {adding && <LeaveDialog onClose={() => setAdding(false)} onSaved={l.reload} />}
    </div>
  );
}

interface InsRow { code: string; name: string; insurance_salary: number; emp_bhxh: number; emp_bhyt: number; emp_bhtn: number; er_bhxh: number; er_bhyt: number; er_bhtn: number; er_tnld: number; er_kpcd: number; union_due: number; total: number }
interface InsReport { month: string; run_status: string; rows: InsRow[]; totals: { people: number; total: number } }
interface ChangeRow { employee_id: number; code: string; name: string; kind: string; reason: string; from_salary: number; to_salary: number; warnings: string[] }
interface Changes { month: string; previous_month: string; run_status: string; rows: ChangeRow[]; summary: { increase: number; decrease: number; adjust: number; insured_before: number; insured_after: number; fund_before: number; fund_after: number }; warnings: string[] }
const CHANGE_KIND: Record<string, string> = { increase: "Tăng", decrease: "Giảm", adjust: "Điều chỉnh mức đóng" };

export function InsuranceScreen() {
  const [month, setMonth] = useState(thisMonth());
  const [view, setView] = useState<"report" | "changes">("report");
  const rep = useLoad(() => api.get<InsReport>(`/payroll/insurance-report?month=${month}`), [month]);
  const chg = useLoad(() => api.get<Changes>(`/payroll/insurance-changes?month=${month}`), [month]);
  const [err, setErr] = useState("");
  const [person, setPerson] = useState<InsRow | null>(null);
  const emp = (r: InsRow) => r.emp_bhxh + r.emp_bhyt + r.emp_bhtn;
  const er = (r: InsRow) => r.er_bhxh + r.er_bhyt + r.er_bhtn + r.er_tnld;
  const rcols: Col<InsRow>[] = [
    { key: "c", title: "Mã", width: 90, render: (r) => r.code },
    { key: "n", title: "Họ và tên", render: (r) => r.name },
    { key: "s", title: "Lương đóng BH", width: 130, align: "right", render: (r) => moneyZ(r.insurance_salary), sum: (r) => r.insurance_salary },
    { key: "e", title: "Người lao động đóng", width: 140, align: "right", render: (r) => moneyZ(emp(r)), sum: emp },
    { key: "r", title: "Doanh nghiệp đóng", width: 140, align: "right", render: (r) => moneyZ(er(r)), sum: er },
    { key: "k", title: "Kinh phí công đoàn", width: 130, align: "right", render: (r) => moneyZ(r.er_kpcd), sum: (r) => r.er_kpcd },
    { key: "u", title: "Đoàn phí", width: 100, align: "right", render: (r) => moneyZ(r.union_due), sum: (r) => r.union_due },
    { key: "t", title: "Cộng", width: 130, align: "right", render: (r) => <b>{moneyZ(r.total)}</b>, sum: (r) => r.total },
  ];
  const ccols: Col<ChangeRow>[] = [
    { key: "c", title: "Mã", width: 90, render: (r) => r.code },
    { key: "n", title: "Họ và tên", render: (r) => <>{r.name}{r.warnings.length > 0 && <div className="small bad">{r.warnings.join("; ")}</div>}</> },
    { key: "k", title: "Loại", width: 150, render: (r) => CHANGE_KIND[r.kind] ?? r.kind },
    { key: "r", title: "Lý do", render: (r) => r.reason },
    { key: "f", title: "Mức cũ", width: 120, align: "right", render: (r) => money(r.from_salary) },
    { key: "t", title: "Mức mới", width: 120, align: "right", render: (r) => money(r.to_salary) },
  ];
  return (
    <div className="listpage">
      <div className="toolbar">
        <label className="tlabel">Tháng</label><MonthInput aria-label="Tháng bảo hiểm" value={month} onChange={(e) => e.target.value && setMonth(e.target.value)} />
        <button aria-pressed={view === "report"} className={`btn ${view === "report" ? "primary" : ""}`} onClick={() => setView("report")}>Bảng tính bảo hiểm</button>
        <button aria-pressed={view === "changes"} className={`btn ${view === "changes" ? "primary" : ""}`} onClick={() => setView("changes")}>Tăng, giảm lao động</button>
        <div className="spacer" />
        {view === "changes" && <button className="btn" onClick={() => api.download("/payroll/insurance-changes/export", `tang-giam-bhxh-${month}.xlsx`, { month }).catch((e) => setErr(errText(e)))}><Icon name="report" size={15} /> Xuất Excel</button>}
      </div>
      {err && <div className="alert err" role="alert">{err}</div>}
      {person && <PersonYearDialog code={person.code} name={person.name} year={Number(month.slice(0, 4))} month={month} check={{ name: `Người lao động đóng tháng ${month}`, value: emp(person), of: (m) => m.insurance }} onClose={() => setPerson(null)} />}
      {view === "report" && <>
        {rep.data && (!rep.data.run_status || rep.data.run_status === "draft") && <div className="alert warn">Bảng lương tháng {month} {rep.data.run_status ? "chưa ghi sổ; số liệu chỉ để xem trước" : "chưa lập"}.</div>}
        <DataTable cols={rcols} rows={rep.data?.rows ?? []} rowKey={(r) => r.code} loading={rep.loading} error={rep.error} onOpen={setPerson} openCol="c" openTitle="Xem lương từng tháng trong năm" empty="Không có người đóng bảo hiểm tháng này" sumLabel="Cộng" />
      </>}
      {view === "changes" && <>
        {chg.data && <div className="balstrip"><span>So với tháng {chg.data.previous_month}</span><span>Tăng <b>{chg.data.summary.increase}</b></span><span>Giảm <b>{chg.data.summary.decrease}</b></span><span>Điều chỉnh <b>{chg.data.summary.adjust}</b></span><span>Số người đóng {chg.data.summary.insured_before} → <b>{chg.data.summary.insured_after}</b></span><span>Quỹ lương đóng {moneyZ(chg.data.summary.fund_before)} → <b>{moneyZ(chg.data.summary.fund_after)}</b></span></div>}
        {chg.data && chg.data.warnings.length > 0 && <div className="alert warn">{chg.data.warnings.join("; ")}</div>}
        <ReportExcel.Provider value><DataTable cols={ccols} rows={chg.data?.rows ?? []} rowKey={(r) => `${r.employee_id}-${r.kind}`} loading={chg.loading} error={chg.error} empty="Không có tăng, giảm lao động tháng này" /></ReportExcel.Provider>
      </>}
    </div>
  );
}

interface PitYearRow { code: string; name: string; tax_code: string; months: number; gross: number; taxable: number; deduction: number; pit_income: number; pit: number }
interface Settlement { year: number; params_changed: boolean; rows: { code: string; name: string; income: number; insurance: number; deduction: number; taxable: number; tax_due: number; withheld: number; balance: number; own_months?: number; confirmed?: boolean }[]; totals: { people: number; tax_due: number; withheld: number; payable: number; overpaid: number } }
interface FormRow { stt: string; label: string; kind: string; cell?: { code: string; amount: number; unit: string } | null }
interface TaxForm { form: string; form_name: string; deadline: string; rows: FormRow[]; warnings: string[]; period_label?: string; responsibility?: string }
export interface PitMonths { employee_id: number; code: string; name: string; authorized: boolean; paid_months: number; deducted_months: number; months_elsewhere: number; income_elsewhere: number; tax_elsewhere: number; confirmed_months: number | null; confirmed_by: string | null; confirmed_at: string | null; warnings: string[] }
export interface PitMonthsForm { here: string; elsewhere: string; income: number; tax: number }

export function buildPitMonths(year: number, employee_id: number, f: PitMonthsForm) {
  const month = (s: string) => (/^\d{1,2}$/.test(s.trim()) && Number(s) <= 12 ? Number(s) : null);
  const here = f.here.trim() === "" ? null : month(f.here);
  if (f.here.trim() !== "" && here === null) return "Số tháng giảm trừ tại đơn vị phải từ 0 đến 12.";
  const elsewhere = f.elsewhere.trim() === "" ? 0 : month(f.elsewhere);
  if (elsewhere === null) return "Số tháng giảm trừ ở nơi khác phải từ 0 đến 12.";
  return { year, employee_id, confirmed_months: here, months_elsewhere: elsewhere, income_elsewhere: f.income || 0, tax_elsewhere: f.tax || 0 };
}

function PitMonthsDialog({ year, row, onClose, onSaved }: { year: number; row: PitMonths; onClose: () => void; onSaved: () => void }) {
  const [f, setF] = useState<PitMonthsForm>({ here: row.confirmed_months === null ? "" : String(row.confirmed_months), elsewhere: row.months_elsewhere ? String(row.months_elsewhere) : "", income: row.income_elsewhere, tax: row.tax_elsewhere });
  const [err, setErr] = useState("");
  const [busy, setBusy] = useState(false);
  const save = async () => {
    const b = buildPitMonths(year, row.employee_id, f);
    if (typeof b === "string") { setErr(b); return; }
    setBusy(true); setErr("");
    try { await api.put("/payroll/pit-months", b); onSaved(); onClose(); } catch (e) { setErr(errText(e)); } finally { setBusy(false); }
  };
  const total = Number(f.here || row.deducted_months) + Number(f.elsewhere || 0);
  return (
    <Modal title={`Số tháng giảm trừ bản thân năm ${year}: ${row.code} ${row.name}`} onClose={onClose}
      footer={<><button className="btn ghost" onClick={onClose}>Đóng</button><button className="btn primary" disabled={busy} onClick={save}>Cất</button></>}>
      {err && <div className="alert err" role="alert">{err}</div>}
      <p>Có lương {row.paid_months} tháng, bảng lương đã giảm trừ bản thân {row.deducted_months} tháng.</p>
      <div className="form2">
        <label>Số tháng giảm trừ tại đơn vị</label><div><input className="num u-w-60" aria-label="Số tháng giảm trừ tại đơn vị" value={f.here} onChange={(e) => setF({ ...f, here: e.target.value })} /> <button type="button" className="btn small" onClick={() => setF({ ...f, here: String(row.deducted_months) })}>Theo bảng lương</button></div>
        <label>Số tháng đã giảm trừ ở nơi khác</label><input className="num u-w-60" aria-label="Số tháng đã giảm trừ ở nơi khác" value={f.elsewhere} onChange={(e) => setF({ ...f, elsewhere: e.target.value })} />
        <label>Thu nhập ở nơi khác</label><MoneyInput className="num" aria-label="Thu nhập ở nơi khác" value={f.income} onValue={(n) => setF({ ...f, income: n })} />
        <label>Thuế đã khấu trừ ở nơi khác</label><MoneyInput className="num" aria-label="Thuế đã khấu trừ ở nơi khác" value={f.tax} onValue={(n) => setF({ ...f, tax: n })} />
      </div>
      {total > 12 && <div className="alert warn" role="status">Tổng {total} tháng, vượt 12: có thể trừ trùng với nơi khác.</div>}
      <p className="muted small">Bỏ trống số tháng tại đơn vị thì tạm tính theo bảng lương, có nhãn chưa xác nhận. Thu nhập và thuế ở nơi khác chỉ để đối chiếu, VAB không cộng vào tờ khai.</p>
    </Modal>
  );
}

function FormView({ f, onEdit }: { f: TaxForm; onEdit?: ReactNode }) {
  return (
    <div>
      <p><b>{f.form_name}</b> ({f.form}){f.period_label ? ` · ${f.period_label}` : ""} · hạn nộp {dmy(f.deadline)}</p>
      {f.warnings.length > 0 && <div className="alert warn">{f.warnings.join("; ")}</div>}
      {onEdit && <div className="toolbar noprint">{onEdit}</div>}
      <table className="grid compact">
        <thead><tr><th className="u-w-50">STT</th><th>Chỉ tiêu</th><th className="u-w-70">Mã</th><th className="num u-w-150">Số liệu</th></tr></thead>
        <tbody>{f.rows.map((r, i) => <tr key={i}><td>{r.stt}</td><td>{r.label}</td><td>{r.cell?.code ?? ""}</td><td className="num">{r.cell ? (r.cell.unit === "person" ? r.cell.amount : moneyZ(r.cell.amount)) : ""}</td></tr>)}</tbody>
      </table>
      <p className="muted small">{f.responsibility || RESPONSIBILITY} {COMPANY_WIDE} Tờ khai lập từ bảng lương đã ghi sổ. Kiểm tra rồi kê khai, ký và nộp trên hệ thống của cơ quan thuế là việc của doanh nghiệp.</p>
    </div>
  );
}

export function PitScreen() {
  const { me } = useApp();
  const drill = useDrillTo("Thuế TNCN")("tax", "edit");
  const editAt = (params: Record<string, string>) => drill && <button className="btn" onClick={() => drill(params)}>Sửa số liệu</button>;
  const y0 = Number(isoToday().slice(0, 4));
  const [year, setYear] = useState(y0);
  const [view, setView] = useState<"year" | "kk" | "qtt" | "settle">("year");
  const [q, setQ] = useState(() => { const m = Number(isoToday().slice(5, 7)); const qs = Math.floor((m - 1) / 3) * 3 + 1; return { from: `${y0}-${String(qs).padStart(2, "0")}-01` }; });
  const kkTo = useMemo(() => { const d = new Date(q.from + "T00:00:00Z"); d.setUTCMonth(d.getUTCMonth() + 3, 0); return d.toISOString().slice(0, 10); }, [q.from]);
  const yr = useLoad(() => (view === "year" ? api.get<PitYearRow[]>(`/payroll/pit-year?year=${year}`) : Promise.resolve(null)), [year, view]);
  const st = useLoad(() => (view === "settle" ? api.get<Settlement>(`/payroll/pit-settlement?year=${year}`) : Promise.resolve(null)), [year, view]);
  const kk = useLoad(() => (view === "kk" ? api.get<TaxForm>(`/payroll/pit-return?from=${q.from}&to=${kkTo}`) : Promise.resolve(null)), [q.from, kkTo, view]);
  const qtt = useLoad(() => (view === "qtt" ? api.get<TaxForm>(`/payroll/pit-qtt?year=${year}`) : Promise.resolve(null)), [year, view]);
  const auth = useLoad(() => (view === "settle" ? api.get<{ year: number; employee_ids: number[] }>(`/payroll/pit-authorizations?year=${year}`) : Promise.resolve(null)), [year, view]);
  const months = useLoad(() => (view === "settle" ? api.get<{ rows: PitMonths[] }>(`/payroll/pit-months?year=${year}`) : Promise.resolve(null)), [year, view]);
  const canEdit = may(me, "pit_reports", ACT.edit);
  const [confirming, setConfirming] = useState<PitMonths | null>(null);
  const [err, setErr] = useState("");
  const [person, setPerson] = useState<{ code: string; name: string; pit: number } | null>(null);
  const toggleAuth = async (id: number, on: boolean) => {
    setErr("");
    try { await api.put("/payroll/pit-authorizations", { year, authorized: on, employee_ids: [id] }); auth.reload(); st.reload(); months.reload(); } catch (e) { setErr(errText(e)); }
  };
  const ycols: Col<PitYearRow>[] = [
    { key: "c", title: "Mã", width: 90, render: (r) => r.code },
    { key: "n", title: "Họ và tên", render: (r) => r.name },
    { key: "t", title: "MST", width: 120, render: (r) => r.tax_code },
    { key: "m", title: "Số tháng", width: 80, align: "right", render: (r) => r.months },
    { key: "g", title: "Tổng thu nhập", width: 140, align: "right", render: (r) => moneyZ(r.gross), sum: (r) => r.gross },
    { key: "d", title: "Giảm trừ", width: 130, align: "right", render: (r) => moneyZ(r.deduction), sum: (r) => r.deduction },
    { key: "i", title: "Thu nhập tính thuế", width: 140, align: "right", render: (r) => moneyZ(r.pit_income), sum: (r) => r.pit_income },
    { key: "p", title: "Thuế đã khấu trừ", width: 130, align: "right", render: (r) => <b>{moneyZ(r.pit)}</b>, sum: (r) => r.pit },
  ];
  const authed = new Set(auth.data?.employee_ids ?? []);
  const monthsOf = new Map((months.data?.rows ?? []).map((m) => [m.code, m]));
  const waiting = (months.data?.rows ?? []).filter((m) => m.warnings.includes("unconfirmed"));
  type SRow = Settlement["rows"][number];
  const scols: Col<SRow>[] = [
    { key: "a", title: "Ủy quyền", width: 80, align: "center", render: (r) => { const id = monthsOf.get(r.code)?.employee_id; return id ? <input type="checkbox" disabled={!canEdit} aria-label={`Ủy quyền quyết toán ${r.code}`} checked={authed.has(id)} onChange={(e) => toggleAuth(id, e.target.checked)} /> : null; } },
    { key: "c", title: "Mã", width: 90, render: (r) => r.code },
    { key: "n", title: "Họ và tên", render: (r) => r.name },
    { key: "i", title: "Tổng thu nhập", width: 130, align: "right", render: (r) => moneyZ(r.income), sum: (r) => r.income },
    { key: "m", title: "Tháng giảm trừ bản thân", width: 170, render: (r) => {
      const m = monthsOf.get(r.code), mine = m?.authorized && canEdit;
      return <>{r.own_months ?? ""} tháng{r.confirmed ? ", đã xác nhận" : m?.authorized ? <span className="bad">, chưa xác nhận</span> : ""}
        {m?.warnings.includes("over_12") && <div className="small bad">Cộng {m.months_elsewhere} tháng ở nơi khác vượt 12, có thể trừ trùng</div>}
        {r.confirmed && m?.confirmed_by && <div className="small muted">{m.confirmed_by}{m.confirmed_at ? `, ${dmy(m.confirmed_at.slice(0, 10))}` : ""}</div>}
        {mine && <div><button className="btn small" aria-label={`Xác nhận số tháng ${r.code}`} onClick={(e) => { e.stopPropagation(); setConfirming(m); }}>{r.confirmed ? "Sửa" : "Xác nhận"}</button></div>}</>;
    } },
    { key: "t", title: "Thu nhập tính thuế", width: 130, align: "right", render: (r) => moneyZ(r.taxable), sum: (r) => r.taxable },
    { key: "d", title: "Thuế phải nộp cả năm", width: 140, align: "right", render: (r) => moneyZ(r.tax_due), sum: (r) => r.tax_due },
    { key: "w", title: "Đã khấu trừ", width: 120, align: "right", render: (r) => moneyZ(r.withheld), sum: (r) => r.withheld },
    { key: "b", title: "Nộp thêm (+) / thừa (−)", width: 150, align: "right", render: (r) => <span className={r.balance < 0 ? "bad" : ""}>{moneyZ(r.balance)}</span>, sum: (r) => r.balance },
  ];
  return (
    <div className="listpage">
      <div className="toolbar">
        {view === "kk"
          ? <><label className="tlabel">Quý bắt đầu</label><select aria-label="Quý" value={q.from} onChange={(e) => setQ({ from: e.target.value })}>{[1, 4, 7, 10].map((m, i) => <option key={m} value={`${year}-${String(m).padStart(2, "0")}-01`}>Quý {i + 1}/{year}</option>)}{Array.from({ length: 12 }, (_, i) => <option key={"m" + i} value={`${year}-${String(i + 1).padStart(2, "0")}-01`}>Tháng {i + 1}/{year} (kê khai tháng)</option>)}</select></>
          : <><label className="tlabel">Năm</label><input className="num u-w-70" aria-label="Năm" value={year} onChange={(e) => Number(e.target.value) > 2000 && setYear(Number(e.target.value))} /></>}
        <button aria-pressed={view === "year"} className={`btn ${view === "year" ? "primary" : ""}`} onClick={() => setView("year")}>Thu nhập, thuế theo người</button>
        <button aria-pressed={view === "kk"} className={`btn ${view === "kk" ? "primary" : ""}`} onClick={() => setView("kk")}>Tờ khai 05/KK</button>
        <button aria-pressed={view === "settle"} className={`btn ${view === "settle" ? "primary" : ""}`} onClick={() => setView("settle")}>Quyết toán thay</button>
        <button aria-pressed={view === "qtt"} className={`btn ${view === "qtt" ? "primary" : ""}`} onClick={() => setView("qtt")}>Tờ khai 05/QTT</button>
      </div>
      {err && <div className="alert err" role="alert">{err}</div>}
      {view === "year" && <DataTable cols={ycols} rows={yr.data ?? []} rowKey={(r) => r.code} loading={yr.loading} error={yr.error} onOpen={canScreen(me, "payroll", "runs") ? (r) => setPerson({ code: r.code, name: r.name, pit: r.pit }) : undefined} openCol="c" openTitle="Xem lương từng tháng trong năm" empty="Chưa có bảng lương ghi sổ trong năm" sumLabel="Cộng" />}
      {view === "kk" && (kk.error ? <div className="alert err">{kk.error}</div> : kk.data ? <FormView f={{ ...kk.data, period_label: kk.data.period_label || `${dmy(q.from)} – ${dmy(kkTo)}` }} onEdit={editAt({ what: "kk", from: q.from, to: kkTo, rk: "custom" })} /> : <p className="muted">Đang lập…</p>)}
      {view === "qtt" && (qtt.error ? <div className="alert err">{qtt.error}</div> : qtt.data ? <FormView f={qtt.data} onEdit={editAt({ what: "qtt", year: String(year) })} /> : <p className="muted">Đang lập…</p>)}
      {view === "settle" && <>
        {st.data && <div className="balstrip"><span>{st.data.totals.people} người</span><span>Thuế cả năm <b>{moneyZ(st.data.totals.tax_due)}</b></span><span>Đã khấu trừ <b>{moneyZ(st.data.totals.withheld)}</b></span><span>Phải nộp thêm <b>{moneyZ(st.data.totals.payable)}</b></span><span>Nộp thừa <b>{moneyZ(st.data.totals.overpaid)}</b></span></div>}
        {st.data?.params_changed && <div className="alert warn">Tham số giảm trừ thay đổi trong năm; kiểm tra lại số quyết toán trước khi kê khai.</div>}
        <DataTable cols={scols} rows={st.data?.rows ?? []} rowKey={(r) => r.code} loading={st.loading} error={st.error} onOpen={canScreen(me, "payroll", "runs") ? (r) => setPerson({ code: r.code, name: r.name, pit: r.withheld }) : undefined} openCol="c" openTitle="Xem lương từng tháng trong năm" empty="Chưa có dữ liệu quyết toán" sumLabel="Cộng" />
        {waiting.length > 0 && <div className="alert warn">{waiting.length} người ủy quyền chưa xác nhận số tháng giảm trừ bản thân: đang tạm tính theo bảng lương.</div>}
        <p className="muted small">Đánh dấu những người đã ủy quyền cho doanh nghiệp quyết toán thay, rồi xác nhận số tháng giảm trừ bản thân của từng người; tờ khai 05/QTT dùng danh sách và số tháng này.</p>
        {confirming && <PitMonthsDialog year={year} row={confirming} onClose={() => setConfirming(null)} onSaved={() => { months.reload(); st.reload(); }} />}
      </>}
      {person && <PersonYearDialog code={person.code} name={person.name} year={year} check={{ name: "Thuế đã khấu trừ", value: person.pit, of: (m) => m.pit }} onClose={() => setPerson(null)} />}
    </div>
  );
}

interface Dependent { id: number; name: string; relation: string; birth_date: string; tax_code: string; id_type: string; id_number: string; from_month: string; to_month: string | null }
export const RELATIONS = ["Con", "Vợ", "Chồng", "Cha", "Mẹ", "Khác"];

export function buildDependent(f: { name: string; relation: string; birth: string; tax: string; idNo: string; idType?: string; from: string; to: string }) {
  if (!f.name.trim()) return "Nhập họ tên người phụ thuộc.";
  if (!/^\d{4}-\d{2}$/.test(f.from)) return "Chọn tháng bắt đầu giảm trừ.";
  if (f.to && f.to < f.from) return "Tháng kết thúc phải sau tháng bắt đầu.";
  const te = taxCodeError(f.tax, { personal: true });
  if (te) return te;
  return { name: f.name.trim(), relation: f.relation, birth_date: f.birth, tax_code: normalizeTaxCode(f.tax), id_type: f.idNo.trim() ? f.idType || "cccd" : "", id_number: f.idNo.trim(), from_month: f.from, to_month: f.to || null };
}

export function DependentsPanel({ empId, onChange }: { empId: number; onChange?: () => void }) {
  const d = useLoad(() => api.get<{ dependents: Dependent[] }>(`/payroll/employees/${empId}`), [empId]);
  const { me } = useApp();
  const canEdit = may(me, "employees", ACT.edit);
  const blank = { name: "", relation: "Con", birth: "", tax: "", idNo: "", idType: "", from: thisMonth(), to: "" };
  const [f, setF] = useState(blank);
  const [open, setOpen] = useState<"new" | Dependent | null>(null);
  const [err, setErr] = useState("");
  const [busy, setBusy] = useState(false);
  const start = (x: Dependent) => { setErr(""); setOpen(x); setF({ name: x.name, relation: x.relation, birth: x.birth_date, tax: x.tax_code, idNo: x.id_number, idType: x.id_type, from: x.from_month, to: x.to_month ?? "" }); };
  const save = async () => {
    const b = buildDependent(f);
    if (typeof b === "string") { setErr(b); return; }
    setErr(""); setBusy(true);
    try {
      if (open === "new") await api.post(`/payroll/employees/${empId}/dependents`, b); else if (open) await api.put(`/payroll/dependents/${open.id}`, b);
      setOpen(null); d.reload(); onChange?.();
    } catch (e) { setErr(errText(e)); } finally { setBusy(false); }
  };
  const del = async (x: Dependent) => {
    if (!(await askConfirm("Xóa người phụ thuộc", `Xóa ${x.name} khỏi danh sách giảm trừ gia cảnh.`, { ok: "Xóa", danger: true }))) return;
    try { await api.del(`/payroll/dependents/${x.id}`); d.reload(); onChange?.(); } catch (e) { setErr(errText(e)); }
  };
  return (
    <div className="setsec">
      <h3>Người phụ thuộc</h3>
      {err && <div className="alert err" role="alert">{err}</div>}
      {(d.data?.dependents ?? []).length === 0 ? <p className="muted small">Chưa đăng ký người phụ thuộc.</p> : (
        <table className="grid compact">
          <thead><tr><th>Họ tên</th><th>Quan hệ</th><th>Ngày sinh</th><th>MST</th><th>Giảm trừ từ</th><th>Đến</th><th /></tr></thead>
          <tbody>{d.data!.dependents.map((x) => <tr key={x.id}><td>{x.name}</td><td>{x.relation}</td><td>{x.birth_date ? dmy(x.birth_date) : ""}</td><td>{x.tax_code}</td><td>{x.from_month}</td><td>{x.to_month ?? ""}</td><td>{canEdit && <><button className="btn small" aria-label={`Sửa ${x.name}`} onClick={() => start(x)}>Sửa</button> <button className="iconbtn small" aria-label={`Xóa ${x.name}`} onClick={() => del(x)}><Icon name="trash" size={14} /></button></>}</td></tr>)}</tbody>
        </table>
      )}
      {open ? (
        <div className="form2">
          <label>Họ tên</label><input aria-label="Họ tên người phụ thuộc" value={f.name} onChange={(e) => setF({ ...f, name: e.target.value })} />
          <label>Quan hệ</label><select aria-label="Quan hệ" value={f.relation} onChange={(e) => setF({ ...f, relation: e.target.value })}>{(RELATIONS.includes(f.relation) ? RELATIONS : [f.relation, ...RELATIONS]).map((r) => <option key={r}>{r}</option>)}</select>
          <label>Ngày sinh</label><DateInput aria-label="Ngày sinh" value={f.birth} onChange={(e) => setF({ ...f, birth: e.target.value })} />
          <label>Mã số thuế</label><input aria-label="MST người phụ thuộc" value={f.tax} onChange={(e) => setF({ ...f, tax: e.target.value })} />
          <label>Số CCCD</label><input aria-label="Số CCCD người phụ thuộc" value={f.idNo} onChange={(e) => setF({ ...f, idNo: e.target.value })} />
          <label>Giảm trừ từ tháng</label><MonthInput aria-label="Giảm trừ từ tháng" value={f.from} onChange={(e) => setF({ ...f, from: e.target.value })} />
          <label>Đến tháng</label><div><MonthInput aria-label="Đến tháng" value={f.to} onChange={(e) => setF({ ...f, to: e.target.value })} /><div className="muted small">Thôi giảm trừ người này: nhập tháng cuối cùng được giảm trừ. Bỏ trống là còn giảm trừ.</div></div>
          <span /><div><button className="btn ghost small" onClick={() => setOpen(null)}>Thôi</button> <button className="btn primary small" disabled={busy} onClick={save}>{open === "new" ? "Thêm" : "Cất người phụ thuộc"}</button></div>
        </div>
      ) : canEdit && <button className="btn small" onClick={() => { setErr(""); setF(blank); setOpen("new"); }}><Icon name="plus" size={14} /> Thêm người phụ thuộc</button>}
    </div>
  );
}

interface Params { base_salary: number; personal_deduction: number; dependent_deduction: number; min_wage: number[]; cap_multiple: number; source: string; employee: { bhxh_bp: number; bhyt_bp: number; bhtn_bp: number }; employer: { bhxh_bp: number; bhyt_bp: number; bhtn_bp: number; tnld_bp: number; kpcd_bp: number }; brackets: { up_to?: number | null; rate_bp: number }[]; [k: string]: unknown }
interface ParamSet { effective_from: string; origin: string; params: Params }
const pct = (bp: number) => `${(bp / 100).toLocaleString("vi-VN")} %`;

export function buildParamSet(base: Params, f: { from: string; base_salary: number; personal: number; dependent: number; min_wage: number[]; source: string }) {
  if (!/^\d{4}-\d{2}(-\d{2})?$/.test(f.from)) return "Chọn ngày áp dụng.";
  if (!(f.base_salary > 0) || !(f.personal > 0) || !(f.dependent > 0)) return "Nhập lương cơ sở và các mức giảm trừ.";
  if (f.min_wage.length !== 4 || f.min_wage.some((w) => !(w > 0))) return "Nhập lương tối thiểu đủ bốn vùng.";
  if (!f.source.trim()) return "Ghi căn cứ (số văn bản) của tham số mới.";
  return { effective_from: f.from, params: { ...base, base_salary: f.base_salary, personal_deduction: f.personal, dependent_deduction: f.dependent, min_wage: f.min_wage, source: f.source.trim() } };
}

export function ParamsScreen() {
  const { me } = useApp();
  const l = useLoad(() => api.get<ParamSet[]>("/payroll/params"), []);
  const sets = l.data ?? [];
  const cur = sets[sets.length - 1];
  const [f, setF] = useState<{ from: string; base_salary: number; personal: number; dependent: number; min_wage: number[]; source: string } | null>(null);
  const [err, setErr] = useState("");
  const start = () => cur && setF({ from: isoToday().slice(0, 7) + "-01", base_salary: cur.params.base_salary, personal: cur.params.personal_deduction, dependent: cur.params.dependent_deduction, min_wage: [...cur.params.min_wage], source: "" });
  const save = async () => {
    if (!f || !cur) return;
    const b = buildParamSet(cur.params, f);
    if (typeof b === "string") { setErr(b); return; }
    if (!(await askConfirm("Thêm bộ tham số lương", `Áp dụng từ ${dmy(b.effective_from.length === 7 ? b.effective_from + "-01" : b.effective_from)}. Bảng lương từ kỳ này trở đi tính theo tham số mới.`, { ok: "Thêm" }))) return;
    try { await api.post("/payroll/params", b); setF(null); setErr(""); l.reload(); } catch (e) { setErr(errText(e)); }
  };
  return (
    <div className="listpage" style={{ maxWidth: 900 }}>
      {l.error && <div className="alert err">{l.error}</div>}
      <table className="grid compact">
        <thead><tr><th>Áp dụng từ</th><th>Lương cơ sở</th><th>Giảm trừ bản thân</th><th>Giảm trừ người phụ thuộc</th><th>Lương tối thiểu vùng I–IV</th><th>NLĐ đóng</th><th>DN đóng</th><th>Căn cứ</th></tr></thead>
        <tbody>{sets.map((s) => <tr key={s.effective_from}>
          <td>{dmy(s.effective_from.length === 7 ? s.effective_from + "-01" : s.effective_from)}</td><td className="num">{moneyZ(s.params.base_salary)}</td><td className="num">{moneyZ(s.params.personal_deduction)}</td><td className="num">{moneyZ(s.params.dependent_deduction)}</td>
          <td>{s.params.min_wage.map(moneyZ).join(" · ")}</td>
          <td>{pct(s.params.employee.bhxh_bp + s.params.employee.bhyt_bp + s.params.employee.bhtn_bp)}</td>
          <td>{pct(s.params.employer.bhxh_bp + s.params.employer.bhyt_bp + s.params.employer.bhtn_bp + s.params.employer.tnld_bp)} + KPCĐ {pct(s.params.employer.kpcd_bp)}</td>
          <td className="small">{s.params.source}{s.origin === "builtin" ? " (sẵn có)" : ""}</td>
        </tr>)}</tbody>
      </table>
      {cur && cur.params.brackets.length > 0 && <p className="small">Biểu thuế lũy tiến: {cur.params.brackets.map((b) => `${b.up_to ? "đến " + moneyZ(b.up_to) : "trên đó"}: ${pct(b.rate_bp)}`).join("; ")}.</p>}
      {err && <div className="alert err" role="alert">{err}</div>}
      {me?.is_admin && !f && <button className="btn" onClick={start}><Icon name="plus" size={15} /> Thêm bộ tham số mới</button>}
      {f && (
        <div className="setsec">
          <h3>Bộ tham số mới (sao từ bộ đang dùng)</h3>
          <div className="form2">
            <label>Áp dụng từ ngày</label><DateInput aria-label="Áp dụng từ ngày" value={f.from} onChange={(e) => setF({ ...f, from: e.target.value })} />
            <label>Lương cơ sở</label><MoneyInput className="num" aria-label="Lương cơ sở" zero value={f.base_salary} onValue={(n) => setF({ ...f, base_salary: n })} />
            <label>Giảm trừ bản thân</label><MoneyInput className="num" aria-label="Giảm trừ bản thân" zero value={f.personal} onValue={(n) => setF({ ...f, personal: n })} />
            <label>Giảm trừ người phụ thuộc</label><MoneyInput className="num" aria-label="Giảm trừ người phụ thuộc" zero value={f.dependent} onValue={(n) => setF({ ...f, dependent: n })} />
            {f.min_wage.map((w, i) => <Fragment key={i}><label>Lương tối thiểu vùng {["I", "II", "III", "IV"][i]}</label><input className="num" aria-label={`Lương tối thiểu vùng ${i + 1}`} value={moneyZ(w)} onChange={(e) => { const mw = [...f.min_wage]; mw[i] = parseMoney(e.target.value); setF({ ...f, min_wage: mw }); }} /></Fragment>)}
            <label>Căn cứ</label><input aria-label="Căn cứ" placeholder="Số nghị định, nghị quyết" value={f.source} onChange={(e) => setF({ ...f, source: e.target.value })} />
          </div>
          <div className="gridbtns"><button className="btn ghost" onClick={() => setF(null)}>Thôi</button><button className="btn primary" onClick={save}>Thêm</button></div>
        </div>
      )}
    </div>
  );
}
