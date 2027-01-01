import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { WRITTEN } from "../src/api";
import { AskHost } from "../src/components/Ask";
import type { InboxRow } from "../src/modules/Inbox";
import { InvoiceViewDialog, type TvanInfo } from "../src/modules/InvoiceView";
import { setSkin } from "../src/skin";
import { mockApi } from "./helpers";

const row = { direction: "purchase", source: "gdt", portal: "standard", seller_tax_code: "0202", form_no: "1", series: "C26TAA", number: "12", issue_date: "2026-11-10",
  party_name: "Công ty A", party_tax_code: "0202", net_amount: 100, vat_amount: 10, gross_amount: 110, gdt_status: "5", voucher_no: null, detail: { nbmst: "0202", hdhhdvu: [{ ten: "Bút" }] } } as unknown as InboxRow;
const info = (x: Partial<TvanInfo>): TvanInfo => ({ name: "MISA meInvoice", tax_code: "0101243150", pdf: true, captcha: false, lookup_code: "N6F3", page: "https://www.meinvoice.vn/tra-cuu/", link: "", need: "Mã tra cứu.", others: [], why: "", ...x });
const needsCode = (x: Partial<TvanInfo>) => (b: { lookup_code?: string }) => info({ ...x, lookup_code: b.lookup_code ?? "", why: b.lookup_code ? "" : "no_code", others: b.lookup_code ? [] : x.others ?? [] });
const made: Blob[] = []; const freed: string[] = [];
const value = (label: string) => (screen.getByLabelText(label) as HTMLInputElement).value;
const selected = (name: string) => screen.getByRole("tab", { name }).getAttribute("aria-selected");

beforeEach(() => {
  made.length = 0; freed.length = 0;
  URL.createObjectURL = vi.fn((b: Blob) => { made.push(b); return `blob:vab/${made.length}`; }) as typeof URL.createObjectURL;
  URL.revokeObjectURL = vi.fn((u: string) => { freed.push(u); });
});
afterEach(cleanup);

