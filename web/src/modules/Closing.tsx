import { DateInput } from "../components/DateInput";
import { Fragment, useState } from "react";
import { api, ApiError, errText } from "../api";
import { askConfirm, askReason } from "../components/Ask";
import { Act } from "../components/Act";
import { DataTable, type Col } from "../components/DataTable";
import { Modal } from "../components/Modal";
import { initRange, RangeBar, type Range } from "../components/RangeBar";
import { buildHash } from "../drill";
import { dmy, isoToday, moneyZ } from "../format";
import { useModern } from "../skin";
import { useApp, useLoad } from "../store";
import type { Journal, JournalRow, Me } from "../types";
import { useOpenRow, vnoCell } from "./Books";
import { FxIssue } from "./FxIssue";
import { ClosingSteps, defaultPeriod, type Step } from "./ClosingSteps";

export interface ClosingLine { debit_code: string; credit_code: string; amount: number; memo: string }
interface ClosingRun { from: string; to: string; entry_no: number }
export interface ClosingPreview { from: string; to: string; lines: ClosingLine[]; profit: number; entry_no: number | null;  last_run?: ClosingRun | null }
interface FxLine { account_code: string; currency: string; diff: number; object: string | null; rate: string; rate_date?: string | null }
interface FxRun { date: string; entry_no: number }
interface FxPreview { date: string; lines: FxLine[]; gain: number; loss: number; entry_no: number | null;  last_run?: FxRun | null }
export interface Period { id: string; fiscal_year_id: string; number: number; start: string; end: string; locked: boolean; locked_at: string | null; lock_reason: string | null;  locked_to?: string | null }
interface FiscalYear { id: string; code: string; start: string; end: string; closed: boolean }
interface Check { code: string; name: string; level: "block" | "warn"; outcome: "ok" | "fail" | "skip"; message: string; details: string[] }
export interface PreClose { from: string; to: string; last_of_year: boolean; blocking: number; warnings: number; checks: Check[] }

const allowed = (me: Me, fn: string) => me.is_admin || !me.grants || me.grants.some((g) => g.function === fn && (g.actions & 2) !== 0);

function Section({ title, children, note }: { title: string; children: React.ReactNode; note?: string }) {
  return (
    <div className="panel">
      <div className="panelhead">{title}</div>
      <div className="u-p-12">
        {note && <p className="muted small u-mt-0">{note}</p>}
        {children}
      </div>
    </div>
  );
}

type Carry = { plan: ClosingPreview; stop: null } | { plan: null; stop: ApiError };
const loadCarry = async (r: Range): Promise<Carry> => {
  try { return { plan: await api.get<ClosingPreview>("/closing/preview", { from: r.from, to: r.to }), stop: null }; }
  catch (e) {
    if (e instanceof ApiError && (e.code === "closing_overlaps" || e.code === "closing_target_not_leaf")) return { plan: null, stop: e };
    throw e;
  }
};
const span = (r: ClosingRun) => `${dmy(r.from)} đến ${dmy(r.to)}`;

