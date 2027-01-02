import { api } from "../api";
import { DataTable, type Col } from "../components/DataTable";
import { DrillCheck } from "../components/Drill";
import { Modal } from "../components/Modal";
import { moneyZ } from "../format";
import { useLoad } from "../store";
import { useOpenRow, vnoCell } from "./Books";

interface RunRow { id: number; month: string; status: string; voucher_no?: string | null; voucher_id?: string | null }
interface RunLine { code: string; name: string; gross: number; emp_bhxh: number; emp_bhyt: number; emp_bhtn: number; pit: number; advance: number; union_due: number; other_deduction: number; net: number; paid: number }
export interface PersonMonth extends RunLine { month: string; insurance: number; other: number; voucher_no: string | null; voucher_id: string | null }

export function personMonths(runs: { run: RunRow; lines: RunLine[] }[], code: string, year: number): PersonMonth[] {
  return runs.filter((r) => r.run.status === "posted" && r.run.month.startsWith(`${year}-`))
    .flatMap(({ run, lines }) => lines.filter((l) => l.code === code).map((l) => ({
      ...l, month: run.month, insurance: l.emp_bhxh + l.emp_bhyt + l.emp_bhtn, other: l.union_due + l.advance + l.other_deduction, voucher_no: run.voucher_no ?? null, voucher_id: run.voucher_id ?? null,
    })))
    .sort((a, b) => a.month.localeCompare(b.month));
}

export function PersonYearDialog({ code, name, year, month, check, onClose }: { code: string; name: string; year: number; month?: string; check?: { name: string; value: number; of: (m: PersonMonth) => number }; onClose: () => void }) {
  const open = useOpenRow();
  const d = useLoad(async () => {
    const runs = (await api.get<RunRow[]>("/payroll/runs")).filter((r) => r.status === "posted" && r.month.startsWith(`${year}-`));
    return personMonths(await Promise.all(runs.map(async (run) => ({ run, lines: (await api.get<{ lines: RunLine[] }>(`/payroll/runs/${run.id}`)).lines }))), code, year);
  }, [code, year]);
  const rows = d.data ?? [];
  const num = (key: string, title: string, f: (m: PersonMonth) => number): Col<PersonMonth> => ({ key, title, width: 115, align: "right", render: (m) => moneyZ(f(m)), sum: f });
  const cols: Col<PersonMonth>[] = [
    { key: "m", title: "Tháng", width: 85, render: (m) => m.month },
    num("g", "Tổng thu nhập", (m) => m.gross), num("i", "BH người lao động", (m) => m.insurance), num("p", "Thuế TNCN", (m) => m.pit),
    num("o", "Khấu trừ khác", (m) => m.other), num("n", "Thực lĩnh", (m) => m.net), num("d", "Đã trả", (m) => m.paid),
    { key: "v", title: "Chứng từ", width: 120, render: (m) => vnoCell(m), text: (m) => m.voucher_no ?? "" },
  ];
  const sum = check && rows.filter((m) => !month || m.month === month).reduce((t, m) => t + check.of(m), 0);
  return (
    <Modal wide title={`Lương năm ${year}: ${code} ${name}`} onClose={onClose} footer={<button className="btn ghost" onClick={onClose}>Đóng</button>}>
      {d.data && !d.loading && check && <DrillCheck p={{ so: String(check.value), sl: check.name }} value={sum} />}
      <DataTable cols={cols} rows={rows} rowKey={(m) => m.month} loading={d.loading} error={d.error} rowClass={(m) => (m.month === month ? "lvl1" : "")} sortable={false} filterRow={false}
        onOpen={(m) => void open(m)} canOpen={(m) => !!m.voucher_no} exportTitle={`Lương ${year} ${code}`} sumLabel="Cộng" empty={`${name} chưa có bảng lương ghi sổ trong năm ${year}.`} />
    </Modal>
  );
}
