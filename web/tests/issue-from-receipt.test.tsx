import { cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { AskHost } from "../src/components/Ask";
import { buildPrefill, IssueFromReceipts, whyNot } from "../src/components/IssueFlow";
import { outText, PickSourcesDialog } from "../src/components/IssuePick";
import { StockSlipDialog } from "../src/components/StockSlip";
import { issuedWarn, TradeForm } from "../src/components/TradeForm";
import { dmy, isoToday } from "../src/format";
import { StockDocList } from "../src/modules/StockDocs";
import { TradeList } from "../src/modules/Trade";
import { docActions, issueBlock, prefillFrom, setDims, sourceRoom, type IssueSourceRow, type LotBalance, type StockDocRow } from "../src/stockdoc";
import { CATALOG as BASE, find, mockApi, renderApp, type Call, SAVE_DRAFT, ON_MODERN, headPicks } from "./helpers";

afterEach(cleanup);

const ROW = (o: Partial<IssueSourceRow> = {}): IssueSourceRow => ({
  key: "v1", source: "purchase", doc_no: "PNK01", date: "2026-12-10", line: 1, partner: "NCC1", partner_name: "Công ty Bình Minh",
  item: "H1", item_name: "Bút bi", unit: "hộp", method: "average", warehouse: "K1", warehouse_name: "Kho chính", account: "1561",
  lot_no: "", expiry: null, received: "100", issued: "0", drafted: "0", remaining: "100", over: "0", available: "100", suggest: "100",
  unit_price: 26000, amount: 2600000, receipt_move_id: 11, dims: {}, blocked: "", ...o,
});
const REASONS = [
  { code: "XK_QL", kind: "issue", name: "Xuất dùng cho quản lý", account: "642", default_account: "6422", hint: "", active: true },
  { code: "XK_SX", kind: "issue", name: "Xuất cho sản xuất", account: "621", default_account: "621", hint: "", active: true },
];
const DIMS = [
  { id: "d-kt", kind: "department", code: "KT", name: "Phòng kế toán", active: true },
  { id: "e-vp", kind: "expense_item", code: "VPP", name: "Văn phòng phẩm", active: true },
  { id: "c-1", kind: "cost_object", code: "LSX1", name: "Lệnh sản xuất 1", active: true },
];
const ITEMS = [
  { code: "H1", name: "Bút bi", unit: "hộp", method: "average", active: true, inventory_account: "1561", cogs_account: "632" },
  { code: "H2", name: "Giấy A4", unit: "ram", method: "average", active: true, inventory_account: "1561", cogs_account: "632" },
  { code: "S1", name: "Thép cuộn", unit: "tấn", method: "specific", active: true, inventory_account: "1561", cogs_account: "632" },
];
const HAND = ["H1", "H2", "S1"].map((item) => ({ item, item_name: item, unit: "", warehouse: "K1", account: "1561", qty: "500", available: "500" }));
const SAVED = { key: "d9", id: 9, kind: "issue", doc_no: "XK2026-00009", date: "2026-12-10", status: "draft", source: "slip", reason: "XK_QL", reason_name: "Xuất dùng cho quản lý", warehouse: "K1", to_warehouse: "", person: "", object_code: "", object_name: "", memo: "", lines: 1, qty: "40", amount: null, uncosted: 0, inventory_accounts: "1561", contra_accounts: "6422", voucher_id: null, voucher_no: "", created_by: "ketoan", version: 1, cancel_reason: "", detail: [], input: null };
const ROUTES = { ...BASE, "GET /stock/items": ITEMS, "GET /stock/reasons": REASONS, "GET /dimensions": DIMS, "GET /stock/on-hand": HAND, "POST /stock/docs": SAVED };

const field = (label: string) => screen.getByLabelText(label) as HTMLInputElement;
const posts = (calls: Call[]) => find(calls, "POST /stock/docs");
async function ready() {
  await waitFor(() => expect(screen.getByLabelText("Loại nghiệp vụ").querySelectorAll("option").length).toBeGreaterThan(1));
}
const reason = (code = "XK_QL") => fireEvent.change(screen.getByLabelText("Loại nghiệp vụ"), { target: { value: code } });

describe("hàm thuần", () => {
  const base = { kind: "receipt", status: "posted", source: "slip", source_doc: null } as const;
  it("issueBlock: chỉ phiếu nhập đã ghi sổ kho, do chứng từ mua hoặc phiếu nhập kho lập", () => {
    expect(issueBlock(base)).toBeUndefined();
    expect(issueBlock({ ...base, source: "purchase" })).toBeUndefined();
    expect(issueBlock({ ...base, kind: "issue" })).toBe("chỉ lập từ phiếu nhập");
    expect(issueBlock({ ...base, status: "draft" })).toBe("phiếu chưa ghi sổ kho");
    expect(issueBlock({ ...base, status: "cancelled" })).toBe("phiếu đã hủy");
    expect(issueBlock({ ...base, source_doc: 5 })).toBe("phiếu xác nhận hàng đang chuyển");
    expect(issueBlock({ ...base, source: "assembly" })).toBe("phiếu do Lắp ráp, tháo dỡ lập");
  });

  it("docActions: Lập phiếu xuất chỉ ở phiếu nhập, khóa theo issueBlock, không có khi màn không truyền hàm", () => {
    const row = (o: object) => ({ key: "d1", id: 1, doc_no: "NK1", ...base, ...o }) as StockDocRow;
    const nop = () => undefined;
    const on = { view: nop, edit: nop, post: nop, unpost: nop, copy: nop, print: nop, voucher: nop, cancel: nop, issue: nop };
    const issue = (r: StockDocRow, o: typeof on | Omit<typeof on, "issue"> = on) => docActions(r, o).find((a) => a.label === "Lập phiếu xuất");
    expect(issue(row({}))).toBeTruthy();
    expect(issue(row({}))?.disabled).toBeUndefined();
    expect(issue(row({ status: "draft" }))?.disabled).toBe("phiếu chưa ghi sổ kho");
    expect(issue(row({ kind: "issue" }))).toBeUndefined();
    const { issue: _drop, ...without } = on;
    expect(issue(row({}), without)).toBeUndefined();
  });

  it("sourceRoom: số còn của phiếu trừ phần đang nằm ở phiếu xuất nháp, không âm", () => {
    expect(sourceRoom({ remaining: "10", drafted: "4" })).toBe(6);
    expect(sourceRoom({ remaining: "10", drafted: "12" })).toBe(0);
    expect(sourceRoom({ remaining: "0.3", drafted: "0.1" })).toBe(0.2);
  });

  it("setDims bỏ khóa để trống; outText ghi đã xuất trên số nhập, vượt thì ghi số thật", () => {
    expect(setDims({ department: "d1", project: null, cost_object: "" })).toEqual({ department: "d1" });
    expect(setDims(undefined)).toEqual({});
    expect(outText({ issued: "20", received: "50" })).toBe("20/50");
    expect(outText({ issued: "0", received: "50" })).toBe("0/50");
    expect(outText({ issued: "60", received: "50" })).toBe("60/50");
  });

  it("prefillFrom: ngày xuất là ngày nhập muộn nhất, chứng từ gốc ghi số phiếu đầu và số phiếu còn lại, kho theo dòng đầu", () => {
    const a = ROW({ key: "v1", doc_no: "MH01", date: "2026-12-05" });
    const b = ROW({ key: "v2", doc_no: "MH02", date: "2026-12-12", item: "H2" });
    const c = ROW({ key: "v2", doc_no: "MH02", date: "2026-12-12", line: 2 });
    const p = prefillFrom([{ row: a, qty: "5" }, { row: b, qty: "2" }, { row: c, qty: "1" }]);
    expect(p).toMatchObject({ warehouse: "K1", date: "2026-12-12", ref: "MH01 và 1 phiếu khác", refDate: "2026-12-05", memo: "Xuất kho theo phiếu nhập MH01 và 1 phiếu khác", notes: [] });
    expect(prefillFrom([{ row: a, qty: "5" }]).ref).toBe("MH01");
  });

  it("nhiều đối tượng tập hợp chi phí: chỉ nhắc, không tách phiếu; một đối tượng thì không nhắc", () => {
    const x = (line: number, co: string) => ({ row: ROW({ line, dims: { cost_object: co } }), qty: "1" });
    const two = prefillFrom([x(1, "c-1"), x(2, "c-2")]);
    expect(two.picks).toHaveLength(2);
    expect(two.notes).toHaveLength(1);
    expect(two.notes[0]).toMatch(/nhiều đối tượng tập hợp chi phí/);
    expect(prefillFrom([x(1, "c-1"), x(2, "c-1")]).notes).toEqual([]);
  });

  it("whyNot: dòng bị chặn, đã xuất hết theo phiếu, kho chưa có hàng", () => {
    expect(whyNot(ROW())).toBe("");
    expect(whyNot(ROW({ blocked: "hàng đang đi đường (TK 151)" }))).toBe("PNK01, H1: hàng đang đi đường (TK 151).");
    expect(whyNot(ROW({ remaining: "0", suggest: "0" }))).toBe("PNK01, H1: đã xuất hết theo phiếu nhập.");
    expect(whyNot(ROW({ suggest: "0" }))).toMatch(/phiếu còn 100 nhưng kho chưa có hàng để xuất tại ngày 10\/12\/2026/);
  });

  it("buildPrefill: lấy số gợi ý, chỉ một kho, bỏ dòng không lấy được, lô ít hơn thì lấy số còn của lô", () => {
    const rows = [
      ROW({ line: 1, suggest: "40" }),
      ROW({ line: 2, item: "H2", suggest: "7", remaining: "9" }),
      ROW({ line: 3, item: "H3", warehouse: "K2", suggest: "5" }),
      ROW({ line: 4, item: "H4", remaining: "0", suggest: "0" }),
      ROW({ line: 5, item: "H5", lot_no: "L1", suggest: "10" }),
      ROW({ line: 6, item: "H6", lot_no: "L2", suggest: "10" }),
    ];
    const lots = [{ item: "H5", lot_no: "L1", qty: "4" }, { item: "H6", lot_no: "L2", qty: "0" }] as LotBalance[];
    const p = buildPrefill(rows, "K1", lots, ["Ghi chú đầu"]);
    expect(p.picks.map((x) => [x.row.item, x.qty])).toEqual([["H1", "40"], ["H2", "7"], ["H5", "4"]]);
    expect(p.notes).toContain("Ghi chú đầu");
    expect(p.notes).toContain("PNK01, H5, lô L1: lô chỉ còn 4, VAB lấy số còn của lô.");
    expect(p.notes).toContain("PNK01, H6, lô L2: lô đã hết, VAB bỏ dòng này.");
  });

  it("issuedWarn nêu số các phiếu xuất đã lập, không có thì để trống", () => {
    expect(issuedWarn(null)).toBe("");
    expect(issuedWarn({ issued: [] })).toBe("");
    expect(issuedWarn({ issued: [{ doc_no: "XK1" }, { doc_no: "" }] })).toMatch(/phiếu xuất kho XK1, \(chưa có số\): các phiếu xuất giữ nguyên/);
  });
});

describe("phiếu xuất điền sẵn từ phiếu nhập", () => {
  const dimmed = () => prefillFrom([{ row: ROW({ dims: { department: "d-kt", cost_object: "c-1" } }), qty: "40" }]);

  it("mở ra: loại nghiệp vụ và người nhận để trống, kho, ngày, chứng từ gốc, diễn giải, dòng hàng do VAB điền", async () => {
    mockApi(ROUTES);
    renderApp(<StockSlipDialog kind="issue" prefill={dimmed()} onClose={() => {}} />);
    await ready();
    expect((screen.getByLabelText("Loại nghiệp vụ") as HTMLSelectElement).value).toBe("");
    expect(screen.getByText(/Phiếu xuất lập từ phiếu nhập PNK01/).textContent).toMatch(/chưa cất thì chưa ghi gì/);
    expect(headPicks()[0].value).toBe("K1");
    expect(field("Ngày").value).toBe("10/12/2026");
    expect(field("Chứng từ gốc số").value).toBe("PNK01");
    expect(field("Ngày chứng từ gốc").value).toBe("10/12/2026");
    expect(field("Diễn giải").value).toBe("Xuất kho theo phiếu nhập PNK01");
    expect(field("Người giao nhận").value).toBe("");
    expect(field("Số lượng dòng 1").value).toBe("40");
    expect(document.querySelector(".srcnote")!.textContent).toMatch(/Từ PNK01 ngày 10\/12\/2026, dòng 1\. Giá nhập 26\.000, chỉ tham khảo/);
    expect(document.querySelectorAll(".slipgrid tbody tr")).toHaveLength(1);
  });

  it("chưa chọn loại nghiệp vụ thì cất nháp hay ghi sổ đều bị chặn, không gọi lõi", async () => {
    const calls = mockApi(ROUTES);
    renderApp(<StockSlipDialog kind="issue" prefill={dimmed()} onClose={() => {}} />);
    await ready();
    const u = userEvent.setup();
    await u.click(screen.getByRole("button", { name: SAVE_DRAFT }));
    expect(screen.getByRole("alert").textContent).toBe("Chọn loại nghiệp vụ.");
    await u.click(screen.getByRole("button", { name: "Cất và ghi sổ" }));
    expect(screen.getByRole("alert").textContent).toBe("Chọn loại nghiệp vụ.");
    expect(posts(calls)).toHaveLength(0);
  });

  it("chọn loại nghiệp vụ rồi cất nháp: gửi source, chiều phân tích của dòng, TK kho, chứng từ gốc; TK Nợ theo nghiệp vụ", async () => {
    const calls = mockApi(ROUTES);
    const onClose = vi.fn();
    renderApp(<StockSlipDialog kind="issue" prefill={dimmed()} onClose={onClose} />);
    await ready();
    reason();
    expect(headPicks()[1].value).toBe("6422");
    await userEvent.setup().click(screen.getByRole("button", { name: SAVE_DRAFT }));
    await waitFor(() => expect(onClose).toHaveBeenCalled());
    const [p] = posts(calls);
    expect(p.body).toMatchObject({ kind: "issue", reason: "XK_QL", warehouse: "K1", date: "2026-12-10", ref_no: "PNK01", ref_date: "2026-12-10", account: "6422", object_code: null, person: "", post: false });
    expect(p.body.lines).toHaveLength(1);
    expect(p.body.lines[0]).toMatchObject({ item: "H1", qty: "40", inventory_account: "1561", source: { key: "v1", line: 1 }, dims: { department: "d-kt", cost_object: "c-1" }, lots: [] });
  });

  it("ô VAB điền có nền xanh cho tới khi người dùng sửa ô đó; sửa bộ phận của dòng thì gửi bộ phận mới", async () => {
    const calls = mockApi(ROUTES);
    renderApp(<StockSlipDialog kind="issue" prefill={dimmed()} onClose={() => {}} />);
    await ready();
    expect(field("Số lượng dòng 1").closest(".vabfill")).toBeTruthy();
    expect(field("Ngày").closest(".vabfill")).toBeTruthy();
    fireEvent.change(field("Số lượng dòng 1"), { target: { value: "30" } });
    expect(field("Số lượng dòng 1").closest(".vabfill")).toBeNull();
    expect(field("Diễn giải").closest(".vabfill")).toBeTruthy();
    fireEvent.change(field("Diễn giải"), { target: { value: "Xuất cho phòng kế toán" } });
    expect(field("Diễn giải").closest(".vabfill")).toBeNull();
    const dept = screen.getByLabelText("Bộ phận dòng 1") as HTMLInputElement;
    expect(dept.value).toBe("KT");
    const u = userEvent.setup();
    await u.click(dept);
    await u.clear(dept);
    await u.tab();
    expect((screen.getByLabelText("Bộ phận dòng 1") as HTMLInputElement).value).toBe("");
    reason();
    await u.click(screen.getByRole("button", { name: SAVE_DRAFT }));
    await waitFor(() => expect(posts(calls)).toHaveLength(1));
    const line = posts(calls)[0].body.lines[0];
    expect(line.qty).toBe("30");
    expect(line.dims).toEqual({ cost_object: "c-1" });
    expect(posts(calls)[0].body.memo).toBe("Xuất cho phòng kế toán");
  });

  it("vượt số còn của phiếu nhập: nhắc ngay ở ô số lượng nhưng vẫn cất được", async () => {
    const calls = mockApi(ROUTES);
    renderApp(<StockSlipDialog kind="issue" prefill={prefillFrom([{ row: ROW({ remaining: "10", suggest: "10", available: "50" }), qty: "10" }])} onClose={() => {}} />);
    await ready();
    const note = () => field("Số lượng dòng 1").closest("td")!.querySelector(".srcnote")!;
    expect(note().textContent).toBe("phiếu còn 10");
    expect(note().classList.contains("warn")).toBe(false);
    fireEvent.change(field("Số lượng dòng 1"), { target: { value: "12" } });
    expect(note().textContent).toBe("vượt phiếu 2");
    expect(note().classList.contains("warn")).toBe(true);
    reason();
    await userEvent.setup().click(screen.getByRole("button", { name: SAVE_DRAFT }));
    await waitFor(() => expect(posts(calls)).toHaveLength(1));
    expect(posts(calls)[0].body.lines[0]).toMatchObject({ qty: "12", source: { key: "v1", line: 1 } });
  });

  it("phần đã nằm ở phiếu xuất nháp khác được ghi rõ ở ô số lượng", async () => {
    mockApi(ROUTES);
    renderApp(<StockSlipDialog kind="issue" prefill={prefillFrom([{ row: ROW({ remaining: "100", drafted: "30", suggest: "70" }), qty: "70" }])} onClose={() => {}} />);
    await ready();
    expect(field("Số lượng dòng 1").closest("td")!.querySelector(".srcnote")!.textContent).toBe("phiếu còn 70, nháp 30");
  });

  it("ngày xuất trước ngày nhập kho bị chặn, nêu số phiếu nhập; Hôm nay đặt lại ngày hôm nay", async () => {
    const calls = mockApi(ROUTES);
    renderApp(<StockSlipDialog kind="issue" prefill={dimmed()} onClose={() => {}} />);
    await ready();
    reason();
    const u = userEvent.setup();
    const date = field("Ngày");
    await u.clear(date);
    await u.type(date, "05/12/2026");
    await u.tab();
    await u.click(screen.getByRole("button", { name: SAVE_DRAFT }));
    expect(screen.getByRole("alert").textContent).toBe("Dòng 1: ngày xuất 05/12/2026 trước ngày nhập kho 10/12/2026 của phiếu PNK01. Đổi ngày phiếu, hoặc bỏ dòng này.");
    expect(posts(calls)).toHaveLength(0);
    await u.click(screen.getByRole("button", { name: "Hôm nay" }));
    expect(field("Ngày").value).toBe(dmy(isoToday()));
    await u.click(screen.getByRole("button", { name: SAVE_DRAFT }));
    await waitFor(() => expect(posts(calls)).toHaveLength(1));
    expect(posts(calls)[0].body.date).toBe(isoToday());
  });

  it("nút Hôm nay chỉ có khi phiếu có dòng lấy từ phiếu nhập", async () => {
    mockApi(ROUTES);
    renderApp(<StockSlipDialog kind="issue" onClose={() => {}} />);
    await waitFor(() => expect((screen.getByLabelText("Loại nghiệp vụ") as HTMLSelectElement).value).not.toBe(""));
    expect(screen.queryByRole("button", { name: "Hôm nay" })).toBeNull();
    expect(screen.queryByText(/Phiếu xuất lập từ phiếu nhập/)).toBeNull();
    expect((screen.getByLabelText("Loại nghiệp vụ") as HTMLSelectElement).value).toBe("XK_QL");
  });

  it("hàng tính giá đích danh: điền sẵn lô của lần nhập, đổi số lượng thì số lấy ở lô đổi theo", async () => {
    const calls = mockApi(ROUTES);
    renderApp(<StockSlipDialog kind="issue" prefill={prefillFrom([{ row: ROW({ item: "S1", method: "specific", receipt_move_id: 77, remaining: "5", suggest: "5" }), qty: "5" }])} onClose={() => {}} />);
    await ready();
    expect(screen.getByRole("button", { name: "Lô: 1" })).toBeTruthy();
    fireEvent.change(field("Số lượng dòng 1"), { target: { value: "3" } });
    reason();
    await userEvent.setup().click(screen.getByRole("button", { name: SAVE_DRAFT }));
    await waitFor(() => expect(posts(calls)).toHaveLength(1));
    expect(posts(calls)[0].body.lines[0]).toMatchObject({ item: "S1", qty: "3", lots: [{ receipt_move_id: 77, qty: "3" }], source: { key: "v1", line: 1 } });
  });

  it("đổi mặt hàng của dòng thì dòng không còn gắn phiếu nhập; hàng giữ nguyên thì giữ", async () => {
    const calls = mockApi(ROUTES);
    renderApp(<StockSlipDialog kind="issue" prefill={dimmed()} onClose={() => {}} />);
    await ready();
    const u = userEvent.setup();
    const item = document.querySelector<HTMLInputElement>('.slipgrid [aria-label="Mã hàng dòng 1"]')!;
    await u.click(item);
    await u.clear(item);
    await u.type(item, "H2{Enter}");
    expect(document.querySelector(".srcnote")).toBeNull();
    reason();
    await u.click(screen.getByRole("button", { name: SAVE_DRAFT }));
    await waitFor(() => expect(posts(calls)).toHaveLength(1));
    expect(posts(calls)[0].body.lines[0].item).toBe("H2");
    expect(posts(calls)[0].body.lines[0].source).toBeUndefined();
  });

  it("nhân bản phiếu xuất đã lập từ phiếu nhập: không còn gắn phiếu nhập, chiều phân tích của dòng giữ", async () => {
    const calls = mockApi(ROUTES);
    const doc = { ...SAVED, status: "posted", input: { kind: "issue", reason: "XK_QL", doc_no: "XK2026-00009", date: "2026-12-10", warehouse: "K1", account: "6422", memo: "Xuất", lines: [{ item: "H1", qty: "40", source: { key: "v1", line: 1 }, dims: { department: "d-kt" }, lots: [] }], post: true } };
    renderApp(<StockSlipDialog kind="issue" source={doc as never} onClose={() => {}} />);
    await waitFor(() => expect(field("Số lượng dòng 1").value).toBe("40"));
    expect(document.querySelector(".srcnote")).toBeNull();
    await userEvent.setup().click(screen.getByRole("button", { name: SAVE_DRAFT }));
    await waitFor(() => expect(posts(calls)).toHaveLength(1));
    expect(posts(calls)[0].body.lines[0].source).toBeUndefined();
    expect(posts(calls)[0].body.lines[0].dims).toEqual({ department: "d-kt" });
  });

  it("sửa phiếu đã lập từ phiếu nhập: giữ liên kết, tải lại số còn và loại phiếu này khỏi số đã xuất", async () => {
    const calls = mockApi({ ...ROUTES, "GET /stock/issue-sources": [ROW({ remaining: "100", suggest: "60" })], "PUT /stock/docs/9": SAVED });
    const doc = { ...SAVED, status: "draft", sources: [{ key: "v1", doc_no: "PNK01", date: "2026-12-10", status: "posted", source: "purchase", lines: [] }],
      input: { kind: "issue", reason: "XK_QL", doc_no: "XK2026-00009", date: "2026-12-10", warehouse: "K1", account: "6422", memo: "Xuất", lines: [{ item: "H1", qty: "40", source: { key: "v1", line: 1 }, lots: [] }], post: false } };
    renderApp(<StockSlipDialog kind="issue" source={doc as never} edit onClose={() => {}} />);
    await waitFor(() => expect(document.querySelector(".srcnote")!.textContent).toMatch(/Từ PNK01 ngày 10\/12\/2026, dòng 1/));
    const q = find(calls, "GET /stock/issue-sources").at(-1)!.url.searchParams;
    expect(q.get("keys")).toBe("v1");
    expect(q.get("except_doc")).toBe("9");
    await userEvent.setup().click(screen.getByRole("button", { name: "Cất và ghi sổ" }));
    await waitFor(() => expect(find(calls, "PUT /stock/docs/9")).toHaveLength(1));
    expect(find(calls, "PUT /stock/docs/9")[0].body.lines[0].source).toEqual({ key: "v1", line: 1 });
  });
});

describe("hộp Lấy từ phiếu nhập", () => {
  const rows = [ROW({ line: 1, suggest: "40" }), ROW({ line: 2, item: "H2", item_name: "Giấy A4", unit: "ram", suggest: "10", remaining: "30", available: "4" }), ROW({ key: "v2", doc_no: "PNK02", line: 1, blocked: "hàng đang đi đường (TK 151)", suggest: "0" })];

  it("bảng hiện nhập, đã xuất, còn của phiếu, kho xuất được; dòng bị chặn không chọn được; kho ít hơn số còn thì nhắc", async () => {
    const calls = mockApi({ ...ROUTES, "GET /stock/issue-sources": rows });
    renderApp(<PickSourcesDialog onClose={() => {}} onPick={() => {}} />);
    const table = await screen.findByRole("table", { name: "Dòng nhập có thể lấy hàng" });
    expect(find(calls, "GET /stock/issue-sources").at(-1)!.url.searchParams.get("only_open")).toBe("1");
    expect(within(table).getByText("PNK02")).toBeTruthy();
    expect((screen.getByLabelText("Chọn H1 của phiếu PNK02") as HTMLInputElement).disabled).toBe(true);
    expect(within(table).getByText("hàng đang đi đường (TK 151)")).toBeTruthy();
    expect(screen.getByText(/H2: phiếu còn 30 nhưng kho chỉ xuất được 4/)).toBeTruthy();
  });

  it("chọn dòng, sửa số lấy rồi đưa vào phiếu: gửi dòng và số lượng; số lấy bằng 0 thì từ chối", async () => {
    mockApi({ ...ROUTES, "GET /stock/issue-sources": rows });
    const onPick = vi.fn();
    renderApp(<PickSourcesDialog onClose={() => {}} onPick={onPick} />);
    await screen.findByRole("table", { name: "Dòng nhập có thể lấy hàng" });
    const u = userEvent.setup();
    expect((screen.getByRole("button", { name: "Đưa vào phiếu xuất" }) as HTMLButtonElement).disabled).toBe(true);
    await u.click(screen.getByLabelText("Chọn H1 của phiếu PNK01"));
    expect(field("Số lượng lấy H1 của phiếu PNK01").value).toBe("40");
    await u.clear(field("Số lượng lấy H1 của phiếu PNK01"));
    await u.type(field("Số lượng lấy H1 của phiếu PNK01"), "0");
    await u.click(screen.getByRole("button", { name: "Đưa vào phiếu xuất" }));
    expect(screen.getByRole("alert").textContent).toMatch(/Nhập số lượng lấy lớn hơn 0 cho H1 của phiếu nhập PNK01/);
    expect(onPick).not.toHaveBeenCalled();
    await u.clear(field("Số lượng lấy H1 của phiếu PNK01"));
    await u.type(field("Số lượng lấy H1 của phiếu PNK01"), "25");
    await u.click(screen.getByRole("button", { name: "Đưa vào phiếu xuất" }));
    expect(onPick).toHaveBeenCalledTimes(1);
    expect(onPick.mock.calls[0][0].map((p: { row: IssueSourceRow; qty: string }) => [p.row.key, p.row.line, p.qty])).toEqual([["v1", 1, "25"]]);
  });

  it("hai kho khác nhau trong một phiếu bị từ chối; dòng đã có trên phiếu không chọn lại", async () => {
    mockApi({ ...ROUTES, "GET /stock/issue-sources": [ROW({ line: 1 }), ROW({ line: 2, item: "H2", warehouse: "K2" }), ROW({ line: 3, item: "S1" })] });
    const onPick = vi.fn();
    renderApp(<PickSourcesDialog taken={new Set(["v1#3"])} onClose={() => {}} onPick={onPick} />);
    await screen.findByRole("table", { name: "Dòng nhập có thể lấy hàng" });
    const u = userEvent.setup();
    expect((screen.getByLabelText("Chọn S1 của phiếu PNK01") as HTMLInputElement).disabled).toBe(true);
    await u.click(screen.getByLabelText("Chọn H1 của phiếu PNK01"));
    await u.click(screen.getByLabelText("Chọn H2 của phiếu PNK01"));
    await u.click(screen.getByRole("button", { name: "Đưa vào phiếu xuất" }));
    expect(screen.getByRole("alert").textContent).toMatch(/Một phiếu xuất chỉ lấy hàng của một kho\. Các dòng đã chọn ở K1, K2/);
    expect(onPick).not.toHaveBeenCalled();
  });

  it("nút Lấy từ phiếu nhập của phiếu xuất đưa dòng đã chọn vào phiếu, điền sẵn chứng từ gốc và kho", async () => {
    mockApi({ ...ROUTES, "GET /stock/issue-sources": rows });
    renderApp(<StockSlipDialog kind="issue" onClose={() => {}} />);
    await ready();
    const u = userEvent.setup();
    await u.click(screen.getByRole("button", { name: "Lấy từ phiếu nhập" }));
    await u.click(await screen.findByLabelText("Chọn H1 của phiếu PNK01"));
    await u.click(screen.getByRole("button", { name: "Đưa vào phiếu xuất" }));
    await waitFor(() => expect(field("Chứng từ gốc số").value).toBe("PNK01"));
    expect(field("Số lượng dòng 1").value).toBe("40");
    expect(headPicks()[0].value).toBe("K1");
    expect(field("Ngày").value).toBe("10/12/2026");
    expect(screen.getByRole("button", { name: "Hôm nay" })).toBeTruthy();
  });
});

describe("luồng lập phiếu xuất từ các phiếu nhập đã chọn", () => {
  const src = (rows: IssueSourceRow[]) => (_b: unknown, url: URL) => (url.searchParams.get("keys") ? rows : []);

  it("một kho: mở thẳng phiếu xuất điền sẵn, loại nghiệp vụ để trống; số xuất được tính lại tại ngày phiếu nhập muộn nhất", async () => {
    const calls = mockApi({ ...ROUTES, "GET /stock/issue-sources": src([ROW({ line: 1, date: "2026-12-05" }), ROW({ key: "v2", doc_no: "PNK02", date: "2026-12-12", line: 1, item: "H2" })]) });
    renderApp(<IssueFromReceipts keys={["v1", "v2"]} onClose={() => {}} />);
    await waitFor(() => expect(screen.getByText(/Phiếu xuất lập từ phiếu nhập PNK01 và 1 phiếu khác/)).toBeTruthy());
    const q = find(calls, "GET /stock/issue-sources");
    expect(q[0].url.searchParams.get("keys")).toBe("v1,v2");
    expect(q.at(-1)!.url.searchParams.get("as_of")).toBe("2026-12-12");
    await ready();
    expect((screen.getByLabelText("Loại nghiệp vụ") as HTMLSelectElement).value).toBe("");
    expect(field("Ngày").value).toBe("12/12/2026");
    expect(document.querySelectorAll(".slipgrid tbody tr")).toHaveLength(2);
    expect(posts(calls)).toHaveLength(0);
  });

  it("phiếu nhập có hàng ở hai kho: hỏi kho trước, phiếu chỉ có dòng của kho đã chọn và nhắc kho còn lại", async () => {
    mockApi({ ...ROUTES, "GET /stock/issue-sources": src([ROW({ line: 1 }), ROW({ line: 2, item: "H2", warehouse: "K2", warehouse_name: "Kho phụ" })]) });
    renderApp(<IssueFromReceipts keys={["v1"]} onClose={() => {}} />);
    expect(await screen.findByText(/Một phiếu xuất chỉ lấy hàng của một kho/)).toBeTruthy();
    expect(screen.queryByLabelText("Loại nghiệp vụ")).toBeNull();
    await userEvent.setup().click(screen.getByRole("button", { name: "Kho K2: 1 dòng" }));
    await ready();
    expect(headPicks()[0].value).toBe("K2");
    expect(document.querySelectorAll(".slipgrid tbody tr")).toHaveLength(1);
    expect(screen.getByText(/1 dòng ở kho K1 chưa đưa vào: một phiếu xuất chỉ lấy hàng của một kho/)).toBeTruthy();
  });

  it("không dòng nào lấy được: nêu lý do từng dòng, không mở phiếu", async () => {
    mockApi({ ...ROUTES, "GET /stock/issue-sources": src([ROW({ blocked: "hàng đang đi đường (TK 151)" }), ROW({ line: 2, item: "H2", remaining: "0", suggest: "0" })]) });
    renderApp(<IssueFromReceipts keys={["v1"]} onClose={() => {}} />);
    expect(await screen.findByText("Chưa có dòng hàng nào lấy được để lập phiếu xuất.")).toBeTruthy();
    expect(screen.getByText("PNK01, H1: hàng đang đi đường (TK 151).")).toBeTruthy();
    expect(screen.getByText("PNK01, H2: đã xuất hết theo phiếu nhập.")).toBeTruthy();
    expect(screen.queryByLabelText("Loại nghiệp vụ")).toBeNull();
  });

  it("phiếu nhập không có dòng hàng nhập kho (dịch vụ, hàng dùng ngay, hàng đang đi đường): giải thích", async () => {
    mockApi({ ...ROUTES, "GET /stock/issue-sources": [] });
    renderApp(<IssueFromReceipts keys={["v1"]} onClose={() => {}} />);
    expect(await screen.findByText(/không có dòng hàng nhập kho \(dịch vụ, hàng dùng ngay, hàng đang đi đường\)/)).toBeTruthy();
  });
});

describe("các lối vào", () => {
  const view = (o: object = {}) => ({ voucher_id: "t1", voucher_no: "PNK01", kind: "purchase", date: "2026-12-10", partner: "NCC1", invoice_no: "1", net_amount: 2600000, vat_amount: 0, gross_amount: 2600000, settlement: "credit", stock_moves: [11], active: true, status: "posted", doc_type: "domestic_stock", invoice_mode: "with", ...o });
  const line = { item: "H1", warehouse: "K1", qty: "100", unit: "hộp", unit_price: "26000", amount: 2600000, vat_code: "10", vat_amount: null, mode: "stock", account: null, description: "Hàng H1", dims: {} };
  const issued = [{ key: "d41", doc_no: "XK2026-00041", date: "2026-12-11", status: "posted", source: "slip", lines: [{ line: 1, source_line: 1, item: "H1", item_name: "Bút bi", unit: "hộp", qty: "20" }] }];
  const trade = (extra: Record<string, unknown> = {}, o: object = {}) => ({
    ...ROUTES, "GET /trade/documents/t1": view(o), "GET /trade/documents/t1/input": { date: "2026-12-10", partner: "NCC1", settlement: "credit", memo: "Mua", invoice: null, lines: [line], doc_type: "domestic_stock", invoice_mode: "with" },
    "GET /vouchers/t1": { voucher: { id: "t1", voucher_type: "PNK", voucher_no: "PNK01", voucher_date: "2026-12-10", posting_date: "2026-12-10", memo: "Mua", object_id: "o-ncc1", version: 1, status: "posted", lines: [] }, allowed_actions: [], warnings: [] },
    "GET /stock/issue-sources": [ROW({ issued: "20", remaining: "80", suggest: "80" })], ...extra,
  });

  it("chứng từ mua đã ghi sổ: cột Đã xuất, các phiếu xuất đã lập, nút Lập phiếu xuất mở phiếu điền sẵn", async () => {
    const calls = mockApi(trade({}, { issued }));
    renderApp(<TradeForm target={{ kind: "purchase", id: "t1" }} />);
    const row = (await screen.findByText("Hàng H1")).closest("tr")!;
    await waitFor(() => expect(within(row).getByText("20/100")).toBeTruthy());
    expect(screen.getByRole("columnheader", { name: "Đã xuất" })).toBeTruthy();
    expect(screen.getByText("Phiếu xuất đã lập từ phiếu này")).toBeTruthy();
    expect(screen.getByText("XK2026-00041")).toBeTruthy();
    expect(find(calls, "GET /stock/issue-sources")[0].url.searchParams.get("keys")).toBe("vt1");
    await userEvent.setup().click(screen.getByRole("button", { name: "Lập phiếu xuất" }));
    await waitFor(() => expect(screen.getByText(/Phiếu xuất lập từ phiếu nhập PNK01/)).toBeTruthy());
    expect((await screen.findByLabelText("Loại nghiệp vụ") as HTMLSelectElement).value).toBe("");
  });

  it("chứng từ mua chưa có phiếu xuất nào: cột Đã xuất ghi 0/100, không có khung phiếu xuất đã lập", async () => {
    mockApi(trade({ "GET /stock/issue-sources": [ROW()] }));
    renderApp(<TradeForm target={{ kind: "purchase", id: "t1" }} />);
    const row = (await screen.findByText("Hàng H1")).closest("tr")!;
    await waitFor(() => expect(within(row).getByText("0/100")).toBeTruthy());
    expect(screen.queryByText("Phiếu xuất đã lập từ phiếu này")).toBeNull();
    expect(screen.getByRole("button", { name: "Lập phiếu xuất" })).toBeTruthy();
  });

  it("dòng dịch vụ đứng trước dòng hàng: số dòng là vị trí trên chứng từ, cột Đã xuất gắn đúng dòng hàng", async () => {
    const service = { item: null, warehouse: null, qty: null, unit: "", unit_price: null, amount: 300000, vat_code: "10", vat_amount: null, mode: null, account: "6427", description: "Cước vận chuyển", dims: {} };
    mockApi(trade({
      "GET /trade/documents/t1/input": { date: "2026-12-10", partner: "NCC1", settlement: "credit", memo: "Mua", invoice: null, lines: [service, line], doc_type: "domestic_stock", invoice_mode: "with" },
      "GET /stock/issue-sources": [ROW({ line: 2, issued: "20", remaining: "80", suggest: "80" })],
    }));
    renderApp(<TradeForm target={{ kind: "purchase", id: "t1" }} />);
    const goods = (await screen.findByText("Hàng H1")).closest("tr")!;
    await waitFor(() => expect(within(goods).getByText("20/100")).toBeTruthy());
    const fee = screen.getByText("Cước vận chuyển").closest("tr")!;
    expect(within(fee).queryByText(/\/100/)).toBeNull();
  });

  it("không xem được số liệu kho (không có quyền Kho) thì chứng từ mua vẽ như cũ, không cột Đã xuất", async () => {
    mockApi(trade({ "GET /stock/issue-sources": { __status: 403, code: "forbidden", message_vi: "Bạn không có quyền." } }));
    renderApp(<TradeForm target={{ kind: "purchase", id: "t1" }} />);
    await screen.findByText("Hàng H1");
    await new Promise((r) => setTimeout(r, 50));
    expect(screen.queryByRole("columnheader", { name: "Đã xuất" })).toBeNull();
  });

  it("chứng từ mua chưa ghi sổ kho (không có phiếu nhập kho): không có nút Lập phiếu xuất", async () => {
    mockApi(trade({}, { stock_moves: [] }));
    renderApp(<TradeForm target={{ kind: "purchase", id: "t1" }} />);
    await screen.findByText("Hàng H1");
    expect(screen.queryByRole("button", { name: "Lập phiếu xuất" })).toBeNull();
  });

  it("bỏ ghi chứng từ mua đã lập phiếu xuất: hỏi kèm số các phiếu xuất, nói rõ phiếu xuất giữ nguyên", async () => {
    mockApi(trade({}, { issued }));
    renderApp(<><TradeForm target={{ kind: "purchase", id: "t1" }} /><AskHost /></>);
    await screen.findByText("Hàng H1");
    await userEvent.setup().click(screen.getByRole("button", { name: "Bỏ ghi" }));
    expect(await screen.findByText(/Chứng từ đã lập phiếu xuất kho XK2026-00041: các phiếu xuất giữ nguyên, VAB chỉ gỡ liên kết/)).toBeTruthy();
  });

  it("danh sách phiếu nhập kho: menu dòng có Lập phiếu xuất, khóa với phiếu nháp; chọn nhiều phiếu thì có nút chung", async () => {
    const doc = (o: object) => ({ ...SAVED, kind: "receipt", status: "posted", source: "slip", source_doc: null, reason_name: "Nhập mua ngoài", ...o });
    const calls = mockApi({ ...ROUTES, "GET /stock/docs": [doc({ key: "d7", id: 7, doc_no: "NK2026-00007" }), doc({ key: "d8", id: 8, doc_no: "NK2026-00008", status: "draft" }), doc({ key: "v9", id: null, doc_no: "MH01", source: "purchase" })], "GET /stock/issue-sources": [] });
    renderApp(<StockDocList kind="receipt" />);
    const u = userEvent.setup();
    await u.click(await screen.findByRole("button", { name: "Thao tác với phiếu NK2026-00008" }));
    const locked = screen.getByRole("menuitem", { name: /^Lập phiếu xuất/ }) as HTMLButtonElement;
    expect(locked.disabled).toBe(true);
    expect(locked.textContent).toMatch(/phiếu chưa ghi sổ kho/);
    await u.keyboard("{Escape}");
    await u.click(screen.getByRole("button", { name: "Thao tác với phiếu NK2026-00007" }));
    await u.click(screen.getByRole("menuitem", { name: /^Lập phiếu xuất/ }));
    await waitFor(() => expect(find(calls, "GET /stock/issue-sources").length).toBeGreaterThan(0));
    expect(find(calls, "GET /stock/issue-sources")[0].url.searchParams.get("keys")).toBe("d7");
    await u.click(await waitFor(() => { const b = document.querySelector<HTMLButtonElement>(".modalfoot .btn.ghost"); if (!b) throw new Error("chưa có hộp thoại"); return b; }));
    await u.click(screen.getByLabelText("Chọn tất cả"));
    await u.click(await screen.findByRole("button", { name: "Lập phiếu xuất (2)" }));
    await waitFor(() => expect(find(calls, "GET /stock/issue-sources").length).toBeGreaterThan(1));
    expect(find(calls, "GET /stock/issue-sources").at(-1)!.url.searchParams.get("keys")!.split(",").sort()).toEqual(["d7", "v9"]);
  });

  it.skipIf(ON_MODERN)("danh sách Mua hàng: menu dòng có Lập phiếu xuất, chỉ với chứng từ đã ghi sổ", async () => {
    history.replaceState(null, "", "#/buy/list");
    const row = (id: string, no: string, status: string) => ({ id, voucher_no: no, voucher_type: "PKT", posting_date: "2026-12-10", voucher_date: "2026-12-10", memo: "", status, total: 1_100_000, object_code: "NCC1", object_name: "Công ty Bình Minh", goods_amount: 1_000_000, tax_amount: 100_000, trade_invoice: "1", settlement: "credit", doc_type: "" });
    const page = { rows: [row("t1", "MH01", "posted"), row("t2", "MH02", "draft")], total: 2, vouchers: 2, lines: 2, totals: { sums: { total: 2_200_000 } }, status_counts: { posted: 1, draft: 1 } };
    const calls = mockApi({ ...ROUTES, "GET /trade/documents/grid": page, "GET /view-templates": [], "GET /view-templates/default": { screen: "x", key: "" }, "GET /stock/issue-sources": [] });
    renderApp(<TradeList kind="purchase" />);
    const u = userEvent.setup();
    await u.click(await screen.findByRole("tab", { name: /Tất cả/ }));
    await u.click(await screen.findByRole("button", { name: "Thao tác với MH02" }));
    const locked = screen.getByRole("menuitem", { name: /^Lập phiếu xuất/ }) as HTMLButtonElement;
    expect(locked.disabled).toBe(true);
    expect(locked.textContent).toMatch(/chứng từ chưa ghi sổ/);
    await u.keyboard("{Escape}");
    await u.click(screen.getByRole("button", { name: "Thao tác với MH01" }));
    await u.click(screen.getByRole("menuitem", { name: /^Lập phiếu xuất/ }));
    await waitFor(() => expect(find(calls, "GET /stock/issue-sources").length).toBeGreaterThan(0));
    expect(find(calls, "GET /stock/issue-sources")[0].url.searchParams.get("keys")).toBe("vt1");
  });
});
