import type { ReactNode } from "react";
import { api } from "../../api";
import { CellLink, useDrillTo } from "../../components/Drill";
import { isoToday, moneyZ } from "../../format";
import type { Period } from "../../modules/Closing";
import { Bars, chartScale, monthEnd, type DashProps } from "../../modules/Dashboard";
import { VOUCHER_FN } from "../../modules/VoucherList";
import { useApp, useLoad } from "../../store";
import type { Dashboard as D, PartnerAging } from "../../types";
import { can, canView, lockOf } from "../access";

interface Todo { label: string; n: number; go: () => void }
export const overdue = (a: PartnerAging | null) => {
  const late = (a?.rows ?? []).map((r) => r.buckets.slice(1).reduce((s, x) => s + x, 0)).filter((x) => x > 0);
  return { n: late.length, sum: late.reduce((s, x) => s + x, 0) };
};

export function Dashboard({ go }: DashProps) {
  const { me, openVoucher, openTrade } = useApp();
  const today = isoToday(), ytd = { from: `${today.slice(0, 4)}-01-01`, to: today, rk: "custom" };
  const ym = today.slice(0, 7), month = { from: `${ym}-01`, to: monthEnd(ym), rk: "month" };
  const drill = useDrillTo("Tổng quan");
  const debt = { sell: drill("sell", "debt"), buy: drill("buy", "debt") }, book = { sell: drill("sell", "s31"), buy: drill("buy", "s31") };
  const pnl = drill("reports", "mgmt"), lines = drill("reports", "lines");
  const see = can(me, "reports");
  const { data, error, reload } = useLoad<D | null>(() => (see ? api.get<D>("/reports/dashboard", { as_of: today, months: 6 }) : Promise.resolve(null)), [see]);
  const seeDebt = can(me, "debt_reports");
  const late = useLoad(async () => {
    const one = (account: string) => (seeDebt ? api.get<PartnerAging>("/reports/partner-aging", { account, as_of: today, basis: "due" }).catch(() => null) : Promise.resolve(null));
    const [recv, pay] = await Promise.all([one("131"), one("331")]);
    return { recv: overdue(recv), pay: overdue(pay) };
  }, [seeDebt]);
  const closing = canView(me, "general", "closing");
  const periods = useLoad(() => (closing ? api.get<Period[]>("/periods").catch(() => [] as Period[]) : Promise.resolve([] as Period[])), [closing]);
  const waiting = see && !data && !error;
  const num = (n: number | undefined) => (data ? moneyZ(n ?? 0) : error ? "Chưa có số" : "");
  const p = data?.pending;
  const fund = data?.cash.accounts.filter((a) => a.code.startsWith("111")).reduce((s, a) => s + a.balance, 0) ?? 0;
  const list = (st: string) => () => go("general", "list", { st, ...month });

  const card = (label: string, value: string, sub: ReactNode, onClick: () => void) => (
    <button type="button" className="m-card m-kpi" onClick={onClick}>
      <span className="m-kpilabel">{label}</span>
      <span className={"m-kpivalue" + (waiting ? " skeleton" : "") + (value.length > 15 ? " long" : "")}>{value || "\u00a0"}</span>
      <span className="m-kpisub">{sub || "\u00a0"}</span>
    </button>
  );
  const approve = Object.values(VOUCHER_FN).some((f) => can(me, f, 32));
  const openPeriods = (periods.data ?? []).filter((x) => !x.locked && x.end < `${ym}-01`);
  const todos: Todo[] = [
    { label: approve ? "Chứng từ chờ bạn duyệt" : "Chứng từ chờ duyệt", n: p?.submitted ?? 0, go: list("submitted") },
    { label: "Chứng từ đã duyệt, chưa ghi sổ", n: p?.approved ?? 0, go: list("approved") },
    { label: "Chứng từ nháp", n: p?.draft ?? 0, go: list("draft") },
    { label: "Khách hàng quá hạn thanh toán", n: late.data?.recv.n ?? 0, go: () => go("sell", "debt", { mode: "due", ...ytd }) },
    { label: "Nhà cung cấp đã đến hạn trả", n: late.data?.pay.n ?? 0, go: () => go("buy", "debt", { mode: "due", ...ytd }) },
    { label: openPeriods.length === 1 ? `Kỳ ${openPeriods[0].start.slice(5, 7)}/${openPeriods[0].start.slice(0, 4)} chưa khóa` : "Kỳ kế toán đã qua chưa khóa", n: openPeriods.length, go: () => go("general", "closing") },
  ].filter((t) => t.n > 0);
  const make = ([label, fn, run]: [string, string, () => void]) => { const lock = lockOf(me, [fn], 2); return <button key={label} type="button" className="btn" disabled={!!lock} title={lock || undefined} onClick={run}>{label}</button>; };
  const scale = data ? chartScale(data.months) : null;
  return (
    <div className="m-dash">
      {error && <div className="alert err loaderr"><span>Không tải được số liệu tổng quan: {error}</span><button className="btn small" onClick={reload}>Thử lại</button></div>}
      {see ? <div className="m-kpis" aria-busy={waiting || undefined}>
        {card("Tiền mặt và tiền gửi", num(data?.cash.total), data && <>Quỹ {moneyZ(fund)}<br />Ngân hàng, tiền đang chuyển {moneyZ(data.cash.total - fund)}</>, () => (lines && data ? lines({ account: "111,112", ...ytd }, { name: "Tiền mặt và tiền gửi ở Tổng quan", value: data.cash.total }) : go("cash", "book")))}
        {card("Phải thu khách hàng", num(data?.receivable.total), data && <>{data.receivable.partners} khách hàng còn nợ{late.data && late.data.recv.sum > 0 ? <><br />Quá hạn {moneyZ(late.data.recv.sum)}</> : null}</>, () => (debt.sell ? debt.sell({ mode: "balance", ...ytd }) : go("sell", "debt")))}
        {card("Phải trả nhà cung cấp", num(data?.payable.total), data && <>{data.payable.partners} nhà cung cấp{late.data && late.data.pay.sum > 0 ? <><br />Đã đến hạn {moneyZ(late.data.pay.sum)}</> : null}</>, () => (debt.buy ? debt.buy({ mode: "balance", ...ytd }) : go("buy", "debt")))}
        {card("Chứng từ chưa ghi sổ", num(p ? p.draft + p.submitted + p.approved : 0), p && <>{p.draft} nháp · {p.submitted} chờ duyệt · {p.approved} đã duyệt</>, list("waiting"))}
      </div> : <p className="m-note">Số liệu tổng quan cần quyền Báo cáo: Xem. Người quản trị dữ liệu cấp quyền ở Thiết lập, Vai trò và quyền.</p>}
      <div className="m-two">
        <section className="m-card"><h2>Việc cần làm</h2>
          {todos.length > 0 ? <ul className="m-todo">{todos.map((t) => <li key={t.label}><button type="button" className="m-link" onClick={t.go}>{t.label}</button><b>{t.n.toLocaleString("vi-VN")}</b></li>)}</ul>
            : <p className="m-dim">{waiting || late.loading ? "Đang tải…" : "Không có việc nào đang chờ."}</p>}
        </section>
        <section className="m-card"><h2>Lập nhanh</h2>
          <div className="m-make">
            {([["Phiếu thu", "cash_receipt", () => openVoucher({ type: "PT" })], ["Phiếu chi", "cash_payment", () => openVoucher({ type: "PC" })], ["Thu tiền gửi", "bank_credit", () => openVoucher({ type: "BC" })], ["Chi tiền gửi", "bank_debit", () => openVoucher({ type: "BN" })],
              ["Mua hàng", "purchase", () => openTrade({ kind: "purchase" })], ["Bán hàng", "sale", () => openTrade({ kind: "sale" })], ["Chứng từ nghiệp vụ khác", "general_journal", () => openVoucher({ type: "PKT" })]] as [string, string, () => void][]).map(make)}
            <button type="button" className="btn" onClick={() => go("reports", "home")}>Báo cáo tài chính</button>
          </div>
        </section>
      </div>
      {see && <section className="m-card">
        <h2>Doanh thu, chi phí, lợi nhuận 6 tháng gần nhất {scale && <span className="m-dim">({scale.unit})</span>}
          <span className="legend"><i className="bar-rev" />Doanh thu <i className="bar-exp" />Chi phí <i className="bar-pro" />Lợi nhuận <i className="bar-loss" />Lỗ</span></h2>
        {data ? <Bars months={data.months} onOpen={pnl && ((m) => pnl({ view: "pnl", from: `${m}-01`, to: monthEnd(m) }))} /> : <p className="m-dim">{waiting ? "Đang tải…" : "Chưa có số liệu."}</p>}
      </section>}
      {data && (data.receivable.top.length > 0 || data.payable.top.length > 0) && (
        <div className="m-two">
          {([["Khách hàng nợ nhiều nhất", data.receivable.top, "sell", "131"], ["Nhà cung cấp phải trả nhiều nhất", data.payable.top, "buy", "331"]] as [string, D["receivable"]["top"], "sell" | "buy", string][]).map(([t, top, mod, account]) => (
            <section key={t} className="m-card"><h2>{t}</h2>
              <table className="grid debttop"><tbody>
                {top.map((x, i) => {
                  const f = book[mod];
                  const open = f && x.code ? () => f({ account, object: x.code!, ...ytd }, { name: `${t}: ${x.name}`, value: mod === "sell" ? x.amount ?? 0 : -(x.amount ?? 0) }) : undefined;
                  return <tr key={i} className={open ? "openable" : undefined} onDoubleClick={open}><td><CellLink open={open} title="Xem sổ chi tiết công nợ">{x.code}</CellLink></td><td title={x.name}>{x.name}</td><td className="u-ta-right">{moneyZ(x.amount ?? 0)}</td></tr>;
                })}
              </tbody></table>
            </section>
          ))}
        </div>
      )}
    </div>
  );
}
