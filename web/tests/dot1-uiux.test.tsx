import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { readFileSync } from "node:fs";
import { useState } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { readHash, Workspace } from "../src/App";
import { api } from "../src/api";
import { AskHost } from "../src/components/Ask";
import { DateInput } from "../src/components/DateInput";
import { ErrorBoundary } from "../src/components/ErrorBoundary";
import { Modal } from "../src/components/Modal";
import { ToastHost } from "../src/components/Toast";
import { VoucherForm } from "../src/components/VoucherForm";
import { TradeForm } from "../src/components/TradeForm";
import { dateMiss } from "../src/datemiss";
import { clearHeld, getHeld, heldEpoch, heldUnsaved, setHeld } from "../src/inboxheld";
import { Dashboard } from "../src/modules/Dashboard";
import { InboxView } from "../src/modules/Inbox";
import { CashModule, GeneralModule, ReportsModule } from "../src/modules/Modules";
import { AppProvider } from "../src/store";
import { VoucherList } from "../src/modules/VoucherList";
import { CATALOG, fail, find, ME, mockApi, renderApp, formErr, ON_MODERN } from "./helpers";

beforeEach(() => { sessionStorage.clear(); history.replaceState(null, "", "#"); clearHeld(); });
afterEach(cleanup);
const ACC = (code: string, object_kind: string | null = null) => ({ id: "a" + code, code, name: "TK " + code, active: true, parent: null, object_kind });
const ACCOUNTS = [ACC("111"), ACC("112"), ACC("331", "supplier"), ACC("6422")];
const BASE = { ...CATALOG, "GET /accounts": ACCOUNTS, "GET /vouchers/next-no": { voucher_no: "PC001" }, "GET /cash-items": [], "GET /dimensions": [], "GET /currencies": [], "GET /company": { tax_code: "0101", foreign_enabled: false, functional_currency: "VND" } };
const savedView = (status = "draft") => ({
  voucher: { id: "v1", voucher_type: "PC", voucher_no: "PC001", voucher_date: "2026-12-05", posting_date: "2026-12-05", memo: "Chi tiền", object_id: "o-ncc1", version: 1, status,
    lines: [{ debit_account: "a331", credit_account: "a111", debit_object: "o-ncc1", credit_object: null, amount: { amount: 1000000 }, memo: "Chi tiền", dims: {} }] },
  allowed_actions: [], warnings: [],
});
const dateBox = (label: string) => screen.getByText(label).parentElement!.querySelector<HTMLInputElement>(".dateinput input[type=text]")!;
const typeDate = (el: HTMLInputElement, v: string) => { fireEvent.focus(el); fireEvent.change(el, { target: { value: v } }); fireEvent.blur(el); };
async function payment(routes: Record<string, unknown> = {}) {
  const calls = mockApi({ ...BASE, "POST /vouchers": savedView(), "GET /vouchers/v1": savedView(), "GET /vouchers/v1/cash-item": { item: "" }, ...routes });
  renderApp(<><VoucherForm target={{ type: "PC" }} /><AskHost /></>);
  await waitFor(() => expect(find(calls, "GET /accounts")).toHaveLength(1));
  await screen.findByDisplayValue("PC001");
  const u = userEvent.setup();
  const debit = screen.getByLabelText("Dòng 1, TK Nợ");
  await u.click(debit); await u.type(debit, "6422"); await u.tab();
  fireEvent.change(screen.getByLabelText("Số tiền dòng 1"), { target: { value: "1000000" } });
  return { calls, u };
}
const writes = (calls: { key: string }[]) => calls.filter((c) => /^(POST|PUT|DELETE) /.test(c.key) && c.key !== "POST /account-pairs/check");

