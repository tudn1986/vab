import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import type { ReactNode } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { AskHost } from "../src/components/Ask";
import { ClosingRulesEditor } from "../src/components/ClosingRules";
import { ClosingScreen } from "../src/modules/Closing";
import { ComparativesScreen } from "../src/modules/Comparatives";
import { OpeningScreen } from "../src/modules/Opening";
import { setSkin } from "../src/skin";
import { AppProvider, useApp } from "../src/store";
import type { Me } from "../src/types";
import { CATALOG, fail, find, mockApi, ON_MODERN } from "./helpers";

type Grants = Record<string, number>;
const who = (grants: Grants): Me => ({ username: "kt", display_name: "Kế toán", is_admin: false, grants: Object.entries(grants).map(([f, actions]) => ({ function: f, actions })) }) as unknown as Me;

let bump: () => void = () => undefined;
function Probe() {
  bump = useApp().bump;
  return null;
}
const KT = who({ opening_balance: 31, period_closing: 31 });
const mount = (ui: ReactNode, me: Me = KT) => render(<AppProvider me={me} company="Công ty thử" onLogout={() => undefined}><AskHost /><Probe />{ui}</AppProvider>);
const elsewhere = async () => { await act(async () => { bump(); await new Promise((r) => setTimeout(r, 30)); }); };
const dialog = () => screen.findByRole("alertdialog");
const answer = async (u: ReturnType<typeof userEvent.setup>, reason: string, ok: string) => {
  const d = await dialog();
  await u.type(within(d).getByRole("textbox"), reason);
  await u.click(within(d).getByRole("button", { name: ok }));
};

beforeEach(() => { sessionStorage.clear(); history.replaceState(null, "", "#/general/closing"); });
afterEach(async () => { cleanup(); vi.restoreAllMocks(); await setSkin(ON_MODERN ? "modern" : "classic"); });

const oline = (code: string, side: "debit" | "credit", amount: number, over: object = {}) => ({ account_id: "a" + code, account_code: code, account_name: code, side, amount, object_id: null, object_code: null, object_name: null, currency: null, original: null, rate: null, balancing: false, ...over });
const opening = (over: object = {}) => ({ date: "2026-01-01", entry_no: 1, version: 1, has_postings: false, lines: [oline("1111", "debit", 500), oline("1121", "credit", 500)], stock: [], checks: [], debit_total: 500, credit_total: 500, ...over });
const saved = (over: object = {}) => ({ entry_no: 2, difference: 0, difference_account: null, warnings: [], preview: false, replace: "all", replaced_lines: 2, kept_lines: 0, new_lines: 2, old_debit: 500, old_credit: 500, new_debit: 500, new_credit: 500, ...over });
const type = (from: string, to: string) => { const box = screen.getByDisplayValue(from); fireEvent.change(box, { target: { value: to } }); fireEvent.blur(box); };

