import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { deflateRawSync } from "node:zlib";
import { useState } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { AskHost } from "../src/components/Ask";
import { Modal } from "../src/components/Modal";
import { onlyMatch, Picker } from "../src/components/Picker";
import { TradeForm } from "../src/components/TradeForm";
import { VoucherForm } from "../src/components/VoucherForm";
import { checkImport, dateOf, wholeOf } from "../src/importcheck";
import { MergeDialog } from "../src/modules/Merge";
import { NotesB09View } from "../src/modules/Notes";
import { ImportCenter } from "../src/modules/SystemTools";
import { readXlsx } from "../src/xlsxread";
import { CATALOG, fail, find, mockApi, renderApp, ON_MODERN } from "./helpers";

beforeEach(() => { sessionStorage.clear(); history.replaceState(null, "", "#"); });
afterEach(cleanup);
const ACC = (code: string, object_kind: string | null = null) => ({ id: "a" + code, code, name: "TK " + code, active: true, parent: null, object_kind });
const ACCOUNTS = [ACC("111"), ACC("131", "customer"), ACC("331", "supplier"), ACC("6422")];
const BASE = { ...CATALOG, "GET /accounts": ACCOUNTS, "GET /vouchers/next-no": { voucher_no: "PC001" }, "GET /cash-items": [], "GET /dimensions": [], "GET /currencies": [], "GET /company": { tax_code: "0101", foreign_enabled: false, functional_currency: "VND" } };
const active = () => { const e = document.activeElement as HTMLElement; return e.getAttribute("aria-label") || (e as HTMLInputElement).placeholder || e.tagName; };

function xlsx(rows: (string | number)[][], raw = false): File {
  const esc = (s: string) => s.replace(/&/g, "&amp;").replace(/</g, "&lt;");
  const col = (i: number) => String.fromCharCode(65 + i);
  const parts: [string, string][] = [
    ["xl/workbook.xml", '<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="S" sheetId="1" r:id="rId1"/></sheets></workbook>'],
    ["xl/_rels/workbook.xml.rels", '<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Target="worksheets/sheet1.xml"/></Relationships>'],
    ["xl/worksheets/sheet1.xml", `<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>${rows.map((r, i) => `<row r="${i + 1}">${r.map((c, j) => c === "" ? "" : typeof c === "number" ? `<c r="${col(j)}${i + 1}"><v>${c}</v></c>` : `<c r="${col(j)}${i + 1}" t="inlineStr"><is><t>${esc(c)}</t></is></c>`).join("")}</row>`).join("")}</sheetData></worksheet>`],
  ];
  const out: Buffer[] = [], dir: Buffer[] = [];
  let at = 0;
  for (const [name, text] of parts) {
    const n = Buffer.from(name), src = Buffer.from(text), data = raw ? src : deflateRawSync(src), h = Buffer.alloc(30), d = Buffer.alloc(46);
    h.writeUInt32LE(0x04034b50, 0); h.writeUInt16LE(raw ? 0 : 8, 8); h.writeUInt32LE(data.length, 18); h.writeUInt32LE(src.length, 22); h.writeUInt16LE(n.length, 26);
    d.writeUInt32LE(0x02014b50, 0); d.writeUInt16LE(raw ? 0 : 8, 10); d.writeUInt32LE(data.length, 20); d.writeUInt32LE(src.length, 24); d.writeUInt16LE(n.length, 28); d.writeUInt32LE(at, 42);
    out.push(h, n, data); dir.push(d, n); at += 30 + n.length + data.length;
  }
  const cd = Buffer.concat(dir), e = Buffer.alloc(22);
  e.writeUInt32LE(0x06054b50, 0); e.writeUInt16LE(parts.length, 8); e.writeUInt16LE(parts.length, 10); e.writeUInt32LE(cd.length, 12); e.writeUInt32LE(at, 16);
  const all = new Uint8Array(Buffer.concat([...out, cd, e]));
  const f = new File([all], "tep.xlsx");
  if (!f.arrayBuffer) Object.defineProperty(f, "arrayBuffer", { value: async () => all.buffer });
  return f;
}

