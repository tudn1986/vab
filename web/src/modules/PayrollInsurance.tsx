import { useState } from "react";
import { api, errText } from "../api";
import { Modal } from "../components/Modal";
import { MoneyInput } from "../components/MoneyInput";
import { moneyZ, parseMoney } from "../format";
import type { Line, RunView } from "./Payroll";

const EMP = [["emp_bhxh", "BHXH người lao động"], ["emp_bhyt", "BHYT người lao động"], ["emp_bhtn", "BHTN người lao động"], ["union_due", "Đoàn phí công đoàn"]] as const;
const ER = [["er_bhxh", "BHXH đơn vị"], ["er_tnld", "TNLĐ, BNN đơn vị"], ["er_bhyt", "BHYT đơn vị"], ["er_bhtn", "BHTN đơn vị"], ["er_kpcd", "Kinh phí công đoàn"]] as const;
const ALL = [...EMP, ...ER];
type Mode = "auto" | "off" | "manual";

export function InsuranceDialog({ run, line, onClose, onDone }: { run: RunView; line: Line; onClose: () => void; onDone: (r: RunView) => void }) {
  const byHand = line.warnings.includes("insurance_manual");
  const [mode, setMode] = useState<Mode>(!byHand ? "auto" : line.insured ? "manual" : "off");
  const [salary, setSalary] = useState(line.insurance_salary ?? 0);
  const [bhtn, setBhtn] = useState(!!line.unemployment);
  const [amounts, setAmounts] = useState<Record<string, string>>(() => (line.insured ? Object.fromEntries(ALL.map(([k]) => [k, moneyZ(line[k])])) : {}));
  const [err, setErr] = useState("");
  const [busy, setBusy] = useState(false);
  const save = async () => {
    const typed = Object.fromEntries(ALL.map(([k]) => [k, amounts[k]?.trim() ? parseMoney(amounts[k]) : null]));
    const manual = mode === "auto" ? null : mode === "off" ? { insured: false } : { insured: true, unemployment: bhtn, insurance_salary: salary, ...typed };
    setBusy(true); setErr("");
    try { onDone(await api.put<RunView>(`/payroll/runs/${run.id}/lines/${line.employee_id}/insurance`, { manual, expected_version: line.version ?? null })); onClose(); } catch (e) { setErr(errText(e)); } finally { setBusy(false); }
  };
  const pick = (m: Mode, label: string) => <div><label className="chk"><input type="radio" name="bao-hiem-thang" checked={mode === m} onChange={() => setMode(m)} /> {label}</label></div>;
  const box = ([k, label]: readonly [string, string]) => [<label key={k}>{label}</label>,
    <input key={k + "-o"} className="num" inputMode="numeric" aria-label={label} placeholder="VAB tính" value={amounts[k] ?? ""}
      onChange={(e) => setAmounts({ ...amounts, [k]: e.target.value.trim() ? moneyZ(parseMoney(e.target.value)) : "" })} />];
  return (
    <Modal wide title={`Bảo hiểm tháng ${run.month}: ${line.code} ${line.name}`} onClose={onClose}
      footer={<><button className="btn ghost" onClick={onClose}>Đóng</button><button className="btn primary" disabled={busy} onClick={save}>Cất bảo hiểm</button></>}>
      {err && <div className="alert err" role="alert">{err}</div>}
      <p className="muted small">Căn cứ hồ sơ đã khai với cơ quan BHXH. Số nhập ở đây chỉ dùng cho tháng này và được giữ nguyên khi VAB tính lại bảng lương.</p>
      {pick("auto", "Theo hồ sơ, VAB tính")}{pick("off", "Không tính bảo hiểm tháng này")}{pick("manual", "Kế toán nhập")}
      {mode === "manual" && <div className="form2 u-mt-8">
        <label>Lương đóng bảo hiểm</label><MoneyInput className="num" aria-label="Lương đóng bảo hiểm tháng này" value={salary} onValue={(n) => { setSalary(n); setAmounts({}); }} />
        <label>BHTN</label><label className="chk"><input type="checkbox" checked={bhtn} onChange={(e) => { setBhtn(e.target.checked); setAmounts({}); }} /> Có đóng bảo hiểm thất nghiệp</label>
        {EMP.map(box)}{ER.map(box)}
      </div>}
      {mode === "manual" && <p className="muted small">Ô để trống thì VAB tính theo mức lương đóng. Đổi mức lương đóng thì các ô tiền trở về để VAB tính.</p>}
    </Modal>
  );
}
