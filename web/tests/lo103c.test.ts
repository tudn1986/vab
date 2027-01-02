import { describe, expect, it } from "vitest";
import { readDataset } from "../src/modules/Inbox";

const party = (taxCode: string, name: string) => ({ taxCode, name, dynamicFields: [] });
const doc = (o: Record<string, unknown>) => ({
  key: "k", normalized: { key: "k", direction: "purchase", invoiceSource: "standard", taxSummaries: [], lines: [], dynamicFields: [], ...o },
  rawSummary: { shdon: 1 }, rawDetail: { khhdon: "C26TAA", hdhhdvu: [] },
});
const ts14 = {
  format: "hddt-dataset", schemaVersion: 1, appVersion: "1.4.0-public",
  meta: { accountTaxCode: "0199999999", direction: "purchase", fromDate: "2026-11-01", toDate: "2026-11-30", createdAt: "2026-12-21T12:00:00Z", source: "hoadondientu.gdt.gov.vn", recordCount: 2, detailCount: 1 },
  documents: [
    doc({ templateNo: 1, series: "C26TAA", invoiceNo: 12, issueDate: "2026-11-05T00:00:00", seller: party("0101234567", "Công ty A"), buyer: party("0199999999", "Công ty Mẫu"),
      subtotal: 1000000, vatAmount: 80000, grandTotal: 1080000, invoiceStatus: 1, processingStatus: 5, currency: "VND", exchangeRate: 1 }),
    doc({ templateNo: "1", series: "C26TBB", invoiceNo: "7", issueDate: "2026-11-20", seller: party("0109999999", "Công ty B"), buyer: party("0199999999", "Công ty Mẫu"),
      subtotal: 500000, vatAmount: 0, grandTotal: 500000, invoiceStatus: 2, processingStatus: 5, invoiceSource: "pos",
      relation: { kind: "replacement", original: { sellerTaxCode: "0109999999", templateNo: 1, series: "C26TBB", invoiceNo: 3, issuedAt: "2026-10-30T00:00:00" } } }),
  ],
};

describe("Lô 103 c: mở dataset hddt_conn", () => {
  it("đọc bản TypeScript 1.4 (documents[].normalized)", () => {
    const r = readDataset(JSON.stringify(ts14), "sold");
    expect(r.company).toBe("0199999999");
    expect(r.invoices).toHaveLength(2);
    const [a, b] = r.invoices;
    expect(a).toMatchObject({ direction: "purchase", seller_tax_code: "0101234567", form_no: "1", series: "C26TAA", number: "12", issue_date: "2026-11-05",
      party_name: "Công ty A", buyer_tax_code: "0199999999", net_amount: 1000000, vat_amount: 80000, gross_amount: 1080000, invoice_status: "1", gdt_status: "5" });
    expect(a.detail).toEqual({ khhdon: "C26TAA", hdhhdvu: [] });
    expect(b).toMatchObject({ portal: "pos", rel_nature: "Thay thế", rel_series: "C26TBB", rel_number: "3", rel_date: "2026-10-30" });
  });

  it("đọc bản Rust (beforeVat, vat, total) và hướng bán ra 'sales'", () => {
    const rust = { version: 3, direction: "sales", invoices: [{ key: "x", source: "standard", direction: "sales", issueDate: "2026-11-02", invoiceNo: "5", symbol: "C26TFL",
      templateNo: "1", sellerTax: "0199999999", sellerName: "Công ty Mẫu", buyerTax: "0100000001", buyerName: "Khách", beforeVat: 200, vat: 20, total: 220, status: "1", ttxly: "5" }] };
    const r = readDataset(JSON.stringify(rust), "purchase");
    expect(r.invoices[0]).toMatchObject({ direction: "sold", party_name: "Khách", net_amount: 200, vat_amount: 20, gross_amount: 220, series: "C26TFL" });
  });

  it("bỏ dấu BOM đầu tệp", () => {
    expect(readDataset("\uFEFF" + JSON.stringify(ts14), "purchase").invoices).toHaveLength(2);
  });
});
