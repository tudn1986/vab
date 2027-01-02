import { cleanup, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it } from "vitest";
import { buildOverhead, OverheadScreen, type OForm, type OSource } from "../src/modules/Overhead";
import { blankQty, buildRoute, buildStageRun, StageCostScreen, type SRoute, type SRun } from "../src/modules/StageCost";
import { AskHost } from "../src/components/Ask";
import { CATALOG, find, mockApi, renderApp } from "./helpers";

afterEach(cleanup);
const src: OSource[] = [{ account: "621", name: "NVL", amount: 5, fixed: false, idle: 0 }, { account: "6271", name: "Lương xưởng", amount: 8_000_000, fixed: false, idle: 0 }, { account: "6274", name: "Khấu hao", amount: 4_000_000, fixed: false, idle: 0 }];
const form: OForm = { from: "2026-03-01", to: "2026-03-31", kind: "project", basis: "direct", off: ["621"], fixed: [], capacity: "", wip: "", idle: "", memo: "", weights: [] };

describe("phân bổ chi phí chung", () => {
  it("dựng thân lệnh và bắt lỗi nhập", () => {
    expect(buildOverhead(form, src).body).toMatchObject({ accounts: ["6271", "6274"], targets: [], capacity: "" });
    expect(buildOverhead({ ...form, capacity: "80" }, src).error).toMatch(/định phí/);
    expect(buildOverhead({ ...form, capacity: "72,5", fixed: ["6274"] }, src).body).toMatchObject({ capacity: "72.5", fixed_accounts: ["6274"] });
    expect(buildOverhead({ ...form, basis: "manual" }, src).error).toMatch(/tiêu thức/);
    expect(buildOverhead({ ...form, basis: "manual", weights: [{ k: "a", code: "CT1", weight: "1,5" }] }, src).body).toMatchObject({ targets: [{ code: "CT1", weight: "1.5" }] });
    expect(buildOverhead({ ...form, off: ["621", "6271", "6274"] }, src).error).toBeTruthy();
  });
  it("mặc định chọn 627, phải tính thử rồi mới ghi sổ được", async () => {
    const run = { id: 0, kind: "project", from: form.from, to: form.to, basis: "direct", capacity: "", acct_wip: "154", acct_idle: "632", memo: "", sources: src, targets: [{ code: "CT1", name: "Công trình 1", weight: 100, amount: 12_000_000 }], total: 12_000_000, idle: 0, allocated: 12_000_000, status: "preview", cancel_reason: "" };
    const calls = mockApi({ ...CATALOG, "GET /overhead/sources": src, "GET /overhead/runs": [], "GET /dimensions": [], "POST /overhead/preview": run, "POST /overhead/runs": { ...run, id: 1, voucher_no: "PKT7" } });
    renderApp(<OverheadScreen />);
    const u = userEvent.setup();
    await screen.findByText("Lương xưởng");
    const post = () => screen.getByRole("button", { name: "Ghi sổ" }) as HTMLButtonElement;
    expect(post().disabled).toBe(true);
    await u.click(screen.getByRole("button", { name: "Tính thử" }));
    expect(await screen.findByText("CT1 Công trình 1")).toBeTruthy();
    expect(find(calls, "POST /overhead/preview")[0].body.accounts).toEqual(["6271", "6274"]);
    await u.click(post());
    expect(await screen.findByText(/PKT7/)).toBeTruthy();
  });
});

const route: SRoute = { id: 1, code: "QT1", name: "Cắt may", note: "", active: true, last_month: "2026-02", steps: [{ id: 11, seq: 1, name: "Cắt", cost_object: "CD1", cost_object_name: "", item: "BTP", material_at: "start" }, { id: 12, seq: 2, name: "May", cost_object: "CD2", cost_object_name: "", item: "", material_at: "start" }] };

