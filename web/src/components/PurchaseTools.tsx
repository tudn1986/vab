import { MoneyInput } from "./MoneyInput";
import { useState } from "react";
import { api } from "../api";
import { DataTable, type Col } from "./DataTable";
import { Modal } from "./Modal";
import { dmy, money, moneyZ } from "../format";
import { useLoad } from "../store";
import type { PartnerBalances, PayableInvoiceRow } from "../types";

export function allocateDiscount(lines: { amount: number; qty: number }[], total: number, basis: "value" | "qty"): number[] | string {
  if (!(total > 0)) return "Nhập tổng chiết khấu lớn hơn 0.";
  const w = lines.map((l) => (l.amount > 0 ? (basis === "qty" ? Math.max(0, l.qty || 0) : l.amount) : 0));
  const sum = w.reduce((s, x) => s + x, 0);
  if (!(sum > 0)) return basis === "qty" ? "Các dòng chưa có số lượng để chia theo số lượng." : "Các dòng chưa có thành tiền.";
  const out = w.map((x) => Math.floor((total * x) / sum));
  const rest = total - out.reduce((s, x) => s + x, 0);
  if (rest) {
    let big = -1;
    lines.forEach((l, i) => { if (w[i] > 0 && (big < 0 || l.amount > lines[big].amount)) big = i; });
    out[big] += rest;
  }
  return out;
}

export function SupplierDebtDialog({ partner, name, date, onClose }: { partner: string; name: string; date: string; onClose: () => void }) {
  const bal = useLoad(() => api.get<PartnerBalances>("/reports/partner-balances", { account: "331", from: `${date.slice(0, 4)}-01-01`, to: date }), [date]);
  const inv = useLoad(() => api.get<PayableInvoiceRow[]>("/reports/purchase/payable-invoices", { as_of: date, partner }), [partner, date]);
  const owed = (bal.data?.rows ?? []).filter((r) => r.object_code === partner).reduce((s, r) => s + r.closing_credit - r.closing_debit, 0);
  const open = (inv.data ?? []).filter((r) => r.open !== 0);
  const cols: Col<PayableInvoiceRow>[] = [
    { key: "d", title: "Ngày", width: 95, render: (r) => dmy(r.date) },
    { key: "no", title: "Số chứng từ", width: 120, render: (r) => r.voucher_no },
    { key: "inv", title: "Số hóa đơn", width: 110, render: (r) => r.invoice_no },
    { key: "due", title: "Hạn thanh toán", width: 110, render: (r) => dmy(r.due_date) },
    { key: "a", title: "Giá trị", width: 120, align: "right", render: (r) => money(r.amount), sum: (r) => r.amount },
    { key: "p", title: "Đã trả", width: 110, align: "right", render: (r) => money(r.paid), sum: (r) => r.paid },
    { key: "o", title: "Còn nợ", width: 120, align: "right", render: (r) => money(r.open), sum: (r) => r.open },
    { key: "od", title: "Quá hạn (ngày)", width: 100, align: "right", render: (r) => (r.overdue_days > 0 ? r.overdue_days : "") },
  ];
  return (
    <Modal wide title={`Công nợ nhà cung cấp ${partner}`} onClose={onClose} footer={<button className="btn primary" onClick={onClose}>Đóng</button>}>
      {bal.error && <div className="alert err">{bal.error}</div>}
      <div className="balstrip">
        <span>{name}</span>
        <span>Số dư TK 331 đến {dmy(date)}: <b>{bal.loading ? "…" : owed >= 0 ? `còn phải trả ${moneyZ(owed)}` : `trả trước ${moneyZ(-owed)}`}</b></span>
        <span>Chứng từ còn nợ: <b>{inv.loading ? "…" : open.length}</b></span>
      </div>
      <DataTable cols={cols} rows={open} rowKey={(r, i) => r.voucher_no + i} loading={inv.loading} error={inv.error} empty="Không còn chứng từ nợ." noExport />
    </Modal>
  );
}

