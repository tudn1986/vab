import { dmy, money } from "./format";
import { esc, ngay, sigs, stockSlipHtml, unitHead, writePrint, type PrintUnit } from "./print";
import { SLIP_TITLE, type StockCount, type StockDocView } from "./stockdoc";

const q = (s: string | number | null | undefined) => (s === null || s === undefined || s === "" || Number(s) === 0 ? "" : String(s).replace(".", ","));
interface Cat { warehouses: { code: string; name: string }[] }

export function docViewHtml(v: StockDocView, cat: Cat, u: PrintUnit): string {
  const wh = (c: string) => { const w = cat.warehouses.find((x) => x.code === c); return w ? `${w.code} ${w.name}` : c; };
  const i = v.input;
  const ref = i?.ref_no ? `chứng từ số ${i.ref_no}${i.ref_date ? ` ngày ${dmy(i.ref_date)}` : ""}` : "";
  return stockSlipHtml({
    kind: v.kind, no: v.doc_no, date: v.date, memo: v.memo || v.reason_name, warehouse: wh(v.warehouse), toWarehouse: v.kind === "transfer" ? wh(v.to_warehouse) : undefined,
    person: v.person || v.object_name, department: i?.department, counter: v.contra_accounts, inventory: v.inventory_accounts, ref, attachments: i?.attachments,
    lines: v.detail.map((l) => ({ code: l.item, name: l.item_name + (l.lot_no ? ` (lô ${l.lot_no}${l.expiry ? `, HSD ${dmy(l.expiry)}` : ""})` : ""), unit: l.unit, qty: l.qty, amount: l.amount })),
  }, u);
}
export const printDocView = (w: Window, v: StockDocView, cat: Cat, u: PrintUnit) => writePrint(w, `Phiếu ${SLIP_TITLE[v.kind].toLowerCase()} ${v.doc_no}`, docViewHtml(v, cat, u));
export const printDocViews = (w: Window, vs: StockDocView[], cat: Cat, u: PrintUnit) =>
  writePrint(w, "Phiếu kho", vs.map((v, i) => `<section style="position:relative;${i ? "break-before:page;" : ""}">${docViewHtml(v, cat, u)}</section>`).join(""));

export function countHtml(c: StockCount, u: PrintUnit): string {
  let book = 0, real = 0, over = 0, less = 0;
  const rows = c.lines.map((l, i) => {
    const b = Number(l.book_qty) || 0, n = Number(l.counted_qty) || 0, d = Number(l.diff_qty) || 0;
    const price = b > 0 ? Math.round(l.book_amount / b) : null;
    const realAmt = l.book_amount + l.diff_amount;
    book += l.book_amount; real += realAmt; if (d > 0) over += l.diff_amount; else less += -l.diff_amount;
    const good = Math.round((n - (Number(l.poor_qty) || 0) - (Number(l.lost_qty) || 0)) * 1e4) / 1e4;
    return `<tr><td class="c">${i + 1}</td><td>${esc(l.item_name)}</td><td class="c">${esc(l.item)}</td><td class="c">${esc(l.unit)}</td><td class="n">${price !== null ? money(price) : ""}</td>`
      + `<td class="n">${q(l.book_qty)}</td><td class="n">${money(l.book_amount)}</td><td class="n">${q(l.counted_qty)}</td><td class="n">${money(realAmt)}</td>`
      + `<td class="n">${d > 0 ? q(l.diff_qty) : ""}</td><td class="n">${d > 0 ? money(l.diff_amount) : ""}</td><td class="n">${d < 0 ? q(String(-d)) : ""}</td><td class="n">${d < 0 ? money(-l.diff_amount) : ""}</td>`
      + `<td class="n">${q(good)}</td><td class="n">${q(l.poor_qty)}</td><td class="n">${q(l.lost_qty)}</td></tr>`;
  }).join("");
  const mem = c.members.length ? c.members.map((m, i) => `<div class="row">${i + 1}. Ông/Bà: ${esc(m.name)}${m.title ? `. Chức vụ: ${esc(m.title)}` : ""}${m.role ? `. ${esc(m.role)}` : ""}</div>`).join("") : `<div class="row">Ông/Bà: ........................ Chức vụ: ........................</div>`;
  return `<style>@page { size: A4 landscape; margin: 10mm; } table.l { font-size: 10.5pt; }</style>${unitHead(u, "05-VT")}
<h1>BIÊN BẢN KIỂM KÊ VẬT TƯ, CÔNG CỤ, SẢN PHẨM, HÀNG HÓA</h1><div class="c i">${ngay(c.date)}</div><div class="c">Số: ${esc(c.doc_no)}</div>
<div class="row">Kho kiểm kê: ${esc(c.warehouse)} ${esc(c.warehouse_name)}${c.purpose ? `. Mục đích: ${esc(c.purpose)}` : ""}</div>
<div class="row"><b>Ban kiểm kê gồm:</b></div>${mem}
<div class="row">Đã kiểm kê kho có những mặt hàng dưới đây:</div>
<table class="l"><thead><tr><th rowspan="3">STT</th><th rowspan="3">Tên, nhãn hiệu, quy cách</th><th rowspan="3">Mã số</th><th rowspan="3">ĐVT</th><th rowspan="3">Đơn giá</th><th colspan="2" rowspan="2">Theo sổ kế toán</th><th colspan="2" rowspan="2">Theo kiểm kê</th><th colspan="4">Chênh lệch</th><th colspan="3" rowspan="2">Phẩm chất</th></tr>
<tr><th colspan="2">Thừa</th><th colspan="2">Thiếu</th></tr>
<tr><th>SL</th><th>TT</th><th>SL</th><th>TT</th><th>SL</th><th>TT</th><th>SL</th><th>TT</th><th>Còn tốt 100%</th><th>Kém phẩm chất</th><th>Mất phẩm chất</th></tr></thead><tbody>${rows}
<tr><td></td><td><b>Cộng</b></td><td></td><td></td><td></td><td></td><td class="n"><b>${money(book)}</b></td><td></td><td class="n"><b>${money(real)}</b></td><td></td><td class="n"><b>${money(over)}</b></td><td></td><td class="n"><b>${money(less)}</b></td><td></td><td></td><td></td></tr></tbody></table>
<div class="row">Ý kiến, kết luận: ${esc(c.conclusion) || "................................................................................"}</div>
<div class="i" style="text-align:right;margin-top:10px">${ngay(c.date)}</div>
${sigs([[u.director_title || "Giám đốc", "(Ý kiến giải quyết số chênh lệch, ký, họ tên)", u.director], ["Kế toán trưởng", "(Ký, họ tên)", u.chief], ["Thủ kho", "(Ký, họ tên)", u.storekeeper], ["Trưởng ban kiểm kê", "(Ký, họ tên)", c.members.find((m) => /trưởng/i.test(m.role))?.name]])}`;
}

