import { dropPrefs, getPref } from "../src/prefs";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { readFileSync } from "node:fs";
import { readHash } from "../src/App";
import { FUNCTIONS } from "../src/modules/Admin";
import { Login } from "../src/Login";
import { Act } from "../src/components/Act";
import { AskHost, askWide } from "../src/components/Ask";
import { DataTable, type Col } from "../src/components/DataTable";
import { FoldNote } from "../src/components/FoldNote";
import { addMonth, MonthInput, monthText, parseMonth } from "../src/components/MonthInput";
import { Menu } from "../src/modern/components/Menu";
import { Workspace } from "../src/modern/components/Workspace";
import { prefKey, loadPref, savePref } from "../src/gridPrefs";
import { nameAll } from "../src/names";
import { AssetsModule, PayrollModule } from "../src/modules/More";
import { assetIssues, buildAsset } from "../src/modules/Assets";
import { GeneralModule } from "../src/modules/Modules";
import { Page } from "../src/modules/Modules";
import { setSkin } from "../src/skin";
import { AppProvider } from "../src/store";
import type { Me } from "../src/types";
import { CATALOG, fail, find, ME, mockApi } from "./helpers";
import fx from "./fixtures/screens.json";

beforeEach(async () => { dropPrefs(); sessionStorage.clear(); localStorage.clear(); history.replaceState(null, "", "#/reports/journal"); await setSkin("modern"); });
afterEach(async () => { cleanup(); vi.restoreAllMocks(); await setSkin("classic"); localStorage.clear(); });
const F = fx as Record<string, any>;
const noop = () => {};
const wrap = (ui: React.ReactNode, me: Me = ME) => <AppProvider me={me} company="Công ty thử" onLogout={noop} pageOf={readHash}><AskHost />{ui}</AppProvider>;
const mount = (ui: React.ReactNode, me?: Me) => render(wrap(ui, me));
const routes = () => {
  const r: Record<string, unknown> = { ...CATALOG };
  for (const [k, v] of Object.entries(F)) if (!k.includes("ID")) r["GET " + k] = v;
  r["GET /gdt/invoices"] = [];
  r[`GET /payroll/runs/${F["/payroll/runs"][0].id}`] = F["/payroll/runs/ID"];
  for (const p of F["/periods"]) r[`GET /periods/${p.id}/pre-close-check`] = F["/periods/ID/pre-close-check"];
  return r;
};

interface R { d: string; memo: string; amt: number }
const COLS: Col<R>[] = [
  { key: "d", title: "Số chứng từ", render: (r) => <a href="#" data-vno={r.d} data-vid={"v-" + r.d} data-vtype="PT">{r.d}</a>, value: (r) => r.d },
  { key: "memo", title: "Diễn giải", render: (r) => r.memo, value: (r) => r.memo },
  { key: "amt", title: "Số tiền", align: "right", render: (r) => String(r.amt), value: (r) => r.amt },
];
const ROWS: R[] = [{ d: "PT001", memo: "Thu tiền", amt: 5 }, { d: "PT002", memo: "Tạm ứng", amt: 9 }];
const grid = () => <DataTable cols={COLS} rows={ROWS} rowKey={(r) => r.d} />;

describe("lưới dùng chung", () => {
  it("ẩn cột trong menu Cột: cột vẫn nằm trong bảng để in và ra Excel; nhớ cho lần mở sau", async () => {
    mockApi(CATALOG);
    mount(<Page title="Sổ thử" tabs={[{ id: "a", label: "Thử" }]} tab="a" setTab={noop}>{grid()}</Page>);
    const u = userEvent.setup();
    await u.click(screen.getByRole("button", { name: /^Cột/ }));
    await u.click(screen.getByRole("menuitemcheckbox", { name: /Diễn giải/ }));
    const hidden = () => [...document.querySelectorAll("thead th.m-colhide")].map((x) => x.textContent);
    await waitFor(() => expect(hidden().join()).toContain("Diễn giải"));
    expect(document.querySelectorAll("tbody tr:first-child td").length).toBe(3);
    cleanup();
    mount(<Page title="Sổ thử" tabs={[{ id: "a", label: "Thử" }]} tab="a" setTab={noop}>{grid()}</Page>);
    await waitFor(() => expect(hidden().length).toBe(1));
  });
  it("khóa lưu tách theo người, màn và bộ cột; không ẩn, không kéo thì không để lại gì", () => {
    const k = prefKey("a", ["Số", "Ngày"]);
    expect(k).not.toBe(prefKey("b", ["Số", "Ngày"]));
    expect(k).not.toBe(prefKey("a", ["Số"]));
    savePref(k, { hide: ["d"], w: { d: 90 } });
    expect(loadPref(k)).toEqual({ hide: ["d"], w: { d: 90 } });
    savePref(k, { hide: [], w: {} });
    expect(getPref("grid")).toEqual({});
  });
  it("Lọc cột bật, tắt hàng lọc và nhớ lại", async () => {
    mockApi(CATALOG);
    mount(<Page title="Sổ thử" tabs={[{ id: "a", label: "Thử" }]} tab="a" setTab={noop}>{grid()}</Page>);
    expect(screen.queryByRole("textbox", { name: "Lọc theo Diễn giải" })).toBeNull();
    await userEvent.setup().click(screen.getByRole("button", { name: /Lọc cột/ }));
    fireEvent.change(screen.getByRole("textbox", { name: "Lọc theo Diễn giải" }), { target: { value: "tam" } });
    expect(screen.queryByText("Thu tiền")).toBeNull();
    expect(screen.getByText("Tạm ứng")).toBeTruthy();
  });
});

