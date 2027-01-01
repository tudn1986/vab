import { describe, expect, it } from "vitest";
import { METHOD_LABEL, picksBody } from "../src/modules/FxIssue";

describe("tính tỷ giá xuất quỹ (TM05)", () => {
  it("dựng thân chọn chứng từ gốc theo đơn vị nhỏ nhất, bỏ ô trống và số 0", () => {
    const b = picksBody("e1:2", { "a:1": "30", "b:1": "", "c:1": "0", "d:1": "20,5" }, 2, 5050);
    expect(b).toEqual({ line: "e1:2", picks: [{ source: "a:1", original: 3000 }, { source: "d:1", original: 2050 }] });
  });

  it("báo lỗi khi số âm, sai hoặc vượt nguyên tệ của dòng chi", () => {
    expect(picksBody("e1:2", { "a:1": "-1" }, 2, 5000)).toMatch(/không âm/);
    expect(picksBody("e1:2", { "a:1": "abc" }, 2, 5000)).toMatch(/không âm/);
    expect(picksBody("e1:2", { "a:1": "30", "b:1": "21" }, 2, 5000)).toMatch(/vượt/);
    expect(picksBody("e1:2", {}, 0, 50)).toEqual({ line: "e1:2", picks: [] });
  });

  it("có nhãn cho hai phương pháp", () => {
    expect(METHOD_LABEL.weighted_average).toMatch(/Bình quân/);
    expect(METHOD_LABEL.specific_identification).toBe("Đích danh");
  });
});
