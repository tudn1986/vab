import { cleanup, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it } from "vitest";
import { OrdersList } from "../src/modules/Orders";
import { PurchaseReports } from "../src/modules/Purchase";
import { CATALOG, find, mockApi, renderApp } from "./helpers";

afterEach(cleanup);

const buyerRow = (item: string, item_name: string, amount: number) => ({
  buyer: "NV1", buyer_name: "Lan", item, item_name, unit: "", qty: "", amount, discount: 0, return_amount: 0, reduction: 0, net: amount,
});

describe("REP-017: tổng hợp mua hàng theo nhân viên", () => {
  it("dòng không theo mặt hàng không bị tính là dòng cộng", async () => {
    mockApi({ ...CATALOG, "GET /reports/purchase/by-buyer": [buyerRow("", "", 1000000), buyerRow("", "Không theo mặt hàng", 1000000)] });
    renderApp(<PurchaseReports view="buyer" setView={() => {}} />);
    await screen.findByText("Không theo mặt hàng");
    expect(screen.getAllByText("Cộng")).toHaveLength(1);
    expect(screen.queryByText("2.000.000")).toBeNull();
  });
});

describe("TRADE-019: báo cáo bị cắt", () => {
  it("nói rõ đang hiện bao nhiêu dòng trên tổng số", async () => {
    const line = {
      kind: "purchase", date: "2026-03-05", voucher_no: "MH01", invoice_date: "", invoice_no: "1", partner: "NCC1", partner_name: "Bình Minh", buyer: "",
      item: "", item_name: "DV", unit: "", qty: "", unit_price: "", amount: 1000, discount: 0, return_qty: "", return_amount: 0, reduction: 0, vat_amount: 0,
    };
    mockApi({ ...CATALOG, "GET /reports/purchase/detail": [line] });
    const real = globalThis.fetch;
    globalThis.fetch = (async (input: RequestInfo | URL, init?: RequestInit) => {
      const res = await real(input, init);
      if (String(input).includes("/reports/purchase/detail")) res.headers.set("x-total-count", "100003");
      return res;
    }) as typeof fetch;
    renderApp(<PurchaseReports view="detail" setView={() => {}} />);
    expect(await screen.findByText(/trong tổng 100\.003 dòng/)).toBeTruthy();
  });
});

const order = {
  id: 7, kind: "sales_order", order_no: "DB2027-0001", date: "2027-01-05", due_date: null, partner: "KH1", partner_name: "Công ty An Phát", status: "draft",
  memo: "", terms: "", net_amount: 1000000, vat_amount: 80000, gross_amount: 1080000, source_no: null, converted_to: null, cancel_reason: "",
  created_by: "ketoan", documents: [], fulfilled_net: 0, returned_net: 0, fulfilment: "none", overdue: false, version: 3,
  warnings: [{ code: "vat_rate_expired", message: "Dòng 1: Mức thuế 8% chỉ có hiệu lực đến hết ngày 31/12/2026." }],
  lines: [{ line_no: 1, description: "Tư vấn", item: null, unit: "", qty: "1", unit_price: 1000000, amount: 1000000, vat_code: "8", vat_amount: 80000, fulfilled_qty: null, remaining_qty: null }],
};

describe("WEB-010, TRADE-026: đơn hàng", () => {
  it("gửi phiên bản đã mở, bị từ chối thì có nút xem bản mới; hiện cảnh báo mức thuế", async () => {
    const calls = mockApi({
      ...CATALOG, "GET /orders": [order], "GET /orders/7": order,
      "PUT /orders/7": { __status: 409, code: "version_conflict", message_vi: "Đơn bán hàng này vừa được người khác sửa. Tải bản mới rồi sửa tiếp." },
    });
    renderApp(<OrdersList kind="sales_order" />);
    const user = userEvent.setup();
    await user.click(await screen.findByText("DB2027-0001"));
    const dlg = screen.getByRole("dialog");
    expect(await within(dlg).findByText(/chỉ có hiệu lực đến hết ngày 31\/12\/2026/)).toBeTruthy();
    await user.click(within(dlg).getByRole("button", { name: "Lưu nháp" }));
    await within(dlg).findByRole("button", { name: "Xem bản mới" });
    expect(find(calls, "PUT /orders/7")[0].body).toMatchObject({ expected_version: 3 });
    await user.click(within(dlg).getByRole("button", { name: "Xem bản mới" }));
    expect(find(calls, "GET /orders/7").length).toBeGreaterThan(1);
  });
});
