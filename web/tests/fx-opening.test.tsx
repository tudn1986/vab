import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { AskHost } from "../src/components/Ask";
import { fillThird, OpeningScreen } from "../src/modules/Opening";
import { AppProvider } from "../src/store";
import type { Me } from "../src/types";
import { CATALOG, find, mockApi } from "./helpers";

const KT = { username: "kt", display_name: "Kế toán", is_admin: true, grants: [] } as unknown as Me;
const mount = () => render(<AppProvider me={KT} company="Công ty thử" onLogout={() => undefined}><AskHost /><OpeningScreen /></AppProvider>);
afterEach(() => { cleanup(); vi.restoreAllMocks(); sessionStorage.clear(); });

const ACCOUNTS = CATALOG["GET /accounts"].map((a) => (a.code === "131" ? { ...a, nature: "both", track_fx: true } : { ...a, nature: "debit", track_fx: false }));
const line = (over: object = {}) => ({ account_id: "a131", account_code: "131", account_name: "Phải thu", side: "debit", amount: 254_005_000, object_id: "o-kh1", object_code: "KH1", object_name: "Công ty An Phát", currency: "USD", original: 1_000_000, rate: "25400.5", balancing: false, ...over });
const base = (lines: object[]) => ({
  ...CATALOG,
  "GET /accounts": ACCOUNTS,
  "GET /company": { foreign_enabled: true },
  "GET /currencies": [{ code: "USD", name: "Đô la Mỹ", minor_units: 2, active: true }],
  "GET /opening": { date: "2026-01-01", entry_no: 1, version: 1, has_postings: false, lines, stock: [], checks: [], debit_total: 0, credit_total: 0 },
});
const result = (over: object = {}) => ({ entry_no: 0, difference: 0, difference_account: null, warnings: [], preview: true, replace: "all", replaced_lines: 1, kept_lines: 0, new_lines: 1, old_debit: 0, old_credit: 0, new_debit: 0, new_credit: 0, removed: [], affected: [], ...over });
const openTab = async () => userEvent.click(await screen.findByRole("button", { name: "Công nợ khách hàng" }));

describe("NT-13: điền số thứ ba", () => {
  const empty = { debit: 0, credit: 0, orig: "", rate: "" };
  it("nguyên tệ và tỷ giá ra số đồng, theo bên nợ của tài khoản", () => {
    expect(fillThird({ ...empty, orig: "10.000", rate: "25.400" }, "rate", 2, "debit")).toMatchObject({ debit: 254_000_000, auto: "amt" });
    expect(fillThird({ ...empty, orig: "10.000", rate: "25.400" }, "orig", 2, "credit")).toMatchObject({ credit: 254_000_000 });
  });
  it("số đồng và nguyên tệ ra tỷ giá; số đồng và tỷ giá ra nguyên tệ", () => {
    expect(fillThird({ ...empty, debit: 256_500_000, orig: "10.000" }, "amt", 2, "debit")).toMatchObject({ rate: "25.650", auto: "rate" });
    expect(fillThird({ ...empty, debit: 254_000_000, rate: "25.400" }, "rate", 2, "debit")).toMatchObject({ orig: "10.000", auto: "orig" });
  });
  it("không đè số người dùng đã gõ", () => {
    expect(fillThird({ ...empty, debit: 256_500_000, orig: "10.000", rate: "25.400", auto: "amt" as const }, "amt", 2, "debit")).toMatchObject({ debit: 256_500_000, rate: "25.400" });
  });
});

describe("Số dư đầu kỳ ngoại tệ", () => {
  it("NT-06, NT-08: dòng 131 ngoại tệ ở thẻ công nợ khách hàng, ghi lại giữ nguyên tỷ giá có số lẻ", async () => {
    const calls = mockApi({ ...base([line()]), "POST /opening": result() });
    mount();
    await openTab();
    expect(await screen.findByDisplayValue("25.400,5")).toBeTruthy();
    expect((screen.getByLabelText("Loại tiền") as HTMLSelectElement).value).toBe("USD");
    fireEvent.change(screen.getByLabelText("Nguyên tệ"), { target: { value: "20.000" } });
    await userEvent.click(screen.getByRole("button", { name: "Ghi số dư" }));
    await waitFor(() => expect(find(calls, "POST /opening")).toHaveLength(1));
    expect(find(calls, "POST /opening")[0].body.lines[0]).toMatchObject({ currency: "USD", original: 2_000_000, rate: "25400.5", amount: 508_010_000, side: "debit" });
  });

  it("NT-06: dòng 131 dư Có hiện nhãn Ứng trước", async () => {
    mockApi(base([line({ side: "credit" })]));
    mount();
    await openTab();
    expect(await screen.findByText("Ứng trước")).toBeTruthy();
  });

  it("NT-11, NT-12: hộp xác nhận nêu đối tượng sẽ mất và chứng từ đã tính theo số cũ", async () => {
    mockApi({
      ...base([line()]),
      "POST /opening": result({
        removed: [{ account_code: "131", object_code: "KH1", object_name: "Công ty An Phát", side: "debit", amount: 100_000_000, currency: null, original: null }],
        affected: [{ voucher_no: "PT0001", date: "2026-02-01", currency: "USD", fx_difference: 5_000_000 }],
      }),
    });
    mount();
    await openTab();
    fireEvent.change(await screen.findByDisplayValue("10.000"), { target: { value: "9.000" } });
    await userEvent.click(screen.getByRole("button", { name: "Ghi số dư" }));
    expect(await screen.findByText("1 dòng số dư của đối tượng sẽ mất:")).toBeTruthy();
    expect(screen.getByText("1 chứng từ đã tính theo số dư đầu cũ:")).toBeTruthy();
    expect(screen.getByText(/PT0001 ngày 01\/02\/2026, USD: đã ghi lãi tỷ giá 5\.000\.000/)).toBeTruthy();
  });
});
