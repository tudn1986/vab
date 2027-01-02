import type { ReactNode } from "react";
import { dmy, money, moneyZ, STATUS_LABEL } from "./format";
import type { ColKind, SysTemplate } from "./listing";
import { VOUCHER_TYPES } from "./store";

export type GridRow = Record<string, unknown> & { id: string; voucher_type: string; voucher_no: string; status: string };

export interface GridColDef {
  field: string;
  title: string;
  kind: ColKind;
  line?: boolean;
  width?: number;
  align?: "right";
  fixed?: boolean;
  group: string;
  render?: (r: GridRow) => ReactNode;
}

const str = (v: unknown) => (v === null || v === undefined ? "" : String(v));
const num = (v: unknown) => (typeof v === "number" ? v : Number(v) || 0);
const date = (f: string) => (r: GridRow) => (str(r[f]) ? dmy(str(r[f]).slice(0, 10)) : "");
const amt = (f: string) => (r: GridRow) => money(num(r[f]));
const amtZ = (f: string) => (r: GridRow) => (r[f] === null || r[f] === undefined || r[f] === "" ? "" : moneyZ(num(r[f])));

export const STATUS_TEXT: Record<string, string> = { ...STATUS_LABEL };

const C = (field: string, title: string, kind: ColKind, group: string, more: Partial<GridColDef> = {}): GridColDef => ({ field, title, kind, group, ...more });

export const VOUCHER_CATALOG: GridColDef[] = [
  C("posting_date", "Ngày hạch toán", "date", "Chứng từ", { width: 110, fixed: true, render: date("posting_date") }),
  C("voucher_date", "Ngày chứng từ", "date", "Chứng từ", { width: 110, render: date("voucher_date") }),
  C("voucher_no", "Số chứng từ", "text", "Chứng từ", { width: 130, fixed: true }),
  C("voucher_type", "Loại chứng từ", "category", "Chứng từ", { width: 170, render: (r) => VOUCHER_TYPES[r.voucher_type]?.name ?? r.voucher_type }),
  C("memo", "Diễn giải", "text", "Chứng từ"),
  C("total", "Số tiền", "amount", "Chứng từ", { width: 140, align: "right", fixed: true, render: amt("total") }),
  C("status", "Trạng thái", "category", "Chứng từ", { width: 110, render: (r) => <span className={"badge " + r.status}>{STATUS_TEXT[r.status] ?? r.status}</span> }),
  C("object_code", "Mã đối tượng", "category", "Đối tượng", { width: 110 }),
  C("object_name", "Tên đối tượng", "text", "Đối tượng", { width: 200 }),
  C("object_tax_code", "MST đối tượng", "text", "Đối tượng", { width: 120 }),
  C("debit_account", "TK Nợ", "account", "Định khoản", { line: true, width: 80 }),
  C("credit_account", "TK Có", "account", "Định khoản", { line: true, width: 80 }),
  C("amount", "Số tiền dòng", "amount", "Định khoản", { line: true, width: 130, align: "right", render: amtZ("amount") }),
  C("line_memo", "Diễn giải dòng", "text", "Định khoản", { line: true, width: 200 }),
  C("debit_object", "Đối tượng Nợ", "category", "Định khoản", { line: true, width: 120 }),
  C("credit_object", "Đối tượng Có", "category", "Định khoản", { line: true, width: 120 }),
  C("currency", "Loại tiền", "category", "Ngoại tệ", { width: 80 }),
  C("exchange_rate", "Tỷ giá", "text", "Ngoại tệ", { width: 90, align: "right" }),
  C("fc_currency", "Loại tiền dòng", "category", "Ngoại tệ", { line: true, width: 90 }),
  C("fc_original", "Nguyên tệ", "amount", "Ngoại tệ", { line: true, width: 120, align: "right", render: amtZ("fc_original") }),
  C("fc_rate", "Tỷ giá dòng", "text", "Ngoại tệ", { line: true, width: 90, align: "right" }),
  C("department", "Phòng ban", "category", "Phân tích", { line: true, width: 120 }),
  C("expense_item", "Khoản mục chi phí", "category", "Phân tích", { line: true, width: 140 }),
  C("project", "Công trình", "category", "Phân tích", { line: true, width: 120 }),
  C("contract", "Hợp đồng", "category", "Phân tích", { line: true, width: 120 }),
  C("cost_object", "Đối tượng tập hợp CP", "category", "Phân tích", { line: true, width: 150 }),
  C("statistic", "Mã thống kê", "category", "Phân tích", { line: true, width: 110 }),
  C("cash_item", "Khoản mục thu chi", "category", "Phân tích", { width: 140 }),
  C("branch", "Chi nhánh", "category", "Phân tích", { width: 110 }),
  C("invoice_form", "Mẫu hóa đơn", "text", "Hóa đơn", { line: true, width: 100 }),
  C("invoice_series", "Ký hiệu hóa đơn", "text", "Hóa đơn", { line: true, width: 110 }),
  C("invoice_no", "Số hóa đơn", "text", "Hóa đơn", { line: true, width: 110 }),
  C("invoice_date", "Ngày hóa đơn", "date", "Hóa đơn", { line: true, width: 110 }),
  C("vat_code", "Thuế suất", "category", "Hóa đơn", { line: true, width: 80 }),
  C("vat_amount", "Tiền thuế", "amount", "Hóa đơn", { line: true, width: 120, align: "right", render: amtZ("vat_amount") }),
  C("created_by", "Người lập", "category", "Soát xét", { width: 120 }),
  C("created_at", "Lúc lập", "date", "Soát xét", { width: 110, render: date("created_at") }),
  C("approved_by", "Người duyệt", "category", "Soát xét", { width: 120 }),
  C("posted_by", "Người ghi sổ", "category", "Soát xét", { width: 120 }),
  C("posted_at", "Lúc ghi sổ", "date", "Soát xét", { width: 110, render: date("posted_at") }),
  C("source", "Nguồn", "category", "Soát xét", { width: 110 }),
];