describe("1. Ngày gõ sai chặn cất", () => {
  it("phiếu chi: 31/02/2026 rồi Ctrl+S, Ctrl+Enter hay nút Cất đều không gửi gì, con trỏ về ô ngày; sửa lại thì cất đúng ngày mới", async () => {
    const { calls, u } = await payment();
    const box = dateBox("Ngày hạch toán");
    typeDate(box, "31/02/2026");
    expect(box.value).toBe("31/02/2026");
    expect(box.getAttribute("aria-invalid")).toBe("true");
    for (const go of [() => u.keyboard("{Control>}s{/Control}"), () => u.keyboard("{Control>}{Enter}{/Control}"), () => u.click(screen.getByRole("button", { name: "Cất" }))]) {
      box.blur();
      await go();
      await waitFor(() => expect(formErr()?.textContent).toContain('Ngày hạch toán: "31/02/2026" không phải ngày hợp lệ'));
      await waitFor(() => expect(document.activeElement).toBe(box));
    }
    expect(writes(calls)).toEqual([]);
    typeDate(box, "28/02/2026");
    await u.keyboard("{Control>}s{/Control}");
    await waitFor(() => expect(find(calls, "POST /vouchers")).toHaveLength(1));
    expect(find(calls, "POST /vouchers")[0].body.posting_date).toBe("2026-02-28");
  });
  it("chứng từ mua: ngày sai cũng không ghi", async () => {
    const calls = mockApi({ ...BASE });
    renderApp(<><TradeForm target={{ kind: "purchase" }} /><AskHost /></>);
    await waitFor(() => expect(find(calls, "GET /accounts")).toHaveLength(1));
    typeDate(dateBox("Ngày hạch toán"), "31/11/2026");
    fireEvent.click(screen.getByRole("button", { name: "Cất và ghi sổ" }));
    await waitFor(() => expect(formErr()?.textContent).toContain('"31/11/2026"'));
    expect(writes(calls)).toEqual([]);
  });
  it("hộp nhập bất kỳ: lớp gọi lõi chặn yêu cầu ghi, vẫn cho đọc; Ctrl+S trong hộp nhận ngày đang gõ dở", async () => {
    const calls = mockApi({ "POST /x": {}, "GET /x": {}, "POST /reports/x": {} });
    const err = vi.fn();
    const F = () => {
      const [d, setD] = useState("2026-12-20");
      return <Modal title="Thử" onClose={() => undefined} footer={<button className="btn primary" onClick={() => void api.post("/x", { d }).catch((e: Error) => err(e.message))}>Cất</button>}><label>Ngày lập</label><DateInput value={d} onChange={(e) => setD(e.target.value)} /></Modal>;
    };
    render(<F />);
    const box = document.querySelector<HTMLInputElement>(".dateinput input[type=text]")!;
    box.focus();
    fireEvent.change(box, { target: { value: "30/02/2026" } });
    fireEvent.keyDown(box, { key: "s", ctrlKey: true });
    await waitFor(() => expect(err).toHaveBeenCalledWith('Ngày lập: "30/02/2026" không phải ngày hợp lệ. Gõ dd/mm/yyyy, ví dụ 15/12/2026.'));
    expect(calls).toHaveLength(0);
    await api.get("/x"); await api.post("/reports/x");
    expect(calls).toHaveLength(2);
    box.focus();
    fireEvent.change(box, { target: { value: "151226" } });
    fireEvent.keyDown(box, { key: "s", ctrlKey: true });
    await waitFor(() => expect(find(calls, "POST /x")).toHaveLength(1));
    expect(find(calls, "POST /x")[0].body.d).toBe("2026-12-15");
  });
  it("ngày ngoài khoảng cho phép: không gửi lên form, báo khoảng", () => {
    const on = vi.fn();
    render(<><label>Hạn</label><DateInput value="2026-12-20" min="2026-12-15" onChange={on} /></>);
    typeDate(document.querySelector<HTMLInputElement>("input[type=text]")!, "01/12/2026");
    expect(on).not.toHaveBeenCalled();
    expect(dateMiss()).toBe("Hạn: Ngày 01/12/2026 ngoài khoảng cho phép (từ 15/12/2026).");
  });
  it("ô ngày sai ở thẻ đang ẩn hoặc phía sau hộp thoại không chặn việc khác; gỡ ô thì hết chặn", () => {
    const view = (hidden: boolean, modal: boolean) => <><div hidden={hidden}><DateInput value="2026-12-20" /></div>{modal && <Modal title="T" onClose={() => undefined}>x</Modal>}</>;
    const r = render(view(false, false));
    typeDate(document.querySelector<HTMLInputElement>("input[type=text]")!, "99/99/2026");
    expect(dateMiss()).toContain("99/99/2026");
    r.rerender(view(true, false)); expect(dateMiss()).toBeNull();
    r.rerender(view(false, true)); expect(dateMiss()).toBeNull();
    r.rerender(view(false, false)); expect(dateMiss()).not.toBeNull();
    r.unmount(); expect(dateMiss()).toBeNull();
  });
  it("thôi sửa: ô ngày hiện lại ngày đang lưu", () => {
    const r = render(<DateInput value="2026-12-20" />);
    const box = document.querySelector<HTMLInputElement>("input[type=text]")!;
    typeDate(box, "31/02/2026");
    r.rerender(<DateInput value="2026-12-20" readOnly />);
    expect(document.querySelector<HTMLInputElement>("input[type=text]")!.value).toBe("20/12/2026");
    expect(dateMiss()).toBeNull();
  });
});