describe("xem nhanh chứng từ từ sổ", () => {
  const voucher = (no: string) => ({ voucher: { id: "v-" + no, voucher_no: no, voucher_type: "PT", posting_date: "2026-03-02", voucher_date: "2026-03-02", memo: "Bút toán của " + no, status: "posted", lines: [{ debit_account: "1111", credit_account: "131", amount: { amount: 5 }, memo: "" }] } });
  it("Shift+Enter mở ngăn, chỉ đọc; nút Xem nhanh cũng mở được bằng chuột; Esc đóng", async () => {
    const calls = mockApi({ ...CATALOG, "GET /vouchers/v-PT001": voucher("PT001"), "GET /vouchers/v-PT002": voucher("PT002") });
    mount(<Page title="Sổ thử" tabs={[{ id: "a", label: "Thử" }]} tab="a" setTab={noop}>{grid()}</Page>);
    const a = screen.getByText("PT002");
    a.focus();
    fireEvent.keyDown(a, { key: "Enter", shiftKey: true });
    expect(await screen.findByText("Bút toán của PT002")).toBeTruthy();
    fireEvent.keyDown(document.activeElement!, { key: "Escape" });
    await waitFor(() => expect(document.querySelector(".m-peek")).toBeNull());
    await userEvent.setup().click(screen.getByRole("button", { name: /Xem nhanh/ }));
    expect(await screen.findByText("Bút toán của PT001")).toBeTruthy();
    expect(calls.every((c) => c.key.startsWith("GET "))).toBe(true);
  });
});

describe("chân màn", () => {
  it("Modern đưa lệnh chính xuống chân màn, vẫn chạy đúng hàm của màn; trong hộp thoại thì ở nguyên chỗ", async () => {
    mockApi(CATALOG);
    const run = vi.fn();
    mount(<Page title="Tính thử" tabs={[{ id: "a", label: "Thử" }]} tab="a" setTab={noop}><Act note="Ghi vào sổ"><button onClick={run}>Tính và ghi sổ</button></Act><div className="modal"><Act><button>Trong hộp</button></Act></div></Page>);
    const b = screen.getByRole("button", { name: "Tính và ghi sổ" });
    expect(b.closest(".m-act")!.textContent).toContain("Ghi vào sổ");
    fireEvent.click(b);
    expect(run).toHaveBeenCalledOnce();
    expect(screen.getByRole("button", { name: "Trong hộp" }).closest(".modal")).toBeTruthy();
  });
  it("Classic giữ nút ở chỗ cũ, không có câu ghi chú", async () => {
    await setSkin("classic");
    mockApi(CATALOG);
    mount(<Page title="Tính thử" tabs={[{ id: "a", label: "Thử" }]} tab="a" setTab={noop}><div id="cu"><Act note="Ghi vào sổ"><button>Tính</button></Act></div></Page>);
    expect(document.querySelector("#cu button")).toBeTruthy();
    expect(screen.queryByText("Ghi vào sổ")).toBeNull();
  });
});

