import { RowMenu } from "../components/RowMenu";
import { linkKey } from "../a11y";
import { useEffect, useMemo, useState, type ReactNode } from "react";
import { api, ApiError, errText } from "../api";
import { askConfirm, askReason } from "../components/Ask";
import { BackBar, DrillCheck } from "../components/Drill";
import { DataTable, ReportExcel, type Col } from "../components/DataTable";
import { EmptyPeriod } from "../components/EmptyPeriod";
import { downloadReport, ExportButtons } from "../components/Export";
import { Picker } from "../components/Picker";
import { Modal } from "../components/Modal";
import { toast } from "../components/Toast";
import { initRange, RangeBar, type Range } from "../components/RangeBar";
import { dmy, isoToday, money, moneyZ } from "../format";
import { useApp, useLoad } from "../store";
import { modern } from "../skin";
import { statementsFor, useRegime } from "../regime";
import { reportScope, scopeText } from "./Branches";
import { foldVi } from "../listing";
import { Icon } from "../components/Icons";
import type { Journal, JournalRow, LedgerBook, LedgerRow, StatementResult, StatementRow, TbRow, TrialBalance } from "../types";
import { bookFor, drillTo, rangeFrom, rangeParams, traceLabel, traceTarget, useReportParams, type TraceSource } from "../drill";

export interface ReportSigners { preparer_name: string; chief_accountant_name: string; director_name: string; director_title: string; place: string }
export interface PrintHeader { name: string; address: string; tax_code: string; signers: ReportSigners; cashier?: string; storekeeper?: string }
const headerCache = new Map<string, Promise<PrintHeader | null>>();
const headerWaiters = new Set<() => void>();
export const resetPrintHeader = () => { headerCache.clear(); for (const f of [...headerWaiters]) f(); };
function printHeaderOf(data: string): Promise<PrintHeader | null> {
  const had = headerCache.get(data);
  if (had) return had;
  const p: Promise<PrintHeader | null> = loadPrintHeader().then((h) => { if (!h && headerCache.get(data) === p) headerCache.delete(data); return h; });
  headerCache.set(data, p);
  return p;
}
async function loadPrintHeader(): Promise<PrintHeader | null> {
  const [h, c] = await Promise.all([
    api.get<PrintHeader>("/reports/print-header").catch(() => null),
    api.get<{ extra?: Record<string, string> }>("/company").catch(() => null),
  ]);
  if (!h) return null;
  return { ...h, cashier: c?.extra?.cashier ?? "", storekeeper: c?.extra?.storekeeper ?? "" };
}
export function printUnitOf(h: PrintHeader | null | undefined, fallbackName = "") {
  return { name: h?.name || fallbackName, address: h?.address ?? "", tax_code: h?.tax_code ?? "", chief: h?.signers.chief_accountant_name, director: h?.signers.director_name, director_title: h?.signers.director_title, cashier: h?.cashier, storekeeper: h?.storekeeper };
}
export function usePrintHeader() {
  const { me } = useApp();
  const data = me?.data ?? "";
  const [h, setH] = useState<{ data: string; head: PrintHeader | null } | null>(null);
  useEffect(() => {
    let live = true;
    const load = () => void printHeaderOf(data).then((head) => { if (live) setH({ data, head }); });
    load();
    headerWaiters.add(load);
    return () => { live = false; headerWaiters.delete(load); };
  }, [data]);
  return h && h.data === data ? h.head : null;
}

export function SignBlock({ date }: { date?: string }) {
  const h = usePrintHeader();
  const s = h?.signers;
  const d = (date ?? isoToday()).split("-");
  return (
    <div className="signblock">
      <div className="sb-date">{s?.place ? `${s.place}, ` : ""}ngày {d[2]} tháng {d[1]} năm {d[0]}</div>
      <div className="sb-cols">
        <div><b>Người lập biểu</b><i>(Ký, họ tên)</i><span>{s?.preparer_name}</span></div>
        <div><b>Kế toán trưởng</b><i>(Ký, họ tên)</i><span>{s?.chief_accountant_name}</span></div>
        <div><b>{s?.director_title || "Giám đốc"}</b><i>(Ký, họ tên, đóng dấu)</i><span>{s?.director_name}</span></div>
      </div>
    </div>
  );
}

export type ReportMode = "work" | "print";
export const MODE_KEY = "vab.rmode";
export function reportMode(): ReportMode {
  try { return localStorage.getItem(MODE_KEY) === "print" ? "print" : "work"; } catch { return "work"; }
}