describe("WEB-006: dữ liệu tải nền không ghi đè phần đang nhập", () => {
  it("Số dư ban đầu: cửa sổ khác cất chứng từ thì số đang nhập còn nguyên, vẫn báo có thay đổi chưa ghi", async () => {
    mockApi({ ...CATALOG, "GET /opening": () => opening(), "GET /currencies": [] });
    mount(<OpeningScreen />);
    await screen.findByDisplayValue("500");
    type("500", "900");
    await elsewhere();
    expect(screen.getByDisplayValue("900")).toBeTruthy();
    expect(screen.getByText("Có thay đổi chưa ghi")).toBeTruthy();
    expect(screen.queryByText(/vừa được người khác ghi/)).toBeNull();
  });

  it("Số dư ban đầu: người khác vừa ghi thì báo và cho Tải lại, không tự thay", async () => {
    let v = opening();
    mockApi({ ...CATALOG, "GET /opening": () => v, "GET /currencies": [] });
    mount(<OpeningScreen />);
    await screen.findByDisplayValue("500");
    type("500", "900");
    v = opening({ entry_no: 3, version: 2, lines: [oline("1111", "debit", 700), oline("1121", "credit", 700)] });
    await elsewhere();
    expect(screen.getByDisplayValue("900")).toBeTruthy();
    expect(await screen.findByText(/Số dư đầu vừa được người khác ghi/)).toBeTruthy();
    const u = userEvent.setup();
    await u.click(screen.getByRole("button", { name: "Tải lại" }));
    await u.click(within(await dialog()).getByRole("button", { name: "Tải lại" }));
    expect(await screen.findByDisplayValue("700")).toBeTruthy();
    expect(screen.queryByText(/vừa được người khác ghi/)).toBeNull();
    expect(screen.queryByText("Có thay đổi chưa ghi")).toBeNull();
  });

  it("Số dư ban đầu: chưa sửa gì thì số mới của người khác hiện ngay", async () => {
    let v = opening();
    mockApi({ ...CATALOG, "GET /opening": () => v, "GET /currencies": [] });
    mount(<OpeningScreen />);
    await screen.findByDisplayValue("500");
    v = opening({ entry_no: 3, version: 2, lines: [oline("1111", "debit", 700), oline("1121", "credit", 700)] });
    await elsewhere();
    expect(await screen.findByDisplayValue("700")).toBeTruthy();
  });

  it("Số dư ban đầu: tải nền lỗi thì phần đang nhập vẫn trên màn hình", async () => {
    let bad = false;
    mockApi({ ...CATALOG, "GET /opening": () => (bad ? fail(503, "database_busy", "VAB đang bận") : opening()), "GET /currencies": [] });
    mount(<OpeningScreen />);
    await screen.findByDisplayValue("500");
    type("500", "900");
    bad = true;
    await elsewhere();
    expect(screen.getByDisplayValue("900")).toBeTruthy();
  });

  it("Số so sánh: số đang nhập còn nguyên; người khác vừa cất thì báo", async () => {
    const y = new Date().getFullYear() - 1;
    const rows = (amount: number) => [{ code: "01", name: "Doanh thu", level: 0, entry: true, amount, parts: [] }];
    let f = { statement: "B02", from: `${y}-01-01`, to: `${y}-12-31`, note: "", saved: false, books_start: `${y + 1}-01-01`, updated_at: null as string | null, rows: rows(0) };
    mockApi({ ...CATALOG, "GET /comparatives": [], "GET /comparatives/B02": () => ({ ...f }) });
    mount(<ComparativesScreen />);
    const box = await screen.findByLabelText("Số 01");
    fireEvent.change(box, { target: { value: "1000" } });
    fireEvent.blur(box);
    await elsewhere();
    expect((screen.getByLabelText("Số 01") as HTMLInputElement).value).toMatch(/1\.?000/);
    f = { ...f, saved: true, updated_at: "2027-01-02T00:00:00Z", rows: rows(77) };
    await elsewhere();
    expect((screen.getByLabelText("Số 01") as HTMLInputElement).value).toMatch(/1\.?000/);
    expect(screen.getByText(/Số so sánh vừa được người khác cất/)).toBeTruthy();
  });

  it("Cặp kết chuyển: cặp đang sửa còn nguyên", async () => {
    const pair = (to: string) => ({ from: ["521"], to, memo: "Kết chuyển giảm trừ" });
    let v = { pairs: [pair("511")], defaults: [pair("511")], result: "911", retained: "4212", custom: false, updated_by: null as string | null, updated_at: null as string | null };
    mockApi({ ...CATALOG, "GET /closing/rules": () => ({ ...v }) });
    mount(<ClosingRulesEditor startOpen />);
    const box = await screen.findByLabelText("TK nhận dòng 1");
    fireEvent.change(box, { target: { value: "5111" } });
    await elsewhere();
    expect((screen.getByLabelText("TK nhận dòng 1") as HTMLInputElement).value).toBe("5111");
    v = { ...v, pairs: [pair("5112")], custom: true, updated_by: "ktt", updated_at: "2026-12-30T00:00:00Z" };
    await elsewhere();
    expect((screen.getByLabelText("TK nhận dòng 1") as HTMLInputElement).value).toBe("5111");
    expect(screen.getByText(/Cặp kết chuyển vừa được người khác lưu/)).toBeTruthy();
  });
});