describe("1. Con trỏ và thứ tự Tab", () => {
  it("phiếu chi ba dòng chỉ bằng bàn phím: con trỏ ở Đối tượng, 6 lần Tab tới Số tiền, Enter và Ctrl+Insert sang dòng mới", async () => {
    const calls = mockApi({ ...BASE, "POST /vouchers": fail(422, "x", "Dừng ở đây") });
    renderApp(<><VoucherForm target={{ type: "PC" }} /><AskHost /></>);
    await screen.findByDisplayValue("PC001");
    await waitFor(() => expect(active()).toBe("Đối tượng"));
    const u = userEvent.setup();
    await u.keyboard("minh");
    let n = 0;
    while (active() !== "Số tiền dòng 1" && n < 20) { await u.tab(); n++; if (active() === "Dòng 1, TK Nợ") await u.keyboard("331"); }
    expect(n).toBeLessThanOrEqual(6);
    await u.keyboard("1000000{Enter}");
    await waitFor(() => expect(active()).toBe("Dòng 2, TK Nợ"));
    await u.keyboard("331{Tab}{Tab}2000000{Control>}{Insert}{/Control}");
    await waitFor(() => expect(active()).toBe("Dòng 3, TK Nợ"));
    await u.keyboard("6422{Tab}{Tab}3000000{Control>}s{/Control}");
    await waitFor(() => expect(find(calls, "POST /vouchers")).toHaveLength(1));
    const b = find(calls, "POST /vouchers")[0].body;
    expect(b.object_id).toBe("o-ncc1");
    expect(b.lines.map((l: any) => [l.debit_code, l.credit_code, l.amount])).toEqual([["331", "111", 1000000], ["331", "111", 2000000], ["6422", "111", 3000000]]);
  });
  it("chứng từ mua: con trỏ ở nhà cung cấp, thêm dòng thì con trỏ vào Mã hàng của dòng mới", async () => {
    mockApi({ ...BASE });
    renderApp(<TradeForm target={{ kind: "purchase" }} />);
    await waitFor(() => expect(active()).toBe("Nhà cung cấp"));
    fireEvent.keyDown(document.activeElement!, { key: "Insert", ctrlKey: true });
    await waitFor(() => expect((document.activeElement as HTMLElement).closest("tr")?.rowIndex).toBe(2));
    expect((document.activeElement as HTMLElement).closest("td")?.cellIndex).toBe(1);
  });
});

describe("2. Form không nhảy", () => {
  it("dòng địa chỉ, mã số thuế luôn có chỗ; câu lỗi nằm ngoài phần cuộn, sát chân form", async () => {
    mockApi({ ...BASE });
    renderApp(<><VoucherForm target={{ type: "PC" }} /><AskHost /></>);
    await screen.findByDisplayValue("PC001");
    expect((screen.getByLabelText("Mã số thuế") as HTMLInputElement).value).toBe("");
    fireEvent.click(screen.getByRole("button", { name: "Cất" }));
    const err = await waitFor(() => { const e = document.querySelector(ON_MODERN ? ".vfoot .m-bad" : ".vmsg .alert.err"); expect(e).toBeTruthy(); return e!; });
    expect(err.closest(".vbody")).toBeNull();
    if (!ON_MODERN) expect(err.closest(".vmsg")!.nextElementSibling?.className).toContain("vfoot");
  });
});

describe("3, 4. Chứng từ mua, bán", () => {
  it("form nhập ghim cột # và Mã hàng; phần ít dùng thu gọn, có nút mở", async () => {
    mockApi({ ...BASE });
    renderApp(<TradeForm target={{ kind: "purchase" }} />);
    await waitFor(() => expect(document.querySelector("table.pin2")).toBeTruthy());
    const b = screen.getByRole("button", { name: /^Thêm người giao/ });
    const shut = () => { const m = document.querySelector<HTMLElement>('[data-more], [data-f="deliverer"]')!; return m.hidden || m.classList.contains("m-hide"); };
    expect(shut()).toBe(true);
    fireEvent.click(b);
    expect(shut()).toBe(false);
  });
  it("mở xem chứng từ mua: thấy đủ dòng hàng, số lượng, đơn giá, kho; không ô nào sửa được", async () => {
    const line = (item: string, q: string, a: number) => ({ item, warehouse: "K1", qty: q, unit: "hộp", unit_price: "10000", amount: a, vat_code: "10", vat_amount: null, mode: "stock", account: null, description: "Hàng " + item, dims: {} });
    mockApi({ ...BASE,
      "GET /trade/documents/t1": { voucher_id: "t1", voucher_no: "PNK01", kind: "purchase", date: "2026-12-10", partner: "NCC1", invoice_no: "1", net_amount: 70000, vat_amount: 7000, gross_amount: 77000, settlement: "credit", stock_moves: [], active: true, status: "posted", doc_type: "domestic_stock", invoice_mode: "with" },
      "GET /trade/documents/t1/input": { date: "2026-12-10", partner: "NCC1", settlement: "credit", memo: "Mua", invoice: null, lines: [line("H1", "3", 30000), line("H2", "4", 40000)], doc_type: "domestic_stock", invoice_mode: "with" },
      "GET /vouchers/t1": { voucher: { id: "t1", voucher_type: "PNK", voucher_no: "PNK01", voucher_date: "2026-12-10", posting_date: "2026-12-10", memo: "Mua", object_id: "o-ncc1", version: 1, status: "posted", lines: [] }, allowed_actions: [], warnings: [] },
    });
    renderApp(<TradeForm target={{ kind: "purchase", id: "t1" }} />);
    const row = (await screen.findByText("Hàng H1")).closest("tr")!;
    expect(within(row).getByText("H1")).toBeTruthy();
    expect(within(row).getByText("30.000")).toBeTruthy();
    expect(screen.getByText("Hàng H2")).toBeTruthy();
    expect(row.closest("table")!.querySelector("input:not([readonly]), select, textarea")).toBeNull();
    expect(screen.getByRole("button", { name: "Hạch toán" })).toBeTruthy();
  });
});

