import { useMemo } from "react";
import { api } from "../api";
import { DataTable, type Col } from "../components/DataTable";
import { CellLink, DrillCheck } from "../components/Drill";
import { EmptyPeriod } from "../components/EmptyPeriod";
import { exportTable } from "../components/Export";
import { Picker } from "../components/Picker";
import { initRange, RangeBar, type Range } from "../components/RangeBar";
import { qtyShow, useStockCatalog } from "../components/TradeForm";
import { useCurrencies } from "../fx";
import { dmy, minorText, money, moneyZ, rateText } from "../format";
import { useApp, useLoad } from "../store";
import type { StockCardLine } from "../types";
import { NONE, rangeFrom, rangeParams, useReportParams } from "../drill";
import { ReportFrame, useOpenRow, vnoCell } from "./Books";

const period = (r: Range) => `Từ ngày ${dmy(r.from)} đến ngày ${dmy(r.to)}`;
const IN_KINDS = ["opening", "receipt", "transfer_in"];
const KIND: Record<string, string> = { opening: "Tồn đầu", receipt: "Nhập", issue: "Xuất", transfer_out: "Chuyển đi", transfer_in: "Chuyển đến" };
const num = (s: string | number | null | undefined) => { const n = Number(s); return Number.isFinite(n) ? n : 0; };
const r4 = (n: number) => Math.round(n * 10_000) / 10_000;
const q4 = (n: number | null) => (n === null ? "" : qtyShow(String(r4(n))));

export interface S10Line {
  kind: "open" | "line" | "total" | "close";
  key: string; date: string; type: string; warehouse: string; voucher: string; contra: string; memo: string;
  voucher_no: string | null; voucher_id: string | null;
  price: number | null; inQty: number | null; inAmt: number | null; outQty: number | null; outAmt: number | null; balQty: number | null; balAmt: number | null;
}

export function s10Lines(lines: StockCardLine[], from: string, to: string): { rows: S10Line[]; uncosted: boolean } {
  const sorted = [...lines].sort((a, b) => (a.date === b.date ? a.id - b.id : a.date < b.date ? -1 : 1));
  let bq = 0, ba = 0, uncosted = false;
  const blank = (kind: S10Line["kind"], memo: string): S10Line => ({ kind, key: kind, date: "", type: "", warehouse: "", voucher: "", contra: "", memo, voucher_no: null, voucher_id: null, price: null, inQty: null, inAmt: null, outQty: null, outAmt: null, balQty: null, balAmt: null });
  const move = (l: StockCardLine) => {
    const isIn = IN_KINDS.includes(l.kind);
    const q = num(l.qty);
    const a = l.amount ?? null;
    if (!isIn && a === null) uncosted = true;
    bq = r4(bq + (isIn ? q : -q));
    ba += isIn ? (a ?? 0) : -(a ?? 0);
    return { isIn, q, a };
  };
  const before = (l: StockCardLine) => l.date <= to && (l.date < from || l.kind === "opening");
  for (const l of sorted) if (before(l)) move(l);
  const open = blank("open", "Số dư đầu kỳ");
  open.balQty = bq; open.balAmt = ba;
  const out: S10Line[] = [open];
  let iq = 0, ia = 0, oq = 0, oa = 0;
  for (const l of sorted) {
    if (l.date > to || before(l)) continue;
    const { isIn, q, a } = move(l);
    if (isIn) { iq = r4(iq + q); ia += a ?? 0; } else { oq = r4(oq + q); oa += a ?? 0; }
    out.push({
      kind: "line", key: `l${l.id}`, date: l.date, type: KIND[l.kind] ?? l.kind, warehouse: l.warehouse, voucher: l.doc_no || l.voucher_no || "", contra: l.contra_account ?? "", memo: l.memo, voucher_no: l.voucher_no ?? null, voucher_id: l.voucher_id ?? null,
      price: a !== null && q !== 0 ? Math.round(a / q) : null,
      inQty: isIn ? q : null, inAmt: isIn ? a : null, outQty: isIn ? null : q, outAmt: isIn ? null : a, balQty: bq, balAmt: ba,
    });
  }
  const total = blank("total", "Cộng phát sinh trong kỳ");
  total.inQty = iq; total.inAmt = ia; total.outQty = oq; total.outAmt = oa;
  const close = blank("close", "Số dư cuối kỳ");
  close.balQty = bq; close.balAmt = ba;
  out.push(total, close);
  return { rows: out, uncosted };
}

