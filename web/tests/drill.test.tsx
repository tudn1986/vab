import { cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { DataTable } from "../src/components/DataTable";
import { DrillCheck, useDrillTo } from "../src/components/Drill";
import { canScreen, goBack, parseHash } from "../src/drill";
import { linesQuery, linesValue, type DetailReport } from "../src/modules/DetailLines";
import { BuyModule } from "../src/modules/Trade";
import { noteAccounts } from "../src/modules/Notes";
import { PersonYearDialog, personMonths } from "../src/modules/PersonYear";
import { filterLines, linesBalance } from "../src/modules/StockReports";
import { cardRows, StockModule } from "../src/modules/Stock";
import type { StockDocLine } from "../src/stockdoc";
import type { StockCardLine } from "../src/types";
import { CATALOG, mockApi, renderApp } from "./helpers";

beforeEach(() => { history.replaceState(null, "", "/"); sessionStorage.clear(); localStorage.clear(); });
afterEach(() => { cleanup(); vi.restoreAllMocks(); });
const noop = () => {};

type R = { code: string; v: number };
const ROWS: R[] = [{ code: "A", v: 5 }, { code: "B", v: 0 }];
const COLS = [{ key: "c", title: "Mã", render: (r: R) => r.code }, { key: "v", title: "Số", render: (r: R) => String(r.v) }];

describe("bảng mở được dòng", () => {
  it("bấm mã, nhấp đúp và Enter mở cùng một dòng; dòng không mở được thì mã là chữ thường", async () => {
    const seen: string[] = [];
    renderApp(<DataTable cols={COLS} rows={ROWS} rowKey={(r) => r.code} onOpen={(r) => seen.push(r.code)} openCol="c" canOpen={(r) => r.v > 0} openTitle="Xem chi tiết dòng" />);
    const user = userEvent.setup();
    await user.click(screen.getByRole("button", { name: "A" }));
    await user.dblClick(screen.getByText("5"));
    fireEvent.keyDown(screen.getByRole("button", { name: "A" }), { key: "Enter" });
    expect(seen).toEqual(["A", "A", "A"]);
    expect(screen.queryByRole("button", { name: "B" })).toBeNull();
    await user.dblClick(screen.getByText("0"));
    expect(seen).toHaveLength(3);
  });

  it("dòng đã mở được chọn sẵn khi về lại đúng địa chỉ", async () => {
    history.replaceState(null, "", "#/reports/tb?from=2026-01-01&to=2026-03-31");
    const ui = <DataTable cols={COLS} rows={ROWS} rowKey={(r) => r.code} onOpen={noop} openCol="c" />;
    const first = renderApp(ui);
    await userEvent.setup().click(screen.getByRole("button", { name: "B" }));
    first.unmount();
    renderApp(ui);
    await waitFor(() => expect(screen.getByRole("button", { name: "B" }).closest("tr")!.className).toContain("sel"));
  });
});

describe("quyền xem", () => {
  const me = (functions: string[], is_admin = false) => ({ is_admin, grants: functions.map((f) => ({ function: f, actions: 1 })) });
  it("xét theo chức năng của màn đích", () => {
    expect(canScreen(me(["debt_reports"]), "sell", "s31")).toBe(true);
    expect(canScreen(me(["reports"]), "sell", "s31")).toBe(false);
    expect(canScreen({ is_admin: false, grants: [{ function: "reports", actions: 2 }] }, "reports", "lines")).toBe(false);
    expect(canScreen(me([], true), "stock", "card")).toBe(true);
  });
});

describe("đối chiếu số tổng", () => {
  it("khớp thì báo khớp, lệch thì ghi phần chênh, không có số tổng thì ẩn", () => {
    const { container, rerender } = renderApp(<DrillCheck p={{ so: "1000", sl: "Số dư" }} value={1000} />);
    expect(container.textContent).toContain("khớp với báo cáo này");
    rerender(<DrillCheck p={{ so: "1000", sl: "Số dư" }} value={400} />);
    expect(container.textContent).toMatch(/Chênh lệch: 600/);
    rerender(<DrillCheck p={{}} value={400} />);
    expect(container.textContent).toBe("");
  });
  it("chi tiết phát sinh: điều kiện gửi lõi và số để so", () => {
    const r = { key: "custom" as const, from: "2026-01-01", to: "2026-03-31" };
    expect(linesQuery({ account: "641", department: "KD", turnover: "1", back: "x", so: "5" }, r)).toEqual({ path: "/reports/detail-lines", q: { account: "641", department: "KD", turnover: "1", from: "2026-01-01", to: "2026-03-31" } });
    expect(linesQuery({ cash_item: "T01", account: "111" }, r)).toEqual({ path: "/cash-items/lines", q: { cash_item: "T01", from: "2026-01-01", to: "2026-03-31" } });
    const d = { turnover_only: false, opening: 10, debit: 50, credit: 20, closing: 40, rows: [] } as unknown as DetailReport;
    expect([linesValue(d), linesValue(d, "credit"), linesValue(d, "d"), linesValue(d, "c"), linesValue({ ...d, turnover_only: true })]).toEqual([40, -40, 50, 20, 30]);
  });
  it("thuyết minh: chỉ ô ghi toàn số hiệu tài khoản mới mở được", () => {
    expect(noteAccounts("131, 1388")).toEqual(["131", "1388"]);
    expect(noteAccounts("211")).toEqual(["211"]);
    expect(noteAccounts("Theo hợp đồng")).toEqual([]);
  });
});

describe("kho", () => {
  const card = (x: Partial<StockCardLine>) => ({ kind: "receipt", date: "2026-01-01", qty: "0", memo: "", doc_no: "", ...x }) as StockCardLine;
  it("tồn nhập ngày 01/01 là tồn đầu kỳ của thẻ kho xem từ 01/01", () => {
    const c = cardRows([card({ kind: "opening", qty: "10" }), card({ date: "2026-01-05", qty: "4" }), card({ kind: "issue", date: "2026-02-01", qty: "3" })], "2026-01-01", "2026-12-31");
    expect(c.opening).toBe(10);
    expect(c.rows.map((r) => r.bal)).toEqual([14, 11]);
  });
  const L = (x: Partial<StockDocLine>) => ({ key: "k", kind: "receipt", source: "slip", reason_name: "Nhập mua", item: "H1", warehouse: "K1", to_warehouse: "", qty: "5", amount: 100, debit_account: "1561", credit_account: "3311", object_code: "", object_name: "", lot_no: "", expiry: null, ...x }) as StockDocLine;
  const lines = [L({ lot_no: "L1" }), L({ kind: "issue", qty: "2", lot_no: "L1", debit_account: "632", credit_account: "1561", object_code: "KH1" }), L({ kind: "transfer", qty: "1", to_warehouse: "K2", lot_no: "L1" }), L({ item: "H2", warehouse: "K2" })];
  it("mở nhóm, lô lấy đúng các dòng; khóa trống là dòng chưa gắn", () => {
    expect(filterLines(lines, { gb: "object", gk: "chưa gắn" })).toHaveLength(3);
    expect(filterLines(lines, { gb: "contra", gk: "632" })).toHaveLength(1);
    expect(filterLines(lines, { item: "H1", wh: "K2", lot: "L1" })).toHaveLength(1);
    expect(linesBalance(filterLines(lines, { item: "H1", wh: "K1", lot: "L1" }), "K1")).toBe(2);
    expect(linesBalance(filterLines(lines, { item: "H1", wh: "K2", lot: "L1" }), "K2")).toBe(1);
  });
});

describe("lương từng tháng của một người", () => {
  const line = { code: "NV1", name: "Lê An", gross: 20, emp_bhxh: 2, emp_bhyt: 1, emp_bhtn: 1, pit: 3, advance: 0, union_due: 0, other_deduction: 0, net: 13, paid: 13 };
  const run = (id: number, month: string, status = "posted") => ({ id, month, status, voucher_no: `PKT${id}` });
  it("chỉ lấy bảng lương đã ghi sổ trong năm", () => {
    const r = personMonths([{ run: run(2, "2026-02"), lines: [line] }, { run: run(1, "2026-01"), lines: [line, { ...line, code: "NV2" }] }, { run: run(3, "2026-03", "draft"), lines: [line] }, { run: run(4, "2025-12"), lines: [line] }], "NV1", 2026);
    expect(r.map((m) => [m.month, m.insurance, m.voucher_no])).toEqual([["2026-01", 4, "PKT1"], ["2026-02", 4, "PKT2"]]);
  });
  it("hộp chi tiết đối chiếu với thuế đã khấu trừ", async () => {
    mockApi({ ...CATALOG, "GET /payroll/runs": [run(1, "2026-01"), run(2, "2026-02")], "GET /payroll/runs/1": { lines: [line] }, "GET /payroll/runs/2": { lines: [line] } });
    renderApp(<PersonYearDialog code="NV1" name="Lê An" year={2026} check={{ name: "Thuế đã khấu trừ", value: 6, of: (m) => m.pit }} onClose={noop} />);
    const d = await screen.findByRole("dialog");
    await waitFor(() => expect(d.textContent).toContain("Thuế đã khấu trừ: 6, khớp"));
    expect(within(d).getByText("PKT1")).toBeTruthy();
  });
});

describe("đi hết đường từ tổng hợp công nợ phải trả", () => {
  const row = { object_code: "NCC1", object_name: "Công ty Bình Minh", opening_debit: 0, opening_credit: 0, debit: 0, credit: 900, closing_debit: 0, closing_credit: 900 };
  it("nhấp đúp mở S31-DN cùng kỳ, cùng nhà cung cấp; Quay lại còn nguyên bộ lọc", async () => {
    const HASH = "#/buy/debt?from=2026-03-01&to=2026-03-31&rk=custom";
    history.replaceState(null, "", HASH);
    mockApi({ ...CATALOG, "GET /reports/partner-balances": { rows: [row], total: row } });
    renderApp(<BuyModule tab="debt" setTab={noop} go={noop} />);
    await userEvent.setup().dblClick(await screen.findByText("Công ty Bình Minh"));
    const h = parseHash(location.hash);
    expect([h.mod, h.tab]).toEqual(["buy", "s31"]);
    expect(h.params).toMatchObject({ account: "331", object: "NCC1", from: "2026-03-01", to: "2026-03-31", so: "-900", back: "Tổng hợp công nợ phải trả" });
    goBack();
    expect(location.hash).toBe(HASH);
  });
});

describe("tổng hợp tồn kho xuống thẻ kho", () => {
  it("mang mặt hàng, kho, kỳ và số lượng tồn", async () => {
    history.replaceState(null, "", "#/stock/summary?from=2026-01-01&to=2026-06-30&rk=custom");
    mockApi({ ...CATALOG, "GET /stock/summary": [{ warehouse: "K1", item: "H1", item_name: "Bút bi", unit: "hộp", account: "1561", opening_qty: "0", opening_amount: 0, in_qty: "5", in_amount: 100, out_qty: "2", out_amount: 40, closing_qty: "3", closing_amount: 60, provisional: false }] });
    renderApp(<StockModule tab="summary" setTab={noop} go={noop} />);
    await userEvent.setup().click(await screen.findByRole("button", { name: "H1" }));
    const h = parseHash(location.hash);
    expect([h.mod, h.tab]).toEqual(["stock", "card"]);
    expect(h.params).toMatchObject({ item: "H1", wh: "K1", from: "2026-01-01", to: "2026-06-30", so: "3" });
  });
});

function Probe() { const to = useDrillTo("Báo cáo thử")("reports", "lines"); return <button onClick={() => to?.({ account: "641" }, { name: "Chi phí", value: 7 })}>mở</button>; }
it("tên báo cáo trước, số tổng và tên số đi cùng địa chỉ", async () => {
  history.replaceState(null, "", "#/reports/mgmt?view=pnl");
  mockApi(CATALOG);
  renderApp(<Probe />);
  await userEvent.setup().click(screen.getByText("mở"));
  expect(parseHash(location.hash).params).toEqual({ account: "641", so: "7", sl: "Chi phí", back: "Báo cáo thử" });
});