function CarryForward({ range0 }: { range0?: Range }) {
  const { bump, me } = useApp();
  const [range, setRange] = useState<Range>(range0 ?? initRange("month"));
  const [msg, setMsg] = useState("");
  const [err, setErr] = useState("");
  const [busy, setBusy] = useState(false);
  const pv = useLoad(() => loadCarry(range), [range.from, range.to]);
  const plan = pv.data?.plan ?? null;
  const stop = pv.data?.stop ?? null;
  const why = (stop?.code === "closing_overlaps" ? stop.details : undefined) as { overlap?: ClosingRun; last?: ClosingRun } | undefined;
  const last = why?.last ?? why?.overlap ?? plan?.last_run ?? null;
  const canCancel = allowed(me, "period_closing");
  const cols: Col<ClosingLine>[] = [
    { key: "memo", title: "Diễn giải" },
    { key: "dr", title: "TK Nợ", width: 90, render: (r) => r.debit_code },
    { key: "cr", title: "TK Có", width: 90, render: (r) => r.credit_code },
    { key: "amt", title: "Số tiền", width: 150, align: "right", render: (r) => moneyZ(r.amount) },
  ];
  const run = async () => {
    const p = plan;
    if (!p?.lines.length) return;
    const ok = await askConfirm("Kết chuyển lãi lỗ", `Ghi bút toán kết chuyển ${p.lines.length} dòng từ ${dmy(range.from)} đến ${dmy(range.to)}. ${p.profit >= 0 ? "Lãi" : "Lỗ"} ${moneyZ(Math.abs(p.profit))}.`, { ok: "Kết chuyển" });
    if (!ok) return;
    setBusy(true); setErr(""); setMsg("");
    try {
      const r = await api.post<ClosingPreview>("/closing", { from: range.from, to: range.to });
      setMsg(`Đã ghi bút toán kết chuyển${r.entry_no ? ` số ${r.entry_no}` : ""}.`);
      bump();
    } catch (e) {
      if (e instanceof ApiError && e.code === "closing_overlaps") pv.reload();
      setErr(errText(e));
    } finally { setBusy(false); }
  };
  const cancel = async (r: ClosingRun) => {
    const reason = await askReason("Hủy lần kết chuyển", `Hủy lần kết chuyển từ ${span(r)}, bút toán số ${r.entry_no}. VAB lập bút toán đảo; doanh thu, chi phí của khoảng này trở lại trạng thái chưa kết chuyển.`, { ok: "Hủy kết chuyển" });
    if (!reason) return;
    setBusy(true); setErr(""); setMsg("");
    try {
      const c = await api.post<ClosingRun & { reversal_no: number }>("/closing/cancel", { entry_no: r.entry_no, reason });
      setMsg(`Đã hủy lần kết chuyển từ ${span(c)}, bút toán đảo số ${c.reversal_no}.`);
      bump();
    } catch (e) { setErr(errText(e)); } finally { setBusy(false); }
  };
  const cancelBtn = last && canCancel && <button className="btn small" disabled={busy} onClick={() => void cancel(last)}>Hủy lần kết chuyển {span(last)}</button>;
  return (
    <Section title="Kết chuyển lãi lỗ" note="Kết chuyển doanh thu, thu nhập, giá vốn và chi phí của kỳ sang TK 911 theo các cặp kết chuyển bên dưới, rồi kết chuyển lãi (lỗ) sang TK 421. Xem trước rồi bấm Kết chuyển để ghi sổ.">
      <div className="toolbar u-p-0 u-mb-8">
        <RangeBar value={range} onChange={setRange} />
        <div className="spacer" />
        <Act note={plan?.lines.length ? <>Ghi sổ {plan.lines.length} dòng kết chuyển từ {dmy(range.from)} đến {dmy(range.to)}, {plan.profit >= 0 ? "lãi" : "lỗ"} <b>{moneyZ(Math.abs(plan.profit))}</b></> : stop ? "Chưa kết chuyển được, xem lý do ở trên" : "Không có số dư cần kết chuyển trong kỳ này"}><button className="btn primary" disabled={busy || !plan?.lines.length} onClick={run}>Kết chuyển</button></Act>
      </div>
      {err && err !== stop?.message && <div className="alert err" role="alert">{err}</div>}
      {msg && <div className="alert ok">{msg}</div>}
      {stop && <div className="alert err" role="alert">
        {stop.message}
        <div className="gridbtns">
          {why?.overlap && <JournalLink run={why.overlap} />}
          {why && cancelBtn}
          {stop.code === "closing_target_not_leaf" && <button className="btn small" onClick={() => { location.hash = "/catalog/closing_pairs"; }}>Mở Cặp kết chuyển</button>}
        </div>
      </div>}
      <DataTable cols={cols} rows={plan?.lines ?? []} rowKey={(r, i) => `${r.debit_code}-${r.credit_code}-${i}`} loading={pv.loading} error={pv.error} empty={stop ? "Chưa kết chuyển được khoảng này" : "Không có số dư cần kết chuyển trong kỳ"} />
      {plan && plan.lines.length > 0 && <div className="reportfoot">{plan.profit >= 0 ? "Lãi" : "Lỗ"} trong kỳ: <b>{moneyZ(Math.abs(plan.profit))}</b></div>}
      {plan?.last_run && <div className="gridbtns">
        <span className="muted">Lần kết chuyển mới nhất: {span(plan.last_run)}</span>
        <JournalLink run={plan.last_run} />
        {cancelBtn}
      </div>}
    </Section>
  );
}

const JournalLink = ({ run }: { run: ClosingRun }) => <button className="btn small" onClick={() => { location.hash = buildHash("reports", "journal", { from: run.to, to: run.to }); }}>Mở bút toán số {run.entry_no}</button>;

