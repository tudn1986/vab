import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { App, defaultTab, readHash, Workspace as ClassicWorkspace } from "../src/App";
import { AskHost } from "../src/components/Ask";
import { Workspace } from "../src/modern/components/Workspace";
import { VoucherList } from "../src/modules/VoucherList";
import { LedgerView } from "../src/modules/Books";
import { StockDocList } from "../src/modules/StockDocs";
import { initSkin, savedSkin, setSkin, skin, SKIN_KEY, useModern } from "../src/skin";
import { AppProvider } from "../src/store";
import type { Me } from "../src/types";
import { CATALOG, find, ME, mockApi } from "./helpers";

beforeEach(async () => { sessionStorage.clear(); localStorage.clear(); history.replaceState(null, "", "#/cash/list"); await setSkin("modern"); });
afterEach(async () => { cleanup(); vi.restoreAllMocks(); await setSkin("classic"); localStorage.clear(); });

const R = (id: string, no: string, memo: string, total: number, extra: Record<string, unknown> = {}) => ({ id, voucher_no: no, voucher_type: no.startsWith("PT") ? "PT" : "PC", posting_date: "2026-03-02", voucher_date: "2026-03-02", memo, status: "posted", total, debit_account: "111", credit_account: "511", object_name: "", currency: "VND", ...extra });
const PAGE = {
  rows: [R("v1", "PT001", "Thu tiền bán hàng", 20_000_000), R("v2", "PC001", "Chi trả tiền điện", 900_000), R("v3", "PC002", "Tạm ứng", 300_000, { status: "draft" })],
  total: 3, vouchers: 3, lines: 3,
  totals: { posted_receipt: 20_000_000, posted_payment: 900_000, posted_other: 0, unposted_receipt: 0, unposted_payment: 300_000, unposted_other: 0, unposted_count: 1, cancelled_count: 0, sums: {} }, status_counts: { posted: 2, draft: 1 },
};
const ROUTES = { ...CATALOG, "GET /vouchers/grid": PAGE, "GET /view-templates": [], "GET /view-templates/default": { screen: "x", key: "" } };
const mount = (ui: React.ReactNode, me: Me = ME) => render(<AppProvider me={me} company="Công ty thử" onLogout={() => {}} pageOf={readHash}>{ui}</AppProvider>);
const limited = (g: Record<string, number>): Me => ({ ...ME, is_admin: false, grants: Object.entries(g).map(([f, a]) => ({ function: f, actions: a })) });

describe("chọn giao diện", () => {
  it("chưa chọn gì hoặc giá trị cũ classic/lạ thì luôn là VAB Modern", async () => {
    localStorage.clear();
    expect(savedSkin()).toBe("modern");
    expect(localStorage.getItem(SKIN_KEY)).toBe("modern");
    localStorage.setItem(SKIN_KEY, "classic");
    expect(savedSkin()).toBe("modern");
    localStorage.setItem(SKIN_KEY, "giao-dien-la");
    expect(savedSkin()).toBe("modern");
    await initSkin();
    expect(skin()).toBe("modern");
  });
  it("chọn Modern thì nhớ trên máy, có dấu ở trang; về Classic thì bỏ dấu", async () => {
    expect(localStorage.getItem(SKIN_KEY)).toBe("modern");
    expect(document.documentElement.classList.contains("skin-modern")).toBe(true);
    await setSkin("classic");
    expect(document.documentElement.classList.contains("skin-modern")).toBe(false);
    expect(localStorage.getItem(SKIN_KEY)).toBe("classic");
  });
  it("màn mở đầu theo giao diện: Modern mở danh sách, Classic mở Quy trình như cũ", async () => {
    expect(readHash("#/stock")).toEqual(["stock", "summary"]);
    expect(defaultTab("general")).toBe("list");
    expect(defaultTab("reports")).toBe("home");
    await setSkin("classic");
    expect(readHash("#/stock")).toEqual(["stock", "flow"]);
  });
  it("màn đăng nhập chỉ hiện VAB Modern và hiện cổng đang dùng", async () => {
    mockApi({ "GET /data-files": [{ code: "MAU", name: "Công ty thử" }], "GET /start/info": { version: "0.4.1", on_server: true, port: 2945, default_port: 2945, saved_port: 2945, port_warning: null } });
    render(<App />);
    expect(await screen.findByText("VAB Modern")).toBeTruthy();
    expect(screen.queryByText("VAB Classic")).toBeNull();
    expect(screen.getByText(/Cổng sử dụng:/).textContent).toContain("Cổng sử dụng:");
  });
});

function Both() { return useModern() ? <Workspace /> : <ClassicWorkspace />; }
describe("đổi giao diện khi đang làm", () => {
  it("menu người dùng không còn lối chuyển sang VAB Classic", async () => {
    mockApi(ROUTES);
    mount(<Both />);
    await screen.findByText("Chi trả tiền điện");
    fireEvent.click(screen.getByRole("button", { name: /^Người dùng/ }));
    expect(screen.queryByRole("menuitem", { name: "Dùng VAB Classic" })).toBeNull();
    expect(skin()).toBe("modern");
  });
});

