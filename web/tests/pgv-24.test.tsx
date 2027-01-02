import { cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { setReportBranch } from "../src/api";
import { BranchBar, BranchesView, limitedBranches, reportScope, scopeText } from "../src/modules/Branches";
import { AppProvider } from "../src/store";
import type { Me } from "../src/types";
import { fail, find, mockApi, renderApp } from "./helpers";

beforeEach(() => { sessionStorage.clear(); localStorage.clear(); setReportBranch(null); location.hash = ""; });
afterEach(() => cleanup());

const branch = (code: string, over: object = {}) => ({ id: code, code, name: `Đơn vị ${code}`, parent: code === "TSC" ? "" : "TSC", is_head: code === "TSC", independent: false, tax_code: "", address: "", note: "", active: true, vouchers: 0, member: true, ...over });
const row = (over: object = {}) => ({ user_id: "u1", username: "lan", display_name: "Lan", is_admin: false, active: true, all_branches: true, branches: [], ...over });
const box = (name: string) => screen.getByRole("checkbox", { name }) as HTMLInputElement;
const asAdmin = () => render(<AppProvider me={{ username: "admin", display_name: "Q", is_admin: true } as unknown as Me} company="C" onLogout={() => {}}><BranchesView /></AppProvider>);
const all = [branch("TSC"), branch("CN1"), branch("CN2")];

describe("VAB-SEC-008: gán chi nhánh cho người dùng", () => {
  it("quản trị chọn từng chi nhánh rồi cất", async () => {
    const calls = mockApi({ "GET /branches": all, "GET /user-branches": [row(), row({ user_id: "u2", username: "ba", all_branches: false, branches: ["CN2"] })], "PUT /user-branches/u1": row({ all_branches: false, branches: ["CN1"] }) });
    asAdmin();
    const u = userEvent.setup();
    const panel = await screen.findByRole("region", { name: "Người dùng theo chi nhánh" });
    expect(await within(panel).findByText("CN2")).toBeTruthy();
    await u.dblClick(await within(panel).findByText("lan"));
    await u.click(box("Mọi chi nhánh"));
    await u.click(screen.getByRole("button", { name: "Cất" }));
    expect((await screen.findByRole("alert")).textContent).toContain("Chọn ít nhất một chi nhánh");
    expect(find(calls, "PUT /user-branches/u1")).toHaveLength(0);
    await u.click(box("CN1 - Đơn vị CN1"));
    await u.click(screen.getByRole("button", { name: "Cất" }));
    await waitFor(() => expect(find(calls, "PUT /user-branches/u1")).toHaveLength(1));
    expect(find(calls, "PUT /user-branches/u1")[0].body).toEqual({ all_branches: false, branches: ["CN1"] });
  });
  it("lõi từ chối thì hiện câu báo, hộp còn mở", async () => {
    mockApi({ "GET /branches": all, "GET /user-branches": [row()], "PUT /user-branches/u1": fail(400, "invalid_input", "Không có chi nhánh mã CN1 đang dùng.") });
    asAdmin();
    const u = userEvent.setup();
    await u.dblClick(await screen.findByText("lan"));
    await u.click(screen.getByRole("button", { name: "Cất" }));
    expect((await screen.findByRole("alert")).textContent).toContain("Không có chi nhánh mã CN1");
    expect(box("Mọi chi nhánh")).toBeTruthy();
  });
  it("người không phải quản trị không thấy phần gán, không gọi đường đó", async () => {
    const calls = mockApi({ "GET /branches": all });
    renderApp(<BranchesView />);
    await screen.findByText("Đơn vị CN1");
    expect(screen.queryByRole("region", { name: "Người dùng theo chi nhánh" })).toBeNull();
    expect(find(calls, "GET /user-branches")).toHaveLength(0);
  });
});

describe("VAB-SEC-008: phạm vi của người bị giới hạn", () => {
  it("chỉ chọn được chi nhánh của mình, nhãn không ghi toàn công ty", async () => {
    mockApi({ "GET /branches": [branch("TSC", { member: false }), branch("CN1"), branch("CN2", { member: false })], "GET /branches/current": branch("CN1") });
    renderApp(<BranchBar />);
    const u = userEvent.setup();
    const bar = await screen.findByRole("button", { name: /Số liệu/ });
    expect(bar.textContent).toContain("Số liệu: CN1");
    await u.click(bar);
    const texts = screen.getAllByRole("option").map((o) => o.textContent);
    expect(texts).toEqual(["CN1 - Đơn vị CN1", "Mọi chi nhánh của tôi (CN1)", "CN1 - Đơn vị CN1"]);
    expect(limitedBranches()).toEqual(["CN1"]);
    expect(scopeText(reportScope("B02"))).toBe("CN1");
    expect(reportScope("S10-DN")).toBeNull();
    location.hash = "#/tax/input";
    expect(scopeText(reportScope())).toBe("CN1");
  });
  it("người thuộc mọi chi nhánh: như trước", async () => {
    mockApi({ "GET /branches": all, "GET /branches/current": branch("TSC") });
    renderApp(<BranchBar />);
    expect((await screen.findByRole("button", { name: /Số liệu/ })).textContent).toContain("toàn công ty");
    expect(limitedBranches()).toBeNull();
    expect(reportScope("B02")).toBeNull();
  });
});
