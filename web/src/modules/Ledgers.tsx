import { useLater } from "../later";
import { Act } from "../components/Act";
import { linkKey } from "../a11y";
import { useMemo, useState } from "react";
import { api, errText } from "../api";
import { EmptyPeriod } from "../components/EmptyPeriod";
import { DataTable, type Col } from "../components/DataTable";
import { downloadReport, exportTable } from "../components/Export";
import { Picker } from "../components/Picker";
import { initRange, RangeBar, type Range } from "../components/RangeBar";
import { useCurrencies } from "../fx";
import { dmy, minorText, money, moneyZ } from "../format";
import { useApp, useLoad } from "../store";
import { ReportFrame, resetPrintHeader, useBookFilter, useOpenRow, VNo, type ReportSigners, type RowRef } from "./Books";
import { orNone, rangeFrom, rangeParams, useReportParams } from "../drill";
import { DrillCheck, useDrillTo } from "../components/Drill";
import { DIM_KIND, type BankAccountRow } from "./Catalog";
import type { TrialBalance } from "../types";

interface LRow { account_code: string; contra_code?: string | null; credit: number; debit: number; entry_no: number; memo: string; posting_date: string; voucher_id?: string | null; voucher_no?: string | null; voucher_type?: string | null }
interface LBook { account: string; open_debit: number; open_credit: number; period_debit: number; period_credit: number; close_debit: number; close_credit: number; rows: LRow[] }
export interface LedgerSetBook { form: string; from: string; to: string; note: string; sections: { account: string; name: string; book: LBook }[]; summary: { label: string; amount: number }[] }
interface DRow { balance: number; contra_code?: string | null; credit: number; debit: number; entry_no: number; memo: string; posting_date: string; voucher_no?: string | null; voucher_id?: string | null; voucher_type?: string | null }

const period = (r: Range) => `Từ ngày ${dmy(r.from)} đến ngày ${dmy(r.to)}`;
const vlink = (r: LRow, open: (r: RowRef) => unknown) => (r.voucher_no ? <a className="link" role="button" tabIndex={0} onKeyDown={linkKey} onClick={() => void open({ voucher_no: r.voucher_no ?? null, voucher_id: r.voucher_id ?? null, voucher_type: r.voucher_type ?? null })}>{r.voucher_no}</a> : "");

export const SET_BOOKS: Record<string, { title: string; path: string; kind?: string; form: string }> = {
  receipts: { title: "SỔ NHẬT KÝ THU TIỀN", path: "/reports/books/journal", kind: "receipts", form: "S03a1-DN" },
  payments: { title: "SỔ NHẬT KÝ CHI TIỀN", path: "/reports/books/journal", kind: "payments", form: "S03a2-DN" },
  purchases: { title: "SỔ NHẬT KÝ MUA HÀNG", path: "/reports/books/journal", kind: "purchases", form: "S03a3-DN" },
  sales: { title: "SỔ NHẬT KÝ BÁN HÀNG", path: "/reports/books/journal", kind: "sales", form: "S03a4-DN" },
  cash: { title: "SỔ KẾ TOÁN CHI TIẾT QUỸ TIỀN MẶT", path: "/reports/books/journal", kind: "cash", form: "S07a-DN" },
  s35: { title: "SỔ CHI TIẾT BÁN HÀNG", path: "/reports/books/sales", form: "S35-DN" },
  s36: { title: "SỔ CHI PHÍ SẢN XUẤT, KINH DOANH", path: "/reports/books/expense", form: "S36-DN" },
  s1: { title: "SỔ DOANH THU BÁN HÀNG HÓA, DỊCH VỤ", path: "/reports/books/dnsn", form: "S1-DNSN" },
  s2a: { title: "SỔ DOANH THU BÁN HÀNG HÓA, DỊCH VỤ", path: "/reports/books/dnsn", form: "S2a-DNSN" },
  s2b: { title: "SỔ CHI TIẾT DOANH THU, CHI PHÍ", path: "/reports/books/dnsn", form: "S2b-DNSN" },
  s2c: { title: "SỔ CHI TIẾT VẬT LIỆU, DỤNG CỤ, SẢN PHẨM, HÀNG HÓA", path: "/reports/books/dnsn", form: "S2c-DNSN" },
  s2d: { title: "SỔ CHI TIẾT TIỀN", path: "/reports/books/dnsn", form: "S2d-DNSN" },
  s3a: { title: "SỔ DOANH THU BÁN HÀNG HÓA, DỊCH VỤ", path: "/reports/books/dnsn", form: "S3a-DNSN" },
  s3b: { title: "SỔ THEO DÕI NGHĨA VỤ THUẾ GTGT", path: "/reports/books/dnsn", form: "S3b-DNSN" },
  s4a: { title: "SỔ CHI TIẾT THANH TOÁN CÔNG NỢ", path: "/reports/books/dnsn", form: "S4a-DNSN" },
  s4b: { title: "SỔ TÀI SẢN CỐ ĐỊNH", path: "/reports/books/dnsn", form: "S4b-DNSN" },
  s4c: { title: "SỔ THEO DÕI NGHĨA VỤ THUẾ KHÁC", path: "/reports/books/dnsn", form: "S4c-DNSN" },
  s4d: { title: "SỔ THEO DÕI VỐN CHỦ SỞ HỮU", path: "/reports/books/dnsn", form: "S4d-DNSN" },
};

export const DNSN_BOOKS = Object.keys(SET_BOOKS).filter((k) => SET_BOOKS[k].path === "/reports/books/dnsn");
export const DN_BOOKS = Object.keys(SET_BOOKS).filter((k) => SET_BOOKS[k].path !== "/reports/books/dnsn");