export function S10View() {
  const cat = useStockCatalog();
  const items = useMemo(() => cat.items.filter((i) => i.active).map((i) => ({ value: i.code, code: i.code, name: i.name, hint: i.unit })), [cat.items]);
  const [p, setP] = useReportParams("s10");
  const item = p.item ?? "", wh = p.wh ?? "";
  const setItem = (v: string) => setP({ item: v });
  const setWh = (v: string) => setP({ wh: v });
  const range = rangeFrom(p, initRange("month"));
  const setRange = (r: Range) => setP(rangeParams(r));
  const open = useOpenRow();
  const d = useLoad(() => (item ? api.get<StockCardLine[]>("/stock/card", { item, warehouse: wh }) : Promise.resolve([])), [item, wh]);
  const it = cat.items.find((i) => i.code === item);
  const s10 = useMemo(() => s10Lines(d.data ?? [], range.from, range.to), [d.data, range.from, range.to]);
  const strong = (r: S10Line) => r.kind !== "line";
  const cols: Col<S10Line>[] = [
    { key: "d", title: "Ngày ghi sổ", width: 95, render: (r) => (r.date ? dmy(r.date) : "") },
    { key: "v", title: "Số hiệu", width: 120, render: (r) => (r.voucher_no ? <CellLink title="Mở chứng từ" open={() => void open(r)}>{r.voucher}</CellLink> : r.voucher), text: (r) => r.voucher },
    { key: "m", title: "Diễn giải", render: (r) => (strong(r) ? <b>{r.memo}</b> : r.memo || r.type) },
    { key: "c", title: "TK đối ứng", width: 80, render: (r) => r.contra },
    { key: "p", title: "Đơn giá", width: 100, align: "right", render: (r) => (r.price === null ? "" : money(r.price)) },
    { key: "iq", title: "SL nhập", width: 85, align: "right", render: (r) => q4(r.inQty) },
    { key: "ia", title: "Thành tiền nhập", width: 120, align: "right", render: (r) => (r.inAmt === null ? "" : moneyZ(r.inAmt)) },
    { key: "oq", title: "SL xuất", width: 85, align: "right", render: (r) => q4(r.outQty) },
    { key: "oa", title: "Thành tiền xuất", width: 120, align: "right", render: (r) => (r.outQty === null ? "" : r.outAmt === null ? <span className="muted small">chưa tính</span> : moneyZ(r.outAmt)) },
    { key: "bq", title: "SL tồn", width: 85, align: "right", render: (r) => q4(r.balQty) },
    { key: "ba", title: "Thành tiền tồn", width: 125, align: "right", render: (r) => (r.balAmt === null ? "" : money(r.balAmt)) },
  ];
  const sub = `${period(range)}. ${it ? `Mặt hàng: ${it.code} - ${it.name}. Đơn vị tính: ${it.unit}` : "Chọn mặt hàng"}${wh ? `. Kho: ${wh}` : ". Mọi kho"}`;
  const excel = async () => {
    if (!item) return;
    const rows = s10.rows.map((r) => ({ cells: [r.date ? dmy(r.date) : "", r.voucher, r.memo || r.type, r.contra, r.price === null ? "" : money(r.price), q4(r.inQty), r.inAmt === null ? "" : moneyZ(r.inAmt), q4(r.outQty), r.outAmt === null ? "" : moneyZ(r.outAmt), q4(r.balQty), r.balAmt === null ? "" : money(r.balAmt)], strong: strong(r) }));
    await exportTable({ title: "SỔ CHI TIẾT VẬT LIỆU, DỤNG CỤ, SẢN PHẨM, HÀNG HÓA", period: sub, form: "S10-DN", columns: [{ label: "Ngày ghi sổ" }, { label: "Số hiệu" }, { label: "Diễn giải", width: 36 }, { label: "TK đối ứng" }, { label: "Đơn giá", numeric: true }, { label: "SL nhập", numeric: true }, { label: "Thành tiền nhập", numeric: true }, { label: "SL xuất", numeric: true }, { label: "Thành tiền xuất", numeric: true }, { label: "SL tồn", numeric: true }, { label: "Thành tiền tồn", numeric: true }], rows, notes: s10.uncosted ? ["Có phiếu xuất chưa tính giá, cột thành tiền xuất và tồn là số tạm."] : [] }, `S10-${item}-${range.to}.xlsx`);
  };
  return (
    <ReportFrame title="SỔ CHI TIẾT VẬT LIỆU, DỤNG CỤ, SẢN PHẨM, HÀNG HÓA" form="S10-DN" sub={sub} signDate={range.to} excel={excel}
      tools={<><Picker items={items} value={item} onChange={setItem} width={200} placeholder="Chọn mã hàng" />
        <select aria-label="Kho" value={wh} onChange={(e) => setWh(e.target.value)}><option value="">Tất cả kho</option>{cat.warehouses.filter((w) => w.active).map((w) => <option key={w.code} value={w.code}>{w.code} {w.name}</option>)}</select>
        <RangeBar value={range} onChange={setRange} /></>}>
      {d.error && <div className="alert err">{d.error}</div>}
      {s10.uncosted && <div className="alert warn">Có phiếu xuất chưa tính giá. Thành tiền xuất và tồn là số tạm cho đến khi tính giá xuất kho.</div>}
      {item && !d.loading && <DrillCheck p={p} value={s10.rows[s10.rows.length - 1]?.balAmt} />}
      <DataTable cols={cols} rows={item ? s10.rows : []} rowKey={(r) => r.key} onOpen={(r) => void open(r)} canOpen={(r) => !!r.voucher_no} rowClass={(r) => (strong(r) ? "lvl1" : "")} loading={d.loading} empty={item ? "Mặt hàng chưa có phát sinh." : "Chọn mặt hàng để xem sổ."} />
    </ReportFrame>
  );
}