const sys = (key: string, name: string, note: string, cols: string[], more: Partial<SysTemplate["content"]> = {}): SysTemplate => ({ key, name, note, content: { cols, pin: ["posting_date", "voucher_no"], ...more } });

export const VOUCHER_SYSTEMS: SysTemplate[] = [
  sys("basic", "Cơ bản", "Đủ để soát chứng từ hằng ngày", ["posting_date", "voucher_no", "memo", "debit_account", "credit_account", "object_name", "total", "voucher_type", "status"]),
  sys("entries", "Định khoản", "Xem theo dòng hạch toán, có TK Nợ, TK Có và đối tượng từng dòng",
    ["posting_date", "voucher_no", "line_memo", "debit_account", "credit_account", "amount", "debit_object", "credit_object", "status"], { grain: "line" }),
  sys("fx", "Ngoại tệ", "Loại tiền, tỷ giá, nguyên tệ", ["posting_date", "voucher_no", "memo", "currency", "exchange_rate", "fc_original", "total", "status"]),
  sys("cost", "Phân tích chi phí", "Theo dòng: khoản mục, phòng ban, công trình, hợp đồng",
    ["posting_date", "voucher_no", "line_memo", "debit_account", "amount", "expense_item", "department", "project", "contract"], { grain: "line" }),
  sys("review", "Soát xét", "Ai lập, ai duyệt, ai ghi sổ và lúc nào", ["posting_date", "voucher_no", "memo", "total", "status", "created_by", "approved_by", "posted_by", "posted_at"]),
];

export function tradeCatalog(kind: "purchase" | "sale", extra: { docType: (v: string) => ReactNode; settle: (r: GridRow) => string }): GridColDef[] {
  const pick = (f: string) => VOUCHER_CATALOG.find((c) => c.field === f)!;
  return [
    pick("posting_date"),
    pick("voucher_no"),
    C("trade_invoice", "Số hóa đơn", "text", "Chứng từ", { width: 160, render: (r) => (r.invoice_late ? `${str(r.trade_invoice)} (nhận sau)` : str(r.trade_invoice)) }),
    C("object_code", kind === "purchase" ? "Mã nhà cung cấp" : "Mã khách hàng", "category", "Đối tượng", { width: 120 }),
    C("object_name", kind === "purchase" ? "Nhà cung cấp" : "Khách hàng", "text", "Đối tượng", { width: 200 }),
    ...(kind === "purchase"
      ? [
          C("doc_type", "Loại chứng từ", "category", "Chứng từ", { width: 200, render: (r) => extra.docType(str(r.doc_type)) }),
          C("unseen_cells", "Ô chưa xem", "amount", "Chứng từ", { width: 100, align: "right", render: (r) => (Number(r.unseen_cells) > 0 ? String(r.unseen_cells) : "") }),
          C("buyer", "NV mua hàng", "category", "Chứng từ", { width: 150, render: (r) => [str(r.buyer), str(r.buyer_name)].filter(Boolean).join(" ") }),
        ]
      : []),
    C("settlement", "Thanh toán", "category", "Chứng từ", { width: 140, render: extra.settle }),
    C("goods_amount", "Tiền hàng", "amount", "Chứng từ", { width: 130, align: "right", render: amt("goods_amount") }),
    C("tax_amount", "Thuế GTGT", "amount", "Chứng từ", { width: 115, align: "right", render: amt("tax_amount") }),
    C("total", "Tổng tiền", "amount", "Chứng từ", { width: 135, align: "right", fixed: true, render: amt("total") }),
    C("status", "Trạng thái", "category", "Chứng từ", { width: 105, render: (r) => <span className={"badge " + (r.status === "draft" ? "unposted" : r.status)}>{r.status === "cancelled" ? "Đã hủy" : r.status === "draft" ? "Bỏ ghi" : "Đã ghi sổ"}</span> }),
    pick("currency"),
    pick("debit_account"),
    pick("credit_account"),
    pick("amount"),
    pick("line_memo"),
    pick("department"),
    pick("project"),
    pick("contract"),
  ];
}

export function tradeSystems(kind: "purchase" | "sale"): SysTemplate[] {
  const head = ["posting_date", "voucher_no", "trade_invoice", "object_code", "object_name"];
  const mid = kind === "purchase" ? ["doc_type", "buyer"] : [];
  return [
    sys("basic", "Cơ bản", "Chứng từ, hóa đơn, đối tượng, số tiền", [...head, ...mid, "settlement", "goods_amount", "tax_amount", "total", "status"]),
    sys("entries", "Định khoản", "Xem theo dòng hạch toán", ["posting_date", "voucher_no", "line_memo", "debit_account", "credit_account", "amount", "object_name"], { grain: "line" }),
    ...(kind === "purchase"
      ? [sys("unseen", "Còn ô chưa xem", "Phiếu có ô VAB điền sẵn mà chưa ai xem, để rà lại", ["posting_date", "voucher_no", "trade_invoice", "object_name", "doc_type", "total", "unseen_cells", "status"], { f: [{ field: "unseen_cells", op: "nonzero" }] })]
      : []),
  ];
}