export function setBookRows(b: LedgerSetBook): { cells: string[]; strong?: boolean }[] {
  const out: { cells: string[]; strong?: boolean }[] = [];
  for (const s of b.sections) {
    out.push({ cells: [`TK ${s.account}`, s.name, "", "", "", ""], strong: true });
    const ob = s.book.open_debit - s.book.open_credit;
    out.push({ cells: ["", "", "Số dư đầu kỳ", "", ob > 0 ? money(ob) : "", ob < 0 ? money(-ob) : ""] });
    for (const r of s.book.rows) out.push({ cells: [dmy(r.posting_date), r.voucher_no ?? "", r.memo, r.contra_code ?? "", moneyZ(r.debit), moneyZ(r.credit)] });
    out.push({ cells: ["", "", "Cộng phát sinh", "", money(s.book.period_debit), money(s.book.period_credit)], strong: true });
    const cb = s.book.close_debit - s.book.close_credit;
    out.push({ cells: ["", "", "Số dư cuối kỳ", "", cb > 0 ? money(cb) : "", cb < 0 ? money(-cb) : ""], strong: true });
  }
  for (const x of b.summary) out.push({ cells: ["", "", x.label, "", money(x.amount), ""], strong: true });
  return out;
}

export function SetBookView({ book: initial = "receipts", choices }: { book?: string; choices?: string[] }) {
  const allowed = choices ?? DN_BOOKS;
  const [p, setP] = useReportParams(choices ? "dnsn" : "books");
  const book = p.book && allowed.includes(p.book) ? p.book : allowed.includes(initial) ? initial : allowed[0];
  const setBook = (k: string) => setP({ book: k });
  const range = rangeFrom(p, initRange("month"));
  const setRange = (r: Range) => setP(rangeParams(r));
  const [accountsNow, setAccounts] = useState("");
  const accounts = useLater(accountsNow);
  const def = SET_BOOKS[book];
  const q = { from: range.from, to: range.to, kind: def.kind, form: def.path === "/reports/books/dnsn" ? def.form : undefined, accounts: book === "s36" ? accounts.replace(/\s+/g, "") : undefined };
  const d = useLoad(() => api.get<LedgerSetBook>(def.path, q), [book, range.from, range.to, book === "s36" ? accounts : ""]);
  const open = useOpenRow();
  const cols: Col<LRow>[] = [
    { key: "d", title: "Ngày ghi sổ", width: 100, render: (r) => dmy(r.posting_date) },
    { key: "n", title: "Số chứng từ", width: 120, render: (r) => vlink(r, open) },
    { key: "memo", title: "Diễn giải", render: (r) => r.memo },
    { key: "c", title: "TK đối ứng", width: 90, render: (r) => r.contra_code ?? "" },
    { key: "dr", title: "Nợ", width: 130, align: "right", render: (r) => moneyZ(r.debit), sum: (r) => r.debit },
    { key: "cr", title: "Có", width: 130, align: "right", render: (r) => moneyZ(r.credit), sum: (r) => r.credit },
  ];
  const excel = async () => {
    if (!d.data) return;
    await exportTable({ title: def.title, period: period(range), form: def.form, columns: [{ label: "Ngày ghi sổ" }, { label: "Số chứng từ" }, { label: "Diễn giải", width: 40 }, { label: "TK đối ứng" }, { label: "Nợ", numeric: true }, { label: "Có", numeric: true }], rows: setBookRows(d.data), notes: d.data.note ? [d.data.note] : [] }, `${def.form}-${range.to}.xlsx`);
  };
  return (
    <ReportFrame title={def.title} sub={period(range)} form={def.form} excel={excel} signDate={range.to} tools={<>
      {(choices ?? DN_BOOKS).length > 1 && <select aria-label="Mẫu sổ" value={book} onChange={(e) => setBook(e.target.value)}>{(choices ?? DN_BOOKS).map((k) => <option key={k} value={k}>{SET_BOOKS[k].form} {SET_BOOKS[k].title.toLowerCase()}</option>)}</select>}
      <RangeBar value={range} onChange={setRange} />
      {book === "s36" && <input value={accountsNow} onChange={(e) => setAccounts(e.target.value)} placeholder="TK chi phí, ví dụ 621,622,627" className="u-w-200" />}
    </>}>
      {d.error && <div className="alert err">{d.error}</div>}
      {d.loading && <div className="muted small u-p-12">Đang tải…</div>}
      {d.data && d.data.sections.length === 0 && <div className="muted u-p-12">Không có phát sinh trong kỳ.</div>}
      {d.data && !d.loading && !d.data.sections.some((s) => s.book.rows.length) && <EmptyPeriod range={range} watch={`${book}|${accounts}`} onYear={setRange} count={async (r) => (await api.peek<LedgerSetBook>(def.path, { ...q, from: r.from, to: r.to })).sections.reduce((n, s) => n + s.book.rows.length, 0)} />}
      {d.data?.sections.map((s) => (
        <div key={s.account} className="setsec">
          <h3>TK {s.account}: {s.name}</h3>
          <div className="balstrip"><span>Số dư đầu kỳ: Nợ {moneyZ(s.book.open_debit)}, Có {moneyZ(s.book.open_credit)}</span><span>Số dư cuối kỳ: Nợ {moneyZ(s.book.close_debit)}, Có {moneyZ(s.book.close_credit)}</span></div>
          <DataTable cols={cols} onOpen={(r) => void open(r)} canOpen={(r) => !!r.voucher_no} rows={s.book.rows} rowKey={(r) => `${r.entry_no}-${r.account_code}-${r.contra_code}`} sumLabel="Cộng phát sinh" />
        </div>
      ))}
      {d.data && d.data.summary.length > 0 && <div className="reportfoot">{d.data.summary.map((x) => <div key={x.label}>{x.label}: <b>{moneyZ(x.amount)}</b></div>)}</div>}
      {d.data?.note && <div className="reportfoot muted small">{d.data.note}</div>}
    </ReportFrame>
  );
}

