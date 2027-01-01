import { createHash } from "node:crypto";
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { App } from "../src/App";
import { getToken, setToken } from "../src/api";
import { PrintHead, SignBlock, StatementView } from "../src/modules/Books";
import { CompanyInfoView } from "../src/modules/CatalogMore";
import * as session from "../src/session";
import { AppProvider } from "../src/store";
import type { Me } from "../src/types";
import { CATALOG, find, ME, mockApi } from "./helpers";

const TOKEN: Record<string, string> = { a: "tok-a", b: "tok-b" };
const NAME: Record<string, string> = { a: "CÔNG TY A THỬ", b: "CÔNG TY B THỬ" };
const head = (d: string) => ({ name: NAME[d], address: "", tax_code: d === "a" ? "0101" : "0202", signers: { preparer_name: "", chief_accountant_name: `KTT ${d}`, director_name: "", director_title: "", place: "" } });
const routes = (over: object = {}) => ({
  ...CATALOG, "GET /auth/me": () => ({ ...ME, is_admin: true, grants: [], data: Object.keys(TOKEN).find((d) => TOKEN[d] === getToken()) }),
  "GET /data-files": [{ code: "a", name: NAME.a }, { code: "b", name: NAME.b }], "GET /company": { regime: "tt99" }, "GET /me/keep-session": { on: false }, ...over,
});
function other(d: string, delay = 0) {
  const c = new BroadcastChannel("vab-session");
  c.onmessage = (e: MessageEvent) => { if (e.data?.t === "ask" && (!e.data.data || e.data.data === d)) setTimeout(() => c.postMessage({ t: "give", to: e.data.id, token: TOKEN[d], data: d }), delay); };
  open.push(c);
  return c;
}
let open: BroadcastChannel[] = [];
const at = (url: string) => history.replaceState(null, "", url);
const wait = (ms: number) => act(() => new Promise<void>((r) => setTimeout(r, ms)));

beforeEach(() => { sessionStorage.clear(); at("/#/cash/list"); });
afterEach(() => { cleanup(); for (const c of open) c.close(); open = []; vi.restoreAllMocks(); session.provideSession(null, null); setToken(null); at("/"); });

describe("VAB-WEB-002: bản in theo đúng bộ dữ liệu đang mở", () => {
  const show = (d: string) => render(<AppProvider me={{ ...ME, data: d } as unknown as Me} company={NAME[d]} onLogout={() => {}}><PrintHead title="SỔ CÁI" /><SignBlock /></AppProvider>);
  it("đổi từ công ty A sang công ty B: tên, mã số thuế, người ký là của B", async () => {
    let now = "a";
    mockApi({ ...CATALOG, "GET /reports/print-header": () => head(now), "GET /company": {} });
    show("a");
    expect(await screen.findByText("KTT a")).toBeTruthy();
    cleanup();
    now = "b";
    show("b");
    expect(await screen.findByText("KTT b")).toBeTruthy();
    expect(screen.getByText("Mã số thuế: 0202")).toBeTruthy();
    expect(screen.queryByText("KTT a")).toBeNull();
  });
  it("đọc lỗi thì không nhớ lỗi: lần mở sau đọc lại", async () => {
    let ok = false;
    const calls = mockApi({ ...CATALOG, "GET /reports/print-header": () => (ok ? head("c1") : { __status: 500, code: "internal", message_vi: "lỗi" }), "GET /company": {} });
    render(<AppProvider me={{ ...ME, data: "c1" } as unknown as Me} company="C1" onLogout={() => {}}><SignBlock /></AppProvider>);
    await waitFor(() => expect(find(calls, "GET /reports/print-header")).toHaveLength(1));
    await wait(20);
    cleanup();
    ok = true;
    render(<AppProvider me={{ ...ME, data: "c1" } as unknown as Me} company="C1" onLogout={() => {}}><SignBlock /></AppProvider>);
    expect(await screen.findByText("KTT c1")).toBeTruthy();
  });
  it("cất Thông tin doanh nghiệp thì bản in đang mở lấy tên mới ngay", async () => {
    let name = "Tên cũ";
    mockApi({ ...CATALOG, "GET /reports/print-header": () => ({ ...head("a"), name }), "GET /company": () => ({ name, tax_code: "", address: "", extra: {} }), "PUT /company": () => { name = "Tên mới"; return {}; } });
    const { container } = render(<AppProvider me={{ ...ME, is_admin: true, data: "c2" } as unknown as Me} company="c2" onLogout={() => {}}><div id="in"><PrintHead title="SỔ CÁI" /></div><CompanyInfoView /></AppProvider>);
    const shown = () => container.querySelector("#in .rh-company")?.textContent;
    await waitFor(() => expect(shown()).toBe("Tên cũ"));
    fireEvent.change(await screen.findByDisplayValue("Tên cũ"), { target: { value: "Tên mới" } });
    fireEvent.click(screen.getByRole("button", { name: "Cất" }));
    await waitFor(() => expect(shown()).toBe("Tên mới"));
  });
});

