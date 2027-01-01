import { ReportTop } from "../components/ReportHead";
import { useDrillTo } from "../components/Drill";
import { useReportParams } from "../drill";
import { DateInput } from "../components/DateInput";
import { api } from "../api";
import { DataTable, ReportExcel, type Col } from "../components/DataTable";
import { exportTable, ExportButtons } from "../components/Export";
import { dmy, isoToday, moneyZ } from "../format";
import { useLoad } from "../store";

export interface OrderProfitRow {
  order_id: number; order_no: string; date: string; status: string; partner: string; partner_name: string;
  order_net: number; revenue: number; cogs: number; profit: number; uncosted: number; documents: number; returns?: number;
}

const STATUS: Record<string, string> = { draft: "Nháp", confirmed: "Đã chốt", closed: "Đã đóng" };

export const margin = (r: Pick<OrderProfitRow, "revenue" | "profit">) => (r.revenue ? `${(Math.round((r.profit / r.revenue) * 1000) / 10).toLocaleString("vi-VN")}%` : "");

export function OrderProfitView() {
  const y = isoToday().slice(0, 4);
  const [p, setP] = useReportParams("orderpl");
  const from = p.from || `${y}-01-01`, to = p.to || isoToday();
  const setFrom = (v: string) => setP({ from: v }), setTo = (v: string) => setP({ to: v });
  const lines = useDrillTo("Lãi lỗ theo đơn hàng")("reports", "mgmt");
  const open = lines && ((r: OrderProfitRow) => lines({ view: "lines", kind: "sale", order: r.order_no, from: `${Number(r.date.slice(0, 4)) - 1}-01-01`, to: isoToday() < to ? to : isoToday() }, { name: `Doanh thu trước trả lại, giảm giá của đơn ${r.order_no}`, value: r.revenue + (r.returns ?? 0) }));
  const d = useLoad(() => api.get<OrderProfitRow[]>("/orders/profit", { from, to }), [from, to]);
  const rows = d.data ?? [];
  const missing = rows.filter((r) => r.uncosted > 0).length;
  const cols: Col<OrderProfitRow>[] = [
    { key: "n", title: "Số đơn", width: 110, render: (r) => r.order_no },
    { key: "d", title: "Ngày", width: 95, render: (r) => dmy(r.date) },
    { key: "p", title: "Khách hàng", render: (r) => `${r.partner} ${r.partner_name}` },
    { key: "s", title: "Trạng thái", width: 85, render: (r) => STATUS[r.status] ?? r.status },
    { key: "o", title: "Giá trị đơn", width: 120, align: "right", render: (r) => moneyZ(r.order_net), sum: (r) => r.order_net },
    { key: "rt", title: "Trả lại, giảm giá", width: 110, align: "right", render: (r) => moneyZ(r.returns ?? 0), sum: (r) => r.returns ?? 0 },
    { key: "rv", title: "Doanh thu", width: 120, align: "right", render: (r) => moneyZ(r.revenue), sum: (r) => r.revenue },
    { key: "c", title: "Giá vốn", width: 120, align: "right", render: (r) => <>{moneyZ(r.cogs)}{r.uncosted > 0 && <span className="bad" title="Có phiếu xuất chưa tính giá vốn"> *</span>}</>, sum: (r) => r.cogs },
    { key: "pf", title: "Lãi gộp", width: 120, align: "right", render: (r) => (r.profit < 0 ? <span className="bad">{moneyZ(r.profit)}</span> : moneyZ(r.profit)), sum: (r) => r.profit },
    { key: "m", title: "Tỷ suất", width: 70, align: "right", render: (r) => margin(r) },
  ];
  const excel = () => exportTable({
    title: "BÁO CÁO LÃI LỖ THEO ĐƠN BÁN HÀNG", period: `Từ ngày ${dmy(from)} đến ngày ${dmy(to)}`,
    columns: [{ label: "Số đơn" }, { label: "Ngày" }, { label: "Khách hàng" }, { label: "Giá trị đơn", numeric: true }, { label: "Trả lại, giảm giá", numeric: true }, { label: "Doanh thu", numeric: true }, { label: "Giá vốn", numeric: true }, { label: "Lãi gộp", numeric: true }, { label: "Tỷ suất" }],
    rows: rows.map((r) => ({ cells: [r.order_no, dmy(r.date), `${r.partner} ${r.partner_name}`, moneyZ(r.order_net), moneyZ(r.returns ?? 0), moneyZ(r.revenue), moneyZ(r.cogs) + (r.uncosted ? " *" : ""), moneyZ(r.profit), margin(r)] })),
    notes: ["Doanh thu là tiền hàng chưa thuế của chứng từ bán đã gắn vào đơn, đã trừ trả lại, giảm giá lập trên các chứng từ đó. Giá vốn chỉ gồm phiếu đã tính giá; dấu * là còn phiếu chưa tính giá."],
  }, "lai-lo-theo-don.xlsx");
  return (
    <div className="listpage">
      <div className="toolbar">
        <label className="tlabel">Từ ngày</label><DateInput aria-label="Từ ngày" value={from} onChange={(e) => e.target.value && setFrom(e.target.value)} />
        <label className="tlabel">Đến ngày</label><DateInput aria-label="Đến ngày" value={to} onChange={(e) => e.target.value && setTo(e.target.value)} />
        <div className="spacer" />
        <ExportButtons excel={excel} />
      </div>
      <ReportTop title="Lãi lỗ theo đơn bán hàng" sub={`Từ ngày ${dmy(from)} đến ngày ${dmy(to)}`} />
      {missing > 0 && <div className="alert warn">{missing} đơn còn phiếu xuất chưa tính giá vốn (dấu *). Chạy tính giá xuất kho để có lãi gộp đúng.</div>}
      <ReportExcel.Provider value><DataTable cols={cols} rows={rows} rowKey={(r) => String(r.order_id)} onOpen={open} openCol="n" openTitle="Xem các chứng từ bán hàng của đơn" loading={d.loading} error={d.error} empty="Không có đơn bán hàng trong khoảng này" /></ReportExcel.Provider>
      <p className="muted small">Doanh thu là tiền hàng chưa thuế của chứng từ bán đã gắn vào đơn, đã trừ trả lại, giảm giá lập trên các chứng từ đó. Phiếu trả lại không ghi hóa đơn gốc không trừ được vào đơn nào.</p>
    </div>
  );
}
