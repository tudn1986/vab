import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { readHash } from "../src/App";
import { AskHost } from "../src/components/Ask";
import { CustomerDebtDialog } from "../src/components/PurchaseTools";
import { RangeBar } from "../src/components/RangeBar";
import { RenumberDialog } from "../src/components/Renumber";
import { RowCancel } from "../src/components/RowCancel";
import { ToastHost } from "../src/components/Toast";
import { useLater } from "../src/later";
import { RolesView } from "../src/modules/Admin";
import { AssetRuns } from "../src/modules/Assets";
import { CashItemsView } from "../src/modules/CashItems";
import { OpeningScreen } from "../src/modules/Opening";
import { CashCountScreen, ExchangeRatesScreen } from "../src/modules/Periodic";
import { TaxModule } from "../src/modules/Tax";
import { setSkin } from "../src/skin";
import { AppProvider } from "../src/store";
import type { Me } from "../src/types";
import { CATALOG, fail, find, ME, mockApi } from "./helpers";

beforeEach(async () => { sessionStorage.clear(); localStorage.clear(); history.replaceState(null, "", "#/tax/gtgt"); await setSkin("modern"); });
afterEach(async () => { cleanup(); vi.restoreAllMocks(); await setSkin("classic"); localStorage.clear(); });
const noop = () => {};
const mount = (ui: React.ReactNode) => render(<AppProvider me={{ ...ME, is_admin: true } as Me} company="Công ty thử" onLogout={noop} pageOf={readHash}><AskHost /><ToastHost />{ui}</AppProvider>);

describe("danh mục", () => {
  const item = { id: "i1", code: "THU1", name: "Thu bán hàng", kind: "thu", b03: "", note: "", active: true, vouchers: 0 };
  it("DM-06: hỏi xóa mục thu chi thì con trỏ đứng ở nút Thôi, nút xóa màu đỏ", async () => {
    const calls = mockApi({ ...CATALOG, "GET /cash-items": [item] });
    mount(<CashItemsView />);
    const u = userEvent.setup();
    fireEvent.doubleClick(await screen.findByText("Thu bán hàng"));
    const del = await screen.findByRole("button", { name: "Xóa" });
    expect(del.className).toContain("danger");
    await u.click(del);
    const dlg = await screen.findByRole("alertdialog");
    expect(document.activeElement).toBe(within(dlg).getByRole("button", { name: "Thôi" }));
    await u.keyboard("{Enter}");
    expect(calls.some((c) => c.key.startsWith("DELETE"))).toBe(false);
  });
  it("DM-08: mở dòng nạp lên ô nhập; ghi đè tỷ giá cùng ngày thì hỏi trước", async () => {
    const calls = mockApi({ ...CATALOG, "GET /currencies": [{ code: "USD", name: "Đô la Mỹ", active: true }], "GET /exchange-rates": [{ currency: "USD", date: "2026-12-01", rate: "26000" }], "PUT /exchange-rates": {} });
    mount(<ExchangeRatesScreen />);
    fireEvent.doubleClick(await screen.findByText("26.000"));
    const box = screen.getByPlaceholderText("Tỷ giá") as HTMLInputElement;
    expect(box.value).toBe("26000");
    fireEvent.change(box, { target: { value: "26500" } });
    const u = userEvent.setup();
    await u.click(screen.getByRole("button", { name: "Cất tỷ giá" }));
    const dlg = await screen.findByRole("alertdialog");
    expect(dlg.textContent).toContain("đang là 26.000");
    expect(find(calls, "PUT /exchange-rates")).toHaveLength(0);
    await u.click(within(dlg).getByRole("button", { name: "Thay tỷ giá" }));
    await waitFor(() => expect(find(calls, "PUT /exchange-rates")).toHaveLength(1));
  });
});

describe("chứng từ, công nợ", () => {
  it("TI-12: hộp sửa số có nút Thôi, không gọi là Hủy", () => {
    mockApi(CATALOG);
    mount(<RenumberDialog id="v1" current="PC001" version={1} posted={false} onClose={noop} onDone={noop} />);
    expect(screen.getByRole("button", { name: "Thôi" })).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Hủy" })).toBeNull();
  });
  it("MH-10: nút hủy cuối dòng có chữ, bấm không mở dòng", () => {
    const row = vi.fn(), cancel = vi.fn();
    render(<div onClick={row}><RowCancel what="Hủy chứng từ" onClick={cancel} /></div>);
    const b = screen.getByRole("button", { name: "Hủy chứng từ" });
    expect(b.textContent).toBe("Hủy");
    fireEvent.click(b);
    expect([cancel.mock.calls.length, row.mock.calls.length]).toEqual([1, 0]);
  });
  it("MH-13: báo cáo đến một ngày chỉ có ô Đến ngày", () => {
    render(<RangeBar value={{ key: "month", from: "2026-12-01", to: "2026-12-31" }} onChange={noop} asOf />);
    expect(screen.getByLabelText("Đến ngày")).toBeTruthy();
    expect(screen.queryByLabelText("Từ ngày")).toBeNull();
  });
  it("BH-02: công nợ khách hàng lấy từ báo cáo công nợ theo hóa đơn, trừ tiền trả trước", async () => {
    mockApi({ ...CATALOG, "GET /reports/debt-invoices": { account: "131", as_of: "2026-12-27", rows: [{ voucher_no: "BH01", date: "2026-12-01", invoice_no: "5", due_date: "", amount: 1_000_000, paid: 0, open: 1_000_000, overdue_days: 0 }], prepaid: [], total_open: 1_000_000, total_prepaid: 300_000 } });
    mount(<CustomerDebtDialog partner="KH1" name="Công ty An Phát" date="2026-12-27" onClose={noop} />);
    expect(await screen.findByText(/còn phải thu 700\.000/)).toBeTruthy();
    expect(screen.getByText("BH01")).toBeTruthy();
  });
  it("BC-05: ô lọc gõ tay chờ 400 ms rồi mới đổi điều kiện", () => {
    vi.useFakeTimers();
    try {
      const T = ({ v }: { v: string }) => <p>{useLater(v)}</p>;
      const r = render(<T v="6" />);
      for (const v of ["62", "621", "621,6"]) r.rerender(<T v={v} />);
      expect(screen.getByText("6")).toBeTruthy();
      vi.useRealTimers();
    } finally { vi.useRealTimers(); }
  });
});

