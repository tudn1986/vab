import { cleanup, fireEvent, screen, waitFor } from "@testing-library/react";
import { useState } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { useNavGuard } from "../src/a11y";
import { AskHost } from "../src/components/Ask";
import { DataTable } from "../src/components/DataTable";
import { wholeYear } from "../src/components/EmptyPeriod";
import { isEntry, RefreshButton } from "../src/components/Refresh";
import { ToastHost } from "../src/components/Toast";
import { DepositBookView, DetailLedgerView, glDepositBook, unassignedBook } from "../src/modules/Ledgers";
import { Page } from "../src/modules/Modules";
import { useApp, useLoad } from "../src/store";
import { api } from "../src/api";
import { CATALOG, fail, find, mockApi, renderApp } from "./helpers";

const row = (entry_no: number, account_code: string, contra_code: string, debit: number, credit: number, memo = "m") => ({ entry_no, posting_date: "2026-12-05", voucher_no: `CT${entry_no}`, voucher_id: `v${entry_no}`, voucher_type: "PKT", memo, account_code, contra_code, debit, credit });
const led = (account: string, rows: ReturnType<typeof row>[], open = 0) => {
  const pd = rows.reduce((s, r) => s + r.debit, 0), pc = rows.reduce((s, r) => s + r.credit, 0), c = open + pd - pc;
  return { account, from: "", to: "", open_debit: Math.max(open, 0), open_credit: Math.max(-open, 0), period_debit: pd, period_credit: pc, close_debit: Math.max(c, 0), close_credit: Math.max(-c, 0), rows };
};
const BASE = { ...CATALOG, "GET /data-rev": { rev: 1 }, "GET /reports/print-header": null, "GET /company": {}, "GET /bank-accounts": [] };
beforeEach(() => { sessionStorage.clear(); location.hash = "#/reports/detail"; });
afterEach(cleanup);

describe("sổ chi tiết S38 đủ dòng", () => {
  it("phần không gắn đối tượng là sổ cái trừ các dòng đã có đối tượng, kể cả dòng giống hệt nhau", () => {
    const l = led("3335", [row(1, "3335", "642", 0, 50), row(1, "3335", "642", 0, 50), row(2, "3335", "642", 0, 30)], -10);
    const books = [{ object_code: "NV1", object_name: "A", opening: -4, closing: -54, rows: [{ ...row(1, "3335", "642", 0, 50), original_debit: 0, original_credit: 0 }] }];
    const r = unassignedBook(l, books, "x")!;
    expect(r.rows.map((x) => [x.entry_no, x.credit])).toEqual([[1, 50], [2, 30]]);
    expect([r.opening, r.closing]).toEqual([-6, -86]);
    expect(unassignedBook(led("331", [row(1, "3335", "642", 0, 50)], -4), books, "x")).toBeNull();
  });

  it("TK không theo dõi đối tượng (lõi trả sổ theo đối tượng rỗng) vẫn có đủ dòng", async () => {
    location.hash = "#/reports/detail?account=1121&from=2026-12-01&to=2026-12-31&rk=custom";
    mockApi({ ...BASE, "GET /reports/trial-balance": { rows: [{ code: "1121", name: "", level: 2 }], totals: {} }, "GET /reports/detail-ledger": [], "GET /reports/ledger": led("1121", [row(7, "1121", "331", 0, 900)]) });
    renderApp(<DetailLedgerView />);
    await screen.findByText("CT7");
    expect(screen.queryByText(/không có số dư hay phát sinh/)).toBeNull();
    expect(screen.queryByText(/chưa gắn đối tượng/)).toBeNull();
  });

  it("dòng quên gắn đối tượng hiện ở cuối sổ và có cảnh báo", async () => {
    location.hash = "#/reports/detail?account=3311&from=2026-12-01&to=2026-12-31&rk=custom";
    const a = row(1, "3311", "642", 0, 100), b = row(2, "3311", "642", 0, 70);
    mockApi({ ...BASE, "GET /reports/trial-balance": { rows: [], totals: {} }, "GET /reports/detail-ledger": [{ object_code: "NCC1", object_name: "Bình Minh", opening: 0, closing: -100, rows: [{ ...a, original_debit: 0, original_credit: 0 }] }], "GET /reports/ledger": led("3311", [a, b]) });
    renderApp(<DetailLedgerView />);
    await screen.findByText("CT2");
    expect(screen.getByText(/TK 3311 có 1 dòng chưa gắn đối tượng/)).toBeTruthy();
  });

  it("chưa chọn TK thì mở TK có số liệu, không mở 131 trống; kỳ trống thì cho xem cả năm", async () => {
    const calls = mockApi({
      ...BASE, "GET /reports/trial-balance": { rows: [{ code: "3311", name: "", level: 2 }], totals: {} }, "GET /reports/detail-ledger": [],
      "GET /reports/ledger": (_b: unknown, u: URL) => (u.searchParams.get("from")!.endsWith("-01-01") ? led("3311", [row(5, "3311", "642", 0, 9)]) : led("3311", [], -9)),
    });
    location.hash = "#/reports/detail?from=2026-11-01&to=2026-11-30&rk=custom";
    renderApp(<DetailLedgerView />);
    fireEvent.click(await screen.findByRole("button", { name: "Xem cả năm 2026" }));
    await screen.findByText("CT5");
    expect(find(calls, "GET /reports/ledger").every((c) => c.url.searchParams.get("account") === "3311")).toBe(true);
  });
});

