import { api } from "../../api";
import { askConfirm } from "../../components/Ask";
import { exportTable } from "../../components/Export";
import { buildHash } from "../../drill";
import { dmy, minorText, moneyZ, rateText } from "../../format";
import { esc, printHtml, sigs, unitHead, type PrintUnit } from "../../print";
import type { Me } from "../../types";
import { effectiveGrant } from "../Admin";

export interface RateRow {
  currency: string; account_code: string | null; bank_name: string | null; picked: boolean; manual: boolean; kind: string;
  buy: string | null; sell: string | null; rate: string | null; source: string; carried_from: string | null;
  nearest_date: string | null; nearest_rate: string | null;
}
export interface Line {
  account_code: string; account_name: string; object_code: string | null; object_name: string | null; bank_name: string | null;
  currency: string; minor_units: number; item_class: string; handling: string; fc_net: number; fc_excluded: number;
  conv_before: number; book_rate: string | null; rate: string | null; rate_source: string; rate_date: string | null;
  conv_after: number; diff: number; skipped_diff: number; selected: boolean; selectable: boolean; exclusion_invalid: boolean;
}
export interface Totals { gain: number; loss: number; net: number; selected: number; selectable: number; skipped: number; skipped_diff: number; need_rate: string[] }
export interface DocRef { id: string; doc_no: string; reval_date: string }
export interface Plan {
  date: string; mode: string; rates: RateRow[]; lines: Line[]; totals: Totals; plan_hash: string; can_post: boolean;
  block_reason: string | null; block_message: string | null; blocking_doc: DocRef | null; same_day: DocRef[]; mid_period: boolean;
  rate_conflicts?: { currency: string; account_code: string | null; rate: string; doc_no: string }[];
}
export interface FxDoc {
  id: string; doc_no: string; reval_date: string; memo: string; status: string; version: number; skip_reason: string; legacy: boolean;
  plan: Plan; entry_no: number | null;
  entry_lines: { account_code: string; object_code: string | null; debit: boolean; amount: number; memo: string }[];
  history: { at: string; user: string; action: string; detail: string }[];
  changed_after: boolean; can_unpost: boolean; unpost_block: string | null;
}
export interface DocRow {
  id: string; doc_no: string; reval_date: string; memo: string; status: string; currencies: string[]; selected: number;
  selectable: number; gain: number; loss: number; net: number; entry_no: number | null; version: number; legacy: boolean; missing_rate: boolean;
}
export interface DocList { rows: DocRow[]; all: number; draft: number; unposted: number; posted: number; posted_gain: number; posted_loss: number; mode: string; foreign_enabled: boolean }
export interface StateView {
  date: string; state: "none" | "need_rate" | "changed" | "pending" | "partial" | "done"; message: string; missing_rates: string[];
  pending: number; gain: number; loss: number; can_post: boolean; block_reason: string | null; doc: DocRef | null;
}

export const STATUS: Record<string, string> = { draft: "Nháp", unposted: "Bỏ ghi", posted: "Đã ghi sổ" };
export const CLASS: Record<string, string> = { cash: "Tiền", receivable: "Phải thu", payable: "Phải trả và vay" };
export const HANDLING: Record<string, string> = {
  adjust: "Đánh giá lại", match: "Đã khớp tỷ giá", residue: "Xử lý số lẻ (hết nguyên tệ)", advance: "Ứng trước, không đánh giá lại",
  excluded: "Có phần không đánh giá lại", skipped: "Không chọn", need_rate: "Thiếu tỷ giá",
};
export const modeText = (m: string) => (m === "direct" ? "Ghi gộp: lãi vào 515, lỗ vào 635" : "Bù trừ lãi, lỗ rồi ghi số thuần vào 515 hoặc 635");
export const netText = (n: number) => (n > 0 ? `lãi ${moneyZ(n)}` : n < 0 ? `lỗ ${moneyZ(-n)}` : "0");
export const signed = (n: number) => (n > 0 ? `+${moneyZ(n)}` : moneyZ(n));