type FxLoad = { plan: FxPreview; stop: null } | { plan: null; stop: ApiError };
const loadFx = async (date: string): Promise<FxLoad> => {
  try { return { plan: await api.get<FxPreview>("/closing/fx-revaluation", { date }), stop: null }; }
  catch (e) {
    if (e instanceof ApiError && e.code === "not_latest_run") return { plan: null, stop: e };
    throw e;
  }
};

export function FxRevaluation({ date0 }: { date0?: string }) {
  const M = useModern();
  const { bump, me } = useApp();
  const [date, setDate] = useState(date0 ?? isoToday());
  const [err, setErr] = useState("");
  const [msg, setMsg] = useState("");
  const [via413, setVia413] = useState(false);
  const pv = useLoad(() => loadFx(date), [date]);
  const plan = pv.data?.plan ?? null;
  const stop = pv.data?.stop ?? null;
  const last = (stop?.details?.last as FxRun | undefined) ?? plan?.last_run ?? null;
  const cols: Col<FxLine>[] = [
    { key: "acc", title: "Tài khoản", width: 100, render: (r) => r.account_code },
    { key: "cur", title: "Loại tiền", width: 90, render: (r) => r.currency },
    { key: "obj", title: "Đối tượng", render: (r) => r.object ?? "" },
    { key: "rate", title: "Tỷ giá đánh giá lại", width: 150, align: "right", render: (r) => r.rate },
    ...(plan?.lines.some((r) => r.rate_date) ? [{ key: "rd", title: "Ngày tỷ giá", width: 110, render: (r: FxLine) => dmy(r.rate_date) }] : []),
    { key: "diff", title: "Chênh lệch", width: 150, align: "right", render: (r) => moneyZ(r.diff) },
  ];
  const at = plan?.date || date;
  const old = [...new Set((plan?.lines ?? []).filter((r) => r.rate_date && r.rate_date !== at).map((r) => `${r.currency} dùng tỷ giá ngày ${dmy(r.rate_date)}`))];
  const oldText = old.length ? `Tỷ giá không đúng ngày đánh giá ${dmy(at)}: ${old.join("; ")}. Nhập tỷ giá ngày ${dmy(at)} ở Danh mục, Tỷ giá để đánh giá đúng.` : "";
  const run = async () => {
    const how = via413
      ? "Chênh lệch ghi qua TK 413, rồi kết chuyển phần thuần sang 515 hoặc 635."
      : "Chênh lệch ghi thẳng vào 515 (lãi) và 635 (lỗ).";
    if (!(await askConfirm("Đánh giá lại ngoại tệ", `Ghi bút toán chênh lệch tỷ giá tại ngày ${dmy(date)}. ${how}`, { ok: "Ghi sổ", warnings: oldText ? [oldText] : undefined }))) return;
    setErr(""); setMsg("");
    try {
      const r = await api.post<FxPreview>(via413 ? "/closing/fx-revaluation-413" : "/closing/fx-revaluation", { date });
      setMsg(`Đã ghi chênh lệch tỷ giá${via413 ? " qua TK 413" : ""}${r.entry_no ? `, bút toán số ${r.entry_no}` : ""}.`);
      bump();
    } catch (e) { setErr(errText(e)); }
  };
  const cancel = async (r: FxRun) => {
    const reason = await askReason("Hủy lần đánh giá lại ngoại tệ", `Hủy lần đánh giá lại ngày ${dmy(r.date)}, bút toán số ${r.entry_no}. VAB lập bút toán đảo cùng ngày. Đã kết chuyển lãi lỗ khoảng có ngày này thì kết chuyển lại sau khi đánh giá.`, { ok: "Hủy đánh giá" });
    if (!reason) return;
    setErr(""); setMsg("");
    try {
      const c = await api.post<FxRun & { reversal_no: number }>("/closing/fx-revaluation/cancel", { entry_no: r.entry_no, reason });
      setMsg(`Đã hủy lần đánh giá lại ngày ${dmy(c.date)}, bút toán đảo số ${c.reversal_no}. Chọn ngày rồi đánh giá lại.`);
      bump();
    } catch (e) { setErr(errText(e)); }
  };
  const cancelBtn = last && allowed(me, "period_closing") && <button className="btn small" onClick={() => void cancel(last)}>Hủy lần đánh giá ngày {dmy(last.date)}</button>;
  return (
    <Section title="Đánh giá lại số dư ngoại tệ cuối kỳ">
      <div className="toolbar u-p-0 u-mb-8">
        <label className="tlabel">Ngày đánh giá</label><DateInput aria-label="Ngày đánh giá" value={date} onChange={(e) => setDate(e.target.value)} />
        <label className="tlabel u-ml-12">
          <input type="checkbox" aria-label="Hạch toán qua TK 413" checked={via413} onChange={(e) => setVia413(e.target.checked)} /> Hạch toán qua TK 413
        </label>
        <div className="spacer" />
        <Act note={plan?.lines.length ? <>Ghi sổ chênh lệch tỷ giá ngày {dmy(date)}: lãi <b>{moneyZ(plan.gain)}</b>, lỗ <b>{moneyZ(plan.loss)}</b></> : stop ? "Chưa đánh giá lại được ngày này" : "Không có chênh lệch cần ghi"}><button className={"btn" + (M ? " primary" : "")} disabled={!plan?.lines.length} onClick={run}>Ghi chênh lệch tỷ giá</button></Act>
      </div>
      {err && <div className="alert err" role="alert">{err}</div>}
      {msg && <div className="alert ok">{msg}</div>}
      {oldText && <div className="alert warn">{oldText}</div>}
      {stop && <div className="alert err" role="alert">{stop.message}<div className="gridbtns">{cancelBtn}</div></div>}
      <DataTable cols={cols} rows={plan?.lines ?? []} rowKey={(r, i) => `${r.account_code}-${r.currency}-${i}`} loading={pv.loading} error={pv.error} empty={stop ? "Chưa đánh giá lại được ngày này" : "Không có số dư ngoại tệ cần đánh giá lại"} />
      {plan && plan.lines.length > 0 && <div className="reportfoot">Lãi tỷ giá {moneyZ(plan.gain)} · Lỗ tỷ giá {moneyZ(plan.loss)}</div>}
      {plan?.last_run && <div className="gridbtns">
        <span className="muted">Lần đánh giá lại muộn nhất: ngày {dmy(plan.last_run.date)}, bút toán số {plan.last_run.entry_no}</span>
        {cancelBtn}
      </div>}
    </Section>
  );
}

