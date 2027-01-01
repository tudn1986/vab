import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { App } from "../src/App";
import { setToken } from "../src/api";
import { clearHeld } from "../src/inboxheld";
import { askInvoice, keptCount, openInvoiceWindow, setActiveData, type InvState } from "../src/invwin";
import { InboxView, type InboxRow } from "../src/modules/Inbox";
import { fieldsOf, reasonLines } from "../src/modules/InvoiceScreens";
import type { TvanInfo } from "../src/modules/InvoiceView";
import { openPdfWindow, pdfHash, provideSession, readPdfHash, rememberPdfBox } from "../src/session";
import { CATALOG, mockApi, renderApp } from "./helpers";

const row = { direction: "purchase", source: "gdt", portal: "standard", seller_tax_code: "0202", form_no: "1", series: "C26TAA", number: "12", issue_date: "2026-11-10",
  party_name: "Công ty A", party_tax_code: "0202", net_amount: 100, vat_amount: 10, gross_amount: 110, gdt_status: "5", voucher_no: null, detail: { nbmst: "0202", hdhhdvu: [{ ten: "Bút" }] } } as unknown as InboxRow;
const info = { name: "MISA meInvoice", tax_code: "0101243150", pdf: true, captcha: false, lookup_code: "N6F3", page: "", link: "", need: "Mã tra cứu.", others: [], why: "" };
const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));
const fakeWindow = () => ({ closed: false, focus: () => undefined }) as unknown as Window;
const freed: string[] = [];
let made = 0;

beforeEach(() => {
  freed.length = 0; made = 0;
  URL.createObjectURL = vi.fn(() => `blob:vab/${++made}`) as typeof URL.createObjectURL;
  URL.revokeObjectURL = vi.fn((u: string) => { freed.push(u); });
});
afterEach(() => { cleanup(); vi.restoreAllMocks(); setActiveData(""); provideSession(null, null); setToken(null); clearHeld(); location.hash = ""; localStorage.removeItem("vab.pdfwin"); });

function vabWindow(states: Record<string, InvState>, data = "d1") {
  const session = new BroadcastChannel("vab-session");
  const invoice = new BroadcastChannel("vab-invoice");
  session.onmessage = (e: MessageEvent) => { const m = e.data; if (m?.t === "ask" && (!m.data || m.data === data)) session.postMessage({ t: "give", to: m.id, token: `${data}~t`, data }); };
  invoice.onmessage = (e: MessageEvent) => { const m = e.data; if (m?.t === "inv-ask" && m.data === data && states[m.key]) invoice.postMessage({ t: "inv-give", to: m.id, data, key: m.key, state: states[m.key] }); };
  return { session, invoice, close: () => { session.close(); invoice.close(); } };
}

