import { cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { Login } from "../src/Login";
import { fail, find, mockApi } from "./helpers";

afterEach(cleanup);

describe("Đăng nhập", () => {
  it("gửi dữ liệu đã chọn và báo tên công ty khi vào được", async () => {
    const calls = mockApi({
      "GET /data-files": [{ code: "demo", name: "Công ty Demo" }],
      "POST /auth/login": { token: "t-1" },
      "GET /auth/me": { username: "ketoan" },
    });
    const onIn = vi.fn();
    const { container } = render(<Login onIn={onIn} />);
    await screen.findByText("Công ty Demo (demo)");
    const u = userEvent.setup();
    await u.type(container.querySelector("#user")!, "ketoan");
    await u.type(container.querySelector("#pass")!, "mat-khau-thu");
    await u.click(screen.getByRole("button", { name: "Đăng nhập" }));
    await waitFor(() => expect(onIn).toHaveBeenCalledWith({ username: "ketoan" }, "Công ty Demo", "demo"));
    expect(find(calls, "POST /auth/login")[0].body).toEqual({ data: "demo", username: "ketoan", password: "mat-khau-thu" });
    const me = (globalThis.fetch as unknown as { mock: { calls: [string, RequestInit][] } }).mock.calls.find((c) => String(c[0]).endsWith("/auth/me"))!;
    expect((me[1].headers as Record<string, string>).Authorization).toBe("Bearer t-1");
  });

  it("sai mật khẩu thì hiện lời báo của lõi", async () => {
    mockApi({ "GET /data-files": [{ code: "demo", name: "Công ty Demo" }], "POST /auth/login": fail(401, "bad_credentials", "Tên đăng nhập hoặc mật khẩu không đúng.") });
    const onIn = vi.fn();
    const { container } = render(<Login onIn={onIn} />);
    await screen.findByText("Công ty Demo (demo)");
    const u = userEvent.setup();
    await u.type(container.querySelector("#user")!, "ketoan");
    await u.type(container.querySelector("#pass")!, "sai");
    await u.click(screen.getByRole("button", { name: "Đăng nhập" }));
    await screen.findByText("Tên đăng nhập hoặc mật khẩu không đúng.");
    expect(onIn).not.toHaveBeenCalled();
  });
});