export function CheckDialog({ period, onClose }: { period: Period; onClose: () => void }) {
  const r = useLoad(() => api.get<PreClose>(`/periods/${period.id}/pre-close-check`), [period.id]);
  return (
    <Modal wide title={`Kiểm tra trước khi khóa kỳ ${period.number} (${dmy(period.start)} – ${dmy(period.end)})`} onClose={onClose} footer={<button className="btn" onClick={onClose}>Đóng</button>}>
      {r.error && <div className="alert err">{r.error}</div>}
      {r.loading && <p className="muted">Đang kiểm tra…</p>}
      {r.data && (
        <>
          <div className={"alert " + (r.data.blocking ? "err" : r.data.warnings ? "warn" : "ok")}>
            {r.data.blocking ? `${r.data.blocking} lỗi chặn khóa sổ` : "Không có lỗi chặn khóa sổ"}{r.data.warnings ? `, ${r.data.warnings} cảnh báo` : ""}.
          </div>
          <div className="checks">
            {r.data.checks.map((c) => (
              <div key={c.code} className={c.outcome === "fail" ? (c.level === "block" ? "bad" : "") : c.outcome === "ok" ? "ok" : "muted"}>
                {c.outcome === "ok" ? "✓" : c.outcome === "skip" ? "–" : c.level === "block" ? "✗" : "!"} <b>{c.code}</b> {c.name}: {c.message}
                {c.details.map((d, i) => <div key={i} className="small" style={{ paddingLeft: 24 }}>{d}</div>)}
              </div>
            ))}
          </div>
        </>
      )}
    </Modal>
  );
}

interface LockDate { date: string | null; open_before: number; books_start: string }
interface Finding { month: string; code: string; name: string; message: string }
interface LockCheck { date: string; months: string[]; blocking: Finding[]; warnings: Finding[] }
const lineOf = (f: Finding) => `${f.month ? `${f.month}: ` : ""}${f.name}: ${f.message}`;