export function PrintHead({ title, sub, form, filtered }: { title: string; sub?: string; form?: string; filtered?: string }) {
  const { company } = useApp();
  const h = usePrintHeader();
  const showForm = !!form && !filtered;
  const scope = reportScope(form);
  return (
    <div className="reporthead">
      <div className="rh-unit">
        <div>
          <div className="rh-company">{h?.name || company}</div>
          {h?.address && <div className="rh-addr">{h.address}</div>}
          {h?.tax_code && <div className="rh-addr">Mã số thuế: {h.tax_code}</div>}
        </div>
        {showForm && <div className="rh-form"><b>Mẫu số {form}</b></div>}
      </div>
      <div className="rh-title">{title}{filtered ? " (bản lọc)" : ""}</div>
      {sub && <div className="rh-sub">{sub}</div>}
      {scope && <div className="rh-sub">Phạm vi: chi nhánh {scopeText(scope)}</div>}
      {filtered && <div className="rh-sub rh-filter">Bản lọc: {filtered}. Không phải mẫu sổ theo quy định{form ? ` (${form})` : ""}.</div>}
    </div>
  );
}

export interface ReportFrameProps { title: string; sub?: string; tools?: ReactNode; children: ReactNode; excel?: () => Promise<void>; form?: string; sign?: boolean; signDate?: string; filtered?: string }
export function ReportFrame(p: ReportFrameProps) {
  const M = modern();
  return M ? <M.Report {...p} /> : <ClassicReportFrame {...p} />;
}

function ClassicReportFrame({ title, sub, tools, children, excel, form, sign = true, signDate, filtered }: ReportFrameProps) {
  const [mode, setModeState] = useState<ReportMode>(reportMode);
  const setMode = (m: ReportMode) => { setModeState(m); try { localStorage.setItem(MODE_KEY, m); } catch {  } };
  return (
    <div className={"listpage report-" + mode}>
      <BackBar />
      <div className="toolbar">
        {tools}
        <div className="spacer" />
        <div className="segmented" role="radiogroup" aria-label="Chế độ xem báo cáo">
          <button role="radio" aria-checked={mode === "work"} className={mode === "work" ? "on" : ""} onClick={() => setMode("work")} title="Đầu trang gọn, thấy nhiều dòng hơn">Làm việc</button>
          <button role="radio" aria-checked={mode === "print"} className={mode === "print" ? "on" : ""} onClick={() => setMode("print")} title="Xem đúng như khi in: đơn vị, mã mẫu, phần ký">Bản in</button>
        </div>
        <ExportButtons excel={excel} />
      </div>
      <PrintHead title={title} sub={sub} form={form} filtered={filtered} />
      <ReportExcel.Provider value={!!excel}>{children}</ReportExcel.Provider>
      {sign && <SignBlock date={signDate} />}
    </div>
  );
}

export function useBookFilter<T>(rows: T[], text: (r: T) => string): { q: string; setQ: (s: string) => void; rows: T[]; label: string; box: ReactNode } {
  const [q, setQ] = useState("");
  const words = foldVi(q).split(/\s+/).filter(Boolean);
  const out = words.length ? rows.filter((r) => { const t = foldVi(text(r)); return words.every((w) => t.includes(w)); }) : rows;
  const box = (
    <div className="searchbox" style={{ maxWidth: 220 }}>
      <Icon name="search" size={15} />
      <input value={q} onChange={(e) => setQ(e.target.value)} placeholder="Lọc trong sổ" aria-label="Lọc trong sổ" />
    </div>
  );
  return { q, setQ, rows: out, label: words.length ? `có chữ "${q.trim()}"` : "", box };
}

export type RowRef = { voucher_no?: string | null; voucher_id?: string | null; voucher_type?: string | null };
const vtag = (r: RowRef) => ({ "data-vno": r.voucher_no ?? undefined, "data-vid": r.voucher_id ?? undefined, "data-vtype": r.voucher_type ?? undefined });
const voucherLink = (r: RowRef, open: (r: RowRef) => void) => (r.voucher_no ? <a className="link" {...vtag(r)} role="button" tabIndex={0} onKeyDown={linkKey} onClick={() => open(r)}>{r.voucher_no}</a> : "");

export const vnoCell = (r: { voucher_no?: string | null; voucher_id?: string | null; voucher_type?: string | null }) => <VNo no={r.voucher_no} id={r.voucher_id} type={r.voucher_type} />;

export function VNo({ no, id, type }: { no?: string | null; id?: string | null; type?: string | null }) {
  const open = useOpenRow();
  if (!no) return null;
  return <a className="link" {...vtag({ voucher_no: no, voucher_id: id ?? null, voucher_type: type ?? null })} role="button" tabIndex={0} onKeyDown={linkKey} title="Mở chứng từ" onClick={() => void open({ voucher_no: no, voucher_id: id ?? null, voucher_type: type ?? null })}>{no}</a>;
}

