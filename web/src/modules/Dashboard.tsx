import { useLayoutEffect, useRef, useState } from "react";
import { CellLink, useDrillTo } from "../components/Drill";
import { api } from "../api";
import { Icon } from "../components/Icons";
import { isoToday, moneyZ } from "../format";
import { useApp, useLoad } from "../store";
import { modern } from "../skin";
import type { Dashboard as D } from "../types";

const nf1 = new Intl.NumberFormat("vi-VN", { maximumFractionDigits: 1 });

export function chartScale(months: D["months"]) {
  const vals = months.flatMap((m) => [m.revenue, m.expense, m.profit]);
  const hi = Math.max(0, ...vals), lo = Math.min(0, ...vals);
  const big = Math.max(Math.abs(hi), Math.abs(lo));
  return { hi, lo, ...(big >= 5e9 ? { div: 1e9, unit: "tỷ đồng" } : { div: 1e6, unit: "triệu đồng" }) };
}

export const monthEnd = (m: string) => `${m}-${String(new Date(Date.UTC(Number(m.slice(0, 4)), Number(m.slice(5, 7)), 0)).getUTCDate()).padStart(2, "0")}`;

export function Bars({ months, onOpen }: { months: D["months"]; onOpen?: (month: string) => void }) {
  const { hi, lo, div } = chartScale(months);
  const span = hi - lo || 1;
  const box = useRef<HTMLDivElement>(null);
  const [room, setRoom] = useState(0);
  useLayoutEffect(() => {
    const el = box.current;
    if (!el) return;
    const f = () => setRoom(el.clientWidth);
    f();
    if (typeof ResizeObserver === "undefined") return;
    const r = new ResizeObserver(f);
    r.observe(el);
    return () => r.disconnect();
  }, []);
  const top = 10, bottom = 24, left = 58, H = 210;
  const gap = Math.max(58, Math.min(150, Math.floor((room - left - 12) / Math.max(1, months.length))));
  const bw = Math.min(26, Math.max(14, Math.floor((gap - 16) / 3) - 2)), pad = Math.max(8, Math.floor((gap - 3 * bw - 4) / 2));
  const plot = H - top - bottom;
  const y = (v: number) => top + ((hi - v) / span) * plot;
  const y0 = y(0);
  const width = left + months.length * gap + 12;
  const ticks = Array.from(new Set([hi, hi / 2, 0, ...(lo < 0 ? [lo] : [])]));
  const bar = (v: number, x: number, cls: string, label: string) => {
    const a = y(v);
    return <rect x={x} y={Math.min(a, y0)} width={bw} height={Math.max(Math.abs(a - y0), v ? 1 : 0)} className={cls} rx={2}><title>{label} {moneyZ(v)}</title></rect>;
  };
  return (
    <div ref={box} className="barbox"><svg width={width} height={H} className="bars" role="img" aria-label="Doanh thu, chi phí, lợi nhuận theo tháng">
      {ticks.map((t) => (
        <g key={t}>
          <line x1={left} x2={width - 4} y1={y(t)} y2={y(t)} className={t === 0 ? "zeroline" : "gridline"} />
          <text x={left - 6} y={y(t) + 4} textAnchor="end" className="axis">{nf1.format(t / div)}</text>
        </g>
      ))}
      {months.map((m, i) => {
        const x = left + pad + i * gap;
        return (
          <g key={m.month} {...(onOpen ? { role: "button", tabIndex: 0, className: "openable", "aria-label": `Xem kết quả kinh doanh ${m.month.slice(5)}/${m.month.slice(0, 4)}`, onClick: () => onOpen(m.month), onKeyDown: (e: React.KeyboardEvent) => { if (e.key === "Enter" || e.key === " ") { e.preventDefault(); onOpen(m.month); } } } : {})}>
            {onOpen && <rect x={x - 4} y={top} width={Math.min(gap - 4, 3 * bw + 12)} height={H - top} fill="transparent" />}
            {bar(m.revenue, x, "bar-rev", "Doanh thu")}
            {bar(m.expense, x + bw + 2, "bar-exp", "Chi phí")}
            {bar(m.profit, x + 2 * (bw + 2), m.profit >= 0 ? "bar-pro" : "bar-loss", m.profit >= 0 ? "Lợi nhuận" : "Lỗ")}
            <text x={x + 1.5 * bw + 2} y={H - 6} textAnchor="middle" className="axis">{m.month.slice(5)}/{m.month.slice(2, 4)}</text>
          </g>
        );
      })}
    </svg></div>
  );
}

export interface DashProps { go: (module: string, tab?: string, params?: Record<string, string>) => void }
export function Dashboard(p: DashProps) {
  const M = modern();
  return M ? <M.Dashboard {...p} /> : <ClassicDashboard {...p} />;
}