interface DetRow { posting_date: string; voucher_date?: string | null; voucher_no?: string | null; voucher_id?: string | null; voucher_type?: string | null; memo: string; contra_code?: string | null; debit: number; credit: number; entry_no: number; currency?: string | null; original_debit?: number; original_credit?: number; rate?: string | null }
interface ObjBook { object_code: string; object_name: string; opening: number; closing: number; rows: DetRow[]; opening_fc?: Record<string, number>; opening_fc_dong?: Record<string, number> }

export interface S31Line { kind: "head" | "open" | "line" | "total" | "close"; key: string; date: string;  docDate: string; voucher: string; voucher_no?: string | null; voucher_id?: string | null; voucher_type?: string | null; memo: string; contra: string; debit: number | null; credit: number | null; balD: number | null; balC: number | null }

const bal = (n: number) => ({ balD: n > 0 ? n : 0, balC: n < 0 ? -n : 0 });

export function s31Lines(books: ObjBook[], taxOf: (code: string) => string): S31Line[] {
  const out: S31Line[] = [];
  for (const b of books) {
    if (b.rows.length === 0 && b.opening === 0 && b.closing === 0) continue;
    const k = b.object_code || "_";
    const mst = taxOf(b.object_code);
    out.push({ kind: "head", key: `${k}h`, date: "", docDate: "", voucher: "", memo: `${b.object_code} ${b.object_name}${mst ? ` (MST ${mst})` : ""}`, contra: "", debit: null, credit: null, balD: null, balC: null });
    out.push({ kind: "open", key: `${k}o`, date: "", docDate: "", voucher: "", memo: "Số dư đầu kỳ", contra: "", debit: null, credit: null, ...bal(b.opening) });
    let run = b.opening, d = 0, c = 0;
    b.rows.forEach((r, i) => {
      run += r.debit - r.credit; d += r.debit; c += r.credit;
      out.push({ kind: "line", key: `${k}l${i}-${r.entry_no}`, date: r.posting_date, docDate: r.voucher_date || r.posting_date, voucher: r.voucher_no ?? "", voucher_no: r.voucher_no ?? null, voucher_id: r.voucher_id ?? null, voucher_type: r.voucher_type ?? null, memo: r.memo, contra: r.contra_code ?? "", debit: r.debit, credit: r.credit, ...bal(run) });
    });
    out.push({ kind: "total", key: `${k}t`, date: "", docDate: "", voucher: "", memo: "Cộng phát sinh", contra: "", debit: d, credit: c, balD: null, balC: null });
    out.push({ kind: "close", key: `${k}c`, date: "", docDate: "", voucher: "", memo: "Số dư cuối kỳ", contra: "", debit: null, credit: null, ...bal(b.closing) });
  }
  return out;
}

