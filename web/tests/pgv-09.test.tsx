import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { useEffect } from "react";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { AskHost } from "../src/components/Ask";
import { EmployeesView, PayrollRuns } from "../src/modules/Payroll";
import { AttendanceScreen, buildDependent, DependentsPanel, PitScreen } from "../src/modules/PayrollMore";
import { AppProvider, useApp } from "../src/store";
import type { Me } from "../src/types";
import { CATALOG, fail, find, ME, mockApi } from "./helpers";

type Grants = { function: string; actions: number }[];
let bump = () => {};
function Bump() { const app = useApp(); useEffect(() => { bump = app.bump; }); return null; }
const show = (ui: React.ReactNode, grants?: Grants) => render(<AppProvider me={{ ...ME, is_admin: false, grants } as unknown as Me} company="Công ty thử" onLogout={() => {}}><Bump />{ui}<AskHost /></AppProvider>);

const line = (over: object = {}) => ({
  employee_id: 1, code: "NV1", name: "Nguyễn An", group: "admin", salary: 30000000, taxable_other: 0, exempt_other: 0, gross: 30000000, emp_bhxh: 0, emp_bhyt: 0, emp_bhtn: 0, union_due: 0, pit: 0,
  advance: 0, other_deduction: 0, net: 30000000, paid: 0, warnings: [], version: 1, edited_by: null, edited_at: null, suggested_salary: null, ...over,
});
const run = (lines: object[], over: object = {}) => ({
  id: 5, month: "2026-11", status: "draft", note: "", voucher_no: null, lines, totals: { gross: 30000000, net: 30000000, pit: 0, cost: 0, paid: 0, employees: lines.length }, payments: [], warnings: [], ...over,
});
const LIST = { "GET /payroll/runs": [{ id: 5, month: "2026-11", status: "draft", employees: 1, gross: 30000000, net: 30000000, paid: 0, voucher_no: null }], "GET /payroll/setting": {} };

beforeEach(() => { history.replaceState(null, "", "#/payroll/runs?thang=2026-11"); });
afterEach(() => { cleanup(); history.replaceState(null, "", "#/"); });

describe("VAB-WEB-010, VAB-WEB-006: hai người cùng sửa bảng lương", () => {
  it("gửi phiên bản đang xem; bị từ chối thì giữ số đang gõ, nêu người vừa sửa, xem được bản mới", async () => {
    let now = run([line()]);
    const calls = mockApi({ ...CATALOG, ...LIST, "GET /payroll/runs/5": () => now, "PUT /payroll/runs/5/lines/1": fail(409, "version_conflict", "Lan vừa sửa dòng lương này lúc 15:02.") });
    show(<PayrollRuns />);
    const box = (await screen.findByLabelText("Lương NV1")) as HTMLInputElement;
    fireEvent.change(box, { target: { value: "32.000.000" } });
    now = run([line({ salary: 31000000, version: 2, edited_by: "Lan" })]);
    fireEvent.click(await screen.findByRole("button", { name: "Lưu lương đã sửa" }));
    await waitFor(() => expect(find(calls, "PUT /payroll/runs/5/lines/1")).toHaveLength(1));
    expect(find(calls, "PUT /payroll/runs/5/lines/1")[0].body).toMatchObject({ salary: 32000000, expected_version: 1 });
    expect(await screen.findByText(/Lan vừa sửa lương dòng này thành 31\.000\.000/)).toBeTruthy();
    expect((screen.getByLabelText("Lương NV1") as HTMLInputElement).value).toBe("32.000.000");
    fireEvent.click(screen.getByRole("button", { name: "Xem bản mới" }));
    expect((screen.getByLabelText("Lương NV1") as HTMLInputElement).value).toBe("31.000.000");
    expect(screen.queryByText(/vừa sửa lương dòng này/)).toBeNull();
  });

  it("tải nền không đè ô đang gõ và báo ngay khi dòng đã đổi; giữ số của mình thì cất theo bản mới", async () => {
    let now = run([line()]);
    const calls = mockApi({ ...CATALOG, ...LIST, "GET /payroll/runs/5": () => now, "PUT /payroll/runs/5/lines/1": () => run([line({ salary: 32000000, version: 3 })]) });
    show(<PayrollRuns />);
    fireEvent.change(await screen.findByLabelText("Lương NV1"), { target: { value: "32.000.000" } });
    now = run([line({ salary: 31000000, version: 2, edited_by: "Lan" })]);
    act(() => bump());
    fireEvent.click(await screen.findByRole("button", { name: "Giữ số tôi nhập" }));
    expect((screen.getByLabelText("Lương NV1") as HTMLInputElement).value).toBe("32.000.000");
    fireEvent.click(screen.getByRole("button", { name: "Lưu lương đã sửa" }));
    await waitFor(() => expect(find(calls, "PUT /payroll/runs/5/lines/1")[0]?.body).toMatchObject({ salary: 32000000, expected_version: 2 }));
  });
});

