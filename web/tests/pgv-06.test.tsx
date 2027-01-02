import { cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { RolesView, UsersView } from "../src/modules/Admin";
import { find, mockApi, renderApp } from "./helpers";

beforeEach(() => { sessionStorage.clear(); localStorage.clear(); });
afterEach(() => cleanup());

const box = (name: string) => screen.getByRole("checkbox", { name }) as HTMLInputElement;
const role = (over: object = {}) => ({ code: "KTTH", name: "Kế toán tổng hợp", is_admin: false, version: 3, grants: [["reports", 1]], ...over });
const branch = (code: string, over: object = {}) => ({ id: code, code, name: `Đơn vị ${code}`, parent: "", is_head: false, independent: false, tax_code: "", address: "", note: "", active: true, vouchers: 0, ...over });
const person = (over: object = {}) => ({ id: "u1", username: "lan", display_name: "Lan", is_admin: false, self_posting: false, active: true, roles: ["KTTH"], ...over });

describe("VAB-GL-020: quyền khóa sổ", () => {
  it("vai trò khác Kế toán trưởng: ô Khóa kỳ, Mở khóa kỳ mờ, có dòng giải thích, không gửi lên", async () => {
    const calls = mockApi({ "GET /roles": [role({ grants: [["reports", 1], ["period_lock", 3]] })], "GET /users": [], "PUT /roles/KTTH": { ok: true } });
    renderApp(<RolesView />);
    fireEvent.click(await screen.findByText("KTTH"));
    expect(box("Khóa kỳ: Xem").disabled).toBe(true);
    expect(box("Khóa kỳ: Xem").checked).toBe(false);
    expect(box("Mở khóa kỳ: Thêm").disabled).toBe(true);
    expect(box("Kết chuyển cuối kỳ: Xem").disabled).toBe(false);
    expect(screen.getByText(/Chỉ vai trò Quản trị dữ liệu và Kế toán trưởng được khóa, mở khóa sổ/)).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Xem" }));
    fireEvent.click(screen.getByRole("button", { name: "Khóa kỳ" }));
    expect(box("Báo cáo tài chính: Xem").checked).toBe(true);
    expect(box("Khóa kỳ: Xem").checked).toBe(false);
    fireEvent.click(screen.getByRole("button", { name: "Cất" }));
    await waitFor(() => expect(find(calls, "PUT /roles/KTTH")).toHaveLength(1));
    const sent = find(calls, "PUT /roles/KTTH")[0].body.grants.map((g: { function: string }) => g.function);
    expect(sent).toContain("financial_statements");
    expect(sent).not.toContain("period_lock");
    expect(sent).not.toContain("period_unlock");
  });
  it("Kế toán trưởng vẫn được giao hai quyền này", async () => {
    mockApi({ "GET /roles": [role({ code: "KTT", name: "Kế toán trưởng", grants: [["period_lock", 3]] })], "GET /users": [] });
    renderApp(<RolesView />);
    fireEvent.click(await screen.findByText("KTT"));
    expect(box("Khóa kỳ: Xem").checked).toBe(true);
    expect(box("Mở khóa kỳ: Xem").disabled).toBe(false);
  });
});

describe("VAB-WEB-010: hai người cùng sửa một vai trò", () => {
  it("gửi phiên bản; bị báo trùng thì nêu ai vừa sửa, Xem bản mới giữ phần đang đổi rồi cất được", async () => {
    let stored = role();
    const calls = mockApi({
      "GET /roles": () => [stored], "GET /users": [],
      "PUT /roles/KTTH": (b: { expected_version: number }) => b.expected_version === stored.version ? { ok: true }
        : { __status: 409, code: "version_conflict", message_vi: "Vai trò này vừa được người khác sửa. Tải bản mới rồi sửa tiếp.", details: { by: "binh", at: "2026-12-30T02:00:00Z" } },
    });
    renderApp(<RolesView />);
    fireEvent.click(await screen.findByText("KTTH"));
    fireEvent.click(box("Kho: Xem"));
    stored = role({ version: 4, grants: [["reports", 1], ["accounts", 1]] });
    fireEvent.click(screen.getByRole("button", { name: "Cất" }));
    const alert = await screen.findByRole("alert");
    expect(alert.textContent).toContain("vừa được người khác sửa");
    expect(alert.textContent).toContain("binh");
    expect(find(calls, "PUT /roles/KTTH")[0].body.expected_version).toBe(3);
    expect(box("Kho: Xem").checked).toBe(true);
    fireEvent.click(within(alert).getByRole("button", { name: "Xem bản mới" }));
    await waitFor(() => expect(box("Hệ thống tài khoản: Xem").checked).toBe(true));
    expect(box("Kho: Xem").checked).toBe(true);
    fireEvent.click(screen.getByRole("button", { name: "Cất" }));
    await waitFor(() => expect(find(calls, "PUT /roles/KTTH")).toHaveLength(2));
    const last = find(calls, "PUT /roles/KTTH")[1].body;
    expect(last.expected_version).toBe(4);
    expect(last.grants).toEqual(expect.arrayContaining([{ function: "accounts", actions: 1 }, { function: "stock", actions: 1 }]));
  });
});

describe("VAB-SEC-008: chi nhánh của người dùng mới", () => {
  const fill = async () => {
    const u = userEvent.setup();
    await u.click(await screen.findByRole("button", { name: /Thêm người dùng/ }));
    await u.type(screen.getByLabelText("Tên đăng nhập"), "minh");
    await u.type(screen.getByLabelText("Mật khẩu"), "matkhau-456");
    await u.type(screen.getByLabelText("Nhập lại mật khẩu"), "matkhau-456");
    await u.click(box("Kế toán tổng hợp (KTTH)"));
    return u;
  };
  it("công ty nhiều chi nhánh: phải chọn chi nhánh mới cất được", async () => {
    const calls = mockApi({ "GET /users": [], "GET /roles": [role()], "GET /branches": [branch("TSC", { is_head: true }), branch("CN1"), branch("CU", { active: false })], "POST /users": { id: "x" } });
    renderApp(<UsersView />);
    const u = await fill();
    await screen.findByRole("checkbox", { name: "Mọi chi nhánh" });
    expect(screen.queryByRole("checkbox", { name: /CU/ })).toBeNull();
    await u.click(screen.getByRole("button", { name: "Cất" }));
    expect((await screen.findByRole("alert")).textContent).toContain("Chọn chi nhánh");
    expect(find(calls, "POST /users")).toHaveLength(0);
    await u.click(box("Đơn vị CN1 (CN1)"));
    await u.click(screen.getByRole("button", { name: "Cất" }));
    await waitFor(() => expect(find(calls, "POST /users")).toHaveLength(1));
    expect(find(calls, "POST /users")[0].body).toMatchObject({ all_branches: false, branches: ["CN1"] });
  });
  it("công ty một chi nhánh: không hỏi", async () => {
    const calls = mockApi({ "GET /users": [], "GET /roles": [role()], "GET /branches": [branch("TSC", { is_head: true })], "POST /users": { id: "x" } });
    renderApp(<UsersView />);
    const u = await fill();
    expect(screen.queryByRole("checkbox", { name: "Mọi chi nhánh" })).toBeNull();
    await u.click(screen.getByRole("button", { name: "Cất" }));
    await waitFor(() => expect(find(calls, "POST /users")).toHaveLength(1));
  });
});

describe("VAB-SEC-015: mở khóa đăng nhập", () => {
  it("người đang bị tạm khóa có nút Mở khóa đăng nhập", async () => {
    const calls = mockApi({ "GET /users": [person({ locked_until: "2099-01-01T00:00:00Z" })], "GET /roles": [role()], "PUT /users/u1": { ok: true } });
    renderApp(<UsersView />);
    expect(await screen.findByText("Tạm khóa")).toBeTruthy();
    fireEvent.click(screen.getByText("lan"));
    fireEvent.click(await screen.findByRole("button", { name: "Mở khóa đăng nhập" }));
    await waitFor(() => expect(find(calls, "PUT /users/u1")).toHaveLength(1));
    expect(find(calls, "PUT /users/u1")[0].body).toEqual({ unlock: true });
    await waitFor(() => expect(screen.queryByRole("button", { name: "Mở khóa đăng nhập" })).toBeNull());
  });
  it("người không bị khóa thì không có nút đó", async () => {
    mockApi({ "GET /users": [person()], "GET /roles": [role()] });
    renderApp(<UsersView />);
    fireEvent.click(await screen.findByText("lan"));
    expect(await screen.findByRole("button", { name: "Cất" })).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Mở khóa đăng nhập" })).toBeNull();
  });
});
