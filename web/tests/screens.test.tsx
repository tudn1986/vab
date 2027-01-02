import { cleanup, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it } from "vitest";
import { TradeForm } from "../src/components/TradeForm";
import { grantsToMap, mapToGrants } from "../src/modules/Admin";
import { buildAsset } from "../src/modules/Assets";
import { parseStmtLines } from "../src/modules/BankRec";
import { splitInbox, type InboxRow } from "../src/modules/Inbox";
import { buildEmployee } from "../src/modules/Payroll";
import type { TradeDraft } from "../src/types";
import { CATALOG, find, mockApi, renderApp } from "./helpers";

afterEach(cleanup);

describe("buildAsset", () => {
  const f = { code: "TS01", name: "Máy tính", cost: 24000000, salvage: 0, life: "36", in_service: "2026-01-10", start_rule: "next_month", method: "straight", total_units: "", cost_account: "2111", credit_account: "2141", expense_account: "6424", before: "", note: "" };
  it("thẻ đủ thông tin thì ra thân gửi lõi", () => {
    const b = buildAsset("fixed", f);
    expect(typeof b).toBe("object");
    expect(b).toMatchObject({ code: "TS01", kind: "fixed", life_months: 36, method: "straight" });
  });
  it("thiếu TK chi phí hoặc số tháng sai thì báo lỗi", () => {
    expect(buildAsset("fixed", { ...f, expense_account: "" })).toMatch(/TK chi phí/);
    expect(buildAsset("prepaid", { ...f, life: "1,5" })).toMatch(/Số tháng phân bổ/);
  });
});

describe("buildEmployee", () => {
  const f = { code: "NV01", name: "Nguyễn Văn A", group: "admin", base_salary: 10000000, insurance_salary: 0, insured: true, unemployment: true, union_member: false, pit_mode: "progressive", tax_code: "", start_date: "2026-01-01", note: "" };
  it("người đóng bảo hiểm cần lương đóng bảo hiểm", () => {
    expect(buildEmployee(f)).toMatch(/lương đóng bảo hiểm/);
    expect(buildEmployee({ ...f, insurance_salary: 10000000 })).toMatchObject({ code: "NV01", insured: true });
  });
});

describe("vai trò", () => {
  it("bỏ chức năng không còn quyền nào khi lưu", () => {
    const m = grantsToMap([["cash_receipt", 3], ["reports", 1]]);
    expect(mapToGrants({ ...m, reports: 0 })).toEqual([{ function: "cash_receipt", actions: 3 }]);
  });
});

describe("sao kê gõ tay", () => {
  it("tiền ra ghi số âm, dòng trống bỏ qua", () => {
    const r = parseStmtLines([
      { date: "2026-03-02", amount: "1.500.000", description: "Khách trả", reference: "" },
      { date: "", amount: "", description: "", reference: "" },
      { date: "2026-03-03", amount: "-200.000", description: "Phí", reference: "FT1" },
    ]);
    expect(r).toEqual([
      { date: "2026-03-02", amount: 1500000, description: "Khách trả", reference: "" },
      { date: "2026-03-03", amount: -200000, description: "Phí", reference: "FT1" },
    ]);
    expect(parseStmtLines([{ date: "2026-03-02", amount: "0", description: "x", reference: "" }])).toMatch(/khác 0/);
  });
});

describe("hóa đơn chờ nhập", () => {
  it("tách hóa đơn chưa lập và đã lập chứng từ", () => {
    const row = (id: number, voucher_no: string | null) => ({ id, voucher_no } as InboxRow);
    const r = splitInbox([row(1, null), row(2, "MH0001")]);
    expect(r.pending.map((x) => x.id)).toEqual([1]);
    expect(r.done.map((x) => x.id)).toEqual([2]);
  });

  it("lập chứng từ mua từ bản nháp: điền sẵn nhà cung cấp, hóa đơn, dòng hàng rồi gửi /trade/purchases", async () => {
    const draft: TradeDraft = {
      inbox_id: 7, kind: "purchase", source: "xml", date: "2026-03-05", partner: "NCC1", partner_name: "Công ty Bình Minh", partner_tax_code: "0202",
      seller_tax_code: "0202", form_no: "1", series: "C26TBM", number: "123", memo: "Mua hàng theo hóa đơn C26TBM 123",
      lines: [{ description: "Bút bi", seller_item_code: "BB", unit: "hộp", qty: "2", unit_price: "50000", amount: 100000, vat_code: "10", vat_amount: 10000, item: "H1", item_basis: "map", warehouse: "K1", account: null }],
      total_net: 100000, total_vat: 10000, total_gross: 110000, warnings: [],
    };
    const calls = mockApi({ ...CATALOG, "POST /trade/purchases": { voucher_id: "v1", voucher_no: "MH0001" }, "GET /trade/documents/v1": { voucher_id: "v1", voucher_no: "MH0001", kind: "purchase", date: "2026-03-05", partner: "NCC1", settlement: "credit", stock_moves: [], active: true }, "GET /vouchers/v1": null });
    renderApp(<TradeForm target={{ kind: "purchase", draft }} />);
    expect(await screen.findByText(/Lập từ hóa đơn điện tử C26TBM số 123/)).toBeTruthy();
    await waitFor(() => expect(find(calls, "GET /stock/items").length).toBe(1));
    await userEvent.setup().click(screen.getByRole("button", { name: "Cất và ghi sổ" }));
    await waitFor(() => expect(find(calls, "POST /trade/purchases").length).toBe(1));
    const b = find(calls, "POST /trade/purchases")[0].body;
    expect(b).toMatchObject({ date: "2026-03-05", partner: "NCC1", invoice: { form_no: "1", series: "C26TBM", number: "123", date: "2026-03-05" } });
    expect(b.lines[0]).toMatchObject({ item: "H1", warehouse: "K1", qty: "2", amount: 100000, vat_code: "10", vat_amount: 10000 });
  });
});
