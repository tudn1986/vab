import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { ApiError } from "../src/api";
import { AskHost } from "../src/components/Ask";
import { DataTable } from "../src/components/DataTable";
import { QuickFind } from "../src/components/QuickFind";
import { fitTabs, TabBar } from "../src/components/TabBar";
import { MODULES } from "../src/components/Shell";
import { VoucherForm } from "../src/components/VoucherForm";
import { defaultPeriod, loadSteps, monthsOf } from "../src/modules/ClosingSteps";
import { TrialBalanceView } from "../src/modules/Books";
import { ObjectsView } from "../src/modules/Catalog";
import { quickHits } from "../src/quickfind";
import { reportCatalog } from "../src/reportcat";
import { SCREENS } from "../src/screens";
import { CATALOG, find, mockApi, renderApp } from "./helpers";

beforeEach(() => { sessionStorage.clear(); localStorage.clear(); history.replaceState(null, "", "#"); });
afterEach(cleanup);

describe("thanh tab", () => {
  it("đủ chỗ thì hiện hết; thiếu chỗ thì phần dư vào Thêm, tab đang mở luôn được giữ", () => {
    expect([...fitTabs([100, 100, 100], 0, 300, 80)]).toEqual([0, 1, 2]);
    expect([...fitTabs([100, 100, 100, 100], 0, 330, 80)].sort()).toEqual([0, 1]);
    expect([...fitTabs([100, 100, 100, 100], 3, 330, 80)].sort()).toEqual([0, 3]);
    expect([...fitTabs([100, 100], 1, 150, 80)]).toEqual([1]);
  });
  it("khung hẹp: nút Thêm chia nhóm, bấm là mở trang; trang trùng không chiếm chỗ", () => {
    const w = vi.spyOn(HTMLElement.prototype, "offsetWidth", "get").mockReturnValue(94), c = vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockReturnValue(500);
    const go = vi.fn();
    render(<TabBar tabs={SCREENS.buy} value="list" onChange={go} />);
    expect(screen.queryByText("Nhà cung cấp")).toBeNull();
    expect(screen.queryByText("Đối chiếu công nợ")).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: /Thêm/ }));
    const menu = screen.getByRole("menu");
    expect(within(menu).getByText("Công nợ")).toBeTruthy();
    fireEvent.click(within(menu).getByRole("menuitem", { name: "Đối chiếu công nợ" }));
    expect(go).toHaveBeenCalledWith("recon");
    w.mockRestore(); c.mockRestore();
  });
});

describe("Ctrl+K", () => {
  it("mọi trang con: gõ tên trang (kèm tên phân hệ nếu trùng tên) thì mở được trong tối đa 3 phím", () => {
    const cats = reportCatalog("TT99");
    const far: string[] = [];
    for (const [mod, list] of Object.entries(SCREENS)) for (const s of list) {
      if (s.dup) continue;
      const m = MODULES.find((x) => x.id === mod)!.label;
      const at = (q: string) => quickHits(q, MODULES, cats, []).flatMap((g) => g.hits).findIndex((h) => h.hash === `/${mod}/${s.id}`);
      const best = [s.label, `${s.label} ${m}`].map(at).filter((n) => n >= 0);
      if (!best.length || Math.min(...best) > 2) far.push(`${mod}/${s.id}`);
    }
    expect(far).toEqual([]);
  });
  it("gõ là có kết quả, mũi tên và Enter mở; số chứng từ thì Enter tìm chứng từ", async () => {
    const calls = mockApi({ ...CATALOG, "GET /company": {}, "GET /vouchers": [] });
    const ref = { current: null as HTMLInputElement | null }, vouchers = vi.fn();
    renderApp(<QuickFind inputRef={ref} modules={MODULES} onModule={() => undefined} onVouchers={vouchers} />);
    await waitFor(() => expect(find(calls, "GET /objects")).toHaveLength(1));
    const box = screen.getByRole("combobox");
    fireEvent.change(box, { target: { value: "khau hao" } });
    expect(screen.getByRole("group", { name: "Màn hình" })).toBeTruthy();
    fireEvent.keyDown(box, { key: "Enter" });
    expect(location.hash).toBe("#/assets/runs");
    expect((box as HTMLInputElement).value).toBe("");
    fireEvent.change(box, { target: { value: "binh minh" } });
    expect(await screen.findByText("NCC1 Công ty Bình Minh")).toBeTruthy();
    fireEvent.keyDown(box, { key: "Escape" });
    expect(screen.queryByRole("listbox")).toBeNull();
    fireEvent.change(box, { target: { value: "PC2026-00012" } });
    fireEvent.keyDown(box, { key: "Enter" });
    expect(vouchers).toHaveBeenCalledWith("PC2026-00012");
  });
});