function LockByDate({ first, act }: {  first: string; act: (fn: () => Promise<string>) => Promise<void> }) {
  const { me } = useApp();
  const canLock = allowed(me, "period_lock");
  const canUnlock = allowed(me, "period_unlock");
  const now = useLoad(() => api.get<LockDate>("/periods/lock-date"), []);
  const [typed, setTyped] = useState("");
  const cur = now.data?.date ?? "";
  const gaps = now.data?.open_before ?? 0;
  const date = typed || first;
  const back = !!cur && !!date && date < cur;
  const lock = () => act(async () => {
    let c = await api.get<LockCheck>("/periods/lock-date/check", { date });
    let seen = "";
    for (;;) {
      if (c.blocking.length) throw new ApiError(409, "pre_close_blocked", `Chưa khóa được sổ đến ngày ${dmy(date)}. ${c.blocking.map(lineOf).join(" ")}`);
      const what = c.months.length > 1 ? `, gồm trọn các tháng ${c.months.join(", ")}` : "";
      const left = c.warnings.length ? `Còn ${c.warnings.length} cảnh báo:` : "Đã kiểm tra: không còn cảnh báo.";
      const ok = await askConfirm("Khóa sổ", `${seen ? `${seen} ` : ""}Khóa sổ đến hết ngày ${dmy(date)}${what}. Sau khi khóa không ghi, sửa hay hủy chứng từ từ ngày này trở về trước được nữa, trừ khi mở khóa. ${left}`, { ok: "Khóa sổ", warnings: c.warnings.map(lineOf) });
      if (!ok) return "";
      const codes = [...new Set(c.warnings.map((w) => w.code))];
      try {
        const r = await api.post<{ pending_vouchers: number }>("/periods/lock-date", codes.length ? { date, reason: `Đã xem cảnh báo: ${codes.join(", ")}` } : { date });
        setTyped("");
        return `Đã khóa sổ đến ngày ${dmy(date)}.` + (r.pending_vouchers ? ` Còn ${r.pending_vouchers} chứng từ chưa ghi sổ trong các ngày vừa khóa.` : "");
      } catch (e) {
        if (!(e instanceof ApiError && e.code === "pre_close_warnings")) throw e;
        c = { ...c, warnings: (e.details?.warnings as Finding[] | undefined) ?? [] };
        seen = "Có cảnh báo mới phát sinh.";
      }
    }
  });
  const unlock = () => act(async () => {
    const all = !!now.data && date < now.data.books_start;
    const reason = await askReason("Mở khóa sổ", `${all ? "Mở khóa toàn bộ sổ" : `Lùi ngày khóa sổ từ ${dmy(cur)} về ${dmy(date)}`}. Mọi ngày sau đó ghi, sửa, hủy chứng từ được. Lý do được ghi vào nhật ký.`, { ok: "Mở khóa" });
    if (!reason) return "";
    const r = await api.post<{ date: string | null }>("/periods/unlock-date", { date, reason });
    setTyped("");
    return r.date ? `Đã mở khóa. Sổ còn khóa đến ngày ${dmy(r.date)}.` : "Đã mở khóa toàn bộ sổ.";
  });
  return (
    <>
      {now.error && <div className="alert err">{now.error}</div>}
      <p role="status">{now.data ? (cur ? <>Sổ đang khóa đến hết ngày <b>{dmy(cur)}</b>.</> : "Sổ chưa khóa ngày nào.") : "Đang đọc ngày khóa sổ…"}</p>
      {gaps > 0 && <div className="alert warn">Còn {gaps} kỳ trước ngày khóa vẫn đang mở. Nhập lại ngày {dmy(cur)} rồi bấm Khóa sổ để khóa nốt.</div>}
      {(canLock || canUnlock) && now.data && <div className="toolbar u-p-0 u-mb-8">
        <label className="tlabel">Khóa sổ đến ngày</label><DateInput aria-label="Khóa sổ đến ngày" value={date} onChange={(e) => setTyped(e.target.value)} />
        {back
          ? canUnlock && <button className="btn danger" onClick={() => void unlock()}>Mở khóa</button>
          : canLock && <button className="btn primary" disabled={!date || (date === cur && !gaps)} onClick={() => void lock()}>Khóa sổ</button>}
        <span className="muted small">{cur ? "Nhập ngày sau ngày đang khóa để khóa thêm, ngày sớm hơn để mở khóa." : "Nhập ngày cuối cùng muốn giữ nguyên số liệu, không cần là cuối tháng."}</span>
      </div>}
    </>
  );
}