interface CashBook { closing: number; opening: number; total_receipt: number; total_payment: number; negative_days: string[]; rows: DRow[]; gl_account: string }

export function CashBookView() {
  const open = useOpenRow();
  const { leafAccounts } = useApp();
  const cashAcc = useMemo(() => leafAccounts.filter((a) => a.code.startsWith("111")).map((a) => ({ value: a.code, code: a.code, name: a.name })), [leafAccounts]);
  const [p, setP] = useReportParams("cash");
  const gl = p.account ?? "";
  const setGl = (v: string) => setP({ account: v });
  const acc = gl || cashAcc[0]?.value || "1111";
  const range = rangeFrom(p, initRange("month"));
  const setRange = (r: Range) => setP(rangeParams(r));
  const q = { gl_account: acc, from: range.from, to: range.to };
  const d = useLoad(() => api.get<CashBook>("/reports/cash-book", q), [acc, range.from, range.to]);
  const f = useBookFilter(d.data?.rows ?? [], (r) => `${r.voucher_no ?? ""} ${r.memo ?? ""} ${r.contra_code ?? ""}`);
  const cols: Col<DRow>[] = [
    { key: "d", title: "Ngày ghi sổ", width: 100, render: (r) => dmy(r.posting_date), bookOrder: true },
    { key: "t", title: "Số phiếu thu", width: 110, render: (r) => (r.debit > 0 ? <VNo no={r.voucher_no} id={r.voucher_id} type={r.voucher_type} /> : ""), text: (r) => (r.debit > 0 ? r.voucher_no ?? "" : "") },
    { key: "c", title: "Số phiếu chi", width: 110, render: (r) => (r.credit > 0 ? <VNo no={r.voucher_no} id={r.voucher_id} type={r.voucher_type} /> : ""), text: (r) => (r.credit > 0 ? r.voucher_no ?? "" : "") },
    { key: "memo", title: "Diễn giải", render: (r) => r.memo },
    { key: "k", title: "TK đối ứng", width: 90, render: (r) => r.contra_code ?? "" },
    { key: "dr", title: "Thu", width: 130, align: "right", render: (r) => moneyZ(r.debit), ...(f.label ? { sum: (r: DRow) => r.debit } : {}) },
    { key: "cr", title: "Chi", width: 130, align: "right", render: (r) => moneyZ(r.credit), ...(f.label ? { sum: (r: DRow) => r.credit } : {}) },
    ...(f.label ? [] : [{ key: "b", title: "Tồn", width: 140, align: "right", render: (r: DRow) => <span className={r.balance < 0 ? "bad" : ""}>{moneyZ(r.balance)}</span>, running: true } as Col<DRow>]),
  ];
  return (
    <ReportFrame title="SỔ QUỸ TIỀN MẶT" form="S07-DN" filtered={f.label} sub={`${period(range)}. Tài khoản ${acc}`} signDate={range.to} excel={() => downloadReport("cash-book", q, `S07-${acc}-${range.to}.xlsx`)}
      tools={<><Picker items={cashAcc} value={acc} onChange={setGl} width={220} /><RangeBar value={range} onChange={setRange} />{f.box}</>}>
      {d.error && <div className="alert err">{d.error}</div>}
      {(d.data?.negative_days.length ?? 0) > 0 && <div className="alert warn">Quỹ bị âm vào ngày {d.data!.negative_days.map(dmy).join(", ")}. Cần xem lại thứ tự hoặc ngày của phiếu thu, phiếu chi.</div>}
      {d.data && <div className="balstrip"><span>Tồn đầu kỳ: <b>{moneyZ(d.data.opening)}</b></span><span>Tổng thu: <b>{moneyZ(d.data.total_receipt)}</b></span><span>Tổng chi: <b>{moneyZ(d.data.total_payment)}</b></span><span>Tồn cuối kỳ: <b>{moneyZ(d.data.closing)}</b></span></div>}
      {d.data && !d.loading && !d.data.rows.length && <EmptyPeriod range={range} watch={acc} onYear={setRange} count={async (r) => (await api.peek<CashBook>("/reports/cash-book", { ...q, from: r.from, to: r.to })).rows.length} />}
      <DataTable cols={cols} onOpen={(r) => void open(r)} canOpen={(r) => !!r.voucher_no} rows={f.rows} rowKey={(r) => `${r.entry_no}-${r.contra_code}-${r.debit}-${r.credit}`} loading={d.loading}
        sumLabel={`Cộng phần đang lọc (${f.rows.length}/${d.data?.rows.length ?? 0} dòng)`} empty={f.label ? "Không có dòng nào khớp bộ lọc." : "Không có phát sinh trong kỳ."} />
    </ReportFrame>
  );
}

const GL = "gl:";
export function glDepositBook(l: LBook): DepositBook {
  const opening = l.open_debit - l.open_credit;
  let run = opening;
  return { opening, closing: l.close_debit - l.close_credit, total_debit: l.period_debit, total_credit: l.period_credit, rows: l.rows.map((r) => ({ ...r, balance: (run += r.debit - r.credit) })) };
}

