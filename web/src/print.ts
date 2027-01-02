import { money } from "./format";

const D = ["không", "một", "hai", "ba", "bốn", "năm", "sáu", "bảy", "tám", "chín"];

function read3(n: number, full: boolean): string {
  const h = Math.floor(n / 100), t = Math.floor((n % 100) / 10), u = n % 10;
  const p: string[] = [];
  if (full || h > 0) p.push(`${D[h]} trăm`);
  if (t === 0 && u > 0 && (full || h > 0)) p.push("linh");
  if (t === 1) p.push("mười");
  else if (t > 1) p.push(`${D[t]} mươi`);
  if (u > 0) p.push(u === 1 && t > 1 ? "mốt" : u === 5 && t >= 1 ? "lăm" : D[u]);
  return p.join(" ");
}

export function docSo(amount: number, unit = "đồng"): string {
  let n = Math.round(Math.abs(amount));
  if (n === 0) return `Không ${unit}`;
  const g: number[] = [];
  while (n > 0) { g.push(n % 1000); n = Math.floor(n / 1000); }
  const words: string[] = [];
  for (let i = g.length - 1; i >= 0; i--) {
    if (g[i] === 0) continue;
    const name = [["", "nghìn", "triệu"][i % 3], ...Array<string>(Math.floor(i / 3)).fill("tỷ")].filter(Boolean).join(" ");
    words.push(read3(g[i], i < g.length - 1) + (name ? ` ${name}` : ""));
  }
  const s = (amount < 0 ? "âm " : "") + words.join(" ") + ` ${unit}` + (Math.round(Math.abs(amount)) % 1000 === 0 ? " chẵn" : "");
  return s.charAt(0).toUpperCase() + s.slice(1);
}

export const esc = (s: string | null | undefined) => (s ?? "").replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]!);

export interface PrintUnit { name: string; address: string; tax_code: string; chief?: string; director?: string; director_title?: string; cashier?: string; storekeeper?: string }
export interface PrintVoucher {
  type: string; no: string; date: string; memo: string;
  person?: { code?: string; name: string; address: string } | null;
  lines: { debit: string; credit: string; amount: number; memo: string }[];
}

const CSS = `
@page { size: A4; margin: 14mm 14mm; }
body { font-family: "Times New Roman", serif; font-size: 13pt; color: #000; }
.u { display: flex; justify-content: space-between; } .u .f { text-align: center; font-size: 11pt; }
h1 { text-align: center; font-size: 17pt; margin: 14px 0 2px; } .c { text-align: center; } .i { font-style: italic; }
.acc { position: absolute; right: 14mm; top: 46mm; font-size: 12pt; }
.row { margin: 6px 0; } .dot { border-bottom: 1px dotted #000; display: inline-block; min-width: 60%; }
table.l { width: 100%; border-collapse: collapse; margin: 10px 0; font-size: 12pt; } table.l th, table.l td { border: 1px solid #000; padding: 3px 6px; }
td.n { text-align: right; white-space: nowrap; }
.sig { display: grid; text-align: center; margin-top: 14px; } .sig b { display: block; } .sig i { font-size: 11pt; } .sig span { display: block; margin-top: 70px; font-weight: bold; }
`;

export function unitHead(u: PrintUnit, form: string) {
  return `<div class="u"><div><b>${esc(u.name)}</b><br>${esc(u.address)}${u.tax_code ? `<br>MST: ${esc(u.tax_code)}` : ""}</div><div class="f">${form ? `<b>Mẫu số ${form}</b>` : ""}</div></div>`;
}
export function sigs(cols: [string, string, string?][]) {
  return `<div class="sig" style="grid-template-columns:repeat(${cols.length},1fr)">${cols.map(([t, h, n]) => `<div><b>${t}</b><i>${h}</i><span>${esc(n ?? "")}</span></div>`).join("")}</div>`;
}
const uniq = (xs: string[]) => [...new Set(xs.filter(Boolean))];
export const ngay = (iso: string) => { const [y, m, d] = iso.split("-"); return `Ngày ${d} tháng ${m} năm ${y}`; };