describe("DATA-003, GL-019, WEB-010: ghi số dư đầu kỳ", () => {
  it("lưới rỗng: hỏi và nêu số dòng sẽ mất rồi mới gửi clear, kèm phiên bản", async () => {
    const calls = mockApi({ ...CATALOG, "GET /opening": () => opening({ lines: [oline("1111", "debit", 500), oline("1561", "debit", 300)] }), "GET /currencies": [], "POST /opening": (b: { preview: boolean }) => saved({ entry_no: 0, preview: b.preview, replace: "clear", new_lines: 0, new_debit: 0, new_credit: 0 }) });
    mount(<OpeningScreen />);
    const u = userEvent.setup();
    await screen.findByDisplayValue("500");
    await u.click(screen.getAllByRole("button", { name: "Xóa dòng" })[0]);
    await u.click(screen.getByRole("button", { name: "Xóa dòng" }));
    await u.click(screen.getByRole("button", { name: "Ghi số dư" }));
    const box = await screen.findByRole("dialog");
    expect(box.textContent).toContain("2 dòng số dư đầu kỳ đang có sẽ bị xóa hết");
    expect(find(calls, "POST /opening").filter((c) => !c.body.preview)).toEqual([]);
    await u.click(within(box).getByRole("button", { name: "Xóa 2 dòng" }));
    await waitFor(() => expect(find(calls, "POST /opening").filter((c) => !c.body.preview)).toHaveLength(1));
    expect(find(calls, "POST /opening").at(-1)!.body).toMatchObject({ lines: [], replace: "clear", expected_version: 1 });
  });

  it("lệch Nợ, Có vẫn ghi được; dòng báo nêu số lệch và bên lệch", async () => {
    const calls = mockApi({ ...CATALOG, "GET /opening": () => opening(), "GET /currencies": [], "POST /opening": (b: { preview: boolean }) => saved({ preview: b.preview, difference: 400, difference_account: "3388", new_debit: 900 }) });
    mount(<OpeningScreen />);
    const u = userEvent.setup();
    await screen.findByDisplayValue("500");
    expect(screen.queryByText(/chưa cân/)).toBeNull();
    type("500", "900");
    expect(screen.getByText(/Số dư đầu kỳ chưa cân: tổng Nợ lớn hơn tổng Có 400/)).toBeTruthy();
    await u.click(screen.getByRole("button", { name: "Ghi số dư" }));
    await u.click(within(await screen.findByRole("dialog")).getByRole("button", { name: "Thay toàn bộ số dư" }));
    await waitFor(() => expect(find(calls, "POST /opening").at(-1)!.body).toMatchObject({ replace: "all", preview: false, expected_version: 1 }));
  });

  it("người khác ghi trước (409): giữ phần đang nhập và báo có bản mới", async () => {
    let v = opening();
    mockApi({ ...CATALOG, "GET /opening": () => v, "GET /currencies": [], "POST /opening": () => { v = opening({ entry_no: 9, version: 2 }); return fail(409, "version_conflict", "Số dư đầu kỳ vừa được người khác sửa. Tải bản mới rồi sửa tiếp."); } });
    mount(<OpeningScreen />);
    await screen.findByDisplayValue("500");
    type("500", "900");
    await userEvent.setup().click(screen.getByRole("button", { name: "Ghi số dư" }));
    expect(await screen.findByText(/Tải bản mới rồi sửa tiếp/)).toBeTruthy();
    expect(await screen.findByText(/Số dư đầu vừa được người khác ghi/)).toBeTruthy();
    expect(screen.getByDisplayValue("900")).toBeTruthy();
  });
});

