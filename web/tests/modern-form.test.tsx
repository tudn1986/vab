import { act, cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import type { ReactNode } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { AskHost } from "../src/components/Ask";
import { StockSlipDialog } from "../src/components/StockSlip";
import { ToastHost } from "../src/components/Toast";
import { TradeForm } from "../src/components/TradeForm";
import { VoucherForm } from "../src/components/VoucherForm";
import { AdjustList } from "../src/modules/Adjust";
import { StockDocDialog } from "../src/modules/StockDocs";
import { setSkin } from "../src/skin";
import { CATALOG, fail, find, mockApi, renderApp, type Call } from "./helpers";

beforeEach(async () => { await setSkin("modern"); });
afterEach(async () => { cleanup(); localStorage.clear(); sessionStorage.clear(); await setSkin("classic"); });

const view = (p: object = {}, v: object = {}) => ({
  voucher: { id: "v1", voucher_type: "PC", voucher_no: "PC001", voucher_date: "2026-12-10", posting_date: "2026-12-10", created_at: "2026-12-10T00:00:00Z", memo: "Chi tiền điện", object_id: "o-ncc1", version: 3, status: "draft", currency: null, exchange_rate: null,
    lines: [{ memo: "Tiền điện", debit_account: "a1561", credit_account: "a1111", amount: { amount: 500000 }, debit_object: null, credit_object: null, dims: {} }], ...v },
  allowed_actions: [], warnings: [], ...p,
});
const REASONS = [{ code: "NK_TANG", kind: "receipt", name: "Nhận biếu tặng", account: "521", default_account: "521", hint: "", active: true }];
const ROUTES = { ...CATALOG, "GET /company": { foreign_enabled: false }, "GET /currencies": [], "GET /vouchers/next-no": { voucher_no: "PC009" }, "GET /cash-items": [], "GET /dimensions": [], "GET /stock/reasons": REASONS, "GET /stock/on-hand": [], "GET /vouchers/v1/cash-item": { item: "" },
  "POST /account-pairs/check": [], "GET /trade/adjustments": [] };
const mount = async (ui: ReactNode, routes: object = {}): Promise<Call[]> => {
  const calls = mockApi({ ...ROUTES, ...routes });
  renderApp(<>{ui}<AskHost /><ToastHost /></>);
  await act(async () => { await new Promise((r) => setTimeout(r, 60)); });
  return calls;
};
const writes = (calls: Call[]) => calls.filter((c) => /^(POST|PUT|DELETE)/.test(c.key) && !c.key.includes("account-pairs"));
const pick = async (label: string, code: string) => { const u = userEvent.setup(), i = screen.getByLabelText(label); await u.click(i); await u.clear(i); await u.type(i, code + "{Enter}"); };
const type = (label: string, v: string) => { const i = screen.getByLabelText(label); fireEvent.focus(i); fireEvent.change(i, { target: { value: v } }); fireEvent.blur(i); };
const press = (name: string | RegExp) => userEvent.setup().click(screen.getByRole("button", { name }));
const keys = async (k: string) => { await userEvent.setup().keyboard(k); await act(async () => { await new Promise((r) => setTimeout(r, 30)); }); };
const bad = () => document.querySelector(".m-bad")?.textContent ?? "";
const err = (f: string) => document.querySelector(`[data-f="${f}"] .m-ferr`)?.textContent ?? "";

const dateBox = (f: string) => document.querySelector<HTMLInputElement>(`[data-f="${f}"] .dateinput input[type="text"]`)!;

describe("báo lỗi ở từng ô", () => {
  it("phiếu chi: bấm Cất thì nêu mọi chỗ sai, con trỏ vào chỗ đầu tiên, bấm tên chỗ sai thì tới đúng ô; không gửi gì", async () => {
    const calls = await mount(<VoucherForm target={{ type: "PC" }} />);
    await press(/Thêm dòng/);
    type("Số tiền dòng 2", "1000");
    const d = dateBox("postDate");
    fireEvent.focus(d); fireEvent.change(d, { target: { value: "31/02/2026" } }); fireEvent.blur(d);
    fireEvent.change(document.querySelectorAll('tr[data-k] td[data-c="#"] + td input')[0], { target: { value: "Tiền điện" } });
    expect(screen.queryByRole("alert")).toBeNull();
    await press("Cất");
    await waitFor(() => expect(bad()).toMatch(/^.*3 chỗ cần sửa: ?Ngày hạch toán, ?dòng 1, ?dòng 2/));
    expect(err("postDate")).toContain('"31/02/2026" không phải ngày hợp lệ');
    expect(document.activeElement).toBe(d);
    expect(d.getAttribute("aria-invalid")).toBe("true");
    const lines = [...document.querySelectorAll(".m-errline")].map((r) => r.textContent);
    expect(lines[0]).toContain("Dòng 1: số tiền phải lớn hơn 0.");
    expect(lines[1]).toContain("Dòng 2: tài khoản không có trong hệ thống tài khoản.");
    await press("dòng 1");
    await waitFor(() => expect((document.activeElement as HTMLElement).closest("tr")?.dataset.k).toBe(document.querySelectorAll<HTMLElement>("tr[data-k]")[0].dataset.k));
    expect(writes(calls)).toHaveLength(0);
    fireEvent.focus(d); fireEvent.change(d, { target: { value: "20/12/2026" } }); fireEvent.blur(d);
    await waitFor(() => expect(bad()).toMatch(/2 chỗ cần sửa/));
    expect(err("postDate")).toBe("");
  });
  it("chưa rời ô thì chưa nêu lỗi; rời dòng thiếu mới nêu ở chân form", async () => {
    await mount(<VoucherForm target={{ type: "PC" }} />);
    const u = userEvent.setup();
    await u.type(document.querySelector<HTMLInputElement>('tr[data-k] td[data-c="#"] + td input')!, "Tiền điện");
    expect(bad()).toBe("");
    await u.click(document.querySelector<HTMLInputElement>('[data-f="memo"] input')!);
    await waitFor(() => expect(bad()).toContain("dòng 1"));
    expect(document.querySelector(".m-errline")).toBeNull();
  });
  it("tiền đồng có phần lẻ: giữ nguyên chữ đã gõ, chặn cất, không tự làm tròn", async () => {
    const calls = await mount(<VoucherForm target={{ type: "PC" }} />);
    await pick("Dòng 1, TK Nợ", "1561");
    await pick("Dòng 1, TK Có", "1111");
    type("Số tiền dòng 1", "1000,5");
    expect((screen.getByLabelText("Số tiền dòng 1") as HTMLInputElement).value).toBe("1000,5");
    await press("Cất");
    await waitFor(() => expect(document.querySelector(".m-errline")?.textContent).toContain("VND không dùng số lẻ"));
    expect(writes(calls)).toHaveLength(0);
  });
  it("chứng từ mua: thiếu nhà cung cấp, hóa đơn, kho, số lượng thì nêu cùng lúc", async () => {
    const calls = await mount(<TradeForm target={{ kind: "purchase" }} />);
    await pick("Dòng 1, Mã hàng", "H1");
    await pick("Dòng 1, Kho", "K1");
    await press("Cất và ghi sổ");
    await waitFor(() => expect(err("partner")).toBe("Chưa chọn nhà cung cấp."));
    expect(err("inv")).toContain("ký hiệu và số hóa đơn");
    expect(document.querySelector(".m-errline")?.textContent).toMatch(/số lượng phải lớn hơn 0.*thành tiền phải lớn hơn 0/);
    expect(writes(calls)).toHaveLength(0);
  });
  it("mã gõ không có: có đường sang Danh mục khi người dùng có quyền thêm", async () => {
    await mount(<VoucherForm target={{ type: "PC" }} />);
    await pick("Đối tượng", "KHONGCO");
    await press("Cất");
    await waitFor(() => expect(err("obj")).toContain('"KHONGCO" không có trong danh sách'));
    expect(within(document.querySelector('[data-f="obj"]') as HTMLElement).getByRole("link", { name: "Thêm ở Danh mục" }).getAttribute("href")).toBe("#/catalog/supplier");
  });
});

describe("rời form, bỏ thay đổi", () => {
  it("Esc khi chưa cất: hỏi Cất nháp, Bỏ, Ở lại; con trỏ ở Ở lại; Cất nháp thì gửi rồi đóng", async () => {
    const calls = await mount(<VoucherForm target={{ type: "PC" }} />, { "POST /vouchers": view(), "GET /vouchers/v1": view() });
    await pick("Dòng 1, TK Nợ", "1561"); await pick("Dòng 1, TK Có", "1111");
    type("Số tiền dòng 1", "1000");
    await keys("{Escape}");
    const ask = await screen.findByRole("alertdialog", { name: "Phiếu chi mới chưa cất" });
    await waitFor(() => expect(document.activeElement?.textContent).toBe("Ở lại"));
    await keys("{Escape}");
    expect(screen.queryByRole("alertdialog")).toBeNull();
    expect((screen.getByLabelText("Số tiền dòng 1") as HTMLInputElement).value).toBe("1.000");
    expect(ask).toBeTruthy();
    await press("Đóng");
    await userEvent.setup().click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Cất nháp" }));
    await waitFor(() => expect(find(calls, "POST /vouchers")).toHaveLength(1));
  });
  it("Bỏ thay đổi trên chứng từ mới: về form trống; trên chứng từ đã có: về nội dung đã lưu", async () => {
    await mount(<VoucherForm target={{ type: "PC" }} />);
    type("Số tiền dòng 1", "1000");
    await press("Bỏ thay đổi");
    await userEvent.setup().click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Bỏ thay đổi" }));
    await waitFor(() => expect((screen.getByLabelText("Số tiền dòng 1") as HTMLInputElement).value).toBe(""));
    cleanup();
    await mount(<VoucherForm target={{ type: "PC", id: "v1" }} />, { "GET /vouchers/v1": view() });
    await press("Sửa");
    expect(screen.getByRole("button", { name: "Thôi sửa" })).toBeTruthy();
    type("Số tiền dòng 1", "9");
    await press("Bỏ thay đổi");
    await userEvent.setup().click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Bỏ thay đổi" }));
    await waitFor(() => expect(screen.getByRole("button", { name: "Sửa" })).toBeTruthy());
    expect(document.querySelector(".vgrid:not([style]) tbody")?.textContent).toContain("500.000");
  });
  it("người khác vừa sửa: tải bản mới, nêu chỗ khác với phần đang gõ", async () => {
    let moved = false;
    await mount(<VoucherForm target={{ type: "PC", id: "v1" }} />, {
      "GET /vouchers/v1": () => (moved ? view({}, { version: 4, memo: "Chi tiền nước" }) : view()),
      "PUT /vouchers/v1": () => { moved = true; return fail(409, "conflict", "Chứng từ vừa được người khác sửa. Tải lại rồi sửa tiếp."); },
    });
    await press("Sửa");
    type("Số tiền dòng 1", "700000");
    await press("Cất");
    await userEvent.setup().click(await screen.findByRole("button", { name: "Tải lại bản mới nhất" }));
    const box = await waitFor(() => { const b = document.querySelector<HTMLElement>(".m-compare"); expect(b).toBeTruthy(); return b!; });
    expect(box.textContent).toContain("Chi tiền điệnChi tiền nước");
    expect(box.textContent).toContain("700.000");
  });
});

describe("phím tắt", () => {
  it("phiếu kho: Ctrl+S cất nháp, Ctrl+Enter không làm gì, Ctrl+Insert thêm dòng", async () => {
    const calls = await mount(<StockSlipDialog kind="receipt" onClose={() => {}} />, { "POST /stock/docs": { id: 1, doc_no: "NK1", kind: "receipt", status: "draft" } });
    await pick("Mã hàng dòng 1", "H1");
    type("Số lượng dòng 1", "2"); type("Đơn giá dòng 1", "1000");
    await keys("{Control>}{Enter}{/Control}");
    expect(writes(calls)).toHaveLength(0);
    await keys("{Control>}{Insert}{/Control}");
    expect(document.querySelectorAll(".slipgrid tbody tr[data-k]")).toHaveLength(4);
    await keys("{Control>}s{/Control}");
    await waitFor(() => expect(find(calls, "POST /stock/docs")).toHaveLength(1));
    expect(find(calls, "POST /stock/docs")[0].body.post).toBe(false);
  });
  it("mua, bán, trả lại: Ctrl+S không gửi gì, nói phải bấm nút nào", async () => {
    let calls = await mount(<TradeForm target={{ kind: "purchase" }} />);
    await keys("{Control>}s{/Control}");
    expect(await screen.findByText(/ghi sổ ngay khi cất\. Bấm Ctrl\+Enter/)).toBeTruthy();
    expect(writes(calls)).toHaveLength(0);
    cleanup();
    calls = await mount(<AdjustList side="sale" />);
    await press(/Trả lại, giảm giá hàng bán/);
    await keys("{Control>}s{/Control}");
    expect(await screen.findByText(/Ctrl\+S chỉ để Cất.*bấm nút Cất và ghi sổ/)).toBeTruthy();
    expect(writes(calls)).toHaveLength(0);
  });
});

describe("form mở đè trong thẻ", () => {
  it("phiếu kho nằm trong thẻ đang làm, màn phía dưới không nhận phím; Esc khi chưa gõ gì thì đóng ngay", async () => {
    const onClose = vi.fn();
    await mount(<div className="pane"><button type="button">Nút của danh sách</button><StockSlipDialog kind="receipt" onClose={onClose} /></div>);
    const over = document.querySelector<HTMLElement>(".m-over")!;
    expect(over.parentElement!.className).toBe("pane");
    expect((screen.getByText("Nút của danh sách") as HTMLElement).inert).toBe(true);
    expect(over.contains(document.activeElement)).toBe(true);
    await keys("{Escape}");
    expect(onClose).toHaveBeenCalledTimes(1);
  });
  it("đã gõ thì Esc hỏi lại; Bỏ thì đóng, không gửi gì", async () => {
    const onClose = vi.fn();
    const calls = await mount(<StockSlipDialog kind="receipt" onClose={onClose} />);
    type("Số lượng dòng 1", "2");
    await keys("{Escape}");
    await userEvent.setup().click(within(await screen.findByRole("alertdialog", { name: "Phiếu nhập kho mới chưa cất" })).getByRole("button", { name: "Bỏ, rời form" }));
    await waitFor(() => expect(onClose).toHaveBeenCalledTimes(1));
    expect(writes(calls)).toHaveLength(0);
  });
});

const buttons = () => [...document.querySelectorAll<HTMLButtonElement>(".vform button, .modal button")].filter((b) => !b.closest("[hidden], .vtabs, table, .dateinput, .picker") && !b.classList.contains("iconbtn") && !b.classList.contains("m-ib"))
  .map((b) => b.textContent!.trim().replace(/^Cất nháp$/, "Cất") + (b.disabled ? " (khóa)" : "")).filter((t) => !/^(Đóng|Thôi sửa|Bỏ thay đổi|Bớt cột|Hiện thêm cột|Xem bút toán|Xem hạch toán|Hạch toán)/.test(t)).sort();
describe("nút theo quyền giống VAB Classic", () => {
  const both = async (ui: ReactNode, routes: object, before?: () => Promise<void>) => {
    const out: string[][] = [];
    for (const s of ["classic", "modern"] as const) { await setSkin(s); await mount(ui, routes); await before?.(); out.push(buttons()); cleanup(); }
    expect(out[1]).toEqual(out[0]);
    return out[1];
  };
  for (const [status, acts] of [["draft", ["post", "submit", "cancel"]], ["draft", []], ["submitted", ["approve", "return"]], ["approved", ["post", "return"]], ["posted", ["unpost", "cancel", "renumber"]], ["posted", []], ["draft", ["self_post", "post"]]] as [string, string[]][]) {
    it(`phiếu chi ${status}, quyền ${acts.join(", ") || "chỉ xem"}`, async () => {
      const b = await both(<VoucherForm target={{ type: "PC", id: "v1" }} />, { "GET /vouchers/v1": view({ allowed_actions: acts }, { status }) });
      if (!acts.length) expect(b.some((x) => /Ghi sổ|Bỏ ghi|Hủy/.test(x))).toBe(false);
      if (acts.includes("unpost")) expect(b).toEqual(expect.arrayContaining(["Bỏ ghi", "Hủy chứng từ", "Sửa số"]));
    });
  }
  const trade = (p: object) => ({ voucher_id: "t1", voucher_no: "PNK01", kind: "purchase", date: "2026-12-10", partner: "NCC1", invoice_no: "1", net_amount: 70000, vat_amount: 7000, gross_amount: 77000, settlement: "credit", stock_moves: [1], active: true, status: "posted", doc_type: "domestic_stock", invoice_mode: "with", ...p });
  for (const [name, p] of [["đã ghi sổ", {}], ["bỏ ghi", { active: false, status: "draft", stock_moves: [] }], ["đã hủy", { active: false, status: "cancelled", stock_moves: [] }]] as [string, object][]) {
    it(`chứng từ mua ${name}`, async () => {
      await both(<TradeForm target={{ kind: "purchase", id: "t1" }} />, { "GET /trade/documents/t1": trade(p), "GET /vouchers/t1": view({ allowed_actions: ["renumber"] }, { id: "t1" }) });
    });
  }
  it("phiếu kho: lập mới và xem", async () => {
    await both(<StockSlipDialog kind="issue" onClose={() => {}} />, {});
    const doc = { key: "d7", id: 7, kind: "receipt", doc_no: "NK7", date: "2026-12-05", status: "posted", source: "slip", source_doc: null, reason_name: "Nhập", warehouse: "K1", to_warehouse: "", final_warehouse: "", object_code: "", object_name: "", person: "", memo: "", created_by: "kt", voucher_no: "", cancel_reason: "", version: 1, input: null, sources: [], issued: [], link_notes: [], detail: [{ move_id: 1, item: "H1", item_name: "Bút", unit: "hộp", qty: "2", amount: 1000, debit_account: "1561", credit_account: "521", lot_no: "", expiry: null, voucher_no: "", voucher_id: null }] };
    const b = await both(<StockDocDialog docKey="d7" onClose={() => {}} onEdit={() => {}} onCopy={() => {}} />, { "GET /stock/docs/d7": doc, "GET /stock/issue-sources": [] });
    expect(b).toEqual(expect.arrayContaining(["In phiếu", "Nhân bản", "Sửa"]));
  });
  it("chứng từ mua, bán đang lập", async () => {
    await both(<TradeForm target={{ kind: "purchase" }} />, {});
    await both(<TradeForm target={{ kind: "sale" }} />, {});
  });
});