describe("khung Modern", () => {
  it("phân hệ thiếu quyền: vẫn thấy, có khóa, bấm thì nói cần quyền gì và không chuyển màn", async () => {
    mockApi(ROUTES);
    mount(<Workspace />, limited({ cash_receipt: 1, cash_payment: 1 }));
    await screen.findByText("Chi trả tiền điện");
    const pay = document.querySelector<HTMLAnchorElement>('.m-nav a[href="#/payroll"]')!;
    expect(pay.getAttribute("aria-disabled")).toBe("true");
    fireEvent.click(pay);
    expect(await screen.findByText(/^Tiền lương: Cần quyền/)).toBeTruthy();
    expect(location.hash).toContain("/cash/list");
    const add = document.querySelector<HTMLButtonElement>(".splitbtn .btn.primary")!;
    expect(add.disabled).toBe(true);
    expect(add.title).toBe("Cần quyền Thu tiền mặt: Thêm.");
  });
  it("mở thẳng địa chỉ của màn thiếu quyền: hiện màn nói thiếu quyền, không gọi lõi lấy số", async () => {
    history.replaceState(null, "", "#/general/closing");
    const calls = mockApi(ROUTES);
    mount(<Workspace />, limited({ cash_receipt: 1 }));
    expect(await screen.findByText("Bạn chưa có quyền xem màn này")).toBeTruthy();
    expect(calls.some((c) => c.key === "GET /periods")).toBe(false);
  });
  it("Ctrl+K mở ô tìm; gõ, mũi tên, Enter mở màn; Esc đóng", async () => {
    mockApi({ ...ROUTES, "GET /vouchers": [] });
    mount(<Workspace />);
    await screen.findByText("Chi trả tiền điện");
    fireEvent.keyDown(window, { key: "k", ctrlKey: true });
    const box = await screen.findByRole("combobox", { name: /Tìm phân hệ/ });
    fireEvent.change(box, { target: { value: "kiem ke quy" } });
    fireEvent.keyDown(box, { key: "Enter" });
    await waitFor(() => expect(location.hash).toContain("/cash/count"));
    expect(screen.queryByRole("dialog", { name: "Tìm mọi thứ" })).toBeNull();
    fireEvent.keyDown(window, { key: "k", ctrlKey: true });
    await screen.findByRole("dialog", { name: "Tìm mọi thứ" });
    fireEvent.keyDown(window, { key: "Escape" });
    await waitFor(() => expect(screen.queryByRole("dialog", { name: "Tìm mọi thứ" })).toBeNull());
  });
});