interface DepositBook { bank_account?: BankAccountRow; opening: number; closing: number; total_debit: number; total_credit: number; rows: DRow[] }
interface DepositSummary { rows: { id: string; code: string; number: string; bank_name: string; gl_account: string; opening: number; debit: number; credit: number; closing: number; active: boolean }[]; rest: { opening: number; debit: number; credit: number; closing: number }; total: { opening: number; debit: number; credit: number; closing: number } }

export function DepositBookView() {
  const open = useOpenRow();
  const { leafAccounts } = useApp();
  const banks = useLoad(() => api.get<BankAccountRow[]>("/bank-accounts"), []);
  const unbound = useMemo(() => (banks.data ? leafAccounts.filter((x) => x.code.startsWith("112") && !banks.data!.some((y) => y.gl_account === x.code)) : []), [banks.data, leafAccounts]);
  const items = [...(banks.data ?? []).map((b) => ({ value: b.id, code: b.code, name: `${b.number} ${b.bank_name}` })), ...unbound.map((x) => ({ value: GL + x.code, code: x.code, name: `${x.name} (chưa gắn tài khoản ngân hàng)` }))];
  const [p, setP] = useReportParams("bank");
  const sel = p.bank ?? "";
  const setSel = (v: string) => setP({ bank: v });
  const range = rangeFrom(p, initRange("month"));
  const setRange = (r: Range) => setP(rangeParams(r));
  const bank = sel || "__all";
  const sum = useLoad(() => (bank === "__all" ? api.get<DepositSummary>("/reports/deposit-summary", { from: range.from, to: range.to }) : Promise.resolve(null)), [bank, range.from, range.to]);
  const gl = bank.startsWith(GL) ? bank.slice(GL.length) : "";
  const load = async (r: Range, get: typeof api.get): Promise<DepositBook> => (gl ? glDepositBook(await get<LBook>("/reports/ledger", { account: gl, from: r.from, to: r.to })) : get<DepositBook>("/reports/deposit-book", { bank_account: bank, from: r.from, to: r.to }));
  const book = useLoad(() => (bank !== "__all" ? load(range, api.get) : Promise.resolve(null)), [bank, range.from, range.to]);
  const cols: Col<DRow>[] = [
    { key: "d", title: "Ngày ghi sổ", width: 100, render: (r) => dmy(r.posting_date), bookOrder: true },
    { key: "n", title: "Số chứng từ", width: 120, render: (r) => <VNo no={r.voucher_no} id={r.voucher_id} type={r.voucher_type} />, text: (r) => r.voucher_no ?? "" },
    { key: "memo", title: "Diễn giải", render: (r) => r.memo },
    { key: "k", title: "TK đối ứng", width: 90, render: (r) => r.contra_code ?? "" },
    { key: "dr", title: "Thu (gửi vào)", width: 130, align: "right", render: (r) => moneyZ(r.debit) },
    { key: "cr", title: "Chi (rút ra)", width: 130, align: "right", render: (r) => moneyZ(r.credit) },
    { key: "b", title: "Còn lại", width: 140, align: "right", render: (r) => moneyZ(r.balance), running: true },
  ];
  type SRow = DepositSummary["rows"][number];
  const scols: Col<SRow>[] = [
    { key: "c", title: "Mã", width: 110, render: (r) => r.code },
    { key: "n", title: "Số tài khoản", width: 160, render: (r) => r.number },
    { key: "b", title: "Ngân hàng", render: (r) => r.bank_name },
    { key: "g", title: "TK", width: 80, render: (r) => r.gl_account },
    { key: "o", title: "Đầu kỳ", width: 130, align: "right", render: (r) => money(r.opening) },
    { key: "dr", title: "Thu", width: 130, align: "right", render: (r) => moneyZ(r.debit) },
    { key: "cr", title: "Chi", width: 130, align: "right", render: (r) => moneyZ(r.credit) },
    { key: "cl", title: "Cuối kỳ", width: 130, align: "right", render: (r) => money(r.closing) },
  ];
  const b = book.data?.bank_account;
  const excel = () => (bank === "__all" ? downloadReport("deposit-summary", { from: range.from, to: range.to }, `tong-hop-tien-gui-${range.to}.xlsx`) : gl ? downloadReport("ledger", { account: gl, from: range.from, to: range.to }, `S08-TK${gl}-${range.to}.xlsx`) : downloadReport("deposit-book", { bank_account: bank, from: range.from, to: range.to }, `S08-${b?.code ?? ""}-${range.to}.xlsx`));
  return (
    <ReportFrame title={bank === "__all" ? "TỔNG HỢP TIỀN GỬI THEO TÀI KHOẢN NGÂN HÀNG" : "SỔ TIỀN GỬI NGÂN HÀNG"} form={bank === "__all" ? undefined : "S08-DN"} signDate={range.to}
      sub={b ? `${period(range)}. Nơi mở tài khoản: ${b.bank_name}${b.branch ? `, ${b.branch}` : ""}. Số hiệu tài khoản: ${b.number}` : gl ? `${period(range)}. Tài khoản ${gl}, chưa gắn tài khoản ngân hàng` : period(range)} excel={excel}
      tools={<><Picker items={[{ value: "__all", code: "", name: "Tất cả tài khoản ngân hàng" }, ...items]} value={bank} onChange={setSel} width={260} /><RangeBar value={range} onChange={setRange} /></>}>
      {(sum.error || book.error) && <div className="alert err">{sum.error || book.error}</div>}
      {bank === "__all" && sum.data && <>
        {unbound.length > 0 && <div className="alert info noprint" role="status">
          {unbound.length} TK 112 chưa gắn tài khoản ngân hàng nên chưa có dòng riêng ở bảng này. Khai báo ở <a className="link" href="#/catalog/banks">Danh mục, Tài khoản ngân hàng</a>, hoặc xem sổ theo TK: {unbound.slice(0, 8).map((x) => <button key={x.code} type="button" className="btn small" title={x.name} style={{ marginLeft: 6 }} onClick={() => setSel(GL + x.code)}>{x.code}</button>)}
        </div>}
        <DataTable cols={scols} onOpen={(r) => setSel(r.id)} openCol="c" openTitle="Xem sổ tiền gửi của tài khoản" rows={sum.data.rows} rowKey={(r) => r.id} empty="Chưa có tài khoản ngân hàng." />
        <div className="reportfoot">
          {(sum.data.rest.opening || sum.data.rest.debit || sum.data.rest.credit) ? <div>Phát sinh trên TK 112 chưa gắn tài khoản ngân hàng: đầu kỳ {money(sum.data.rest.opening)}, thu {money(sum.data.rest.debit)}, chi {money(sum.data.rest.credit)}, cuối kỳ {money(sum.data.rest.closing)}</div> : null}
          <div>Cộng: đầu kỳ <b>{moneyZ(sum.data.total.opening)}</b>, thu <b>{moneyZ(sum.data.total.debit)}</b>, chi <b>{moneyZ(sum.data.total.credit)}</b>, cuối kỳ <b>{moneyZ(sum.data.total.closing)}</b></div>
        </div>
      </>}
      {bank !== "__all" && book.data && <>
        <div className="balstrip"><span>Số dư đầu kỳ: <b>{moneyZ(book.data.opening)}</b></span><span>Thu: <b>{moneyZ(book.data.total_debit)}</b></span><span>Chi: <b>{moneyZ(book.data.total_credit)}</b></span><span>Số dư cuối kỳ: <b>{moneyZ(book.data.closing)}</b></span></div>
        {!book.loading && !book.data.rows.length && <EmptyPeriod range={range} watch={bank} onYear={setRange} count={async (r) => (await load(r, api.peek)).rows.length} />}
        <DataTable cols={cols} onOpen={(r) => void open(r)} canOpen={(r) => !!r.voucher_no} rows={book.data.rows} rowKey={(r) => `${r.entry_no}-${r.contra_code}-${r.debit}-${r.credit}`} loading={book.loading} empty="Không có phát sinh trong kỳ." />
      </>}
    </ReportFrame>
  );
}