export interface S32Line extends S31Line { rate: string; fcDebit: number | null; fcCredit: number | null; fcBalD: number | null; fcBalC: number | null }

export function s32Currencies(books: ObjBook[]): string[] {
  const all = books.flatMap((b) => [...Object.keys(b.opening_fc ?? {}), ...b.rows.map((r) => r.currency ?? "")]);
  return [...new Set(all.filter(Boolean))].sort();
}

const fcBal = (n: number) => ({ fcBalD: n > 0 ? n : 0, fcBalC: n < 0 ? -n : 0 });

export function s32Lines(books: ObjBook[], cur: string, taxOf: (code: string) => string): S32Line[] {
  const none = { rate: "", fcDebit: null, fcCredit: null, fcBalD: null, fcBalC: null };
  const out: S32Line[] = [];
  for (const b of books) {
    const rows = b.rows.filter((r) => r.currency === cur);
    const openFc = b.opening_fc?.[cur] ?? 0, openDong = b.opening_fc_dong?.[cur] ?? 0;
    if (!rows.length && !openFc && !openDong) continue;
    const dong = rows.reduce((s, r) => s + r.debit - r.credit, openDong);
    const base = s31Lines([{ ...b, opening: openDong, closing: dong, rows }], taxOf);
    const lines = base.length ? base : s31Lines([{ ...b, opening: 1, closing: 1, rows }], taxOf).map((l) => ({ ...l, balD: 0, balC: 0 }));
    let fc = openFc, fd = 0, fk = 0, i = 0;
    for (const l of lines) {
      if (l.kind === "head") out.push({ ...l, ...none });
      else if (l.kind === "open") out.push({ ...l, ...none, ...fcBal(openFc) });
      else if (l.kind === "line") {
        const r = rows[i++]!;
        const d = r.original_debit ?? 0, c = r.original_credit ?? 0;
        fc += d - c; fd += d; fk += c;
        out.push({ ...l, rate: r.rate ?? "", fcDebit: d, fcCredit: c, ...fcBal(fc) });
      } else if (l.kind === "total") out.push({ ...l, ...none, fcDebit: fd, fcCredit: fk });
      else out.push({ ...l, ...none, ...fcBal(fc) });
    }
  }
  return out;
}

const DEBT_ACC: Record<string, string> = { "131": "người mua (khách hàng)", "331": "người bán (nhà cung cấp)" };

function useObjectPicks(all: string) {
  const { objects } = useApp();
  const items = useMemo(() => [{ value: "", code: "", name: all }, ...objects.filter((o) => o.active).map((o) => ({ value: o.code, code: o.code, name: o.name, hint: o.tax_code }))], [objects, all]);
  const taxOf = (c: string) => objects.find((o) => o.code === c)?.tax_code ?? "";
  return { items, taxOf, objects };
}

const EXTRA: [string, string][] = [["order", "Đơn hàng"], ["contract", "Hợp đồng"], ["project", "Công trình"], ["buyer", "Nhân viên mua bán"]];