export async function findVoucher(r: RowRef): Promise<{ id: string; type: string } | null> {
  let id = r.voucher_id ?? null;
  let type = r.voucher_type ?? null;
  if (!id || !type) {
    const no = r.voucher_no ?? "";
    const byQ = await api.get<{ id: string; voucher_no: string; voucher_type: string }[]>("/vouchers", { types: "PT,PC,BC,BN,PKT", q: no, limit: 50 }).catch(() => []);
    let v = byQ.find((x) => x.voucher_no === no);
    if (!v) {
      const t = no.replace(/[^A-Z].*$/, "");
      const rows = await api.get<{ id: string; voucher_no: string; voucher_type: string }[]>("/vouchers", { type: t, limit: 5000 }).catch(() => []);
      v = rows.find((x) => x.voucher_no === no);
    }
    if (!v) { toast(`Không tìm thấy chứng từ ${no}.`, "err"); return null; }
    id = v.id;
    type = v.voucher_type;
  }
  return { id, type };
}
export function useOpenRow() {
  const { openVoucher, openTrade } = useApp();
  return async (r: RowRef) => {
    const v = await findVoucher(r);
    if (!v) return;
    const { id, type } = v;
    if (type === "PKT") {
      const t = await api.get<{ kind: "purchase" | "sale" }>(`/trade/documents/${id}`).catch(() => null);
      if (t) return openTrade({ kind: t.kind, id });
    }
    openVoucher({ type, id });
  };
}

export function AccountBook({ account, title, inLabel = "Nợ", outLabel = "Có", balLabel = "Số dư" }: { account: string; title: string; inLabel?: string; outLabel?: string; balLabel?: string }) {
  const [range, setRange] = useState<Range>(initRange("year"));
  const open = useOpenRow();
  const { data, error, loading } = useLoad(() => api.get<LedgerBook>("/reports/ledger", { account, from: range.from, to: range.to }), [account, range.from, range.to]);
  type R = LedgerRow & { bal: number; head?: boolean };
  const rows: R[] = useMemo(() => {
    if (!data) return [];
    let bal = data.open_debit - data.open_credit;
    const head: R = { entry_no: 0, posting_date: data.from, voucher_no: null, memo: "Số dư đầu kỳ", account_code: account, contra_code: null, debit: 0, credit: 0, bal, head: true };
    return [head, ...data.rows.map((r) => ({ ...r, bal: (bal += r.debit - r.credit) }))];
  }, [data, account]);
  const cols: Col<R>[] = [
    { key: "d", title: "Ngày hạch toán", width: 115, render: (r) => (r.head ? "" : dmy(r.posting_date)) },
    { key: "no", title: "Số chứng từ", width: 140, render: (r) => voucherLink(r, open) },
    { key: "memo", title: "Diễn giải", render: (r) => (r.head ? <b>{r.memo}</b> : r.memo) },
    { key: "c", title: "TK đối ứng", width: 100, render: (r) => r.contra_code ?? "" },
    { key: "dr", title: inLabel, width: 140, align: "right", render: (r) => money(r.debit), sum: (r) => r.debit },
    { key: "cr", title: outLabel, width: 140, align: "right", render: (r) => money(r.credit), sum: (r) => r.credit },
    { key: "bal", title: balLabel, width: 150, align: "right", render: (r) => moneyZ(r.bal) },
  ];
  return (
    <ReportFrame title={title} sub={`Tài khoản ${account} · Từ ${dmy(range.from)} đến ${dmy(range.to)}`} tools={<RangeBar value={range} onChange={setRange} />} excel={() => downloadReport("ledger", { account, from: range.from, to: range.to }, `so-tk-${account}-${range.to}.xlsx`)}>
      <DataTable cols={cols} rows={rows} onOpen={(r) => void open(r)} canOpen={(r) => !!r.voucher_no} rowKey={(r, i) => `${r.entry_no}-${i}`} loading={loading} error={error} rowClass={(r) => (r.head ? "subtotal" : "")} />
      {data && <div className="reportfoot">Số dư cuối kỳ: <b>{moneyZ(data.close_debit - data.close_credit)}</b></div>}
    </ReportFrame>
  );
}