const PERIODS = [1, 2, 3].map((n) => ({ id: `p${n}`, fiscal_year_id: "y1", number: n, start: `2026-0${n}-01`, end: `2026-0${n}-${n === 2 ? 28 : 30}`, locked: n === 1, locked_at: null, lock_reason: null }));
const CHECK = { from: "2026-02-01", to: "2026-02-28", last_of_year: false, blocking: 0, warnings: 2, checks: [
  { code: "PC-01", name: "Sổ cân", level: "block", outcome: "ok", message: "", details: [] },
  { code: "PC-05", name: "Chứng từ nháp", level: "warn", outcome: "fail", message: "Còn 3 chứng từ", details: [] },
  { code: "PC-07", name: "Ngoại tệ", level: "warn", outcome: "fail", message: "Chưa đánh giá lại", details: [] },
] };
const LOCK_CHECK = { date: "2026-02-28", current: "2026-01-30", months: ["02/2026"], blocking: [], warnings: [{ month: "02/2026", code: "PC-05", name: "Chứng từ nháp", message: "Còn 3 chứng từ" }, { month: "02/2026", code: "PC-07", name: "Ngoại tệ", message: "Chưa đánh giá lại" }] };
const PREVIEW = { from: "2026-03-01", to: "2026-03-30", lines: [{ debit_code: "511", credit_code: "911", amount: 100, memo: "Kết chuyển 511" }], profit: 100, entry_no: null, last_run: { from: "2026-01-01", to: "2026-01-31", entry_no: 7 } };
const CLOSING = {
  ...CATALOG, "GET /periods": PERIODS, "GET /years": [{ id: "y1", code: "2026", start: "2026-01-01", end: "2026-12-31", closed: false }], "GET /closing/preview": PREVIEW,
  "GET /periods/lock-date": { date: "2026-01-30", open_before: 0, books_start: "2026-01-01" }, "GET /periods/lock-date/check": LOCK_CHECK,
  "GET /closing/fx-revaluation": { date: "2026-03-30", lines: [], gain: 0, loss: 0, entry_no: null }, ...Object.fromEntries(PERIODS.map((p) => [`GET /periods/${p.id}/pre-close-check`, CHECK])),
};
const ALL: Grants = { period_closing: 63, period_lock: 3, period_unlock: 3, reports: 63 };
const OVERLAP = { ...fail(409, "closing_overlaps", "Khoảng 01/01/2026–31/03/2026 đã kết chuyển và giao với khoảng đang chọn. Hãy hủy lần kết chuyển đó trước."), details: { overlap: { from: "2026-01-01", to: "2026-03-31", entry_no: 12 }, last: { from: "2026-01-01", to: "2026-06-30", entry_no: 20 } } };

describe("GL-001: khoảng kết chuyển giao nhau", () => {
  it("nêu khoảng vướng, mở được bút toán, hủy lần mới nhất có lý do", async () => {
    const calls = mockApi({ ...CLOSING, "GET /closing/preview": OVERLAP, "POST /closing/cancel": { from: "2026-01-01", to: "2026-06-30", entry_no: 20, reversal_no: 21 } });
    mount(<ClosingScreen />, who(ALL));
    const u = userEvent.setup();
    expect(await screen.findByText(/giao với khoảng đang chọn/)).toBeTruthy();
    expect((screen.getByRole("button", { name: "Kết chuyển" }) as HTMLButtonElement).disabled).toBe(true);
    await u.click(screen.getByRole("button", { name: /Hủy lần kết chuyển/ }));
    await answer(u, "Chọn nhầm khoảng", "Hủy kết chuyển");
    await waitFor(() => expect(find(calls, "POST /closing/cancel")[0]?.body).toEqual({ entry_no: 20, reason: "Chọn nhầm khoảng" }));
    expect(await screen.findByText(/bút toán đảo số 21/)).toBeTruthy();
    await u.click(await screen.findByRole("button", { name: "Mở bút toán số 12" }));
    expect(location.hash).toBe("#/reports/journal?from=2026-03-31&to=2026-03-31");
  });

  it("không vướng: nêu lần kết chuyển mới nhất; thiếu quyền kết chuyển thì không có nút hủy", async () => {
    mockApi(CLOSING);
    mount(<ClosingScreen />, who({ ...ALL, period_closing: 1 }));
    expect(await screen.findByText(/Lần kết chuyển mới nhất/)).toBeTruthy();
    expect(screen.queryByRole("button", { name: /Hủy lần kết chuyển/ })).toBeNull();
  });
});

describe("GL-002: TK nhận đã có TK con", () => {
  it("nêu lỗi và dẫn sang Cặp kết chuyển", async () => {
    mockApi({ ...CLOSING, "GET /closing/preview": fail(422, "closing_target_not_leaf", "TK 511 đã có tài khoản con. Vào Cặp kết chuyển, chọn tài khoản con nhận kết chuyển của TK 521.") });
    mount(<ClosingScreen />, who(ALL));
    expect(await screen.findByText(/TK 511 đã có tài khoản con/)).toBeTruthy();
    await userEvent.setup().click(screen.getByRole("button", { name: "Mở Cặp kết chuyển" }));
    expect(location.hash).toBe("#/catalog/closing_pairs");
  });

  it("màn Cặp kết chuyển nhắc TK nhận có nhiều TK con", async () => {
    const acc = (id: string, code: string, parent: string | null) => ({ id, code, name: code, active: true, parent, object_kind: null });
    const pair = { from: ["521"], to: "511", memo: "Kết chuyển giảm trừ" };
    mockApi({ ...CATALOG, "GET /accounts": [acc("r", "511", null), acc("r1", "5111", "r"), acc("r2", "5112", "r")], "GET /closing/rules": { pairs: [pair], defaults: [pair], result: "911", retained: "4212", custom: false, updated_by: null, updated_at: null } });
    mount(<ClosingRulesEditor startOpen />);
    expect(await screen.findByText(/Dòng 1: TK 511 có tài khoản con \(5111, 5112\)/)).toBeTruthy();
  });
});