describe("5. Hỏi trước khi bỏ dữ liệu", () => {
  const shut = () => document.querySelector<HTMLButtonElement>(".modalfoot .btn.ghost")!;
  const box = (onClose: () => void, extra: object = {}) => <><Modal title="Nhập" onClose={onClose} footer={<><button className="btn ghost" onClick={onClose}>Đóng</button><button className="btn primary">Cất</button></>} {...extra}><input aria-label="Tên" /><input type="search" aria-label="Tìm" /></Modal><AskHost /></>;
  it("đã gõ thì Đóng, Esc đều hỏi; chưa gõ, chỉ gõ ô tìm, hoặc hộp chỉ tra cứu thì đóng luôn", async () => {
    const close = vi.fn();
    const r = render(box(close));
    fireEvent.change(screen.getByLabelText("Tìm"), { target: { value: "a" } });
    fireEvent.click(shut());
    expect(close).toHaveBeenCalledTimes(1);
    fireEvent.input(screen.getByLabelText("Tên"), { target: { value: "A" } });
    fireEvent.click(shut());
    await waitFor(() => expect(screen.getAllByRole("dialog").length + screen.queryAllByRole("alertdialog").length).toBeGreaterThan(1));
    expect(close).toHaveBeenCalledTimes(1);
    r.unmount();
    render(box(close, { guard: false }));
    fireEvent.input(screen.getByLabelText("Tên"), { target: { value: "A" } });
    fireEvent.click(shut());
    expect(close).toHaveBeenCalledTimes(2);
  });
  it("thuyết minh: đếm mục chưa lưu, lưu tất cả gửi từng mục", async () => {
    const it0 = (code: string) => ({ code, level: 2, title: "Mục " + code, kind: "text", text: "", suggestion: "", status: "", updated_by: "", updated_at: "" });
    const form = { year: new Date().getFullYear(), items: [it0("I.1"), it0("I.2"), it0("I.3")], saved: 0, total: 3, review: "" };
    const calls = mockApi({ "GET /reports/notes-b09/text": form, "GET /reports/notes-b09": { tables: [], warnings: [] }, "PUT /reports/notes-b09/text/I.1": (b: any) => ({ ...form, items: [{ ...form.items[0], text: b.body }, form.items[1], form.items[2]] }), "PUT /reports/notes-b09/text/I.2": form });
    renderApp(<><NotesB09View /><AskHost /></>);
    fireEvent.click(await screen.findByLabelText("Phần thuyết minh bằng chữ"));
    fireEvent.change(await screen.findByLabelText("Thuyết minh I.1"), { target: { value: "một" } });
    fireEvent.change(screen.getByLabelText("Thuyết minh I.2"), { target: { value: "hai" } });
    expect(screen.getByText("Còn 2 mục chưa lưu")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Lưu tất cả" }));
    await waitFor(() => expect(find(calls, "PUT /reports/notes-b09/text/I.1")[0]?.body.body).toBe("một"));
    await waitFor(() => expect(screen.queryByText(/mục chưa lưu/)).toBeNull());
    expect(find(calls, "PUT /reports/notes-b09/text/I.2")[0].body.body).toBe("hai");
  });
});

describe("6. Ô chọn và danh mục", () => {
  const items = [{ value: "1", code: "NCC01", name: "Công ty Bình Minh" }, { value: "2", code: "NCC02", name: "Công ty An Phát" }];
  it("onlyMatch: đúng một kết quả thì nhận, nhiều hoặc không có thì thôi", () => {
    expect(onlyMatch(items, "binh")?.value).toBe("1");
    expect(onlyMatch(items, "ncc02")?.value).toBe("2");
    expect(onlyMatch(items, "ncc")).toBeUndefined();
    expect(onlyMatch(items, "b")).toBeUndefined();
    expect(onlyMatch(items, "zz")).toBeUndefined();
  });
  it("gõ tên rồi Tab: ô nhận mã duy nhất khớp; còn hai kết quả thì không tự chọn", async () => {
    const got = vi.fn();
    const F = () => { const [v, setV] = useState(""); return <Picker label="ĐT" items={items} value={v} onChange={(x) => { got(x); setV(x); }} />; };
    render(<F />);
    const u = userEvent.setup();
    await u.click(screen.getByLabelText("ĐT")); await u.keyboard("cong ty"); await u.tab();
    expect(got.mock.calls.every(([x]) => x === "")).toBe(true);
    await u.clear(screen.getByLabelText("ĐT")); await u.type(screen.getByLabelText("ĐT"), "an phat"); await u.tab();
    expect(got).toHaveBeenLastCalledWith("2");
    expect((screen.getByLabelText("ĐT") as HTMLInputElement).value).toBe("NCC02");
  });
  it("danh mục tải lỗi: báo trên form, Thử lại thì hết", async () => {
    let bad = true;
    mockApi({ ...BASE, "GET /objects": () => (bad ? fail(500, "x", "Máy chủ bận.") : CATALOG["GET /objects"]) });
    renderApp(<VoucherForm target={{ type: "PC" }} />);
    expect((await screen.findByText(/Không tải được/)).textContent).toContain("Máy chủ bận.");
    bad = false;
    fireEvent.click(screen.getByRole("button", { name: "Thử lại" }));
    await waitFor(() => expect(screen.queryByText(/Không tải được/)).toBeNull());
  });
});

describe("7. Xem trước khi nhập Excel, khi gộp mã", () => {
  const OBJ = [["Mã", "Tên", "Loại", "Mã số thuế", "Địa chỉ"], ["N1", "Công ty A & B", "NCC", "", ""], ["NCC1", "Trùng", "NCC", "", ""], ["N3", "", "Khách hàng", "", ""], ["N1", "Lặp", "NCC", "", ""]];
  it("đọc tệp xlsx nén và không nén", async () => {
    for (const raw of [true, false]) {
      const r = await readXlsx(xlsx([["Ngày", "Số"], [46377, 12.5], ["", ""], ["a", 3]], raw));
      expect(r).toEqual([{ n: 1, cells: ["Ngày", "Số"] }, { n: 2, cells: [46377, 12.5] }, { n: 4, cells: ["a", 3] }]);
    }
    await expect(readXlsx(Object.assign(new Blob(["x"]), { arrayBuffer: async () => new ArrayBuffer(40) }))).rejects.toThrow("không phải Excel");
  });
  it("ngày, số tiền đọc như lõi", () => {
    expect(dateOf(46377)).toBe("2026-12-21");
    expect(dateOf("5/1/2026")).toBe("2026-01-05");
    expect(dateOf("31/02/2026")).toBeNull();
    expect([wholeOf("1.250.000"), wholeOf("1,250,000"), wholeOf(5), wholeOf(5.5), wholeOf("abc")]).toEqual([1250000, 1250000, 5, null, null]);
  });
  it("chỉ ra dòng thiếu, trùng, đã có; đếm số chứng từ và tổng tiền", () => {
    const rows = (x: (string | number)[][]) => x.map((cells, i) => ({ n: i + 1, cells }));
    const c = checkImport("objects", rows(OBJ), { objects: new Set(["NCC1"]) }, String);
    expect(c.rows.map((r) => r.bad.join("; "))).toEqual(["", "mã NCC1 đã có trong dữ liệu", "thiếu Tên", "trùng với dòng 2"]);
    const v = checkImport("vouchers", rows([["Loại chứng từ", "Số chứng từ", "Ngày", "Diễn giải", "TK Nợ", "TK Có", "Số tiền"], ["PC", "1", "05/12/2026", "", "331", "111", 100], ["PC", "1", "05/12/2026", "", "999", "111", 50], ["PC", "2", "x", "", "331", "111", 7]]), { accounts: new Set(["331", "111"]) }, String);
    expect([v.vouchers, v.total, v.bad]).toEqual([2, 157, 2]);
    expect(v.rows[1].bad).toEqual(["không có tài khoản 999"]);
  });
  it("chọn tệp chỉ xem trước, chưa gửi gì; bấm Nhập mới gửi; lỗi của lõi hiện đủ dòng và giữ tệp", async () => {
    let n = 0;
    const calls = mockApi({ ...BASE, "POST /import/objects": () => (n++ ? { imported: 4 } : { __status: 422, code: "x", message_vi: "Tệp có lỗi", details: { errors: ["Dòng 3: mã đã có", "Dòng 4: thiếu tên"] } }) });
    renderApp(<><ImportCenter preset="objects" /><AskHost /></>);
    await waitFor(() => expect(find(calls, "GET /objects")).toHaveLength(1));
    fireEvent.change(screen.getByLabelText("Tệp Excel để nhập"), { target: { files: [xlsx(OBJ)] } });
    await screen.findByText("mã NCC1 đã có trong dữ liệu");
    expect(find(calls, "POST /import/objects")).toHaveLength(0);
    fireEvent.click(screen.getByRole("button", { name: "Nhập 4 dòng" }));
    expect(await screen.findByText(/Dòng 4: thiếu tên/)).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Nhập 4 dòng" }));
    expect(await screen.findByText("Đã nhập 4 dòng.")).toBeTruthy();
    expect(screen.queryByRole("region", { name: "Xem trước tệp Excel" })).toBeNull();
  });
  const merge = async (rows: object[]) => {
    const calls = mockApi({ ...BASE, "GET /reports/partner-balances": (_: unknown, u: URL) => ({ rows: u.searchParams.get("account") === "331" ? rows : [] }), "POST /objects/NCC2/merge": { from_code: "NCC2", into_code: "NCC1", moved: 1, vouchers: ["PKT1"] } });
    renderApp(<><MergeDialog kind="object" from={{ code: "NCC2", name: "B" }} candidates={[{ code: "NCC1", name: "Công ty Bình Minh" }]} onClose={() => undefined} onDone={() => undefined} /><AskHost /></>);
    await waitFor(() => expect(find(calls, "GET /accounts")).toHaveLength(1));
    const u = userEvent.setup();
    await u.type(screen.getByPlaceholderText("Chọn đối tượng giữ lại"), "NCC1"); await u.tab();
    await u.type(screen.getByPlaceholderText("Ví dụ: trùng mã"), "trùng");
    await u.click(screen.getByRole("button", { name: "Xem trước" }));
    await screen.findByRole("region", { name: "Xem trước khi gộp" });
    return { calls, u };
  };
  const bal = (x: object) => ({ object_code: "NCC2", object_name: "B", opening_debit: 0, opening_credit: 48500000, debit: 0, credit: 0, closing_debit: 0, closing_credit: 48500000, ...x });
  it("gộp đối tượng: thấy số dư sẽ chuyển rồi mới gộp; đổi lại thông tin thì xem trước lại", async () => {
    const { calls, u } = await merge([bal({})]);
    expect(screen.getByText("48.500.000")).toBeTruthy();
    expect(screen.getByText("Dư Có")).toBeTruthy();
    const real = () => find(calls, "POST /objects/NCC2/merge").filter((c) => !(c.body as { preview?: boolean }).preview);
    expect(real()).toHaveLength(0);
    await u.keyboard("{Escape}");
    await u.click(await screen.findByRole("button", { name: "Thôi" }));
    await u.click(screen.getByRole("button", { name: "Gộp NCC2 vào NCC1" }));
    await waitFor(() => expect(real()).toHaveLength(1));
    expect(await screen.findByText(/bằng chứng từ PKT1/)).toBeTruthy();
  });
  it("gộp đối tượng còn phát sinh sau ngày gộp: nói rõ và không cho gộp", async () => {
    await merge([bal({ debit: 5 })]);
    expect(screen.getByText(/còn phát sinh sau ngày/)).toBeTruthy();
    expect((screen.getByRole("button", { name: "Gộp NCC2 vào NCC1" }) as HTMLButtonElement).disabled).toBe(true);
  });
});