export function JournalView() {
  const [p, setP] = useReportParams("journal");
  const range = rangeFrom(p, initRange("month"));
  const setRange = (r: Range) => setP(rangeParams(r));
  const open = useOpenRow();
  const { data, error, loading } = useLoad(() => api.get<Journal>("/reports/journal", { from: range.from, to: range.to }), [range.from, range.to]);
  const cols: Col<JournalRow>[] = [
    { key: "d", title: "Ngày hạch toán", width: 110, render: (r) => dmy(r.posting_date) },
    { key: "no", title: "Số chứng từ", width: 140, render: (r) => voucherLink(r, open) },
    { key: "vd", title: "Ngày chứng từ", width: 110, render: (r) => dmy(r.voucher_date) },
    { key: "memo", title: "Diễn giải" },
    { key: "e", title: "STT bút toán", width: 90, align: "center", render: (r) => r.entry_no },
    { key: "acc", title: "Số hiệu TK", width: 100, render: (r) => r.account_code },
    { key: "dr", title: "Phát sinh Nợ", width: 140, align: "right", render: (r) => money(r.debit), sum: (r) => r.debit },
    { key: "cr", title: "Phát sinh Có", width: 140, align: "right", render: (r) => money(r.credit), sum: (r) => r.credit },
  ];
  return (
    <ReportFrame title="SỔ NHẬT KÝ CHUNG" sub={`Từ ngày ${dmy(range.from)} đến ngày ${dmy(range.to)}`} tools={<RangeBar value={range} onChange={setRange} />} excel={() => downloadReport("journal", { from: range.from, to: range.to }, `so-nhat-ky-chung-${range.to}.xlsx`)}>
      {data && !loading && !data.rows.length && <EmptyPeriod range={range} watch="journal" onYear={setRange} count={async (r) => (await api.peek<Journal>("/reports/journal", { from: r.from, to: r.to })).rows.length} />}
      <DataTable cols={cols} rows={data?.rows ?? []} onOpen={(r) => void open(r)} canOpen={(r) => !!r.voucher_no} rowKey={(r, i) => `${r.entry_no}-${i}`} loading={loading} error={error} />
    </ReportFrame>
  );
}

export function LedgerView() {
  const { accounts } = useApp();
  const [p, setP] = useReportParams("ledger");
  const acc = p.account || "111";
  const setAcc = (v: string) => setP({ account: v });
  const range = rangeFrom(p, initRange("month"));
  const setRange = (r: Range) => setP(rangeParams(r));
  const open = useOpenRow();
  const items = useMemo(() => accounts.map((a) => ({ value: a.code, code: a.code, name: a.name })), [accounts]);
  const { data, error, loading } = useLoad(() => api.get<LedgerBook>("/reports/ledger", { account: acc, from: range.from, to: range.to }), [acc, range.from, range.to]);
  const name = accounts.find((a) => a.code === acc)?.name ?? "";
  const f = useBookFilter(data?.rows ?? [], (r) => `${r.voucher_no ?? ""} ${r.memo ?? ""} ${r.contra_code ?? ""}`);
  const cols: Col<LedgerRow>[] = [
    { key: "d", title: "Ngày hạch toán", width: 110, render: (r) => dmy(r.posting_date) },
    { key: "no", title: "Số chứng từ", width: 140, render: (r) => voucherLink(r, open) },
    { key: "memo", title: "Diễn giải" },
    { key: "c", title: "TK đối ứng", width: 100, render: (r) => r.contra_code ?? "" },
    { key: "dr", title: "Nợ", width: 140, align: "right", render: (r) => money(r.debit), sum: (r) => r.debit },
    { key: "cr", title: "Có", width: 140, align: "right", render: (r) => money(r.credit), sum: (r) => r.credit },
  ];
  return (
    <ReportFrame
      title="SỔ CÁI"
      filtered={f.label}
      excel={() => downloadReport("ledger", { account: acc, from: range.from, to: range.to }, `so-cai-${acc}-${range.to}.xlsx`)}
      sub={`Tài khoản ${acc} - ${name} · Từ ${dmy(range.from)} đến ${dmy(range.to)}`}
      tools={<><label className="tlabel">Tài khoản</label><Picker items={items} value={acc} onChange={(v) => v && setAcc(v)} width={120} /><RangeBar value={range} onChange={setRange} />{f.box}</>}
    >
      {data && (
        <div className="balstrip">
          <span>Số dư đầu kỳ: Nợ <b>{moneyZ(data.open_debit)}</b> · Có <b>{moneyZ(data.open_credit)}</b></span>
          <span>Cuối kỳ: Nợ <b>{moneyZ(data.close_debit)}</b> · Có <b>{moneyZ(data.close_credit)}</b></span>
        </div>
      )}
      {data && !loading && !data.rows.length && <EmptyPeriod range={range} watch={acc} onYear={setRange} count={async (r) => (await api.peek<LedgerBook>("/reports/ledger", { account: acc, from: r.from, to: r.to })).rows.length} />}
      <DrillCheck p={p} value={data && !loading && !f.label ? data.close_debit - data.close_credit : null} />
      <DataTable cols={cols} rows={f.rows} onOpen={(r) => void open(r)} canOpen={(r) => !!r.voucher_no} rowKey={(r, i) => `${r.entry_no}-${i}`} loading={loading} error={error}
        sumLabel={f.label ? `Cộng phần đang lọc (${f.rows.length}/${data?.rows.length ?? 0} dòng)` : "Cộng phát sinh"}
        empty={f.label ? "Không có dòng nào khớp bộ lọc." : "Không có phát sinh trong kỳ."} />
    </ReportFrame>
  );
}

