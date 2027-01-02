import { cleanup, fireEvent, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { StockSlipDialog, checkSlipLines } from "../src/components/StockSlip";
import { StockDocList } from "../src/modules/StockDocs";
import { CATALOG as BASE, fail, find, mockApi, renderApp, SAVE_DRAFT, headPicks } from "./helpers";

afterEach(cleanup);

const REASONS = [
  { code: "NK_MUA", kind: "receipt", name: "Nhập mua ngoài", account: "331", default_account: "3311", hint: "", active: true },
  { code: "NK_TANG", kind: "receipt", name: "Nhận biếu tặng", account: "711", default_account: "711", hint: "Theo giá trị hợp lý", active: true },
  { code: "XK_QL", kind: "issue", name: "Xuất dùng cho quản lý", account: "642", default_account: "6422", hint: "", active: true },
  { code: "CK_KHO", kind: "transfer", name: "Chuyển giữa các kho", account: "", default_account: "", hint: "", active: true },
];
const HAND = [{ item: "H1", item_name: "Bút bi", unit: "hộp", warehouse: "K1", account: "1561", qty: "5", available: "4" }];
const CATALOG = { ...BASE, "GET /stock/reasons": REASONS, "GET /stock/on-hand": HAND };
const saved = (p: object) => ({ key: "d7", id: 7, kind: "receipt", doc_no: "NK2026-00007", date: "2026-03-05", status: "posted", source: "slip", reason: "NK_MUA", reason_name: "Nhập mua ngoài", warehouse: "K1", to_warehouse: "", person: "Anh Ba", object_code: "NCC1", object_name: "Công ty Bình Minh", memo: "Nhập bút", lines: 1, qty: "10", amount: 500000, uncosted: 0, inventory_accounts: "1561", contra_accounts: "3311", voucher_id: "v1", voucher_no: "PKT01", created_by: "ketoan", version: 3, cancel_reason: "", detail: [], input: null, ...p });
const rowsOf = () => document.querySelectorAll(".slipgrid tbody tr");

const pickers = (root: Element) => Array.from(root.querySelectorAll<HTMLInputElement>(".picker input"));
async function pick(input: HTMLInputElement, code: string) {
  const u = userEvent.setup();
  await u.click(input);
  await u.clear(input);
  await u.type(input, code + "{Enter}");
}
async function ready() {
  await waitFor(() => expect(headPicks()[0].value).toBe("K1"));
  await waitFor(() => expect((screen.getByLabelText("Loại nghiệp vụ") as HTMLSelectElement).value).not.toBe(""));
}

describe("checkSlipLines", () => {
  const l = (item: string, qty: string, amount = 0) => ({ k: item + qty, item, qty, amount, memo: "" });
  it("bỏ dòng trống, báo phiếu rỗng", () => {
    expect(checkSlipLines("issue", [l("", "")]).error).toBe("Phiếu chưa có mặt hàng nào.");
  });
  it("phiếu nhập cần thành tiền từng dòng", () => {
    expect(checkSlipLines("receipt", [l("H1", "2", 100), l("H2", "3")]).error).toMatch(/^Dòng 2: nhập giá trị nhập kho/);
  });
  it("số lượng phải dương", () => {
    expect(checkSlipLines("issue", [l("H1", "0")]).error).toBe("Dòng 1: số lượng phải lớn hơn 0.");
  });
});

describe("Phiếu nhập kho", () => {
  it("bấm Cất khi chưa nhập gì thì báo lỗi, không gọi lõi", async () => {
    const calls = mockApi(CATALOG);
    renderApp(<StockSlipDialog kind="receipt" onClose={() => {}} />);
    await ready();
    await userEvent.setup().click(screen.getByRole("button", { name: "Cất và ghi sổ" }));
    expect(screen.getByRole("alert").textContent).toBe("Phiếu chưa có mặt hàng nào.");
    expect(calls.filter((c) => c.key.startsWith("POST"))).toHaveLength(0);
  });

  it("loại nghiệp vụ điền sẵn tài khoản, đơn giá nhân số lượng ra thành tiền, cất nháp gửi post=false", async () => {
    const calls = mockApi({ ...CATALOG, "POST /stock/docs": saved({ status: "draft" }) });
    const onClose = vi.fn();
    renderApp(<StockSlipDialog kind="receipt" onClose={onClose} />);
    await ready();
    const head = headPicks();
    expect(head[1].value).toBe("3311");
    await pick(head[2], "NCC1");
    await pick(pickers(rowsOf()[0])[0], "H1");
    await pick(pickers(rowsOf()[1])[0], "H2");
    fireEvent.change(screen.getByLabelText("Số lượng dòng 1"), { target: { value: "10" } });
    fireEvent.change(screen.getByLabelText("Đơn giá dòng 1"), { target: { value: "50000" } });
    fireEvent.change(screen.getByLabelText("Số lượng dòng 2"), { target: { value: "2,5" } });
    fireEvent.change(screen.getByLabelText("Thành tiền dòng 2"), { target: { value: "750000" } });
    fireEvent.change(screen.getByLabelText("Số lô dòng 2"), { target: { value: "L01" } });
    await userEvent.setup().click(screen.getByRole("button", { name: SAVE_DRAFT }));
    await waitFor(() => expect(onClose).toHaveBeenCalled());
    const [post] = find(calls, "POST /stock/docs");
    expect(post.body).toMatchObject({ kind: "receipt", reason: "NK_MUA", doc_no: null, warehouse: "K1", account: "3311", object_code: "NCC1", person: "Công ty Bình Minh", memo: "Nhập mua ngoài", post: false });
    expect(post.body.lines).toMatchObject([{ item: "H1", qty: "10", amount: 500000, lot_no: "" }, { item: "H2", qty: "2.5", amount: 750000, lot_no: "L01" }]);
  });

  it("TK theo dõi đối tượng mà chưa chọn đối tượng thì báo ngay; đổi nghiệp vụ thì đổi tài khoản", async () => {
    const calls = mockApi(CATALOG);
    renderApp(<StockSlipDialog kind="receipt" onClose={() => {}} />);
    await ready();
    await pick(pickers(rowsOf()[0])[0], "H1");
    fireEvent.change(screen.getByLabelText("Số lượng dòng 1"), { target: { value: "1" } });
    fireEvent.change(screen.getByLabelText("Thành tiền dòng 1"), { target: { value: "90000" } });
    await userEvent.setup().click(screen.getByRole("button", { name: "Cất và ghi sổ" }));
    expect(screen.getByRole("alert").textContent).toMatch(/chọn đối tượng/);
    expect(find(calls, "POST /stock/docs")).toHaveLength(0);
    fireEvent.change(screen.getByLabelText("Loại nghiệp vụ"), { target: { value: "NK_TANG" } });
    expect(headPicks()[1].value).toBe("711");
  });

  it("dán vùng Excel thành các dòng của phiếu", async () => {
    mockApi(CATALOG);
    renderApp(<StockSlipDialog kind="receipt" onClose={() => {}} />);
    await ready();
    const u = userEvent.setup();
    await u.click(screen.getByRole("button", { name: "Dán từ Excel" }));
    fireEvent.change(screen.getByLabelText("Vùng dán"), { target: { value: "Mã\tSL\tĐơn giá\nH1\t10\t1.500\nH2\t2,5\t4000\t10000\tL9" } });
    await u.click(screen.getByRole("button", { name: "Thêm vào phiếu" }));
    expect(rowsOf()).toHaveLength(2);
    expect((screen.getByLabelText("Thành tiền dòng 1") as HTMLInputElement).value).toBe("15.000");
    expect((screen.getByLabelText("Số lô dòng 2") as HTMLInputElement).value).toBe("L9");
  });

  it("sửa phiếu gửi PUT kèm phiên bản và giữ số phiếu", async () => {
    const input = { kind: "receipt", reason: "NK_MUA", doc_no: "NK2026-00007", date: "2026-03-05", warehouse: "K1", object_code: "NCC1", account: "3311", person: "Anh Ba", memo: "Nhập bút", dims: { statistic: "S1" }, post: true, lines: [{ item: "H1", qty: "10", amount: 500000 }] };
    const calls = mockApi({ ...CATALOG, "PUT /stock/docs/7": saved({}) });
    renderApp(<StockSlipDialog kind="receipt" source={saved({ input }) as never} edit onClose={() => {}} />);
    await waitFor(() => expect((screen.getByLabelText("Loại nghiệp vụ") as HTMLSelectElement).value).toBe("NK_MUA"));
    expect(screen.queryByRole("button", { name: SAVE_DRAFT })).toBeNull();
    fireEvent.change(screen.getByLabelText("Số lượng dòng 1"), { target: { value: "12" } });
    await userEvent.setup().click(screen.getByRole("button", { name: "Cất và ghi sổ" }));
    await waitFor(() => expect(find(calls, "PUT /stock/docs/7")).toHaveLength(1));
    expect(find(calls, "PUT /stock/docs/7")[0].body).toMatchObject({ doc_no: "NK2026-00007", version: 3, dims: { statistic: "S1" }, lines: [{ item: "H1", qty: "12", amount: 600000 }] });
  });
});

describe("Phiếu xuất, chuyển kho", () => {
  it("hiện số xuất được, tô đỏ khi vượt, và lõi báo thiếu hàng thì giữ hộp thoại", async () => {
    const calls = mockApi({ ...CATALOG, "POST /stock/docs": fail(409, "insufficient_stock_at_date", "Dòng 1: không đủ tồn kho.") });
    const onClose = vi.fn();
    renderApp(<StockSlipDialog kind="issue" onClose={onClose} />);
    await ready();
    await pick(pickers(rowsOf()[0])[0], "H1");
    fireEvent.change(screen.getByLabelText("Số lượng dòng 1"), { target: { value: "9" } });
    await waitFor(() => expect(document.querySelector(".slipgrid .short")?.textContent).toBe("4"));
    await userEvent.setup().click(screen.getByRole("button", { name: "Cất và ghi sổ" }));
    await screen.findByText("Dòng 1: không đủ tồn kho.");
    expect(onClose).not.toHaveBeenCalled();
    expect(find(calls, "POST /stock/docs")[0].body).toMatchObject({ kind: "issue", reason: "XK_QL", account: "6422", lines: [{ item: "H1", qty: "9", amount: null }] });
  });

  it("chuyển kho đòi kho nhận khác kho xuất", async () => {
    const calls = mockApi({ ...CATALOG, "POST /stock/docs": saved({ kind: "transfer" }) });
    renderApp(<StockSlipDialog kind="transfer" onClose={() => {}} />);
    await ready();
    await pick(pickers(rowsOf()[0])[0], "H1");
    fireEvent.change(screen.getByLabelText("Số lượng dòng 1"), { target: { value: "1" } });
    const u = userEvent.setup();
    await u.click(screen.getByRole("button", { name: "Cất và ghi sổ" }));
    expect(screen.getByRole("alert").textContent).toMatch(/kho nhận/);
    await pick(headPicks()[1], "K2");
    await u.click(screen.getByRole("button", { name: "Cất và ghi sổ" }));
    await waitFor(() => expect(find(calls, "POST /stock/docs")[0].body).toMatchObject({ to_warehouse: "K2", account: null }));
  });
});

describe("Danh sách phiếu", () => {
  it("phiếu của phân hệ khác không sửa, hủy được ở Kho; phiếu nháp ghi sổ được từ menu", async () => {
    const calls = mockApi({ ...CATALOG, "GET /stock/docs": [saved({ key: "d7", status: "draft" }), saved({ key: "v9", id: null, source: "purchase", doc_no: "MH01", reason_name: "" })], "POST /stock/docs/7/post": saved({}) });
    renderApp(<StockDocList kind="receipt" />);
    const u = userEvent.setup();
    await u.click(await screen.findByRole("button", { name: "Thao tác với phiếu MH01" }));
    expect((screen.getByRole("menuitem", { name: /^Sửa/ }) as HTMLButtonElement).disabled).toBe(true);
    expect(screen.getByRole("menuitem", { name: /^Sửa/ }).textContent).toMatch(/Mua hàng/);
    await u.keyboard("{Escape}");
    await u.click(screen.getByRole("button", { name: "Thao tác với phiếu NK2026-00007" }));
    await u.click(screen.getByRole("menuitem", { name: "Ghi sổ kho" }));
    await waitFor(() => expect(find(calls, "POST /stock/docs/7/post")).toHaveLength(1));
  });
});
