import { afterEach, describe, expect, it } from "vitest";
import { cleanup, fireEvent, screen, waitFor } from "@testing-library/react";

afterEach(cleanup);
import { VoucherForm } from "../src/components/VoucherForm";
import { CATALOG, mockApi, renderApp } from "./helpers";

const CURS = [
  { code: "VND", name: "Đồng Việt Nam", minor_units: 0, active: true },
  { code: "USD", name: "Đô la Mỹ", minor_units: 2, active: true },
];

describe("Chứng từ ngoại tệ", () => {
  it("bật ngoại tệ thì có loại tiền, tỷ giá điền sẵn theo ngày và số quy đổi tự tính", async () => {
    mockApi({
      ...CATALOG,
      "GET /company": { foreign_enabled: true, functional_currency: "VND" },
      "GET /currencies": CURS,
      "GET /exchange-rates": [{ currency: "USD", date: "2000-01-01", rate: "25000" }],
      "GET /vouchers/next-no": { voucher_no: "PKT001" },
    });
    renderApp(<VoucherForm target={{ type: "PKT" }} />);
    const cur = await screen.findByLabelText("Loại tiền");
    await waitFor(() => expect(screen.getAllByRole("option", { name: "USD" }).length).toBeGreaterThan(0));
    fireEvent.change(cur, { target: { value: "USD" } });
    const rate = await screen.findByLabelText("Tỷ giá");
    await waitFor(() => expect((rate as HTMLInputElement).value).toBe("25.000"));
    fireEvent.change(screen.getByLabelText("Nguyên tệ dòng 1"), { target: { value: "100,5" } });
    expect((screen.getByLabelText("Quy đổi dòng 1") as HTMLInputElement).value).toBe("2.512.500");
    fireEvent.change(rate, { target: { value: "25.100" } });
    expect(await screen.findByLabelText("Lý do tỷ giá")).toBeTruthy();
  });

  it("công ty không có ngoại tệ thì không hiện loại tiền", async () => {
    mockApi({ ...CATALOG, "GET /company": { foreign_enabled: false, functional_currency: "VND" }, "GET /currencies": CURS, "GET /vouchers/next-no": { voucher_no: "PKT001" } });
    renderApp(<VoucherForm target={{ type: "PKT" }} />);
    await screen.findAllByText("Hạch toán");
    await new Promise((r) => setTimeout(r, 50));
    expect(screen.queryByLabelText("Loại tiền")).toBeNull();
  });
});
