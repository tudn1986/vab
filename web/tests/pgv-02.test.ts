import { cleanup, fireEvent, screen, waitFor } from "@testing-library/react";
import { createElement } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { api, setReportBranch, reportBranch, setToken } from "../src/api";
import { PayrollRuns } from "../src/modules/Payroll";
import { mockApi, renderApp } from "./helpers";

interface Sent { url: string; headers: Record<string, string> }
let sent: Sent[] = [];
type Reply = { status: number; body?: unknown } | "down";

function server(...replies: Reply[]) {
  sent = [];
  let n = 0;
  vi.stubGlobal("fetch", async (url: string, init?: RequestInit) => {
    sent.push({ url, headers: { ...(init?.headers as Record<string, string>) } });
    const r = replies[Math.min(n++, replies.length - 1)];
    if (r === "down") throw new TypeError("network");
    const text = r.body === undefined ? "" : JSON.stringify(r.body);
    const res = { ok: r.status < 300, status: r.status, headers: new Headers(), text: async () => text, json: async () => JSON.parse(text) };
    return { ...res, clone: () => res } as unknown as Response;
  });
}
const keys = () => sent.map((s) => s.headers["Idempotency-Key"]);

beforeEach(() => setToken("acme~1"));
afterEach(() => { vi.unstubAllGlobals(); vi.restoreAllMocks(); vi.useRealTimers(); setToken(null); });

describe("DATA-004: khóa chống ghi trùng", () => {
  it("gửi lại sau khi mất mạng dùng lại khóa; có câu trả lời rồi thì lần sau khóa mới", async () => {
    server("down", { status: 200, body: {} });
    await expect(api.post("/payroll/advances", { amount: 1 })).rejects.toThrow();
    await api.post("/payroll/advances", { amount: 1 });
    await api.post("/payroll/advances", { amount: 1 });
    const [first, again, later] = keys();
    expect(first).toBeTruthy();
    expect(again).toBe(first);
    expect(later).not.toBe(first);
  });

  it("nội dung khác thì khóa khác; bấm đúp cùng nội dung thì cùng khóa", async () => {
    server({ status: 200, body: {} });
    await Promise.all([api.post("/cit/adjustments", { amount: 1 }), api.post("/cit/adjustments", { amount: 1 }), api.post("/cit/adjustments", { amount: 2 })]);
    const [a, b, c] = keys();
    expect(b).toBe(a);
    expect(c).not.toBe(a);
  });

  it("màn hình tự đưa khóa thì giữ nguyên; xem trước và đăng nhập không kèm khóa", async () => {
    server({ status: 200, body: {} });
    await api.post("/assets", {}, "cua-man-hinh");
    await api.preview("POST", "/trade/sales", {});
    await api.post("/auth/login", { username: "a" });
    expect(keys()).toEqual(["cua-man-hinh", undefined, undefined]);
  });
});

describe("WEB-005: bộ lọc chi nhánh theo phiên", () => {
  it("đổi phiên thì về toàn công ty; đường /auth/ không mang chi nhánh", async () => {
    server({ status: 200, body: {} });
    setReportBranch({ branch: "CN1", only: false });
    await api.get("/auth/me");
    await api.get("/reports/journal");
    setToken(null);
    expect(reportBranch()).toBeNull();
    setToken("other~2");
    await api.get("/reports/journal");
    expect(sent.map((s) => s.url.includes("branch="))).toEqual([false, true, false]);
  });
});

describe("API-004: VAB đang bận ghi", () => {
  it("tự gửi lại cùng khóa rồi trả kết quả", async () => {
    vi.useFakeTimers();
    server({ status: 503, body: { code: "database_busy", message_vi: "bận" } }, { status: 200, body: { id: 1 } });
    const p = api.post("/cit/adjustments", { amount: 3 });
    await vi.advanceTimersByTimeAsync(1000);
    await expect(p).resolves.toEqual({ id: 1 });
    expect(keys()[1]).toBe(keys()[0]);
  });

  it("bận mãi thì thôi sau vài lần và báo cho người dùng", async () => {
    vi.useFakeTimers();
    server({ status: 503, body: { code: "database_busy", message_vi: "VAB đang bận ghi" } });
    const p = expect(api.post("/cit/adjustments", { amount: 4 })).rejects.toThrow("VAB đang bận ghi");
    await vi.advanceTimersByTimeAsync(10_000);
    await p;
    expect(sent.length).toBe(4);
  });
});

describe("GL-019: xác nhận ghi vào TK chờ", () => {
  const missing = { status: 422, body: { code: "account_missing", message_vi: "Dòng 1 chưa chọn TK Có.", details: { can_confirm: true } } };

  it("đồng ý thì gửi lại đúng yêu cầu đó kèm lời xác nhận", async () => {
    vi.spyOn(window, "confirm").mockReturnValue(true);
    server(missing, { status: 200, body: { ok: 1 } });
    await expect(api.post("/vouchers", { memo: "x" })).resolves.toEqual({ ok: 1 });
    expect(sent.map((s) => s.headers["X-Vab-Confirm-Pending"])).toEqual([undefined, "1"]);
    expect(keys()[1]).toBe(keys()[0]);
  });

  it("không đồng ý thì không gửi lại", async () => {
    vi.spyOn(window, "confirm").mockReturnValue(false);
    server(missing);
    await expect(api.post("/vouchers", { memo: "y" })).rejects.toThrow("chưa chọn TK Có");
    expect(sent.length).toBe(1);
  });
});

describe("DATA-004: màn Bảng lương không giữ một khóa cho cả màn", () => {
  it("lập, rồi lập lại đúng tháng đó (sau khi xóa nháp hoặc hủy) thì gửi khóa mới", async () => {
    mockApi({ "GET /payroll/runs": [], "POST /payroll/runs": { id: 7, month: "2026-12" } });
    renderApp(createElement(PayrollRuns));
    const nut = await screen.findByRole("button", { name: /Lập bảng lương/ });
    const gui = () => vi.mocked(globalThis.fetch).mock.calls.filter(([u, i]) => i?.method === "POST" && String(u).includes("/payroll/runs"));
    fireEvent.click(nut);
    await waitFor(() => expect(gui()).toHaveLength(1));
    await new Promise((r) => setTimeout(r, 20));
    fireEvent.click(nut);
    await waitFor(() => expect(gui()).toHaveLength(2));
    const [a, b] = gui().map(([, i]) => (i!.headers as Record<string, string>)["Idempotency-Key"]);
    expect(a).toBeTruthy();
    expect(b).not.toBe(a);
    cleanup();
  });
});
