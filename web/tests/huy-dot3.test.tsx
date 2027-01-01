import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { DateReasonDialog } from "../src/components/DateReason";

afterEach(() => { cleanup(); vi.restoreAllMocks(); });

describe("hộp ngày và lý do", () => {
  it("chưa có lý do thì không bấm được; bấm thì gửi ngày và lý do đã bỏ khoảng trắng", async () => {
    const onOk = vi.fn(async () => {});
    render(<DateReasonDialog title="Lập chứng từ đảo cho PKT001" intro="x" ok="Lập và ghi sổ" withReason initialDate="2026-04-05" onOk={onOk} onClose={() => {}} />);
    const ok = screen.getByRole("button", { name: "Lập và ghi sổ" }) as HTMLButtonElement;
    expect(ok.disabled).toBe(true);
    fireEvent.change(screen.getByLabelText("Lý do"), { target: { value: "  nhập trùng " } });
    expect(ok.disabled).toBe(false);
    fireEvent.click(ok);
    await waitFor(() => expect(onOk).toHaveBeenCalledWith("2026-04-05", "nhập trùng"));
  });
  it("lỗi của máy chủ hiện trong hộp", async () => {
    const onOk = vi.fn(async () => { throw new Error("Kỳ của chứng từ PKT001 còn mở"); });
    render(<DateReasonDialog title="Sao chép" intro="x" ok="Lập nháp" withReason={false} initialDate="2026-04-01" onOk={onOk} onClose={() => {}} />);
    fireEvent.click(screen.getByRole("button", { name: "Lập nháp" }));
    await waitFor(() => expect(screen.getByText(/còn mở/)).toBeTruthy());
  });
});