export function S31View({ account: initial = "131" }: { account?: string }) {
  const [p, setP] = useReportParams(`s31-${initial}`);
  const account = DEBT_ACC[p.account] ? p.account : initial;
  const setAccount = (v: string) => setP({ account: v });
  const obj = p.object ?? "";
  const setObj = (v: string) => setP({ object: v });
  const range = rangeFrom(p, initRange("month"));
  const setRange = (r: Range) => setP(rangeParams(r));
  const { items: all, taxOf } = useObjectPicks("Tất cả đối tượng");
  const items = useMemo(() => [all[0], { value: NONE, code: "", name: "Chưa gắn đối tượng" }, ...all.slice(1)], [all]);
  const open = useOpenRow();
  const extra = EXTRA.filter(([k]) => p[k]);
  const q = { account, object: obj, ...Object.fromEntries(extra.map(([k]) => [k, p[k]])) };
  const d = useLoad(() => api.get<ObjBook[]>("/reports/debt-detail", { ...q, from: range.from, to: range.to }), [JSON.stringify(q), range.from, range.to]);
  const curs = s32Currencies(d.data ?? []);
  const cur = curs.includes(p.currency ?? "") ? p.currency! : "";
  const { minorOf } = useCurrencies();
  const rows: S31Line[] = cur ? s32Lines(d.data ?? [], cur, taxOf) : s31Lines(d.data ?? [], taxOf);
  const z = (n: number | null) => (n === null ? "" : moneyZ(n));
  const f = (n: number | null) => (n ? minorText(n, minorOf(cur)) : "");
  const x = (r: S31Line) => r as S32Line;
  const form = cur ? "S32-DN" : "S31-DN";
  const strong = (r: S31Line) => r.kind !== "line";
  const cols: Col<S31Line>[] = [
    { key: "d", title: "Ngày ghi sổ", width: 95, render: (r) => (r.date ? dmy(r.date) : "") },
    { key: "v", title: "Số hiệu chứng từ", width: 125, render: (r) => vnoCell(r), text: (r) => r.voucher },
    { key: "n", title: "Ngày chứng từ", width: 95, render: (r) => (r.docDate ? dmy(r.docDate) : "") },
    { key: "m", title: "Diễn giải", render: (r) => (strong(r) ? <b>{r.memo}</b> : r.memo) },
    { key: "c", title: "TK đối ứng", width: 80, render: (r) => r.contra },
    { key: "dr", title: "Phát sinh Nợ", width: 125, align: "right", render: (r) => z(r.debit) },
    { key: "cr", title: "Phát sinh Có", width: 125, align: "right", render: (r) => z(r.credit) },
    { key: "bd", title: "Số dư Nợ", width: 125, align: "right", render: (r) => z(r.balD) },
    { key: "bc", title: "Số dư Có", width: 125, align: "right", render: (r) => z(r.balC) },
  ];
  if (cur) {
    const fcCols: [string, string, (r: S32Line) => number | null, string][] = [
      ["fdr", `Nợ ${cur}`, (r) => r.fcDebit, "dr"], ["fcr", `Có ${cur}`, (r) => r.fcCredit, "cr"],
      ["fbd", `Dư Nợ ${cur}`, (r) => r.fcBalD, "bd"], ["fbc", `Dư Có ${cur}`, (r) => r.fcBalC, "bc"],
    ];
    for (const [key, name, get, before] of fcCols) cols.splice(cols.findIndex((c) => c.key === before), 0, { key, title: name, width: 105, align: "right", render: (r) => f(get(x(r))) });
    cols.splice(cols.findIndex((c) => c.key === "fdr"), 0, { key: "rate", title: "Tỷ giá", width: 80, align: "right", render: (r) => rateText(x(r).rate) });
  }
  const title = `SỔ CHI TIẾT THANH TOÁN VỚI ${(DEBT_ACC[account] ?? "").toUpperCase()}${cur ? " BẰNG NGOẠI TỆ" : ""}`;
  const sub = `${period(range)}. Tài khoản: ${account}${cur ? `. Loại tiền: ${cur}` : ""}${extra.map(([k, l]) => `. ${l}: ${p[k]}`).join("")}`;
  const excel = async () => {
    const head = [{ label: "Ngày ghi sổ" }, { label: "Số hiệu chứng từ" }, { label: "Ngày chứng từ" }, { label: "Diễn giải", width: 40 }, { label: "TK đối ứng" }];
    const nums = (labels: string[]) => labels.map((label) => ({ label, numeric: true }));
    const amounts = cur
      ? nums(["Tỷ giá", `Nợ ${cur}`, "Phát sinh Nợ", `Có ${cur}`, "Phát sinh Có", `Dư Nợ ${cur}`, "Số dư Nợ", `Dư Có ${cur}`, "Số dư Có"])
      : nums(["Phát sinh Nợ", "Phát sinh Có", "Số dư Nợ", "Số dư Có"]);
    const cells = (r: S31Line) => (cur
      ? [rateText(x(r).rate), f(x(r).fcDebit), z(r.debit), f(x(r).fcCredit), z(r.credit), f(x(r).fcBalD), z(r.balD), f(x(r).fcBalC), z(r.balC)]
      : [z(r.debit), z(r.credit), z(r.balD), z(r.balC)]);
    await exportTable({ title, period: sub, form, columns: [...head, ...amounts],
      rows: rows.map((r) => ({ cells: [r.date ? dmy(r.date) : "", r.voucher, r.docDate ? dmy(r.docDate) : "", r.memo, r.contra, ...cells(r)], strong: strong(r) })) }, `${form.slice(0, 3)}-${account}-${range.to}.xlsx`);
  };
  return (
    <ReportFrame title={title} form={form} sub={sub} signDate={range.to} excel={excel}
      tools={<><select aria-label="Tài khoản công nợ" value={account} onChange={(e) => setAccount(e.target.value)}><option value="131">131 Phải thu của khách hàng</option><option value="331">331 Phải trả cho người bán</option></select>
        <Picker items={items} value={obj} onChange={setObj} width={240} placeholder="Tất cả đối tượng" /><RangeBar value={range} onChange={setRange} />
        {curs.length > 0 && <select aria-label="Loại tiền của sổ" value={cur} onChange={(e) => setP({ currency: e.target.value })}><option value="">Đồng (S31-DN)</option>{curs.map((c) => <option key={c} value={c}>{c} (S32-DN)</option>)}</select>}</>}>
      {d.error && <div className="alert err">{d.error}</div>}
      {d.data && !d.loading && !rows.some((r) => r.kind === "line") && <EmptyPeriod range={range} watch={JSON.stringify(q)} onYear={setRange} count={async (r) => (await api.peek<ObjBook[]>("/reports/debt-detail", { ...q, from: r.from, to: r.to })).reduce((n, b) => n + b.rows.length, 0)} />}
      {extra.length > 0 && <div className="alert info noprint" role="status">Chỉ xem {extra.map(([k, l]) => `${l.toLowerCase()} ${p[k]}`).join(", ")}. <button type="button" className="btn small" onClick={() => setP(Object.fromEntries(EXTRA.map(([k]) => [k, ""])))}>Xem đủ công nợ</button></div>}
      {(d.data ?? []).some((b) => !b.object_code) && <div className="alert warn noprint" role="status">TK {account} có số chưa gắn đối tượng, xếp ở cuối sổ. Bấm số chứng từ để mở và bổ sung đối tượng.</div>}
      {!d.loading && d.data && !cur && <DrillCheck p={p} value={d.data.reduce((n, b) => n + b.closing, 0)} />}
      <DataTable cols={cols} rows={rows} rowKey={(r) => r.key} onOpen={(r) => void open({ voucher_no: r.voucher_no ?? null, voucher_id: r.voucher_id, voucher_type: r.voucher_type })} canOpen={(r) => !!r.voucher_no} rowClass={(r) => (strong(r) ? "lvl1" : "")} loading={d.loading} empty="Không có số dư hay phát sinh công nợ trong kỳ." />
    </ReportFrame>
  );
}