export interface CardRow { date: string; noIn: string; noOut: string; memo: string; qin: number; qout: number; bal: number }
export interface CardPrint { item: string; name: string; unit: string; warehouse: string; from: string; to: string; opening: number; rows: CardRow[] }
export function cardHtml(c: CardPrint, u: PrintUnit): string {
  const n = (x: number) => (x ? q(String(Math.round(x * 1e4) / 1e4)) : "");
  const sum = c.rows.reduce((a, r) => ({ i: a.i + r.qin, o: a.o + r.qout }), { i: 0, o: 0 });
  const close = c.opening + sum.i - sum.o;
  const body = c.rows.map((r, i) => `<tr><td class="c">${i + 1}</td><td class="c">${dmy(r.date)}</td><td>${esc(r.noIn)}</td><td>${esc(r.noOut)}</td><td>${esc(r.memo)}</td><td class="c">${dmy(r.date)}</td><td class="n">${n(r.qin)}</td><td class="n">${n(r.qout)}</td><td class="n">${n(r.bal) || "0"}</td><td></td></tr>`).join("");
  return `${unitHead(u, "S12-DN")}
<h1>THẺ KHO (SỔ KHO)</h1><div class="c i">Từ ngày ${dmy(c.from)} đến ngày ${dmy(c.to)}</div>
<div class="row">Tên, nhãn hiệu, quy cách vật tư: <b>${esc(c.name)}</b></div><div class="row">Đơn vị tính: ${esc(c.unit)}. Mã số: ${esc(c.item)}. Kho: ${esc(c.warehouse)}</div>
<table class="l"><thead><tr><th rowspan="2">STT</th><th rowspan="2">Ngày, tháng</th><th colspan="2">Số hiệu chứng từ</th><th rowspan="2">Diễn giải</th><th rowspan="2">Ngày nhập, xuất</th><th colspan="3">Số lượng</th><th rowspan="2">Ký xác nhận của kế toán</th></tr>
<tr><th>Nhập</th><th>Xuất</th><th>Nhập</th><th>Xuất</th><th>Tồn</th></tr></thead><tbody>
<tr><td></td><td></td><td></td><td></td><td><b>Tồn đầu kỳ</b></td><td></td><td></td><td></td><td class="n"><b>${n(c.opening) || "0"}</b></td><td></td></tr>${body}
<tr><td></td><td></td><td></td><td></td><td><b>Cộng</b></td><td></td><td class="n"><b>${n(sum.i)}</b></td><td class="n"><b>${n(sum.o)}</b></td><td class="n"><b>${n(close) || "0"}</b></td><td></td></tr></tbody></table>
${sigs([["Thủ kho", "(Ký, họ tên)", u.storekeeper], ["Kế toán trưởng", "(Ký, họ tên)", u.chief], [u.director_title || "Giám đốc", "(Ký, họ tên, đóng dấu)", u.director]])}`;
}
