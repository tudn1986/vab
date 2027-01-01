import { cleanup, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it } from "vitest";
import { MergeDialog } from "../src/modules/Merge";
import { ProvisionView } from "../src/modules/StockProvision";
import { CostingView } from "../src/modules/StockCosting";
import { docActions, type StockDocRow } from "../src/stockdoc";
import { CATALOG, fail, find, mockApi, renderApp } from "./helpers";

afterEach(cleanup);

const noop = () => {};
const on = { view: noop, edit: noop, post: noop, unpost: noop, copy: noop, print: noop, voucher: noop, cancel: noop };
const row = (source: string) => ({ key: "v1", id: null, kind: "receipt", doc_no: "PKT2026-00003", status: "posted", source, lines: 1 }) as unknown as StockDocRow;

describe("STOCK-005", () => {
  it("phiếu nhập do giá thành lập: không bỏ ghi, không hủy được ở Kho và nói vì sao", () => {
    for (const label of ["Sửa", "Bỏ ghi sổ kho", "Hủy phiếu"]) {
      const a = docActions(row("production"), on).find((x) => x.label.startsWith(label))!;
      expect(a, label).toBeTruthy();
      expect(String(a.disabled)).toContain("Sản xuất");
    }
    expect(docActions(row("slip"), on).find((x) => x.label === "Bỏ ghi sổ kho")!.disabled).toBeFalsy();
  });
});

const ACCOUNTS = [["131", "customer"], ["3411", null]].map(([code, object_kind]) => ({ id: `a${code}`, code, name: `TK ${code}`, active: true, parent: null, object_kind }));
const BASE = { ...CATALOG, "GET /accounts": ACCOUNTS, "GET /reports/partner-balances": { rows: [] } };

describe("REP-003", () => {
  const open = async (merge: unknown) => {
    const calls = mockApi({ ...BASE, "POST /objects/A/merge": merge } as never);
    renderApp(<MergeDialog kind="object" from={{ code: "A", name: "A" }} candidates={[{ code: "B", name: "B" }]} onClose={() => undefined} onDone={() => undefined} />);
    await waitFor(() => expect(find(calls, "GET /accounts")).toHaveLength(1));
    const u = userEvent.setup();
    await u.type(screen.getByPlaceholderText("Chọn đối tượng giữ lại"), "B"); await u.tab();
    await u.type(screen.getByPlaceholderText("Ví dụ: trùng mã"), "trùng");
    await u.click(screen.getByRole("button", { name: "Xem trước" }));
    return { calls, u };
  };
  it("xem trước nêu cả số dư vay 341 và khế ước chuyển theo, chưa gộp gì", async () => {
    const { calls } = await open({ from_code: "A", into_code: "B", moved: 1, vouchers: ["PKT1"], balances: [{ account: "3411", amount: -100000000 }], refs: [{ label: "Khế ước vay, cho vay", count: 1 }] });
    await screen.findByRole("region", { name: "Xem trước khi gộp" });
    expect(screen.getByText("TK 3411 TK 3411")).toBeTruthy();
    expect(screen.getByText("100.000.000")).toBeTruthy();
    expect(screen.getByText(/Khế ước vay, cho vay \(1\)/)).toBeTruthy();
    expect(find(calls, "POST /objects/A/merge").map((c) => (c.body as { preview?: boolean }).preview)).toEqual([true]);
  });
  it("còn chứng từ nháp giữ mã cũ: báo ngay ở bước xem trước, không hiện nút gộp", async () => {
    await open(fail(409, "merge_still_referenced", "Chưa gộp được: A còn ở chứng từ nháp PKT1."));
    expect(await screen.findByText(/còn ở chứng từ nháp PKT1/)).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Gộp A vào B" })).toBeNull();
  });
});

describe("STOCK-001, STOCK-002", () => {
  const why = "Mặt hàng H1 ở kho K1: giá trị tồn âm trước một phiếu xuất.";
  it("tính giá: mặt hàng hỏng nêu riêng lý do, mặt hàng tốt vẫn có giá và chọn được", async () => {
    const line = { move_id: 1, doc_no: "XK1", date: "2026-01-20", item: "H2", item_name: "Hàng 2", unit: "cái", warehouse: "K1", qty: "4", cost: 400000, debit_account: "632", credit_account: "156", transfer: false, error: "" };
    mockApi({ ...BASE, "GET /stock/costing/lines": [line, { ...line, move_id: -1, item: "H1", item_name: "Hàng 1", qty: "0", cost: 0, error: why }], "GET /stock/costing/runs": [], "GET /stock/reconciliation": [] } as never);
    renderApp(<CostingView />);
    expect(await screen.findByText(new RegExp("H1: Mặt hàng H1 ở kho K1"))).toBeTruthy();
    expect(screen.getByText("Hàng 2")).toBeTruthy();
    expect(screen.queryByText("Hàng 1")).toBeNull();
  });
  it("dự phòng: báo mặt hàng chưa có giá gốc", async () => {
    mockApi({ ...BASE, "GET /stock/provisions": [], "GET /stock/provisions/sheet": { id: null, as_of: "2026-01-31", account: "2294", expense: "632", required: 0, previous: 0, difference: 0, voucher_id: null, voucher_no: "", memo: "",
      lines: [{ item: "H1", item_name: "Hàng 1", unit: "cái", qty: "1", cost: 0, nrv_unit: null, required: 0, note: "", error: why }] } } as never);
    renderApp(<ProvisionView />);
    expect(await screen.findByText(/1 mặt hàng chưa tính được giá gốc/)).toBeTruthy();
  });
});
