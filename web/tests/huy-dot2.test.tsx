import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { AUDIT_KIND, auditDetail } from "../src/audit";
import { snapshotLines } from "../src/components/History";
import { RowMenu } from "../src/components/RowMenu";

afterEach(() => { cleanup(); vi.restoreAllMocks(); });

describe("lịch sử chứng từ", () => {
  it("đọc ảnh chụp thành dòng Nợ/Có", () => {
    const s = JSON.stringify({ voucher: { voucher_no: "PKT2603-011", posting_date: "2026-03-30", memo: "Dịch vụ" }, object: "NCC01 Công ty A",
      lines_text: [{ debit_account: "6427", credit_account: "331", amount: 25000000, memo: "Phí" }] });
    const l = snapshotLines(s);
    expect(l[0]).toContain("PKT2603-011");
    expect(l[1]).toMatch(/^Nợ 6427 \/ Có 331: 25\.000\.000 \(Phí\)$/);
    expect(snapshotLines("không phải JSON")).toEqual([]);
  });
  it("hành động bằng tiếng Việt, bỏ mã băm", () => {
    expect(AUDIT_KIND.voucher_copied).toBe("Lập bằng sao chép");
    expect(auditDetail("nhập trùng | sha256:" + "a".repeat(64))).toBe("nhập trùng");
  });
});

describe("cột Thao tác", () => {
  it("mục không dùng được thì mờ và nói lý do; Shift+F10 mở menu", () => {
    const run = vi.fn();
    render(<RowMenu label="PC001" items={[{ label: "Sao chép", run }, { label: "Sửa", disabled: "bỏ ghi trước" }]} />);
    const btn = screen.getByRole("button", { name: "Thao tác với PC001" });
    fireEvent.keyDown(btn, { key: "F10", shiftKey: true });
    const edit = screen.getByRole("menuitem", { name: /Sửa/ });
    expect((edit as HTMLButtonElement).disabled).toBe(true);
    expect(edit.textContent).toContain("bỏ ghi trước");
    fireEvent.click(screen.getByRole("menuitem", { name: "Sao chép" }));
    expect(run).toHaveBeenCalledOnce();
    expect(screen.queryByRole("menu")).toBeNull();
  });
});