export function cashSlipHtml(v: PrintVoucher, u: PrintUnit): string {
  const receipt = v.type === "PT";
  const total = v.lines.reduce((a, l) => a + l.amount, 0);
  const dr = uniq(v.lines.map((l) => l.debit)), cr = uniq(v.lines.map((l) => l.credit));
  const sum = (side: "debit" | "credit", acc: string) => v.lines.filter((l) => l[side] === acc).reduce((a, l) => a + l.amount, 0);
  const accBox = `<div class="acc">Số: ${esc(v.no)}<br>${dr.map((a) => `Nợ ${a}: ${money(sum("debit", a))}`).join("<br>")}<br>${cr.map((a) => `Có ${a}: ${money(sum("credit", a))}`).join("<br>")}</div>`;
  const who = receipt ? "người nộp tiền" : "người nhận tiền";
  return `${unitHead(u, receipt ? "01-TT" : "02-TT")}
<h1>${receipt ? "PHIẾU THU" : "PHIẾU CHI"}</h1><div class="c i">${ngay(v.date)}</div>${accBox}
<div style="margin-top:28px">
<div class="row">Họ và tên ${who}: <span class="dot">${esc(v.person?.name)}</span></div>
<div class="row">Địa chỉ: <span class="dot">${esc(v.person?.address)}</span></div>
<div class="row">Lý do ${receipt ? "nộp" : "chi"}: <span class="dot">${esc(v.memo || v.lines[0]?.memo)}</span></div>
<div class="row">Số tiền: <b>${money(total)} đồng</b></div>
<div class="row">Viết bằng chữ: <span class="dot i">${esc(docSo(total))}</span></div>
<div class="row">Kèm theo: ........ chứng từ gốc.</div></div>
<div class="i" style="text-align:right;margin-top:10px">${ngay(v.date)}</div>
${sigs([[u.director_title || "Giám đốc", "(Ký, họ tên, đóng dấu)", u.director], ["Kế toán trưởng", "(Ký, họ tên)", u.chief], [receipt ? "Người nộp tiền" : "Người nhận tiền", "(Ký, họ tên)"], ["Người lập phiếu", "(Ký, họ tên)"], ["Thủ quỹ", "(Ký, họ tên)", u.cashier]])}
<div class="row" style="margin-top:12px">Đã nhận đủ số tiền (viết bằng chữ): .....................................................................</div>`;
}

const TYPE_TITLE: Record<string, string> = { PKT: "CHỨNG TỪ KẾ TOÁN", BC: "GIẤY BÁO CÓ", BN: "GIẤY BÁO NỢ" };

export function journalSlipHtml(v: PrintVoucher, u: PrintUnit): string {
  const total = v.lines.reduce((a, l) => a + l.amount, 0);
  const rows = v.lines.map((l) => `<tr><td>${esc(l.memo || v.memo)}</td><td class="c">${esc(l.debit)}</td><td class="c">${esc(l.credit)}</td><td class="n">${money(l.amount)}</td></tr>`).join("");
  return `${unitHead(u, "")}
<h1>${TYPE_TITLE[v.type] ?? "CHỨNG TỪ KẾ TOÁN"}</h1><div class="c i">${ngay(v.date)}</div><div class="c">Số: ${esc(v.no)}</div>
${v.person ? `<div class="row">Đối tượng: ${esc(v.person.code ?? "")} ${esc(v.person.name)}${v.person.address ? `, ${esc(v.person.address)}` : ""}</div>` : ""}
<div class="row">Diễn giải: ${esc(v.memo)}</div>
<table class="l"><thead><tr><th>Diễn giải</th><th>TK Nợ</th><th>TK Có</th><th>Số tiền</th></tr></thead><tbody>${rows}
<tr><td colspan="3"><b>Cộng</b></td><td class="n"><b>${money(total)}</b></td></tr></tbody></table>
<div class="row">Số tiền viết bằng chữ: <i>${esc(docSo(total))}</i></div>
<div class="i" style="text-align:right;margin-top:10px">${ngay(v.date)}</div>
${sigs([["Người lập", "(Ký, họ tên)"], ["Kế toán trưởng", "(Ký, họ tên)", u.chief]])}`;
}

export const voucherHtml = (v: PrintVoucher, u: PrintUnit) => (v.type === "PT" || v.type === "PC" ? cashSlipHtml(v, u) : journalSlipHtml(v, u));

export const openPrintWindow = (): Window | null => window.open("", "_blank", "width=900,height=1000");
export function writePrint(w: Window, title: string, body: string) {
  w.document.open();
  w.document.write(`<!doctype html><html lang="vi"><head><meta charset="utf-8"><title>${esc(title)}</title><style>${CSS}</style></head><body>${body}</body></html>`);
  w.document.close();
  const go = () => { w.focus(); w.print(); };
  if (w.document.readyState === "complete") w.setTimeout(go, 0);
  else w.addEventListener("load", go, { once: true });
}
export function printHtml(title: string, body: string): boolean {
  const w = openPrintWindow();
  if (!w) return false;
  writePrint(w, title, body);
  return true;
}

