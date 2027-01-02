import { describe, expect, it } from "vitest";
import { gdtCall, invKey, kindOf, mergeRows, monthWindows, otherCompany, readDataset, toCore, noVoucherReason, splitInbox, syncChannels, type InboxRow } from "../src/modules/Inbox";
import { draftVat, itemMapRows } from "../src/components/TradeForm";

const row = (p: Partial<InboxRow>): InboxRow => ({
  id: 1, direction: "purchase", source: "gdt", portal: "standard", seller_tax_code: "0101234567", form_no: "1", series: "C26TAA", number: "1",
  issue_date: "2026-11-05", party_name: "A", party_tax_code: "0101234567", net_amount: 100, vat_amount: 10, gross_amount: 110,
  gdt_status: "5", has_xml: false, has_detail: false, voucher_no: null, ...p,
});

describe("Lô 103: hộp hóa đơn chờ nhập", () => {
  it("G1, G12: tải có mã, không mã và máy tính tiền (mua vào)", () => {
    expect(syncChannels("purchase").map((c) => `${c.portal}:${c.status}`)).toEqual(["standard:5", "standard:6", "pos:8"]);
    expect(syncChannels("sold").map((c) => c.status)).toEqual(["5", "6"]);
  });
  it("G4, G3: phiếu xuất kho, hóa đơn bị thay thế, bị hủy không nằm trong danh sách chờ lập chứng từ", () => {
    const rows = [
      row({ id: 1 }), row({ id: 2, form_no: "6" }), row({ id: 3, doc_kind: "delivery", form_no: "6" }),
      row({ id: 4, invoice_status: "4" }), row({ id: 5, invoice_status: "6" }), row({ id: 6, form_no: "2", doc_kind: "sales" }),
      row({ id: 7, voucher_no: "MH001" }),
    ];
    const s = splitInbox(rows);
    expect(s.pending.map((r) => r.id)).toEqual([1, 6]);
    expect(s.other.map((r) => r.id)).toEqual([2, 3, 4, 5]);
    expect(s.done.map((r) => r.id)).toEqual([7]);
    expect(kindOf(row({ form_no: "2" }))).toBe("sales");
    expect(noVoucherReason(row({ invoice_status: "5" }))).toBe("");
  });
});

describe("Lô 103: chứng từ nháp", () => {
  it("G2: hóa đơn bán hàng mẫu 2 không lấy thuế suất mặc định 10%", () => {
    expect(draftVat({ form_no: "2" }, "", null)).toEqual({ vat: "KCT", vatAmt: 0 });
    expect(draftVat({ form_no: "2", doc_kind: "sales" }, "10", 1000)).toEqual({ vat: "KCT", vatAmt: 0 });
    expect(draftVat({ form_no: "1", doc_kind: "vat" }, "8", 800)).toEqual({ vat: "8", vatAmt: 800 });
  });
  it("G7: học mã hàng từ dòng có mã hàng hoặc TK", () => {
    const rows = itemMapRows("0101234567", [
      { src: { code: "T1", name: "Thép", unit: "kg" }, item: "THEP", account: "" },
      { src: { code: "", name: "Cước", unit: "" }, item: "", account: "6427" },
      { src: { code: "X", name: "Y", unit: "" }, item: "", account: "" },
      { item: "A", account: "" },
    ]);
    expect(rows).toEqual([
      { seller_tax_code: "0101234567", seller_item_code: "T1", seller_item_name: "Thép", unit: "kg", item_code: "THEP", account: "" },
      { seller_tax_code: "0101234567", seller_item_code: "", seller_item_name: "Cước", unit: "", item_code: "", account: "6427" },
    ]);
  });
});

describe("Lô 103: Cổng chỉ tra cứu trong một tháng", () => {
  it("chia kỳ thành từng tháng", () => {
    expect(monthWindows("2026-11-01", "2026-11-30")).toEqual([["2026-11-01", "2026-11-30"]]);
    expect(monthWindows("2026-01-15", "2026-03-10")).toEqual([["2026-01-15", "2026-01-31"], ["2026-02-01", "2026-02-28"], ["2026-03-01", "2026-03-10"]]);
    expect(monthWindows("2026-01-01", "2026-12-31")).toHaveLength(12);
  });
});

describe("Lô 103: Cổng chặn khi gọi dồn, tài khoản Cổng khác công ty", () => {
  it("gặp 429 thì chờ rồi thử lại, lỗi khác trả ngay", async () => {
    const waits: number[] = []; const notes: string[] = []; let n = 0;
    const pause = async (ms: number) => { waits.push(ms); };
    const r = await gdtCall(async () => { n++; if (n < 3) throw new Error("Cổng trả mã lỗi 429 cho yêu cầu này."); return "ok"; }, (m) => notes.push(m), pause);
    expect(r).toBe("ok");
    expect(waits).toEqual([2000, 60000, 2000, 60000, 2000]);
    expect(notes).toHaveLength(2);
    await expect(gdtCall(async () => { throw new Error("Cổng trả mã lỗi 500 cho yêu cầu này."); }, () => null, pause)).rejects.toThrow("500");
  });
  it("so MST tài khoản Cổng với MST công ty", () => {
    expect(otherCompany("0188888888", "0199999999")).toBe(true);
    expect(otherCompany("0199999999", "0199999999")).toBe(false);
    expect(otherCompany("[REDACTED-PAN]", "0199999999")).toBe(false);
    expect(otherCompany("", "0199999999")).toBe(false);
  });
});

describe("Lô 103: dataset không lưu vào dữ liệu kế toán", () => {
  it("gộp dòng mới, giữ chi tiết đã có, khóa bỏ số 0 đứng đầu", () => {
    const a = row({ number: "0000123", detail: { x: 1 } });
    const b = row({ number: "123", invoice_status: "4", party_name: "" });
    expect(invKey(a)).toBe(invKey(b));
    const m = mergeRows([a], [b, row({ number: "124" })]);
    expect(m).toHaveLength(2);
    expect(m[0]).toMatchObject({ invoice_status: "4", party_name: "A", detail: { x: 1 } });
  });
  it("mở dataset của VAB và của hddt_conn", () => {
    const vab = readDataset(JSON.stringify({ format: "vab-hddt-dataset", company_tax_code: "0199999999", direction: "purchase", invoices: [row({ voucher_no: "MH1" })] }), "purchase");
    expect(vab.company).toBe("0199999999");
    expect(vab.invoices[0].voucher_no).toBeNull();
    const h = readDataset(JSON.stringify({ direction: "purchase", invoices: [{ sellerTax: "0101234567", sellerName: "B", templateNo: "1", symbol: "C26TBB", invoiceNo: "9", issueDate: "2026-11-02", status: "6", ttxly: "5", buyerTax: "0199999999" }] }), "sold");
    expect(h.invoices[0]).toMatchObject({ direction: "purchase", source: "hddt_conn", seller_tax_code: "0101234567", number: "9", invoice_status: "6", buyer_tax_code: "0199999999" });
    expect(() => readDataset("{}", "purchase")).toThrow();
  });
  it("chỉ gửi lõi các trường lõi đọc", () => {
    const c = toCore(row({ voucher_no: "MH1", buyer_mismatch: true, detail: { a: 1 } }));
    expect(Object.keys(c)).not.toContain("voucher_no");
    expect(Object.keys(c)).not.toContain("id");
    expect(c.detail).toEqual({ a: 1 });
  });
});
