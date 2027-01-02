import { afterEach, describe, expect, it, beforeEach } from "vitest";
import { cleanup, screen, fireEvent, waitFor } from "@testing-library/react";
import { CATALOG_ALIASES, CATALOG_GROUPS, CATALOG_META, catalogMeta, findCatalogs, findPlaces } from "../src/places";
import { CATALOG_ENTRIES, CatalogPage, catalogRight, noteRecent, readRecent, topRecent } from "../src/modules/CatalogHome";
import { sameTaxCode } from "../src/modules/Catalog";
import { CATALOG, mockApi, renderApp, ON_MODERN } from "./helpers";
import type { AccObject } from "../src/types";

afterEach(cleanup);

describe("cây danh mục", () => {
  it("8 nhóm theo thứ tự tần suất, mỗi danh mục có màn hình riêng", () => {
    expect(CATALOG_GROUPS).toEqual(["Đối tượng", "Vật tư, hàng hóa, kho", "Tài khoản", "Ngân hàng và tiền", "Chi phí và phân tích", "Tổ chức", "Tài sản", "Khác"]);
    expect(CATALOG_META.length).toBeGreaterThanOrEqual(29);
    for (const e of CATALOG_ENTRIES) expect(typeof e.render, e.id).toBe("function");
    expect(new Set(CATALOG_META.map((e) => e.id)).size).toBe(CATALOG_META.length);
  });
  it("SX-11: loại tiền, cặp kết chuyển, đơn vị tính, nhóm vật tư có mục riêng", () => {
    for (const id of ["currencies", "closing_pairs", "unit", "item_group", "object_group", "asset_category", "payment_term", "expense_item", "project"]) expect(catalogMeta(id), id).toBeTruthy();
  });
  it("địa chỉ cũ của 14 tab vẫn mở đúng danh mục", () => {
    for (const old of ["accounts", "customer", "supplier", "employee", "items", "warehouses", "other", "internal", "branches", "dims", "banks", "cashitems", "rates", "lists"]) expect(catalogMeta(old), old).toBeTruthy();
    expect(CATALOG_ALIASES.dims).toBe("department");
  });
});

describe("tìm danh mục (trang chính, Ctrl+K)", () => {
  it("tìm không dấu và từ viết tắt", () => {
    expect(findCatalogs("don vi tinh").map((e) => e.id)).toContain("unit");
    expect(findCatalogs("dvt").map((e) => e.id)).toContain("unit");
    expect(findCatalogs("Tỷ giá").map((e) => e.id)).toContain("rates");
    expect(findPlaces("ket chuyen")[0].hash).toBe("/catalog/closing_pairs");
  });
});

describe("Hay dùng theo từng người", () => {
  beforeEach(() => localStorage.clear());
  it("đếm lần mở, xếp nhiều trước, bỏ mã không còn", () => {
    noteRecent("a", "unit"); noteRecent("a", "unit"); noteRecent("a", "customer"); noteRecent("b", "rates");
    localStorage.setItem("vab.catalog.recent.a", JSON.stringify({ ...readRecent("a"), gone: 9 }));
    expect(topRecent(readRecent("a"))).toEqual(["unit", "customer"]);
    expect(topRecent(readRecent("b"))).toEqual(["rates"]);
  });
});

describe("SX-16 quyền trên màn danh mục", () => {
  const e = CATALOG_ENTRIES.find((x) => x.id === "customer")!;
  it("chỉ có quyền xem: khóa thêm, sửa, nêu lý do và người cấp quyền", () => {
    const r = catalogRight({ is_admin: false, grants: [{ function: "objects", actions: 1 }] }, e);
    expect(r.canView).toBe(true);
    expect(r.canWrite).toBe(false);
    expect(r.reason).toContain("Vai trò và quyền");
  });
  it("quản trị và người có quyền sửa thì không khóa", () => {
    expect(catalogRight({ is_admin: true, grants: [] }, e).canWrite).toBe(true);
    expect(catalogRight({ is_admin: false, grants: [{ function: "objects", actions: 7 }] }, e).canWrite).toBe(true);
  });
  it("không có quyền xem thì không mở danh sách", () => {
    expect(catalogRight({ is_admin: false, grants: [] }, e).canView).toBe(false);
  });
});

describe("SX-09 mã số thuế đã có", () => {
  const objs = [{ id: "1", code: "0101234567", name: "A", kind: "customer", tax_code: "0101234567", address: "", active: true }] as AccObject[];
  it("so sau khi chuẩn hóa, bỏ qua chính mình", () => {
    expect(sameTaxCode(objs, " 0101.234.567")?.code).toBe("0101234567");
    expect(sameTaxCode(objs, "0101234567", "1")).toBeUndefined();
    expect(sameTaxCode(objs, "0101234568")).toBeUndefined();
  });
});

describe("trang Danh mục", () => {
  it("trang chính có ô tìm và 8 nhóm; tìm ra danh mục và khách hàng theo MST", async () => {
    mockApi({ ...CATALOG, "GET /objects": [{ id: "o1", code: "KH1", name: "Công ty An Phát", kind: "customer", tax_code: "0101234567", address: "", active: true }] });
    renderApp(<CatalogPage tab="home" />);
    expect(screen.getByText("Đối tượng", { selector: ".panelhead" })).toBeTruthy();
    const box = screen.getByLabelText("Tìm danh mục, mã, tên, mã số thuế");
    fireEvent.change(box, { target: { value: "0101234567" } });
    await waitFor(() => expect(screen.getByText("KH1")).toBeTruthy());
    fireEvent.change(box, { target: { value: "tai khoan ngan hang" } });
    expect(screen.getAllByText("Tài khoản ngân hàng").length).toBeGreaterThan(0);
  });
  it.skipIf(ON_MODERN)("mở một danh mục: cây bên trái, tiêu đề và nút Tiện ích", async () => {
    mockApi({ ...CATALOG, "GET /catalog/lists": [], "GET /catalog/lists/unit": [{ list: "unit", code: "CAI", name: "Cái", data: {}, active: true, updated_at: "" }] });
    renderApp(<CatalogPage tab="unit" />);
    expect(screen.getByRole("heading", { name: "Đơn vị tính" })).toBeTruthy();
    expect(screen.getByRole("button", { name: /Tiện ích/ })).toBeTruthy();
    await waitFor(() => expect(screen.getByText("Cái")).toBeTruthy());
    expect(screen.getByRole("navigation", { name: "Nhóm danh mục" })).toBeTruthy();
  });
});
