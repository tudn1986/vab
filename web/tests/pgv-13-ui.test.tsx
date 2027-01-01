import { cleanup, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { Login } from "../src/Login";
import { mockApi } from "./helpers";

afterEach(cleanup);

const why = "Không bật được HTTPS: tls/vab-ca.key bị hỏng.";
const info = {
  version: "0.3.0", on_server: true, lan: false, lan_urls: [], can_setup: true, saved_lan: true, saved_port: 8686,
  restart_needed: true, https: false, saved_https: true, https_error: why,
};

describe("HTTPS không bật được", () => {
  it("báo ở chân màn đăng nhập và ở bảng chia sẻ LAN", async () => {
    mockApi({ "GET /data-files": [], "GET /vab-web/config.json": { allow_setup: true }, "GET /start/info": info });
    render(<Login onIn={vi.fn()} />);
    const a = await screen.findByRole("alert");
    expect(a.textContent).toContain(why);
    expect(a.textContent).toContain("Máy khác trong mạng chưa vào được");
    expect(screen.queryByText(/Chạy lại VAB để áp dụng/)).toBeNull();
    await userEvent.setup().click(screen.getByRole("button", { name: "Chia sẻ trong mạng LAN" }));
    expect((await screen.findByRole("alert")).textContent).toContain(why);
  });
  it("không có lỗi thì không hiện gì", async () => {
    mockApi({ "GET /data-files": [], "GET /vab-web/config.json": { allow_setup: true }, "GET /start/info": { ...info, https_error: null } });
    render(<Login onIn={vi.fn()} />);
    await screen.findByText(/Chạy lại VAB để áp dụng/);
    expect(screen.queryByRole("alert")).toBeNull();
  });
});