describe("bản gốc của nhà cung cấp", () => {
  it("tải được thì hiện ngay, lưu được, đổi sang bản VAB dựng được, đóng thì bỏ tệp", async () => {
    const calls = mockApi({ "POST /gdt/tvan/info": info({ xml: "<HDon/>" }), "POST /gdt/tvan/pdf": { __headers: { "x-vab-match": "seller,series,number" }, gia: "pdf" } });
    let written = 0; const on = () => { written++; }; window.addEventListener(WRITTEN, on);
    const { unmount } = render(<InvoiceViewDialog row={row} onClose={() => undefined} />);
    const f = await screen.findByTitle("Bản gốc của nhà cung cấp");
    expect(f.getAttribute("src")).toBe("blob:vab/1");
    expect(made[0].type).toBe("application/pdf");
    expect(selected("Bản gốc")).toBe("true");
    expect(screen.getByText("Đã khớp với hóa đơn đang xem: người bán, ký hiệu và số hóa đơn.")).toBeTruthy();
    expect(screen.getByText("Bản gốc do MISA meInvoice phát hành. VAB không lưu tệp này.")).toBeTruthy();
    const save = screen.getByRole("link", { name: "Lưu PDF" });
    expect([save.getAttribute("href"), save.getAttribute("download")]).toEqual(["blob:vab/1", "0202_C26TAA_12.pdf"]);
    expect(screen.getByRole("link", { name: "Mở thẻ riêng" }).getAttribute("href")).toBe("blob:vab/1");
    expect(calls.map((c) => c.key)).toEqual(["POST /gdt/tvan/info", "POST /gdt/tvan/pdf"]);
    expect(calls[0].body.read_xml).toBe(true);
    expect(calls[1].body.invoice).toMatchObject({ seller_tax_code: "0202", series: "C26TAA", number: "12", detail: { nbmst: "0202" }, xml: "<HDon/>" });
    await userEvent.setup().click(screen.getByRole("tab", { name: "Bản VAB dựng" }));
    expect(screen.getByTitle("Bản thể hiện hóa đơn").getAttribute("srcdoc")).toContain("Bút");
    expect(screen.queryByRole("link", { name: "Lưu PDF" })).toBeNull();
    unmount();
    expect(freed).toEqual(["blob:vab/1"]);
    expect(written).toBe(0);
    window.removeEventListener(WRITTEN, on);
  });

  it("chỉ khớp được một phần hoặc không trường nào thì báo vàng, không báo là đã khớp", async () => {
    mockApi({ "POST /gdt/tvan/info": info({}), "POST /gdt/tvan/pdf": { __headers: { "x-vab-match": "number" }, gia: 1 } });
    const { unmount } = render(<InvoiceViewDialog row={row} onClose={() => undefined} />);
    await screen.findByTitle("Bản gốc của nhà cung cấp");
    expect(screen.getByText(/^Đã khớp: số hóa đơn\. Chưa đối chiếu được: người bán, ký hiệu/)).toBeTruthy();
    unmount();
    mockApi({ "POST /gdt/tvan/info": info({}), "POST /gdt/tvan/pdf": { gia: 1 } });
    render(<InvoiceViewDialog row={row} onClose={() => undefined} />);
    await screen.findByTitle("Bản gốc của nhà cung cấp");
    expect(screen.getByText(/VAB chưa đối chiếu được trường nào/)).toBeTruthy();
    expect(screen.queryByText(/Đã khớp với hóa đơn đang xem/)).toBeNull();
  });

  it("lỗi thì báo lý do, có mã tra cứu và trang tra cứu; Tải lại lấy được", async () => {
    let n = 0;
    mockApi({ "POST /gdt/tvan/info": info({}), "POST /gdt/tvan/pdf": () => (++n === 1 ? { __status: 409, code: "tvan_unavailable", message_vi: "MISA meInvoice không phản hồi kịp thời." } : { gia: 1 }) });
    render(<InvoiceViewDialog row={row} onClose={() => undefined} />);
    expect((await screen.findByRole("alert")).textContent).toBe("MISA meInvoice không phản hồi kịp thời.");
    expect(screen.getByText("Chưa lấy được bản gốc từ MISA meInvoice")).toBeTruthy();
    expect(value("Mã tra cứu")).toBe("N6F3");
    const a = screen.getByRole("link", { name: "Mở trang tra cứu của MISA meInvoice" });
    expect([a.getAttribute("href"), a.getAttribute("rel")]).toEqual(["https://www.meinvoice.vn/tra-cuu/", "noopener noreferrer"]);
    fireEvent.click(screen.getByRole("button", { name: "Tải lại" }));
    expect(await screen.findByTitle("Bản gốc của nhà cung cấp")).toBeTruthy();
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it("nhà cung cấp VAB chưa tải được: nói lý do, chỉ kê đúng các ô trang đó đòi, địa chỉ người bán ghi chỉ để đọc; không gọi tải", async () => {
    const calls = mockApi({ "POST /gdt/tvan/info": info({ name: "FPT eInvoice", pdf: false, why: "google", page: "https://tracuuhoadon.fpt.com.vn/search.html", need: "Mã số thuế người bán và mã tra cứu; trang tự xác nhận qua Google.", lookup_code: "FK1", link: "https://nguoi-ban.example/tra" }) });
    render(<InvoiceViewDialog row={row} onClose={() => undefined} />);
    expect(await screen.findByText("Trang của FPT eInvoice dùng xác nhận của Google, chỉ làm được trên trình duyệt.")).toBeTruthy();
    expect(selected("Bản gốc")).toBe("true");
    expect([value("Mã số thuế người bán"), value("Mã tra cứu")]).toEqual(["0202", "FK1"]);
    expect([screen.queryByLabelText("Ký hiệu hóa đơn"), screen.queryByLabelText("Số hóa đơn")]).toEqual([null, null]);
    expect(screen.queryByText(/đã điền sẵn/)).toBeNull();
    const u = userEvent.setup();
    await u.click(screen.getByRole("button", { name: "Chép Mã số thuế người bán" }));
    expect(await screen.findByText("Đã chép")).toBeTruthy();
    expect(await navigator.clipboard.readText()).toBe("0202");
    expect(screen.getByText("https://nguoi-ban.example/tra").closest("a")).toBeNull();
    expect(screen.getAllByRole("link").map((a) => a.getAttribute("href"))).toEqual(["https://tracuuhoadon.fpt.com.vn/search.html"]);
    expect(screen.queryByLabelText("Nhập mã tra cứu")).toBeNull();
    expect(calls.map((c) => c.key)).toEqual(["POST /gdt/tvan/info"]);
    await u.click(screen.getByRole("tab", { name: "Bản VAB dựng" }));
    expect(screen.getByTitle("Bản thể hiện hóa đơn")).toBeTruthy();
  });

  it.each([
    ["no_code", { name: "M-Invoice", lookup_code: "" }, /không ghi mã tra cứu trong dữ liệu hóa đơn gửi cơ quan thuế/],
    ["need_xml", { name: "M-Invoice", lookup_code: "" }, /Đăng nhập Cổng thuế để VAB tìm tiếp trong tệp XML/],
    ["google", { name: "Nhà G" }, /xác nhận của Google/],
    ["cloudflare", { name: "Nhà C" }, /xác nhận của Cloudflare/],
    ["login", { name: "EVN", need: "Mở trang chăm sóc khách hàng của tổng công ty điện lực bán điện, đăng nhập bằng mã khách hàng.", page: "https://cskh.npc.com.vn/" }, /đăng nhập bằng mã khách hàng\./],
    ["not_built", { name: "Nhà N" }, /VAB chưa tải thẳng được từ Nhà N/],
    ["no_page", { name: "VNPAY Invoice", page: "", need: "" }, /chưa tìm được trang tra cứu công khai của VNPAY Invoice/],
    ["unknown", { name: "", tax_code: "", page: "", need: "", lookup_code: "" }, /không cho biết nhà cung cấp/],
  ] as const)("lý do %s: nói đúng lý do, không gọi tải, bản VAB dựng vẫn xem được", async (why, x, text) => {
    const calls = mockApi({ "POST /gdt/tvan/info": info({ pdf: false, why, ...x }) });
    render(<InvoiceViewDialog row={row} onClose={() => undefined} />);
    expect((await screen.findAllByText(text)).length).toBeGreaterThan(0);
    expect(calls.map((c) => c.key)).toEqual(["POST /gdt/tvan/info"]);
    expect(screen.getByRole("tab", { name: "Bản VAB dựng" })).toBeTruthy();
    if (why === "login") expect(screen.queryByRole("textbox")).toBeNull();
    if (why === "unknown") expect(screen.queryByLabelText("Nhập mã tra cứu")).toBeNull();
  });

  it.each(["classic", "modern"] as const)("gõ mã rồi đóng: hộp chỉ để xem nên đóng ngay, không hỏi chưa cất (%s)", async (skin) => {
    await setSkin(skin);
    mockApi({ "POST /gdt/tvan/info": needsCode({ name: "VNPAY Invoice", pdf: false }) });
    const onClose = vi.fn();
    render(<><AskHost /><InvoiceViewDialog row={row} onClose={onClose} /></>);
    fireEvent.change(await screen.findByLabelText("Nhập mã tra cứu"), { target: { value: "AB" } });
    fireEvent.click(screen.getByRole("tab", { name: "Bản VAB dựng" }));
    fireEvent.click(screen.getAllByRole("button", { name: "Đóng" }).at(-1)!);
    await waitFor(() => expect(onClose).toHaveBeenCalledTimes(1));
    expect(screen.queryByText("Đóng mà chưa cất?")).toBeNull();
    await setSkin("classic");
  });

  it("trang FPT đã điền sẵn hai ô thì nói chỉ còn bước xác nhận", async () => {
    mockApi({ "POST /gdt/tvan/info": info({ name: "FPT eInvoice", pdf: false, why: "google", page: "https://tracuuhoadon.fpt.com.vn/search.html?mst=0202&sec=FK1", lookup_code: "FK1" }) });
    render(<InvoiceViewDialog row={row} onClose={() => undefined} />);
    expect(await screen.findByText(/đã điền sẵn mã số thuế và mã tra cứu/)).toBeTruthy();
  });

  it("thiếu mã: nói rõ, kê các ô khác để nhận ra, lời nhắn nhờ người bán, ba trường nhận diện; gõ mã thì dùng mã đó", async () => {
    const calls = mockApi({ "POST /gdt/tvan/info": (b: { lookup_code?: string }) => info({ name: "VNPAY Invoice", pdf: false, page: "", need: "", lookup_code: b.lookup_code ?? "", why: b.lookup_code ? "no_page" : "no_code", others: b.lookup_code ? [] : [["Ghi chú 1", "AB99"]] }) });
    render(<InvoiceViewDialog row={row} onClose={() => undefined} />);
    expect(await screen.findByText("VAB không nhận ra mã tra cứu trên hóa đơn này.")).toBeTruthy();
    expect(value("Ghi chú 1")).toBe("AB99");
    expect(screen.getByRole("button", { name: "Dùng Ghi chú 1 làm mã tra cứu" })).toBeTruthy();
    expect([value("Mã số thuế người bán"), value("Ký hiệu hóa đơn"), value("Số hóa đơn")]).toEqual(["0202", "C26TAA", "12"]);
    expect(screen.queryByRole("link")).toBeNull();
    const u = userEvent.setup();
    await u.click(screen.getByRole("button", { name: "Chép lời nhắn" }));
    expect(await screen.findByText("Đã chép")).toBeTruthy();
    expect(await navigator.clipboard.readText()).toBe("Nhờ công ty gửi giúp bản PDF hoặc mã tra cứu của hóa đơn ký hiệu C26TAA, số 12. Cảm ơn.");
    expect(screen.queryByRole("button", { name: "Xem bản gốc" })).toBeNull();
    await u.type(screen.getByLabelText("Nhập mã tra cứu"), " X9 ");
    await u.click(screen.getByRole("button", { name: "Dùng mã này" }));
    expect(await screen.findByText(/chưa tìm được trang tra cứu công khai của VNPAY Invoice/)).toBeTruthy();
    expect(value("Mã tra cứu")).toBe("X9");
    expect(calls.map((c) => c.body.lookup_code)).toEqual([undefined, "X9"]);
  });

  it("hóa đơn không ghi mã, VAB xem được nhà đó: chọn ô có sẵn; lỗi thì nhập mã khác, gõ lại đúng mã cũ cũng tải lại", async () => {
    const calls = mockApi({ "POST /gdt/tvan/info": needsCode({ name: "Bkav eHoadon", others: [["Số bảo mật nội bộ", "LA1"]] }),
      "POST /gdt/tvan/pdf": (b: { lookup_code?: string }) => (b.lookup_code === "DUNG9" ? { gia: 1 } : { __status: 409, code: "tvan_not_found", message_vi: "Không tìm thấy." }) });
    const u = userEvent.setup();
    render(<InvoiceViewDialog row={row} onClose={() => undefined} />);
    await u.click(await screen.findByRole("button", { name: "Dùng Số bảo mật nội bộ làm mã tra cứu" }));
    expect(await screen.findByText("Không tìm thấy.")).toBeTruthy();
    expect(value("Mã tra cứu")).toBe("LA1");
    const pdf = () => calls.filter((c) => c.key.endsWith("/pdf")).map((c) => [c.body.lookup_code, c.body.replace_code]);
    expect(screen.queryByText(/mã tra cứu trong dữ liệu hóa đơn/)).toBeNull();
    await u.click(screen.getByRole("button", { name: "Nhập mã khác" }));
    await u.type(screen.getByLabelText("Mã tra cứu khác"), "LA1{Enter}");
    expect(await screen.findByText("Không tìm thấy.")).toBeTruthy();
    expect(pdf()).toEqual([["LA1", undefined], ["LA1", true]]);
    await u.click(screen.getByRole("button", { name: "Nhập mã khác" }));
    await u.type(screen.getByLabelText("Mã tra cứu khác"), " DUNG9 {Enter}");
    expect(await screen.findByTitle("Bản gốc của nhà cung cấp")).toBeTruthy();
    expect(pdf()).toEqual([["LA1", undefined], ["LA1", true], ["DUNG9", true]]);
  });

  it("mã trên dữ liệu không ra đúng tệp: nhập mã khác thì lõi được báo thay mã", async () => {
    const calls = mockApi({ "POST /gdt/tvan/info": (b: { lookup_code?: string }) => info({ lookup_code: b.lookup_code ?? "N6F3" }),
      "POST /gdt/tvan/pdf": (b: { lookup_code?: string }) => (b.lookup_code === "M2" ? { gia: 1 } : { __status: 409, code: "tvan_not_found", message_vi: "Không tìm thấy." }) });
    const u = userEvent.setup();
    render(<InvoiceViewDialog row={row} onClose={() => undefined} />);
    await u.click(await screen.findByRole("button", { name: "Nhập mã khác" }));
    await u.type(screen.getByLabelText("Mã tra cứu khác"), "M2{Enter}");
    expect(await screen.findByTitle("Bản gốc của nhà cung cấp")).toBeTruthy();
    expect(calls.map((c) => [c.key.split("/").at(-1), c.body.lookup_code, c.body.replace_code])).toEqual([
      ["info", undefined, undefined], ["pdf", undefined, undefined], ["info", "M2", true], ["pdf", "M2", true]]);
  });

  it("nhà cần mã xác nhận mà hóa đơn không ghi mã: nhập mã tra cứu xong mới có ảnh, gửi kèm cả hai", async () => {
    const calls = mockApi({ "POST /gdt/tvan/info": needsCode({ name: "CyberBill", captcha: true }), "POST /gdt/tvan/pdf": { gia: 1 },
      "POST /gdt/tvan/captcha": { ready: false, id: "C1", kind: "text", image: "data:image/png;base64,C", piece: "", width: 0, height: 0, piece_width: 0, piece_y: 0 } });
    const u = userEvent.setup();
    render(<InvoiceViewDialog row={row} onClose={() => undefined} />);
    await u.type(await screen.findByLabelText("Nhập mã tra cứu"), "BM7");
    expect(calls.filter((c) => c.key.endsWith("/captcha")).length).toBe(0);
    await u.click(screen.getByRole("button", { name: "Xem bản gốc" }));
    await u.type(await screen.findByLabelText("Mã xác nhận"), "x1{Enter}");
    expect(await screen.findByTitle("Bản gốc của nhà cung cấp")).toBeTruthy();
    expect(calls.at(-1)!.body).toMatchObject({ lookup_code: "BM7", captcha: { id: "C1", answer: "x1" } });
  });

  it("lõi báo thiếu mã lúc tải thì sang màn hình nhập mã, kèm câu của lõi", async () => {
    mockApi({ "POST /gdt/tvan/info": info({ lookup_code: "" }), "POST /gdt/tvan/pdf": { __status: 409, code: "tvan_no_code", message_vi: "Không có mã." } });
    render(<InvoiceViewDialog row={row} onClose={() => undefined} />);
    expect((await screen.findByRole("alert")).textContent).toBe("Không có mã.");
    expect(screen.getByLabelText("Nhập mã tra cứu")).toBeTruthy();
  });

  const vnpt = info({ name: "VNPT Invoice", captcha: true, lookup_code: "FK1" });
  const anh = (id: string, x = {}) => ({ ready: false, id, kind: "text", image: `data:image/png;base64,${id}`, piece: "", width: 0, height: 0, piece_width: 0, piece_y: 0, ...x });

  it("cần mã xác nhận: gõ sai thì báo và có ảnh mới, gõ đúng thì hiện bản gốc; mã tra cứu luôn thấy", async () => {
    let n = 0, release!: () => void;
    const fresh = new Promise<void>((r) => { release = r; });
    const calls = mockApi({ "POST /gdt/tvan/info": vnpt, "POST /gdt/tvan/captcha": async () => { const k = ++n; if (k === 2) await fresh; return anh(`A${k}`); },
      "POST /gdt/tvan/pdf": (b: { captcha: { answer: string } }) => (b.captcha.answer === "dung1" ? { gia: 1 } : { __status: 409, code: "tvan_captcha_wrong", message_vi: "VNPT Invoice không nhận mã xác nhận vừa nhập. Nhập lại theo ảnh mới." }) });
    const u = userEvent.setup();
    render(<InvoiceViewDialog row={row} onClose={() => undefined} />);
    const o = await screen.findByLabelText("Mã xác nhận");
    expect(document.activeElement).toBe(o);
    expect(screen.getByAltText("Ảnh mã xác nhận").getAttribute("src")).toBe("data:image/png;base64,A1");
    expect(value("Mã tra cứu")).toBe("FK1");
    await u.click(screen.getByRole("button", { name: "Xem bản gốc" }));
    expect(screen.getByRole("alert").textContent).toBe("Nhập mã xác nhận.");
    await u.type(o, "sai{Enter}");
    expect((await screen.findByRole("alert")).textContent).toMatch(/không nhận mã xác nhận/);
    release();
    const o2 = await screen.findByLabelText("Mã xác nhận");
    expect((o2 as HTMLInputElement).value).toBe("");
    expect(document.activeElement).toBe(o2);
    expect(screen.getByAltText("Ảnh mã xác nhận").getAttribute("src")).toBe("data:image/png;base64,A2");
    expect(screen.getByRole("alert").textContent).toMatch(/không nhận mã xác nhận/);
    await u.click(screen.getByRole("button", { name: "Đổi ảnh khác" }));
    expect((await screen.findByAltText("Ảnh mã xác nhận")).getAttribute("src")).toBe("data:image/png;base64,A3");
    expect(screen.queryByRole("alert")).toBeNull();
    await u.type(screen.getByLabelText("Mã xác nhận"), " dung1 {Enter}");
    expect(await screen.findByTitle("Bản gốc của nhà cung cấp")).toBeTruthy();
    expect(screen.queryByLabelText("Mã xác nhận")).toBeNull();
    expect(calls.filter((c) => c.key.endsWith("/pdf")).map((c) => c.body.captcha)).toEqual([{ id: "A1", answer: "sai" }, { id: "A3", answer: "dung1" }]);
  });

  it("gõ đúng mã xác nhận mà tệp là hóa đơn khác: màn hình lỗi, không nói thiếu mã, Tải lại về lại ảnh mã", async () => {
    const calls = mockApi({ "POST /gdt/tvan/info": vnpt, "POST /gdt/tvan/captcha": anh("A"),
      "POST /gdt/tvan/pdf": { __status: 409, code: "tvan_mismatch", message_vi: "Tệp VNPT Invoice trả về là hóa đơn khác: khác số hóa đơn." } });
    const u = userEvent.setup();
    render(<InvoiceViewDialog row={row} onClose={() => undefined} />);
    await u.type(await screen.findByLabelText("Mã xác nhận"), "x{Enter}");
    expect(await screen.findByText("Tệp của VNPT Invoice không phải hóa đơn này")).toBeTruthy();
    expect(screen.getByRole("alert").textContent).toMatch(/khác số hóa đơn/);
    expect(screen.getByRole("button", { name: "Nhập mã khác" })).toBeTruthy();
    expect(screen.queryByTitle("Bản gốc của nhà cung cấp")).toBeNull();
    await u.click(screen.getByRole("button", { name: "Tải lại" }));
    expect(await screen.findByLabelText("Mã xác nhận")).toBeTruthy();
    const asked = () => calls.filter((c) => c.key.endsWith("/captcha")).map((c) => [c.body.lookup_code, c.body.replace_code]);
    expect(asked().length).toBe(2);
    await u.type(screen.getByLabelText("Mã xác nhận"), "y{Enter}");
    await u.click(await screen.findByRole("button", { name: "Nhập mã khác" }));
    await u.type(screen.getByLabelText("Mã tra cứu khác"), "FK2{Enter}");
    await u.type(await screen.findByLabelText("Mã xác nhận"), "z{Enter}");
    expect(await screen.findByText("Tệp của VNPT Invoice không phải hóa đơn này")).toBeTruthy();
    expect(asked()).toEqual([[undefined, undefined], [undefined, undefined], ["FK2", true]]);
    const last = calls.filter((c) => c.key.endsWith("/pdf")).at(-1)!.body;
    expect([last.lookup_code, last.replace_code, last.captcha.answer]).toEqual(["FK2", true, "z"]);
  });

  it("Viettel: kéo mảnh ghép, gửi vị trí theo điểm ảnh gốc; lần sau còn hiệu lực thì tải luôn", async () => {
    let ready = false;
    const calls = mockApi({ "POST /gdt/tvan/info": { ...vnpt, name: "Viettel vInvoice" }, "POST /gdt/tvan/pdf": { gia: 1 },
      "POST /gdt/tvan/captcha": () => anh("V1", ready ? { ready: true, id: "" } : { kind: "slider", piece: "data:image/png;base64,M", width: 300, height: 150, piece_width: 50, piece_y: 45 }) });
    const { unmount } = render(<InvoiceViewDialog row={row} onClose={() => undefined} />);
    const t = await screen.findByRole("slider");
    expect(t.getAttribute("max")).toBe("250");
    fireEvent.change(t, { target: { value: "120" } });
    const m = screen.getByAltText("Mảnh ghép");
    expect([m.style.left, m.style.top]).toEqual(["40%", "30%"]);
    fireEvent.click(screen.getByRole("button", { name: "Xem bản gốc" }));
    await screen.findByTitle("Bản gốc của nhà cung cấp");
    expect(calls.at(-1)!.body.captcha).toEqual({ id: "V1", answer: "120" });
    unmount(); ready = true;
    render(<InvoiceViewDialog row={row} onClose={() => undefined} />);
    await screen.findByTitle("Bản gốc của nhà cung cấp");
    expect(calls.at(-1)!.body.captcha).toBeUndefined();
  });

  it("chọn bản VAB dựng thì hóa đơn sau của nhà cần mã mở sẵn bản đó, chưa lấy ảnh; lấy ảnh lỗi thì báo và lấy lại được", async () => {
    let n = 0;
    const calls = mockApi({ "POST /gdt/tvan/info": vnpt, "POST /gdt/tvan/captcha": () => (++n === 2 ? { __status: 409, code: "tvan_unavailable", message_vi: "VNPT Invoice không phản hồi kịp thời." } : anh("A")) });
    const u = userEvent.setup();
    const { unmount } = render(<InvoiceViewDialog row={row} onClose={() => undefined} />);
    await screen.findByLabelText("Mã xác nhận");
    await u.click(screen.getByRole("tab", { name: "Bản VAB dựng" }));
    unmount();
    render(<InvoiceViewDialog row={row} onClose={() => undefined} />);
    expect(await screen.findByTitle("Bản thể hiện hóa đơn")).toBeTruthy();
    expect(selected("Bản VAB dựng")).toBe("true");
    expect(calls.filter((c) => c.key.endsWith("/captcha")).length).toBe(1);
    await u.click(screen.getByRole("tab", { name: "Bản gốc" }));
    expect((await screen.findByRole("alert")).textContent).toBe("VNPT Invoice không phản hồi kịp thời.");
    await u.click(screen.getByRole("button", { name: "Lấy mã xác nhận" }));
    expect(await screen.findByLabelText("Mã xác nhận")).toBeTruthy();
  });

  it("đang chọn bản gốc mà nhập mã tra cứu xong thì không tự nhảy sang bản VAB dựng", async () => {
    mockApi({ "POST /gdt/tvan/info": needsCode({ name: "CyberBill", captcha: true }), "POST /gdt/tvan/captcha": anh("A") });
    const u = userEvent.setup();
    const first = render(<InvoiceViewDialog row={row} onClose={() => undefined} />);
    await u.type(await screen.findByLabelText("Nhập mã tra cứu"), "BM7{Enter}");
    await screen.findByLabelText("Mã xác nhận");
    await u.click(screen.getByRole("tab", { name: "Bản VAB dựng" }));
    first.unmount();
    render(<InvoiceViewDialog row={{ ...row, number: "13" }} onClose={() => undefined} />);
    await u.type(await screen.findByLabelText("Nhập mã tra cứu"), "BM8{Enter}");
    expect(await screen.findByLabelText("Mã xác nhận")).toBeTruthy();
    expect(selected("Bản gốc")).toBe("true");
    await u.click(screen.getByRole("tab", { name: "Bản gốc" }));
  });

  it("đổi hóa đơn thì lấy lại ảnh mã xác nhận của hóa đơn mới, không giữ ảnh hoặc chữ cũ", async () => {
    const calls = mockApi({ "POST /gdt/tvan/info": vnpt,
      "POST /gdt/tvan/captcha": (b: { invoice: { number: string } }) => anh(`A${b.invoice.number}`) });
    const u = userEvent.setup();
    const { rerender } = render(<InvoiceViewDialog row={row} onClose={() => undefined} />);
    expect((await screen.findByAltText("Ảnh mã xác nhận")).getAttribute("src")).toBe("data:image/png;base64,A12");
    await u.type(screen.getByLabelText("Mã xác nhận"), "cu");
    rerender(<InvoiceViewDialog row={{ ...row, number: "13" }} onClose={() => undefined} />);
    expect((await screen.findByAltText("Ảnh mã xác nhận")).getAttribute("src")).toBe("data:image/png;base64,A13");
    expect((screen.getByLabelText("Mã xác nhận") as HTMLInputElement).value).toBe("");
    const asked = calls.filter((c) => c.key === "POST /gdt/tvan/captcha").map((c) => (c.body.invoice as { number: string }).number);
    expect(asked).toEqual(["12", "13"]);
  });

  it("mã sai mà nhà cung cấp còn hạn xác nhận thì tự tải tiếp bản gốc, không dừng ở lỗi cũ", async () => {
    let ask = 0;
    const calls = mockApi({ "POST /gdt/tvan/info": vnpt,
      "POST /gdt/tvan/captcha": () => (++ask === 1 ? anh("A1") : { ...anh(""), ready: true, id: "" }),
      "POST /gdt/tvan/pdf": (b: { captcha?: unknown }) => (b.captcha ? { __status: 409, code: "tvan_captcha_wrong", message_vi: "Mã xác nhận sai." } : { gia: 1 }) });
    const u = userEvent.setup();
    render(<InvoiceViewDialog row={row} onClose={() => undefined} />);
    await u.type(await screen.findByLabelText("Mã xác nhận"), "sai{Enter}");
    expect(await screen.findByTitle("Bản gốc của nhà cung cấp")).toBeTruthy();
    const pdf = calls.filter((c) => c.key === "POST /gdt/tvan/pdf");
    expect(pdf.map((c) => c.body.captcha)).toEqual([{ id: "A1", answer: "sai" }, undefined]);
    expect(calls.filter((c) => c.key === "POST /gdt/tvan/captcha").length).toBe(2);
  });

  it("thử lại mà nhà cung cấp báo còn hạn nhưng vẫn lỗi thì báo rõ, không lặp vô hạn, cho bấm tiếp", async () => {
    let ask = 0;
    const calls = mockApi({ "POST /gdt/tvan/info": vnpt,
      "POST /gdt/tvan/captcha": () => (++ask === 1 ? anh("A1") : { ...anh(""), ready: true, id: "" }),
      "POST /gdt/tvan/pdf": (b: { captcha?: unknown }) => (b.captcha ? { __status: 409, code: "tvan_captcha_wrong", message_vi: "Mã xác nhận sai." } : { __status: 409, code: "tvan_captcha_needed", message_vi: "Cần mã xác nhận mới." }) });
    const u = userEvent.setup();
    render(<InvoiceViewDialog row={row} onClose={() => undefined} />);
    await u.type(await screen.findByLabelText("Mã xác nhận"), "sai{Enter}");
    expect((await screen.findByRole("alert")).textContent).toBe("Cần mã xác nhận mới.");
    expect(calls.filter((c) => c.key === "POST /gdt/tvan/pdf").length).toBe(2);
    expect(calls.filter((c) => c.key === "POST /gdt/tvan/captcha").length).toBe(2);
    expect(screen.getByRole("button", { name: "Lấy mã xác nhận" })).toBeTruthy();
  });

  it("lõi cũ chưa có đường này: mở sẵn bản VAB dựng như trước; thẻ bản gốc báo lỗi và cho tải lại", async () => {
    mockApi({});
    render(<InvoiceViewDialog row={row} onClose={() => undefined} note="Cho phép cửa sổ bật lên với trang này." />);
    expect(await screen.findByTitle("Bản thể hiện hóa đơn")).toBeTruthy();
    expect(selected("Bản VAB dựng")).toBe("true");
    expect(screen.getByText("Cho phép cửa sổ bật lên với trang này.")).toBeTruthy();
    fireEvent.click(screen.getByRole("tab", { name: "Bản gốc" }));
    expect(screen.getByRole("alert").textContent).toBe("Không có POST /gdt/tvan/info");
    expect(screen.getByRole("button", { name: "Tải lại" })).toBeTruthy();
  });
});
