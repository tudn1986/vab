import { cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { Login } from "../src/Login";
import { DN_BOOKS, DNSN_BOOKS, SET_BOOKS } from "../src/modules/Ledgers";
import { normRegime, REGIME_NAMES, statementsFor } from "../src/regime";
import { find, mockApi } from "./helpers";

afterEach(cleanup);

describe("chế độ kế toán", () => {
  it("chuẩn hóa mã chế độ, mặc định TT 99", () => {
    expect(normRegime("tt133")).toBe("TT133");
    expect(normRegime("TT58")).toBe("TT58");
    expect(normRegime(undefined)).toBe("TT99");
    expect(normRegime("tt200")).toBe("TT99");
    expect(REGIME_NAMES.TT58).toMatch(/58\/2026/);
  });

  it("báo cáo tài chính và số hiệu mẫu theo chế độ", () => {
    expect(statementsFor("TT99").map((s) => s.code)).toEqual(["B01", "B02", "B03", "B03G"]);
    expect(statementsFor("TT99")[0].label).toMatch(/B01-DN\)/);
    expect(statementsFor("TT133").map((s) => s.label.match(/\(([^)]+)\)/)?.[1])).toEqual(["B01a-DNN", "B02-DNN", "B03-DNN", "B03-DNN"]);
    expect(statementsFor("TT58").map((s) => s.code)).toEqual(["B01", "B02"]);
    expect(statementsFor("TT58")[1].label).toMatch(/B02-DNSN/);
  });

  it("đủ 11 sổ của doanh nghiệp siêu nhỏ, tách khỏi sổ theo TT 99", () => {
    expect(DNSN_BOOKS.map((k) => SET_BOOKS[k].form)).toEqual(["S1-DNSN", "S2a-DNSN", "S2b-DNSN", "S2c-DNSN", "S2d-DNSN", "S3a-DNSN", "S3b-DNSN", "S4a-DNSN", "S4b-DNSN", "S4c-DNSN", "S4d-DNSN"]);
    expect(DNSN_BOOKS.every((k) => SET_BOOKS[k].path === "/reports/books/dnsn")).toBe(true);
    expect(DN_BOOKS).toEqual(["receipts", "payments", "purchases", "sales", "cash", "s35", "s36"]);
  });
});

describe("Tạo dữ liệu kế toán", () => {
  it("chọn chế độ TT 58 rồi tạo, quay về đăng nhập với dữ liệu mới", async () => {
    let files = [{ code: "demo", name: "Công ty Demo" }];
    const calls = mockApi({
      "GET /data-files": () => files,
      "GET /vab-web/config.json": { allow_setup: true },
      "GET /setup/rule-packages": [
        { code: "VN-TT99-2026", name: "Chế độ kế toán doanh nghiệp (TT 99/2025)", regime: "TT99", version: "1", review_status: "DRAFT" },
        { code: "VN-TT133-2016", name: "Chế độ kế toán DN nhỏ và vừa (TT 133/2016)", regime: "TT133", version: "1", review_status: "DRAFT" },
        { code: "VN-TT58-2026", name: "Chế độ kế toán DN siêu nhỏ (TT 58/2026)", regime: "TT58", version: "1", review_status: "DRAFT" },
      ],
      "POST /setup/data-files": () => { files = [...files, { code: "sieu-nho", name: "Cty Siêu Nhỏ" }]; return { code: "sieu-nho" }; },
    });
    const { container } = render(<Login onIn={vi.fn()} />);
    await screen.findByText("Công ty Demo (demo)");
    const u = userEvent.setup();
    await u.click(await screen.findByRole("button", { name: "Tạo dữ liệu kế toán mới" }));
    await screen.findByText("Chế độ kế toán DN siêu nhỏ (TT 58/2026)");
    await u.selectOptions(container.querySelector("#rulePackage")!, "VN-TT58-2026");
    await screen.findByText(/S1-DNSN đến S4d-DNSN/);
    await u.type(container.querySelector("#newCode")!, "sieu-nho");
    await u.type(container.querySelector("#newCompany")!, "Cty Siêu Nhỏ");
    await u.type(container.querySelector("#newPass")!, "matkhau-123");
    await u.type(container.querySelector("#newPass2")!, "matkhau-12");
    await u.click(screen.getByRole("button", { name: "Tạo dữ liệu" }));
    await screen.findByText("Hai lần nhập mật khẩu không khớp.");
    expect(find(calls, "POST /setup/data-files")).toHaveLength(0);
    await u.type(container.querySelector("#newPass2")!, "3");
    await u.click(screen.getByRole("button", { name: "Tạo dữ liệu" }));
    await screen.findByText(/Đã tạo dữ liệu sieu-nho/);
    const body = find(calls, "POST /setup/data-files")[0].body as Record<string, unknown>;
    expect(body).toMatchObject({ code: "sieu-nho", company_name: "Cty Siêu Nhỏ", rule_package: "VN-TT58-2026", admin_username: "admin", admin_password: "matkhau-123", vat_method: "deduction", functional_currency: "VND" });
    expect(body).not.toHaveProperty("confirm");
    await waitFor(() => expect((container.querySelector("#dataFile") as HTMLSelectElement).value).toBe("sieu-nho"));
  });

  it("máy chủ VAB Web chặn tạo dữ liệu thì không hiện nút tạo (W-12)", async () => {
    mockApi({ "GET /data-files": [{ code: "demo", name: "Công ty Demo" }], "GET /vab-web/config.json": { allow_setup: false } });
    const { container } = render(<Login onIn={vi.fn()} />);
    await screen.findByText("Công ty Demo (demo)");
    await screen.findByText(/do quản trị viên tạo ở lõi VAB/);
    expect(container.querySelector("#newData")).toBeNull();
  });
});
