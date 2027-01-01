import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { api } from "../src/api";
import { FxRevalPage } from "../src/modules/fxreval";
import { FxRevalForm } from "../src/modules/fxreval/Form";
import type { Line, Plan, RateRow } from "../src/modules/fxreval/model";
import { findScreens } from "../src/screens";
import { AppProvider } from "../src/store";
import type { Me } from "../src/types";

const ADMIN = { username: "admin", display_name: "Q", is_admin: true } as unknown as Me;
const mount = () => render(<AppProvider me={ADMIN} company="C" onLogout={() => {}}><FxRevalForm doc={null} date0="2026-06-30" onSaved={() => {}} /></AppProvider>);

const line = (p: Partial<Line>): Line => ({
  account_code: "1122", account_name: "Tiền gửi ngoại tệ", object_code: null, object_name: null, bank_name: null, currency: "USD", minor_units: 2,
  item_class: "cash", handling: "adjust", fc_net: 1_000_000, fc_excluded: 0, conv_before: 252_000_000, book_rate: "25200", rate: "25470", rate_source: "common", rate_date: "2026-06-30",
  conv_after: 254_700_000, diff: 2_700_000, skipped_diff: 0, selected: true, selectable: true, exclusion_invalid: false, ...p,
});
const rate = (p: Partial<RateRow>): RateRow => ({
  currency: "USD", account_code: null, bank_name: null, picked: true, manual: false, kind: "avg", buy: null, sell: null, rate: "25500", source: "Bảng tỷ giá", carried_from: null, nearest_date: null, nearest_rate: null, ...p,
});

const LINES = [
  line({}),
  line({ account_code: "131", account_name: "Phải thu của khách hàng", object_code: "KH-US", object_name: "Khách hàng Mỹ", item_class: "receivable", diff: 4_000_000 }),
  line({ account_code: "331", account_name: "Phải trả người bán", object_code: "NCC-JP", object_name: "Nhà cung cấp Nhật", currency: "JPY", minor_units: 0, item_class: "payable", diff: -9_750_000 }),
];

function plan(body: { skips: { account_code: string; currency: string }[]; rates: RateRow[] }): Plan {
  const off = new Set(body.rates.filter((r) => !r.account_code && !r.picked).map((r) => r.currency));
  const lines = LINES.map((l) => {
    const selected = !off.has(l.currency) && !body.skips.some((s) => s.account_code === l.account_code && s.currency === l.currency);
    return { ...l, selected, skipped_diff: selected ? 0 : l.diff };
  });
  const rates = [rate({}), rate({ currency: "JPY", rate: "170.25" })].map((r) => body.rates.find((m) => m.currency === r.currency && !m.account_code) ?? r);
  const on = lines.filter((l) => l.selected);
  const gain = on.reduce((s, l) => s + Math.max(l.diff, 0), 0), loss = on.reduce((s, l) => s + Math.max(-l.diff, 0), 0);
  return {
    date: "2026-06-30", mode: "net", rates, lines, plan_hash: "h", can_post: on.length > 0, block_reason: null, block_message: on.length ? null : "Chưa chọn khoản nào.", blocking_doc: null, same_day: [], rate_conflicts: [], mid_period: false,
    totals: { gain, loss, net: gain - loss, selected: on.length, selectable: lines.length, skipped: lines.length - on.length, skipped_diff: lines.filter((l) => !l.selected).reduce((s, l) => s + l.diff, 0), need_rate: [] },
  };
}

const box = (name: RegExp) => screen.getByRole("checkbox", { name }) as HTMLInputElement;
const selected = (text: string) => waitFor(() => expect(screen.getByText(`Đã chọn ${text}`)).toBeTruthy());

beforeEach(() => {
  vi.spyOn(api, "get").mockResolvedValue([] as never);
  vi.spyOn(api, "post").mockImplementation((async (path: string, body: never) => {
    if (path === "/fx-revaluation/plan") return plan(body);
    throw new Error(path);
  }) as never);
});
afterEach(() => { cleanup(); vi.restoreAllMocks(); });

describe("tìm màn", () => {
  it("gõ Ctrl+K theo tên thì màn Đánh giá lại ngoại tệ đứng đầu", () => {
    for (const q of ["đánh giá lại ngoại tệ", "danh gia lai", "chenh lech ty gia", "413"]) expect(findScreens(q)[0]?.label).toBe("Đánh giá lại ngoại tệ");
  });
});