describe("ô tháng (A-20)", () => {
  it("hiểu các cách gõ, từ chối tháng sai", () => {
    const d = new Date(2026, 11, 27);
    expect(["5", "05/2026", "5-26", "0526", "052026", "2026-05", " "].map((s) => parseMonth(s, d))).toEqual(["2026-05", "2026-05", "2026-05", "2026-05", "2026-05", "2026-05", ""]);
    expect(["13", "0/2026", "abc", "1/1/2026"].map((s) => parseMonth(s, d))).toEqual([null, null, null, null]);
    expect(monthText("2026-05")).toBe("05/2026");
    expect([addMonth("2026-12", 1), addMonth("2026-01", -1)]).toEqual(["2027-01", "2025-12"]);
  });
  it("Modern hiện mm/yyyy, trả yyyy-mm; phím + đổi tháng; tháng sai báo đỏ và giữ giá trị cũ", () => {
    const on = vi.fn();
    render(<MonthInput aria-label="Tháng" value="2026-12" onChange={(e) => on(e.target.value)} />);
    const i = screen.getByLabelText("Tháng") as HTMLInputElement;
    expect(i.value).toBe("12/2026");
    fireEvent.keyDown(i, { key: "+" });
    expect(on).toHaveBeenLastCalledWith("2027-01");
    on.mockClear();
    fireEvent.change(i, { target: { value: "13/20" } });
    fireEvent.blur(i);
    expect(i.getAttribute("aria-invalid")).toBe("true");
    expect(on).not.toHaveBeenCalled();
  });
  it("Classic vẫn là ô tháng của trình duyệt", async () => {
    await setSkin("classic");
    render(<MonthInput aria-label="Tháng" value="2026-12" onChange={noop} />);
    expect((screen.getByLabelText("Tháng") as HTMLInputElement).type).toBe("month");
  });
});

describe("hỏi lại, lưu ý, tên ô", () => {
  it("askWide: cả hai giao diện đều hỏi, bấm Thôi thì không làm (A-16)", async () => {
    mockApi(CATALOG);
    mount(<i />);
    let ans: boolean | undefined;
    act(() => { void askWide("Lập 3 chứng từ", "Lập 3 chứng từ định kỳ.").then((r) => { ans = r; }); });
    fireEvent.click(await screen.findByRole("button", { name: "Thôi" }));
    await waitFor(() => expect(ans).toBe(false));
    await setSkin("classic");
    ans = undefined;
    act(() => { void askWide("Lập 3 chứng từ", "x").then((r) => { ans = r; }); });
    fireEvent.click(await screen.findByRole("button", { name: "Đồng ý" }));
    await waitFor(() => expect(ans).toBe(true));
  });
  it("lưu ý dài gập lại được và nhớ theo người (A-26)", () => {
    mockApi(CATALOG);
    const ui = <FoldNote id="gia-thanh" label="Lưu ý">Chữ dài về giá thành</FoldNote>;
    mount(ui);
    fireEvent.click(screen.getByRole("button", { name: "Thu gọn" }));
    expect(screen.queryByText("Chữ dài về giá thành")).toBeNull();
    cleanup();
    mount(ui);
    fireEvent.click(screen.getByRole("button", { name: /Lưu ý/ }));
    expect(screen.getByText("Chữ dài về giá thành")).toBeTruthy();
  });
  it("ô chưa có tên lấy nhãn đứng trước, hoặc tên cột và số dòng; tên có sẵn giữ nguyên (A-15)", () => {
    const d = document.createElement("div");
    d.innerHTML = `<div class="frow"><label>Tên khách (*)</label><input id="a"></div><input id="b" aria-label="Có sẵn"><table><thead><tr><th>Mã</th><th>Số tiền</th></tr></thead><tbody><tr><td>x</td><td><input id="c"></td></tr></tbody></table>`;
    document.body.append(d);
    nameAll(d);
    expect(["a", "b", "c"].map((i) => d.querySelector("#" + i)!.getAttribute("aria-label"))).toEqual(["Tên khách", "Có sẵn", "Số tiền dòng 1"]);
    d.remove();
  });
});