function ClassicDashboard({ go }: DashProps) {
  const { openVoucher, openTrade } = useApp();
  const today = isoToday(), ytd = { from: `${today.slice(0, 4)}-01-01`, to: today, rk: "custom" };
  const drill = useDrillTo("Tổng quan");
  const book = { sell: drill("sell", "s31"), buy: drill("buy", "s31") }, pnl = drill("reports", "mgmt");
  const money = drill("reports", "lines"), debt = { sell: drill("sell", "debt"), buy: drill("buy", "debt") };
  const { data, error, reload } = useLoad(() => api.get<D>("/reports/dashboard", { as_of: isoToday(), months: 6 }), []);
  const waiting = !data && !error;
  const num = (n: number | undefined) => (data ? moneyZ(n ?? 0) : error ? "—" : "");
  const card = (label: string, value: string, icon: string, sub: string, onClick: () => void) => (
    <button className="kpi" onClick={onClick}>
      <span className="kpi-icon"><Icon name={icon} size={22} /></span>
      <span className="kpi-label">{label}</span>
      <span className={"kpi-value" + (waiting ? " skeleton" : "") + (value.length > 15 ? " long" : "")}>{value || "\u00a0"}</span>
      <span className="kpi-sub">{sub || "\u00a0"}</span>
    </button>
  );
  const scale = data ? chartScale(data.months) : null;
  return (
    <div className="dash">
      {error && <div className="alert err">Không tải được số liệu tổng quan: {error} <button className="btn small" onClick={reload}>Thử lại</button></div>}
      <div className="kpis" aria-busy={waiting || undefined}>
        {card("Tiền mặt và tiền gửi", num(data?.cash.total), "cash", data ? (data.cash.accounts ?? []).map((a) => `TK\u00a0${a.code}:\u00a0${moneyZ(a.balance)}`).join(" · ") || "Chưa có số dư" : "", () => (money && data ? money({ account: "111,112", ...ytd }, { name: "Tiền mặt và tiền gửi ở Tổng quan", value: data.cash.total }) : go("cash", "book")))}
        {card("Phải thu khách hàng", num(data?.receivable.total), "sell", data ? `${data.receivable.partners ?? 0} khách hàng còn nợ` : "", () => (debt.sell ? debt.sell({ mode: "balance", ...ytd }) : go("sell", "debt")))}
        {card("Phải trả nhà cung cấp", num(data?.payable.total), "buy", data ? `${data.payable.partners ?? 0} nhà cung cấp` : "", () => (debt.buy ? debt.buy({ mode: "balance", ...ytd }) : go("buy", "debt")))}
        {card("Chứng từ chưa ghi sổ", num(data ? (data.pending.draft ?? 0) + (data.pending.submitted ?? 0) + (data.pending.approved ?? 0) : 0), "receipt", data ? `${data.pending.draft ?? 0}\u00a0nháp · ${data.pending.submitted ?? 0}\u00a0chờ\u00a0duyệt · ${data.pending.approved ?? 0}\u00a0đã\u00a0duyệt` : "", () => go("general", "list", { st: "waiting", from: `${today.slice(0, 7)}-01`, to: monthEnd(today.slice(0, 7)), rk: "month" }))}
      </div>
      <div className="dashrow">
        <div className="panel grow">
          <div className="panelhead">
            Doanh thu, chi phí, lợi nhuận 6 tháng gần nhất
            <span className="legend"><i className="bar-rev" />Doanh thu <i className="bar-exp" />Chi phí <i className="bar-pro" />Lợi nhuận <i className="bar-loss" />Lỗ</span>
            {scale && <span className="legend">Đơn vị trục: {scale.unit}</span>}
          </div>
          {data ? <Bars months={data.months} onOpen={pnl && ((m) => pnl({ view: "pnl", from: `${m}-01`, to: monthEnd(m) }))} /> : waiting && <div className="muted">Đang tải…</div>}
        </div>
        <div className="panel quick">
          <div className="panelhead">Lập nhanh</div>
          <button onClick={() => openVoucher({ type: "PT" })}><Icon name="receipt" /> Phiếu thu</button>
          <button onClick={() => openVoucher({ type: "PC" })}><Icon name="payment" /> Phiếu chi</button>
          <button onClick={() => openVoucher({ type: "BC" })}><Icon name="bank" /> Thu tiền gửi</button>
          <button onClick={() => openVoucher({ type: "BN" })}><Icon name="bank" /> Chi tiền gửi</button>
          <button onClick={() => openTrade({ kind: "purchase" })}><Icon name="buy" /> Mua hàng</button>
          <button onClick={() => openTrade({ kind: "sale" })}><Icon name="sell" /> Bán hàng</button>
          <button onClick={() => openVoucher({ type: "PKT" })}><Icon name="journal" /> Chứng từ nghiệp vụ khác</button>
          <button onClick={() => go("reports")}><Icon name="report" /> Báo cáo tài chính</button>
        </div>
      </div>
      {data && (data.receivable.top.length > 0 || data.payable.top.length > 0) && (
        <div className="dashrow">
          {([["Khách hàng nợ nhiều nhất", data.receivable.top, "sell", "131"], ["Nhà cung cấp phải trả nhiều nhất", data.payable.top, "buy", "331"]] as [string, D["receivable"]["top"], "sell" | "buy", string][]).map(([t, list, mod, account]) => (
            <div key={t} className="panel grow">
              <div className="panelhead">{t}</div>
              <table className="grid compact debttop"><tbody>
                {list.map((p, i) => {
                  const f = book[mod];
                  const open = f && p.code ? () => f({ account, object: p.code!, ...ytd }, { name: `${t}: ${p.name}`, value: mod === "sell" ? p.amount ?? 0 : -(p.amount ?? 0) }) : undefined;
                  return <tr key={i} className={open ? "openable" : undefined} onDoubleClick={open}><td><CellLink open={open} title="Xem sổ chi tiết công nợ">{p.code}</CellLink></td><td>{p.name}</td><td className="u-ta-right">{moneyZ(p.amount ?? 0)}</td></tr>;
                })}
              </tbody></table>
            </div>
          ))}
        </div>
      )}
    </div>
  );
}