export const itemKey = (l: { account_code: string; object_code: string | null; currency: string }) => `${l.account_code}|${l.object_code ?? ""}|${l.currency}`;
export const rateKey = (r: { currency: string; account_code: string | null }) => `${r.currency}|${r.account_code ?? ""}`;
export const parseItemKey = (k: string) => { const [account_code, object_code, currency] = k.split("|"); return { account_code, object_code: object_code || null, currency }; };

export const groupOfLine = (l: Line) => (l.handling === "advance" ? "advance" : l.item_class);

export const RIGHT = { view: 1, create: 2, edit: 4, del: 8, print: 16, post: 64, unpost: 128 };
export function has(me: Me | null | undefined, bit: number): boolean {
  if (!me || me.is_admin || !me.grants) return true;
  return (effectiveGrant(Object.fromEntries(me.grants.map((g) => [g.function, g.actions])), "fx_revaluation") & bit) !== 0;
}
export const noRight = (what: string) => `Cần quyền Đánh giá lại ngoại tệ: ${what}.`;

export const go = (params: Record<string, string> = {}) => { location.hash = buildHash("general", "fxreval", params); };

export const openTrial = (doc: { id: string; reval_date: string }, code = "B01") => {
  location.hash = buildHash("reports", "fs", { code, from: `${doc.reval_date.slice(0, 4)}-01-01`, to: doc.reval_date, rk: "custom", fx_doc: doc.id });
};

export async function confirmPost(doc: FxDoc): Promise<FxDoc | null> {
  const t = doc.plan.totals;
  const via = doc.plan.mode === "net" && t.net !== 0 ? ` vào TK ${t.net > 0 ? "515" : "635"}` : "";
  const ok = await askConfirm(
    "Ghi sổ đánh giá lại ngoại tệ",
    `Ghi sổ phiếu ${doc.doc_no} ngày ${dmy(doc.reval_date)}: ${t.selected} khoản, lãi ${moneyZ(t.gain)}, lỗ ${moneyZ(t.loss)}, ghi thuần ${netText(t.net)}${via}.` +
      (t.skipped ? ` Không chọn ${t.skipped} khoản, chênh lệch ${signed(t.skipped_diff)}; lý do: ${doc.skip_reason}.` : ""),
    { ok: "Ghi sổ", warnings: doc.plan.same_day.length ? [`Đã có phiếu ghi sổ cùng ngày: ${doc.plan.same_day.map((d) => d.doc_no).join(", ")}. Mỗi phiếu bù trừ lãi, lỗ riêng.`] : undefined },
  );
  if (!ok) return null;
  return api.post<FxDoc>(`/fx-revaluation/docs/${doc.id}/post`, { version: doc.version, plan_hash: doc.plan.plan_hash });
}

const HEAD = ["TK", "Đối tượng, ngân hàng", "Loại tiền", "Số nguyên tệ", "Số trên sổ", "Tỷ giá sổ", "Tỷ giá đánh giá", "Theo tỷ giá mới", "Chênh lệch"];
const NUMERIC = [false, false, false, true, true, true, true, true, true];
const cells = (l: Line) => [
  l.account_code, l.object_name ? `${l.object_code} - ${l.object_name}` : l.bank_name ?? l.account_name, l.currency,
  minorText(l.fc_net, l.minor_units), moneyZ(l.conv_before), rateText(l.book_rate), rateText(l.rate), moneyZ(l.conv_after), moneyZ(l.diff),
];
const draftMark = (d: FxDoc) => (d.status === "posted" ? "" : " (Nháp)");

function statement(d: FxDoc) {
  const chosen = d.plan.lines.filter((l) => l.selected);
  const groups = Object.entries(CLASS).map(([k, label]) => ({ label, lines: chosen.filter((l) => l.item_class === k) })).filter((g) => g.lines.length);
  const skipped = d.plan.lines.filter((l) => l.selectable && !l.selected);
  const rates = d.plan.rates.filter((r) => r.picked && r.rate).map((r) => `${r.currency}${r.account_code ? ` (TK ${r.account_code})` : ""}: ${rateText(r.rate)}${r.source ? ` - ${r.source}` : ""}`);
  return { groups, skipped, rates };
}
const sum = (ls: Line[], f: (l: Line) => number) => ls.reduce((s, l) => s + f(l), 0);