interface DetRow { account_code: string; credit: number; debit: number; currency?: string | null; entry_no: number; memo: string; original_credit: number; original_debit: number; posting_date: string; rate?: string | null; voucher_no?: string | null; voucher_id?: string | null; voucher_type?: string | null; contra_code?: string | null }
interface ObjectBook { object_code: string; object_name: string; opening: number; closing: number; rows: DetRow[] }

export function unassignedBook(l: LBook, books: ObjectBook[], name: string): ObjectBook | null {
  const key = (r: { entry_no: number; account_code: string; contra_code?: string | null; debit: number; credit: number; memo: string }) => [r.entry_no, r.account_code, r.contra_code ?? "", r.debit, r.credit, r.memo].join("|");
  const used = new Map<string, number>();
  for (const b of books) for (const r of b.rows) used.set(key(r), (used.get(key(r)) ?? 0) + 1);
  const rows = l.rows.filter((r) => { const n = used.get(key(r)) ?? 0; if (n) used.set(key(r), n - 1); return !n; });
  const opening = l.open_debit - l.open_credit - books.reduce((s, b) => s + b.opening, 0);
  const closing = l.close_debit - l.close_credit - books.reduce((s, b) => s + b.closing, 0);
  if (!rows.length && !opening && !closing) return null;
  return { object_code: "", object_name: name, opening, closing, rows: rows.map((r) => ({ ...r, original_debit: 0, original_credit: 0 })) };
}

const REST = "Chưa gắn đối tượng";
async function detailBooks(get: typeof api.get, account: string, object: string, r: Range): Promise<ObjectBook[]> {
  const q = { account, from: r.from, to: r.to };
  if (object) return get<ObjectBook[]>("/reports/detail-ledger", { ...q, object });
  const [books, l] = await Promise.all([get<ObjectBook[]>("/reports/detail-ledger", q), get<LBook>("/reports/ledger", q)]);
  const rest = unassignedBook(l, books, books.length ? REST : "");
  return rest ? [...books, rest] : books;
}

