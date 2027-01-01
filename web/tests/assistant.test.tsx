import { afterEach, describe, expect, it } from "vitest";
import { cleanup, fireEvent, screen, waitFor } from "@testing-library/react";
import { AssistantPanel } from "../src/components/Assistant";
import { CATALOG, find, mockApi, renderApp } from "./helpers";

const STATUS = {
  enabled: true, configured: true, provider: "openai", model: "mo-hinh-thu", can_use: true, can_skills: true, can_create_skill: true,
  can_approve: false, is_admin: false, monthly_token_quota: 0, tokens_this_month: 0, max_drafts_per_turn: 20,
};

const preview = (blocking: boolean) => ({
  id: 9, turn_id: 5, conversation_id: 1, kind: "voucher", status: "open", created_at: "2026-12-16T10:00:00+07:00",
  payload: {
    kind: "voucher", title: "Hạch toán lương tháng 11", invoices: [], file_sha: ["abc"], skill: "hach-toan-luong@1.0.0", preview_only: false,
    checks: [{ code: "ky_mo", ok: !blocking, note: blocking ? "Kỳ 11/2026 đã khóa" : "Kỳ đang mở", blocking: true }],
    vouchers: [{ voucher_type: "PKT", date: "2026-11-30", memo: "Lương tháng 11", object: "", total: 15000000,
      lines: [{ debit: "6421", credit: "334", amount: 15000000, source: "T1:Luong!H45", memo: "", debit_object: "", credit_object: "" }] }],
  },
});

function routes(blocking = false) {
  return {
    ...CATALOG,
    "GET /ai/status": STATUS,
    "GET /ai/conversations": [],
    "GET /ai/skills": [{ id: 3, name: "hach-toan-luong", version: "1.0.0", scope: "system", status: "active", description: "Hạch toán bảng lương" }],
    "POST /ai/conversations": { id: 1 },
    "POST /ai/conversations/1/turns": { turn_id: 5 },
    "GET /ai/turns/5": { turn: { id: 5, status: "done" }, calls: [] },
    "GET /ai/conversations/1": {
      id: 1, files: [], running_turn: null, previews: [preview(blocking)],
      messages: [
        { id: 1, role: "user", text: "Hạch toán lương", turn_id: null, payload: {}, created_at: "" },
        { id: 2, role: "assistant", text: "Đây là bản xem trước.", turn_id: 5, payload: { previews: [9], skill: "hach-toan-luong@1.0.0" }, created_at: "" },
      ],
    },
    "POST /ai/previews/9/draft": { drafts: [{ id: 1, voucher_id: "v1", preview_id: 9 }], errors: [] },
  };
}

afterEach(cleanup);

describe("khung Trợ lý AI", () => {
  it("báo chưa bật khi Quản trị chưa cấu hình", async () => {
    mockApi({ ...CATALOG, "GET /ai/status": { ...STATUS, enabled: false } });
    renderApp(<AssistantPanel onClose={() => {}} context={{ module: "cash", hash: "" }} />);
    expect(await screen.findByText(/chưa bật cho dữ liệu này/)).toBeTruthy();
  });

  it("mở khung không làm ứng dụng lỗi hiển thị ở trình duyệt mà scrollIntoView trả về Promise", async () => {
    const old = Element.prototype.scrollIntoView;
    Element.prototype.scrollIntoView = (() => Promise.resolve()) as never;
    try {
      mockApi(routes());
      renderApp(<AssistantPanel onClose={() => {}} context={{ module: "cash", hash: "" }} />);
      fireEvent.change(await screen.findByLabelText("Câu hỏi cho trợ lý"), { target: { value: "Chào" } });
      fireEvent.click(screen.getByText("Gửi"));
      expect(await screen.findByText("Đây là bản xem trước.")).toBeTruthy();
      expect(screen.queryByText("VAB gặp lỗi hiển thị")).toBeNull();
    } finally { Element.prototype.scrollIntoView = old; }
  });

  it("gửi câu hỏi, hiện bản xem trước có ô nguồn và tạo nháp khi bấm", async () => {
    const calls = mockApi(routes());
    renderApp(<AssistantPanel onClose={() => {}} context={{ module: "payroll", hash: "#/payroll/runs" }} />);
    const box = await screen.findByLabelText("Câu hỏi cho trợ lý");
    fireEvent.change(box, { target: { value: "Hạch toán lương" } });
    fireEvent.click(screen.getByText("Gửi"));
    expect(await screen.findByText("T1:Luong!H45")).toBeTruthy();
    const turn = find(calls, "POST /ai/conversations/1/turns")[0];
    expect(turn.body.context.man_hinh).toBe("payroll");
    fireEvent.click(screen.getByText("Tạo nháp"));
    await waitFor(() => expect(find(calls, "POST /ai/previews/9/draft").length).toBe(1));
  });

  it("khóa nút Tạo nháp khi còn kiểm tra chặn", async () => {
    mockApi(routes(true));
    renderApp(<AssistantPanel onClose={() => {}} context={{ module: "payroll", hash: "" }} />);
    fireEvent.change(await screen.findByLabelText("Câu hỏi cho trợ lý"), { target: { value: "Hạch toán lương" } });
    fireEvent.click(screen.getByText("Gửi"));
    expect(await screen.findByText(/Kỳ 11\/2026 đã khóa/)).toBeTruthy();
    expect((screen.getByText("Tạo nháp") as HTMLButtonElement).disabled).toBe(true);
  });

  it("gõ / để chọn kỹ năng", async () => {
    const calls = mockApi(routes());
    renderApp(<AssistantPanel onClose={() => {}} context={{ module: "payroll", hash: "" }} />);
    const box = await screen.findByLabelText("Câu hỏi cho trợ lý");
    await waitFor(() => expect(find(calls, "GET /ai/skills").length).toBe(1));
    fireEvent.change(box, { target: { value: "/luong" } });
    fireEvent.click(await screen.findByRole("option", { name: /hach-toan-luong/ }));
    expect(screen.getByText("/hach-toan-luong@1.0.0")).toBeTruthy();
  });
});