export async function exportStatement(d: FxDoc) {
  const s = statement(d);
  const rows = s.groups.flatMap((g) => [
    { cells: [g.label, "", "", "", "", "", "", "", ""], strong: true },
    ...g.lines.map((l) => ({ cells: cells(l) })),
    { cells: [`Cộng ${g.label.toLowerCase()}`, "", "", "", moneyZ(sum(g.lines, (l) => l.conv_before)), "", "", moneyZ(sum(g.lines, (l) => l.conv_after)), moneyZ(sum(g.lines, (l) => l.diff))], strong: true },
  ]);
  const notes = [
    `Tỷ giá: ${s.rates.join("; ")}`,
    `Lãi ${moneyZ(d.plan.totals.gain)}; lỗ ${moneyZ(d.plan.totals.loss)}; số thuần ${netText(d.plan.totals.net)}.`,
    ...s.skipped.map((l) => `Không đánh giá lại ${l.account_code} ${l.object_code ?? ""} ${l.currency}, chênh lệch ${signed(l.skipped_diff)}; lý do: ${d.skip_reason}`),
  ];
  await exportTable({
    title: `Bảng kê đánh giá lại các khoản mục tiền tệ có gốc ngoại tệ${draftMark(d)}`,
    period: `Số ${d.doc_no}, ngày ${dmy(d.reval_date)}`, form: "Bảng kê",
    columns: HEAD.map((label, i) => ({ label, numeric: NUMERIC[i] })), rows, notes,
  }, `bang-ke-danh-gia-lai-${d.doc_no}.xlsx`);
}

export function statementHtml(d: FxDoc, u: PrintUnit): string {
  const s = statement(d);
  const td = (v: string, i: number) => `<td${NUMERIC[i] ? ' class="n"' : ""}>${esc(v)}</td>`;
  const body = s.groups.map((g) =>
    `<tr><td colspan="9"><b>${g.label}</b></td></tr>` +
    g.lines.map((l) => `<tr>${cells(l).map(td).join("")}</tr>`).join("") +
    `<tr><td colspan="4"><b>Cộng ${g.label.toLowerCase()}</b></td><td class="n"><b>${moneyZ(sum(g.lines, (l) => l.conv_before))}</b></td><td></td><td></td><td class="n"><b>${moneyZ(sum(g.lines, (l) => l.conv_after))}</b></td><td class="n"><b>${moneyZ(sum(g.lines, (l) => l.diff))}</b></td></tr>`).join("");
  const skipped = s.skipped.length
    ? `<div class="row"><b>Khoản không đánh giá lại</b> (lý do: ${esc(d.skip_reason || "chưa ghi")}): ${s.skipped.map((l) => esc(`${l.account_code} ${l.object_code ?? ""} ${l.currency}, chênh lệch ${signed(l.skipped_diff)}`)).join("; ")}</div>`
    : "";
  return `<style>@page { size: A4 landscape; }</style>${unitHead(u, "")}
    <h1>BẢNG KÊ ĐÁNH GIÁ LẠI CÁC KHOẢN MỤC TIỀN TỆ CÓ GỐC NGOẠI TỆ</h1>
    <div class="c i">Số ${esc(d.doc_no)}, ngày ${dmy(d.reval_date)}${draftMark(d)}</div>
    ${d.memo ? `<div class="row">Diễn giải: ${esc(d.memo)}</div>` : ""}
    <div class="row">Tỷ giá: ${esc(s.rates.join("; "))}</div>
    <table class="l"><thead><tr>${HEAD.map((h) => `<th>${h}</th>`).join("")}</tr></thead><tbody>${body}</tbody></table>
    <div class="row">Lãi tỷ giá ${moneyZ(d.plan.totals.gain)} đồng; lỗ tỷ giá ${moneyZ(d.plan.totals.loss)} đồng; số thuần ${netText(d.plan.totals.net)} đồng.</div>
    ${skipped}
    ${sigs([["Người lập", "(Ký, họ tên)"], ["Kế toán trưởng", "(Ký, họ tên)", u.chief]])}`;
}

export function printStatement(d: FxDoc, u: PrintUnit): boolean {
  return printHtml(`Bảng kê đánh giá lại ${d.doc_no}`, statementHtml(d, u));
}
