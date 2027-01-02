import { cleanup, fireEvent, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it } from "vitest";
import { GDT_DEFAULTS, followPlan, loadSettings, normSettings, pickFollow, relText, relations, saveSettings } from "../src/modules/gdtTools";
import { gdtCall, InboxView, type InboxRow } from "../src/modules/Inbox";
import { invoiceHtml, invoiceModel } from "../src/modules/InvoiceView";
import { CATALOG, mockApi, renderApp } from "./helpers";

afterEach(cleanup);

const inv = (x: Partial<InboxRow>): InboxRow => ({
  direction: "purchase", source: "gdt", portal: "standard", seller_tax_code: "0101234567", form_no: "1", series: "C26TAA", number: "1", issue_date: "2026-11-10",
  party_name: "Công ty A", party_tax_code: "0101234567", net_amount: 100, vat_amount: 10, gross_amount: 110, gdt_status: "5", voucher_no: null, ...x,
});

describe("cấu hình tra cứu Cổng", () => {
  it("đưa giá trị về trong giới hạn, lưu và đọc lại trong trình duyệt", () => {
    expect(normSettings(null)).toEqual(GDT_DEFAULTS);
    expect(normSettings({ delayMs: 50, retryWaitS: "9999", retries: -1, followMonths: "x", followRelated: false }))
      .toEqual({ delayMs: 250, retryWaitS: 600, retries: 0, followMonths: 3, followRelated: false });
    saveSettings({ ...GDT_DEFAULTS, delayMs: 3500 });
    expect(loadSettings().delayMs).toBe(3500);
    localStorage.removeItem("vab.gdt.settings");
    expect(loadSettings()).toEqual(GDT_DEFAULTS);
  });
  it("gọi Cổng theo nhịp đã cấu hình", async () => {
    const waits: number[] = []; let n = 0;
    const r = await gdtCall(async () => { n++; if (n < 2) throw new Error("Cổng trả mã lỗi 429 cho yêu cầu này."); return 1; }, () => null,
      async (ms) => { waits.push(ms); }, { delayMs: 3000, retryWaitS: 20, retries: 1 });
    expect(r).toBe(1);
    expect(waits).toEqual([3000, 20000, 3000]);
    await expect(gdtCall(async () => { throw new Error("lỗi 429"); }, () => null, async () => undefined, { delayMs: 1, retryWaitS: 1, retries: 0 })).rejects.toThrow("429");
  });
});

describe("cặp hóa đơn thay thế, điều chỉnh", () => {
  const old = inv({ number: "0000012", issue_date: "2026-11-03", invoice_status: "4" });
  const repl = inv({ number: "15", issue_date: "2026-11-20", invoice_status: "2", rel_series: "C26TAA", rel_number: "12", rel_date: "2026-11-03" });
  it("ghép cặp trong dataset, bỏ số 0 đứng đầu", () => {
    const m = relations([old, repl]);
    expect(m.get(repl)).toMatchObject({ role: "newer", kind: "replace", others: [old] });
    expect(m.get(old)).toMatchObject({ role: "older", kind: "replace", others: [repl] });
    expect(relText(m.get(repl)!, "2026-11-01", "2026-11-30")).toBe("Thay thế HĐ C26TAA-0000012 ngày 03/11/2026");
    expect(relText(m.get(old)!, "2026-11-15", "2026-11-30")).toBe("Bị thay thế bởi HĐ C26TAA-15 ngày 20/11/2026");
    expect(relText(m.get(repl)!, "2026-11-15", "2026-11-30")).toBe("Thay thế HĐ C26TAA-0000012 ngày 03/11/2026 (ngoài kỳ)");
  });
  it("hóa đơn đối ứng ngoài kỳ: tra cứu đúng ngày hóa đơn gốc, hoặc từng tháng sau kỳ", () => {
    const adj = inv({ seller_tax_code: "0202", number: "7", issue_date: "2026-11-05", invoice_status: "3", rel_series: "C26TBB", rel_number: "3", rel_date: "2026-09-28", gdt_status: "6" });
    const lone = inv({ seller_tax_code: "0303", number: "9", issue_date: "2026-11-25", invoice_status: "5" });
    const plan = followPlan([adj, lone, old, repl], "2026-11-01", "2026-11-30", 3, "2027-01-15");
    expect(plan.dropped).toBe(0);
    expect(plan.queries).toEqual([
      { portal: "standard", status: "6", from: "2026-09-28", to: "2026-09-28", why: "older", sellers: ["0202"], wanted: ["0202|C26TBB|3"] },
      { portal: "standard", status: "5", from: "2026-12-01", to: "2026-12-31", why: "newer", sellers: ["0303"], wanted: ["0303|C26TAA|9"] },
      { portal: "standard", status: "5", from: "2027-01-01", to: "2027-01-15", why: "newer", sellers: ["0303"], wanted: ["0303|C26TAA|9"] },
    ]);
    expect(relText(relations([adj]).get(adj)!, "2026-11-01", "2026-11-30")).toBe("Điều chỉnh HĐ C26TBB-3 ngày 28/09/2026: chưa có trong dataset");
    const got = [inv({ seller_tax_code: "0202", series: "C26TBB", number: "00003", issue_date: "2026-09-28" }), inv({ seller_tax_code: "0202", series: "C26TBB", number: "4" }), inv({ seller_tax_code: "0999", series: "C26TBB", number: "3" })];
    expect(pickFollow(plan.queries[0], got).map((x) => x.number)).toEqual(["00003"]);
    const later = [inv({ seller_tax_code: "0303", number: "40", invoice_status: "2", rel_series: "C26TAA", rel_number: "9" }), inv({ seller_tax_code: "0303", number: "41" })];
    expect(pickFollow(plan.queries[1], later).map((x) => x.number)).toEqual(["40"]);
    expect(followPlan([adj], "2026-11-01", "2026-11-30", 0, "2027-01-15").queries).toHaveLength(1);
  });
});

