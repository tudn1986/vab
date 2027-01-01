import { cleanup, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it } from "vitest";
import { api } from "../src/api";
import { LoansScreen } from "../src/modules/Loans";
import { useLoad } from "../src/store";
import { CATALOG, fail, find, mockApi, renderApp } from "./helpers";

afterEach(cleanup);

const loan = { id: 1, code: "KU01", name: "Vay vốn lưu động", lender_code: "NCC1", lender_name: "Ngân hàng A", account: "3411", amount: 100, rate: "8", start_date: "2026-01-01", maturity_date: "2026-12-31", purpose: "", status: "active", note: "", installments: [], as_of: "2026-03-31", balance: 100, short_term: 100, long_term: 0, monthly_interest: 1, shared_with: 1, side: "borrow", day_basis: 365, day_rule: "first", interest_account: "635", accrual_account: "335", rates: [], accrued: 7, interest_to: "2026-03-31" };
const line = { contract_id: 1, code: "KU01", name: "Vay vốn lưu động", side: "borrow", lender_code: "NCC1", lender_name: "Ngân hàng A", from: "2026-03-01", to: "2026-03-31", segments: [{ from: "2026-03-01", to: "2026-03-31", days: 31, balance: 100, rate: "8", interest: 7 }], computed: 7, interest_account: "635", accrual_account: "335", note: "" };
const routes = {
  ...CATALOG,
  "GET /loan-contracts": { as_of: "2026-03-31", contracts: [loan], short_total: 100, long_total: 0, lend_short_total: 0, lend_long_total: 0, pairs: [] },
  "GET /loan-contracts/1": loan,
  "GET /loan-contracts/1/history": { interest: [], vouchers: [] },
  "GET /so-khac": { ok: true },
};

function OtherTab() {
  const v = useLoad(() => api.get<{ ok: boolean }>("/so-khac"), []);
  return <p>{v.data ? "thẻ khác đã có số" : "đang tải"}</p>;
}

describe("web_015: màn Khế ước làm mới các thẻ khác sau khi ghi", () => {
  it("ghi sổ lãi", async () => {
    const calls = mockApi({ ...routes, "GET /loan-interest/preview": [line], "POST /loan-interest": [{ voucher_no: "PKT5" }] });
    renderApp(<><LoansScreen /><OtherTab /></>);
    const u = userEvent.setup();
    await screen.findByText("thẻ khác đã có số");
    await u.click(screen.getByRole("button", { name: "Tính lãi và ghi sổ" }));
    await screen.findByText(/31 ngày × 100 × 8%/);
    const [list, other] = [find(calls, "GET /loan-contracts").length, find(calls, "GET /so-khac").length];
    await u.click(screen.getByRole("button", { name: "Ghi sổ lãi" }));
    await waitFor(() => expect(find(calls, "POST /loan-interest")).toHaveLength(1));
    await waitFor(() => expect(find(calls, "GET /so-khac").length).toBeGreaterThan(other));
    expect(find(calls, "GET /loan-contracts").length).toBeGreaterThan(list);
    expect(await screen.findByText(/PKT5/)).toBeTruthy();
  });

  it("trả nợ, trả lãi từ khế ước", async () => {
    const calls = mockApi({ ...routes, "POST /loan-contracts/1/vouchers": { voucher_no: "BN9" } });
    renderApp(<><LoansScreen /><OtherTab /></>);
    const u = userEvent.setup();
    await screen.findByText("thẻ khác đã có số");
    await u.dblClick(await screen.findByText("Vay vốn lưu động"));
    await u.click(await screen.findByRole("button", { name: "Trả nợ, trả lãi" }));
    const [list, other] = [find(calls, "GET /loan-contracts").length, find(calls, "GET /so-khac").length];
    await u.click(await screen.findByRole("button", { name: "Cất và ghi sổ" }));
    await waitFor(() => expect(find(calls, "POST /loan-contracts/1/vouchers")).toHaveLength(1));
    await waitFor(() => expect(find(calls, "GET /so-khac").length).toBeGreaterThan(other));
    expect(find(calls, "GET /loan-contracts").length).toBeGreaterThan(list);
    expect(await screen.findByText(/BN9/)).toBeTruthy();
  });
});

describe("web_010: sửa gửi phiên bản lúc mở, máy chủ báo có người sửa thì giữ phần đang nhập", () => {
  it("khế ước", async () => {
    const conflict = "Khế ước KU01 đã được lan sửa lúc 09:15 ngày 30/12/2026, sau khi bạn mở ra.";
    const calls = mockApi({ ...routes, "GET /loan-contracts": { ...routes["GET /loan-contracts"], contracts: [{ ...loan, version: 3 }] }, "PUT /loan-contracts/1": fail(409, "version_conflict", conflict) });
    renderApp(<LoansScreen />);
    const u = userEvent.setup();
    await u.dblClick(await screen.findByText("Vay vốn lưu động"));
    const name = (await screen.findByDisplayValue("Vay vốn lưu động")) as HTMLInputElement;
    await u.type(name, " 2");
    await u.click(screen.getByRole("button", { name: "Cất" }));
    expect(await screen.findByText(new RegExp("đã được lan sửa lúc 09:15"))).toBeTruthy();
    expect(find(calls, "PUT /loan-contracts/1")[0].body).toMatchObject({ expected_version: 3 });
    expect(name.value).toBe("Vay vốn lưu động 2");
  });
});
