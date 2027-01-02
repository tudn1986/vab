import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { OpenBackup } from "../src/components/OpenBackup";
import { AutoBackup } from "../src/components/AutoBackup";
import { localName, parseBackupName } from "../src/backup";

process.env.TZ = "UTC";
const json = (v: unknown) => new Response(JSON.stringify(v), { status: 200, headers: { "Content-Type": "application/json" } });
afterEach(() => { cleanup(); vi.unstubAllGlobals(); });

const out = { status: "done", code: "cty-a", name: "Cty", id: null, vouchers: 3, last_voucher_date: "2026-12-01", current_vouchers: null, current_last_voucher_date: null };

describe("sao lưu", () => {
  it("đọc tên tệp có hậu tố", () => {
    expect(parseBackupName("cty-a-20261222-2338-before-migrate-v54.vab")?.code).toBe("cty-a");
    expect(localName("a-b-20261223-1110.vab")).toBe("a-b-20261223-1110.vab");
  });

  it("chọn tệp là mở được, không hỏi gì", async () => {
    const calls: string[] = [];
    vi.stubGlobal("fetch", vi.fn(async (u: string) => { calls.push(u); return json(out); }));
    const done = vi.fn();
    render(<OpenBackup onDone={done} />);
    fireEvent.change(screen.getByLabelText("Tệp sao lưu"), { target: { files: [new File(["x"], "cty-a-20261223-1110.vab")] } });
    await waitFor(() => expect(done).toHaveBeenCalledWith("cty-a"));
    expect(calls).toEqual(["/api/v1/setup/restore?name=cty-a-20261223-1110.vab"]);
  });

  it("trùng mã thì hỏi; giữ cả hai", async () => {
    const bodies: unknown[] = [];
    vi.stubGlobal("fetch", vi.fn(async (u: string, o: RequestInit) => {
      if (u.startsWith("/api/v1/setup/restore?")) return json({ ...out, status: "conflict", id: "abc", current_vouchers: 5 });
      bodies.push([u, JSON.parse(o.body as string)]);
      return json({ ...out, code: "cty-a-2" });
    }));
    const done = vi.fn();
    render(<OpenBackup onDone={done} />);
    fireEvent.change(screen.getByLabelText("Tệp sao lưu"), { target: { files: [new File(["x"], "a.vab")] } });
    fireEvent.click(await screen.findByText("Giữ cả hai"));
    await waitFor(() => expect(done).toHaveBeenCalledWith("cty-a-2"));
    expect(bodies).toEqual([["/api/v1/setup/restore/abc", { mode: "keep_both", username: "", password: "" }]]);
  });

  it("cất giờ sao lưu hằng ngày", async () => {
    const sent: unknown[] = [];
    const cfg = { mode: "hours", every_hours: 4, daily_time: "18:00", tz_offset_min: 420, copy_dir: "", last_file: null, last_at: null, error: null };
    vi.stubGlobal("fetch", vi.fn(async (_u: string, o: RequestInit) => { if (o.method === "PUT") sent.push(JSON.parse(o.body as string)); return json(cfg); }));
    render(<AutoBackup refresh={0} onMade={() => undefined} />);
    fireEvent.change(await screen.findByLabelText("Thời gian sao lưu"), { target: { value: "daily" } });
    fireEvent.change(screen.getByLabelText("Giờ sao lưu"), { target: { value: "17:30" } });
    fireEvent.click(screen.getByText("Cất cấu hình"));
    await waitFor(() => expect(sent).toHaveLength(1));
    expect(sent[0]).toMatchObject({ mode: "daily", daily_time: "17:30", tz_offset_min: 0 });
  });
});
