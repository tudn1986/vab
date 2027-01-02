import { cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it } from "vitest";
import { InboxView } from "../src/modules/Inbox";
import { GdtAccountPanel, type GdtAccount } from "../src/modules/gdtTools";
import { AskHost } from "../src/components/Ask";
import { AppProvider } from "../src/store";
import type { Me } from "../src/types";
import { CATALOG, fail, find, ME, mockApi, renderApp } from "./helpers";

afterEach(() => { cleanup(); location.hash = ""; });

const MST = "0101234567";
const acc = (state: GdtAccount["state"]): GdtAccount => ({ state, username: state === "none" ? "" : MST, updated_by: state === "none" ? "" : "admin", updated_at: state === "none" ? "" : "2026-12-25T10:00:00Z" });
const IMG = "data:image/svg+xml;base64,PHN2Zy8+";
const base = (state: GdtAccount["state"]) => ({
  ...CATALOG, "GET /company": { tax_code: MST }, "GET /gdt/status": { logged_in: false, username: "", saved: acc(state) }, "POST /gdt/captcha": { image: IMG },
});
const openDialog = async () => {
  renderApp(<InboxView />);
  await userEvent.click(screen.getByRole("button", { name: /Tra cứu Cổng thuế/ }));
  return screen.findByRole("dialog");
};

describe("hộp tra cứu Cổng với tài khoản đã lưu", () => {
  it("chỉ hỏi mã xác nhận, tự lấy mã một lần, Enter để đăng nhập, không gửi tên hay mật khẩu", async () => {
    let logged = false;
    const calls = mockApi({
      ...base("ready"), "GET /gdt/status": () => ({ logged_in: logged, username: logged ? MST : "", saved: acc("ready") }),
      "POST /gdt/login": () => { logged = true; return { logged_in: true, username: MST, saved: acc("ready") }; },
    });
    const d = await openDialog();
    expect(await within(d).findByAltText("Mã xác nhận")).toBeTruthy();
    expect(within(d).queryByLabelText("Mật khẩu Cổng")).toBeNull();
    expect(within(d).queryByLabelText("Tên đăng nhập Cổng")).toBeNull();
    expect(within(d).queryByText(/Trang đang chạy HTTP/)).toBeNull();
    const code = within(d).getByRole("textbox", { name: "Mã xác nhận" });
    await waitFor(() => expect(document.activeElement).toBe(code));
    await userEvent.type(code, "abcd{Enter}");
    expect(await within(d).findByText(/Đang đăng nhập Cổng với tài khoản/)).toBeTruthy();
    expect(find(calls, "POST /gdt/login").map((c) => c.body)).toEqual([{ saved: true, captcha: "abcd" }]);
    expect(find(calls, "POST /gdt/captcha")).toHaveLength(1);
    logged = false;
    await userEvent.click(within(d).getByRole("button", { name: "Đăng xuất Cổng" }));
    expect(await within(d).findByAltText("Mã xác nhận")).toBeTruthy();
    expect(find(calls, "POST /gdt/captcha")).toHaveLength(2);
  });

  it("Cổng từ chối thì giữ lời báo lỗi, đổi mã mới, xóa mã cũ; tạm ngừng thì quay về nhập tay", async () => {
    let n = 0;
    const calls = mockApi({
      ...base("ready"), "GET /gdt/status": () => ({ logged_in: false, username: "", saved: acc(n >= 2 ? "paused" : "ready") }),
      "POST /gdt/login": () => { n++; return fail(409, "gdt_login_failed", `Cổng từ chối đăng nhập lần ${n}`); },
    });
    const d = await openDialog();
    await within(d).findByAltText("Mã xác nhận");
    await userEvent.type(within(d).getByRole("textbox", { name: "Mã xác nhận" }), "aaaa{Enter}");
    expect(await within(d).findByText("Cổng từ chối đăng nhập lần 1")).toBeTruthy();
    await waitFor(() => expect(find(calls, "POST /gdt/captcha")).toHaveLength(2));
    expect(within(d).getByText("Cổng từ chối đăng nhập lần 1")).toBeTruthy();
    const code = within(d).getByRole("textbox", { name: "Mã xác nhận" }) as HTMLInputElement;
    expect(code.value).toBe("");
    await userEvent.type(code, "bbbb{Enter}");
    expect(await within(d).findByText(/VAB tạm ngừng dùng/)).toBeTruthy();
    expect(within(d).getByLabelText("Mật khẩu Cổng")).toBeTruthy();
    expect(within(d).getByText("Cổng từ chối đăng nhập lần 2")).toBeTruthy();
  });

  it("vẫn đăng nhập được bằng tài khoản khác", async () => {
    const calls = mockApi({ ...base("ready"), "POST /gdt/login": { logged_in: true, username: "x", saved: acc("ready") } });
    const d = await openDialog();
    await within(d).findByAltText("Mã xác nhận");
    await userEvent.click(within(d).getByText("Đăng nhập bằng tài khoản khác"));
    await userEvent.type(within(d).getByLabelText("Tên đăng nhập Cổng"), MST);
    await userEvent.type(within(d).getByLabelText("Mật khẩu Cổng"), "mk");
    await userEvent.type(within(d).getByRole("textbox", { name: "Mã xác nhận" }), "abcd");
    await userEvent.click(within(d).getByRole("button", { name: "Đăng nhập" }));
    await waitFor(() => expect(find(calls, "POST /gdt/login")).toHaveLength(1));
    expect(find(calls, "POST /gdt/login")[0].body).toEqual({ username: MST, password: "mk", captcha: "abcd" });
  });

  it("chưa lưu, hoặc lõi cũ không trả tình trạng: nhập tay như trước, không tự gọi Cổng", async () => {
    const calls = mockApi(base("none"));
    let d = await openDialog();
    expect(await within(d).findByLabelText("Mật khẩu Cổng")).toBeTruthy();
    expect(find(calls, "POST /gdt/captcha")).toHaveLength(0);
    const seen: string[] = [];
    const on = (e: HashChangeEvent) => { seen.push(new URL(e.newURL).hash); };
    window.addEventListener("hashchange", on);
    await userEvent.click(within(d).getByText("Thiết lập, Cổng hóa đơn điện tử"));
    await waitFor(() => expect(seen).toContain("#/system/gdt"));
    window.removeEventListener("hashchange", on);
    cleanup();
    mockApi({ ...base("none"), "GET /gdt/status": { logged_in: false, username: "" } });
    d = await openDialog();
    expect(await within(d).findByLabelText("Mật khẩu Cổng")).toBeTruthy();
  });
});