function Periods() {
  const { bump, me } = useApp();
  const canLock = allowed(me, "period_lock");
  const years = useLoad(() => api.get<FiscalYear[]>("/years"), []);
  const periods = useLoad(() => api.get<Period[]>("/periods"), []);
  const [check, setCheck] = useState<Period | null>(null);
  const [err, setErr] = useState("");
  const [msg, setMsg] = useState("");
  const act = async (fn: () => Promise<string>) => {
    setErr(""); setMsg("");
    try { setMsg(await fn()); bump(); } catch (e) { setErr(errText(e)); }
  };
  const closeYear = (y: FiscalYear) => act(async () => {
    if (!(await askConfirm("Khóa sổ năm", `Khóa sổ năm ${y.code}: chuyển số dư cuối năm sang năm sau. Nên kết chuyển lãi lỗ và khóa đủ các kỳ trước.`, { ok: "Khóa sổ năm", danger: true }))) return "";
    const r = await api.post<{ carried: number; next_year: string }>(`/years/${y.id}/close`, {});
    return `Đã khóa sổ năm ${y.code}, chuyển ${r.carried} số dư sang năm ${r.next_year}.`;
  });
  const yearOf = (id: string) => years.data?.find((y) => y.id === id)?.code ?? "";
  const status = (p: Period) => (p.locked ? `Đã khóa${p.locked_at ? " " + dmy(p.locked_at.slice(0, 10)) : ""}` : p.locked_to ? `Khóa đến ${dmy(p.locked_to)}` : "Đang mở");
  const cols: Col<Period>[] = [
    { key: "y", title: "Năm", width: 70, render: (p) => yearOf(p.fiscal_year_id) },
    { key: "n", title: "Kỳ", width: 60, align: "center", render: (p) => p.number },
    { key: "d", title: "Từ ngày – đến ngày", render: (p) => `${dmy(p.start)} – ${dmy(p.end)}` },
    { key: "s", title: "Tình trạng", width: 190, render: (p) => <span className={"badge " + (p.locked || p.locked_to ? "posted" : "draft")}>{status(p)}</span> },
    { key: "a", title: "", width: 110, render: (p) => <span className="gridactions"><button className="btn small" onClick={() => setCheck(p)}>Kiểm tra</button></span> },
  ];
  return (
    <Section title="Khóa sổ kỳ kế toán">
      {err && <div className="alert err" role="alert">{err}</div>}
      {msg && <div className="alert ok">{msg}</div>}
      {!canLock && <p className="muted small">Chỉ vai trò Quản trị dữ liệu và Kế toán trưởng khóa, mở khóa sổ và khóa sổ năm được.</p>}
      {periods.data && <LockByDate key={periods.data.find((p) => !p.locked)?.id ?? "all"} first={periods.data.find((p) => !p.locked)?.end ?? ""} act={act} />}
      <DataTable cols={cols} rows={periods.data ?? []} rowKey={(p) => p.id} loading={periods.loading} error={periods.error} />
      <div className="gridbtns">
        {(years.data ?? []).map((y) => (
          <span key={y.id} style={{ marginRight: 16 }}>
            Năm {y.code}: {y.closed ? <span className="badge posted">Đã khóa sổ năm</span> : canLock ? <button className="btn small" onClick={() => closeYear(y)}>Khóa sổ năm {y.code}</button> : <span className="badge draft">Chưa khóa sổ năm</span>}
          </span>
        ))}
      </div>
      {check && <CheckDialog period={check} onClose={() => setCheck(null)} />}
    </Section>
  );
}

function ClosingRules() {
  return (
    <div className="panel">
      <div className="panelhead">Cặp kết chuyển<div className="spacer" />
        <button className="btn" onClick={() => { location.hash = "/catalog/closing_pairs"; }}>Xem, sửa ở Danh mục</button>
      </div>
    </div>
  );
}

