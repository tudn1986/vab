import { useState } from "react";
import { api, ApiError } from "../api";
import { dmy, isoToday, moneyZ } from "../format";
import { useLoad } from "../store";
import { CheckDialog, type ClosingPreview, type Period, type PreClose } from "./Closing";

export type StepState = "done" | "todo" | "warn" | "none" | "unknown";
export interface Step { id: string; label: string; state: StepState; note: string; go: string; act: string }

export function monthsOf(p: { start: string; end: string }): string[] {
  const out: string[] = [];
  let [y, m] = p.start.split("-").map(Number);
  const end = p.end.slice(0, 7);
  for (let i = 0; i < 24; i++) { const k = `${y}-${String(m).padStart(2, "0")}`; if (k > end) break; out.push(k); m++; if (m > 12) { m = 1; y++; } }
  return out;
}
export function defaultPeriod(list: Period[], today = isoToday()): Period | undefined {
  const d = new Date(`${today}T00:00:00Z`); d.setUTCDate(d.getUTCDate() - 15);
  const at = d.toISOString().slice(0, 10);
  const all = [...list].sort((a, b) => a.start.localeCompare(b.start));
  return all.find((p) => p.start <= at && p.end >= at) ?? all.filter((p) => p.start <= today).pop() ?? all[0];
}

type Get = <T>(path: string, q?: Record<string, string>) => Promise<T>;
const mm = (k: string) => k.split("-").reverse().join("/");
const month = (xs: string[]) => xs.map(mm).join(", ");

export async function loadSteps(p: Period, get: Get = (path, q) => api.get(path, q)): Promise<Step[]> {
  const ms = monthsOf(p);
  const step = async (id: string, label: string, go: string, act: string, f: () => Promise<[StepState, string]>): Promise<Step> => {
    try { const [state, note] = await f(); return { id, label, go, act, state, note }; }
    catch (e) { return { id, label, go, act, state: "unknown", note: e instanceof ApiError && e.status === 403 ? "Bạn không có quyền xem phần này." : "Chưa đọc được trạng thái." }; }
  };
  return Promise.all([
    step("assets", "Khấu hao, phân bổ", "/assets/runs", "Mở Khấu hao", async () => {
      const runs = await get<{ month: string; total: number }[]>("/assets/runs");
      const miss = ms.filter((m) => !runs.some((r) => r.month === m));
      if (!miss.length) return ["done", `Đã ghi ${moneyZ(runs.filter((r) => ms.includes(r.month)).reduce((s, r) => s + r.total, 0))}`];
      const pv = await Promise.all(miss.map((m) => get<{ lines: unknown[] }>("/assets/runs/preview", { month: m })));
      const need = miss.filter((_, i) => pv[i].lines.length > 0);
      return need.length ? ["todo", `Chưa tính tháng ${month(need)}`] : ["none", "Không có tài sản, công cụ cần tính"];
    }),
    step("payroll", "Bảng lương", "/payroll/runs", "Mở Bảng lương", async () => {
      const runs = await get<{ month: string; status: string }[]>("/payroll/runs");
      const of = (m: string) => runs.filter((r) => r.month === m && r.status !== "cancelled");
      const none = ms.filter((m) => !of(m).length), draft = ms.filter((m) => of(m).some((r) => r.status === "draft"));
      if (draft.length) return ["todo", `Bảng lương tháng ${month(draft)} còn nháp, chưa ghi sổ`];
      if (!none.length) return ["done", "Đã ghi sổ"];
      return runs.length ? ["todo", `Chưa lập bảng lương tháng ${month(none)}`] : ["none", "Chưa dùng phân hệ Tiền lương"];
    }),
    step("costing", "Tính giá xuất kho", "/stock/costing", "Mở Tính giá", async () => {
      const rows = await get<{ item: string; out_qty: string; provisional: boolean }[]>("/stock/summary", { from: p.start, to: p.end });
      const wait = new Set(rows.filter((r) => r.provisional).map((r) => r.item)).size;
      if (wait) return ["todo", `${wait} mặt hàng còn giá tạm tính`];
      return rows.some((r) => Number(r.out_qty)) ? ["done", "Không còn giá tạm tính"] : ["none", "Không có hàng xuất trong kỳ"];
    }),
    step("fx", "Đánh giá lại ngoại tệ", `/general/fxreval?date=${p.end}`, "Mở đánh giá lại", async () => {
      const r = await get<{ state: string; message: string; pending: number }>("/fx-revaluation/state", { date: p.end });
      const state: Record<string, StepState> = { none: "none", need_rate: "todo", changed: "todo", pending: "todo", partial: "warn", done: "done" };
      return [state[r.state] ?? "unknown", r.message];
    }),
    step("carry", "Kết chuyển lãi lỗ", "#close-carry", "Xem", async () => {
      let r: ClosingPreview;
      try { r = await get<ClosingPreview>("/closing/preview", { from: p.start, to: p.end }); }
      catch (e) {
        if (!(e instanceof ApiError && e.code === "closing_overlaps")) throw e;
        const o = e.details?.overlap as { from: string; to: string } | undefined;
        return o && o.from <= p.start && o.to >= p.end ? ["done", `Đã kết chuyển trong khoảng ${dmy(o.from)} đến ${dmy(o.to)}`] : ["warn", "Đã kết chuyển một phần trong khoảng khác"];
      }
      return r.lines.length ? ["todo", `Còn ${r.lines.length} dòng cần kết chuyển`] : ["done", "Không còn số dư cần kết chuyển"];
    }),
    step("check", "Kiểm tra trước khi khóa", "check", "Xem kiểm tra", async () => {
      const r = await get<PreClose>(`/periods/${p.id}/pre-close-check`);
      return r.blocking ? ["todo", `${r.blocking} lỗi chặn khóa sổ${r.warnings ? `, ${r.warnings} cảnh báo` : ""}`] : r.warnings ? ["warn", `Khóa được, còn ${r.warnings} cảnh báo`] : ["done", "Không có lỗi, không có cảnh báo"];
    }),
    Promise.resolve<Step>({ id: "lock", label: "Khóa sổ", go: "#close-lock", act: "Xem", state: p.locked ? "done" : "todo", note: p.locked ? `Đã khóa${p.locked_at ? ` ngày ${dmy(p.locked_at.slice(0, 10))}` : ""}` : p.locked_to ? `Khóa đến ngày ${dmy(p.locked_to)}` : "Đang mở" }),
  ]);
}

