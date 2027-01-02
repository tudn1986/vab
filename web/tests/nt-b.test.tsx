import { act, cleanup, render, screen, waitFor } from "@testing-library/react";
import { useEffect } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { AppProvider, MAX_TABS, parseRoute, useApp } from "../src/store";
import { Workspace, readHash } from "../src/App";
import { CATALOG, ME, mockApi } from "./helpers";

type App = ReturnType<typeof useApp>;
const flush = () => new Promise((r) => setTimeout(r, 0));

beforeEach(() => { sessionStorage.clear(); history.replaceState(null, "", "#/cash/flow"); });
afterEach(() => { cleanup(); vi.restoreAllMocks(); });

function Harness({ onApp, dirty = false }: { onApp: (a: App) => void; dirty?: boolean }) {
  const app = useApp();
  const { setGuard } = app;
  useEffect(() => setGuard("voucher", () => dirty), [setGuard, dirty]);
  onApp(app);
  return null;
}
const mount = (ui: React.ReactNode) => render(<AppProvider me={ME} company="MAU" onLogout={() => {}} pageOf={readHash}>{ui}</AppProvider>);

describe("đọc địa chỉ thẻ", () => {
  it("chứng từ, chứng từ mua bán, trang", () => {
    expect(parseRoute("#/v/PC/abc", readHash)).toEqual({ kind: "voucher", type: "PC", id: "abc" });
    expect(parseRoute("#/t/purchase/x1", readHash)).toEqual({ kind: "trade", tkind: "purchase", id: "x1" });
    expect(parseRoute("#/reports/ledger?account=131", readHash)).toEqual({ kind: "page", mod: "reports", tab: "ledger" });
  });
});

describe("thẻ làm việc", () => {
  it("mở chứng từ là mở thẻ mới; mở lại đúng chứng từ thì chuyển tới thẻ cũ, không thêm thẻ", async () => {
    mockApi(CATALOG);
    let app!: App;
    mount(<Harness onApp={(a) => { app = a; }} />);
    await act(flush);
    expect(app.work.tabs.map((t) => t.key)).toEqual(["p:cash"]);
    await act(async () => { app.openVoucher({ type: "PC", id: "v1" }); await flush(); });
    expect(location.hash).toBe("#/v/PC/v1");
    expect(app.work.tabs.map((t) => t.key)).toEqual(["p:cash", "v:v1"]);
    await act(async () => { app.openVoucher({ type: "PC", id: "v2" }); await flush(); });
    await act(async () => { app.openVoucher({ type: "PC", id: "v1" }); await flush(); });
    expect(app.work.tabs.map((t) => t.key)).toEqual(["p:cash", "v:v1", "v:v2"]);
    expect(app.work.tabs.find((t) => t.uid === app.work.active)?.key).toBe("v:v1");
  });

  it("CS-01: đang nhập dở mà mở chứng từ khác thì chứng từ cũ còn nguyên ở thẻ của nó, không phải hỏi", async () => {
    mockApi(CATALOG);
    let app!: App;
    const ask = vi.spyOn(window, "confirm");
    mount(<Harness dirty onApp={(a) => { app = a; }} />);
    await act(async () => { app.openVoucher({ type: "PC" }); await flush(); });
    await act(async () => { app.openVoucher({ type: "PC", id: "v9" }); await flush(); });
    expect(app.work.tabs.filter((t) => t.kind === "voucher")).toHaveLength(2);
    expect(ask).not.toHaveBeenCalled();
  });

  it("đóng thẻ còn phần chưa cất thì hỏi; chọn ở lại thì thẻ vẫn mở", async () => {
    mockApi(CATALOG);
    let app!: App;
    mount(<Harness onApp={(a) => { app = a; }} />);
    await act(async () => { app.openVoucher({ type: "PC", id: "v1" }); await flush(); });
    const t = app.work.tabs.find((x) => x.key === "v:v1")!;
    const off = app.work.guard(t.uid, () => true);
    const ask = vi.spyOn(window, "confirm").mockReturnValue(false);
    await act(async () => { await app.work.close(t.uid); });
    expect(ask).toHaveBeenCalledTimes(1);
    expect(app.work.tabs.some((x) => x.key === "v:v1")).toBe(true);
    ask.mockReturnValue(true);
    await act(async () => { await app.work.close(t.uid); });
    expect(app.work.tabs.some((x) => x.key === "v:v1")).toBe(false);
    expect(app.work.closedCount).toBe(1);
    off();
    await act(async () => { app.work.reopen(); await flush(); });
    expect(app.work.tabs.some((x) => x.key === "v:v1")).toBe(true);
  });

  it(`giới hạn ${MAX_TABS} thẻ`, async () => {
    mockApi(CATALOG);
    let app!: App;
    mount(<Harness onApp={(a) => { app = a; }} />);
    for (let i = 0; i < MAX_TABS + 2; i++) await act(async () => { app.openVoucher({ type: "PC", id: `x${i}` }); await flush(); });
    expect(app.work.tabs).toHaveLength(MAX_TABS);
  });

  it("chuyển phân hệ giữ trang con của thẻ cũ; Alt+PageDown chuyển thẻ", async () => {
    mockApi(CATALOG);
    let app!: App;
    mount(<Harness onApp={(a) => { app = a; }} />);
    await act(async () => { location.hash = "#/cash/list"; await flush(); });
    await act(async () => { location.hash = "#/reports/home"; await flush(); });
    await act(async () => { app.work.openModule("cash", "#/cash/flow"); await flush(); });
    expect(location.hash).toBe("#/cash/list");
    await act(async () => { app.work.move(1); await flush(); });
    expect(location.hash).toBe("#/reports/home");
  });

  it("tải lại trang thì mở lại các thẻ đã có (chỉ địa chỉ)", async () => {
    mockApi(CATALOG);
    let app!: App;
    const r = mount(<Harness onApp={(a) => { app = a; }} />);
    await act(async () => { app.openVoucher({ type: "PC", id: "v1" }); await flush(); });
    await act(async () => { app.openVoucher({ type: "PT" }); await flush(); });
    r.unmount();
    mount(<Harness onApp={(a) => { app = a; }} />);
    await act(flush);
    const keys = app.work.tabs.map((t) => t.key);
    expect(keys).toContain("p:cash");
    expect(keys).toContain("v:v1");
    expect(keys.filter((k) => k.startsWith("v:new-"))).toHaveLength(1);
    expect(keys).toHaveLength(3);
  });
});

describe("Workspace", () => {
  it("vẽ thanh thẻ; chứng từ mở thành thẻ, đóng thẻ quay về phân hệ", async () => {
    mockApi({ ...CATALOG, "GET /company": { foreign_enabled: false, functional_currency: "VND" }, "GET /currencies": [] });
    let app!: App;
    mount(<><Harness onApp={(a) => { app = a; }} /><Workspace /></>);
    await waitFor(() => expect(screen.getByRole("tab", { name: /Tiền mặt/ })).toBeTruthy());
    await act(async () => { app.openVoucher({ type: "PC" }); await flush(); });
    expect(screen.getByRole("tab", { name: /Phiếu chi mới/ }).getAttribute("aria-selected")).toBe("true");
    expect(document.title).toMatch(/Phiếu chi · MAU/);
    const t = app.work.tabs.find((x) => x.kind === "voucher")!;
    await act(async () => { await app.work.close(t.uid); });
    expect(screen.getByRole("tab", { name: /Tiền mặt/ }).getAttribute("aria-selected")).toBe("true");
  });
});