describe("form ghi tăng tài sản", () => {
  const ok = { ...(blank()), code: "TS1", name: "Máy cắt cỏ", cost: 36_000_000, life: "36", expense_account: "6424" };
  function blank() { return { code: "", name: "", cost: 0, salvage: 0, life: "", in_service: "2026-12-01", start_rule: "next_month", method: "straight", total_units: "", cost_account: "", credit_account: "", expense_account: "", before: "", note: "" } as any; }
  it("nêu đủ các ô thiếu cùng lúc; câu báo đầu tiên trùng với câu Classic đang báo", () => {
    const bad = assetIssues("fixed", blank());
    expect(bad.map((b) => b.f)).toEqual(["code", "name", "cost", "life", "expense"]);
    expect(buildAsset("fixed", blank())).toBe(bad[0].msg);
    expect(assetIssues("fixed", ok)).toEqual([]);
    expect(buildAsset("fixed", ok)).toMatchObject({ code: "TS1", cost: 36_000_000, life_months: 36, depreciated_before: null });
  });
  it("mở thành trang riêng ở Modern, hộp thoại ở Classic; thiếu ô thì không gọi lõi", async () => {
    const calls = mockApi(routes());
    const list = <AssetsModule tab="fixed" setTab={noop} go={noop} />, u = userEvent.setup();
    mount(list);
    await u.click(await screen.findByRole("button", { name: /Ghi tăng/ }));
    expect(await screen.findByRole("heading", { name: /Ghi tăng tài sản cố định/ })).toBeTruthy();
    expect(document.querySelector(".modal")).toBeNull();
    await u.click(screen.getByRole("button", { name: /^Cất/ }));
    expect(screen.getAllByText(/Nhập mã tài sản|Nhập tên tài sản/).length).toBeGreaterThan(0);
    expect(calls.some((c) => c.key.startsWith("POST"))).toBe(false);
    cleanup();
    await setSkin("classic");
    mount(list);
    await u.click(await screen.findByRole("button", { name: /Ghi tăng/ }));
    await waitFor(() => expect(document.querySelector(".modal")).toBeTruthy());
  });
  it("Tài sản: các thẻ của Modern vẽ được", async () => {
    for (const tab of ["flow", "fixed", "prepaid", "runs", "recon"]) {
      mockApi(routes());
      mount(<AssetsModule tab={tab} setTab={noop} go={noop} />);
      expect(await screen.findByRole("heading", { name: "Tài sản" })).toBeTruthy();
      cleanup();
    }
  });
});

describe("bảng lương và kết chuyển", () => {
  it("bảng lương mở thành trang có dải số, thẻ và lệnh ở chân", async () => {
    mockApi(routes());
    mount(<PayrollModule tab="runs" setTab={noop} go={noop} />);
    const run = F["/payroll/runs"][0];
    await userEvent.setup().click(await screen.findByText(run.month));
    await waitFor(() => expect(document.querySelector(".m-stats")).toBeTruthy());
    expect(screen.getByRole("button", { name: "Bút toán" })).toBeTruthy();
    expect(document.querySelector(".modal")).toBeNull();
  });
  it("kết chuyển: bảy bước ở trên, mỗi việc một thẻ, chỉ thẻ đang mở được vẽ", async () => {
    mockApi(routes());
    mount(<GeneralModule tab="closing" setTab={noop} go={noop} />);
    expect(await screen.findByText(F["/closing/preview"].lines[0].memo)).toBeTruthy();
    expect(screen.queryAllByRole("button", { name: "Kiểm tra" }).length).toBe(0);
    await userEvent.setup().click(screen.getByRole("tab", { name: "Khóa sổ" }));
    await waitFor(() => expect(screen.getAllByRole("button", { name: "Kiểm tra" }).length).toBe(12));
    expect(screen.queryByText(F["/closing/preview"].lines[0].memo)).toBeNull();
  });
  it("hộp khóa sổ nói còn gì chưa xong; Thôi thì không khóa (A-17)", async () => {
    const calls = mockApi({
      ...routes(), "GET /periods/lock-date": { date: null, open_before: 0, books_start: "2026-01-01" },
      "GET /periods/lock-date/check": { date: "2026-01-31", months: ["01/2026"], blocking: [], warnings: [{ month: "01/2026", code: "PC-02", name: "Chứng từ nháp", message: "Còn 3 chứng từ" }] },
    });
    mount(<GeneralModule tab="closing" setTab={noop} go={noop} />);
    const u = userEvent.setup();
    await u.click(await screen.findByRole("tab", { name: "Khóa sổ" }));
    await u.click(await screen.findByRole("button", { name: "Khóa sổ" }));
    const dlg = await screen.findByRole("alertdialog");
    expect(dlg.textContent).toContain("Chứng từ nháp: Còn 3 chứng từ");
    await u.click(within(dlg).getByRole("button", { name: "Thôi" }));
    expect(find(calls, "POST /periods/lock-date")).toEqual([]);
  });
  it("lõi không trả được bài kiểm tra thì báo lỗi, không hỏi khóa", async () => {
    const calls = mockApi({ ...routes(), "GET /periods/lock-date": { date: null, open_before: 0, books_start: "2026-01-01" }, "GET /periods/lock-date/check": fail(500, "internal", "Lỗi hệ thống") });
    mount(<GeneralModule tab="closing" setTab={noop} go={noop} />);
    const u = userEvent.setup();
    await u.click(await screen.findByRole("tab", { name: "Khóa sổ" }));
    await u.click(await screen.findByRole("button", { name: "Khóa sổ" }));
    expect(await screen.findByText(/Lỗi hệ thống/)).toBeTruthy();
    expect(screen.queryByRole("alertdialog")).toBeNull();
    expect(find(calls, "POST /periods/lock-date")).toEqual([]);
  });
});