describe("danh sách Modern", () => {
  const open = async () => { const calls = mockApi(ROUTES); mount(<><VoucherList types={["PT", "PC"]} addLabel="Thu tiền" /><AskHost /></>); await screen.findByText("Chi trả tiền điện"); return calls; };
  it("chân danh sách có số chứng từ và tổng do lõi tính; chip trạng thái có số đếm", async () => {
    await open();
    const foot = document.querySelector(".m-foot")!.textContent!;
    expect(foot).toContain("3 chứng từ");
    expect(foot).toContain("Đã ghi sổ: thu 20.000.000, chi 900.000");
    expect(foot).toContain("Chưa ghi sổ: thu 0, chi 300.000");
    expect(screen.getByRole("button", { name: "Đã ghi sổ2" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Chưa ghi sổ1" })).toBeTruthy();
  });
  it("lệnh hàng loạt luôn thấy: chưa chọn thì mờ, chọn thì sáng và ghi số", async () => {
    await open();
    const post = screen.getByRole("button", { name: "Ghi sổ" }) as HTMLButtonElement;
    expect(post.disabled).toBe(true);
    fireEvent.click(screen.getAllByRole("checkbox", { name: "Chọn dòng" })[2]);
    expect((screen.getByRole("button", { name: "Ghi sổ (1)" }) as HTMLButtonElement).disabled).toBe(false);
    expect((screen.getByRole("button", { name: "Bỏ ghi (0)" }) as HTMLButtonElement).disabled).toBe(true);
    expect(document.querySelector(".m-foot")!.textContent).toContain("Đã chọn 1 chứng từ");
  });
  it("Shift+mũi tên chọn dải; Shift+Enter mở xem nhanh, Esc đóng; không gọi lệnh ghi nào", async () => {
    const calls = await open();
    const grid = document.querySelector<HTMLElement>(".m-list table.grid")!;
    grid.focus();
    fireEvent.keyDown(grid, { key: "ArrowDown" });
    fireEvent.keyDown(grid, { key: "ArrowDown", shiftKey: true });
    expect(document.querySelector(".m-foot")!.textContent).toContain("Đã chọn 2 chứng từ");
    fireEvent.keyDown(grid, { key: "Enter", shiftKey: true });
    expect(await screen.findByRole("complementary", { name: "Xem nhanh PC001" })).toBeTruthy();
    fireEvent.keyDown(window, { key: "Escape" });
    await waitFor(() => expect(screen.queryByRole("complementary")).toBeNull());
    expect(calls.filter((c) => !c.key.startsWith("GET")).length).toBe(0);
  });
  it("ẩn hàng lọc cột thì nhớ lại; đổi trạng thái giữ kỳ", async () => {
    const calls = await open();
    expect(document.querySelector(".filterrow")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Lọc cột" }));
    expect(document.querySelector(".filterrow")).toBeNull();
    const from = find(calls, "GET /vouchers/grid").at(-1)!.url.searchParams.get("from");
    fireEvent.click(screen.getByRole("button", { name: "Nháp1" }));
    await waitFor(() => expect(find(calls, "GET /vouchers/grid").at(-1)!.url.searchParams.get("status")).toBe("draft"));
    expect(find(calls, "GET /vouchers/grid").at(-1)!.url.searchParams.get("from")).toBe(from);
  });
  it("ô kỳ là một nút: chọn Quý này là lọc và đóng khung", async () => {
    const calls = await open();
    fireEvent.click(document.querySelector(".m-range")!);
    fireEvent.click(await screen.findByRole("button", { name: "Năm nay" }));
    await waitFor(() => expect(find(calls, "GET /vouchers/grid").at(-1)!.url.searchParams.get("from")).toMatch(/-01-01$/));
    expect(document.querySelector(".m-rangebox")).toBeNull();
  });
});

describe("sổ, báo cáo và phiếu kho", () => {
  it("đầu sổ viết thường, ghi phạm vi; bản in đúng mẫu còn nguyên", async () => {
    history.replaceState(null, "", "#/general/ledger?account=111");
    mockApi({ ...CATALOG, "GET /ledger/111": { account: "111", opening_debit: 0, opening_credit: 0, closing_debit: 0, closing_credit: 0, lines: [], total_debit: 0, total_credit: 0 } });
    mount(<LedgerView />);
    expect(await screen.findByRole("heading", { name: /^Sổ cái/ })).toBeTruthy();
    expect(document.querySelector(".m-rh")!.textContent).toContain("Phạm vi: Toàn công ty");
    expect(document.querySelector(".m-printhead .rh-title")!.textContent).toMatch(/^SỔ CÁI/);
    await userEvent.click(screen.getByRole("button", { name: "Bản in" }));
    expect(document.querySelector(".report-print")).toBeTruthy();
    expect(document.querySelector(".m-rh")).toBeNull();
  });
  it("phiếu kho: chip trạng thái, nút Ghi sổ mờ tới khi chọn phiếu nháp", async () => {
    const S = (key: string, status: string) => ({ key, id: 1, kind: "receipt", doc_no: key, date: "2026-12-20", status, source: "slip", reason_name: "Nhập khác", warehouse: "K1", to_warehouse: "", object_code: "", object_name: "", person: "", memo: "", lines: 1, contra_accounts: "", amount: 100 });
    mockApi({ ...CATALOG, "GET /stock/docs": [S("NK01", "draft"), S("NK02", "posted")] });
    mount(<StockDocList kind="receipt" />);
    await screen.findByText("NK01");
    expect(screen.getByRole("button", { name: "Còn hiệu lực2" })).toBeTruthy();
    expect((screen.getByRole("button", { name: "Ghi sổ" }) as HTMLButtonElement).disabled).toBe(true);
    const row = screen.getByText("NK01").closest("tr")!;
    fireEvent.click(within(row).getByRole("checkbox"));
    expect((screen.getByRole("button", { name: "Ghi sổ (1)" }) as HTMLButtonElement).disabled).toBe(false);
  });
});

describe("Tổng quan theo quyền", () => {
  it("không có quyền Báo cáo: vẫn lập nhanh được theo quyền, không thấy số, không gọi lõi lấy số", async () => {
    history.replaceState(null, "", "#/dashboard");
    const calls = mockApi(ROUTES);
    mount(<Workspace />, limited({ cash_receipt: 3 }));
    expect(await screen.findByText(/^Số liệu tổng quan cần quyền Báo cáo/)).toBeTruthy();
    expect((screen.getByRole("button", { name: "Phiếu thu" }) as HTMLButtonElement).disabled).toBe(false);
    expect((screen.getByRole("button", { name: "Phiếu chi" }) as HTMLButtonElement).title).toBe("Cần quyền Chi tiền mặt: Thêm.");
    expect(calls.some((c) => c.key.includes("/reports/"))).toBe(false);
  });
});

describe("Màn đăng nhập", () => {
  it("chữ giới thiệu chỉ còn một dòng; hình nền không bị cắt", async () => {
    const [{ readFileSync }, src] = [await import("node:fs"), "src/"];
    const page = readFileSync(src + "Login.tsx", "utf8"), css = readFileSync(src + "styles.css", "utf8");
    const art = /<div className="loginart">([\s\S]*?)<\/div>\s*<\/div>/.exec(page)![1].replace(/<[^>]+>/g, "").trim();
    expect(art).toBe("V VAB - Phần mềm kế toán miễn phí");
    expect(/\.loginart \{[^}]*nen-dang-nhap\.svg"\) right bottom \/ contain/.test(css)).toBe(true);
  });
});