describe("VAB-WEB-003: cửa sổ riêng vào đúng công ty", () => {
  it("cửa sổ mở ra mang mã bộ dữ liệu ở địa chỉ và ở tên", () => {
    const w = vi.spyOn(window, "open").mockImplementation(() => ({ closed: false }) as Window);
    expect((session.openSeparate as (h: string, k: string, d: string) => string | null)("#/cash/list", "cash", "a")).toBeNull();
    expect((session.openSeparate as (h: string, k: string, d: string) => string | null)("#/cash/list", "cash", "b")).toBeNull();
    expect(w.mock.calls.map((c) => c[0])).toEqual(["/?d=a#/cash/list", "/?d=b#/cash/list"]);
    expect(w.mock.calls[0][1]).not.toBe(w.mock.calls[1][1]);
  });
  it("địa chỉ ghi A thì vào A, dù cửa sổ của B trả lời trước", async () => {
    at("/?d=a#/cash/list");
    mockApi(routes());
    other("b"); other("a", 60);
    render(<App />);
    await waitFor(() => expect(getToken()).toBe("tok-a"));
    await waitFor(() => expect(document.body.textContent).toContain(NAME.a));
    expect(document.body.textContent).not.toContain(NAME.b);
  });
  it("thẻ mở bằng tay khi đang mở hai công ty: hỏi người dùng, chọn công ty nào vào công ty đó", async () => {
    mockApi(routes());
    other("b"); other("a", 60);
    render(<App />);
    fireEvent.click(await screen.findByRole("button", { name: "CÔNG TY A THỬ (a)" }, { timeout: 2000 }));
    await waitFor(() => expect(getToken()).toBe("tok-a"));
  });
  it("chỉ mở một công ty thì vào thẳng như trước", async () => {
    mockApi(routes());
    other("b");
    render(<App />);
    await waitFor(() => expect(getToken()).toBe("tok-b"), { timeout: 2000 });
    expect(screen.queryByText("Chọn dữ liệu kế toán")).toBeNull();
  });
});

describe("VAB-WEB-011: đăng xuất chỉ ảnh hưởng đúng phiên đó", () => {
  const sid = (t: string) => createHash("sha256").update(t).digest("hex").slice(0, 8);
  const enter = async () => {
    at("/?d=a#/cash/list");
    mockApi(routes());
    const c = other("a");
    render(<App />);
    await waitFor(() => expect(document.body.textContent).toContain(NAME.a));
    return c;
  };
  const login = () => document.querySelector("#pass");
  it("người khác cùng bộ dữ liệu đăng xuất hoặc hết phiên: cửa sổ này không đổi", async () => {
    const c = await enter();
    c.postMessage({ t: "logout", data: "a", sid: sid("tok-khac") });
    c.postMessage({ t: "expired", data: "a", sid: sid("tok-khac") });
    await wait(60);
    expect(login()).toBeNull();
    expect(getToken()).toBe("tok-a");
    expect(document.querySelector(".relogin")).toBeNull();
  });
  it("cùng phiên, không có gì chưa cất: về màn đăng nhập", async () => {
    const c = await enter();
    c.postMessage({ t: "logout", data: "a", sid: sid("tok-a") });
    await waitFor(() => expect(login()).toBeTruthy());
    expect(getToken()).toBeNull();
  });
  it("cùng phiên, đang nhập dở: giữ khung, hỏi mật khẩu tại chỗ", async () => {
    const c = await enter();
    const hold = (e: Event) => e.preventDefault();
    window.addEventListener("beforeunload", hold);
    try {
      c.postMessage({ t: "logout", data: "a", sid: sid("tok-a") });
      await waitFor(() => expect(document.querySelector(".relogin")).toBeTruthy());
      expect(login()).toBeNull();
      expect(document.body.textContent).toContain(NAME.a);
      expect(getToken()).toBeNull();
    } finally { window.removeEventListener("beforeunload", hold); }
  });
  it("hết phiên ở cửa sổ khác cùng phiên: hỏi mật khẩu tại chỗ", async () => {
    const c = await enter();
    c.postMessage({ t: "expired", data: "a", sid: sid("tok-a") });
    await waitFor(() => expect(document.querySelector(".relogin")).toBeTruthy());
  });
  it("tin gửi đi có dấu phiên, không có mã phiên", async () => {
    const c = new BroadcastChannel("vab-session"), got: unknown[] = [];
    open.push(c);
    c.onmessage = (e: MessageEvent) => got.push(e.data);
    session.announceLogout("a", session.sidOf("tok-a"));
    await wait(30);
    expect(got).toEqual([{ t: "logout", data: "a", sid: sid("tok-a") }]);
  });
  it("dấu phiên đúng SHA-256 với mọi độ dài", () => {
    for (let n = 0; n < 140; n++) { const t = "vệ~".repeat(n).slice(0, n); expect(session.sha256(t)).toBe(createHash("sha256").update(t).digest("hex")); }
  });
});

describe("VAB-GOV-001: trạng thái mẫu báo cáo", () => {
  it("hiện nguyên câu trạng thái lõi trả về, không thêm câu chờ kế toán trưởng ký", async () => {
    const status = "DRAFT: mã chỉ tiêu đã so với bảng mẫu, chưa so bản gốc.";
    mockApi({ ...CATALOG, "GET /company": {}, "GET /reports/print-header": null, "GET /reports/statements/B01": { code: "B01", name: "B01", columns: [], rows: [], checks: [], from: "2026-01-01", to: "2026-12-31", review_status: status } });
    render(<AppProvider me={ME} company="c" onLogout={() => {}}><StatementView /></AppProvider>);
    expect(await screen.findByText(status)).toBeTruthy();
    expect(screen.queryByText(/cần kế toán trưởng đối chiếu và ký/)).toBeNull();
  });
});
