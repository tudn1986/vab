import type { Cell, SheetRow } from "./xlsxread";

interface Spec { cols: string[]; need: number[]; key?: number[]; date?: number[]; month?: number[]; money?: number[]; qty?: number[]; rate?: number[]; total?: number }
export const IMPORT_SPEC: Record<string, Spec> = {
  objects: { cols: ["Mã", "Tên", "Loại", "Mã số thuế", "Địa chỉ"], need: [0, 1, 2], key: [0] },
  rates: { cols: ["Tiền tệ", "Ngày", "Tỷ giá"], need: [0, 1, 2], key: [0, 1], date: [1], rate: [2] },
  "stock-items": { cols: ["Mã hàng", "Tên", "Đơn vị tính", "Phương pháp", "TK kho", "TK giá vốn"], need: [0, 1, 2], key: [0] },
  "stock-opening": { cols: ["Mã hàng", "Mã kho", "Ngày", "Số lượng", "Giá trị"], need: [0, 1, 2, 3, 4], key: [0, 1], date: [2], qty: [3], money: [4], total: 4 },
  assets: { cols: ["Mã thẻ", "Tên", "Loại", "TK nguyên giá", "TK hao mòn", "TK chi phí", "Nguyên giá", "Giá trị thanh lý", "Số tháng", "Ngày đưa vào sử dụng", "Bắt đầu", "Đã khấu hao", "Ghi chú"], need: [0, 1, 6, 8, 9], key: [0], date: [9], money: [6, 7, 11], total: 6 },
  employees: { cols: ["Mã nhân viên", "Họ tên", "Mã số thuế", "Nhóm chi phí", "Cách tính thuế", "Đóng BHXH", "Đóng BHTN", "Đoàn viên", "Lương thường kỳ", "Lương đóng bảo hiểm", "Ngày bắt đầu", "Ngày nghỉ việc", "Ghi chú", "Mã số BHXH", "Số CCCD"], need: [0, 1], key: [0], date: [10, 11], money: [8, 9] },
  dependents: { cols: ["Mã nhân viên", "Họ tên", "Quan hệ", "Mã số thuế", "Từ tháng", "Đến tháng"], need: [0, 1], month: [4, 5] },
  attendance: { cols: ["Tháng", "Mã nhân viên", "Ngày công chuẩn", "Ngày đi làm", "Ngày nghỉ", "Giờ làm thêm ngày thường", "Giờ làm thêm ngày nghỉ", "Giờ làm thêm ngày lễ", "Giờ làm việc ban đêm", "Thu nhập khác chịu thuế", "Thu nhập khác miễn thuế", "Ghi chú"], need: [0, 1], key: [0, 1], month: [0], rate: [2, 3, 4, 5, 6, 7, 8], money: [9, 10] },
  leaves: { cols: ["Mã nhân viên", "Loại nghỉ", "Từ ngày", "Đến ngày", "Ghi chú"], need: [0, 1, 2, 3], date: [2, 3] },
  vouchers: { cols: ["Loại chứng từ", "Số chứng từ", "Ngày", "Diễn giải", "TK Nợ", "TK Có", "Số tiền", "Mã đối tượng bên Nợ", "Mã đối tượng bên Có", "Diễn giải dòng"], need: [1, 2, 6], date: [2], money: [6], total: 6 },
  "bank-statement": { cols: ["Ngày", "Diễn giải", "Số tham chiếu", "Tiền vào", "Tiền ra"], need: [0], date: [0] },
};

const fold = (s: string) => s.normalize("NFD").replace(/[\u0300-\u036f]/g, "").replace(/đ/gi, "d").toLowerCase().replace(/\s+/g, " ").trim();
const str = (c: Cell | undefined) => (c === undefined ? "" : String(c).trim());