describe("các ô cần chép sang trang tra cứu", () => {
  const m = { seller: { tax: "0202" }, series: "C26TAA", number: "12" } as Parameters<typeof fieldsOf>[1];
  const CODE = "MA1", MST = "0202";
  it.each<[string, [string, string][]]>([
    ["Mã tra cứu.", [["Mã tra cứu", CODE]]],
    ["Mã tra cứu và mã xác nhận theo ảnh.", [["Mã tra cứu", CODE]]],
    ["Mã số thuế người bán, mã số bí mật và mã xác nhận theo ảnh.", [["Mã số thuế người bán", MST], ["Mã số bí mật", CODE]]],
    ["Mã tra cứu, rồi tích xác nhận \"Tôi không phải người máy\" của Google.", [["Mã tra cứu", CODE]]],
    ["Mã số thuế người bán và mã tra cứu.", [["Mã số thuế người bán", MST], ["Mã tra cứu", CODE]]],
    ["Mã tra cứu và mã công ty (mã số thuế người bán).", [["Mã tra cứu", CODE], ["Mã công ty (mã số thuế người bán)", MST]]],
    ["Mã số thuế người bán, mã số bí mật, rồi kéo mảnh ghép.", [["Mã số thuế người bán", MST], ["Mã số bí mật", CODE]]],
    ["Mã số thuế người bán và số bảo mật; trang tự xác nhận qua Google.", [["Mã số thuế người bán", MST], ["Số bảo mật", CODE]]],
    ["Mã số thuế người bán và mã tra cứu; trang tự xác nhận qua Google.", [["Mã số thuế người bán", MST], ["Mã tra cứu", CODE]]],
    ["Mã số thuế người bán và mã nhận hóa đơn; trang tự xác nhận qua Google.", [["Mã số thuế người bán", MST], ["Mã nhận hóa đơn", CODE]]],
    ["Mã số thuế người bán và số bảo mật. Trang này không mã hóa đường truyền (http).", [["Mã số thuế người bán", MST], ["Số bảo mật", CODE]]],
    ["Mã xác minh hóa đơn và mã bảo mật theo ảnh.", [["Mã xác minh hóa đơn", CODE]]],
    ["Mã hóa đơn, rồi xác nhận của Cloudflare.", [["Mã hóa đơn", CODE]]],
    ["Mã nhận hóa đơn và mã xác nhận theo ảnh.", [["Mã nhận hóa đơn", CODE]]],
    ["Mã số thuế người bán và mã bảo mật.", [["Mã số thuế người bán", MST], ["Mã bảo mật", CODE]]],
    ["Mã tra cứu, hoặc mã vé và biển số xe.", [["Mã tra cứu", CODE]]],
    ["Mã số thuế người bán, mã tra cứu và mã xác nhận.", [["Mã số thuế người bán", MST], ["Mã tra cứu", CODE]]],
    ["Mã tra cứu, số hóa đơn, mã số thuế. Trang này không mã hóa đường truyền (http).", [["Mã tra cứu", CODE], ["Số hóa đơn", "12"], ["Mã số thuế", MST]]],
    ["Mở trang chăm sóc khách hàng của tổng công ty điện lực bán điện, đăng nhập bằng mã khách hàng.", []],
    ["", [["Mã số thuế người bán", MST], ["Ký hiệu hóa đơn", "C26TAA"], ["Số hóa đơn", "12"], ["Mã tra cứu", CODE]]],
  ])("%s", (need, want) => {
    expect(fieldsOf({ need, lookup_code: CODE }, m).map((f) => [f.label, f.value])).toEqual(want);
  });

  it("chưa có mã thì không kê ô mã; mã người dùng chọn thì dùng khi lõi chưa trả mã", () => {
    expect(fieldsOf({ need: "Mã tra cứu.", lookup_code: "" }, m)).toEqual([]);
    expect(fieldsOf({ need: "Mã tra cứu.", lookup_code: "" }, m, "GO1").map((f) => f.value)).toEqual(["GO1"]);
  });
});

describe("câu lý do", () => {
  const say = (why: TvanInfo["why"], others: [string, string][] = []) => reasonLines({ why, name: "Nhà X", others }).join(" ");
  it("mỗi mã lý do một câu riêng; VAB tải được thì không có câu nào; có ô khác thì không khẳng định là không có mã", () => {
    const all = ["no_code", "need_xml", "google", "cloudflare", "login", "not_built", "no_page", "unknown"];
    expect(new Set(all.map((w) => say(w))).size).toBe(all.length);
    expect(all.every((w) => say(w).length > 0)).toBe(true);
    expect([say(""), say(undefined)]).toEqual(["", ""]);
    expect(say("no_code", [["Ghi chú", "AB99"]])).toBe("VAB không nhận ra mã tra cứu trên hóa đơn này.");
  });
});