describe("kỳ, thuế, tài sản, quyền", () => {
  it("TX-06: doanh nghiệp khai theo quý thì tờ khai mở sẵn quý này", async () => {
    const calls = mockApi({ ...CATALOG, "GET /company": { vat_period: "quarter", regime: "tt99" } });
    mount(<TaxModule tab="gtgt" setTab={noop} go={noop} />);
    await waitFor(() => { const q = calls.filter((c) => c.key === "GET /reports/vat/return-01gtgt").at(-1)!.url.searchParams; expect(["01", "04", "07", "10"]).toContain(q.get("from")!.slice(5, 7)); expect(Number(q.get("to")!.slice(5, 7)) - Number(q.get("from")!.slice(5, 7))).toBe(2); });
  });
  it("TS-02: chỉ tháng đã tính gần nhất có nút Hủy", async () => {
    const run = (month: string) => ({ month, assets: 1, total: 1000, vouchers: ["PKT" + month] });
    mockApi({ ...CATALOG, "GET /assets/runs": [run("2026-10"), run("2026-11")], "GET /assets/runs/preview": { lines: [], total: 0 } });
    mount(<AssetRuns />);
    await screen.findByText("2026-11");
    expect(screen.getAllByRole("button", { name: "Hủy" })).toHaveLength(1);
    expect(screen.getByRole("button", { name: "Hủy" }).closest("tr")!.textContent).toContain("2026-11");
  });
  it("HT-04: chọn cả dòng, cả cột; nói vai trò gán cho bao nhiêu người", async () => {
    const calls = mockApi({ ...CATALOG, "GET /roles": [{ code: "kt", name: "Kế toán viên", is_admin: false, grants: [] }], "GET /users": [{ id: "1", username: "a", display_name: "A", is_admin: false, self_posting: false, active: true, roles: ["kt"] }], "PUT /roles/kt": {} });
    mount(<RolesView />);
    const u = userEvent.setup();
    await u.click(await screen.findByText("kt"));
    expect(await screen.findByText(/đang gán cho 1 người dùng/)).toBeTruthy();
    await u.click(screen.getByRole("button", { name: "Xem" }));
    const seeAll = () => (screen.getAllByRole("checkbox", { name: /: Xem$/ }) as HTMLInputElement[]).filter((x) => !x.disabled);
    expect(seeAll().every((x) => x.checked)).toBe(true);
    await u.click(screen.getByRole("button", { name: "Xem" }));
    expect(seeAll().some((x) => x.checked)).toBe(false);
    expect(find(calls, "PUT /roles/kt")).toHaveLength(0);
  });
  it("TH-04: lỗi số dư nêu số dòng trong thẻ đang chứa dòng đó", async () => {
    const L = (code: string, amount: number) => ({ account_id: "a" + code, account_code: code, account_name: code, side: "debit", amount, object_id: null, object_code: null, object_name: null, currency: null, original: null, rate: null });
    const calls = mockApi({ ...CATALOG, "GET /opening": { date: "2026-01-01", entry_no: 1, has_postings: false, lines: [L("1111", 500), L("1561", 300), L("131", 800)], stock: [], checks: [], debit_total: 1600, credit_total: 0 }, "GET /currencies": [] });
    mount(<OpeningScreen />);
    const box = await screen.findByDisplayValue("500");
    fireEvent.change(box, { target: { value: "900" } });
    fireEvent.blur(box);
    await userEvent.setup().click(screen.getByRole("button", { name: "Ghi số dư" }));
    expect(await screen.findByText("Dòng 1: TK 131 cần chọn đối tượng.")).toBeTruthy();
    expect(await screen.findByDisplayValue("800")).toBeTruthy();
    expect(find(calls, "POST /opening")).toHaveLength(0);
  });
  it("Xuất Excel bị lõi từ chối thì báo ngay trong hộp, không im lặng", async () => {
    const cc = { id: 7, count_no: "KKQ1", date: "2026-12-20", gl_account: "1111", status: "confirmed", counted: 1000, book_balance: 1000, book_now: 1000, difference: 0, stale: false, denominations: [], other_amount: 1000, counter: "", treasurer: "", accountant: "", explanation: "", resolution: "", surplus_account: "", shortage_account: "" };
    mockApi({ ...CATALOG, "GET /cash-counts": [cc], "GET /cash-counts/book-balance": { balance: 1000 }, "GET /cash-counts/7/export": fail(403, "forbidden", "Cần quyền In, xuất") });
    mount(<CashCountScreen />);
    const u = userEvent.setup();
    await u.dblClick(await screen.findByText("KKQ1"));
    await u.click(await screen.findByRole("button", { name: "Xuất Excel" }));
    expect(await screen.findByText(/Cần quyền In, xuất/)).toBeTruthy();
  });
});