describe("lưới, danh mục, sổ", () => {
  it("cột số: dấu sắp nằm trước chữ để tiêu đề thẳng hàng với số", () => {
    render(<DataTable cols={[{ key: "a", title: "Tên" }, { key: "b", title: "Tiền", align: "right" }]} rows={[{ a: "x", b: 2 }, { a: "y", b: 1 }]} rowKey={(r) => r.a} />);
    const b = screen.getByRole("button", { name: /^Tiền/ });
    fireEvent.click(b);
    expect(b.textContent).toBe("▲Tiền");
    expect(b.closest("th")!.className).toContain("numhd");
  });
  it("tìm không dấu trong danh mục đối tượng", async () => {
    mockApi({ ...CATALOG, "GET /catalog/ext/object": [], "GET /company": {} });
    renderApp(<ObjectsView kind="supplier" />);
    await screen.findByText("Công ty Bình Minh");
    const box = screen.getByPlaceholderText(/^Tìm/);
    fireEvent.change(box, { target: { value: "binh minh" } });
    expect(screen.getByText("Công ty Bình Minh")).toBeTruthy();
    fireEvent.change(box, { target: { value: "zzz" } });
    expect(screen.queryByText("Công ty Bình Minh")).toBeNull();
  });
  it("bảng cân đối lệch: báo ở đầu trang, nói lệch bao nhiêu", async () => {
    mockApi({ ...CATALOG, "GET /company": {}, "GET /reports/print-header": {}, "GET /reports/trial-balance": { rows: [], balanced: false, totals: { open_debit: 5, open_credit: 5, period_debit: 1500000, period_credit: 1000000, close_debit: 9, close_credit: 9 } } });
    renderApp(<TrialBalanceView />);
    expect((await screen.findByRole("alert")).textContent).toContain("Bảng không cân: phát sinh Nợ lớn hơn 500.000");
  });
});

describe("chân form chung", () => {
  it("xem phiếu nháp: Đóng, Xóa bên trái; việc chính Ghi sổ ở ngoài cùng bên phải", async () => {
    const view = { voucher: { id: "v1", voucher_type: "PC", voucher_no: "PC001", voucher_date: "2026-12-05", posting_date: "2026-12-05", memo: "Chi", object_id: null, version: 1, status: "draft", lines: [] }, allowed_actions: ["post", "cancel"], warnings: [] };
    mockApi({ ...CATALOG, "GET /company": {}, "GET /vouchers/v1": view, "GET /vouchers/v1/cash-item": { item: "" }, "GET /cash-items": [], "GET /dimensions": [], "GET /currencies": [] });
    renderApp(<><VoucherForm target={{ type: "PC", id: "v1" }} /><AskHost /></>);
    await screen.findByRole("button", { name: "Ghi sổ" });
    const names = (c: string) => [...document.querySelectorAll(`${c} button`)].map((b) => b.textContent!.trim());
    expect(names(".vfoot-left")).toEqual(["Đóng", "Xóa", "Hủy chứng từ"]);
    expect(names(".vfoot-right").slice(-3)).toEqual(["Thêm mới", "Sửa", "Ghi sổ"]);
    expect(document.querySelectorAll(".vfoot .btn.primary")).toHaveLength(1);
  });
});

describe("việc cuối kỳ", () => {
  const P = (id: string, start: string, end: string, locked = false) => ({ id, fiscal_year_id: "y", number: 1, start, end, locked, locked_at: null, lock_reason: null });
  const list = [P("11", "2026-11-01", "2026-11-30"), P("12", "2026-12-01", "2026-12-31"), P("1", "2027-01-01", "2027-01-31")];
  it("kỳ mở sẵn: đầu tháng thì là kỳ trước; tháng của kỳ quý", () => {
    expect(defaultPeriod(list, "2026-12-26")!.id).toBe("12");
    expect(defaultPeriod(list, "2026-12-10")!.id).toBe("11");
    expect(defaultPeriod([], "2026-12-10")).toBeUndefined();
    expect(monthsOf({ start: "2026-11-01", end: "2027-01-31" })).toEqual(["2026-11", "2026-12", "2027-01"]);
  });
  const run = async (data: Record<string, unknown>) => {
    const s = await loadSteps(list[1], (async (p: string) => { const v = data[p]; if (v === undefined) throw new ApiError(403, "Không có quyền"); return v; }) as never);
    return Object.fromEntries(s.map((x) => [x.id, x.state]));
  };
  it("mỗi bước theo số liệu; không đọc được thì là chưa rõ, không báo đã xong", async () => {
    expect(await run({ "/assets/runs": [{ month: "2026-12", total: 5 }], "/payroll/runs": [{ month: "2026-12", status: "posted" }], "/stock/summary": [{ item: "H1", out_qty: "1", provisional: false }], "/fx-revaluation/state": { state: "done", message: "Đã đánh giá lại" }, "/closing/preview": { lines: [] }, "/periods/12/pre-close-check": { blocking: 0, warnings: 0 } }))
      .toEqual({ assets: "done", payroll: "done", costing: "done", fx: "done", carry: "done", check: "done", lock: "todo" });
    expect(await run({ "/assets/runs": [], "/assets/runs/preview": { lines: [1] }, "/payroll/runs": [{ month: "2026-12", status: "draft" }], "/stock/summary": [{ item: "H1", out_qty: "1", provisional: true }], "/fx-revaluation/state": { state: "pending", message: "Còn 1 khoản lệch tỷ giá" }, "/closing/preview": { lines: [1] }, "/periods/12/pre-close-check": { blocking: 0, warnings: 2 } }))
      .toEqual({ assets: "todo", payroll: "todo", costing: "todo", fx: "todo", carry: "todo", check: "warn", lock: "todo" });
    expect(await run({})).toEqual({ assets: "unknown", payroll: "unknown", costing: "unknown", fx: "unknown", carry: "unknown", check: "unknown", lock: "todo" });
  });
});
