import { useMemo } from "react";
import { api } from "../api";
import { DataTable, type Col } from "../components/DataTable";
import { DateInput } from "../components/DateInput";
import { DrillCheck } from "../components/Drill";
import { exportTable } from "../components/Export";
import { Picker } from "../components/Picker";
import { useReportParams } from "../drill";
import { dmy, isoToday, money, moneyZ } from "../format";
import { useApp, useLoad } from "../store";
import { ReportFrame, useOpenRow, vnoCell } from "./Books";

export interface DebtInvoiceRow {
  partner: string; partner_name: string; account: string; date: string; voucher_no: string; voucher_id: string | null; voucher_type: string;
  invoice_no: string; memo: string; due_date: string; amount: number; paid: number; open: number; overdue_days: number;
}
export interface DebtInvoices { account: string; as_of: string; rows: DebtInvoiceRow[]; prepaid: { partner: string; partner_name: string; amount: number }[]; total_open: number; total_prepaid: number }

export function DebtInvoicesView({ account }: { account: "131" | "331" }) {
  const { objects } = useApp();
  const [p, setP] = useReportParams(`debtinv-${account}`);
  const asOf = /^\d{4}-\d{2}-\d{2}$/.test(p.to ?? "") ? p.to : isoToday();
  const obj = p.object ?? "";
  const open = useOpenRow();
  const recv = account === "131";
  const who = recv ? "khách hàng" : "nhà cung cấp";
  const ahead = recv ? "Khách trả trước" : "Trả trước nhà cung cấp";
  const items = useMemo(() => [{ value: "", code: "", name: `Tất cả ${who}` }, ...objects.filter((o) => o.active).map((o) => ({ value: o.code, code: o.code, name: o.name, hint: o.tax_code }))], [objects, who]);
  const d = useLoad(() => api.get<DebtInvoices>("/reports/debt-invoices", { account, as_of: asOf, object: obj }), [account, asOf, obj]);
  const cols: Col<DebtInvoiceRow>[] = [
    { key: "p", title: recv ? "Khách hàng" : "Nhà cung cấp", width: 200, render: (r) => <>{r.partner} <span className="muted">{r.partner_name}</span></>, text: (r) => `${r.partner} ${r.partner_name}` },
    { key: "d", title: "Ngày chứng từ", width: 100, render: (r) => dmy(r.date) },
    { key: "no", title: "Số chứng từ", width: 120, render: (r) => (r.voucher_no ? vnoCell(r) : <span className="muted">Công nợ đầu kỳ</span>), text: (r) => r.voucher_no || "Công nợ đầu kỳ" },
    { key: "in", title: "Số hóa đơn", width: 100, render: (r) => r.invoice_no },
    { key: "m", title: "Diễn giải", render: (r) => r.memo },
    { key: "due", title: "Hạn thanh toán", width: 105, render: (r) => dmy(r.due_date) },
    { key: "a", title: "Giá trị", width: 120, align: "right", render: (r) => money(r.amount), sum: (r) => r.amount },
    { key: "pd", title: recv ? "Đã thu" : "Đã trả", width: 120, align: "right", render: (r) => money(r.paid), sum: (r) => r.paid },
    { key: "o", title: "Còn nợ", width: 125, align: "right", render: (r) => money(r.open), sum: (r) => r.open },
    { key: "od", title: "Số ngày quá hạn", width: 95, align: "right", render: (r) => (r.overdue_days > 0 ? r.overdue_days : "") },
  ];
  const title = `CHI TIẾT CÔNG NỢ ${recv ? "PHẢI THU" : "PHẢI TRẢ"} THEO HÓA ĐƠN`;
  const sub = `Tài khoản ${account}. Đến ngày ${dmy(asOf)}${obj ? `. Đối tượng: ${obj}` : ""}`;
  const pre = d.data?.prepaid ?? [];
  const excel = async () => {
    if (!d.data) return;
    await exportTable({
      title, period: sub, columns: cols.map((c) => ({ label: c.title, numeric: c.align === "right" })),
      rows: [
        ...d.data.rows.map((r) => ({ cells: [`${r.partner} ${r.partner_name}`, dmy(r.date), r.voucher_no || "Công nợ đầu kỳ", r.invoice_no, r.memo, dmy(r.due_date), money(r.amount), money(r.paid), money(r.open), r.overdue_days > 0 ? String(r.overdue_days) : ""] })),
        { cells: ["Cộng", "", "", "", "", "", "", "", moneyZ(d.data.total_open), ""], strong: true },
      ],
      notes: pre.map((x) => `${ahead}: ${x.partner} ${x.partner_name}: ${money(x.amount)}`),
    }, `cong-no-theo-hoa-don-${account}-${asOf}.xlsx`);
  };
  return (
    <ReportFrame title={title} sub={sub} signDate={asOf} excel={excel}
      tools={<><label className="tlabel">Đến ngày</label><DateInput aria-label="Đến ngày" value={asOf} onChange={(e) => e.target.value && setP({ to: e.target.value })} />
        <Picker items={items} value={obj} onChange={(v) => setP({ object: v })} width={240} placeholder={`Tất cả ${who}`} /></>}>
      {d.data && !d.loading && <DrillCheck p={p} value={d.data.total_open} />}
      <DataTable cols={cols} rows={d.data?.rows ?? []} rowKey={(r, i) => `${r.partner}-${r.voucher_no}-${r.invoice_no}-${i}`} loading={d.loading} error={d.error} sumLabel="Cộng"
        onOpen={(r) => void open({ voucher_no: r.voucher_no, voucher_id: r.voucher_id, voucher_type: r.voucher_type })} canOpen={(r) => !!r.voucher_no} empty={`Không có ${who} còn nợ đến ngày này.`} />
      {pre.length > 0 && <div className="reportfoot">{ahead} (chưa trừ vào hóa đơn nào): {pre.map((x) => <span key={x.partner} className="u-mr-12">{x.partner} {x.partner_name} <b>{moneyZ(x.amount)}</b></span>)}</div>}
      <div className="reportfoot muted small">Tiền {recv ? "thu" : "trả"} không chỉ rõ hóa đơn trừ vào hóa đơn cũ nhất trước. Hạn thanh toán lấy ở hóa đơn, không có thì tính theo số ngày được nợ của {who}.</div>
    </ReportFrame>
  );
}