describe("VAB-PAY-008, VAB-PAY-009: cảnh báo trước khi ghi sổ", () => {
  it("hiện cảnh báo bằng tiếng Việt, lấy được số đề nghị, phải đánh dấu đã xem mới ghi sổ", async () => {
    const doubt = "NV1: làm không đủ tháng, chưa có bảng công. Kiểm lại cột Lương.";
    const calls = mockApi({ ...CATALOG, ...LIST, "GET /payroll/runs/5": run([line({ warnings: ["partial_month"], suggested_salary: 8400000 })], { warnings: [doubt] }), "POST /payroll/runs/5/post": run([line()], { status: "posted" }) });
    show(<PayrollRuns />);
    expect(await screen.findByText(doubt)).toBeTruthy();
    expect(screen.getByText("Làm không đủ tháng, chưa có bảng công")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Lấy số đề nghị cho NV1" }));
    expect((screen.getByLabelText("Lương NV1") as HTMLInputElement).value).toBe("8.400.000");
    fireEvent.change(screen.getByLabelText("Lương NV1"), { target: { value: "" } });
    cleanup();
    show(<PayrollRuns />);
    fireEvent.click(await screen.findByRole("button", { name: "Ghi sổ" }));
    const dlg = (await screen.findByRole("button", { name: "Ghi sổ lương" })).closest("[role=dialog]") as HTMLElement;
    expect(within(dlg).getByText(doubt)).toBeTruthy();
    fireEvent.click(within(dlg).getByRole("button", { name: "Ghi sổ lương" }));
    expect(await within(dlg).findByRole("alert")).toBeTruthy();
    expect(find(calls, "POST /payroll/runs/5/post")).toHaveLength(0);
    fireEvent.click(within(dlg).getByLabelText("Đã xem, vẫn ghi sổ"));
    fireEvent.click(within(dlg).getByRole("button", { name: "Ghi sổ lương" }));
    await waitFor(() => expect(find(calls, "POST /payroll/runs/5/post")[0]?.body).toMatchObject({ acknowledge_warnings: true }));
  });
});

describe("VAB-WEB-016, VAB-PAY-003: nút và cột theo quyền", () => {
  const VIEW = (f: string) => [{ function: f, actions: 1 }];
  it("chỉ xem thì không có nút thêm nhân viên, lập bảng lương, sửa lương", async () => {
    mockApi({ ...CATALOG, ...LIST, "GET /payroll/employees": [], "GET /payroll/runs/5": run([line()]) });
    show(<EmployeesView />, VIEW("employees"));
    expect(await screen.findByText("Chưa có nhân viên trong bảng lương")).toBeTruthy();
    expect(screen.queryByRole("button", { name: /Thêm nhân viên/ })).toBeNull();
    cleanup();
    show(<PayrollRuns />, VIEW("payroll"));
    expect(await screen.findByText("Nguyễn An")).toBeTruthy();
    for (const name of [/Lập bảng lương/, "Ghi sổ", "Xóa", "Tính lại", "Lấy chấm công"]) expect(screen.queryByRole("button", { name })).toBeNull();
    expect(screen.queryByLabelText("Lương NV1")).toBeNull();
    cleanup();
    show(<EmployeesView />, [{ function: "employees", actions: 3 }]);
    expect(await screen.findByRole("button", { name: /Thêm nhân viên/ })).toBeTruthy();
  });

  it("người chấm công không thấy cột tiền, không có ô phụ cấp", async () => {
    const row = { employee_id: 1, code: "NV1", name: "Nguyễn An", month: "2026-11", std_days: "26", worked_days: "25", paid_leave_days: "0", ot_weekday_hours: "0", ot_rest_hours: "0", ot_holiday_hours: "0", night_hours: "0", note: "", warnings: [] };
    const calls = mockApi({ ...CATALOG, "GET /payroll/attendance": [row], "GET /payroll/employees": [], "PUT /payroll/attendance": row });
    show(<AttendanceScreen />, [{ function: "attendance", actions: 7 }]);
    fireEvent.click(await screen.findByRole("button", { name: "NV1" }));
    for (const t of ["Lương theo công", "Tiền làm thêm", "Phụ cấp"]) expect(screen.queryByText(t)).toBeNull();
    expect(screen.queryByLabelText("Phụ cấp chịu thuế")).toBeNull();
    fireEvent.click(await screen.findByRole("button", { name: "Cất" }));
    await waitFor(() => expect(find(calls, "PUT /payroll/attendance")[0]?.body).toMatchObject({ worked_days: "25", extra_taxable: 0 }));
  });
});

describe("VAB-PAY-002: hồ sơ lương", () => {
  it("ghi tháng giảm trừ ở nơi khác, giữ nguyên số giấy tờ, mã BHXH, ngày nghỉ việc", async () => {
    const emp = { id: 1, code: "NV1", name: "Nguyễn An", group: "admin", base_salary: 1, insurance_salary: 0, insured: false, unemployment: false, union_member: false, pit_mode: "progressive", tax_code: "", id_number: "001215000001", bhxh_no: "0123456789", start_date: "2026-01-01", end_date: "2026-11-20", dependents: 0, active: true, note: "", deduct_elsewhere_from: null };
    const calls = mockApi({ ...CATALOG, "GET /payroll/employees": [emp], "GET /payroll/employees/1": { dependents: [] }, "PUT /payroll/employees/1": emp });
    show(<EmployeesView />);
    fireEvent.click(await screen.findByRole("button", { name: "NV1" }));
    const m = await screen.findByLabelText("Giảm trừ bản thân ở nơi khác từ tháng");
    fireEvent.change(m, { target: { value: "2026-03" } });
    fireEvent.blur(m);
    fireEvent.click(screen.getByRole("button", { name: "Cất" }));
    await waitFor(() => expect(find(calls, "PUT /payroll/employees/1")[0]?.body).toMatchObject({ deduct_elsewhere_from: "2026-03", id_number: "001215000001", bhxh_no: "0123456789", end_date: "2026-11-20" }));
  });
});

describe("VAB-PAY-011: người phụ thuộc", () => {
  it("kết thúc giảm trừ từ một tháng thay vì xóa", async () => {
    const dep = { id: 7, name: "Nguyễn Bé", relation: "con", birth_date: "", tax_code: "", id_type: "cccd", id_number: "001215000001", from_month: "2026-01", to_month: null };
    const calls = mockApi({ ...CATALOG, "GET /payroll/employees/1": { dependents: [dep] }, "PUT /payroll/dependents/7": {} });
    show(<DependentsPanel empId={1} />);
    fireEvent.click(await screen.findByRole("button", { name: "Sửa Nguyễn Bé" }));
    const to = screen.getByLabelText("Đến tháng");
    fireEvent.change(to, { target: { value: "2026-11" } });
    fireEvent.blur(to);
    fireEvent.click(screen.getByRole("button", { name: "Cất người phụ thuộc" }));
    await waitFor(() => expect(find(calls, "PUT /payroll/dependents/7")[0]?.body).toMatchObject({ name: "Nguyễn Bé", relation: "con", id_type: "cccd", from_month: "2026-01", to_month: "2026-11" }));
  });
  it("loại giấy tờ gửi đúng mã của lõi", () => {
    expect(buildDependent({ name: "An", relation: "Con", birth: "", tax: "", idNo: "001215000001", from: "2026-01", to: "" })).toMatchObject({ id_type: "cccd" });
  });
});

describe("VAB-PAY-002: xác nhận số tháng giảm trừ bản thân", () => {
  it("nêu người chưa xác nhận, cảnh báo vượt 12 tháng, gửi số tháng đã nhập", async () => {
    const year = new Date().getFullYear();
    const m = { employee_id: 1, code: "NV1", name: "Nguyễn An", authorized: true, paid_months: 7, deducted_months: 7, months_elsewhere: 0, income_elsewhere: 0, tax_elsewhere: 0, confirmed_months: null, confirmed_by: null, confirmed_at: null, warnings: ["unconfirmed"] };
    const calls = mockApi({
      ...CATALOG, "GET /payroll/pit-year": [], "GET /payroll/employees": [], "GET /payroll/pit-authorizations": { year, employee_ids: [1] }, "GET /payroll/pit-months": { year, rows: [m] }, "PUT /payroll/pit-months": { year, rows: [] },
      "GET /payroll/pit-settlement": { year, params_changed: false, rows: [{ code: "NV1", name: "Nguyễn An", income: 1, insurance: 0, deduction: 0, taxable: 0, tax_due: 0, withheld: 0, balance: 0, own_months: 7, confirmed: false }], totals: { people: 1, tax_due: 0, withheld: 0, payable: 0, overpaid: 0 } },
    });
    show(<PitScreen />);
    fireEvent.click(await screen.findByRole("button", { name: "Quyết toán thay" }));
    expect(await screen.findByText(/1 người ủy quyền chưa xác nhận số tháng/)).toBeTruthy();
    fireEvent.click(await screen.findByRole("button", { name: "Xác nhận số tháng NV1" }));
    fireEvent.change(screen.getByLabelText("Số tháng giảm trừ tại đơn vị"), { target: { value: "12" } });
    fireEvent.change(screen.getByLabelText("Số tháng đã giảm trừ ở nơi khác"), { target: { value: "5" } });
    expect(screen.getByText(/Tổng 17 tháng, vượt 12/)).toBeTruthy();
    const dlg = screen.getByLabelText("Số tháng giảm trừ tại đơn vị").closest("[role=dialog]") as HTMLElement;
    fireEvent.click(within(dlg).getByRole("button", { name: "Cất" }));
    await waitFor(() => expect(find(calls, "PUT /payroll/pit-months")[0]?.body).toEqual({ year, employee_id: 1, confirmed_months: 12, months_elsewhere: 5, income_elsewhere: 0, tax_elsewhere: 0 }));
  });
});

describe("Quyết định 31/12/2026: kế toán quyết bảo hiểm và mã số thuế", () => {
  const ins = { insured: true, unemployment: true, insurance_salary: 5310000, base_social: 5310000, base_unemployment: 5310000, emp_bhxh: 424800, emp_bhyt: 79650, emp_bhtn: 53100, er_bhxh: 929250, er_tnld: 0, er_bhyt: 159300, er_bhtn: 53100, er_kpcd: 106200 };
  const open = async (l: object, put = "PUT /payroll/runs/5/lines/1/insurance") => {
    const calls = mockApi({ ...CATALOG, ...LIST, "GET /payroll/runs/5": run([line(l)]), [put]: run([line({ ...l, insured: false, version: 2, warnings: ["insurance_manual"] })]) });
    show(<PayrollRuns />);
    fireEvent.click(await screen.findByRole("button", { name: "Bảo hiểm của NV1" }));
    const dlg = (await screen.findByRole("button", { name: "Cất bảo hiểm" })).closest("[role=dialog]") as HTMLElement;
    return { calls, dlg, put };
  };

  it("bỏ tính bảo hiểm một người trong tháng, dòng ghi rõ do kế toán nhập", async () => {
    const { calls, dlg, put } = await open(ins);
    fireEvent.click(within(dlg).getByLabelText("Không tính bảo hiểm tháng này"));
    fireEvent.click(within(dlg).getByRole("button", { name: "Cất bảo hiểm" }));
    await waitFor(() => expect(find(calls, put)[0]?.body).toEqual({ manual: { insured: false }, expected_version: 1 }));
    expect(await screen.findByText("Bảo hiểm do kế toán nhập")).toBeTruthy();
  });

  it("nhập số tiền theo thông báo BHXH; ô để trống thì VAB tính", async () => {
    const { calls, dlg, put } = await open(ins);
    fireEvent.click(within(dlg).getByLabelText("Kế toán nhập"));
    fireEvent.change(within(dlg).getByLabelText("BHXH người lao động"), { target: { value: "500.001" } });
    fireEvent.change(within(dlg).getByLabelText("BHYT người lao động"), { target: { value: "" } });
    fireEvent.click(within(dlg).getByRole("button", { name: "Cất bảo hiểm" }));
    await waitFor(() => expect(find(calls, put)).toHaveLength(1));
    expect(find(calls, put)[0].body).toMatchObject({ manual: { insured: true, unemployment: true, insurance_salary: 5310000, emp_bhxh: 500001, emp_bhyt: null, er_bhxh: 929250 }, expected_version: 1 });
  });

  it("đổi mức lương đóng thì các ô tiền để VAB tính lại; trả về theo hồ sơ được", async () => {
    const { calls, dlg, put } = await open({ ...ins, warnings: ["insurance_manual"] });
    fireEvent.change(within(dlg).getByLabelText("Lương đóng bảo hiểm tháng này"), { target: { value: "6.000.000" } });
    expect((within(dlg).getByLabelText("BHXH người lao động") as HTMLInputElement).value).toBe("");
    fireEvent.click(within(dlg).getByLabelText("Theo hồ sơ, VAB tính"));
    fireEvent.click(within(dlg).getByRole("button", { name: "Cất bảo hiểm" }));
    await waitFor(() => expect(find(calls, put)[0]?.body).toEqual({ manual: null, expected_version: 1 }));
  });

  it("hồ sơ lương có ô số định danh cá nhân", async () => {
    const emp = { id: 1, code: "NV1", name: "Nguyễn An", group: "admin", base_salary: 1, insurance_salary: 5310000, insured: true, unemployment: true, union_member: false, pit_mode: "progressive", tax_code: "", id_number: "", bhxh_no: "", start_date: "2026-01-01", end_date: null, dependents: 0, active: true, note: "" };
    const calls = mockApi({ ...CATALOG, "GET /payroll/employees": [emp], "GET /payroll/employees/1": { ...emp, dependents: [] }, "PUT /payroll/employees/1": emp });
    show(<EmployeesView />);
    fireEvent.click(await screen.findByText("NV1"));
    fireEvent.change(await screen.findByLabelText("Số định danh cá nhân"), { target: { value: " 001099012345 " } });
    fireEvent.click(screen.getByRole("button", { name: "Cất" }));
    await waitFor(() => expect(find(calls, "PUT /payroll/employees/1")[0]?.body).toMatchObject({ id_number: "001099012345" }));
  });
});