const panel = (me: Me) => render(<AppProvider me={me} company="Công ty thử" onLogout={() => {}}><GdtAccountPanel /><AskHost /></AppProvider>);
const ADMIN = { ...ME, is_admin: true, grants: [] } as unknown as Me;

describe("Thiết lập, Cổng hóa đơn điện tử: tài khoản", () => {
  it("lưu rồi xóa; ô mật khẩu trống lại sau khi lưu", async () => {
    let state: GdtAccount["state"] = "none";
    const calls = mockApi({
      "GET /company": { tax_code: MST }, "GET /gdt/account": () => acc(state),
      "PUT /gdt/account": () => { state = "ready"; return acc(state); }, "DELETE /gdt/account": () => { state = "none"; return acc(state); },
    });
    panel(ADMIN);
    const user = (await screen.findByLabelText("Tên đăng nhập (mã số thuế)")) as HTMLInputElement;
    await waitFor(() => expect(user.value).toBe(MST));
    await userEvent.click(screen.getByRole("button", { name: "Lưu tài khoản" }));
    expect(screen.getByText("Nhập tên đăng nhập và mật khẩu của Cổng.")).toBeTruthy();
    await userEvent.type(screen.getByLabelText("Mật khẩu"), "bi mat");
    await userEvent.click(screen.getByRole("button", { name: "Lưu tài khoản" }));
    expect(await screen.findByText(/admin lưu ngày 25\/12\/2026/)).toBeTruthy();
    expect(find(calls, "PUT /gdt/account")[0].body).toEqual({ username: MST, password: "bi mat" });
    expect((screen.getByLabelText("Mật khẩu mới") as HTMLInputElement).value).toBe("");
    expect(document.body.textContent).not.toContain("bi mat");
    await userEvent.click(screen.getByRole("button", { name: "Xóa tài khoản đã lưu" }));
    await userEvent.click(await screen.findByRole("button", { name: "Xóa" }));
    expect(await screen.findByText(/Chưa lưu tài khoản/)).toBeTruthy();
  });

  it("không có quyền sửa Thiết lập thì chỉ xem; tài khoản tạm ngừng thì nói rõ; lõi cũ thì báo cần bản mới", async () => {
    mockApi({ "GET /company": { tax_code: MST }, "GET /gdt/account": acc("paused") });
    panel({ ...ME, is_admin: false, grants: [{ function: "settings", actions: 1 }] } as unknown as Me);
    expect(await screen.findByText(/VAB tạm ngừng dùng/)).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Lưu tài khoản" })).toBeNull();
    cleanup();
    mockApi({ "GET /company": { tax_code: MST } });
    panel(ADMIN);
    expect(await screen.findByText(/cần bản lõi từ 25\/12\/2026/)).toBeTruthy();
  });
});