type Shape = { neg: boolean; int: string; frac: string } | { neg: boolean; mark: string; int: string; tail: string };
function splitNumber(raw: string): Shape | null {
  let t = raw.trim(), neg = false;
  const m = /^\((.*)\)$/.exec(t);
  if (m) { neg = true; t = m[1].trim(); } else if (t.startsWith("-")) { neg = true; t = t.slice(1).trim(); }
  t = t.replace(/\s/g, " ");
  if (t.length > 40 || !/^\d+([., ]\d+)*$/.test(t)) return null;
  const parts = t.split(/[., ]/), marks = t.replace(/\d/g, ""), n = parts.length;
  const grouped = (p: string[]) => p[0].length <= 3 && !p[0].startsWith("0") && p.slice(1).every((x) => x.length === 3);
  if (!marks) return { neg, int: t, frac: "" };
  const first = marks[0], last = marks[marks.length - 1];
  if ([...marks].every((x) => x === first)) {
    if (n === 2 && first !== " ") return grouped(parts) ? { neg, mark: first, int: parts[0], tail: parts[1] } : { neg, int: parts[0], frac: parts[1] };
    return grouped(parts) ? { neg, int: parts.join(""), frac: "" } : null;
  }
  const head = parts.slice(0, -1);
  return last !== " " && first !== last && [...marks.slice(0, -1)].every((x) => x === first) && grouped(head) ? { neg, int: head.join(""), frac: parts[n - 1] } : null;
}
const quote = (t: string) => `“${t.length > 40 ? `${t.slice(0, 40)}…` : t}”`;
type NumKind = "money" | "cash" | "qty" | "rate";
type Read = { n: number; grouped?: boolean } | { bad: string } | null;
export function readNumber(c: Cell | undefined, kind: NumKind): Read {
  const t = str(c);
  if (!t) return null;
  const bad = { bad: `không đọc được ${quote(t)}.${kind === "money" ? " Tiền đồng không có phần lẻ." : ""}` };
  if (typeof c === "number") return kind === "money" && !Number.isInteger(c) ? bad : { n: c };
  const s = splitNumber(t);
  if (!s) return bad;
  const sign = s.neg ? -1 : 1;
  if ("mark" in s) {
    if (kind === "rate" || (kind === "qty" && s.mark === ",")) {
      const f = s.tail.replace(/0+$/, "");
      return { bad: `${quote(t)} có thể là ${s.int}${s.tail} hoặc ${s.int}${f ? `,${f}` : ""}. Ghi lại một trong hai cách này, hoặc để ô kiểu số.` };
    }
    return { n: sign * Number(s.int + s.tail), grouped: true };
  }
  const max = { money: 2, cash: 3, qty: 4, rate: 6 }[kind];
  if (s.frac.length > max || (kind === "money" && /[^0]/.test(s.frac))) return bad;
  const n = sign * Number(s.frac ? `${s.int}.${s.frac}` : s.int);
  return kind === "money" && !Number.isSafeInteger(n) ? bad : { n };
}
export function wholeOf(c: Cell | undefined): number | null {
  const r = readNumber(c, "money");
  return r && "n" in r ? r.n : null;
}
const pad = (n: number) => String(n).padStart(2, "0");
export function dateOf(c: Cell | undefined): string | null {
  if (typeof c === "number") return c >= 1 && c < 2958466 ? new Date(Date.UTC(1899, 11, 30) + Math.floor(c) * 86400000).toISOString().slice(0, 10) : null;
  const t = str(c), m = /^(\d{1,2})\/(\d{1,2})\/(\d{4})$/.exec(t) ?? undefined, i = /^(\d{4})-(\d{2})-(\d{2})/.exec(t);
  const [y, mo, d] = m ? [+m[3], +m[2], +m[1]] : i ? [+i[1], +i[2], +i[3]] : [0, 0, 0];
  return y && mo >= 1 && mo <= 12 && d >= 1 && d <= new Date(y, mo, 0).getDate() ? `${y}-${pad(mo)}-${pad(d)}` : null;
}

export interface ImportRow { n: number; cells: string[]; bad: string[] }
export interface ImportCheck {
  head: string[]; rows: ImportRow[]; bad: number;
  total: number | null;
  totals: { name: string; total: number }[];
  vouchers: number | null;
  warn: string[]; num: boolean[];
}
export interface Known { objects?: Set<string>; items?: Set<string>; warehouses?: Set<string>; accounts?: Set<string> }

function objectCols(all: SheetRow[]): { at: number; cols: number[] } {
  for (let i = 0; i < Math.min(10, all.length); i++) {
    const f = all[i].cells.map((c) => fold(str(c))), used = new Set<number>();
    const find = (w: string) => { const j = f.findIndex((c, k) => !used.has(k) && c.includes(w)); if (j >= 0) used.add(j); return j; };
    let tax = find("ma so thue"); if (tax < 0) tax = find("mst");
    const addr = find("dia chi"), kind = find("loai"), name = find("ten"), code = find("ma");
    if (code >= 0 && name >= 0 && kind >= 0) return { at: i, cols: [code, name, kind, tax, addr] };
  }
  return { at: 0, cols: [0, 1, 2, 3, 4] };
}

