import { money } from "./format";
import { docSo, esc, type PrintUnit } from "./print";

export interface UncParty { name: string; number: string; bank: string; branch: string; address?: string; tax_code?: string }
export interface PrintUnc { no: string; date: string; amount: number; memo: string; payer: UncParty; payee: UncParty }

const ngay = (iso: string) => { const [y, m, d] = iso.split("-"); return `Ngày ${d} tháng ${m} năm ${y}`; };

export function uncHtml(p: PrintUnc, u: PrintUnit): string {
  const party = (title: string, x: UncParty) => `
<tr><td class="lb">${title}</td><td colspan="3"><b>${esc(x.name)}</b>${x.tax_code ? ` &nbsp; MST: ${esc(x.tax_code)}` : ""}</td></tr>
${x.address ? `<tr><td class="lb">Địa chỉ</td><td colspan="3">${esc(x.address)}</td></tr>` : ""}
<tr><td class="lb">Số tài khoản</td><td>${esc(x.number) || "................................"}</td><td class="lb">Tại ngân hàng</td><td>${esc([x.bank, x.branch].filter(Boolean).join(", ")) || "................................"}</td></tr>`;
  const one = (copy: string) => `
<div class="unc">
<div class="u"><div><b>${esc(u.name)}</b></div><div class="f"><i>${copy}</i></div></div>
<h1>ỦY NHIỆM CHI</h1><div class="c">Số: ${esc(p.no)} &nbsp; ${ngay(p.date)}</div>
<table class="l unc-t">${party("Đơn vị trả tiền", p.payer)}${party("Đơn vị nhận tiền", p.payee)}
<tr><td class="lb">Số tiền bằng số</td><td colspan="3"><b>${money(p.amount)} đồng</b></td></tr>
<tr><td class="lb">Số tiền bằng chữ</td><td colspan="3"><i>${esc(docSo(p.amount))}</i></td></tr>
<tr><td class="lb">Nội dung thanh toán</td><td colspan="3">${esc(p.memo)}</td></tr></table>
<div class="sig" style="grid-template-columns:repeat(4,1fr)"><div><b>Kế toán trưởng</b><i>(Ký, họ tên)</i><span>${esc(u.chief ?? "")}</span></div><div><b>${esc(u.director_title || "Chủ tài khoản")}</b><i>(Ký, họ tên, đóng dấu)</i><span>${esc(u.director ?? "")}</span></div><div><b>Ngân hàng bên trả</b><i>Ngày ghi sổ ......</i></div><div><b>Ngân hàng bên nhận</b><i>Ngày ghi sổ ......</i></div></div>
</div>`;
  return `<style>.unc{min-height:128mm;border-bottom:1px dashed #000;margin-bottom:6mm}.unc .sig span{margin-top:42px}td.lb{width:22%;white-space:nowrap}</style>${one("Liên 1: lưu tại đơn vị")}${one("Liên 2: gửi ngân hàng")}`;
}

export function payerBank<T extends { gl_account: string; active: boolean }>(banks: T[], credit: string): T | undefined {
  return banks.find((b) => b.active && b.gl_account === credit) ?? banks.find((b) => b.active && credit.startsWith(b.gl_account));
}
