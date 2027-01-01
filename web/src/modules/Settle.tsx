import { askWide } from "../components/Ask";
import { MoneyInput } from "../components/MoneyInput";
import { ForeignInput } from "../components/ForeignInput";
import { Act } from "../components/Act";
import { useAccWarn } from "../accwarn";
import { PostingPreview } from "../components/PostingPreview";
import { confirmPairs } from "../pairs";
import { DateInput } from "../components/DateInput";
import { useMemo, useState } from "react";
import { api, ApiError, errText } from "../api";
import { Picker } from "../components/Picker";
import { dmy, isoToday, minorText, moneyZ, rateText, uid } from "../format";
import { rateFor, toVnd, useCurrencies, useRateTables } from "../fx";
import { useApp, useLoad } from "../store";
import type { PartnerBalances, TradeView, VoucherView } from "../types";
import { partnerPick, type Side } from "./Adjust";
import { docLabel } from "./DocOffset";
import type { DebtDocs } from "../types";

export interface OpenDoc { key: string; ref?: string; voucher_id: string | null; voucher_no: string; date: string; invoice_no: string; gross: number; open: number;  currency?: string; openOriginal?: number }

export function allocateOpen(balance: number, docs: TradeView[]): OpenDoc[] {
  let left = Math.max(0, balance);
  const out: OpenDoc[] = [];
  const sorted = [...docs].sort((a, b) => b.date.localeCompare(a.date) || b.voucher_no.localeCompare(a.voucher_no));
  for (const d of sorted) {
    if (left <= 0) break;
    const open = Math.min(left, d.gross_amount);
    left -= open;
    out.push({ key: d.voucher_id, voucher_id: d.voucher_id, voucher_no: d.voucher_no, date: d.date, invoice_no: d.invoice_no, gross: d.gross_amount, open });
  }
  if (left > 0) out.push({ key: "other", voucher_id: null, voucher_no: "", date: "", invoice_no: "", gross: left, open: left });
  return out.reverse();
}