interface OwedRow { voucher_no: string; date: string; invoice_no: string; due_date: string; amount: number; paid: number; open: number; overdue_days: number }

export function CustomerDebtDialog({ partner, name, date, onClose }: { partner: string; name: string; date: string; onClose: () => void }) {
  const d = useLoad(() => api.get<{ rows: OwedRow[]; total_open: number; total_prepaid: number }>("/reports/debt-invoices", { account: "131", as_of: date, object: partner }), [partner, date]);
  const open = (d.data?.rows ?? []).filter((r) => r.open !== 0);
  const owed = (d.data?.total_open ?? 0) - (d.data?.total_prepaid ?? 0);
  const cols: Col<OwedRow>[] = [
    { key: "d", title: "Ngày", width: 95, render: (r) => dmy(r.date) },
    { key: "no", title: "Số chứng từ", width: 120, render: (r) => r.voucher_no || "Công nợ đầu kỳ" },
    { key: "inv", title: "Số hóa đơn", width: 110, render: (r) => r.invoice_no },
    { key: "due", title: "Hạn thanh toán", width: 110, render: (r) => dmy(r.due_date) },
    { key: "a", title: "Giá trị", width: 120, align: "right", render: (r) => money(r.amount), sum: (r) => r.amount },
    { key: "p", title: "Đã thu", width: 110, align: "right", render: (r) => money(r.paid), sum: (r) => r.paid },
    { key: "o", title: "Còn nợ", width: 120, align: "right", render: (r) => money(r.open), sum: (r) => r.open },
    { key: "od", title: "Quá hạn (ngày)", width: 100, align: "right", render: (r) => (r.overdue_days > 0 ? r.overdue_days : "") },
  ];
  return (
    <Modal wide title={`Công nợ khách hàng ${partner}`} onClose={onClose} footer={<button className="btn primary" onClick={onClose}>Đóng</button>}>
      <div className="balstrip">
        <span>{name}</span>
        <span>Số dư TK 131 đến {dmy(date)}: <b>{d.loading ? "…" : owed >= 0 ? `còn phải thu ${moneyZ(owed)}` : `khách trả trước ${moneyZ(-owed)}`}</b></span>
        <span>Hóa đơn còn nợ: <b>{d.loading ? "…" : open.length}</b></span>
      </div>
      <DataTable cols={cols} rows={open} rowKey={(r, i) => r.voucher_no + i} loading={d.loading} error={d.error} empty="Không còn hóa đơn nợ." noExport />
    </Modal>
  );
}

export function DiscountDialog({ onApply, onClose }: { onApply: (total: number, basis: "value" | "qty") => string | null; onClose: () => void }) {
  const [total, setTotal] = useState(0);
  const [basis, setBasis] = useState<"value" | "qty">("value");
  const [err, setErr] = useState("");
  const apply = () => {
    const e = onApply(total, basis);
    if (e) setErr(e);
    else onClose();
  };
  return (
    <Modal title="Phân bổ chiết khấu" onClose={onClose} footer={<><button className="btn ghost" onClick={onClose}>Đóng</button><button className="btn primary" onClick={apply}>Phân bổ</button></>}>
      {err && <div className="alert err" role="alert">{err}</div>}
      <div className="form2">
        <label>Tổng chiết khấu</label><MoneyInput className="num" aria-label="Tổng chiết khấu" value={total} onValue={(n) => setTotal(n)} />
        <label>Phân bổ theo</label>
        <select aria-label="Phân bổ theo" value={basis} onChange={(e) => setBasis(e.target.value as "value" | "qty")}>
          <option value="value">Giá trị (thành tiền)</option>
          <option value="qty">Số lượng</option>
        </select>
      </div>
      <p className="muted small">VAB điền số chiết khấu vào cột Chiết khấu của các dòng (thay số đang có); phần lẻ làm tròn dồn vào dòng có thành tiền lớn nhất. Tiền thuế các dòng được tính lại.</p>
    </Modal>
  );
}