export function TrialBalanceView() {
  const { accounts } = useApp();
  const [p, setP] = useReportParams("tb");
  const range = rangeFrom(p, initRange("year"));
  const setRange = (r: Range) => setP(rangeParams(r));
  const level = p.level ?? "";
  const setLevel = (v: string) => setP({ level: v });
  const { data, error, loading } = useLoad(() => api.get<TrialBalance>("/reports/trial-balance", { from: range.from, to: range.to, level }), [range.from, range.to, level]);
  const drill = (r: TbRow) => drillTo("reports", bookFor(r.code, accounts), { account: r.code, from: range.from, to: range.to, rk: "custom" }, "Bảng cân đối tài khoản");
  const cols: Col<TbRow>[] = [
    { key: "code", title: "Số hiệu TK", width: 100, render: (r) => <span style={{ paddingLeft: (r.level - 1) * 12 }}>{r.code}</span>, text: (r) => r.code },
    { key: "name", title: "Tên tài khoản" },
    { key: "od", title: "Đầu kỳ Nợ", width: 125, align: "right", render: (r) => money(r.open_debit) },
    { key: "oc", title: "Đầu kỳ Có", width: 125, align: "right", render: (r) => money(r.open_credit) },
    { key: "pd", title: "Phát sinh Nợ", width: 125, align: "right", render: (r) => money(r.period_debit) },
    { key: "pc", title: "Phát sinh Có", width: 125, align: "right", render: (r) => money(r.period_credit) },
    { key: "cd", title: "Cuối kỳ Nợ", width: 125, align: "right", render: (r) => money(r.close_debit) },
    { key: "cc", title: "Cuối kỳ Có", width: 125, align: "right", render: (r) => money(r.close_credit) },
  ];
  const t = data?.totals;
  const off = t ? ([["đầu kỳ", t.open_debit - t.open_credit], ["phát sinh", t.period_debit - t.period_credit], ["cuối kỳ", t.close_debit - t.close_credit]] as [string, number][]).filter(([, d]) => d !== 0) : [];
  return (
    <ReportFrame
      title="BẢNG CÂN ĐỐI TÀI KHOẢN"
      excel={() => downloadReport("trial-balance", { from: range.from, to: range.to, level }, `bang-can-doi-tai-khoan-${range.to}.xlsx`)}
      sub={`Từ ngày ${dmy(range.from)} đến ngày ${dmy(range.to)}`}
      tools={<><RangeBar value={range} onChange={setRange} /><label className="tlabel">Bậc TK</label><select aria-label="Bậc TK" value={level} onChange={(e) => setLevel(e.target.value)}><option value="">Tất cả</option><option value="1">Bậc 1</option><option value="2">Đến bậc 2</option><option value="3">Đến bậc 3</option></select></>}
    >
      {}
      {data && !data.balanced && <div className="alert err u-m-6-12" role="alert">Bảng không cân{off.length ? `: ${off.map(([n, d]) => `${n} ${d > 0 ? "Nợ" : "Có"} lớn hơn ${moneyZ(Math.abs(d))}`).join("; ")}` : ""}. Chưa dùng số này để lập báo cáo tài chính. Kiểm tra sổ ở Thiết lập, Sao lưu, phục hồi, kiểm tra.</div>}
      <DataTable cols={cols} rows={data?.rows ?? []} rowKey={(r) => r.code} onOpen={drill} openCol="code" openTitle={(r) => (bookFor(r.code, accounts) === "detail" ? "Xem sổ chi tiết tài khoản" : "Xem sổ cái")} loading={loading} error={error} rowClass={(r) => (r.level === 1 ? "lvl1" : "")} />
      {t && (
        <div className="reportfoot">
          Tổng: đầu kỳ {moneyZ(t.open_debit)} / {moneyZ(t.open_credit)} · phát sinh {moneyZ(t.period_debit)} / {moneyZ(t.period_credit)} · cuối kỳ {moneyZ(t.close_debit)} / {moneyZ(t.close_credit)}
          {" · "}
          {data!.balanced ? <span className="ok">Cân đối</span> : <span className="bad">Không cân đối</span>}
        </div>
      )}
    </ReportFrame>
  );
}

export const STATEMENTS = [
  { code: "B01", label: "Báo cáo tình hình tài chính (B01-DN)" },
  { code: "B02", label: "Báo cáo kết quả hoạt động kinh doanh (B02-DN)" },
  { code: "B03", label: "Báo cáo lưu chuyển tiền tệ, trực tiếp (B03-DN)" },
  { code: "B03G", label: "Báo cáo lưu chuyển tiền tệ, gián tiếp (B03-DN)" },
];

interface RunInfo { id: string; code: string; created_at: string; rule_package_version: string; params_json: string; created_by?: string }

