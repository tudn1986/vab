import { readFileSync } from "node:fs";
import { cleanup, fireEvent, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { Modal } from "../src/components/Modal";
import { StockSlipDialog } from "../src/components/StockSlip";
import { ToastHost } from "../src/components/Toast";
import { VoucherList } from "../src/modules/VoucherList";
import { GeneralModule } from "../src/modules/Modules";
import { CATALOG as BASE, find, mockApi, renderApp, headPicks } from "./helpers";

afterEach(cleanup);
beforeEach(() => { history.replaceState(null, "", "#/general/list"); sessionStorage.clear(); });

const REASONS = [{ code: "NK_TANG", kind: "receipt", name: "Nhận biếu tặng", account: "711", default_account: "1111", hint: "", active: true }];
const CATALOG = { ...BASE, "GET /stock/reasons": REASONS, "GET /stock/on-hand": [] };
const doc = (p: object) => ({ key: "d7", id: 7, kind: "receipt", doc_no: "NK2026-00007", date: "2026-03-05", status: "draft", source: "slip", reason: "NK_TANG", reason_name: "", warehouse: "K1", to_warehouse: "", person: "", object_code: "", object_name: "", memo: "", lines: 1, qty: "1", amount: 1, uncosted: 0, inventory_accounts: "1561", contra_accounts: "1111", voucher_id: null, voucher_no: "", created_by: "ketoan", version: 3, cancel_reason: "", detail: [], input: null, ...p });
const ctrlS = async () => { await userEvent.setup().keyboard("{Control>}s{/Control}"); await new Promise((r) => setTimeout(r, 20)); };

describe("A-01. Ctrl+S trong hộp thoại chỉ là Cất", () => {
  it("Phiếu nhập kho: Ctrl+S cất nháp, gửi post=false", async () => {
    const calls = mockApi({ ...CATALOG, "POST /stock/docs": doc({}) });
    const onClose = vi.fn();
    renderApp(<StockSlipDialog kind="receipt" onClose={onClose} />);
    await waitFor(() => expect((screen.getByLabelText("Loại nghiệp vụ") as HTMLSelectElement).value).toBe("NK_TANG"));
    await waitFor(() => expect(headPicks()[0].value).toBe("K1"));
    const u = userEvent.setup();
    const item = screen.getByLabelText("Mã hàng dòng 1");
    await u.click(item); await u.type(item, "H1{Enter}");
    fireEvent.change(screen.getByLabelText("Số lượng dòng 1"), { target: { value: "2" } });
    fireEvent.change(screen.getByLabelText("Đơn giá dòng 1"), { target: { value: "1000" } });
    await ctrlS();
    await waitFor(() => expect(find(calls, "POST /stock/docs")).toHaveLength(1));
    expect(find(calls, "POST /stock/docs")[0].body.post).toBe(false);
  });

  it("sửa phiếu đã ghi sổ: không có Cất nháp thì Ctrl+S không gửi gì, nói bấm nút nào", async () => {
    const input = { kind: "receipt", reason: "NK_TANG", doc_no: "NK2026-00007", date: "2026-03-05", warehouse: "K1", account: "1111", person: "", memo: "", dims: {}, post: true, lines: [{ item: "H1", qty: "10", amount: 500000 }] };
    const calls = mockApi({ ...CATALOG, "PUT /stock/docs/7": doc({}) });
    renderApp(<><StockSlipDialog kind="receipt" source={doc({ status: "posted", input }) as never} edit onClose={() => {}} /><ToastHost /></>);
    await waitFor(() => expect((screen.getByLabelText("Loại nghiệp vụ") as HTMLSelectElement).value).toBe("NK_TANG"));
    fireEvent.change(screen.getByLabelText("Số lượng dòng 1"), { target: { value: "12" } });
    await ctrlS();
    expect(calls.filter((c) => /^(POST|PUT|PATCH)/.test(c.key))).toHaveLength(0);
    expect(screen.getByText(/Ctrl\+S chỉ để Cất.*bấm nút Cất và ghi sổ/)).toBeTruthy();
  });

  const box = (footer: React.ReactNode) => renderApp(<Modal title="Hộp" onClose={() => {}} footer={footer}><input aria-label="Ô" /></Modal>);
  it("quy tắc chung: data-save trước, nút ghi sổ và nút data-nosave không bị bấm, nút Cất thường vẫn chạy", async () => {
    mockApi(CATALOG);
    const save = vi.fn(), post = vi.fn();
    let r = box(<><button className="btn" data-save="" onClick={save}>Cất nháp</button><button className="btn primary" onClick={post}>Chốt và ghi sổ</button></>);
    await ctrlS(); expect([save.mock.calls.length, post.mock.calls.length]).toEqual([1, 0]); r.unmount();
    for (const b of [<button className="btn primary" onClick={post}>Cất và ghi sổ</button>, <button className="btn primary" onClick={post}>Tính lại và ghi sổ</button>, <button className="btn primary" data-nosave="" onClick={post}>Lập phiếu chi</button>]) {
      r = box(b); await ctrlS(); expect(post).toHaveBeenCalledTimes(0); r.unmount();
    }
    r = box(<button className="btn primary" onClick={save}>Cất</button>);
    await ctrlS(); expect(save).toHaveBeenCalledTimes(2);
  });

  it("mọi nút chính ghi vào sổ mà nhãn không có chữ ghi sổ đều tự khai data-nosave", () => {
    const need: [string, string][] = [["modules/Adjust.tsx", "Ghi bù trừ"], ["modules/AssetDispose.tsx", "Ghi giảm"], ["modules/AssetIncrease.tsx", "Ghi tăng"], ["modules/AssetsMore.tsx", "Chốt biên bản"], ["modules/Costing.tsx", "Hoàn thành, xuất nhập kho"], ["modules/Opening.tsx", "Ghi số dư"],
      ["modules/Orders.tsx", "Chốt"], ["modules/Payroll.tsx", "Lập chứng từ chi"], ["modules/PayrollMore.tsx", "{refund ?"], ["modules/StockCosting.tsx", "{again ?"], ["modules/StockCounts.tsx", "Cất và xử lý chênh lệch"], ["modules/StockTransit.tsx", "{back ?"], ["components/RestoreBackup.tsx", "{busy ?"]];
    for (const [f, label] of need) {
      const s = readFileSync(`${process.cwd()}/src/${f}`, "utf8").replace(/\s+/g, " ");
      expect([...s.matchAll(/<button className="btn primary" data-nosave=""[^]*?<\/button>/g)].some((m) => m[0].includes(`>${label}`)), `${f}: ${label}`).toBe(true);
    }
  });
});

describe("A-03. Nút chính của danh sách mở đúng loại ghi trên nút", () => {
  const LIST = { ...BASE, "GET /vouchers/grid": { rows: [], total: 0, vouchers: 0, lines: 0, totals: { sums: {} }, status_counts: {} }, "GET /view-templates": [], "GET /view-templates/default": { key: "" } };
  const opened = () => location.hash.split("/")[2];
  it("Tất cả chứng từ: Chứng từ nghiệp vụ khác mở PKT, không phải Phiếu thu", async () => {
    mockApi(LIST);
    renderApp(<GeneralModule tab="list" setTab={() => {}} go={() => {}} />);
    await userEvent.setup().click(document.querySelector(".splitbtn .btn.primary")!);
    expect(opened()).toBe("PKT");
  });
  it.each([[["PT", "PC"], "Thu tiền", "PT"], [["BC", "BN"], "Thu tiền gửi", "BC"], [["PC", "BN"], "Trả tiền", "PC"], [["PT", "BC"], "Thu tiền", "PT"], [["PKT"], undefined, "PKT"]] as const)("%j, nhãn %s mở %s", async (types, label, want) => {
    mockApi(LIST);
    renderApp(<VoucherList types={[...types]} addLabel={label} />);
    await userEvent.setup().click(screen.getAllByRole("button", { name: label ?? /nghiệp vụ khác/ })[0]);
    expect(opened()).toBe(want);
  });
});

describe("A-10. Trang chính Thiết lập", () => {
  it("mọi lớp trang này dùng đều có trong tệp kiểu", () => {
    const css = readFileSync(`${process.cwd()}/src/styles.css`, "utf8");
    for (const c of ["sethome", "setgroups", "setlink", "setdesc", "setcur", "initsteps", "initstep", "setrow", "setvalue", "lockbadge"]) expect(css, c).toMatch(new RegExp(`\\.${c}[ .:,{>]`));
  });
});
