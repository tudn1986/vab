import { cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { readHash } from "../src/App";
import { AskHost } from "../src/components/Ask";
import { ToastHost } from "../src/components/Toast";
import { AssetList, AssetRuns } from "../src/modules/Assets";
import { setSkin } from "../src/skin";
import { AppProvider } from "../src/store";
import type { Me } from "../src/types";
import { CATALOG, find, ME, mockApi } from "./helpers";

beforeEach(async () => { sessionStorage.clear(); localStorage.clear(); history.replaceState(null, "", "#/assets"); await setSkin("classic"); });
afterEach(() => { cleanup(); vi.restoreAllMocks(); localStorage.clear(); });
const mount = (ui: React.ReactNode) => render(<AppProvider me={{ ...ME, is_admin: true } as Me} company="Công ty thử" onLogout={() => {}} pageOf={readHash}><AskHost /><ToastHost />{ui}</AppProvider>);
const line = (code: string, amount: number) => ({ code, name: "Máy " + code, kind: "fixed", amount, expense_account: "6274", credit_account: "2141" });
const WARN = "Thẻ B Máy B còn thiếu tháng 04/2026 thuộc kỳ đã khóa, chưa chạy trong lần này.";

describe("tính khấu hao khi có thẻ thiếu tháng", () => {
  it("nêu thẻ bị bỏ lại, vẫn ghi sổ được các thẻ khác và không tự ghi bù", async () => {
    const calls = mockApi({ ...CATALOG, "GET /assets/runs": [], "GET /assets/runs/preview": { lines: [line("A", 1000000)], total: 1000000, warnings: [WARN], catch_up: 2000000 }, "POST /assets/runs": { vouchers: ["PKT00001"], lines: [], total: 0 } });
    mount(<AssetRuns />);
    const u = userEvent.setup();
    expect(await screen.findByText(WARN)).toBeTruthy();
    await u.click(screen.getByRole("button", { name: "Tính và ghi sổ" }));
    await u.click(await screen.findByRole("button", { name: "Ghi sổ" }));
    await waitFor(() => expect(find(calls, "POST /assets/runs")).toHaveLength(1));
    expect(find(calls, "POST /assets/runs")[0].body).not.toHaveProperty("catch_up");
  });
  it("chọn ghi bù thì xem trước lại và gửi catch_up", async () => {
    const calls = mockApi({ ...CATALOG, "GET /assets/runs": [], "GET /assets/runs/preview": { lines: [line("A", 1000000)], total: 1000000, warnings: [WARN], catch_up: 2000000 }, "POST /assets/runs": { vouchers: ["PKT00001"], lines: [], total: 0 } });
    mount(<AssetRuns />);
    const u = userEvent.setup();
    await u.click(await screen.findByRole("checkbox", { name: /Ghi bù 2.000.000 của các tháng thiếu/ }));
    await waitFor(() => expect(find(calls, "GET /assets/runs/preview").at(-1)!.url.searchParams.get("catch_up")).toBe("1"));
    await waitFor(() => expect((screen.getByRole("button", { name: "Tính và ghi sổ" }) as HTMLButtonElement).disabled).toBe(false));
    await u.click(screen.getByRole("button", { name: "Tính và ghi sổ" }));
    expect(await screen.findByText(/gồm 2.000.000 ghi bù/)).toBeTruthy();
    await u.click(await screen.findByRole("button", { name: "Ghi sổ" }));
    await waitFor(() => expect(find(calls, "POST /assets/runs")).toHaveLength(1));
    expect(find(calls, "POST /assets/runs")[0].body).toMatchObject({ catch_up: true });
  });
  it("không có gì để ghi bù thì không hiện ô chọn", async () => {
    mockApi({ ...CATALOG, "GET /assets/runs": [], "GET /assets/runs/preview": { lines: [line("A", 1000000)], total: 1000000, warnings: [], catch_up: 0 } });
    mount(<AssetRuns />);
    await screen.findByText("Máy A");
    expect(screen.queryByRole("checkbox", { name: /Ghi bù/ })).toBeNull();
  });
});

describe("sửa thẻ tài sản", () => {
  it("gửi kèm phiên bản của thẻ đang mở (WEB-010)", async () => {
    const asset = { id: 7, code: "TS01", name: "Máy tiện", kind: "fixed", cost_account: "2112", credit_account: "2141", expense_account: "6274", cost: 12000000, salvage: 0, life_months: 12, in_service: "2026-01-10", start_rule: "next_month", method: "straight", total_units: 0, depreciated_before: 0, first_month: "2026-02", monthly: 1000000, months: 12, accumulated: 0, remaining: 12000000, runs: 0, active: true, disposed_on: null, note: "", upgrades: 0, version: 4, warnings: [] };
    const calls = mockApi({ ...CATALOG, "GET /assets": [asset], "GET /assets/7": { asset, schedule: [], disposal: null }, "PUT /assets/7": asset });
    mount(<AssetList kind="fixed" />);
    const u = userEvent.setup();
    await u.dblClick(await screen.findByText("TS01"));
    await u.click(await screen.findByRole("button", { name: "Sửa thẻ" }));
    await u.click(await screen.findByRole("button", { name: /^(Cất|Lưu)/ }));
    await waitFor(() => expect(find(calls, "PUT /assets/7")).toHaveLength(1));
    expect(find(calls, "PUT /assets/7")[0].body).toMatchObject({ expected_version: 4, code: "TS01" });
  });
});