describe("lập phiếu: chọn khoản", () => {
  it("mọi khoản được chọn sẵn; bỏ một khoản thì đòi lý do", async () => {
    mount();
    await selected("3/3");
    expect(screen.queryByLabelText("Lý do")).toBeNull();
    fireEvent.click(box(/Chọn 131 KH-US/));
    await selected("2/3");
    expect(screen.getByLabelText("Lý do").getAttribute("aria-invalid")).toBe("true");
  });

  it("tìm không dấu; ô chọn đầu bảng chỉ đổi các dòng đang hiện", async () => {
    mount();
    await selected("3/3");
    fireEvent.change(screen.getByLabelText("Tìm khoản mục"), { target: { value: "khach hang my" } });
    expect(screen.queryByRole("checkbox", { name: /Chọn 331 NCC-JP/ })).toBeNull();
    fireEvent.click(box(/mọi khoản đang hiện/));
    await selected("2/3");
    fireEvent.change(screen.getByLabelText("Tìm khoản mục"), { target: { value: "" } });
    expect(box(/Chọn 331 NCC-JP/).checked).toBe(true);
    expect(box(/Chọn 131 KH-US/).checked).toBe(false);
  });

  it("bỏ dòng tỷ giá chung thì bỏ cả loại tiền; chọn lại một khoản thì các khoản khác của loại tiền đó vẫn bỏ", async () => {
    mount();
    await selected("3/3");
    fireEvent.click(box(/Chọn tỷ giá USD Chung/));
    await selected("1/3");
    fireEvent.click(box(/Chọn 131 KH-US/));
    await selected("2/3");
    expect(box(/Chọn tỷ giá USD Chung/).checked).toBe(true);
    expect(box(/Chọn 1122 /).checked).toBe(false);
  });

  it("nạp lại danh sách giữ khoản đã bỏ và báo không đổi", async () => {
    mount();
    await selected("3/3");
    fireEvent.click(box(/Chọn 131 KH-US/));
    await selected("2/3");
    fireEvent.click(screen.getByRole("button", { name: "Nạp lại danh sách" }));
    await waitFor(() => expect(screen.getByText(/không có khoản mới, không có số dư đổi/)).toBeTruthy());
    expect(box(/Chọn 131 KH-US/).checked).toBe(false);
  });
});

describe("mở từ bước khóa sổ với một ngày", () => {
  it("còn khoản lệch thì chuyển sang phiếu mới tại ngày đó, không đứng ở màn chờ", async () => {
    vi.mocked(api.get).mockImplementation((async (path: string) => (path === "/fx-revaluation/state" ? { date: "2026-06-30", state: "pending", message: "", missing_rates: [], doc: null } : [])) as never);
    location.hash = "#/general/fxreval?date=2026-06-30";
    render(<AppProvider me={ADMIN} company="C" onLogout={() => {}}><FxRevalPage /></AppProvider>);
    await selected("3/3");
    expect(location.hash).toContain("doc=new");
    location.hash = "";
  });
});

describe("phần không đánh giá lại và xem nhanh", () => {
  it("khai phần đã trích dự phòng gửi đúng khoản, số nguyên tệ và ngày", async () => {
    mount();
    await selected("3/3");
    fireEvent.click(screen.getByRole("button", { name: "Phần không đánh giá lại" }));
    await waitFor(() => expect(screen.getByRole("dialog")).toBeTruthy());
    const post = vi.mocked(api.post);
    fireEvent.change(screen.getByLabelText("Khoản phải thu"), { target: { value: "131|KH-US|USD" } });
    fireEvent.change(screen.getByLabelText("Số nguyên tệ không đánh giá"), { target: { value: "4.000" } });
    fireEvent.change(screen.getByLabelText("Lý do"), { target: { value: "Đã trích dự phòng" } });
    post.mockResolvedValue({} as never);
    fireEvent.click(screen.getByRole("button", { name: "Cất khai báo" }));
    await waitFor(() => expect(post).toHaveBeenCalledWith("/fx-revaluation/exclusions", expect.objectContaining({
      account_code: "131", object_code: "KH-US", currency: "USD", fc_excluded: 400_000, conv_kept: null, from_date: "2026-06-30", to_date: null,
    })));
  });

  it("chọn một phiếu trong danh sách thì thấy số chính và tỷ giá đã dùng", async () => {
    const row = { id: "d1", doc_no: "DG2026-00001", reval_date: "2026-06-30", memo: "Quý 2", status: "posted", currencies: ["USD"], selected: 3, selectable: 3, gain: 6_700_000, loss: 9_750_000, net: -3_050_000, entry_no: 9, version: 1, legacy: false, missing_rate: false };
    vi.mocked(api.get).mockImplementation((async (path: string) => {
      if (path === "/fx-revaluation/docs") return { rows: [row], all: 1, draft: 0, unposted: 0, posted: 1, posted_gain: 6_700_000, posted_loss: 9_750_000, mode: "net", foreign_enabled: true };
      if (path === "/fx-revaluation/docs/d1") return { ...row, skip_reason: "", changed_after: false, plan: plan({ skips: [], rates: [] }) };
      return [];
    }) as never);
    location.hash = "#/general/fxreval";
    render(<AppProvider me={ADMIN} company="C" onLogout={() => {}}><FxRevalPage /></AppProvider>);
    await waitFor(() => expect(screen.getByText("DG2026-00001")).toBeTruthy());
    fireEvent.click(screen.getByText("Quý 2"));
    await waitFor(() => expect(screen.getByRole("region", { name: "Xem nhanh" }).textContent).toMatch(/Tỷ giá: USD 25\.500/));
    location.hash = "";
  });
});
