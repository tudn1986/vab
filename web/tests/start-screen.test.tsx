import { cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { Login } from "../src/Login";
import { goTo } from "../src/components/StartPanels";
import { find, mockApi } from "./helpers";

process.env.TZ = "UTC";
afterEach(() => { cleanup(); vi.restoreAllMocks(); });

const T = Date.UTC(2026, 11, 23, 7, 5) / 1000;
const local = { version: "0.3.0-alpha.3", on_server: true, lan: false, lan_urls: [], can_setup: true, saved_lan: false, saved_port: 8686, restart_needed: false };
const demo = { code: "demo", name: "Công ty Demo", file: "demo.vab", created_at: "", size_bytes: 2.5 * 1024 * 1024, modified_at: T, last_backup_at: T - 3600 };

describe("Màn hình khởi động", () => {
  it("trên máy chủ: hiện thông tin dữ liệu và đủ các việc khác", async () => {
    mockApi({ "GET /data-files": [demo], "GET /vab-web/config.json": { allow_setup: true }, "GET /start/info": local });
    render(<Login onIn={vi.fn()} />);
    await screen.findByText("Công ty Demo (demo)");
    expect(await screen.findByText(/Ghi lần cuối 23\/12\/2026 07:05 · 2,5 MB · sao lưu lần cuối 23\/12\/2026 06:05/)).toBeTruthy();
    for (const name of ["Tạo dữ liệu kế toán mới", "Mở từ tệp sao lưu (.vab)", "Khôi phục bản sao lưu trên máy này", "Kết nối máy chủ VAB khác", "Chia sẻ trong mạng LAN"]) {
      expect(await screen.findByRole("button", { name })).toBeTruthy();
    }
    expect(screen.getByText(/Chỉ dùng trên máy này/)).toBeTruthy();
  });

  it("hiện cổng đang dùng và cảnh báo khi cổng 2945 bận phải chuyển sang 8686", async () => {
    const warn = "Cảnh báo: cổng 2945 đang bận. VAB chuyển sang dùng cổng 8686.";
    mockApi({ "GET /data-files": [demo], "GET /vab-web/config.json": { allow_setup: true }, "GET /start/info": { ...local, version: "0.4.1", port: 8686, default_port: 2945, port_warning: warn } });
    render(<Login onIn={vi.fn()} />);
    const warnEl = await screen.findByRole("alert");
    expect(warnEl.textContent).toBe(warn);
    expect(screen.getByText(/Cổng sử dụng:/).textContent).toContain("Cổng sử dụng:");
  });

  it("chưa sao lưu lần nào thì nhắc", async () => {
    mockApi({ "GET /data-files": [{ ...demo, last_backup_at: null }], "GET /vab-web/config.json": { allow_setup: true }, "GET /start/info": local });
    const { container } = render(<Login onIn={vi.fn()} />);
    await screen.findByText(/chưa có bản sao lưu trên máy chủ/);
    expect(container.querySelector("#dataFacts")!.className).toContain("warntext");
  });

  it("máy khác trong mạng LAN chỉ đăng nhập, không tạo, không khôi phục, không kết nối tiếp", async () => {
    mockApi({
      "GET /data-files": [demo], "GET /vab-web/config.json": { allow_setup: true },
      "GET /start/info": { ...local, on_server: false, lan: true, can_setup: false },
    });
    const { container } = render(<Login onIn={vi.fn()} />);
    await screen.findByText(/do người quản trị mở trên máy chủ VAB/);
    expect(container.querySelector("#newData")).toBeNull();
    expect(container.querySelector("#serverBackups")).toBeNull();
    expect(container.querySelector("#connectServer")).toBeNull();
    expect(screen.queryByText("Mở từ tệp sao lưu (.vab)")).toBeNull();
    expect(screen.getByText(/Máy chủ VAB 0.3.0-alpha.3 tại/)).toBeTruthy();
  });

  it("khôi phục bản sao lưu trên máy chủ: trùng mã thì giữ cả hai rồi chọn sẵn dữ liệu mới", async () => {
    let files = [demo];
    const calls = mockApi({
      "GET /data-files": () => files, "GET /vab-web/config.json": { allow_setup: true }, "GET /start/info": local,
      "GET /setup/backups": [
        { file: "demo-20261223-0605.vab", code: "demo", name: "Công ty Demo", size_bytes: 900_000, modified_at: T - 3600 },
        { file: "cu-20261101-0800.vab", code: "cu", name: null, size_bytes: 500_000, modified_at: T - 50 * 86400 },
      ],
      "POST /setup/backups/demo-20261223-0605.vab/open": { status: "conflict", code: "demo", name: "Công ty Demo", id: "abc", vouchers: 3, last_voucher_date: "2026-12-20", current_vouchers: 5, current_last_voucher_date: "2026-12-22" },
      "POST /setup/restore/abc": () => { files = [...files, { ...demo, code: "demo-2", name: "Công ty Demo (bản 2)" }]; return { status: "done", code: "demo-2", name: "Công ty Demo (bản 2)", id: null, vouchers: 3 }; },
    });
    const { container } = render(<Login onIn={vi.fn()} />);
    const u = userEvent.setup();
    await u.click(await screen.findByRole("button", { name: "Khôi phục bản sao lưu trên máy này" }));
    expect(await screen.findByText(/máy chủ không còn dữ liệu này/)).toBeTruthy();
    await u.click(screen.getByRole("button", { name: "Mở bản demo-20261223-0605.vab" }));
    await u.click(await screen.findByRole("button", { name: "Giữ cả hai" }));
    await waitFor(() => expect((container.querySelector("#dataFile") as HTMLSelectElement).value).toBe("demo-2"));
    expect(find(calls, "POST /setup/restore/abc")[0].body).toMatchObject({ mode: "keep_both" });
  });

  it("kết nối máy chủ khác: kiểm tra, nhớ tên rồi mở sang", async () => {
    const open = vi.spyOn(goTo, "open").mockImplementation(() => undefined);
    const calls = mockApi({
      "GET /data-files": [demo], "GET /vab-web/config.json": { allow_setup: true }, "GET /start/info": local,
      "GET /start/servers": [{ url: "http://10.0.0.5:8686/", name: "Máy cũ", last_used: T - 86400 }],
      "POST /start/probe": { url: "http://192.168.1.10:8686/", version: "0.3.0-alpha.2", same_version: false },
      "PUT /start/servers": (b: { servers: unknown[] }) => b.servers,
    });
    const { container } = render(<Login onIn={vi.fn()} />);
    const u = userEvent.setup();
    await u.click(await screen.findByRole("button", { name: "Kết nối máy chủ VAB khác" }));
    await screen.findByText("Máy cũ");
    await u.type(container.querySelector("#serverAddr")!, "192.168.1.10");
    await u.click(screen.getByRole("button", { name: "Kiểm tra kết nối" }));
    await screen.findByText(/khác phiên bản/);
    await u.type(container.querySelector("#serverName")!, "Máy kế toán trưởng");
    await u.click(screen.getByRole("button", { name: "Mở máy chủ này" }));
    await waitFor(() => expect(open).toHaveBeenCalledWith("http://192.168.1.10:8686/"));
    expect(find(calls, "POST /start/probe")[0].body).toEqual({ address: "192.168.1.10" });
    const saved = find(calls, "PUT /start/servers")[0].body.servers;
    expect(saved[0]).toMatchObject({ url: "http://192.168.1.10:8686/", name: "Máy kế toán trưởng" });
    expect(saved[1]).toMatchObject({ url: "http://10.0.0.5:8686/" });
  });

  it("bật chia sẻ LAN: cất lựa chọn và nhắc chạy lại", async () => {
    const calls = mockApi({
      "GET /data-files": [demo], "GET /vab-web/config.json": { allow_setup: true }, "GET /start/info": local,
      "PUT /start/lan": { ...local, saved_lan: true, restart_needed: true },
    });
    render(<Login onIn={vi.fn()} />);
    const u = userEvent.setup();
    await u.click(await screen.findByRole("button", { name: "Chia sẻ trong mạng LAN" }));
    await u.click(screen.getByLabelText(/Cho máy khác trong mạng LAN/));
    expect((screen.getByLabelText(/Mã hóa kết nối/) as HTMLInputElement).checked).toBe(true);
    await screen.findByText(/VAB tự tạo chứng chỉ/);
    await u.click(screen.getByLabelText(/Mã hóa kết nối/));
    await screen.findByText(/không mã hóa/);
    await u.click(screen.getByLabelText(/Mã hóa kết nối/));
    await u.click(screen.getByRole("button", { name: "Cất" }));
    await screen.findByText(/bấm Thoát VAB ở menu người dùng rồi mở lại/);
    expect(find(calls, "PUT /start/lan")[0].body).toEqual({ enabled: true, port: 8686, https: true });
  });

  it("máy chủ đang chạy HTTPS: hiện dấu vân tay và chỗ tải chứng chỉ gốc", async () => {
    const fp = "AB:CD:EF:01";
    mockApi({
      "GET /data-files": [demo], "GET /vab-web/config.json": { allow_setup: true },
      "GET /start/info": { ...local, lan: true, saved_lan: true, lan_urls: ["https://192.168.1.10:8686/"], https: true, saved_https: true, fingerprint: fp, ca_download: true, icon: 1 },
    });
    render(<Login onIn={vi.fn()} />);
    const u = userEvent.setup();
    await u.click(await screen.findByRole("button", { name: "Thiết lập LAN" }));
    expect(screen.getByText("https://192.168.1.10:8686/")).toBeTruthy();
    expect(screen.getByText(fp)).toBeTruthy();
    expect(screen.getByRole("link", { name: "Tải chứng chỉ gốc" }).getAttribute("href")).toBe("/vab-ca.crt");
  });

  it("chọn biểu tượng VAB; trên Windows bật chạy ngầm khi đăng nhập", async () => {
    const win = { ...local, icon: 1, windows: true, autostart: false };
    const calls = mockApi({
      "GET /data-files": [demo], "GET /vab-web/config.json": { allow_setup: true }, "GET /start/info": win,
      "PUT /start/icon": { ...win, icon: 4 }, "PUT /start/lan": { ...win, autostart: true },
    });
    render(<Login onIn={vi.fn()} />);
    const u = userEvent.setup();
    await u.click(await screen.findByRole("button", { name: "Chia sẻ trong mạng LAN" }));
    await u.click(screen.getByRole("radio", { name: "Đồng xu" }));
    await screen.findByText(/Lối tắt VAB trên màn hình nền dùng biểu tượng này/);
    expect(find(calls, "PUT /start/icon")[0].body).toEqual({ icon: 4 });
    await u.click(screen.getByLabelText(/Chạy VAB ngầm mỗi khi đăng nhập Windows/));
    await u.click(screen.getByRole("button", { name: "Cất" }));
    await waitFor(() => expect(find(calls, "PUT /start/lan")[0].body).toEqual({ enabled: false, port: null, https: true, autostart: true }));
  });
});