describe("cửa sổ VAB giữ hóa đơn cho cửa sổ PDF", () => {
  it("mở ngay cửa sổ; chỉ trả lời đúng bộ dữ liệu và đúng khóa; đẩy trạng thái mới; đăng xuất thì bỏ hết", async () => {
    const open = vi.spyOn(window, "open").mockReturnValue(fakeWindow());
    setActiveData("d1");
    const h = openInvoiceWindow({ kind: "loading" })!;
    expect(open.mock.calls[0][1]).toBe("vab-pdf-d1");
    expect(String(open.mock.calls[0][0])).toContain(`#/xem-hoa-don?d=d1&k=${h.key}`);
    const pdf = new BroadcastChannel("vab-invoice");
    const got: unknown[] = [];
    pdf.onmessage = (e: MessageEvent) => { got.push(e.data); };
    pdf.postMessage({ t: "inv-ask", id: "q1", data: "d2", key: h.key });
    pdf.postMessage({ t: "inv-ask", id: "q2", data: "d1", key: "la" });
    pdf.postMessage({ t: "inv-ask", id: "q3", data: "d1", key: h.key });
    await vi.waitFor(() => expect(got.length).toBeGreaterThan(0));
    await sleep(30);
    expect(got).toEqual([{ t: "inv-give", to: "q3", data: "d1", key: h.key, state: { kind: "loading" } }]);
    h.set({ kind: "ready", row });
    await vi.waitFor(() => expect(got.at(-1)).toEqual({ t: "inv-push", data: "d1", key: h.key, state: { kind: "ready", row } }));
    setActiveData("");
    expect(keptCount()).toBe(0);
    got.length = 0;
    h.set({ kind: "loading" });
    pdf.postMessage({ t: "inv-ask", id: "q4", data: "d1", key: h.key });
    await sleep(40);
    expect(got).toEqual([]);
    pdf.close();
  });

  it("chưa đăng nhập hoặc trình duyệt chặn cửa sổ thì không mở được và không giữ gì", () => {
    const open = vi.spyOn(window, "open").mockReturnValue(null);
    expect(openInvoiceWindow({ kind: "ready", row })).toBeNull();
    expect(open).not.toHaveBeenCalled();
    setActiveData("d1");
    expect(openInvoiceWindow({ kind: "ready", row })).toBeNull();
    expect(open).toHaveBeenCalledTimes(1);
    expect(keptCount()).toBe(0);
  });

  it("chỉ giữ 24 hóa đơn gần nhất; không ai giữ thì cửa sổ PDF được trả null", async () => {
    vi.spyOn(window, "open").mockReturnValue(fakeWindow());
    setActiveData("d1");
    for (let i = 0; i < 30; i++) openInvoiceWindow({ kind: "ready", row });
    expect(keptCount()).toBe(24);
    expect(await askInvoice("d1", "khong-co", 30)).toBeNull();
  });
});

describe("phiên trao theo bộ dữ liệu, cửa sổ PDF riêng", () => {
  it("cửa sổ đang đăng nhập chỉ trao phiên khi được hỏi đúng bộ dữ liệu của mình", async () => {
    provideSession(() => ({ token: "d1~t", data: "d1" }), () => undefined);
    const asker = new BroadcastChannel("vab-session");
    const got: string[] = [];
    asker.onmessage = (e: MessageEvent) => { if (e.data?.t === "give") got.push(e.data.to); };
    asker.postMessage({ t: "ask", id: "khac", data: "d2" });
    asker.postMessage({ t: "ask", id: "dung", data: "d1" });
    asker.postMessage({ t: "ask", id: "bat-ky", data: "" });
    await vi.waitFor(() => expect(got).toEqual(["dung", "bat-ky"]));
    await sleep(30);
    expect(got).toEqual(["dung", "bat-ky"]);
    asker.close();
  });

  it("tên cố định theo bộ dữ liệu, nhỏ nhất 480×600, nhớ cỡ và vị trí riêng; trình duyệt chặn thì trả null", () => {
    const open = vi.spyOn(window, "open").mockReturnValue(fakeWindow());
    expect(openPdfWindow("d/1", "k1")).not.toBeNull();
    expect(open.mock.calls[0][1]).toBe("vab-pdf-d_1");
    expect(open.mock.calls[0][2]).toBe("popup,width=900,height=820");
    expect(readPdfHash(pdfHash("d/1", "k1"))).toEqual({ data: "d/1", key: "k1" });
    expect(readPdfHash("#/v/PC/1")).toBeNull();
    localStorage.setItem("vab.pdfwin", JSON.stringify({ w: 200, h: 300, x: 40, y: 50 }));
    openPdfWindow("d1", "k2");
    expect(open.mock.calls[1][2]).toBe("popup,width=480,height=600,left=40,top=50");
    open.mockReturnValue(null);
    expect(openPdfWindow("d1", "k3")).toBeNull();
    const off = rememberPdfBox();
    window.dispatchEvent(new Event("beforeunload"));
    off();
    expect(JSON.parse(localStorage.getItem("vab.pdfwin")!)).toEqual({ w: window.outerWidth, h: window.outerHeight, x: window.screenX, y: window.screenY });
    expect(localStorage.getItem("vab.win")).toBeNull();
  });
});