export function runPeriod(params: string): string {
  try { const p = JSON.parse(params) as { from?: string; to?: string }; return p.from && p.to ? `${dmy(p.from)} – ${dmy(p.to)}` : ""; } catch { return ""; }
}

function RunsDialog({ code, runs, onOpen, onClose }: { code: string; runs: RunInfo[]; onOpen: (id: string) => void; onClose: () => void }) {
  return (
    <Modal wide title={`Các lần lập ${code} đã lưu`} onClose={onClose} footer={<button className="btn ghost" onClick={onClose}>Đóng</button>}>
      {runs.length === 0 ? <p className="muted">Chưa lưu lần lập nào của {code}. Bấm Lập và lưu để giữ bản in lại được.</p> : (
        <table className="grid compact">
          <thead><tr><th>Lúc lập</th><th>Kỳ báo cáo</th><th>Người lập</th><th>Bộ công thức</th><th /></tr></thead>
          <tbody>{runs.map((r) => (
            <tr key={r.id}><td>{r.created_at.slice(0, 16).replace("T", " ")}</td><td>{runPeriod(r.params_json)}</td><td>{r.created_by ?? ""}</td><td className="small">{r.rule_package_version}</td>
              <td><button className="btn small" onClick={() => onOpen(r.id)}>Mở</button></td></tr>))}</tbody>
        </table>)}
    </Modal>
  );
}

export function TraceDialog({ result, row, onClose }: { result: StatementResult; row: StatementRow; onClose: () => void }) {
  const { accounts } = useApp();
  const [cur, setCur] = useState<StatementRow>(row);
  const [path, setPath] = useState<StatementRow[]>([]);
  const byCode = useMemo(() => new Map(result.rows.map((r) => [r.code, r])), [result]);
  const go = (t: TraceSource) => {
    if (t.kind === "ref") {
      const r = byCode.get(t.code ?? "");
      if (r) { setPath((p) => [...p, cur]); setCur(r); }
      return;
    }
    const target = traceTarget(t, result.from, result.to, accounts);
    if (!target) return;
    onClose();
    drillTo("reports", target.tab, target.params, `${result.code} mã ${cur.code}`);
  };
  const trace = cur.trace ?? [];
  return (
    <Modal wide title={`Chỉ tiêu ${cur.code}: ${cur.name}`} onClose={onClose} footer={<>
      {path.length > 0 && <button className="btn" onClick={() => { setCur(path[path.length - 1]); setPath((p) => p.slice(0, -1)); }}>← Chỉ tiêu {path[path.length - 1].code}</button>}
      <button className="btn ghost" onClick={onClose}>Đóng</button>
    </>}>
      {cur.formula && <p className="small">Công thức: <code>{cur.formula}</code></p>}
      {trace.length === 0 ? <p className="muted">{cur.formula ? "Chỉ tiêu này không lấy số từ tài khoản nào." : "Bản báo cáo này chưa có thông tin nguồn của chỉ tiêu. Xem báo cáo hiện hành (không mở bản đã lưu) để đi sâu."}</p> : (
        <table className="grid compact">
          <thead><tr><th>Nguồn</th>{result.columns.map((c) => <th key={c} className="right">{c}</th>)}<th /></tr></thead>
          <tbody>{trace.map((t, i) => {
            const target = t.kind === "ref" ? null : traceTarget(t, result.from, result.to, accounts);
            return (
              <tr key={i}>
                <td>{traceLabel(t)}{t.kind === "ref" && byCode.get(t.code ?? "") ? `: ${byCode.get(t.code ?? "")!.name}` : ""}</td>
                {result.columns.map((c, j) => <td key={c} className="right">{moneyZ(t.values[j] ?? 0)}</td>)}
                <td>{t.kind === "ref" ? <button className="btn small" onClick={() => go(t)}>Xem chỉ tiêu</button>
                  : target ? <button className="btn small" title={`Từ ${dmy(target.params.from)} đến ${dmy(target.params.to)}`} onClick={() => go(t)}>{target.tab === "detail" ? "Xem sổ chi tiết" : "Xem sổ cái"}</button> : null}</td>
              </tr>
            );
          })}</tbody>
        </table>
      )}
      <p className="muted small u-mt-8">Số của từng nguồn là giá trị của hàm hoặc chỉ tiêu con, chưa nhân dấu cộng trừ trong công thức. Nguồn số dư mở sổ từ đầu năm đến ngày báo cáo; nguồn phát sinh mở đúng kỳ báo cáo.</p>
    </Modal>
  );
}

interface FxState { state: string; message: string; doc: { id: string; doc_no: string } | null }
const booksCols = (books: StatementResult): Col<StatementRow>[] => {
  const by = new Map(books.rows.map((r) => [r.code + r.name, r.values[0] ?? 0]));
  return [
    { key: "books", title: "Trên sổ", width: 170, align: "right", render: (r) => moneyZ(by.get(r.code + r.name) ?? 0) },
    { key: "delta", title: "Phiếu làm đổi", width: 150, align: "right", render: (r) => moneyZ((r.values[0] ?? 0) - (by.get(r.code + r.name) ?? 0)) },
  ];
};