export function reconcileSentence(account: string, closing: number): string {
  if (closing === 0) return "hai bên không còn công nợ";
  void account;
  return closing > 0 ? "quý đơn vị còn nợ chúng tôi" : "chúng tôi còn nợ quý đơn vị";
}

export function ReconcileView({ account: initial = "131" }: { account?: string }) {
  const { company } = useApp();
  const [p, setP] = useReportParams(`recon-${initial}`);
  const account = DEBT_ACC[p.account] ? p.account : initial;
  const setAccount = (v: string) => setP({ account: v });
  const obj = p.object ?? "";
  const setObj = (v: string) => setP({ object: v });
  const range = rangeFrom(p, initRange("quarter"));
  const setRange = (r: Range) => setP(rangeParams(r));
  const open = useOpenRow();
  const { items, objects } = useObjectPicks("Chọn đối tượng");
  const o = objects.find((x) => x.code === obj);
  const d = useLoad(() => (obj ? api.get<ObjBook[]>("/reports/debt-detail", { account, object: obj, from: range.from, to: range.to }) : Promise.resolve([])), [account, obj, range.from, range.to]);
  const book: ObjBook | null = obj ? (d.data?.find((b) => b.object_code === obj) ?? { object_code: obj, object_name: o?.name ?? "", opening: 0, closing: 0, rows: [] }) : null;
  const shown = book ? s31Lines([book], () => "").filter((r) => r.kind !== "head") : [];
  const z = (n: number | null) => (n === null ? "" : moneyZ(n));
  const strong = (r: S31Line) => r.kind !== "line";
  const cols: Col<S31Line>[] = [
    { key: "d", title: "Ngày", width: 95, render: (r) => (r.date ? dmy(r.date) : "") },
    { key: "v", title: "Số chứng từ", width: 125, render: (r) => vnoCell(r), text: (r) => r.voucher },
    { key: "m", title: "Diễn giải", render: (r) => (strong(r) ? <b>{r.memo}</b> : r.memo) },
    { key: "dr", title: "Phát sinh Nợ", width: 125, align: "right", render: (r) => z(r.debit) },
    { key: "cr", title: "Phát sinh Có", width: 125, align: "right", render: (r) => z(r.credit) },
    { key: "bd", title: "Số dư Nợ", width: 125, align: "right", render: (r) => z(r.balD) },
    { key: "bc", title: "Số dư Có", width: 125, align: "right", render: (r) => z(r.balC) },
  ];
  const owed = book ? Math.abs(book.closing) : 0;
  const notes = book ? [
    `Căn cứ sổ kế toán của ${company} đến ngày ${dmy(range.to)}, số dư tài khoản ${account} với ${book.object_name || obj}${o?.tax_code ? ` (mã số thuế ${o.tax_code})` : ""} là ${money(owed)} đồng: ${reconcileSentence(account, book.closing)}.`,
    "Đề nghị quý đơn vị đối chiếu và xác nhận số liệu trên. Nếu có chênh lệch, xin ghi rõ nội dung và gửi lại cho chúng tôi.",
  ] : [];
  const excel = async () => {
    if (!book) return;
    await exportTable({ title: "BIÊN BẢN ĐỐI CHIẾU VÀ XÁC NHẬN CÔNG NỢ", period: `${period(range)}. Đối tượng: ${book.object_code} ${book.object_name}. Tài khoản ${account}`, columns: [{ label: "Ngày" }, { label: "Số chứng từ" }, { label: "Diễn giải", width: 40 }, { label: "Phát sinh Nợ", numeric: true }, { label: "Phát sinh Có", numeric: true }, { label: "Số dư Nợ", numeric: true }, { label: "Số dư Có", numeric: true }],
      rows: shown.map((r) => ({ cells: [r.date ? dmy(r.date) : "", r.voucher, r.memo, z(r.debit), z(r.credit), z(r.balD), z(r.balC)], strong: strong(r) })), notes }, `doi-chieu-cong-no-${obj}-${range.to}.xlsx`);
  };
  return (
    <ReportFrame title="BIÊN BẢN ĐỐI CHIẾU VÀ XÁC NHẬN CÔNG NỢ" sign={false} sub={book ? `${period(range)}. Đối tượng: ${book.object_code} ${book.object_name}${o?.address ? `, ${o.address}` : ""}. Tài khoản ${account}` : period(range)} excel={excel}
      tools={<><select aria-label="Tài khoản công nợ" value={account} onChange={(e) => setAccount(e.target.value)}><option value="131">131 Phải thu của khách hàng</option><option value="331">331 Phải trả cho người bán</option></select>
        <Picker items={items.slice(1)} value={obj} onChange={setObj} width={260} placeholder="Chọn đối tượng" /><RangeBar value={range} onChange={setRange} /></>}>
      {d.error && <div className="alert err">{d.error}</div>}
      <DataTable cols={cols} rows={shown} rowKey={(r) => r.key} onOpen={(r) => void open({ voucher_no: r.voucher_no ?? null, voucher_id: r.voucher_id, voucher_type: r.voucher_type })} canOpen={(r) => !!r.voucher_no} rowClass={(r) => (strong(r) ? "lvl1" : "")} loading={d.loading} empty={obj ? "Không có số dư hay phát sinh với đối tượng này." : "Chọn tài khoản và đối tượng để lập biên bản."} />
      {book && <div className="reportfoot">
        {notes.map((n) => <p key={n}>{n}</p>)}
        <p>Xác nhận của quý đơn vị: ☐ Đồng ý số dư trên. ☐ Không đồng ý, số dư theo sổ của quý đơn vị là: ................................ đồng.</p>
        <div className="signblock" style={{ display: "flex", justifyContent: "space-around", marginTop: 16, textAlign: "center" }}>
          <div><b>ĐẠI DIỆN {(book.object_name || obj).toUpperCase()}</b><div className="muted small">(Ký, ghi rõ họ tên, đóng dấu)</div></div>
          <div><b>ĐẠI DIỆN {company.toUpperCase()}</b><div className="muted small">(Ký, ghi rõ họ tên, đóng dấu)</div></div>
        </div>
      </div>}
    </ReportFrame>
  );
}
