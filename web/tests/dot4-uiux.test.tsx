import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { readFileSync } from "node:fs";
import { afterEach, describe, expect, it, vi } from "vitest";
import { autoLabels, linkLabels } from "../src/autolabel";
import { AskHost } from "../src/components/Ask";
import { toast, ToastHost } from "../src/components/Toast";
import { TradeForm } from "../src/components/TradeForm";
import { VoucherForm } from "../src/components/VoucherForm";
// @ts-expect-error công cụ viết bằng JavaScript thuần, không có khai báo kiểu
import { check, contrast, duplicates, lowContrast, rawValues } from "../tools/check-ui.mjs";
import { CATALOG, mockApi, renderApp } from "./helpers";

afterEach(() => { cleanup(); vi.useRealTimers(); });

describe("kiểm tự động khi dựng", () => {
  it("mã hiện tại đúng quy tắc; npm run build chạy phần kiểm trước", () => {
    expect(check().bad).toEqual([]);
    expect(JSON.parse(readFileSync("package.json", "utf8")).scripts.build).toMatch(/^node tools\/check-ui\.mjs && /);
  });
  it("bắt lớp trùng tên, kể cả thuộc tính gộp; khối bổ sung thuộc tính khác, khối trong @media thì không tính", () => {
    expect(duplicates(".kpis { gap: 4px; }\n.kpis { gap: 8px; }")).toHaveLength(1);
    expect(duplicates(".a { padding-top: 4px; } .a { padding: 8px; }")).toHaveLength(1);
    expect(duplicates(".a { gap: 4px; } .a { color: red; } @media print { .a { gap: 0; } }")).toEqual([]);
  });
  it("bắt màu, cỡ chữ, z-index viết thẳng ngoài :root", () => {
    const root = ":root { --x: #123456; }\n";
    expect(rawValues(root + ".a { color: #fff; font-size: 11px; z-index: 50; }")).toHaveLength(3);
    expect(rawValues(root + ".a { color: var(--x); z-index: 0; } @media print { .b { font-size: 10.5px; } }")).toEqual([]);
  });
  it("bắt cặp màu dưới 4,5:1", () => {
    expect(contrast("#000000", "#ffffff")).toBeCloseTo(21, 1);
    const css = readFileSync("src/styles.css", "utf8");
    expect(lowContrast(css)).toEqual([]);
    expect(lowContrast(css.replace(/--faint: #[0-9a-f]{6}/, "--faint: #a7b2ba")).length).toBeGreaterThan(0);
  });
});

describe("nhãn và ô nhập", () => {
  it("nối nhãn với ô ngay sau; giữ nhãn đã nối, nhãn bao ô; ô đổi thì nối lại", () => {
    const r = render(<div><label>Lý do</label><input data-testid="a" /><label>Ngày</label><span><button>x</button><input data-testid="b" /></span><label>Chỉ chữ</label><label><input type="checkbox" /> Chọn</label></div>);
    expect(linkLabels(r.container)).toBe(2);
    expect(screen.getByLabelText("Lý do")).toBe(screen.getByTestId("a"));
    expect(screen.getByLabelText("Ngày")).toBe(screen.getByTestId("b"));
    expect(linkLabels(r.container)).toBe(0);
    screen.getByTestId("a").remove();
    linkLabels(r.container);
    expect(screen.getByText("Lý do").getAttribute("for")).toBeNull();
  });
  it("form phiếu chi, chứng từ mua: ô nào có nhãn trước nó đều đọc được tên", async () => {
    mockApi({ ...CATALOG, "GET /company": {}, "GET /vouchers/next-no": { voucher_no: "PC001" }, "GET /cash-items": [], "GET /dimensions": [], "GET /currencies": [] });
    const stop = autoLabels();
    renderApp(<><VoucherForm target={{ type: "PC" }} /><TradeForm target={{ kind: "purchase" }} /><AskHost /></>);
    await screen.findAllByDisplayValue("PC001");
    await waitFor(() => {
      const free = [...document.querySelectorAll<HTMLLabelElement>(".vgeneral label")].filter((l) => l.textContent!.trim() && !l.htmlFor && !l.querySelector("input"));
      expect(free.map((l) => l.textContent)).toEqual([]);
    });
    expect((screen.getAllByLabelText("Lý do chi")[0] as HTMLElement).tagName).toBe("INPUT");
    stop();
  });
});

describe("thông báo", () => {
  it("báo lỗi ở lại tới khi đóng; báo thường tự ẩn, dừng đếm khi rê chuột", () => {
    vi.useFakeTimers();
    render(<ToastHost />);
    act(() => { toast("Đã cất"); toast("Không cất được", "err"); toast("Không cất được", "err"); });
    expect(screen.getAllByText("Không cất được")).toHaveLength(1);
    fireEvent.mouseEnter(screen.getByText("Đã cất").parentElement!);
    act(() => { vi.advanceTimersByTime(20000); });
    expect(screen.getByText("Đã cất")).toBeTruthy();
    fireEvent.mouseLeave(screen.getByText("Đã cất").parentElement!);
    act(() => { vi.advanceTimersByTime(4100); });
    expect(screen.queryByText("Đã cất")).toBeNull();
    expect(screen.getByRole("alert").textContent).toContain("Không cất được");
    fireEvent.click(screen.getByRole("button", { name: "Đóng thông báo" }));
    expect(screen.queryByText("Không cất được")).toBeNull();
  });
});
