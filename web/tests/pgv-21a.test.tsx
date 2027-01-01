import { cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it } from "vitest";
import { ApiError } from "../src/api";
import { AskHost } from "../src/components/Ask";
import { qtyNum, qtyToApi, TradeForm } from "../src/components/TradeForm";
import { duplicateOf, savedDiff, unanswered } from "../src/components/TradeGuards";
import type { TradeIn, TradeView } from "../src/types";
import { CATALOG, find, mockApi, PARTNER, renderApp } from "./helpers";

afterEach(cleanup);

describe("WEB-008: số lượng đọc một nghĩa", () => {
  it("dấu chấm và dấu phẩy thập phân, dấu nghìn", () => {
    for (const [text, want] of [["1.5", "1.5"], ["1,5", "1.5"], ["100.50", "100.5"], ["1.500", "1500"], ["1.250,5", "1250.5"], ["0.125", "0.125"], [" 12 ", "12"]])
      expect(qtyToApi(text), text).toBe(want);
    expect(qtyNum("1.5")).toBe(1.5);
    expect(qtyNum("")).toBe(0);
    expect(qtyNum("abc")).toBe(0);
  });
});

describe("phân loại lỗi khi cất", () => {
  it("mất mạng, lỗi máy chủ là chưa biết; bị từ chối, máy chủ bận là chắc chắn chưa ghi", () => {
    expect(unanswered(new ApiError(0, "network", "x"))).toBe(true);
    expect(unanswered(new ApiError(500, "internal", "x"))).toBe(true);
    expect(unanswered(new ApiError(503, "database_busy", "x"))).toBe(false);
    expect(unanswered(new ApiError(409, "invoice_duplicate", "x"))).toBe(false);
    expect(unanswered(new ApiError(0, "date_miss", "x"))).toBe(false);
    expect(duplicateOf(new ApiError(409, "invoice_duplicate", "x", { voucher_id: "v1", can_accept: true }))).toEqual({ id: "v1", canAccept: true });
    expect(duplicateOf(new ApiError(409, "other", "x"))).toBeNull();
  });
  it("nói phần khác nhau so với chứng từ đã ghi", () => {
    const saved = { voucher_no: "PKT5", date: "2026-03-05", partner: "NCC1", net_amount: 1000000 } as TradeView;
    const b = { date: "2026-03-05", partner: "NCC1", lines: [{ amount: 2000000 }] } as TradeIn;
    expect(savedDiff(saved, b)).toMatch(/PKT5 \(tiền hàng 1\.000\.000, đang nhập 2\.000\.000\)/);
  });
});

async function fill() {
  const u = userEvent.setup();
  const partner = await waitFor(() => {
    const el = document.querySelector<HTMLInputElement>(PARTNER);
    expect(el).not.toBeNull();
    return el!;
  });
  await u.click(partner);
  await u.type(partner, "KH1{Enter}");
  fireEvent.change(screen.getByLabelText("Thành tiền dòng 1"), { target: { value: "200000" } });
  fireEvent.change(screen.getByLabelText("Mẫu số hóa đơn"), { target: { value: "1" } });
  fireEvent.change(screen.getByLabelText("Ký hiệu hóa đơn"), { target: { value: "C26TBB" } });
  fireEvent.change(screen.getByLabelText("Số hóa đơn"), { target: { value: "201" } });
}
const save = () => fireEvent.click(screen.getByRole("button", { name: "Cất và ghi sổ" }));
const SALE = {
  voucher_id: "s1", voucher_no: "PKT00001", kind: "sale", date: "2026-03-05", partner: "KH1", invoice_no: "", net_amount: 200000, vat_amount: 20000,
  gross_amount: 220000, settlement: "credit", stock_moves: [], active: true, status: "posted",
};

describe("WEB-004: mất câu trả lời thì gửi lại đúng nội dung cũ", () => {
  it("nút Kiểm tra lại gửi cùng nội dung, cùng khóa", async () => {
    let n = 0;
    const calls = mockApi({
      ...CATALOG,
      "POST /trade/sales": () => { n += 1; if (n === 1) throw new TypeError("mất mạng"); return SALE; },
      "GET /trade/documents/s1": SALE,
    });
    renderApp(<><TradeForm target={{ kind: "sale" }} /><AskHost /></>);
    await fill();
    save();
    const again = await screen.findByRole("button", { name: "Kiểm tra lại" });
    fireEvent.change(screen.getByLabelText("Thành tiền dòng 1"), { target: { value: "900000" } });
    fireEvent.click(again);
    await waitFor(() => expect(find(calls, "POST /trade/sales")).toHaveLength(2));
    const [first, second] = find(calls, "POST /trade/sales");
    expect(second.body).toEqual(first.body);
  });
});

describe("TRADE-004: hóa đơn trùng", () => {
  it("đầu ra trùng: báo lỗi, có nút mở chứng từ đã có", async () => {
    mockApi({
      ...CATALOG,
      "POST /trade/sales": { __status: 409, code: "invoice_duplicate", message_vi: "Hóa đơn C26TBB số 201 đã có trên chứng từ PKT00007.", details: { voucher_id: "s7", voucher_no: "PKT00007", can_accept: false } },
    });
    renderApp(<><TradeForm target={{ kind: "sale" }} /><AskHost /></>);
    await fill();
    save();
    const alert = await screen.findByRole("alert");
    expect(alert.textContent).toContain("PKT00007");
    expect(within(alert).getByRole("button", { name: "Mở chứng từ đó" })).toBeTruthy();
  });
});