export function DetailLedgerView() {
  const open = useOpenRow();
  const { leafAccounts, objects } = useApp();
  const objItems = useMemo(() => [{ value: "", code: "", name: "Tất cả đối tượng" }, ...objects.map((o) => ({ value: o.code, code: o.code, name: o.name }))], [objects]);
  const [p, setP] = useReportParams("detail");
  const acc = p.account ?? "";
  const setAcc = (v: string) => setP({ account: v });
  const obj = p.object ?? "";
  const setObj = (v: string) => setP({ object: v });
  const range = rangeFrom(p, initRange("month"));
  const setRange = (r: Range) => setP(rangeParams(r));
  const tb = useLoad(() => api.get<TrialBalance>("/reports/trial-balance", { from: range.from, to: range.to }).catch(() => null), [range.from, range.to]);
  const has = useMemo(() => new Set((tb.data?.rows ?? []).map((r) => r.code)), [tb.data]);
  const accItems = useMemo(() => {
    const all = leafAccounts.map((x) => ({ value: x.code, code: x.code, name: x.name, hint: has.has(x.code) ? "có số liệu" : undefined }));
    return [...all.filter((x) => x.hint), ...all.filter((x) => !x.hint)];
  }, [leafAccounts, has]);
  const first = (pre: string) => leafAccounts.find((x) => x.code.startsWith(pre) && has.has(x.code))?.code;
  const waiting = !acc && !tb.data && tb.loading;
  const a = acc || (waiting ? "" : first("131") ?? first("331") ?? first("") ?? leafAccounts.find((x) => x.code.startsWith("131"))?.code ?? accItems[0]?.value ?? "");
  const d = useLoad(() => (a ? detailBooks(api.get, a, obj, range) : Promise.resolve([])), [a, obj, range.from, range.to]);
  const lines = (d.data ?? []).reduce((n, b) => n + b.rows.length, 0);
  const rest = (d.data ?? []).find((b) => !b.object_code && b.object_name === REST);
  const { minorOf } = useCurrencies();
  const fc = (r: DetRow) => (r.currency ? `${minorText(r.original_debit || r.original_credit, minorOf(r.currency))} ${r.currency}` : "");
  const cols: Col<DetRow>[] = [
    { key: "d", title: "Ngày ghi sổ", width: 100, render: (r) => dmy(r.posting_date) },
    { key: "n", title: "Số chứng từ", width: 120, render: (r) => <VNo no={r.voucher_no} id={r.voucher_id} type={r.voucher_type} />, text: (r) => r.voucher_no ?? "" },
    { key: "memo", title: "Diễn giải", render: (r) => r.memo },
    { key: "k", title: "TK đối ứng", width: 90, render: (r) => r.contra_code ?? "" },
    { key: "fx", title: "Nguyên tệ", width: 140, align: "right", render: fc },
    { key: "dr", title: "Nợ", width: 130, align: "right", render: (r) => moneyZ(r.debit) },
    { key: "cr", title: "Có", width: 130, align: "right", render: (r) => moneyZ(r.credit) },
  ];
  const side = (v: number) => (v === 0 ? "0" : v > 0 ? `Nợ ${money(v)}` : `Có ${money(-v)}`);
  const excel = async () => {
    const rows: { cells: string[]; strong?: boolean }[] = [];
    for (const b of d.data ?? []) {
      rows.push({ cells: [b.object_code, b.object_name, `Số dư đầu kỳ: ${side(b.opening)}`, "", "", ""], strong: true });
      for (const r of b.rows) rows.push({ cells: [dmy(r.posting_date), r.voucher_no ?? "", r.memo, fc(r), moneyZ(r.debit), moneyZ(r.credit)] });
      rows.push({ cells: ["", "", `Số dư cuối kỳ: ${side(b.closing)}`, "", "", ""], strong: true });
    }
    await exportTable({ title: `SỔ CHI TIẾT TÀI KHOẢN ${a}`, period: period(range), form: "S38-DN", columns: [{ label: "Ngày ghi sổ" }, { label: "Số chứng từ" }, { label: "Diễn giải", width: 40 }, { label: "Nguyên tệ" }, { label: "Nợ", numeric: true }, { label: "Có", numeric: true }], rows }, `S38-${a}-${range.to}.xlsx`);
  };
  return (
    <ReportFrame title={`SỔ CHI TIẾT TÀI KHOẢN ${a}`} form="S38-DN" sub={period(range)} signDate={range.to} excel={excel}
      tools={<><Picker items={accItems} value={a} onChange={setAcc} width={220} /><Picker items={objItems} value={obj} onChange={setObj} width={220} placeholder="Tất cả đối tượng" /><RangeBar value={range} onChange={setRange} /></>}>
      {d.error && <div className="alert err">{d.error}</div>}
      {(waiting || (d.loading && !d.data)) && <div className="muted small u-p-12">Đang tải…</div>}
      {a && !d.loading && d.data?.length === 0 && <div className="muted u-p-12">TK {a} không có số dư hay phát sinh trong kỳ.</div>}
      {a && !d.loading && d.data && lines === 0 && <EmptyPeriod range={range} watch={`${a}|${obj}`} onYear={setRange} count={async (r) => (await detailBooks(api.peek, a, obj, r)).reduce((n, b) => n + b.rows.length, 0)} />}
      {rest && <div className="alert warn noprint" role="status">TK {a} có {rest.rows.length ? `${rest.rows.length} dòng` : "số dư"} chưa gắn đối tượng, xếp ở cuối sổ. Bấm số chứng từ để mở và bổ sung đối tượng.</div>}
      {!d.loading && d.data && <DrillCheck p={p} value={d.data.reduce((n, b) => n + b.closing, 0)} />}
      {d.data?.map((b) => (
        <div key={b.object_code || "_"} className="setsec">
          {(b.object_code || b.object_name) && <h3>{b.object_code} {b.object_name}</h3>}
          <div className="balstrip"><span>Số dư đầu kỳ: <b>{side(b.opening)}</b></span><span>Số dư cuối kỳ: <b>{side(b.closing)}</b></span></div>
          <DataTable cols={cols} onOpen={(r) => void open(r)} canOpen={(r) => !!r.voucher_no} rows={b.rows} rowKey={(r) => `${r.entry_no}-${r.debit}-${r.credit}`} loading={d.loading} sumLabel="Cộng phát sinh" empty="Không có phát sinh trong kỳ." />
        </div>
      ))}
    </ReportFrame>
  );
}

interface S61Book { applicability_note?: string | null; opening: number; closing: number; total_payable: number; total_paid: number; vat_method: string; rows: { date: string; memo: string; paid: number; payable: number; voucher_no: string; voucher_id?: string | null; voucher_type?: string | null }[] }

