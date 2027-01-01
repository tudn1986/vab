import { createHash } from "node:crypto";
import { act, cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { isAiKey } from "../src/a11y";
import { sha256 } from "../src/ai";
import { setReportBranch } from "../src/api";
import { accountHits } from "../src/quickfind";
import { paletteHits } from "../src/modern/palette";
import { PrintHead } from "../src/modules/Books";
import { AskHost } from "../src/components/Ask";
import { AssistantPanel } from "../src/components/Assistant";
import { rangeFrom } from "../src/drill";
import { initRange } from "../src/components/RangeBar";
import { auditKindsOf } from "../src/modules/SystemTools";
import { BankRecView } from "../src/modules/BankRec";
import { AccountsView } from "../src/modules/Catalog";
import { ItemsCatalogView } from "../src/modules/CatalogMore";
import { CatalogPage } from "../src/modules/CatalogHome";
import { InboxView, noVoucherReason, splitInbox, type InboxRow } from "../src/modules/Inbox";
import { splitError } from "../src/modules/ObjectSplit";
import { PayrollRuns, withoutPayroll } from "../src/modules/Payroll";
import { ExchangeRatesScreen } from "../src/modules/Periodic";
import { TaxModule, groupByRate } from "../src/modules/Tax";
import { TransferScreen } from "../src/modules/Transfer";
import { AuditView, PoliciesView } from "../src/modules/SystemTools";
import { VoucherList } from "../src/modules/VoucherList";
import { setWorkingRange } from "../src/listing";
import { onePeriod } from "../src/period";
import { dropPrefs, getPref, loadPrefs, setPref } from "../src/prefs";
import { AppProvider } from "../src/store";
import type { AccObject, Me } from "../src/types";
import { CATALOG, find, mockApi, ON_MODERN, renderApp } from "./helpers";
import { render } from "@testing-library/react";

beforeEach(() => { sessionStorage.clear(); localStorage.clear(); dropPrefs(); history.replaceState(null, "", "#"); });
afterEach(() => { cleanup(); dropPrefs(); });
const ADMIN = { username: "sep", display_name: "Sếp", role: "admin", is_admin: true } as unknown as Me;
const asAdmin = (ui: React.ReactNode) => render(<AppProvider me={ADMIN} company="Công ty thử" onLogout={() => {}}>{ui}<AskHost /></AppProvider>);
const withAsk = (ui: React.ReactNode) => renderApp(<>{ui}<AskHost /></>);
const ask = async () => within(await screen.findByRole("alertdialog"));

describe("phần nhỏ dùng chung", () => {
  it("SHA-256 tự tính trùng thư viện chuẩn ở mọi độ dài quanh biên khối", () => {
    for (const n of [0, 1, 3, 55, 56, 57, 63, 64, 65, 119, 120, 1000, 70001]) {
      const b = Uint8Array.from({ length: n }, (_, i) => (i * 31 + n) & 255);
      expect(Buffer.from(sha256(b)).toString("hex")).toBe(createHash("sha256").update(b).digest("hex"));
    }
  });
  it("Alt+T mở Trợ lý, Ctrl+Shift+A trả lại cho Chrome (CH-19)", () => {
    const k = { altKey: false, ctrlKey: false, shiftKey: false, metaKey: false, code: "KeyT" };
    expect(isAiKey({ ...k, altKey: true })).toBe(true);
    expect(isAiKey({ ...k, ctrlKey: true, shiftKey: true, code: "KeyA" })).toBe(false);
  });
  it("tìm nhật ký theo tên hành động tiếng Việt", () => {
    expect(auditKindsOf("bỏ ghi")).toEqual(expect.arrayContaining(["voucher_unposted", "voucher_unpost"]));
    expect(auditKindsOf("")).toEqual([]);
  });
});

describe("tùy chọn theo tài khoản và một kỳ chung (A-22, BC-12)", () => {
  it("nạp từ lõi, lưu lại lên lõi sau một giây, đăng xuất thì bỏ", async () => {
    const calls = mockApi({ "GET /me/prefs": { period: JSON.stringify({ one: true }) }, "PUT /me/prefs/period": { ok: true } });
    await loadPrefs("ketoan");
    expect(onePeriod()).toBe(true);
    setPref("period", { one: false });
    expect(onePeriod()).toBe(false);
    await waitFor(() => expect(find(calls, "PUT /me/prefs/period")).toHaveLength(1), { timeout: 2500 });
    expect(JSON.parse(find(calls, "PUT /me/prefs/period")[0].body.value)).toEqual({ one: false });
    dropPrefs();
    expect(getPref("period")).toBeUndefined();
  });
  it("bật một kỳ thì báo cáo chưa có kỳ trên địa chỉ lấy kỳ đang làm việc; tắt thì về kỳ riêng", () => {
    setWorkingRange({ key: "custom", from: "2026-04-01", to: "2026-04-30" });
    setPref("period", { one: true });
    expect(rangeFrom({}, initRange("year"))).toMatchObject({ from: "2026-04-01", to: "2026-04-30" });
    expect(rangeFrom({ from: "2026-01-01", to: "2026-01-31" }, initRange("year"))).toMatchObject({ from: "2026-01-01" });
    setPref("period", { one: false });
    expect(rangeFrom({}, initRange("year")).from).toMatch(/-01-01$/);
  });
});

describe("Đối chiếu ngân hàng: số dư theo sao kê (TI-07)", () => {
  const rec = (x: object = {}) => ({ account: "1121", currency: "", minor_units: 0, from: "2026-12-01", to: "2026-12-31", book: [], statement: [], book_balance: 900_000, book_unmatched: 0, stmt_unmatched: 0, expected_balance: 1_000_000, stmt_balance: null, balance_difference: null, ...x });
  it("xem chênh lệch trước, bấm Cất mới gửi; chênh lệch hiện trên dải số", async () => {
    let saved = false;
    const calls = mockApi({ ...CATALOG, "GET /bank-accounts": [], "GET /currencies": [], "GET /bank/reconciliation": () => (saved ? rec({ stmt_balance: { as_of: "2026-12-31", balance: 1_050_000, updated_by: "ketoan", updated_at: "2026-12-31T01:00:00Z" }, balance_difference: 50_000 }) : rec()), "PUT /bank/statement-balance": () => { saved = true; return { ok: true }; } });
    renderApp(<BankRecView />);
    const u = userEvent.setup();
    await screen.findByText("900.000");
    if (ON_MODERN) await u.click(screen.getByRole("button", { name: "Sao kê" }));
    await u.click(screen.getByRole(ON_MODERN ? "menuitem" : "button", { name: "Số dư theo sao kê" }));
    const dlg = within(await screen.findByRole("dialog"));
    await u.type(dlg.getByLabelText("Số dư cuối ngày trên sao kê"), "1.050.000");
    expect(dlg.getByText("50.000")).toBeTruthy();
    expect(find(calls, "PUT /bank/statement-balance")).toHaveLength(0);
    await u.click(dlg.getByRole("button", { name: "Cất" }));
    await waitFor(() => expect(find(calls, "PUT /bank/statement-balance")[0].body).toMatchObject({ account: "1121", balance: 1_050_000 }));
    expect(await screen.findByText(/lệch 50.000/)).toBeTruthy();
  });
});

describe("Hóa đơn chờ nhập: bỏ qua hóa đơn (TX-04)", () => {
  const inv = (p: Partial<InboxRow>) => ({ direction: "purchase", source: "gdt", portal: "standard", seller_tax_code: "0101", form_no: "1", series: "C26TAA", number: "7", issue_date: new Date().toISOString().slice(0, 10), party_name: "Công ty A", party_tax_code: "0101", net_amount: 100, vat_amount: 10, gross_amount: 110, gdt_status: "5", voucher_no: null, ...p }) as InboxRow;
  it("hóa đơn đã bỏ qua nằm ở nhóm không lập chứng từ, nêu lý do", () => {
    const r = inv({ skipped: { reason: "Mua cho cá nhân", by: "ketoan", at: "2026-12-27" } });
    expect(noVoucherReason(r)).toBe("Bỏ qua: Mua cho cá nhân");
    expect(splitInbox([r, inv({ number: "8" })])).toMatchObject({ pending: [{ number: "8" }], other: [{ number: "7" }] });
  });
  it("bỏ qua cần lý do; đưa về danh sách chờ được", async () => {
    let reason: string | null = null;
    const calls = mockApi({ ...CATALOG, "POST /gdt/booked": [""], "POST /gdt/skipped": () => [reason ? { reason, by: "ketoan", at: "2026-12-27T02:00:00Z" } : null], "PUT /gdt/skipped": (b: { reason: string | null }) => { reason = b.reason; return { ok: true }; } });
    const { container } = withAsk(<InboxView />);
    const ds = JSON.stringify({ format: "vab-hddt-dataset", version: 1, direction: "purchase", coverage: [], invoices: [inv({})] });
    fireEvent.change(container.querySelector('input[accept^=".json"]') as HTMLInputElement, { target: { files: [new File([ds], "HDDT.json", { type: "application/json" })] } });
    const u = userEvent.setup();
    await u.click(await screen.findByRole("button", { name: "Bỏ qua hóa đơn C26TAA-7" }));
    const a = await ask();
    await u.type(a.getByRole("textbox"), "Mua cho cá nhân");
    await u.click(a.getByRole("button", { name: "Bỏ qua hóa đơn" }));
    expect(await screen.findByText("Đã bỏ qua hóa đơn C26TAA-7.")).toBeTruthy();
    expect(find(calls, "PUT /gdt/skipped")[0].body).toEqual({ direction: "purchase", keys: [{ seller_tax_code: "0101", series: "C26TAA", number: "7" }], reason: "Mua cho cá nhân" });
    await u.selectOptions(screen.getByLabelText("Hiện"), "other");
    await u.click(await screen.findByRole("button", { name: "Bỏ đánh dấu" }));
    await u.click((await ask()).getByRole("button", { name: "Đưa về danh sách chờ" }));
    await waitFor(() => expect(find(calls, "PUT /gdt/skipped")[1].body.reason).toBeNull());
  });
});

describe("Bảng kê hóa đơn: cộng theo thuế suất (TX-07)", () => {
  const row = (n: string, vat_code: string, base: number, vat: number) => ({ voucher_no: "PM" + n, voucher_id: "v" + n, invoice_date: "2026-12-01", form_no: "1", series: "C26T", number: n, party_name: "A", party_tax_code: "0101", vat_code, base, vat });
  it("xếp KCT, 0, 5, 8, 10; mỗi nhóm một dòng cộng", () => {
    const g = groupByRate([row("1", "10", 100, 10), row("2", "KCT", 50, 0), row("3", "8", 200, 16), row("4", "10", 300, 30)] as never);
    expect(g.map((r) => (r.sub ? `cộng ${r.vat_code} ${r.base} ${r.vat}` : r.number))).toEqual(["2", "cộng KCT 50 0", "3", "cộng 8 200 16", "1", "4", "cộng 10 400 40"]);
  });
  it("mặc định không có dòng cộng nhóm; bật thì có và tổng cuối bảng không đổi", async () => {
    history.replaceState(null, "", "#/tax/input");
    mockApi({ ...CATALOG, "GET /company": { vat_period: "month" }, "GET /reports/vat/invoices": { rows: [row("1", "10", 100, 10), row("2", "8", 200, 16)], total_base: 300, total_vat: 26 } });
    const { container } = renderApp(<TaxModule tab="input" setTab={() => {}} go={() => {}} />);
    await screen.findByText("PM1");
    const total = () => container.querySelector("tfoot")!.textContent;
    const before = total();
    expect(screen.queryByText("Cộng 10%")).toBeNull();
    fireEvent.click(screen.getByRole("checkbox", { name: "Cộng theo thuế suất" }));
    expect(await screen.findByText("Cộng 10%")).toBeTruthy();
    expect(screen.getByText("Cộng 8%")).toBeTruthy();
    expect(total()).toBe(before);
  });
});

describe("Danh mục", () => {
  it("xóa dòng tỷ giá: hỏi, nêu tỷ giá sẽ dùng thay (DM-08)", async () => {
    const calls = mockApi({ ...CATALOG, "GET /currencies": [{ code: "USD", name: "Đô la Mỹ", active: true }], "GET /company": { foreign_enabled: true, functional_currency: "VND" }, "GET /exchange-rates": [{ currency: "USD", date: "2026-12-05", rate: "25400" }, { currency: "USD", date: "2026-12-01", rate: "25300" }], "DELETE /exchange-rates/USD/2026-12-05": { ok: true } });
    withAsk(<ExchangeRatesScreen />);
    const u = userEvent.setup();
    await u.click(await screen.findByRole("button", { name: "Xóa tỷ giá USD ngày 05/12/2026" }));
    const a = await ask();
    expect(a.getByText(/dùng tỷ giá ngày 01\/12\/2026/)).toBeTruthy();
    await u.click(a.getByRole("button", { name: "Xóa" }));
    await waitFor(() => expect(find(calls, "DELETE /exchange-rates/USD/2026-12-05")).toHaveLength(1));
  });
  it("mặt hàng đã có phát sinh: khóa cách tính giá ngay khi mở (DM-12)", async () => {
    mockApi({ ...CATALOG, "GET /stock/items": [{ code: "H1", name: "Bút bi", unit: "hộp", method: "average", active: true, inventory_account: "1561", cogs_account: "632", has_moves: true }, { code: "H2", name: "Giấy", unit: "ram", method: "average", active: true, inventory_account: "1561", cogs_account: "632", has_moves: false }], "GET /catalog/ext/item": [] });
    const { container } = renderApp(<ItemsCatalogView />);
    const open = async (t: string) => { fireEvent.doubleClick((await screen.findByText(t)).closest("tr")!); return (await screen.findByLabelText("Cách tính giá xuất")) as HTMLSelectElement; };
    expect((await open("Bút bi")).disabled).toBe(true);
    fireEvent.click(screen.getAllByRole("button", { name: "Đóng" }).at(-1)!);
    await waitFor(() => expect(container.ownerDocument.querySelector("[aria-label='Cách tính giá xuất']")).toBeNull());
    expect((await open("Giấy")).disabled).toBe(false);
  });
  it("chia số dư: chặn khi chưa chia hết, trùng đối tượng, ngày quá sớm (DM-02)", () => {
    const v = { account: "1388", balance: 900, lines: 2, last_date: "2026-12-10", blocked: "" };
    const r = (object: string, amount: number, side: "D" | "C" = "D") => ({ object, side, amount });
    expect(splitError(v, [], "2026-12-31")).toMatch(/ít nhất một/);
    expect(splitError(v, [r("a", 500)], "2026-12-31")).toBe("Còn 400 dư Nợ chưa chia.");
    expect(splitError(v, [r("a", 500), r("a", 400)], "2026-12-31")).toMatch(/một dòng/);
    expect(splitError(v, [r("a", 1000), r("b", 100, "C")], "2026-12-01")).toMatch(/không sớm hơn 10\/12\/2026/);
    expect(splitError(v, [r("a", 1000), r("b", 100, "C")], "2026-12-31")).toBe("");
  });
  it("bật theo dõi đối tượng trên TK còn số dư: phải chia xong mới đổi (DM-02)", async () => {
    const acc = { id: "a1388", code: "1388", name: "Phải thu khác", active: true, parent: null, object_kind: null, nature: "both", kind: "asset", is_system: false, dim_required: [] };
    const calls = mockApi({ ...CATALOG, "GET /accounts": [acc], "GET /objects": [{ id: "o-nv1", code: "NV1", name: "Lan", kind: "employee", tax_code: "", address: "", active: true }], "GET /catalog/ext/account": [],
      "GET /accounts/a1388/object-split": { account: "1388", balance: 900_000, lines: 2, last_date: "2026-12-10", blocked: "" }, "POST /accounts/a1388/object-split": { ...acc, object_kind: "employee" }, "PUT /accounts/a1388": { ...acc, object_kind: "employee" } });
    withAsk(<AccountsView />);
    const u = userEvent.setup();
    fireEvent.doubleClick((await screen.findByText("Phải thu khác")).closest("tr")!);
    const dlg = within(await screen.findByRole("dialog"));
    const sel = [...document.querySelectorAll<HTMLSelectElement>(".modal select")].find((s) => [...s.options].some((o) => o.value === "employee"))!;
    fireEvent.change(sel, { target: { value: "employee" } });
    await u.click(dlg.getByRole("button", { name: "Cất" }));
    await u.click((await ask()).getByRole("button", { name: "Đổi" }));
    const box = within((await screen.findByText(/Chia số dư TK 1388/)).closest<HTMLElement>("[role=dialog]")!);
    const go = box.getByRole("button", { name: "Ghi chứng từ chia và bật theo dõi" }) as HTMLButtonElement;
    expect(go.disabled).toBe(true);
    const pick = box.getByLabelText("Đối tượng dòng 1");
    await u.click(pick); await u.type(pick, "NV1"); await u.keyboard("{Enter}");
    fireEvent.change(box.getByLabelText("Số tiền dòng 1"), { target: { value: "900000" } });
    await waitFor(() => expect(go.disabled).toBe(false));
    expect(find(calls, "POST /accounts/a1388/object-split")).toHaveLength(0);
    await u.click(go);
    await waitFor(() => expect(find(calls, "PUT /accounts/a1388")).toHaveLength(1));
    expect(find(calls, "POST /accounts/a1388/object-split")[0].body).toMatchObject({ object_kind: "employee", parts: [{ object: "o-nv1", amount: 900_000 }] });
  });
  it.skipIf(ON_MODERN)("Classic: Tiện ích, Cột hiển thị ẩn được cột, cột đầu bắt buộc, nhớ lại", async () => {
    history.replaceState(null, "", "#/catalog/customer");
    mockApi({ ...CATALOG, "GET /catalog/ext/object": [] });
    renderApp(<CatalogPage tab="customer" />);
    const u = userEvent.setup();
    await screen.findByText("Công ty An Phát");
    await u.click(screen.getByRole("button", { name: /Tiện ích/ }));
    await u.click(screen.getByRole("button", { name: "Cột hiển thị" }));
    const boxes = () => within(screen.getByRole("dialog")).getAllByRole("checkbox") as HTMLInputElement[];
    expect(boxes()[0].disabled).toBe(true);
    const free = boxes().findIndex((b) => !b.disabled);
    await u.click(boxes()[free]);
    expect(document.querySelectorAll("th.m-colhide").length).toBe(1);
    expect(getPref("grid")).toBeTruthy();
    await u.click(screen.getByRole("button", { name: "Hiện đủ cột" }));
    expect(document.querySelectorAll("th.m-colhide").length).toBe(0);
  });
});

describe("Danh sách lọc theo bản chất chứng từ", () => {
  it("chuyển tiền nội bộ hỏi lõi theo tài khoản, không theo chữ ở diễn giải (TI-09)", async () => {
    const calls = mockApi({ ...CATALOG, "GET /vouchers": [{ id: "v1", voucher_no: "BN1", voucher_type: "BN", posting_date: "2026-12-01", memo: "Rút tiền về quỹ", amount: 100, status: "posted" }] });
    renderApp(<TransferScreen />);
    expect(await screen.findByText("Rút tiền về quỹ")).toBeTruthy();
    const q = find(calls, "GET /vouchers")[0].url.searchParams;
    expect(q.get("purpose")).toBe("transfer");
    expect(q.get("q")).toBeNull();
  });
  it("thu tiền khách hàng mở ra chỉ phiếu thu nợ 131, bỏ dấu tích thì thấy hết (BH-06)", async () => {
    const calls = mockApi({ ...CATALOG, "GET /vouchers/grid": { rows: [], total: 0, sums: {} } });
    renderApp(<VoucherList types={["PT", "BC"]} purpose="customer_receipt" />);
    await waitFor(() => expect(find(calls, "GET /vouchers/grid").at(-1)?.url.searchParams.get("purpose")).toBe("customer_receipt"));
    fireEvent.click(screen.getByRole("checkbox", { name: "Chỉ thu nợ TK 131" }));
    await waitFor(() => expect(find(calls, "GET /vouchers/grid").at(-1)?.url.searchParams.get("purpose")).toBeNull());
  });
});

describe("Nhật ký tìm trên toàn bộ dữ liệu (A-19)", () => {
  it("gửi chữ, mã hành động, người, kỳ; Tải thêm đi tiếp từ dòng cuối", async () => {
    const mk = (seq: number) => ({ seq, at: "2026-12-01T02:00:00Z", actor: "lan", kind: "voucher_unposted", subject: "PC" + seq, detail: "" });
    const calls = mockApi({ ...CATALOG, "GET /audit/search": (_: unknown, u: URL) => ({ rows: u.searchParams.get("before") ? [mk(1)] : [mk(3), mk(2)], total: 3, all: 90, actors: ["lan", "minh"] }) });
    renderApp(<AuditView />);
    const u = userEvent.setup();
    await screen.findByText("PC3");
    await u.click(screen.getByRole("button", { name: /Tải thêm/ }));
    expect(await screen.findByText("PC1")).toBeTruthy();
    expect(find(calls, "GET /audit/search")[1].url.searchParams.get("before")).toBe("2");
    await u.selectOptions(screen.getByLabelText("Lọc người thực hiện"), "lan");
    await u.type(screen.getByLabelText("Tìm trong nhật ký"), "bỏ ghi");
    await waitFor(() => { const q = find(calls, "GET /audit/search").at(-1)!.url.searchParams; expect(q.get("actor")).toBe("lan"); expect(q.get("kinds")).toContain("voucher_unposted"); expect(q.get("q")).toBe("bỏ ghi"); });
  });
});

describe("Lương", () => {
  const o = (code: string, kind = "employee", active = true) => ({ id: code, code, name: "Tên " + code, kind, tax_code: "", address: "", active }) as unknown as AccObject;
  it("nhân viên trong danh mục chưa có hồ sơ lương (TL-04)", () => {
    expect(withoutPayroll([o("NV1"), o("NV2"), o("KH1", "customer"), o("NV3", "employee", false)], ["NV1"]).map((x) => x.value)).toEqual(["NV2"]);
  });
  it("bảng lương đang mở nằm trên địa chỉ, tải lại vẫn đúng tháng (TL-02)", async () => {
    history.replaceState(null, "", "#/payroll/runs?thang=2026-11");
    const run = (id: number, month: string) => ({ id, month, status: "draft", employees: 1, gross: 1, net: 1, created_by: "a", created_at: "2026-11-30T00:00:00Z" });
    const calls = mockApi({ ...CATALOG, "GET /payroll/runs": [run(6, "2026-12"), run(5, "2026-11")], "GET /payroll/runs/5": { ...run(5, "2026-11"), payments: [], lines: [], totals: {}, warnings: [] } });
    renderApp(<PayrollRuns />);
    await waitFor(() => expect(find(calls, "GET /payroll/runs/5").length).toBeGreaterThan(0));
    expect(location.hash).toContain("bang=5");
  });
});

describe("Trợ lý: Dừng lượt đang trả lời (AI-03)", () => {
  it("nút Gửi đổi thành Dừng khi đang chạy, bấm thì gọi lõi, câu đã dừng hiện trong hội thoại", async () => {
    let stopped = false;
    const conv = () => ({ id: 1, title: "", messages: stopped ? [{ id: 2, role: "assistant", text: "Đã dừng theo yêu cầu của người dùng.", turn_id: 9, payload: { turn_id: 9, error: true }, created_at: "2026-12-27T00:00:00Z" }] : [], previews: [], files: [], running_turn: stopped ? null : 9 });
    const calls = mockApi({ ...CATALOG, "GET /ai/status": { enabled: true, configured: true, provider: "local", model: "m", can_use: true, can_skills: false, can_create_skill: false, can_approve: false, is_admin: false, monthly_token_quota: 0, tokens_this_month: 0, max_drafts_per_turn: 5 }, "GET /ai/conversations": [], "POST /ai/conversations": { id: 1 }, "GET /ai/conversations/1": conv, "GET /ai/drafts": [],
      "POST /ai/conversations/1/turns": { turn_id: 9 }, "GET /ai/turns/9": () => ({ turn: { id: 9, status: stopped ? "error" : "running", error: "" } }), "POST /ai/turns/9/cancel": () => { stopped = true; return { ok: true }; } });
    renderApp(<AssistantPanel onClose={() => {}} context={{ module: "cash", hash: "" }} />);
    const u = userEvent.setup();
    const box = await screen.findByLabelText("Câu hỏi cho trợ lý");
    await u.type(box, "chào");
    await u.click(screen.getByRole("button", { name: /Gửi/ }));
    await u.click(await screen.findByRole("button", { name: /Dừng/ }));
    expect(find(calls, "POST /ai/turns/9/cancel")).toHaveLength(1);
    const msg = await screen.findByText(/Đã dừng theo yêu cầu/, undefined, { timeout: 4000 });
    expect(msg.closest(".ai-msg")!.className).toContain("error");
  });
});

describe("Giữ đăng nhập khi tải lại trang (CH-03)", () => {
  it("chỉ quản trị thấy ô chọn, mặc định tắt; bật phải đọc phần đánh đổi", async () => {
    const calls = mockApi({ ...CATALOG, "GET /policies": [], "GET /me/keep-session": { on: false }, "PUT /settings/app/keep_session": { ok: true } });
    asAdmin(<PoliciesView />);
    const c = await screen.findByRole("checkbox", { name: /Giữ đăng nhập khi tải lại trang/ }) as HTMLInputElement;
    expect(c.checked).toBe(false);
    fireEvent.click(c);
    const a = await ask();
    expect(a.getByText(/mã phiên được giữ trong bộ nhớ của thẻ/)).toBeTruthy();
    await act(async () => { fireEvent.click(a.getByRole("button", { name: "Bật" })); });
    await waitFor(() => expect(find(calls, "PUT /settings/app/keep_session")[0].body).toEqual({ value: "true" }));
  });
});

describe("Tìm mọi thứ theo số tài khoản; phạm vi chi nhánh trên bản in", () => {
  const acc = [{ code: "111", name: "Tiền mặt" }, { code: "1111", name: "Tiền Việt Nam" }, { code: "1121", name: "Tiền gửi VND" }, { code: "1112", name: "Ngoại tệ", active: false }];
  it("gõ số hoặc tên tài khoản ra Sổ cái, tài khoản ngừng theo dõi không hiện; thiếu quyền xem sổ cái thì không gợi ý", () => {
    expect(accountHits("111", acc).map((h) => h.hash)).toEqual(["/reports/ledger?account=111", "/reports/ledger?account=1111"]);
    expect(accountHits("tien gui", acc).map((h) => h.label)).toEqual(["1121 Tiền gửi VND"]);
    expect(accountHits("11", acc)).toEqual([]);
    const c = { modules: [], reports: [], objects: [], accounts: acc, module: "cash", tab: "list" };
    const has = (me: object) => paletteHits("1111", { ...c, me } as never).some((g) => g.hits.some((h) => h.key === "a-1111"));
    expect(has({ is_admin: true, grants: [] })).toBe(true);
    expect(has({ is_admin: false, grants: [] })).toBe(false);
  });
  it("đang chọn chi nhánh: đầu bản in ghi phạm vi; sổ kho S10 là của toàn công ty nên không ghi", async () => {
    mockApi(CATALOG);
    setReportBranch({ branch: "CN1", only: false });
    try {
      renderApp(<PrintHead title="SỔ CÁI" form="S03b-DN" />);
      expect(await screen.findByText("Phạm vi: chi nhánh CN1")).toBeTruthy();
      cleanup();
      renderApp(<PrintHead title="SỔ CHI TIẾT VẬT LIỆU" form="S10-DN" />);
      expect(screen.queryByText(/Phạm vi: chi nhánh/)).toBeNull();
    } finally { setReportBranch(null); }
  });
});