export function checkImport(kind: string, all: SheetRow[], known: Known, show: (n: number) => string): ImportCheck {
  const s = IMPORT_SPEC[kind];
  const o = kind === "objects" ? objectCols(all) : { at: 0, cols: s.cols.map((_, i) => i) };
  const warn: string[] = [];
  const h = all[o.at]?.cells ?? [];
  if (kind !== "objects") s.cols.forEach((c, i) => {
    const t = str(h[i]);
    if (s.need.includes(i) && !fold(t).includes(fold(c))) warn.push(`Cột ${String.fromCharCode(65 + i)} của tệp là "${t || "trống"}", tệp mẫu là "${c}". VAB đọc theo vị trí cột, hãy đối chiếu với tệp mẫu.`);
  });
  const used = s.cols.map((_, i) => i).filter((i) => o.cols[i] >= 0);
  const seen = new Map<string, number>();
  const docs = new Set<string>();
  let bad = 0;
  const kinds = new Map<number, NumKind>([...(s.money ?? []).map((i) => [i, "money"] as const), ...(s.qty ?? []).map((i) => [i, "qty"] as const), ...(s.rate ?? []).map((i) => [i, "rate"] as const), ...(kind === "bank-statement" ? [3, 4].map((i) => [i, "cash"] as const) : [])]);
  const sums = new Map<number, number>();
  if ((all[all.length - 1]?.n ?? 0) > MAX_ROWS + 1) warn.push("Tệp vượt mức cho phép: tối đa 100.000 dòng dữ liệu. Chia tệp rồi nhập lại.");
  const rows: ImportRow[] = [];
  for (const r of all.slice(o.at + 1)) {
    const cell = (i: number) => r.cells[o.cols[i]];
    if (kind === "objects") {
      const f = r.cells.map((c) => fold(str(c)).replace(/:+$/, "").trim());
      if (f.some((t) => t === "tong" || t === "cong" || t.startsWith("tong cong")) || (!str(cell(1)) && !OBJ_KINDS.has(fold(str(cell(2)))))) continue;
    }
    const e: string[] = [];
    for (const i of s.need) if (!str(cell(i))) e.push(`thiếu ${s.cols[i]}`);
    for (const i of s.date ?? []) if (str(cell(i)) && !dateOf(cell(i))) e.push(`${s.cols[i]} không hợp lệ`);
    const as = new Map<number, string>();
    for (const [i, how] of kinds) {
      const v = readNumber(cell(i), how);
      if (!v) continue;
      if ("bad" in v) { e.push(`${s.cols[i]}: ${v.bad}`); continue; }
      if (how === "money" || how === "cash") sums.set(i, (sums.get(i) ?? 0) + v.n);
      else if (v.grouped) as.set(i, `${str(cell(i))} (hiểu là ${v.n})`);
    }
    const k = s.key?.map((i) => (s.date?.includes(i) ? dateOf(cell(i)) ?? "" : str(cell(i)))).join(" ");
    if (k?.trim()) { const p = seen.get(k); if (p) e.push(`trùng với dòng ${p}`); else seen.set(k, r.n); }
    const c0 = str(cell(0)), c1 = str(cell(1));
    if (kind === "objects") {
      if (c0 && known.objects?.has(c0)) e.push(`mã ${c0} đã có trong dữ liệu`);
      if (str(cell(2)) && !OBJ_KINDS.has(fold(str(cell(2))))) e.push(`loại "${str(cell(2))}" không nhận`);
    } else if (kind === "stock-items") { if (c0 && known.items?.has(c0)) e.push(`mã hàng ${c0} đã có trong dữ liệu`); }
    else if (kind === "stock-opening") {
      if (c0 && known.items && !known.items.has(c0)) e.push(`không có mặt hàng ${c0}`);
      if (c1 && known.warehouses && !known.warehouses.has(c1)) e.push(`không có kho ${c1}`);
    } else if (kind === "vouchers") {
      for (const i of [7, 8]) { const v = str(cell(i)); if (v && known.objects && !known.objects.has(v)) e.push(`không có đối tượng ${v}`); }
      for (const i of [4, 5]) { const v = str(cell(i)); if (v && known.accounts && !known.accounts.has(v)) e.push(`không có tài khoản ${v}`); }
      if (!str(cell(4)) && !str(cell(5))) e.push("thiếu cả TK Nợ và TK Có");
      if (c1) docs.add(`${(c0 || "PKT").toUpperCase()} ${c1}`);
    } else if (kind === "bank-statement") {
      const paid = [3, 4].filter((i) => str(cell(i)) && str(cell(i)) !== "0").length;
      if (paid !== 1) e.push("cần đúng một trong hai cột tiền vào, tiền ra");
    }
    if (e.length) bad++;
    rows.push({
      n: r.n, bad: e,
      cells: used.map((i) => {
        const v = cell(i), read = as.get(i);
        if (read) return read;
        if (s.date?.includes(i)) { const d = dateOf(v); return d ? d.split("-").reverse().join("/") : str(v); }
        if (s.month?.includes(i) && typeof v === "number") { const d = dateOf(v); return d ? `${d.slice(5, 7)}/${d.slice(0, 4)}` : str(v); }
        if ((s.money?.includes(i) || (kind === "bank-statement" && i > 2)) && typeof v === "number") return show(v);
        return str(v);
      }),
    });
  }
  if (!rows.length) warn.push("Tệp không có dòng dữ liệu nào (dòng 1 là tiêu đề).");
  return { head: used.map((i) => s.cols[i]), rows, bad, total: s.total === undefined ? null : sums.get(s.total) ?? 0, totals: [...sums].sort((a, b) => a[0] - b[0]).map(([i, t]) => ({ name: s.cols[i], total: Math.round(t * 1000) / 1000 })), vouchers: kind === "vouchers" ? docs.size : null, warn, num: used.map((i) => !!s.money?.includes(i) || (kind === "bank-statement" && i > 2)) };
}
const MAX_ROWS = 100000;
const OBJ_KINDS = new Set(["customer", "khach hang", "kh", "supplier", "nha cung cap", "ncc", "employee", "nhan vien", "nv", "other", "khac", "internal_unit"]);