describe("giá thành nhiều công đoạn", () => {
  it("kiểm tra sản lượng trước khi gửi", () => {
    const rows = [{ ...blankQty(11), completed: "100", wip: "20", percent: "50", stocked: "25", warehouse: "K1" }, { ...blankQty(12), completed: "60" }];
    expect(buildStageRun(route, "2026-03", rows).body).toMatchObject({ route_id: 1, steps: [{ step_id: 11, completed: "100", wip_percent: "50", stocked_qty: "25", warehouse: "K1" }, { step_id: 12, warehouse: "" }] });
    expect(buildStageRun(route, "2026-02", rows).error).toMatch(/2026-02/);
    expect(buildStageRun(route, "2026-03", [{ ...rows[0], percent: "" }, rows[1]]).error).toMatch(/mức độ hoàn thành/);
    expect(buildStageRun(route, "2026-03", [{ ...rows[0], stocked: "101" }, rows[1]]).error).toMatch(/lớn hơn/);
    expect(buildStageRun(route, "2026-03", [rows[0], { ...rows[1], warehouse: "K1" }]).error).toMatch(/mã hàng/);
    const s = (cost_object: string) => ({ k: cost_object, name: "x", cost_object, item: "", material_at: "start" });
    expect(buildRoute({ code: "A", name: "B", note: "", active: true, steps: [s("CD1"), s("CD1")] }, true).error).toMatch(/đã dùng/);
  });
  it("tính thử hiện giá thành từng công đoạn và khoản mục gốc của sản phẩm cuối", async () => {
    const base = { wip_open_qty: "", received_qty: "0", wip_qty: "0", wip_percent: "0", wip_method: "equivalent", stocked_qty: "0", warehouse: "", lines: [], direct_wip: 0, opening: 0, received: 0, wip: 0 };
    const run: SRun = { id: 0, route_id: 1, route_code: "QT1", route_name: "", month: "2026-03", acct_wip: "154", acct_finished: "155", memo: "", status: "preview", cancel_reason: "", warnings: ["Công đoạn 2: kiểm tra hao hụt"], steps: [
      { ...base, step_id: 11, seq: 1, name: "Cắt", cost_object: "CD1", item: "BTP", completed: "10", added: 900, finished: 900, unit_cost: 90, cells: [{ origin: 1, element: "material", opening: 0, added: 900, wip: 0, stocked: 0, moved: 900 }] },
      { ...base, step_id: 12, seq: 2, name: "May", cost_object: "CD2", item: "", completed: "10", added: 1_000, received: 900, finished: 1_000, unit_cost: 100, cells: [{ origin: 1, element: "material", opening: 0, added: 900, wip: 0, stocked: 0, moved: 900 }, { origin: 2, element: "labor", opening: 0, added: 100, wip: 0, stocked: 0, moved: 100 }] },
    ] };
    const calls = mockApi({ ...CATALOG, "GET /stagecost/routes": [{ ...route, last_month: "" }], "GET /stagecost/runs": [], "POST /stagecost/preview": run, "POST /stagecost/runs": run, "POST /account-pairs/check": { warnings: [] } });
    renderApp(<><StageCostScreen /><AskHost /></>);
    const u = userEvent.setup();
    await u.type(await screen.findByLabelText("Hoàn thành Cắt"), "10");
    await u.click(screen.getByRole("button", { name: "Tính thử" }));
    expect(await screen.findByText("Công đoạn 2: kiểm tra hao hụt")).toBeTruthy();
    expect(screen.getByText("NVL trực tiếp")).toBeTruthy();
    expect(screen.getByText("Nhân công trực tiếp")).toBeTruthy();
    expect(screen.getAllByText("1.000").length).toBeGreaterThan(0);
    await u.click(screen.getByRole("button", { name: "Ghi sổ" }));
    await u.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Ghi sổ" }));
    await waitFor(() => expect(find(calls, "POST /stagecost/runs")).toHaveLength(1));
  });
});