describe("đường #/xem-hoa-don: chỉ cửa sổ xem PDF", () => {
  const title = () => screen.queryByTitle("Bản gốc của nhà cung cấp");

  it("nhận phiên và hóa đơn từ cửa sổ VAB, không dò đăng nhập; đăng xuất ở bộ dữ liệu khác bỏ qua, đúng bộ thì bỏ tệp", async () => {
    location.hash = "#/xem-hoa-don?d=d1&k=abc";
    const other = vabWindow({ abc: { kind: "ready", row } });
    const calls = mockApi({ "POST /gdt/tvan/info": info, "POST /gdt/tvan/pdf": { gia: 1 } });
    render(<App />);
    expect(await screen.findByTitle("Bản gốc của nhà cung cấp")).toBeTruthy();
    expect(screen.getByRole("heading", { name: "Hóa đơn C26TAA-12" })).toBeTruthy();
    expect(document.title).toBe("Hóa đơn C26TAA-12 · VAB");
    expect(calls.map((c) => c.key)).toEqual(["POST /gdt/tvan/info", "POST /gdt/tvan/pdf"]);
    expect(vi.mocked(fetch).mock.calls[0][1]?.headers).toMatchObject({ Authorization: "Bearer d1~t" });
    other.invoice.postMessage({ t: "inv-push", data: "d1", key: "abc", state: { kind: "ready", row } });
    await sleep(40);
    expect(calls.length).toBe(2);
    expect(freed).toEqual([]);
    other.session.postMessage({ t: "logout", data: "d2" });
    await sleep(40);
    expect(title()).not.toBeNull();
    other.session.postMessage({ t: "logout", data: "d1" });
    expect(await screen.findByText(/Đã đăng xuất ở cửa sổ VAB/)).toBeTruthy();
    expect(title()).toBeNull();
    expect(freed).toEqual(["blob:vab/1"]);
    other.close();
  });

  it("hết phiên thì bỏ tệp, Thử lại nhận lại phiên; bấm PDF hóa đơn khác thì cửa sổ đổi theo", async () => {
    location.hash = "#/xem-hoa-don?d=d1&k=k12";
    const other = vabWindow({ k12: { kind: "ready", row }, k13: { kind: "ready", row: { ...row, number: "13" } } });
    mockApi({ "POST /gdt/tvan/info": info, "POST /gdt/tvan/pdf": { gia: 1 } });
    render(<App />);
    await screen.findByTitle("Bản gốc của nhà cung cấp");
    other.session.postMessage({ t: "expired", data: "d1" });
    expect(await screen.findByText(/Phiên làm việc đã hết hạn/)).toBeTruthy();
    expect(title()).toBeNull();
    expect(freed).toEqual(["blob:vab/1"]);
    fireEvent.click(screen.getByRole("button", { name: "Thử lại" }));
    expect(await screen.findByTitle("Bản gốc của nhà cung cấp")).toBeTruthy();
    location.hash = "#/xem-hoa-don?d=d1&k=k13";
    expect(await screen.findByRole("heading", { name: "Hóa đơn C26TAA-13" })).toBeTruthy();
    expect((await screen.findByTitle("Bản gốc của nhà cung cấp")).getAttribute("src")).toBe("blob:vab/3");
    expect(freed).toEqual(["blob:vab/1", "blob:vab/2"]);
    expect(document.activeElement).toBe(screen.getByRole("heading", { name: "Hóa đơn C26TAA-13" }));
    other.close();
  });

  it("cửa sổ VAB đang lấy chi tiết thì chờ; không lấy được thì vẫn xem được bản VAB dựng, không gọi nhà cung cấp", async () => {
    location.hash = "#/xem-hoa-don?d=d1&k=k1";
    const other = vabWindow({ k1: { kind: "loading" } });
    const calls = mockApi({});
    render(<App />);
    expect(await screen.findByText("Đang lấy chi tiết hóa đơn từ Cổng thuế…")).toBeTruthy();
    other.invoice.postMessage({ t: "inv-push", data: "d1", key: "k1", state: { kind: "nodetail", row: { ...row, detail: undefined }, error: "Cổng không phản hồi." } });
    expect(await screen.findByText("Chưa lấy được chi tiết hóa đơn từ Cổng thuế: Cổng không phản hồi.")).toBeTruthy();
    await userEvent.setup().click(screen.getByRole("tab", { name: "Bản VAB dựng" }));
    expect(screen.getByTitle("Bản thể hiện hóa đơn")).toBeTruthy();
    expect(calls).toEqual([]);
    other.close();
  });

  it("không cửa sổ VAB nào đang giữ hóa đơn (tải lại, đã đóng VAB) thì nói cách mở lại", async () => {
    location.hash = "#/xem-hoa-don?d=d9&k=zz";
    const close = vi.spyOn(window, "close").mockImplementation(() => undefined);
    const calls = mockApi({});
    render(<App />);
    expect(await screen.findByText(/không còn hóa đơn để xem.*mở lại từ Hóa đơn chờ nhập/, undefined, { timeout: 3000 })).toBeTruthy();
    expect(calls).toEqual([]);
    fireEvent.click(screen.getByRole("button", { name: "Đóng" }));
    expect(close).toHaveBeenCalled();
  });
});

