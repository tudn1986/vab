import { cleanup, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it } from "vitest";
import { BankRecView } from "../src/modules/BankRec";
import { InboxView } from "../src/modules/Inbox";
import { AssetsModule, PayrollModule, SystemModule } from "../src/modules/More";
import { GeneralModule, ReportsModule } from "../src/modules/Modules";
import { CATALOG, mockApi, renderApp, ON_MODERN } from "./helpers";
import fx from "./fixtures/screens.json";

afterEach(cleanup);
const F = fx as Record<string, any>;
const routes = () => {
  const r: Record<string, unknown> = { ...CATALOG };
  for (const [k, v] of Object.entries(F)) if (!k.includes("ID")) r["GET " + k] = v;
  r["GET /gdt/invoices"] = [];
  if (F["/payroll/runs"][0]) r[`GET /payroll/runs/${F["/payroll/runs"][0].id}`] = F["/payroll/runs/ID"];
  r[`GET /periods/${F["/periods"][0].id}/pre-close-check`] = F["/periods/ID/pre-close-check"];
  return r;
};
const noop = () => {};

describe("vẽ các màn hình mới", () => {
  it.skipIf(ON_MODERN)("Tổng hợp, Kết chuyển và khóa sổ: bảng kỳ, xem trước kết chuyển, kiểm tra trước khóa", async () => {
    mockApi(routes());
    renderApp(<GeneralModule tab="closing" setTab={noop} go={noop} />);
    expect(await screen.findByText(F["/closing/preview"].lines[0].memo)).toBeTruthy();
    await waitFor(() => expect(screen.getAllByRole("button", { name: "Kiểm tra" }).length).toBe(12));
    await userEvent.setup().click(screen.getAllByRole("button", { name: "Kiểm tra" })[0]);
    expect(await screen.findByText(/Không có lỗi chặn khóa sổ|lỗi chặn khóa sổ/)).toBeTruthy();
    expect(screen.getByText(F["/periods/ID/pre-close-check"].checks[0].code)).toBeTruthy();
  });
  it("Báo cáo, Thuyết minh B09: bảng số liệu và mục chữ", async () => {
    mockApi(routes());
    renderApp(<ReportsModule tab="b09" setTab={noop} go={noop} />);
    expect(await screen.findByText(`1. ${F["/reports/notes-b09"].tables[0].title}`)).toBeTruthy();
  });
  it("Hệ thống: người dùng và vai trò", async () => {
    mockApi(routes());
    renderApp(<SystemModule tab="users" setTab={noop} go={noop} />);
    expect(await screen.findByText(F["/users"][0].username)).toBeTruthy();
    cleanup();
    mockApi(routes());
    renderApp(<SystemModule tab="roles" setTab={noop} go={noop} />);
    expect(await screen.findByText(F["/roles"][0].name)).toBeTruthy();
  });
  it("Tài sản: mọi thẻ vẽ được", async () => {
    for (const tab of ["flow", "fixed", "prepaid", "runs", "recon"]) {
      mockApi(routes());
      renderApp(<AssetsModule tab={tab} setTab={noop} go={noop} />);
      expect(await screen.findByRole("heading", { name: "Tài sản" })).toBeTruthy();
      cleanup();
    }
  });
  it.skipIf(ON_MODERN)("Tiền lương: bảng lương mở được chi tiết", async () => {
    mockApi(routes());
    renderApp(<PayrollModule tab="runs" setTab={noop} go={noop} />);
    const run = F["/payroll/runs"][0];
    await userEvent.setup().click(await screen.findByText(run.month));
    expect(await screen.findByText(new RegExp(`Bảng lương tháng ${run.month}`))).toBeTruthy();
    cleanup();
    for (const tab of ["employees", "setting", "flow"]) {
      mockApi(routes());
      renderApp(<PayrollModule tab={tab} setTab={noop} go={noop} />);
      expect(await screen.findByRole("heading", { name: "Tiền lương" })).toBeTruthy();
      cleanup();
    }
  });
  it("Đối chiếu ngân hàng và hóa đơn chờ nhập", async () => {
    mockApi(routes());
    renderApp(<BankRecView />);
    expect(await screen.findByText("Sổ tiền gửi")).toBeTruthy();
    await waitFor(() => expect(screen.getAllByRole("checkbox").length).toBeGreaterThan(0));
    cleanup();
    mockApi(routes());
    renderApp(<InboxView />);
    expect(await screen.findByText(/Chưa có dataset/)).toBeTruthy();
  });
});