describe("GL-021: ngày của tỷ giá", () => {
  it("tỷ giá không đúng ngày đánh giá thì hiện ngày và cảnh báo", async () => {
    const lines = [{ account_code: "1122", currency: "USD", object: null, rate: "25000", rate_date: "2026-01-10", diff: 5 }];
    mockApi({ ...CLOSING, "GET /closing/fx-revaluation": { date: "2026-03-30", lines, gain: 5, loss: 0, entry_no: null } });
    mount(<ClosingScreen />, who(ALL));
    if (ON_MODERN) await userEvent.setup().click(await screen.findByRole("tab", { name: "Đánh giá lại ngoại tệ" }));
    expect(await screen.findByText(/USD dùng tỷ giá ngày 10\/01\/2026/)).toBeTruthy();
  });
});

describe("GL-013: hủy lần đánh giá lại ngoại tệ", () => {
  const openFx = async () => {
    mount(<ClosingScreen />, who(ALL));
    if (ON_MODERN) await userEvent.setup().click(await screen.findByRole("tab", { name: "Đánh giá lại ngoại tệ" }));
  };
  it("đã đánh giá ngày muộn hơn: nêu lần đó, hủy được ngay, có lý do", async () => {
    let done = false;
    const later = { ...fail(409, "not_latest_run", "Đã đánh giá lại ngoại tệ đến ngày 31/05/2026."), details: { last: { date: "2026-05-31", entry_no: 9 } } };
    const calls = mockApi({
      ...CLOSING, "GET /closing/fx-revaluation": () => (done ? { date: "2026-03-30", lines: [], gain: 0, loss: 0, entry_no: null, last_run: null } : later),
      "POST /closing/fx-revaluation/cancel": () => { done = true; return { date: "2026-05-31", entry_no: 9, reversal_no: 10 }; },
    });
    await openFx();
    const u = userEvent.setup();
    expect(await screen.findByText(/đến ngày 31\/05\/2026/)).toBeTruthy();
    await u.click(await screen.findByRole("button", { name: "Hủy lần đánh giá ngày 31/05/2026" }));
    await answer(u, "Lập lại báo cáo tháng 3", "Hủy đánh giá");
    await waitFor(() => expect(find(calls, "POST /closing/fx-revaluation/cancel")[0]?.body).toEqual({ entry_no: 9, reason: "Lập lại báo cáo tháng 3" }));
    expect(await screen.findByText(/bút toán đảo số 10/)).toBeTruthy();
    await waitFor(() => expect(screen.queryByRole("button", { name: /Hủy lần đánh giá ngày/ })).toBeNull());
  });
  it("không vướng: nêu lần muộn nhất để hủy rồi đánh giá lại", async () => {
    mockApi({ ...CLOSING, "GET /closing/fx-revaluation": { date: "2026-03-30", lines: [], gain: 0, loss: 0, entry_no: null, last_run: { date: "2026-03-30", entry_no: 8 } } });
    await openFx();
    expect(await screen.findByText(/Lần đánh giá lại muộn nhất: ngày 30\/03\/2026/)).toBeTruthy();
    expect(screen.getByRole("button", { name: "Hủy lần đánh giá ngày 30/03/2026" })).toBeTruthy();
  });
});

