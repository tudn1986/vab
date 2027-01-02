import { afterEach, describe, expect, it } from "vitest";
import { cleanup, screen, waitFor, fireEvent } from "@testing-library/react";
import { findPlaces, findSettings, SETTING_GROUPS, SETTING_META, settingMeta } from "../src/places";
import { initSteps, SettingsPage, VatSettingsView } from "../src/modules/SettingsHome";
import { CATALOG, mockApi, renderApp } from "./helpers";
import type { AccObject } from "../src/types";

afterEach(cleanup);

describe("cây Thiết lập", () => {
  it("6 nhóm, mã không trùng, mỗi mục có người phụ trách", () => {
    expect(SETTING_GROUPS.length).toBe(6);
    expect(new Set(SETTING_META.map((e) => e.id)).size).toBe(SETTING_META.length);
    for (const e of SETTING_META) { expect(SETTING_GROUPS, e.id).toContain(e.group); expect(e.owner, e.id).toBeTruthy(); }
  });
  it("tìm không dấu, theo từ khóa, theo mô tả", () => {
    expect(findSettings("ky ke khai").map((e) => e.id)).toContain("vat");
    expect(findSettings("ton quy am").map((e) => e.id)).toContain("policies");
    expect(findSettings("mat khau").map((e) => e.id)).toContain("users");
    expect(findSettings("")).toEqual([]);
  });
  it("Ctrl+K tìm ra cả thiết lập", () => {
    expect(findPlaces("ky ke khai").some((p) => p.hash === "/system/vat")).toBe(true);
  });
  it("địa chỉ trống mở trang chính", () => {
    expect(settingMeta("")).toBeUndefined();
    expect(settingMeta("vat")?.lock).toBe("dated");
  });
});

describe("Khởi tạo dữ liệu", () => {
  it("đếm 6 việc, nhận biết việc đã xong", () => {
    const none = initSteps({ objects: [] });
    expect(none).toHaveLength(6);
    expect(none.every((s) => !s.done)).toBe(true);
    const some = initSteps({
      company: { name: "Cty", tax_code: "0101234567" } as never, signers: { chief_accountant_name: "B", director_name: "" },
      objects: [{ id: "1" } as AccObject], banks: [{}], users: [{}, {}], opening: { lines: [{}] },
    });
    expect(some.every((s) => s.done)).toBe(true);
    expect(initSteps({ objects: [], users: [{}] }).find((s) => s.id === "users")?.done).toBe(false);
  });
});

describe("trang Thiết lập", () => {
  it("trang chính có ô tìm, 6 nhóm và việc khởi tạo còn lại", async () => {
    mockApi({ ...CATALOG, "GET /company": { name: "Công ty thử", tax_code: "", regime: "tt133", fy_start_month: 1, vat_method: "deduction", vat_period: "quarter", functional_currency: "VND", foreign_enabled: false } });
    renderApp(<SettingsPage tab="home" />);
    expect(screen.getByLabelText("Tìm thiết lập")).toBeTruthy();
    await waitFor(() => expect(screen.getByText(/Khởi tạo dữ liệu/)).toBeTruthy());
    fireEvent.change(screen.getByLabelText("Tìm thiết lập"), { target: { value: "nguoi ky" } });
    expect(screen.getAllByText("Người ký, nơi lập").length).toBeGreaterThan(0);
  });
  it("Thuế GTGT: kỳ đang áp dụng theo mốc và lịch sử đổi", async () => {
    mockApi({
      ...CATALOG,
      "GET /company": { name: "Cty", tax_code: "0101234567", regime: "tt133", fy_start_month: 1, vat_method: "deduction", vat_period: "month", functional_currency: "VND", foreign_enabled: false },
      "GET /settings/vat-period": { initial: "month", books_start_date: "2026-01-01", current: "quarter", history: [{ period: "quarter", effective_from: "2026-07-01", reason: "Thông báo của cơ quan thuế", changed_by: "ktt", changed_at: "2026-06-20T08:00:00Z" }] },
    });
    renderApp(<VatSettingsView />);
    await waitFor(() => expect(screen.getByText("Thông báo của cơ quan thuế")).toBeTruthy());
    expect(screen.getByText(/Quý \(ban đầu: Tháng/)).toBeTruthy();
  });
});