export function StatementView({ initial = "B01" }: { initial?: string }) {
  const [p, setP] = useReportParams("fs");
  const code = p.code || initial;
  const setCode = (c: string) => setP({ code: c });
  const regime = useRegime();
  const choices = statementsFor(regime);
  useEffect(() => { if (!choices.some((s) => s.code === code)) setCode("B01"); }, [regime]); // eslint-disable-line react-hooks/exhaustive-deps
  useEffect(() => { if (regime !== "TT99") setMode(""); }, [regime]);
  const range = rangeFrom(p, initRange("year"));
  const setRange = (r: Range) => setP(rangeParams(r));
  const [showHidden, setShowHidden] = useState(false);
  const mode = (p.mode === "1" || p.mode === "short" ? p.mode : "") as "" | "1" | "short";
  const setMode = (m: "" | "1" | "short") => setP({ mode: m });
  const [traceRow, setTraceRow] = useState<StatementRow | null>(null);
  const trial = p.fx_doc || "";
  const [compare, setCompare] = useState(false);
  const plain = { from: range.from, to: range.to, ...(mode ? { interim: mode } : {}) };
  const q = { ...plain, ...(trial ? { fx_doc: trial } : {}) };
  const live = useLoad(() => api.get<StatementResult>(`/reports/statements/${code}`, q), [code, range.from, range.to, mode, trial]);
  const books = useLoad(() => (trial && compare ? api.get<StatementResult>(`/reports/statements/${code}`, plain) : Promise.resolve(null)), [code, range.from, range.to, mode, trial, compare]);
  const fx = useLoad(() => api.get<FxState>("/fx-revaluation/state", { date: range.to }).catch(() => null), [range.to, trial]);
  const [run, setRun] = useState<{ id: string; at: string; result: StatementResult } | null>(null);
  const [note, setNote] = useState("");
  useEffect(() => { setRun(null); setNote(""); }, [code, range.from, range.to, mode]);
  const data = run?.result ?? live.data, error = run ? "" : live.error, loading = run ? false : live.loading;
  const save = async () => {
    if (!(await askConfirm("Lập và lưu báo cáo", `Lưu bản ${code} từ ${dmy(range.from)} đến ${dmy(range.to)} để in lại đúng số đã lập sau này.`, { ok: "Lập và lưu" }))) return;
    try { const r = await api.post<{ run_id: string; result: StatementResult }>(`/reports/statements/${code}`, { from: range.from, to: range.to }); setRun({ id: r.run_id, at: "", result: r.result }); setNote(`Đã lưu bản lập số ${r.run_id}, mở lại ở Mở bản đã lập.`); } catch (e) { setNote(errText(e)); }
  };
  const [runs, setRuns] = useState<RunInfo[] | null>(null);
  const openRun = async (id: string) => {
    try { const r = await api.get<{ result: StatementResult; run: { id: string; code: string; created_at: string } }>(`/reports/statement-runs/${encodeURIComponent(id)}`); setRun({ id: r.run.id, at: r.run.created_at, result: r.result }); setNote(""); setRuns(null); } catch (e) { setNote(errText(e)); }
  };
  const reopen = async () => {
    try { setRuns(await api.get<RunInfo[]>("/reports/statement-runs", { code })); return; } catch (e) { if (!(e instanceof ApiError && e.status === 404)) { setNote(errText(e)); return; } }
    const id = await askReason("Mở bản đã lập", "Nhập số bản lập đã lưu.", { ok: "Mở" });
    if (!id?.trim()) return;
    try { const r = await api.get<{ result: StatementResult; run: { id: string; code: string; created_at: string } }>(`/reports/statement-runs/${encodeURIComponent(id.trim())}`); setRun({ id: r.run.id, at: r.run.created_at, result: r.result }); setNote(""); } catch (e) { setNote(errText(e)); }
  };
  const rows = (data?.rows ?? []).filter((r) => showHidden || !r.hidden);
  const cols: Col<StatementRow>[] = [
    { key: "name", title: "Chỉ tiêu", render: (r) => <span style={{ paddingLeft: (r.level - 1) * 14, fontWeight: r.level === 1 ? 600 : 400 }}>{r.trace?.length || r.formula ? <a className="link" role="button" tabIndex={0} onKeyDown={linkKey} title="Xem chỉ tiêu lấy từ đâu" onClick={() => setTraceRow(r)}>{r.name}</a> : r.name}</span> },
    { key: "code", title: "Mã số", width: 80, align: "center", render: (r) => r.code },
    ...(data?.columns ?? []).map((c, i) => ({ key: "v" + i, title: c, width: 170, align: "right" as const, render: (r: StatementRow) => moneyZ(r.values[i]) })),
    ...(trial && compare && books.data ? booksCols(books.data) : []),
  ];
  const waiting = !trial && !run && fx.data && ["need_rate", "pending", "changed", "partial"].includes(fx.data.state) ? fx.data : null;
  return (
    <ReportFrame
      title={(data?.name ?? choices.find((s) => s.code === code)?.label ?? "").toUpperCase()}
      excel={() => downloadReport(code, q, `${code}${mode === "short" ? "b" : mode ? "a" : ""}-${range.to}.xlsx`)}
      sub={`Từ ngày ${dmy(range.from)} đến ngày ${dmy(range.to)}`}
      tools={<><select aria-label="Mẫu báo cáo" value={code} onChange={(e) => setCode(e.target.value)}>{choices.map((s) => <option key={s.code} value={s.code}>{s.label}</option>)}</select>{regime === "TT99" && <select aria-label="Mẫu báo cáo" value={mode} onChange={(e) => setMode(e.target.value as "" | "1" | "short")}><option value="">Báo cáo năm</option><option value="1">Giữa niên độ, dạng đầy đủ</option><option value="short">Giữa niên độ, dạng tóm lược</option></select>}<RangeBar value={range} onChange={setRange} />
        <RowMenu label="báo cáo" items={[
          { label: showHidden ? "Ẩn chỉ tiêu bằng 0" : "Hiện chỉ tiêu bằng 0", run: () => setShowHidden(!showHidden) },
          { label: "Lập và lưu", disabled: trial ? "đang xem số liệu thử, chưa ghi sổ" : mode ? "chỉ lưu được bản báo cáo năm" : undefined, run: () => void save() },
          { label: "Mở bản đã lập", run: () => void reopen() },
        ]} /></>}
    >
      {note && <div className="alert ok" role="status">{note}</div>}
      {runs && <RunsDialog code={code} runs={runs} onOpen={openRun} onClose={() => setRuns(null)} />}
      {run && <div className="alert warn">Đang xem bản đã lập số {run.id}{run.at ? ` lúc ${run.at.slice(0, 16).replace("T", " ")}` : ""}, kỳ {dmy(run.result.from)} – {dmy(run.result.to)}. <a className="link" role="button" tabIndex={0} onKeyDown={linkKey} onClick={() => { setRun(null); setNote(""); }}>Về số liệu hiện tại</a></div>}
      {data?.review_status && <div className="alert warn">{data.review_status}</div>}
      {trial && (
        <div className="alert warn fxr-trial" role="status">
          <b>{data?.simulated ?? "Đang lập số liệu xem thử theo phiếu đánh giá lại."}</b>
          <span className="noprint">
            {" "}<a className="link" role="button" tabIndex={0} onKeyDown={linkKey} onClick={() => setCompare(!compare)}>{compare ? "Ẩn số trên sổ" : "So với số trên sổ"}</a>
            {" · "}<a className="link" href={`#/general/fxreval?doc=${trial}`}>Về phiếu đánh giá lại</a>
            {" · "}<a className="link" role="button" tabIndex={0} onKeyDown={linkKey} onClick={() => { setCompare(false); setP({ fx_doc: "" }); }}>Thoát xem thử</a>
          </span>
        </div>
      )}
      {waiting && (
        <div className="alert warn noprint" role="status">
          {waiting.state === "partial" ? `Đánh giá lại ngoại tệ đến ${dmy(range.to)} chưa đủ.` : `Chưa đánh giá lại ngoại tệ đến ${dmy(range.to)}.`} {waiting.message}{" "}
          <a className="link" href={`#/general/fxreval?date=${range.to}`}>Xem bảng kê</a>
          {waiting.state === "pending" && waiting.doc && <> {" · "}<a className="link" role="button" tabIndex={0} onKeyDown={linkKey} onClick={() => setP({ fx_doc: waiting.doc!.id })}>Xem số liệu thử theo phiếu {waiting.doc.doc_no}</a></>}
        </div>
      )}
      {traceRow && data && <TraceDialog result={data} row={traceRow} onClose={() => setTraceRow(null)} />}
      <DataTable cols={cols} rows={rows} rowKey={(r) => r.code + r.name} onOpen={setTraceRow} canOpen={(r) => !!(r.trace?.length || r.formula)} openTitle="Xem chỉ tiêu lấy số từ đâu" loading={loading} error={error} rowClass={(r) => (r.level === 1 ? "lvl1" : "")} />
      {data && data.checks.length > 0 && (
        <div className="checks">
          {data.checks.map((c, i) => <div key={i} className={c.ok === false ? "bad" : "ok"}>{c.ok === false ? "✗" : "✓"} {c.name ?? c.message}</div>)}
        </div>
      )}
    </ReportFrame>
  );
}