describe("nút PDF ở Hóa đơn chờ nhập", () => {
  const pending = { ...row, seller_tax_code: "0101234567", number: "1", detail: undefined } as unknown as InboxRow;
  async function openList() {
    const { container } = renderApp(<InboxView />);
    const ds = JSON.stringify({ format: "vab-hddt-dataset", version: 1, direction: "purchase", coverage: [], invoices: [pending] });
    fireEvent.change(container.querySelector('input[accept^=".json"]') as HTMLInputElement, { target: { files: [new File([ds], "HDDT.json", { type: "application/json" })] } });
    return screen.findByRole("button", { name: "Xem bản thể hiện hóa đơn C26TAA-1" });
  }
  function listen() {
    const chan = new BroadcastChannel("vab-invoice");
    const pushed: InvState[] = [];
    chan.onmessage = (e: MessageEvent) => { if (e.data?.t === "inv-push") pushed.push(e.data.state); };
    return { chan, pushed };
  }

  it("mở cửa sổ ngay trong cú bấm, trước khi gọi Cổng; lấy xong thì đẩy chi tiết sang; không mở hộp thoại", async () => {
    const order: string[] = [];
    vi.spyOn(window, "open").mockImplementation(() => { order.push("mở cửa sổ"); return fakeWindow(); });
    mockApi({ ...CATALOG, "POST /gdt/booked": [""], "POST /gdt/detail": () => { order.push("gọi Cổng"); return { nbten: "Công ty A", hdhhdvu: [{ ten: "Bút" }] }; } });
    setActiveData("d1");
    const { chan, pushed } = listen();
    await userEvent.setup().click(await openList());
    await vi.waitFor(() => expect(pushed.at(-1)?.kind).toBe("ready"));
    expect(order).toEqual(["mở cửa sổ", "gọi Cổng"]);
    expect((pushed.at(-1) as { row: InboxRow }).row.detail).toMatchObject({ nbten: "Công ty A" });
    expect(screen.queryByRole("dialog")).toBeNull();
    chan.close();
  });

  it("Cổng lỗi thì báo cho cửa sổ PDF, không báo lỗi giả ở danh sách", async () => {
    vi.spyOn(window, "open").mockReturnValue(fakeWindow());
    mockApi({ ...CATALOG, "POST /gdt/booked": [""], "POST /gdt/detail": { __status: 409, code: "gdt_login", message_vi: "Chưa đăng nhập Cổng thuế." } });
    setActiveData("d1");
    const { chan, pushed } = listen();
    await userEvent.setup().click(await openList());
    await vi.waitFor(() => expect(pushed.at(-1)).toMatchObject({ kind: "nodetail", error: "Chưa đăng nhập Cổng thuế." }));
    expect(screen.queryByRole("alert")).toBeNull();
    chan.close();
  });

  it("trình duyệt chặn cửa sổ bật lên thì xem trong hộp thoại, kèm cách cho phép", async () => {
    vi.spyOn(window, "open").mockReturnValue(null);
    mockApi({ ...CATALOG, "POST /gdt/booked": [""], "POST /gdt/detail": { nbten: "Công ty A", hdhhdvu: [] }, "POST /gdt/tvan/info": info, "POST /gdt/tvan/pdf": { gia: 1 } });
    setActiveData("d1");
    await userEvent.setup().click(await openList());
    expect(await screen.findByRole("dialog")).toBeTruthy();
    expect(screen.getByText(/Không mở được cửa sổ riêng.*cho phép/)).toBeTruthy();
    expect(await screen.findByTitle("Bản gốc của nhà cung cấp")).toBeTruthy();
  });
});
