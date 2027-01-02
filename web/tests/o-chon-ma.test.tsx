import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { afterEach, describe, expect, it } from "vitest";
import { Picker } from "../src/components/Picker";
import { VoucherForm } from "../src/components/VoucherForm";
import { pickerMiss, pickerMissBlocks, setPickMiss } from "../src/pickmiss";
import { setSkin } from "../src/skin";
import { CATALOG, find, mockApi, renderApp } from "./helpers";

afterEach(async () => { cleanup(); localStorage.clear(); await setSkin("classic"); });
const ITEMS = ["111", "112", "131", "1561"].map((code) => ({ value: code, code, name: "TK " + code }));
const got: string[] = [];
function Box({ start = "" }: { start?: string }) {
  const [v, setV] = useState(start);
  return <><Picker label="TK" items={ITEMS} value={v} placeholder="621" onChange={(x) => { got.push(x); setV(x); }} /><button type="button">Khác</button></>;
}
const box = () => screen.getByLabelText("TK") as HTMLInputElement;

for (const skin of ["classic", "modern"] as const) describe(`ô chọn mã, ${skin}`, () => {
  const mount = async (start?: string) => { got.length = 0; await setSkin(skin); render(<Box start={start} />); };
  it("ô đã có mã: Enter giữ nguyên; gõ lại đúng mã rồi Enter vẫn là mã đó", async () => {
    await mount("112"); const u = userEvent.setup();
    await u.click(box()); expect(document.querySelector(".pickrow.hi .pcode")?.textContent).toBe("112");
    await u.keyboard("{Enter}"); expect(box().value).toBe("112");
    await u.clear(box()); await u.type(box(), "112{Enter}"); expect(box().value).toBe("112");
    await u.click(screen.getByText("Khác")); expect(box().value).toBe("112");
    expect(got.filter((x) => x !== "112")).toEqual([]);
  });
  it("ô trống đang hiện mờ tài khoản ngầm định: Enter vẫn để trống", async () => {
    await mount(); const u = userEvent.setup();
    await u.click(box()); expect(document.querySelector(".pickrow.hi")).toBeNull();
    await u.keyboard("{Enter}{Tab}"); expect(box().value).toBe(""); expect(got).toEqual([]);
  });
  it("mũi tên đi từ mã đang chọn; gõ một phần thì Enter lấy dòng đầu của kết quả lọc", async () => {
    await mount("112"); const u = userEvent.setup();
    await u.click(box()); await u.keyboard("{ArrowDown}{Enter}"); expect(box().value).toBe("131");
    await u.clear(box()); await u.type(box(), "15{Enter}"); expect(box().value).toBe("1561");
  });
});

describe("mã gõ sai và lời nhắc", () => {
  it("mã sai ở thẻ đang ẩn không chặn thẻ khác; ở tab khác cùng form thì vẫn chặn; hỏi lời nhắc không bị chặn", () => {
    const d = document.createElement("div"), k = Symbol();
    d.innerHTML = '<div class="pane" hidden><input id="a"></div><div class="pane"><div style="display:none"><input id="b"></div></div>';
    document.body.append(d);
    setPickMiss(k, { label: "TK Nợ", text: "1", el: d.querySelector("#a") }); expect(pickerMiss()).toBeNull();
    setPickMiss(k, { label: "TK Nợ", text: "1", el: d.querySelector("#b") });
    expect(pickerMissBlocks("POST", "/vouchers")).toContain("không có trong danh sách chọn");
    expect(pickerMissBlocks("POST", "/account-pairs/check")).toBeNull();
    setPickMiss(k, null); d.remove();
  });
  it("form phiếu hỏi quy tắc cặp tài khoản bằng yêu cầu thường, không kèm dấu xem trước", async () => {
    const calls = mockApi({ ...CATALOG, "GET /company": { foreign_enabled: false }, "GET /currencies": [], "GET /vouchers/next-no": { voucher_no: "PKT1" }, "GET /cash-items": [], "GET /dimensions": [], "POST /account-pairs/check": [] });
    renderApp(<VoucherForm target={{ type: "PKT" }} />);
    const tk = await screen.findByLabelText("Dòng 1, TK Nợ");
    await userEvent.setup().click(tk); await userEvent.setup().type(tk, "1561{Enter}");
    const m = screen.getByLabelText("Số tiền dòng 1"); fireEvent.change(m, { target: { value: "1000" } }); fireEvent.blur(m);
    await waitFor(() => expect(find(calls, "POST /account-pairs/check").length).toBeGreaterThan(0), { timeout: 2000 });
    expect(find(calls, "PREVIEW POST /account-pairs/check")).toHaveLength(0);
  });
});