export function SettleByInvoice({ side }: { side: Side }) {
  const { objects, leafAccounts, bump } = useApp();
  const sale = side === "sale";
  const partners = useMemo(() => partnerPick(objects, sale ? "customer" : "supplier"), [objects, sale]);
  const [partner, setPartner] = useState("");
  const [date, setDate] = useState(isoToday());
  const [method, setMethod] = useState<"cash" | "bank">("cash");
  const [cashAcc, setCashAcc] = useState("");
  const [memo, setMemo] = useState("");
  const [pay, setPay] = useState<Record<string, number>>({});
  const [err, setErr] = useState("");
  const [done, setDone] = useState("");
  const [busy, setBusy] = useState(false);
  const [idem, setIdem] = useState(uid);
  const debtCode = sale ? "131" : "331";
  const debts = useMemo(() => leafAccounts.filter((a) => a.code.startsWith(debtCode)), [leafAccounts, debtCode]);
  const aw = useAccWarn();
  const [debtPick, setDebtPick] = useState("");
  const debtAcc = debts.find((a) => a.code === debtPick) ?? (debts.length === 1 || !aw.mustPick ? debts[0] : undefined);
  const cashPick = useMemo(() => leafAccounts.filter((a) => a.code.startsWith(method === "bank" ? "112" : "111")).map((a) => ({ value: a.code, code: a.code, name: a.name })), [leafAccounts, method]);
  const vnd = cashPick.filter((a) => !/ngoại tệ/i.test(a.name ?? ""));
  const cash = cashAcc || (vnd.length === 1 || !aw.mustPick ? (vnd[0] ?? cashPick[0])?.value ?? "" : "");
  const guess = (picked: string, n: number, code: string) => (!picked && n > 1 && code && aw.modes.missing !== "allow" ? `Có ${n} tài khoản chi tiết, đang lấy ${code}. Kiểm tra lại trước khi ghi.` : "");
  const obj = objects.find((o) => o.code === partner);

  const load = useLoad(async () => {
    if (!partner) return null;
    if (debtAcc) {
      try {
        const d = await api.get<DebtDocs>("/partners/open-docs", { account: debtAcc.code, object: partner, as_of: date });
        const open: OpenDoc[] = d.raises.filter((x) => x.open > 0).map((x) => ({ key: x.doc_ref, ref: x.doc_ref, voucher_id: null, voucher_no: x.voucher_no || docLabel(x), date: x.date, invoice_no: x.invoice_no, gross: x.amount, open: x.open, ...(x.currency && x.open_original != null ? { currency: x.currency, openOriginal: x.open_original } : {}) }));
        const unapplied = d.settles.reduce((s, x) => s + x.open, 0);
        return { balance: open.reduce((s, x) => s + x.open, 0) - unapplied, open, unapplied, stored: true };
      } catch (e) {
        if (!(e instanceof ApiError && e.status === 404)) throw e;
      }
    }
    const [bal, docs] = await Promise.all([
      api.get<PartnerBalances>("/reports/partner-balances", { account: debtCode, from: date, to: date }),
      api.get<TradeView[]>("/trade/documents", { kind: side, from: "2000-01-01", to: date }),
    ]);
    const row = bal.rows.find((r) => r.object_code === partner);
    const balance = row ? (sale ? row.closing_debit - row.closing_credit : row.closing_credit - row.closing_debit) : 0;
    const mine = docs.filter((d) => d.partner === partner && d.active && d.settlement === "credit");
    return { balance, open: allocateOpen(balance, mine), unapplied: 0, stored: false };
  }, [partner, date, side, debtAcc?.code]);
  const rows = load.data?.open ?? [];
  const limit = (r: OpenDoc) => (r.currency ? r.openOriginal ?? 0 : r.open);
  const chosenKinds = [...new Set(rows.filter((r) => (pay[r.key] ?? 0) > 0).map((r) => r.currency ?? ""))];
  const cur = chosenKinds.length === 1 ? chosenKinds[0] : "";
  const { minorOf } = useCurrencies();
  const [rateTyped, setRateTyped] = useState("");
  const [reason, setReason] = useState("");
  const [inDong, setInDong] = useState(false);
  const rates = useRateTables(cur ? [cur] : []);
  const rate = rateFor(rates, cur, date, rateTyped);
  const show = (code: string | undefined, v: number) => (code ? `${minorText(v, minorOf(code))} ${code}` : moneyZ(v));
  const total = rows.reduce((s, r) => s + (pay[r.key] ?? 0), 0);
  const totalVnd = cur ? (Number(rate.rate) > 0 ? toVnd(minorText(total, minorOf(cur)), minorOf(cur), rate.rate) : 0) : total;
  const toggle = (r: OpenDoc, on: boolean) => setPay((p) => { const n = { ...p }; if (on) n[r.key] = limit(r); else delete n[r.key]; return n; });

  const build = (): string | { chosen: OpenDoc[]; debt: string; body: object } => {
    if (!obj) return sale ? "Chọn khách hàng." : "Chọn nhà cung cấp.";
    if (!debtAcc) return debts.length ? `Chọn TK công nợ: ${debtCode} có nhiều tài khoản chi tiết.` : `Không tìm thấy tài khoản ${debtCode} trong hệ thống tài khoản.`;
    if (!cash) return cashPick.length ? `Chọn TK tiền để ${sale ? "thu" : "chi"}.` : `Chưa có tài khoản ${method === "bank" ? "112" : "111"} để ${sale ? "thu" : "chi"}.`;
    const chosen = rows.filter((r) => (pay[r.key] ?? 0) > 0);
    if (!chosen.length) return sale ? "Chọn ít nhất một hóa đơn cần thu." : "Chọn ít nhất một hóa đơn cần trả.";
    if (chosenKinds.length > 1) return `Mỗi chứng từ chỉ ${sale ? "thu" : "trả"} hóa đơn cùng một loại tiền.`;
    const over = chosen.find((r) => (pay[r.key] ?? 0) > limit(r));
    if (over) return `Số ${sale ? "thu" : "trả"} của ${over.voucher_no || "số dư khác"} lớn hơn số còn nợ (${show(over.currency, limit(over))}).`;
    if (cur && !(Number(rate.rate) > 0)) return `Nhập tỷ giá ${cur}.`;
    const what = (r: OpenDoc) => (r.voucher_id || r.ref ? `hóa đơn ${r.invoice_no || r.voucher_no}` : "số dư khác");
    const head = memo.trim() || `${sale ? "Thu tiền" : "Trả tiền"} ${obj.name} theo ${chosen.map(what).join(", ")}`.slice(0, 250);
    const type = sale ? (method === "bank" ? "BC" : "PT") : method === "bank" ? "BN" : "PC";
    const body = {
      ...(cur ? { currency: cur, exchange_rate: rate.rate, rate_reason: reason.trim(), cash_functional: inDong } : {}),
      voucher_type: type, voucher_no: null, voucher_date: date, posting_date: date, memo: head, object_id: obj.id, version: null,
      lines: chosen.map((r) => ({
        debit_code: sale ? cash : debtAcc.code, credit_code: sale ? debtAcc.code : cash,
        debit_object: sale ? null : obj.id, credit_object: sale ? obj.id : null,
        ...(cur ? { original: pay[r.key] } : { amount: pay[r.key] }), memo: `${sale ? "Thu" : "Trả"} ${what(r)}${r.date ? ` ngày ${dmy(r.date)}` : ""}`,
      })),
    };
    return { chosen, debt: debtAcc.code, body };
  };
  const built = build();
  const save = async () => {
    setErr(""); setDone("");
    if (typeof built === "string" || !obj) { setErr(typeof built === "string" ? built : ""); return; }
    const { chosen, debt, body } = built;
    setBusy(true);
    try {
      if (!(await confirmPairs("POST", "/vouchers/save-and-post", body))) return;
      const pairs = chosen.filter((r) => r.ref).map((r) => {
        const n = pay[r.key] ?? 0;
        return cur
          ? { raise_ref: r.ref as string, amount: Math.max(1, Math.round((r.open * n) / (r.openOriginal || n))), original: n }
          : { raise_ref: r.ref as string, amount: n };
      });
      const offset = !!load.data?.stored && pairs.length > 0;
      const v = offset
        ? await api.post<VoucherView>("/partners/settlements", { account: debt, object_code: obj.code, voucher: body, pairs }, idem)
        : await api.post<VoucherView>("/vouchers/save-and-post", body, idem);
      setDone(`Đã ghi ${v.voucher.voucher_no}: ${sale ? "thu" : "trả"} ${show(cur, total)} cho ${chosen.length} dòng${offset ? ", đã đối trừ với các hóa đơn đã chọn" : ""}.`);
      setPay({}); setMemo(""); setIdem(uid());
      bump();
    } catch (e) { setErr(errText(e)); } finally { setBusy(false); }
  };

  return (
    <div className="listpage">
      <div className="toolbar">
        <label className="tlabel">{sale ? "Khách hàng" : "Nhà cung cấp"}</label>
        <Picker items={partners} value={partner} onChange={(v) => { setPartner(v); setPay({}); setDone(""); }} placeholder="Gõ mã hoặc tên" width={170} />
        <span className="muted">{obj?.name ?? ""}</span>
        <label className="tlabel">Ngày</label><DateInput aria-label="Ngày chứng từ" value={date} onChange={(e) => { const v = e.target.value; void (async () => { if (total && v !== date && !(await askWide("Đổi ngày", "Đổi ngày thì các hóa đơn còn nợ tải lại và số đã nhập bị bỏ.", { ok: "Đổi ngày" }))) return; setDate(v); setPay({}); })(); }} />
        <select aria-label="Hình thức" value={method} onChange={(e) => { setMethod(e.target.value as "cash" | "bank"); setCashAcc(""); }}>
          <option value="cash">{sale ? "Thu tiền mặt (phiếu thu)" : "Chi tiền mặt (phiếu chi)"}</option>
          <option value="bank">{sale ? "Thu qua ngân hàng (báo có)" : "Chuyển khoản (báo nợ)"}</option>
        </select>
        <label className="tlabel">TK tiền</label><Picker label="TK tiền" warn={guess(cashAcc, vnd.length || cashPick.length, cash)} items={cashPick} value={cash} onChange={setCashAcc} width={100} />
        <label className="tlabel">TK công nợ</label><Picker label="TK công nợ" warn={guess(debtPick, debts.length, debtAcc?.code ?? "")} items={debts.map((a) => ({ value: a.code, code: a.code, name: a.name }))} value={debtAcc?.code ?? ""} onChange={(v) => { setDebtPick(v); setPay({}); }} width={100} />
      </div>
      {cur && (
        <div className="toolbar">
          <label className="tlabel">Tỷ giá {cur}</label>
          <input className="num u-w-120" aria-label="Tỷ giá" value={rateTyped} onChange={(e) => setRateTyped(e.target.value)} placeholder={rate.table ? rateText(rate.table) : "25.400"} />
          {rate.differs && <input aria-label="Lý do dùng tỷ giá khác bảng" value={reason} onChange={(e) => setReason(e.target.value)} placeholder="Lý do dùng tỷ giá khác bảng" />}
          <label className="radio"><input type="checkbox" checked={inDong} onChange={(e) => setInDong(e.target.checked)} /> {sale ? "Thu" : "Trả"} bằng tiền đồng</label>
          <span className="muted">Quy đổi theo tỷ giá này: {moneyZ(totalVnd)}</span>
        </div>
      )}
      {err && <div className="alert err" role="alert">{err}</div>}
      {done && <div className="alert ok" role="status">{done}</div>}
      <div className="gridwrap">
        <table className="grid">
          <thead><tr>
            <th className="center u-w-34"><input type="checkbox" aria-label="Chọn tất cả" checked={rows.length > 0 && rows.every((r) => pay[r.key])} onChange={(e) => setPay(e.target.checked ? Object.fromEntries(rows.map((r) => [r.key, limit(r)])) : {})} /></th>
            <th className="u-w-100">Ngày</th><th className="u-w-130">Số chứng từ</th><th>Số hóa đơn</th>
            <th className="u-w-130 u-ta-right">Tổng tiền</th><th className="u-w-130 u-ta-right">Còn nợ</th>
            <th className="u-w-150 u-ta-right">{sale ? "Số thu" : "Số trả"}</th>
          </tr></thead>
          <tbody>
            {rows.map((r) => (
              <tr key={r.key}>
                <td className="center"><input type="checkbox" aria-label={`Chọn ${r.voucher_no || "số dư khác"}`} checked={!!pay[r.key]} onChange={(e) => toggle(r, e.target.checked)} /></td>
                <td>{r.date ? dmy(r.date) : ""}</td>
                <td>{r.voucher_no || <span className="muted">Số dư đầu kỳ, chứng từ khác</span>}</td>
                <td>{r.invoice_no}</td>
                <td className="num">{moneyZ(r.gross)}</td>
                <td className="num">{moneyZ(r.open)}{r.currency ? <div className="muted small">{show(r.currency, limit(r))}</div> : null}</td>
                <td>{r.currency
                  ? <ForeignInput label={`Số nguyên tệ ${r.voucher_no || "số dư khác"}`} minor={minorOf(r.currency)} value={pay[r.key] ?? 0} onValue={(n) => setPay({ ...pay, [r.key]: n })} />
                  : <MoneyInput className="num" aria-label={`Số tiền ${r.voucher_no || "số dư khác"}`} value={pay[r.key] ?? 0} onValue={(n) => setPay({ ...pay, [r.key]: n })} />}</td>
              </tr>
            ))}
            {partner && !load.loading && !load.error && rows.length === 0 && <tr className="emptyrow"><td colSpan={7}>{sale ? "Khách hàng không còn nợ tại ngày này." : "Không còn nợ nhà cung cấp này tại ngày này."}</td></tr>}
            {!partner && <tr className="emptyrow"><td colSpan={7}>Chọn {sale ? "khách hàng" : "nhà cung cấp"} để xem các hóa đơn còn nợ.</td></tr>}
          </tbody>
          {rows.length > 0 && <tfoot><tr><td /><td colSpan={4}>Còn nợ tại {dmy(date)}: {moneyZ(load.data?.balance ?? 0)}</td><td /><td className="num">{show(cur, total)}</td></tr></tfoot>}
        </table>
        {load.loading && partner && <div className="gridnote">Đang tải…</div>}
        {load.error && <div className="gridnote err">{load.error}</div>}
      </div>
      <div className="gridbtns u-p-8-12">
        <input aria-label="Diễn giải" className="u-fx-1" value={memo} onChange={(e) => setMemo(e.target.value)} placeholder={sale ? "Diễn giải: Thu tiền khách hàng theo hóa đơn" : "Diễn giải: Trả tiền nhà cung cấp theo hóa đơn"} />
        <Act note={total > 0 ? <>Lập và ghi sổ một chứng từ {sale ? "thu" : "trả"} <b>{show(cur, total)}</b> ngày {dmy(date)} cho {Object.values(pay).filter((v) => v > 0).length} hóa đơn</> : `Nhập số tiền ${sale ? "thu" : "trả"} ở từng hóa đơn`}><button className="btn primary" disabled={busy || total <= 0} onClick={() => void save()}>{sale ? "Thu tiền" : "Trả tiền"} {total > 0 ? show(cur, total) : ""}</button></Act>
      </div>
      {total > 0 && <div className="u-p-0-12"><PostingPreview path="/vouchers/save-and-post" body={typeof built === "string" ? built : built.body} /></div>}
      {load.data?.stored ? (
        <p className="muted small u-p-0-12-8">Số còn nợ của từng hóa đơn tính theo các lần đối trừ chứng từ đã lưu. Sau khi ghi, khoản {sale ? "thu" : "trả"} được đối trừ với đúng các hóa đơn đã chọn.{(load.data?.unapplied ?? 0) > 0 ? ` Còn ${moneyZ(load.data?.unapplied ?? 0)} ${sale ? "đã thu" : "đã trả"} chưa đối trừ với hóa đơn nào; đối trừ ở mục Đối trừ chứng từ.` : ""}</p>
      ) : (
        <p className="muted small u-p-0-12-8">Số còn nợ của từng hóa đơn được tính bằng cách lấy số dư công nợ tại ngày chọn, coi các hóa đơn cũ đã được {sale ? "thu" : "trả"} trước. Lõi VAB đang chạy chưa lưu đối trừ chứng từ; số hóa đơn được ghi vào diễn giải từng dòng của chứng từ.</p>
      )}
    </div>
  );
}
