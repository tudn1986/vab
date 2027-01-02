import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { StopBanner } from "../src/components/StopBanner";

const calls: string[] = [];
const replies: Record<string, unknown> = {};
vi.mock("../src/api", () => ({
  api: {
    peek: (p: string) => { calls.push(`GET ${p}`); return Promise.resolve(replies[p]); },
    del: (p: string) => { calls.push(`DELETE ${p}`); replies["/health"] = { status: "ok" }; return Promise.resolve({}); },
  },
  errText: String,
}));
vi.mock("../src/store", () => ({ useApp: () => ({ me: { is_admin: true } }) }));

afterEach(() => { cleanup(); calls.length = 0; });

describe("dải báo máy chủ sắp dừng", () => {
  it("đếm ngược và cho quản trị ở máy chủ hủy lệnh", async () => {
    replies["/start/info"] = { lan: true };
    replies["/health"] = { status: "ok", stop_in_seconds: 272 };
    render(<StopBanner onServer onStopNow={() => {}} onStopped={() => {}} />);
    expect((await screen.findByRole("timer")).textContent).toBe("4:32");
    fireEvent.click(screen.getByText("Hủy dừng"));
    await waitFor(() => expect(screen.queryByRole("timer")).toBeNull());
    expect(calls).toContain("DELETE /system/shutdown/schedule");
  });

  it("máy trạm chỉ thấy đồng hồ, không có nút", async () => {
    replies["/start/info"] = { lan: true };
    replies["/health"] = { status: "ok", stop_in_seconds: 60 };
    render(<StopBanner onServer={false} onStopNow={() => {}} onStopped={() => {}} />);
    await screen.findByRole("timer");
    expect(screen.queryByText("Dừng ngay")).toBeNull();
  });

  it("dùng một mình thì không hỏi máy chủ", async () => {
    replies["/start/info"] = { lan: false };
    const { container } = render(<StopBanner onServer onStopNow={() => {}} onStopped={() => {}} />);
    await waitFor(() => expect(calls).toContain("GET /start/info"));
    expect(calls).not.toContain("GET /health");
    expect(container.textContent).toBe("");
  });
});