it("S08: TK 112 chưa gắn tài khoản ngân hàng vẫn xem được sổ", async () => {
  expect(glDepositBook(led("1121", [row(1, "1121", "131", 50, 0), row(2, "1121", "331", 0, 30)], 100)).rows.map((r) => r.balance)).toEqual([150, 120]);
  location.hash = "#/reports/bank?from=2026-12-01&to=2026-12-31&rk=custom";
  mockApi({ ...BASE, "GET /reports/deposit-summary": { rows: [], rest: { opening: 0, debit: 0, credit: 30, closing: -30 }, total: { opening: 0, debit: 0, credit: 30, closing: -30 } }, "GET /reports/ledger": led("1121", [row(9, "1121", "331", 0, 30)]) });
  renderApp(<DepositBookView />);
  fireEvent.click(await screen.findByRole("button", { name: "1121" }));
  await screen.findByText("CT9");
});

it("bảng có khóa trùng: đổi kỳ không giữ lại dòng của kỳ trước", async () => {
  mockApi({});
  function T() {
    const [rows, set] = useState(["t1a", "t1b", "t1c"]);
    return <><button onClick={() => set(["t2a", "t2b"])}>đổi kỳ</button><DataTable cols={[{ key: "x", title: "X", render: (r: string) => r }]} rows={rows} rowKey={(r) => (r.startsWith("t1") ? "bt1" : "bt2")} noExport filterRow={false} /></>;
  }
  const v = renderApp(<T />);
  const body = () => Array.from(v.container.querySelectorAll("tbody tr")).map((r) => r.textContent);
  expect(body()).toEqual(["t1a", "t1b", "t1c"]);
  fireEvent.click(screen.getByText("đổi kỳ"));
  expect(body()).toEqual(["t2a", "t2b"]);
});

it("chỉ gợi ý cả năm khi kỳ hẹp hơn năm", () => {
  expect(wholeYear({ key: "custom", from: "2025-12-01", to: "2025-12-31" })).toEqual({ key: "custom", from: "2025-01-01", to: "2025-12-31" });
  expect(wholeYear({ key: "year", from: "2025-01-01", to: "2025-12-31" })).toBeNull();
});