export function S61View() {
  const open = useOpenRow();
  const [p, setP] = useReportParams("s61");
  const range = rangeFrom(p, initRange("quarter"));
  const setRange = (r: Range) => setP(rangeParams(r));
  const q = { from: range.from, to: range.to };
  const d = useLoad(() => api.get<S61Book>("/reports/vat/s61", q), [range.from, range.to]);
  type R = S61Book["rows"][number];
  const cols: Col<R>[] = [
    { key: "d", title: "Ngày", width: 100, render: (r) => dmy(r.date) },
    { key: "n", title: "Số chứng từ", width: 130, render: (r) => <VNo no={r.voucher_no} id={r.voucher_id} type={r.voucher_type} />, text: (r) => r.voucher_no },
    { key: "m", title: "Diễn giải", render: (r) => r.memo },
    { key: "p", title: "Số thuế GTGT phải nộp", width: 170, align: "right", render: (r) => moneyZ(r.payable), sum: (r) => r.payable },
    { key: "q", title: "Số thuế GTGT đã nộp", width: 170, align: "right", render: (r) => moneyZ(r.paid), sum: (r) => r.paid },
  ];
  return (
    <ReportFrame title="SỔ THEO DÕI THUẾ GTGT" form="S61-DN" sub={period(range)} signDate={range.to} excel={() => downloadReport("s61", q, `S61-${range.to}.xlsx`)} tools={<RangeBar value={range} onChange={setRange} />}>
      {d.error && <div className="alert err">{d.error}</div>}
      {d.data?.applicability_note && <div className="alert warn">{d.data.applicability_note}</div>}
      {d.data && <div className="balstrip"><span>Số còn phải nộp đầu kỳ: <b>{moneyZ(d.data.opening)}</b></span><span>Số còn phải nộp cuối kỳ: <b>{moneyZ(d.data.closing)}</b></span></div>}
      <DataTable cols={cols} onOpen={(r) => void open(r)} canOpen={(r) => !!r.voucher_no} rows={d.data?.rows ?? []} rowKey={(r) => `${r.voucher_no}-${r.date}-${r.payable}-${r.paid}`} loading={d.loading} sumLabel="Cộng" empty="Không có phát sinh thuế GTGT trong kỳ." />
    </ReportFrame>
  );
}

interface DimReport { kind_label: string; total_debit: number; total_credit: number; groups: { code: string; name: string; debit: number; credit: number; rows: { account_code: string; account_name: string; debit: number; credit: number }[] }[] }

export function ByDimensionView() {
  const [p, setP] = useReportParams("dims");
  const kind = DIM_KIND[p.kind] ? p.kind : "department", prefixNow = p.prefix ?? "";
  const prefix = useLater(prefixNow);
  const setKind = (v: string) => setP({ kind: v }), setPrefix = (v: string) => setP({ prefix: v });
  const range = rangeFrom(p, initRange("month"));
  const setRange = (r: Range) => setP(rangeParams(r));
  const lines = useDrillTo(`Phát sinh theo ${(DIM_KIND[kind] ?? "").toLowerCase()}`)("reports", "lines");
  const q = { kind, prefix: prefix.trim(), from: range.from, to: range.to };
  const d = useLoad(() => api.get<DimReport>("/reports/by-dimension", q), [kind, prefix, range.from, range.to]);
  type R = { k: string; code: string; name: string; debit: number; credit: number; strong?: boolean;  dim: string; account: string };
  const open = lines && ((r: R) => lines({ account: r.account, [kind]: orNone(r.dim), turnover: "1", ...rangeParams(range) }, { name: `Phát sinh Nợ trừ Có của ${r.code.trim()} ${r.name}`, value: r.debit - r.credit }));
  const rows: R[] = [];
  for (const g of d.data?.groups ?? []) {
    rows.push({ k: `g-${g.code}`, code: g.code || "(chưa gắn)", name: g.name, debit: g.debit, credit: g.credit, strong: true, dim: g.code, account: prefix.trim() });
    for (const r of g.rows) rows.push({ k: `g-${g.code}-${r.account_code}`, code: `   ${r.account_code}`, name: r.account_name, debit: r.debit, credit: r.credit, dim: g.code, account: r.account_code });
  }
  const cols: Col<R>[] = [
    { key: "c", title: "Mã, tài khoản", width: 160, render: (r) => (r.strong ? <b>{r.code}</b> : <span style={{ paddingLeft: 18 }}>{r.code.trim()}</span>) },
    { key: "n", title: "Tên", render: (r) => (r.strong ? <b>{r.name}</b> : r.name) },
    { key: "d", title: "Phát sinh Nợ", width: 150, align: "right", render: (r) => moneyZ(r.debit) },
    { key: "cr", title: "Phát sinh Có", width: 150, align: "right", render: (r) => moneyZ(r.credit) },
  ];
  return (
    <ReportFrame title={`PHÁT SINH THEO ${(DIM_KIND[kind] ?? "").toUpperCase()}`} sub={period(range)} signDate={range.to} excel={() => downloadReport("by-dimension", q, `theo-${kind}-${range.to}.xlsx`)}
      tools={<><select aria-label="Chiều phân tích" value={kind} onChange={(e) => setKind(e.target.value)}>{Object.entries(DIM_KIND).map(([k, v]) => <option key={k} value={k}>{v}</option>)}</select>
        <input value={prefixNow} onChange={(e) => setPrefix(e.target.value)} placeholder="Đầu TK, ví dụ 642" className="u-w-140" /><RangeBar value={range} onChange={setRange} /></>}>
      {d.error && <div className="alert err">{d.error}</div>}
      <DataTable cols={cols} onOpen={open} openCol="c" openTitle="Xem các chứng từ của dòng" rows={rows} rowKey={(r) => r.k} rowClass={(r) => (r.strong ? "lvl1" : "")} loading={d.loading} empty="Không có phát sinh gắn chiều phân tích." />
      {d.data && <div className="reportfoot">Cộng: Nợ <b>{moneyZ(d.data.total_debit)}</b>, Có <b>{moneyZ(d.data.total_credit)}</b></div>}
    </ReportFrame>
  );
}