describe("bản thể hiện hóa đơn", () => {
  it("dựng từ chi tiết của Cổng, ghi MST đơn vị cung cấp giải pháp, thoát ký tự HTML", () => {
    const m = invoiceModel(inv({ detail: { khmshdon: 1, khhdon: "C26TAA", shdon: 1, tdlap: "2026-11-10T00:00:00", nbten: "Công ty <A>", nbmst: "0101234567", msttcgp: "0177777777",
      hdhhdvu: [{ ten: "Bút bi", dvtinh: "hộp", sluong: 2, dgia: 50, thtien: 100, ltsuat: "10%", tthue: 10 }], tgtcthue: 100, tgtthue: 10, tgtttbso: 110, tgtttbchu: "Một trăm mười đồng" } }));
    expect(m).toMatchObject({ heading: "HÓA ĐƠN GIÁ TRỊ GIA TĂNG", date: "2026-11-10", tvan: "0177777777", source: "Cổng hóa đơn điện tử" });
    expect(m.lines[0]).toMatchObject({ name: "Bút bi", qty: "2", amount: "100", rate: "10%" });
    const html = invoiceHtml(m);
    expect(html).toContain("Công ty &lt;A&gt;");
    expect(html).not.toContain("<A>");
    expect(html).toContain("0177777777");
  });
  it("dựng từ tệp XML", () => {
    const xml = `<?xml version="1.0" encoding="UTF-8"?><HDon><DLHDon><TTChung><KHMSHDon>2</KHMSHDon><KHHDon>C26TBH</KHHDon><SHDon>8</SHDon><NLap>2026-11-11</NLap><DVTTe>VND</DVTTe><MSTTCGP>0166666666</MSTTCGP></TTChung>
      <NDHDon><NBan><Ten>Cửa hàng B</Ten><MST>0202</MST><DChi>Huế</DChi></NBan><NMua><Ten>Công ty Mẫu</Ten><MST>0199999999</MST></NMua>
      <DSHHDVu><HHDVu><STT>1</STT><THHDVu>Giấy A4</THHDVu><DVTinh>ram</DVTinh><SLuong>3</SLuong><DGia>70000</DGia><ThTien>210000</ThTien></HHDVu></DSHHDVu>
      <TToan><TgTCThue>210000</TgTCThue><TgTThue>0</TgTThue><TgTTTBSo>210000</TgTTTBSo></TToan></NDHDon></DLHDon><MCCQT>M2-26-ABC</MCCQT></HDon>`;
    const m = invoiceModel(inv({ source: "xml", form_no: "2", xml }));
    expect(m).toMatchObject({ heading: "HÓA ĐƠN BÁN HÀNG", series: "C26TBH", tvan: "0166666666", cqtCode: "M2-26-ABC", source: "Tệp XML" });
    expect(m.seller).toMatchObject({ name: "Cửa hàng B", addr: "Huế" });
    expect(m.lines[0]).toMatchObject({ name: "Giấy A4", qty: "3", amount: "210.000" });
  });
});