function Posted({ from, to }: { from: string; to: string }) {
  const open = useOpenRow();
  const r = useLoad(() => api.get<Journal>("/reports/journal", { from, to }), [from, to]);
  const rows = (r.data?.rows ?? []).filter((x) => x.kind === "closing" || x.kind === "fx_adjust");
  const cols: Col<JournalRow>[] = [
    { key: "d", title: "Ngày ghi sổ", width: 105, render: (x) => dmy(x.posting_date) },
    { key: "n", title: "Bút toán số", width: 95, align: "right", render: (x) => x.entry_no },
    { key: "k", title: "Loại", width: 150, render: (x) => (x.kind === "closing" ? "Kết chuyển" : "Chênh lệch tỷ giá") },
    { key: "v", title: "Chứng từ", width: 130, render: (x) => vnoCell(x), text: (x) => x.voucher_no ?? "" },
    { key: "m", title: "Diễn giải", render: (x) => x.memo },
    { key: "a", title: "Tài khoản", width: 90, render: (x) => x.account_code },
    { key: "dr", title: "Nợ", width: 140, align: "right", render: (x) => (x.debit ? moneyZ(x.debit) : ""), sum: (x) => x.debit },
    { key: "cr", title: "Có", width: 140, align: "right", render: (x) => (x.credit ? moneyZ(x.credit) : ""), sum: (x) => x.credit },
  ];
  return <Section title={`Đã ghi từ ${dmy(from)} đến ${dmy(to)}`}><DataTable cols={cols} rows={rows} rowKey={(x, i) => `${x.entry_no}-${i}`} onOpen={(x) => void open(x)} canOpen={(x) => !!x.voucher_no} loading={r.loading} error={r.error} empty="Kỳ này chưa ghi bút toán kết chuyển hay chênh lệch tỷ giá nào" /></Section>;
}

const PARTS: [string, string][] = [["carry", "Kết chuyển lãi lỗ"], ["fx", "Đánh giá lại ngoại tệ"], ["fxissue", "Tỷ giá xuất quỹ"], ["posted", "Đã ghi"], ["lock", "Khóa sổ"]];

export function ClosingScreen() {
  const M = useModern();
  const [part, setPart] = useState("carry");
  const periods = useLoad(() => api.get<Period[]>("/periods"), []);
  const [pid, setPid] = useState("");
  const list = periods.data ?? [];
  const p = list.find((x) => x.id === pid) ?? defaultPeriod(list);
  if (M) {
    const show = (s: Step) => { const k = { "#close-fx": "fx", "#close-carry": "carry", "#close-lock": "lock" }[s.go]; if (k) setPart(k); return !!k; };
    return (
      <div className="listpage m-closing">
        {p && <ClosingSteps key={p.id} period={p} periods={list} onPeriod={setPid} onStep={show} />}
        <div className="tabbar m-parts" role="tablist" aria-label="Phần việc cuối kỳ">
          {PARTS.map(([k, l]) => <button key={k} type="button" role="tab" aria-selected={part === k} className={"tab" + (part === k ? " active" : "")} onClick={() => setPart(k)}>{l}</button>)}
          <div className="spacer" />
          <button type="button" className="btn t" onClick={() => { location.hash = "/catalog/closing_pairs"; }}>Cặp kết chuyển ở Danh mục</button>
        </div>
        {(!periods.loading || list.length > 0) && <Fragment key={p?.id ?? "none"}>
          {part === "carry" && <CarryForward range0={p ? { key: "custom", from: p.start, to: p.end } : undefined} />}
          {part === "fx" && (
            <div className="alert info">
              Đánh giá lại ngoại tệ có màn riêng: danh sách các lần đã đánh giá, chọn tỷ giá và khoản mục, lập báo cáo thử, ghi sổ.{" "}
              <a className="btn primary" href={`#/general/fxreval${p ? `?date=${p.end}` : ""}`}>Mở Đánh giá lại ngoại tệ</a>
            </div>
          )}
          {part === "fxissue" && <FxIssue />}
          {part === "posted" && p && <Posted from={p.start} to={p.end} />}
          {part === "lock" && <Periods />}
        </Fragment>}
      </div>
    );
  }
  return (
    <div className="listpage closing">
      {p && <ClosingSteps key={p.id} period={p} periods={list} onPeriod={setPid} />}
      {}
      {(!periods.loading || list.length > 0) && <Fragment key={p?.id ?? "none"}>
        <div id="close-carry"><CarryForward range0={p ? { key: "custom", from: p.start, to: p.end } : undefined} /></div>
        <ClosingRules />
        <FxIssue />
        <div id="close-fx"><FxRevaluation date0={p?.end} /></div>
      </Fragment>}
      <div id="close-lock"><Periods /></div>
    </div>
  );
}