describe("2. Lỗi hiển thị chỉ dừng một thẻ", () => {
  it("thẻ lỗi báo tại chỗ, thẻ chứng từ đang gõ còn nguyên; Thử lại vẽ lại được", async () => {
    const log = vi.spyOn(console, "error").mockImplementation(() => undefined);
    let broken = true;
    mockApi({ ...BASE, "GET /reports/dashboard": () => (broken ? { months: null } : { cash: { total: 5, accounts: [] }, receivable: { total: 0, top: [] }, payable: { total: 0, top: [] }, pending: {}, months: [] }) });
    history.replaceState(null, "", "#/dashboard");
    render(<AppProvider me={ME} company="Công ty thử" onLogout={() => {}} pageOf={readHash}><Workspace /></AppProvider>);
    const crash = await screen.findByRole("alert");
    expect(crash.textContent).toContain("Thẻ Tổng quan gặp lỗi hiển thị");
    act(() => { location.hash = "#/v/PC/new-1"; window.dispatchEvent(new HashChangeEvent("hashchange")); });
    const memo = await screen.findByPlaceholderText("Ví dụ: Chi trả tiền mua hàng");
    fireEvent.change(memo, { target: { value: "Chi mua phân bón" } });
    expect((memo as HTMLInputElement).value).toBe("Chi mua phân bón");
    act(() => { location.hash = "#/dashboard"; window.dispatchEvent(new HashChangeEvent("hashchange")); });
    broken = false;
    fireEvent.click(screen.getByRole("button", { name: "Thử lại" }));
    await screen.findByText("Tiền mặt và tiền gửi");
    expect((memo as HTMLInputElement).value).toBe("Chi mua phân bón");
    log.mockRestore();
  });
  it("sang trang con khác thì tự vẽ lại", () => {
    const log = vi.spyOn(console, "error").mockImplementation(() => undefined);
    const Bad = ({ bad }: { bad: boolean }) => { if (bad) throw new Error("hỏng"); return <p>tốt</p>; };
    const r = render(<ErrorBoundary resetKey="a" fallback={(e) => <i>{e.message}</i>}><Bad bad /></ErrorBoundary>);
    expect(r.container.textContent).toBe("hỏng");
    r.rerender(<ErrorBoundary resetKey="b" fallback={(e) => <i>{e.message}</i>}><Bad bad={false} /></ErrorBoundary>);
    expect(r.container.textContent).toBe("tốt");
    log.mockRestore();
  });
});