describe("Danh mục và bàn phím", () => {
  it("cây danh mục thành thẻ: nhóm đang xem đứng trên thanh, nhóm khác trong Thêm có ô tìm (A-21)", async () => {
    history.replaceState(null, "", "#/catalog/customer");
    mockApi({ ...CATALOG });
    mount(<Workspace />, { ...ME, is_admin: true } as Me);
    expect(await screen.findByRole("tab", { name: "Khách hàng" })).toBeTruthy();
    expect(screen.queryByRole("navigation", { name: "Nhóm danh mục" })).toBeNull();
    const u = userEvent.setup();
    await u.click(screen.getByRole("button", { name: /^Thêm \(/ }));
    const q = screen.getByRole("textbox", { name: "Tìm trang" });
    expect(document.activeElement).toBe(q);
    await u.type(q, "don vi tinh");
    expect(screen.getAllByRole("menuitem").map((x) => x.textContent)).toEqual(["Đơn vị tính"]);
    await u.click(screen.getByRole("menuitem"));
    await waitFor(() => expect(location.hash).toContain("catalog/unit"));
  });
  it("mũi tên trên thanh thẻ chuyển trang; thẻ đang mở là chỗ dừng Tab duy nhất (A-11)", async () => {
    const set = vi.fn();
    mockApi(routes());
    mount(<AssetsModule tab="fixed" setTab={set} go={noop} />);
    const t = await screen.findAllByRole("tab");
    expect(t.filter((x) => x.tabIndex === 0).length).toBe(1);
    const on = t.find((x) => x.getAttribute("aria-selected") === "true")!;
    on.focus();
    fireEvent.keyDown(on, { key: "ArrowRight" });
    expect(document.activeElement).toBe(t[t.indexOf(on) + 1]);
  });
});

describe("đăng nhập, quyền", () => {
  it("Caps Lock đang bật thì báo dưới ô mật khẩu (A-27)", async () => {
    mockApi({ "GET /setup/data-files": [{ code: "MAU", name: "Công ty Mẫu", file: "x" }], "GET /setup/status": {} });
    render(<Login onIn={noop} />);
    const box = document.querySelector("#pass")!;
    fireEvent.keyDown(box, { key: "A", modifierCapsLock: true });
    expect(await screen.findByText("Caps Lock đang bật.")).toBeTruthy();
    fireEvent.keyUp(box, { key: "a", modifierCapsLock: false });
    expect(screen.queryByText("Caps Lock đang bật.")).toBeNull();
  });
  it("màn phân quyền có đủ mọi chức năng lõi đang kiểm (A-18)", () => {
    const src = readFileSync("../crates/vab-domain/src/permission.rs", "utf8");
    const core = [...new Set([...src.matchAll(/[A-Z][A-Za-z]+ = "([a-z_0-9]+)"/g)].map((m) => m[1]))];
    expect(core.length).toBeGreaterThan(20);
    const have = new Set(FUNCTIONS.map(([f]) => f));
    expect(core.filter((f) => !have.has(f))).toEqual([]);
  });
  it("menu ở chân hộp mở lên trên và nằm trong màn, không bị vùng cuộn cắt", async () => {
    vi.spyOn(HTMLElement.prototype, "offsetHeight", "get").mockImplementation(function (this: HTMLElement) { return this.classList.contains("m-pop") ? 160 : 30; });
    vi.spyOn(HTMLElement.prototype, "offsetWidth", "get").mockReturnValue(220);
    vi.spyOn(Element.prototype, "getBoundingClientRect").mockReturnValue({ left: window.innerWidth - 100, right: window.innerWidth - 10, top: window.innerHeight - 40, bottom: window.innerHeight - 10, width: 90, height: 30, x: 0, y: 0, toJSON: () => ({}) } as DOMRect);
    render(<Menu label="Nghiệp vụ"><button>Ghi giảm</button></Menu>);
    await userEvent.setup().click(screen.getByRole("button", { name: /Nghiệp vụ/ }));
    const p = screen.getByRole("menu");
    expect(p.style.getPropertyValue("top")).toBe(`${window.innerHeight - 40 - 4 - 160}px`);
    expect(p.style.getPropertyValue("left")).toBe(`${window.innerWidth - 220 - 8}px`);
  });
});
