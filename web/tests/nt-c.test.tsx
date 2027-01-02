import { cleanup, fireEvent, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { OpenDebts, ReconPanel, RECON_MAX, RECON_MIN } from "../src/components/Recon";
import { CATALOG, mockApi, renderApp } from "./helpers";

afterEach(() => { cleanup(); localStorage.clear(); });

const docs = {
  account: "3311", object_code: "NCC1", object_name: "Công ty Bình Minh", as_of: "2026-12-22", owed_side: "credit",
  raises: [
    { doc_ref: "r1", account: "3311", object_code: "NCC1", date: "2026-11-05", due_date: "", voucher_no: "MH001", voucher_type: "PKT", invoice_no: "0000123", memo: "", amount: 5_000_000, offset: 2_000_000, open: 3_000_000 },
    { doc_ref: "r2", account: "3311", object_code: "NCC1", date: "2026-10-01", due_date: "", voucher_no: "MH000", voucher_type: "PKT", invoice_no: "", memo: "", amount: 1_000_000, offset: 1_000_000, open: 0 },
  ],
  settles: [],
};

describe("khung đối chiếu", () => {
  it("hiện chứng từ còn nợ; Thêm dòng trả đúng số còn nợ và không thêm lần hai", async () => {
    const calls = mockApi({ ...CATALOG, "GET /partners/open-docs": docs });
    const pick = vi.fn();
    renderApp(<OpenDebts account="3311" object="NCC1" name="Công ty Bình Minh" date="2026-12-22" onPick={pick} />);
    await waitFor(() => expect(screen.getByText("MH001")).toBeTruthy());
    expect(screen.queryByText("MH000")).toBeNull();
    const q = calls.find((c) => c.key === "GET /partners/open-docs")!.url.searchParams;
    expect([q.get("account"), q.get("object"), q.get("as_of")]).toEqual(["3311", "NCC1", "2026-12-22"]);
    fireEvent.click(screen.getByRole("button", { name: "Thêm dòng" }));
    expect(pick).toHaveBeenCalledWith(expect.objectContaining({ doc_ref: "r1", open: 3_000_000 }));
    expect((screen.getByRole("button", { name: "Đã thêm" }) as HTMLButtonElement).disabled).toBe(true);
  });

  it("chưa có tài khoản, đối tượng thì nhắc, không gọi lõi", () => {
    const calls = mockApi(CATALOG);
    renderApp(<OpenDebts account="" object="" name="" date="2026-12-22" hint="Chọn đối tượng" />);
    expect(screen.getByText("Chọn đối tượng")).toBeTruthy();
    expect(calls.some((c) => c.key === "GET /partners/open-docs")).toBe(false);
  });

  it("thanh chia đổi độ rộng bằng bàn phím, trong giới hạn", () => {
    mockApi(CATALOG);
    renderApp(<ReconPanel title="Đối chiếu công nợ" onClose={() => {}}><p>nội dung</p></ReconPanel>);
    const s = screen.getByRole("separator");
    const now = () => Number(s.getAttribute("aria-valuenow"));
    const w0 = now();
    fireEvent.keyDown(s, { key: "ArrowLeft" });
    expect(now()).toBe(w0 + 20);
    fireEvent.keyDown(s, { key: "Home" });
    expect(now()).toBe(RECON_MAX);
    fireEvent.keyDown(s, { key: "End" });
    expect(now()).toBe(RECON_MIN);
    fireEvent.keyDown(s, { key: "ArrowRight" });
    expect(now()).toBe(RECON_MIN);
  });
});