const MARK: Record<StepState, [string, string]> = { done: ["✓", "Đã xong"], todo: ["!", "Chưa xong"], warn: ["!", "Có cảnh báo"], none: ["–", "Không phải làm"], unknown: ["?", "Chưa rõ"] };

export function ClosingSteps({ period, periods, onPeriod, onStep }: { period: Period; periods: Period[]; onPeriod: (id: string) => void;  onStep?: (s: Step) => boolean }) {
  const r = useLoad(() => loadSteps(period), [period.id]);
  const [check, setCheck] = useState(false);
  const steps = r.data ?? [];
  const left = steps.filter((s) => s.state === "todo").length;
  const go = (s: Step) => {
    if (onStep?.(s)) return;
    if (s.go === "check") setCheck(true);
    else if (s.go.startsWith("#")) document.getElementById(s.go.slice(1))?.scrollIntoView?.({ block: "start" });
    else location.hash = s.go;
  };
  return (
    <div className="panel closesteps">
      <div className="panelhead">
        Việc cuối kỳ
        <select aria-label="Kỳ kế toán" value={period.id} onChange={(e) => onPeriod(e.target.value)}>
          {[...periods].sort((a, b) => b.start.localeCompare(a.start)).map((x) => <option key={x.id} value={x.id}>{dmy(x.start)} – {dmy(x.end)}{x.locked ? " (đã khóa)" : ""}</option>)}
        </select>
        <span className="muted" role="status">{r.loading ? "Đang đọc trạng thái…" : left ? `Còn ${left} việc` : "Không còn việc nào phải làm"}</span>
      </div>
      {r.error && <div className="alert err">{r.error}</div>}
      <ol>
        {steps.map((s) => (
          <li key={s.id} className={"cs-" + s.state}>
            <span className="cs-mark" role="img" aria-label={MARK[s.state][1]} title={MARK[s.state][1]}>{MARK[s.state][0]}</span>
            <b>{s.label}</b><span className="cs-note">{s.note}</span>
            <button type="button" className="btn small" onClick={() => go(s)}>{s.act}</button>
          </li>
        ))}
      </ol>
      {check && <CheckDialog period={period} onClose={() => setCheck(false)} />}
    </div>
  );
}