describe("3. Hóa đơn chờ nhập không sang phiên khác", () => {
  const ds = (mst: string) => ({ format: "vab-hddt-dataset", version: 1, company_tax_code: mst, direction: "purchase", coverage: [], invoices: [{ direction: "purchase", source: "gdt", series: "C26TAA", number: "999", issue_date: "", seller_tax_code: "0202", buyer_tax_code: mst, party_name: "NCC cũ", party_tax_code: "0202", voucher_no: null }] });
  it("đăng xuất hoặc đổi dữ liệu thì bỏ; tra cứu về muộn không ghi vào phiên sau; đăng xuất khi chưa lưu có câu báo", () => {
    getHeld("A"); const at = heldEpoch();
    setHeld(at, ds("0101"), true);
    expect(getHeld("A").ds).not.toBeNull();
    expect(heldUnsaved()).toContain("chưa lưu");
    clearHeld();
    setHeld(at, ds("0101"), true);
    expect(getHeld("A").ds).toBeNull();
    setHeld(heldEpoch(), ds("0101"), false);
    expect(getHeld("B").ds).toBeNull();
  });
  it("cùng công ty: rời màn hình rồi quay lại vẫn còn; MST khác thì đóng và nói rõ", async () => {
    mockApi({ ...BASE, "GET /company": { tax_code: "0101234567" } });
    getHeld("Công ty thử"); setHeld(heldEpoch(), ds("0101234567"), true);
    renderApp(<InboxView />);
    await waitFor(() => expect(document.body.textContent).toContain("NCC cũ"));
    cleanup();
    setHeld(heldEpoch(), ds("0999999999"), true);
    renderApp(<InboxView />);
    await waitFor(() => expect(document.body.textContent).toContain("Đã đóng danh sách hóa đơn của MST 0999999999"));
    expect(document.body.textContent).not.toContain("NCC cũ");
    expect(getHeld("Công ty thử").ds).toBeNull();
  });
});

describe("5. Xem chứng từ thì khóa ô Đối tượng", () => {
  it("chỉ đọc, đúng mã; bấm Sửa thì chọn lại được", async () => {
    mockApi({ ...BASE, "GET /vouchers/v1": savedView(), "GET /vouchers/v1/cash-item": { item: "" } });
    renderApp(<VoucherForm target={{ type: "PC", id: "v1" }} />);
    const box = await screen.findByLabelText("Mã đối tượng") as HTMLInputElement;
    await waitFor(() => expect(box.value).toBe("NCC1"));
    expect(box.readOnly).toBe(true);
    fireEvent.click(screen.getByRole("button", { name: "Sửa" }));
    await waitFor(() => expect(screen.getByPlaceholderText("Mã đối tượng")).toHaveProperty("readOnly", false));
  });
});

