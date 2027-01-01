import { afterEach, describe, expect, it, vi } from "vitest";
import { askSession, MAX_WINDOWS, openSeparate, provideSession } from "../src/session";

afterEach(() => { vi.restoreAllMocks(); provideSession(null, null); });

const hasBC = typeof BroadcastChannel !== "undefined";

describe("phiên dùng chung", () => {
  it.skipIf(!hasBC)("thẻ mới hỏi thì cửa sổ đang đăng nhập trao phiên; không ai trả lời thì đăng nhập như cũ", async () => {
    const other = new BroadcastChannel("vab-session");
    other.onmessage = (e: MessageEvent) => { if (e.data?.t === "ask") other.postMessage({ t: "give", to: e.data.id, token: "MAU~abc", data: "MAU" }); };
    expect(await askSession(800)).toEqual({ token: "MAU~abc", data: "MAU" });
    other.close();
    expect(await askSession(100)).toBeNull();
  });

  it.skipIf(!hasBC)("cửa sổ đang đăng nhập trả lời câu hỏi và nhận tin đăng xuất", async () => {
    const out = vi.fn();
    provideSession(() => ({ token: "MAU~xyz", data: "MAU" }), out);
    const asker = new BroadcastChannel("vab-session");
    const got = new Promise<unknown>((res) => { asker.onmessage = (e: MessageEvent) => { if (e.data?.t === "give") res(e.data); }; });
    asker.postMessage({ t: "ask", id: "q1" });
    expect(await got).toMatchObject({ to: "q1", token: "MAU~xyz", data: "MAU" });
    asker.postMessage({ t: "logout", data: "MAU" });
    await new Promise((r) => setTimeout(r, 50));
    expect(out).toHaveBeenCalledWith("MAU");
    asker.close();
  });
});

describe("cửa sổ riêng", () => {
  it(`mở tối đa ${MAX_WINDOWS} cửa sổ; trình duyệt chặn thì báo`, () => {
    const open = vi.spyOn(window, "open").mockImplementation(() => ({ closed: false }) as Window);
    for (let i = 0; i < MAX_WINDOWS; i++) expect(openSeparate(`#/v/PC/${i}`, `v:${i}`)).toBeNull();
    expect(openSeparate("#/v/PC/x", "v:x")).toMatch(/Đang mở 6 cửa sổ/);
    expect(open.mock.calls[0][1]).toBe("vab-win-v_0");
    expect(String(open.mock.calls[0][2])).toMatch(/popup,width=\d+,height=\d+/);
  });
});