export interface SignerForm extends ReportSigners { cashier: string; storekeeper: string }
interface CompanyLite { name: string; tax_code: string; address: string; extra?: Record<string, string> }
const OLD_KEYS: [keyof ReportSigners, string][] = [["director_name", "director"], ["chief_accountant_name", "chief_accountant"], ["preparer_name", "preparer"]];

export function mergeSigners(r: ReportSigners, extra: Record<string, string> = {}): { form: SignerForm; filled: string[] } {
  const form: SignerForm = { ...r, cashier: extra.cashier ?? "", storekeeper: extra.storekeeper ?? "" };
  const filled: string[] = [];
  for (const [k, old] of OLD_KEYS) if (!form[k].trim() && (extra[old] ?? "").trim()) { form[k] = extra[old].trim(); filled.push(k); }
  return { form, filled };
}

export function ReportSignersView() {
  const { me } = useApp();
  const d = useLoad(async () => {
    const [r, c] = await Promise.all([api.get<ReportSigners>("/settings/report-signers"), api.get<CompanyLite>("/company")]);
    return { r, c, ...mergeSigners(r, c.extra) };
  }, []);
  const [f, setF] = useState<SignerForm | null>(null);
  const [msg, setMsg] = useState<{ ok: boolean; t: string } | null>(null);
  const [busy, setBusy] = useState(false);
  const canEdit = me.is_admin || me.grants.some((g) => g.function === "settings" && (g.actions & 4) !== 0);
  const v = f ?? d.data?.form ?? null;
  const set = (k: keyof SignerForm, x: string) => { if (v) { setF({ ...v, [k]: x }); setMsg(null); } };
  const save = async () => {
    if (!v || !d.data) return;
    setBusy(true);
    try {
      const { cashier, storekeeper, ...rs } = v;
      await api.put<ReportSigners>("/settings/report-signers", rs);
      const c = await api.get<CompanyLite>("/company");
      const extra: Record<string, string> = { ...(c.extra ?? {}) };
      for (const [, old] of OLD_KEYS) delete extra[old];
      if (cashier.trim()) extra.cashier = cashier.trim(); else delete extra.cashier;
      if (storekeeper.trim()) extra.storekeeper = storekeeper.trim(); else delete extra.storekeeper;
      if (JSON.stringify(extra) !== JSON.stringify(c.extra ?? {})) await api.put("/company", { name: c.name, tax_code: c.tax_code, address: c.address, extra });
      setF(null);
      resetPrintHeader();
      d.reload();
      setMsg({ ok: true, t: "Đã cất. Sổ, báo cáo và chứng từ in từ nay dùng tên người ký này." });
    } catch (e) { setMsg({ ok: false, t: errText(e) }); } finally { setBusy(false); }
  };
  const inp = (k: keyof SignerForm, label: string, ph?: string) => [
    <label key={k + "l"} htmlFor={"sg-" + k}>{label}</label>,
    <input key={k} id={"sg-" + k} value={v?.[k] ?? ""} disabled={!canEdit} placeholder={ph} onChange={(e) => set(k, e.target.value)} />,
  ];
  return (
    <div className="listpage u-maxw-680">
      <div className="toolbar"><b>Người ký, nơi lập</b><div className="spacer" />
        <Act note={f ? "Có thay đổi chưa cất" : "Tên in ở phần ký của chứng từ, sổ, báo cáo"}>{f && <button className="btn ghost" onClick={() => { setF(null); setMsg(null); }}>Bỏ thay đổi</button>}
        {canEdit && <button className="btn primary" disabled={!v || busy || (!f && !d.data?.filled.length)} onClick={save}>Cất</button>}</Act>
      </div>
      {d.error && <div className="alert err">{d.error}</div>}
      {msg && <div className={`alert ${msg.ok ? "ok" : "err"}`}>{msg.t}</div>}
      {!f && !!d.data?.filled.length && <div className="alert warn">Một số tên lấy từ nhóm Người ký cũ trong Thông tin doanh nghiệp. Bấm Cất để dùng khi in.</div>}
      {v && <div className="u-p-12">
        <div className="formsection">Ký trên sổ, báo cáo tài chính</div>
        <div className="form2">
          {inp("preparer_name", "Người lập biểu")}
          {inp("chief_accountant_name", "Kế toán trưởng")}
          {inp("director_title", "Chức danh người đại diện", "Giám đốc")}
          {inp("director_name", "Họ tên người đại diện")}
          {inp("place", "Nơi lập", "Hà Nội")}
        </div>
        <div className="formsection">Ký trên chứng từ</div>
        <div className="form2">
          {inp("cashier", "Thủ quỹ")}
          {inp("storekeeper", "Thủ kho")}
        </div>
        <p className="muted small">Phiếu thu, phiếu chi in tên thủ quỹ; phiếu nhập, xuất kho in tên thủ kho; kế toán trưởng và người đại diện in trên mọi chứng từ, sổ và báo cáo.</p>
      </div>}
    </div>
  );
}