describe("6. Tổng quan", () => {
  it("thẻ chứng từ chưa ghi sổ ghi đủ ba số cộng khớp; số dài dùng cỡ nhỏ hơn", async () => {
    mockApi({ ...BASE, "GET /reports/dashboard": { cash: { total: 123456789012345, accounts: [] }, receivable: { total: 5, top: [] }, payable: { total: 0, top: [] }, pending: { draft: 128, submitted: 14, approved: 3 }, months: [] } });
    renderApp(<Dashboard go={() => undefined} />);
    await screen.findByText("128 nháp · 14 chờ duyệt · 3 đã duyệt");
    expect(screen.getByText("145")).toBeTruthy();
    expect(screen.getByText("123.456.789.012.345").className).toContain("long");
    expect(screen.getByText("5").className).not.toContain("long");
  });
  it("tên lớp của Kho và Tổng quan không còn trùng", () => {
    const css = readFileSync("src/styles.css", "utf8");
    expect(css.match(/^\.kpis\b/gm)).toBeNull();
    expect(css.match(/^\.dash \.kpis \{/gm)).toHaveLength(1);
  });
});

describe("7. Dòng chỉ có giá trị đặt sẵn không chặn cất", () => {
  it("Enter ở số tiền dòng cuối rồi Ctrl+S: cất một dòng", async () => {
    const { calls, u } = await payment();
    fireEvent.change(screen.getByPlaceholderText("Ví dụ: Chi trả tiền mua hàng"), { target: { value: "Mua phân bón" } });
    fireEvent.keyDown(screen.getByLabelText("Số tiền dòng 1"), { key: "Enter" });
    expect(screen.getByLabelText("Số tiền dòng 2")).toBeTruthy();
    await u.keyboard("{Control>}s{/Control}");
    await waitFor(() => expect(find(calls, "POST /vouchers")).toHaveLength(1));
    expect(find(calls, "POST /vouchers")[0].body.lines).toHaveLength(1);
  });
  it("dòng đã gõ dở vẫn bị báo, đúng số dòng trên lưới dù có dòng trống ở giữa; lỗi của lõi cũng vậy", async () => {
    const { calls, u } = await payment({ "POST /vouchers": fail(422, "x", "Dòng 2: tài khoản bị khóa.") });
    fireEvent.keyDown(screen.getByLabelText("Số tiền dòng 1"), { key: "Enter" });
    fireEvent.keyDown(screen.getByLabelText("Số tiền dòng 2"), { key: "Enter" });
    const debit = screen.getByLabelText("Dòng 3, TK Nợ");
    await u.click(debit); await u.type(debit, "6422"); await u.tab();
    await u.keyboard("{Control>}s{/Control}");
    await waitFor(() => expect(formErr()?.textContent).toContain("Dòng 3: số tiền phải lớn hơn 0."));
    expect(writes(calls)).toEqual([]);
    fireEvent.change(screen.getByLabelText("Số tiền dòng 3"), { target: { value: "5000" } });
    await u.keyboard("{Control>}s{/Control}");
    await waitFor(() => expect(formErr()?.textContent).toContain("Dòng 3: tài khoản bị khóa."));
  });
  it("phiếu chưa nhập gì thì không cất", async () => {
    const calls = mockApi({ ...BASE });
    renderApp(<VoucherForm target={{ type: "PC" }} />);
    await waitFor(() => expect(find(calls, "GET /accounts")).toHaveLength(1));
    fireEvent.click(screen.getByRole("button", { name: "Cất" }));
    await waitFor(() => expect(formErr()?.textContent).toContain("ít nhất một dòng"));
    expect(writes(calls)).toEqual([]);
  });
});

describe("8. Địa chỉ trang con không có, thanh chọn dòng", () => {
  const go = () => undefined;
  it.skipIf(ON_MODERN)("về trang đầu của phân hệ và báo", async () => {
    mockApi({ ...BASE });
    history.replaceState(null, "", "#/cash/abc");
    renderApp(<><CashModule tab="abc" setTab={go} go={go} /><ToastHost /></>);
    await waitFor(() => expect(location.hash).toBe("#/cash/flow"));
    await waitFor(() => expect(document.body.textContent).toContain('Tiền mặt không có trang con "abc". Đã mở Quy trình.'));
  });
  it("trang con đúng, địa chỉ ngắn của báo cáo và sổ của TT 58 giữ nguyên", async () => {
    mockApi({ ...BASE });
    for (const [hash, el] of [["#/general/closing", <GeneralModule tab="closing" setTab={go} go={go} />], ["#/reports/dnsn", <ReportsModule tab="dnsn" setTab={go} go={go} />]] as const) {
      history.replaceState(null, "", hash);
      renderApp(<>{el}</>);
      await act(async () => { await new Promise((r) => setTimeout(r, 30)); });
      expect(location.hash).toBe(hash);
      cleanup();
    }
    history.replaceState(null, "", "#/reports/b02");
    renderApp(<ReportsModule tab="b02" setTab={go} go={go} />);
    await waitFor(() => expect(location.hash).toContain("#/reports/fs?code=B02"));
  });
  it.skipIf(ON_MODERN)("chọn dòng: thanh thao tác nằm trong hàng trạng thái, hàng trạng thái vẫn giữ chỗ", async () => {
    const row = { id: "v1", voucher_no: "PC001", voucher_type: "PC", status: "draft", posting_date: "2026-12-05", total: 1000, version: 1 };
    mockApi({ ...BASE, "GET /view-templates": [], "GET /vouchers/grid": { rows: [row], total: 1, vouchers: 1, counts: { draft: 1 }, totals: { posted_receipt: 0, posted_payment: 0, posted_other: 0, unposted_receipt: 0, unposted_payment: 1000, unposted_other: 0, unposted_count: 1, cancelled_count: 0 } } });
    renderApp(<VoucherList types={["PT", "PC"]} />);
    await screen.findByText("PC001");
    fireEvent.click(document.querySelector<HTMLInputElement>("tbody input[type=checkbox]")!);
    const bar = await waitFor(() => { const b = document.querySelector(".bulkbar"); expect(b).not.toBeNull(); return b!; });
    expect(bar.parentElement!.className).toBe("statrow");
    expect(bar.parentElement!.querySelector(".stattabs")!.className).toContain("covered");
  });
});
