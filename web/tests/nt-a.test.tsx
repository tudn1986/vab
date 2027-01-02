import { cleanup, render } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { navBlocked, setBaseTitle, useDocTitle, useEscape, useNavGuard } from "../src/a11y";

afterEach(() => { cleanup(); vi.restoreAllMocks(); });

describe("CS-02 phím tắt chỉ cho lớp trên cùng", () => {
  it("lớp mở sau cùng mới là lớp trên cùng; đóng nó thì lớp dưới nhận lại", () => {
    const tops: Record<string, () => boolean> = {};
    function L({ n }: { n: string }) { tops[n] = useEscape(() => {}); return null; }
    const r = render(<><L n="a" /><L n="b" /></>);
    expect(tops.a()).toBe(false);
    expect(tops.b()).toBe(true);
    r.rerender(<><L n="a" /></>);
    expect(tops.a()).toBe(true);
  });
  it("hộp hỏi lại đang mở thì form phía sau không nhận phím", () => {
    const tops: Record<string, () => boolean> = {};
    function L() { tops.a = useEscape(() => {}); return null; }
    render(<><L /><div className="overlay ask" /></>);
    expect(tops.a()).toBe(false);
  });
});

describe("CS-04 màn nhập trực tiếp báo còn phần chưa ghi", () => {
  it("chỉ chặn khi màn còn mở và có phần chưa ghi", () => {
    function G({ on }: { on: boolean }) { useNavGuard(() => on, "Số dư chưa ghi"); return null; }
    const r = render(<G on={false} />);
    expect(navBlocked()).toBeNull();
    r.rerender(<G on />);
    expect(navBlocked()).toBe("Số dư chưa ghi");
    r.unmount();
    expect(navBlocked()).toBeNull();
  });
});

describe("CS-13 tên thẻ trình duyệt", () => {
  it("chứng từ đang mở đặt tên thẻ, đóng thì về tên phân hệ", () => {
    setBaseTitle("Tiền mặt · MAU · VAB Kế toán");
    expect(document.title).toBe("Tiền mặt · MAU · VAB Kế toán");
    function T() { useDocTitle("PC00075 · Phiếu chi · MAU"); return null; }
    const r = render(<T />);
    expect(document.title).toBe("PC00075 · Phiếu chi · MAU");
    r.unmount();
    expect(document.title).toBe("Tiền mặt · MAU · VAB Kế toán");
  });
});
