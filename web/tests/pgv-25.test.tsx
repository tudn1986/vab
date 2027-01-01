import { cleanup, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it } from "vitest";
import { amountText, linesOf, TaxEdit } from "../src/modules/TaxEdit";
import { CATALOG, find, mockApi, renderApp } from "./helpers";

afterEach(() => { cleanup(); location.hash = ""; });

const cell = (code: string, amount: number, overridden = false) => ({ code, amount, source: overridden ? "nhập tay" : "hóa đơn", editable: true, overridden });
const FORM = {
  rows: [{ stt: "2", label: "Hàng hóa, dịch vụ bán ra", kind: "line", formula: "", value: null, tax: cell("33", 1_200_000, true) }],
  base: { "33": 1_000_000 }, warnings: ["Chỉ tiêu khác số tổng hợp từ sổ do người lập sửa: [33]."],
};
const NONE = { filed_date: null, locked: false, edits: [] };
const routes = (extra: Record<string, unknown> = {}) => ({
  ...CATALOG, "GET /reports/vat/return-01gtgt": FORM, "GET /tax-overrides": NONE, "POST /tax-overrides": NONE, ...extra,
});

describe("Sửa số liệu tờ khai", () => {
  it("số gõ có dấu chấm ngăn nghìn đọc đúng, chữ thì từ chối", () => {
    expect(amountText("1.200.000")).toBe("1200000");
    expect(amountText("-500")).toBe("-500");
    expect(amountText("12a")).toBeNull();
    expect(amountText("")).toBeNull();
  });
  it("mỗi chỉ tiêu kèm số từ sổ và dấu đã sửa", () => {
    expect(linesOf(FORM, false)).toEqual([{ code: "33", stt: "2", label: "Hàng hóa, dịch vụ bán ra", unit: undefined, amount: 1_200_000, base: 1_000_000, edited: true }]);
  });
  it("gõ số mới rồi Cất: gửi đúng một thay đổi; Về số gốc gửi reset", async () => {
    const calls = mockApi(routes());
    renderApp(<TaxEdit />);
    const user = userEvent.setup();
    const box = await screen.findByLabelText("Số đang dùng của chỉ tiêu 33");
    expect(screen.getByText(/người lập chịu trách nhiệm/)).toBeTruthy();
    expect(screen.getByText(/Tờ khai lập cho toàn công ty, không theo chi nhánh đang chọn/)).toBeTruthy();
    expect(screen.getByText("đã sửa")).toBeTruthy();
    await user.clear(box);
    await user.type(box, "1.300.000");
    await user.click(screen.getByRole("button", { name: "Cất số đã sửa (1)" }));
    await waitFor(() => expect(find(calls, "POST /tax-overrides").length).toBe(1));
    expect(find(calls, "POST /tax-overrides")[0].body).toMatchObject({ kind: "gtgt01", changes: [{ sheet: "", code: "33", op: "set", value: "1300000" }] });
    await user.click(screen.getByRole("button", { name: "Trả chỉ tiêu 33 về số từ sổ" }));
    await waitFor(() => expect(find(calls, "POST /tax-overrides").length).toBe(2));
    expect(find(calls, "POST /tax-overrides")[1].body).toMatchObject({ changes: [{ code: "33", op: "reset" }] });
  });
  it("kỳ đã nộp thì chỉ xem", async () => {
    mockApi(routes({ "GET /tax-overrides": { filed_date: "2026-08-20", locked: true, edits: [] } }));
    renderApp(<TaxEdit />);
    const box = (await screen.findByLabelText("Số đang dùng của chỉ tiêu 33")) as HTMLInputElement;
    await waitFor(() => expect(box.disabled).toBe(true));
    expect(screen.getByText(/bản đã nộp không sửa/)).toBeTruthy();
  });
});
