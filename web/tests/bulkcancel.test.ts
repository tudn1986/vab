import { describe, expect, it } from "vitest";
import { cancelText, runBulkCancel } from "../src/bulk";

describe("hủy chứng từ mua bán hàng loạt", () => {
  it("hủy chứng từ mới nhất trước, bỏ qua chứng từ đã hủy, chứng từ lỗi không dừng loạt", async () => {
    const calls: string[] = [];
    const r = await runBulkCancel(
      [
        { id: "a", no: "BH001", date: "2026-03-01", active: true },
        { id: "b", no: "BH002", date: "2026-03-05", active: true },
        { id: "c", no: "BH003", date: "2026-03-03", active: false },
        { id: "d", no: "BH004", date: "2026-03-04", active: true },
      ],
      async (id) => {
        calls.push(id);
        if (id === "d") throw new Error("Đã tính giá vốn");
      },
    );
    expect(calls).toEqual(["b", "d", "a"]);
    expect(r.ok).toEqual(["BH002", "BH001"]);
    expect(r.skipped).toEqual(["BH003"]);
    expect(cancelText(r)).toBe("Đã hủy 2 chứng từ. Bỏ qua 1 chứng từ đã hủy trước đó. 1 chứng từ không hủy được:\nBH004: Đã tính giá vốn");
  });
});