describe("Hóa đơn chờ nhập: cặp quan hệ, bản thể hiện, cấu hình", () => {
  it("hiện quan hệ, mở bản thể hiện, lưu cấu hình", async () => {
    mockApi({ ...CATALOG, "POST /gdt/booked": ["", ""] });
    const { container } = renderApp(<InboxView />);
    const old = inv({ number: "12", issue_date: "2026-11-03", invoice_status: "4", detail: { nbten: "Công ty A", hdhhdvu: [] } });
    const repl = inv({ number: "15", issue_date: "2026-11-20", invoice_status: "2", rel_series: "C26TAA", rel_number: "12", rel_date: "2026-11-03", detail: { nbten: "Công ty A", hdhhdvu: [{ ten: "Bút" }] } });
    const ds = JSON.stringify({ format: "vab-hddt-dataset", version: 1, direction: "purchase", coverage: [], invoices: [old, repl] });
    fireEvent.change(container.querySelector('input[accept^=".json"]') as HTMLInputElement, { target: { files: [new File([ds], "HDDT.json", { type: "application/json" })] } });
    expect(await screen.findByText("Thay thế HĐ C26TAA-12 ngày 03/11/2026")).toBeTruthy();
    const u = userEvent.setup();
    await u.selectOptions(screen.getByLabelText("Hiện"), "rel");
    expect(await screen.findByText("Bị thay thế bởi HĐ C26TAA-15 ngày 20/11/2026")).toBeTruthy();
    await u.click(screen.getByRole("button", { name: "Xem bản thể hiện hóa đơn C26TAA-15" }));
    const dlg = await screen.findByRole("dialog");
    expect(within(dlg).getByTitle("Bản thể hiện hóa đơn").getAttribute("srcdoc")).toContain("Bút");
    await u.keyboard("{Escape}");
    expect(screen.queryByTitle("Bản thể hiện hóa đơn")).toBeNull();
    await u.click(screen.getByRole("button", { name: "Dataset" }));
    await u.click(screen.getByRole("menuitem", { name: "Cấu hình" }));
    const set = await screen.findByRole("dialog");
    const delay = within(set).getByLabelText("Thời gian chờ giữa hai lần gọi Cổng");
    await u.clear(delay); await u.type(delay, "4000");
    await u.click(within(set).getByRole("button", { name: "Cất" }));
    expect(loadSettings().delayMs).toBe(4000);
    localStorage.removeItem("vab.gdt.settings");
  });
});

describe("Cấu hình trong hộp Tra cứu Cổng thuế", () => {
  it("mở Cấu hình từ hộp tra cứu, lưu rồi quay lại hộp với nhịp mới", async () => {
    mockApi({ ...CATALOG, "GET /gdt/status": { logged_in: true, username: "0199999999" }, "GET /company": { tax_code: "0199999999" } });
    renderApp(<InboxView />);
    const u = userEvent.setup();
    await u.click(screen.getByRole("button", { name: /Tra cứu Cổng thuế/ }));
    const dlg = await screen.findByRole("dialog");
    await within(dlg).findByText(/Đang đăng nhập Cổng/);
    await u.click(within(dlg).getByRole("button", { name: "Cấu hình" }));
    const delay = await screen.findByLabelText("Thời gian chờ giữa hai lần gọi Cổng");
    await u.clear(delay); await u.type(delay, "3000");
    await u.click(screen.getByRole("button", { name: "Cất" }));
    expect(await screen.findByText(/cách nhau 3000 mili giây/)).toBeTruthy();
    expect(loadSettings().delayMs).toBe(3000);
    localStorage.removeItem("vab.gdt.settings");
  });
});
