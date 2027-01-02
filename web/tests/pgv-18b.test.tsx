import { cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it } from "vitest";
import { OffsetDialog } from "../src/modules/Adjust";
import { SettleByInvoice } from "../src/modules/Settle";
import { CATALOG, find, mockApi, renderApp } from "./helpers";

afterEach(cleanup);

async function pick(input: HTMLInputElement, code: string) {
  const u = userEvent.setup();
  await u.click(input);
  await u.clear(input);
  await u.type(input, code + "{Enter}");
}

const taxed = (code: string, kind: string, tax_code: string) => ({ id: `o-${code.toLowerCase()}`, code, name: code, kind, tax_code, address: "", active: true });

describe("VAB-TRADE-025", () => {
  it("hai bên khác mã số thuế: đòi lý do rồi mới gửi, gửi kèm lý do", async () => {
    const calls = mockApi({
      ...CATALOG,
      "GET /objects": [taxed("KH1", "customer", "0101234567"), taxed("NCC2", "supplier", "0309999999")],
      "POST /trade/offset": { voucher: { voucher_no: "PKT00012" }, warnings: [] },
    });
    renderApp(<OffsetDialog onClose={() => {}} />);
    const dlg = screen.getByRole("dialog");
    await waitFor(() => expect(find(calls, "GET /objects")).toHaveLength(1));
    const [cust, sup] = Array.from(dlg.querySelectorAll<HTMLInputElement>(".picker input"));
    await pick(cust, "KH1");
    await pick(sup, "NCC2");
    fireEvent.change(within(dlg).getByLabelText("Số tiền"), { target: { value: "100000" } });
    await userEvent.setup().click(within(dlg).getByRole("button", { name: "Ghi bù trừ" }));
    expect((await screen.findByRole("alert")).textContent).toContain("khác mã số thuế");
    expect(find(calls, "POST /trade/offset")).toHaveLength(0);
    fireEvent.change(within(dlg).getByLabelText("Lý do cấn trừ ba bên"), { target: { value: "Biên bản 01" } });
    await userEvent.setup().click(within(dlg).getByRole("button", { name: "Ghi bù trừ" }));
    expect((await screen.findByRole("status")).textContent).toContain("PKT00012");
    expect(find(calls, "POST /trade/offset")[0].body).toMatchObject({ three_party_reason: "Biên bản 01" });
  });
});

describe("VAB-TRADE-024", () => {
  it("lõi từ chối thì báo lỗi, không lập phiếu bằng lệnh khác", async () => {
    const open = { raises: [{ doc_ref: "e:a:D", voucher_no: "BH01", date: "2026-01-05", invoice_no: "00001", amount: 500, open: 500 }], settles: [] };
    const calls = mockApi({
      ...CATALOG,
      "GET /partners/open-docs": open,
      "POST /partners/settlements": { __status: 409, code: "offset_exceeds_balance", message_vi: "Hóa đơn đã đối trừ hết." },
    });
    renderApp(<SettleByInvoice side="sale" />);
    await waitFor(() => expect(find(calls, "GET /objects")).toHaveLength(1));
    await pick(document.querySelector<HTMLInputElement>(".picker input")!, "KH1");
    await userEvent.setup().click(await screen.findByLabelText("Chọn BH01"));
    await userEvent.setup().click(screen.getByRole("button", { name: /^Thu tiền 500/ }));
    expect((await screen.findByRole("alert")).textContent).toContain("đã đối trừ hết");
    expect(find(calls, "POST /vouchers/save-and-post")).toHaveLength(0);
  });
});
