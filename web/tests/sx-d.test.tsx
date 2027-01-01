import { afterEach, describe, expect, it } from "vitest";
import { cleanup, fireEvent, screen, waitFor } from "@testing-library/react";
import { creditWarning, itemPatch, lineAccount, parseDefaultAccounts } from "../src/components/TradeForm";
import { stockFlag } from "../src/modules/Stock";
import { joinUnits, unitRows } from "../src/units";
import { DefaultAccountsView } from "../src/modules/DefaultAccounts";
import { catalogMeta } from "../src/places";
import { CATALOG, find, mockApi, renderApp } from "./helpers";

afterEach(cleanup);

const opts = (purchase: boolean) => ({ purchase, vatCodes: ["10", "8"], whCodes: ["K1"], accCodes: ["5111", "5113"] });

describe("chọn mặt hàng điền giá trị ngầm định", () => {
  const d = { purchase_price: "9000", sale_price: "12000", vat_rate: "8", revenue_account: "5113", default_warehouse: "K1" };
  it("bán: giá bán, thuế suất, TK doanh thu, kho", () => {
    expect(itemPatch(d, { price: 0, account: "", vat: "10", wh: "" }, opts(false))).toMatchObject({ price: 12000, vat: "8", account: "5113", wh: "K1" });
  });
  it("mua: giá mua, không đặt TK doanh thu", () => {
    const p = itemPatch(d, { price: 0, account: "", vat: "10", wh: "" }, opts(true));
    expect(p.price).toBe(9000);
    expect(p.account).toBeUndefined();
  });
  it("không ghi đè ô người dùng đã nhập, bỏ mã không còn trong danh mục", () => {
    const p = itemPatch({ ...d, vat_rate: "5", default_warehouse: "K9" }, { price: 500, account: "5111", vat: "10", wh: "" }, opts(false));
    expect(p.price).toBeUndefined();
    expect(p.account).toBeUndefined();
    expect(p.vat).toBeUndefined();
    expect(p.wh).toBeUndefined();
  });
});

describe("tài khoản ngầm định (DM13)", () => {
  const leaf = (c: string) => ["5111", "6427", "621"].includes(c);
  it("đọc giá trị đã cất, bỏ khóa lạ và chuỗi hỏng", () => {
    expect(parseDefaultAccounts('{"sale_revenue":" 5111 ","x":"1"}')).toEqual({ sale_revenue: "5111" });
    expect(parseDefaultAccounts("")).toEqual({});
    expect(parseDefaultAccounts("{hỏng")).toEqual({});
  });
  it("chỉ dùng khi dòng chưa chọn TK, đúng loại dòng, TK còn là TK chi tiết", () => {
    const d = { sale_revenue: "5111", purchase_service: "6427", purchase_direct: "621" };
    expect(lineAccount("", false, false, true, d, leaf)).toBe("5111");
    expect(lineAccount("5113", false, false, true, d, leaf)).toBe("5113");
    expect(lineAccount("", true, false, false, d, leaf)).toBe("6427");
    expect(lineAccount("", true, true, true, d, leaf)).toBe("621");
    expect(lineAccount("", true, false, true, d, leaf)).toBe("");
    expect(lineAccount("", false, false, false, { sale_revenue: "5119" }, leaf)).toBe("");
    expect(lineAccount("", false, false, false, {}, leaf)).toBe("");
  });
  it("có mục riêng ở Danh mục, nhóm Tài khoản", () => {
    expect(catalogMeta("default_accounts")?.group).toBe("Tài khoản");
  });
  it("màn khai: đọc giá trị đã cất, nút Cất gửi lại", async () => {
    const calls = mockApi({
      ...CATALOG,
      "GET /accounts": [...CATALOG["GET /accounts"], { id: "a5111", code: "5111", name: "Doanh thu bán hàng hóa", active: true, parent: null, object_kind: null }],
      "GET /settings/app/default_accounts": { key: "default_accounts", value: '{"sale_revenue":"5111"}', updated_by: "ktt", updated_at: "2026-12-22T08:00:00Z" },
      "PUT /settings/app/default_accounts": (b: { value: string }) => ({ key: "default_accounts", value: b.value, updated_by: "ketoan", updated_at: "2026-12-22T09:00:00Z" }),
    });
    renderApp(<DefaultAccountsView />);
    await waitFor(() => expect(screen.getByText(/Sửa lần cuối: ktt/)).toBeTruthy());
    fireEvent.click(screen.getByRole("button", { name: "Cất" }));
    await waitFor(() => expect(find(calls, "PUT /settings/app/default_accounts")).toHaveLength(1));
    expect(JSON.parse(find(calls, "PUT /settings/app/default_accounts")[0].body.value)).toEqual({ sale_revenue: "5111" });
  });
});

describe("số nợ tối đa của khách hàng", () => {
  it("cảnh báo khi số nợ sau chứng từ vượt mức đã khai", async () => {
    mockApi({
      "GET /catalog/ext/object": [{ key: "KH1", data: { credit_limit: "1000000" } }],
      "GET /partners/open-docs": { raises: [{ open: 900000 }], settles: [{ open: 100000 }] },
    });
    expect(await creditWarning("KH1", "2026-12-22", 500000)).toMatch(/vượt số nợ tối đa/);
    expect(await creditWarning("KH1", "2026-12-22", 100000)).toBe("");
  });
  it("chưa khai mức hoặc lỗi đọc thì không cảnh báo", async () => {
    mockApi({ "GET /catalog/ext/object": [] });
    expect(await creditWarning("KH1", "2026-12-22", 9e9)).toBe("");
    mockApi({});
    expect(await creditWarning("KH1", "2026-12-22", 9e9)).toBe("");
  });
});

describe("mức tồn tối thiểu, tối đa", () => {
  it("đánh dấu dưới mức, trên mức, bỏ qua khi chưa khai", () => {
    expect(stockFlag("3", { min_stock: "5" })).toMatch(/tối thiểu/);
    expect(stockFlag("30", { max_stock: "20" })).toMatch(/tối đa/);
    expect(stockFlag("10", { min_stock: "5", max_stock: "20" })).toBe("");
    expect(stockFlag("0")).toBe("");
  });
});

describe("đơn vị quy đổi", () => {
  it("tách và ghép lại dạng thùng=24; lốc=6", () => {
    const rows = unitRows("thùng=24; lốc=6");
    expect(rows).toEqual([{ unit: "thùng", factor: "24" }, { unit: "lốc", factor: "6" }]);
    expect(joinUnits([...rows, { unit: "", factor: "" }])).toBe("thùng=24; lốc=6");
  });
});