describe("nút Cập nhật", () => {
  function Screen({ dirty = false }: { dirty?: boolean }) {
    const { objects } = useApp();
    const d = useLoad(() => api.get<{ n: number }>("/reports/x"), []);
    useNavGuard(() => dirty, "Số dư đang nhập chưa ghi. Rời trang thì phần vừa nhập sẽ mất.");
    return <div>{d.error || `n=${d.data?.n ?? ""}`} dt={objects.length}<input aria-label="ô nhập" /><div className="toolbar"><input aria-label="ô lọc" /></div></div>;
  }
  const page = (tab: string, dirty = false) => <><Page title="Kho" tabs={[]} tab={tab} setTab={() => undefined}><Screen dirty={dirty} /></Page><AskHost /><ToastHost /></>;

  it("lấy lại số của màn và danh mục, báo giờ khi xong", async () => {
    let n = 1;
    const calls = mockApi({ ...BASE, "GET /reports/x": () => ({ n }) });
    renderApp(page("summary"));
    await screen.findByText(/n=1/);
    n = 2;
    const before = find(calls, "GET /accounts").length;
    fireEvent.click(screen.getByRole("button", { name: "Cập nhật" }));
    await screen.findByText(/n=2/);
    await screen.findByText(/^Đã cập nhật \d\d:\d\d$/);
    expect(find(calls, "GET /accounts").length).toBe(before + 1);
  });

  it("máy chủ lỗi thì không báo đã cập nhật, danh mục giữ nguyên", async () => {
    let bad = false;
    const err = () => fail(500, "internal", "Lỗi máy chủ thử");
    mockApi({ ...BASE, "GET /reports/x": () => (bad ? err() : { n: 1 }), "GET /accounts": () => (bad ? err() : CATALOG["GET /accounts"]), "GET /objects": () => (bad ? err() : CATALOG["GET /objects"]) });
    renderApp(page("summary"));
    await screen.findByText(/n=1 dt=2/);
    bad = true;
    fireEvent.click(screen.getByRole("button", { name: "Cập nhật" }));
    await screen.findByText("Chưa cập nhật được");
    expect(screen.queryByText(/Đã cập nhật/)).toBeNull();
    expect(screen.getByText(/dt=2/)).toBeTruthy();
  });

  it("đang nhập dở thì hỏi lại; gõ ô lọc thì không hỏi", async () => {
    const calls = mockApi({ ...BASE, "GET /reports/x": { n: 1 } });
    renderApp(page("summary"));
    await screen.findByText(/n=1/);
    const reads = () => find(calls, "GET /reports/x").length;
    fireEvent.input(screen.getByLabelText("ô lọc"), { target: { value: "a" } });
    fireEvent.click(screen.getByRole("button", { name: "Cập nhật" }));
    await screen.findByText(/Đã cập nhật/);
    const n = reads();
    fireEvent.input(screen.getByLabelText("ô nhập"), { target: { value: "a" } });
    fireEvent.click(screen.getByRole("button", { name: "Cập nhật" }));
    await screen.findByText("Cập nhật khi chưa cất?");
    expect(reads()).toBe(n);
  });

  it("màn có cảnh báo chưa ghi thì hỏi lại; sơ đồ quy trình không có nút", async () => {
    mockApi({ ...BASE, "GET /reports/x": { n: 1 } });
    renderApp(page("summary", true));
    await screen.findByText(/n=1/);
    fireEvent.click(screen.getByRole("button", { name: "Cập nhật" }));
    await screen.findByText(/Số dư đang nhập chưa ghi\. Cập nhật thì phần này có thể mất\./);
    cleanup();
    renderApp(<Page title="Kho" tabs={[]} tab="flow" setTab={() => undefined}><i /></Page>);
    expect(screen.queryByRole("button", { name: "Cập nhật" })).toBeNull();
  });

  it("ô đánh dấu dòng trong bảng, ô trong hộp thoại không tính là phần nhập", () => {
    document.body.innerHTML = '<table class="grid"><tbody><tr><td><input id="a" type="checkbox"><input id="b"></td></tr></tbody></table><div class="overlay"><input id="c"></div>';
    const f = (id: string) => isEntry(document.getElementById(id));
    expect([f("a"), f("b"), f("c")]).toEqual([false, true, false]);
    document.body.innerHTML = "";
  });
});

it("vừa cất xong mà máy khác ghi thì vẫn báo có số liệu mới (trước đây bị bỏ qua 35 giây)", async () => {
  vi.useFakeTimers({ shouldAdvanceTime: true });
  try {
    let rev = 10;
    mockApi({ ...BASE, "GET /data-rev": () => ({ rev }) });
    function S() { const { remote, bump } = useApp(); return <><button onClick={bump}>cất</button><p>{remote ? `mới ${remote.rev}` : "chưa có"}</p></>; }
    renderApp(<S />);
    await vi.advanceTimersByTimeAsync(100);
    rev = 11;
    fireEvent.click(screen.getByText("cất"));
    await vi.advanceTimersByTimeAsync(100);
    await vi.advanceTimersByTimeAsync(30000);
    expect(screen.getByText("chưa có")).toBeTruthy();
    fireEvent.click(screen.getByText("cất"));
    await vi.advanceTimersByTimeAsync(100);
    rev = 12;
    await vi.advanceTimersByTimeAsync(30000);
    await waitFor(() => expect(screen.getByText("mới 12")).toBeTruthy());
  } finally { vi.useRealTimers(); }
});
