import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { HelpModule } from "../src/modules/Help";
import { HELP_GROUPS, HELP_TOPICS, topicForModule } from "../src/help/content";
import { MODULES } from "../src/components/Shell";

describe("Hướng dẫn sử dụng", () => {
  afterEach(cleanup);
  it("mỗi phân hệ nghiệp vụ có bài hướng dẫn riêng, mọi bài thuộc một nhóm và id không trùng", () => {
    for (const m of MODULES.filter((x) => x.id !== "dashboard" && x.id !== "help")) expect(topicForModule(m.id)).toBe(m.id);
    expect(topicForModule("dashboard")).toBe("start");
    expect(new Set(HELP_TOPICS.map((t) => t.id)).size).toBe(HELP_TOPICS.length);
    for (const t of HELP_TOPICS) expect(HELP_GROUPS).toContain(t.group);
    expect(MODULES.some((m) => m.id === "help")).toBe(true);
  });

  it("mở bài theo tab, bấm mục lục đổi bài, nút Mở màn hình đi đúng phân hệ", () => {
    const setTab = vi.fn(), go = vi.fn();
    render(<HelpModule tab="buy" setTab={setTab} go={go} />);
    expect(screen.getByRole("heading", { level: 2, name: "Mua hàng" })).toBeTruthy();
    expect(screen.getByRole("heading", { level: 3, name: "Giới hạn hiện có" })).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Công việc cuối kỳ" }));
    expect(setTab).toHaveBeenCalledWith("closing");
    fireEvent.click(screen.getByRole("button", { name: /Hóa đơn chờ nhập/ }));
    expect(go).toHaveBeenCalledWith("buy", "inbox");
  });

  it("tìm không dấu vẫn ra bài, chủ đề lạ thì mở bài Bắt đầu", () => {
    render(<HelpModule tab="khong-co" setTab={() => undefined} go={() => undefined} />);
    expect(screen.getByRole("heading", { level: 2, name: "Bắt đầu với VAB" })).toBeTruthy();
    fireEvent.change(screen.getByLabelText("Tìm trong hướng dẫn"), { target: { value: "khau hao" } });
    expect(screen.getByRole("button", { name: "Tài sản cố định, công cụ dụng cụ" })).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Tiền gửi ngân hàng" })).toBeNull();
  });
});