export interface PrintStockSlip {
  kind: "receipt" | "issue" | "transfer"; no: string; date: string; memo: string;
  warehouse: string; toWarehouse?: string; person?: string; counter?: string; inventory?: string;
  ref?: string; attachments?: string;
  department?: string;
  lines: { code: string; name: string; unit: string; qty: string; amount: number | null }[];
}

export function stockSlipHtml(s: PrintStockSlip, u: PrintUnit): string {
  const t = s.kind === "receipt" ? { title: "PHIẾU NHẬP KHO", form: "01-VT", who: "Họ và tên người giao", at: "Nhập tại kho" }
    : s.kind === "issue" ? { title: "PHIẾU XUẤT KHO", form: "02-VT", who: "Họ và tên người nhận hàng", at: "Xuất tại kho" }
    : { title: "PHIẾU CHUYỂN KHO", form: "", who: "Người vận chuyển", at: "Xuất tại kho" };
  const total = s.lines.reduce((a, l) => a + (l.amount ?? 0), 0);
  const priced = s.lines.some((l) => l.amount != null);
  const rows = s.lines.map((l, i) => {
    const q = Number(l.qty);
    const qty = esc(String(l.qty).replace(".", ","));
    const price = l.amount != null && q > 0 ? Math.round(l.amount / q) : null;
    return `<tr><td class="c">${i + 1}</td><td>${esc(l.name)}</td><td class="c">${esc(l.code)}</td><td class="c">${esc(l.unit)}</td><td class="n">${qty}</td><td class="n">${qty}</td><td class="n">${price != null ? money(price) : ""}</td><td class="n">${l.amount != null ? money(l.amount) : ""}</td></tr>`;
  }).join("");
  const acc = s.kind === "receipt" ? `Nợ ${esc(s.inventory ?? "")}<br>Có ${esc(s.counter ?? "")}` : s.kind === "issue" ? `Nợ ${esc(s.counter ?? "")}<br>Có ${esc(s.inventory ?? "")}` : "";
  const signers: [string, string, string?][] = s.kind === "receipt"
    ? [["Người lập phiếu", "(Ký, họ tên)"], ["Người giao hàng", "(Ký, họ tên)"], ["Thủ kho", "(Ký, họ tên)", u.storekeeper], ["Kế toán trưởng", "(Ký, họ tên)", u.chief]]
    : [["Người lập phiếu", "(Ký, họ tên)"], ["Người nhận hàng", "(Ký, họ tên)"], ["Thủ kho", "(Ký, họ tên)", u.storekeeper], ["Kế toán trưởng", "(Ký, họ tên)", u.chief], [u.director_title || "Giám đốc", "(Ký, họ tên)", u.director]];
  return `${unitHead(u, t.form)}
<h1>${t.title}</h1><div class="c i">${ngay(s.date)}</div><div class="c">Số: ${esc(s.no)}</div>${acc ? `<div class="acc">${acc}</div>` : ""}
<div style="margin-top:20px">
<div class="row">${t.who}: <span class="dot">${esc(s.person)}</span></div>
${s.department ? `<div class="row">${s.kind === "issue" ? "Địa chỉ (bộ phận)" : "Bộ phận, địa chỉ"}: ${esc(s.department)}</div>` : ""}
${s.ref ? `<div class="row">Theo ${esc(s.ref)}</div>` : ""}
<div class="row">Lý do: <span class="dot">${esc(s.memo)}</span></div>
<div class="row">${t.at}: ${esc(s.warehouse)}${s.toWarehouse ? `. Nhập tại kho: ${esc(s.toWarehouse)}` : ""}</div></div>
<table class="l"><thead><tr><th rowspan="2">STT</th><th rowspan="2">Tên, nhãn hiệu, quy cách vật tư, hàng hóa</th><th rowspan="2">Mã số</th><th rowspan="2">Đơn vị tính</th><th colspan="2">Số lượng</th><th rowspan="2">Đơn giá</th><th rowspan="2">Thành tiền</th></tr>
<tr><th>Theo chứng từ</th><th>Thực ${s.kind === "receipt" ? "nhập" : "xuất"}</th></tr></thead><tbody>${rows}
<tr><td></td><td><b>Cộng</b></td><td></td><td></td><td></td><td></td><td></td><td class="n"><b>${priced ? money(total) : ""}</b></td></tr></tbody></table>
${priced ? `<div class="row">Tổng số tiền (viết bằng chữ): <i>${esc(docSo(total))}</i></div>` : `<div class="row i">Giá xuất kho được tính khi chạy tính giá cuối kỳ.</div>`}
<div class="row">Số chứng từ gốc kèm theo: ${s.attachments ? esc(s.attachments) : "........"}</div>
<div class="i" style="text-align:right;margin-top:10px">${ngay(s.date)}</div>
${sigs(signers)}`;
}