describe.each(["classic", "modern"] as const)("Khóa sổ theo ngày trên %s", (skin) => {
  const openLock = async (me: Me) => {
    await setSkin(skin);
    mount(<ClosingScreen />, me);
    if (skin === "modern") await userEvent.setup().click(await screen.findByRole("tab", { name: "Khóa sổ" }));
    await waitFor(() => expect(screen.getAllByRole("button", { name: "Kiểm tra" })).toHaveLength(3));
    await screen.findByText(/Sổ đang khóa đến hết ngày/);
  };
  const setDay = (d: string) => { const box = screen.getByLabelText("Khóa sổ đến ngày"); fireEvent.change(box, { target: { value: d } }); fireEvent.blur(box); };

  it("GL-020: không có quyền thì chỉ xem ngày khóa", async () => {
    mockApi(CLOSING);
    await openLock(who({ period_closing: 63, reports: 63 }));
    await screen.findByText(/Năm 2026/);
    expect(screen.queryByLabelText("Khóa sổ đến ngày")).toBeNull();
    expect(screen.queryByRole("button", { name: /^(Khóa sổ|Mở khóa|Khóa sổ năm.*)$/ })).toBeNull();
  });

  it("GL-018, WEB-012: khóa đến một ngày bất kỳ, xem hết cảnh báo, gửi mã đã xem", async () => {
    const calls = mockApi({ ...CLOSING, "POST /periods/lock-date": { from: "2026-01-30", date: "2026-02-15", pending_vouchers: 0 } });
    await openLock(who(ALL));
    setDay("15/02/2026");
    const u = userEvent.setup();
    await u.click(screen.getByRole("button", { name: "Khóa sổ" }));
    const d = await dialog();
    expect(d.textContent).toContain("đến hết ngày 15/02/2026");
    expect(d.textContent).toContain("Chứng từ nháp: Còn 3 chứng từ");
    expect(d.textContent).toContain("Ngoại tệ: Chưa đánh giá lại");
    await u.click(within(d).getByRole("button", { name: "Khóa sổ" }));
    await waitFor(() => expect(find(calls, "POST /periods/lock-date")[0]?.body).toEqual({ date: "2026-02-15", reason: "Đã xem cảnh báo: PC-05, PC-07" }));
  });

  it("còn lỗi chặn thì nêu lỗi, không hỏi khóa", async () => {
    const calls = mockApi({ ...CLOSING, "GET /periods/lock-date/check": { ...LOCK_CHECK, blocking: [{ month: "12/2026", code: "PC-08", name: "Kết chuyển", message: "Chưa kết chuyển hết" }] } });
    await openLock(who(ALL));
    await userEvent.setup().click(screen.getByRole("button", { name: "Khóa sổ" }));
    expect(await screen.findByText(/12\/2026: Kết chuyển: Chưa kết chuyển hết/)).toBeTruthy();
    expect(find(calls, "POST /periods/lock-date")).toEqual([]);
  });

  it("WEB-012: có cảnh báo mới phát sinh (409) thì cho xem lại rồi mới gửi lần hai", async () => {
    let n = 0;
    const calls = mockApi({
      ...CLOSING, "GET /periods/lock-date/check": { ...LOCK_CHECK, warnings: [] },
      "POST /periods/lock-date": () => (n++ ? { from: null, date: "2026-02-28", pending_vouchers: 0 } : { ...fail(409, "pre_close_warnings", "Còn 2 cảnh báo."), details: { warnings: LOCK_CHECK.warnings } }),
    });
    await openLock(who(ALL));
    const u = userEvent.setup();
    await u.click(screen.getByRole("button", { name: "Khóa sổ" }));
    await u.click(within(await dialog()).getByRole("button", { name: "Khóa sổ" }));
    await waitFor(() => expect(screen.getByRole("alertdialog").textContent).toContain("Còn 3 chứng từ"));
    await u.click(within(screen.getByRole("alertdialog")).getByRole("button", { name: "Khóa sổ" }));
    await waitFor(() => expect(find(calls, "POST /periods/lock-date").map((c) => c.body)).toEqual([{ date: "2026-02-28" }, { date: "2026-02-28", reason: "Đã xem cảnh báo: PC-05, PC-07" }]));
  });

  it("nhập ngày sớm hơn là mở khóa, một lý do cho mọi kỳ", async () => {
    const calls = mockApi({ ...CLOSING, "POST /periods/unlock-date": { from: "2026-01-30", date: "2026-01-10", pending_vouchers: 0 } });
    await openLock(who(ALL));
    expect(screen.queryByRole("button", { name: "Mở khóa" })).toBeNull();
    setDay("10/01/2026");
    const u = userEvent.setup();
    await u.click(screen.getByRole("button", { name: "Mở khóa" }));
    await answer(u, "Sửa hóa đơn tháng 1", "Mở khóa");
    await waitFor(() => expect(find(calls, "POST /periods/unlock-date")[0]?.body).toEqual({ date: "2026-01-10", reason: "Sửa hóa đơn tháng 1" }));
    expect(await screen.findByText(/Sổ còn khóa đến ngày 10\/01\/2026/)).toBeTruthy();
  });
});
