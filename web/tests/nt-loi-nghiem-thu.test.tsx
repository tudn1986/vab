import { cleanup, fireEvent, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it } from "vitest";
import { VoucherForm } from "../src/components/VoucherForm";
import { CATALOG, fail, find, mockApi, renderApp } from "./helpers";

afterEach(cleanup);
const acc = (code: string, name: string, track_fx: boolean) => ({ id: "a" + code, code, name, active: true, parent: null, object_kind: null, track_fx });
const ACCOUNTS = [...CATALOG["GET /accounts"], acc("1122", "Tiền gửi ngoại tệ", true), acc("3411", "Các khoản đi vay", true), acc("6427", "Chi phí dịch vụ mua ngoài", false)];
const type = async (el: HTMLElement, v: string) => { const u = userEvent.setup(); await u.click(el); await u.clear(el); await u.type(el, v); await u.tab(); };
const open = async () => {
  const calls = mockApi({ ...CATALOG, "GET /accounts": ACCOUNTS, "GET /vouchers/next-no": { voucher_no: "PKT001" }, "POST /vouchers": fail(422, "object_required", "thử") });
  renderApp(<VoucherForm target={{ type: "PKT" }} />);
  await waitFor(() => expect(find(calls, "GET /accounts")).toHaveLength(1));
  await screen.findByLabelText("Dòng 1, TK Nợ");
  return calls;
};

describe("L1: đối tượng của tài khoản vay, cho vay, phải thu, phải trả khác", () => {
  it("TK theo dõi ngoại tệ không phải tiền thì có ô đối tượng và được gửi đi; TK tiền thì không", async () => {
    const calls = await open();
    await type(screen.getByLabelText("Dòng 1, TK Nợ"), "3411");
    await type(screen.getByLabelText("Dòng 1, TK Có"), "1122");
    expect(screen.queryByLabelText("Dòng 1, Đối tượng Có")).toBeNull();
    await type(screen.getByLabelText("Dòng 1, Đối tượng Nợ"), "NCC1");
    fireEvent.change(screen.getByLabelText("Số tiền dòng 1"), { target: { value: "1285000000" } });
    fireEvent.keyDown(window, { key: "s", ctrlKey: true });
    await waitFor(() => expect(find(calls, "POST /vouchers")).toHaveLength(1));
    const line = find(calls, "POST /vouchers")[0].body.lines[0];
    expect([line.debit_object, line.credit_object]).toEqual(["o-ncc1", null]);
  });

  it("TK không theo dõi ngoại tệ và không theo dõi đối tượng thì không có ô đối tượng", async () => {
    await open();
    await type(screen.getByLabelText("Dòng 1, TK Nợ"), "6427");
    expect(screen.queryByLabelText("Dòng 1, Đối tượng Nợ")).toBeNull();
  });
});
