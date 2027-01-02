import { toast } from "../components/Toast";
import { useModern } from "../skin";
import { Act } from "../components/Act";
import { ReportMeta, RhTitle, ReportTop } from "../components/ReportHead";
import { SCREENS } from "../screens";
import { useOpenRow, vnoCell } from "./Books";
import { BackBar, CellLink, DrillCheck, useDrillTo } from "../components/Drill";
import { NONE, orNone, rangeFrom, rangeParams, useReportParams, type Params } from "../drill";
import { useState } from "react";
import { api, errText } from "../api";
import { DataTable, type Col } from "../components/DataTable";
import { Icon } from "../components/Icons";
import { ProcessFlow } from "../components/ProcessFlow";
import { initRange, RangeBar, type Range } from "../components/RangeBar";
import { dmy, money, moneyZ } from "../format";
import { useApp, useLoad } from "../store";
import type { FormCell, Gtgt01Form, InvoiceList, InvoiceRow, TaxReturnMeta, Tndn03Form, VatOffsetView, VatSummary } from "../types";
import { Page, type P } from "./Modules";
import { CitScreen } from "./Periodic";
import { askConfirm, askReason } from "../components/Ask";
import { TaxXmlButton } from "../components/TaxXml";
import { COMPANY_WIDE, RESPONSIBILITY, TaxEdit } from "./TaxEdit";

interface Pl031aRow { code: string; label: string; formula: string; amount: number; source: string }
interface Pl031a { year: number; rows: Pl031aRow[]; warnings: string[]; review: string; base?: Record<string, number> }
type BookList = InvoiceList & { warnings?: string[]; removed?: (InvoiceRow & { key?: string })[]; original?: Record<string, Record<string, string>> };
type Keyed = InvoiceRow & { key?: string; added?: boolean };

function EditLink({ what, params }: { what: string; params: Params }) {
  const drill = useDrillTo("Báo cáo thuế");
  const open = drill("tax", "edit");
  return open ? <button className="btn" onClick={() => open({ what, ...params })}>Sửa số liệu</button> : null;
}
const Duty = () => <div className="reportfoot small">{RESPONSIBILITY} {COMPANY_WIDE}</div>;

const isDraft = (s?: string) => /^\s*DRAFT/i.test(s ?? "");
const Review = ({ text }: { text?: string }) => (isDraft(text) ? <div className="alert warn">Mẫu tính thuế này đang ở trạng thái DRAFT của lõi VAB: cần kế toán trưởng hoặc chuyên gia thuế đối chiếu trước khi dùng để kê khai.</div> : null);

const rateText = (r: string) => (/^\d+$/.test(r) ? `${r}%` : r || "chưa có thuế suất");
export function pickInvoices<T extends Pick<InvoiceRow, "vat_code" | "party_tax_code" | "party_name">>(rows: T[], p: Params): T[] {
  const rates = p.rate ? p.rate.split(",").map((x) => (x === NONE ? "" : x)) : null;
  return rows.filter((r) => (!rates || rates.includes(r.vat_code)) && (!p.mst || r.party_tax_code.trim() === p.mst)
    && (!p.party || (!r.party_tax_code.trim() && orNone(r.party_name.trim()) === p.party)));
}

function useTaxRange(p: Params): Range {
  const c = useLoad(() => api.get<{ vat_period?: string }>("/company").catch(() => null), []);
  return rangeFrom(p, initRange(c.data?.vat_period === "quarter" ? "quarter" : "month"));
}

type BookRow = InvoiceRow & { sub?: number };
const rateRank = (c: string) => (c === "KKKNT" ? -2 : c === "KCT" ? -1 : /^\d+$/.test(c) ? Number(c) : c ? 1000 : 1001);
export function groupByRate(rows: InvoiceRow[]): BookRow[] {
  const codes = [...new Set(rows.map((r) => r.vat_code))].sort((a, b) => rateRank(a) - rateRank(b) || a.localeCompare(b));
  return codes.flatMap((c) => {
    const g = rows.filter((r) => r.vat_code === c);
    const sum = (k: "base" | "vat") => g.reduce((t, r) => t + r[k], 0);
    return [...g, { ...g[0], voucher_no: "", voucher_id: null, invoice_date: "", form_no: "", series: "", number: "", party_name: "", party_tax_code: "", vat_code: c, base: sum("base"), vat: sum("vat"), sub: g.length } as BookRow];
  });
}

function InvoiceBook({ direction }: { direction: "input" | "output" }) {
  const { company } = useApp();
  const [p, setP] = useReportParams(`tax-${direction}`);
  const range = useTaxRange(p);
  const setRange = (r: Range) => setP(rangeParams(r));
  const open = useOpenRow();
  const { data, error, loading } = useLoad(() => api.get<BookList>("/reports/vat/invoices", { from: range.from, to: range.to, direction }), [direction, range.from, range.to]);
  const mark = (r: Keyed) => (r.added ? "thêm tay" : data?.original?.[r.key ?? ""] ? "đã sửa" : "");
  const out = direction === "output";
  const picked = pickInvoices(data?.rows ?? [], p);
  const conds = [p.rate ? `thuế suất ${p.rate.split(",").map((x) => rateText(x === NONE ? "" : x)).join(", ")}` : "", p.mst ? `mã số thuế ${p.mst}` : "", p.party ? `đối tượng không có mã số thuế: ${p.party}` : ""].filter(Boolean).join(", ");
  const byRate = p.byrate === "1";
  const rows: BookRow[] = byRate ? groupByRate(picked) : picked;
  const all: Col<BookRow>[] = [
    { key: "inv", title: "Số hóa đơn", width: 100, render: (r) => (r.sub ? <b>Cộng {rateText(r.vat_code)}</b> : mark(r) ? <>{r.number} <span className="badge draft">{mark(r)}</span></> : r.number) },
    { key: "s", title: "Ký hiệu", width: 90, render: (r) => `${r.form_no}${r.series}` },
    { key: "d", title: "Ngày hóa đơn", width: 105, render: (r) => (r.sub ? "" : dmy(r.invoice_date)) },
    { key: "n", title: out ? "Tên người mua" : "Tên người bán", render: (r) => (r.sub ? <b>{r.sub} hóa đơn</b> : r.party_name) },
    { key: "t", title: "Mã số thuế", width: 120, render: (r) => r.party_tax_code },
    { key: "r", title: "Thuế suất", width: 80, render: (r) => (/^\d+$/.test(r.vat_code) ? r.vat_code + "%" : r.vat_code) },
    { key: "b", title: out ? "Doanh thu chưa thuế" : "Giá trị chưa thuế", width: 140, align: "right", render: (r) => (r.sub ? <b>{moneyZ(r.base)}</b> : money(r.base)), sum: (r) => (r.sub ? 0 : r.base) },
    { key: "v", title: "Thuế GTGT", width: 120, align: "right", render: (r) => (r.sub ? <b>{moneyZ(r.vat)}</b> : money(r.vat)), sum: (r) => (r.sub ? 0 : r.vat) },
    { key: "no", title: "Số chứng từ", width: 130, render: (r) => (r.sub ? "" : vnoCell(r)), text: (r) => r.voucher_no ?? "" },
  ];
  const cols = byRate ? all.map((c) => ({ ...c, noSort: true })) : all;
  return (
    <div className="listpage">
      <BackBar />
      <div className="toolbar">
        <RangeBar value={range} onChange={setRange} />
        <label className="chk" title="Xếp bảng kê theo thuế suất, có dòng cộng sau mỗi thuế suất; in và xuất Excel theo cách đang xem"><input type="checkbox" checked={byRate} onChange={(e) => setP({ byrate: e.target.checked ? "1" : "" })} /> Cộng theo thuế suất</label>
        <div className="spacer" />
        <EditLink what={direction} params={rangeParams(range)} />
        <button className="iconbtn" aria-label="In" title="In" onClick={() => window.print()}><Icon name="print" /></button>
      </div>
      {(data?.warnings ?? []).map((w, i) => <div key={i} className="alert warn">{w}</div>)}
      <div className="reporthead"><ReportMeta />
        <div className="rh-company">{company}</div>
        <RhTitle>BẢNG KÊ HÓA ĐƠN, CHỨNG TỪ HÀNG HÓA, DỊCH VỤ {out ? "BÁN RA" : "MUA VÀO"}</RhTitle>
        <div className="rh-sub">Từ {dmy(range.from)} đến {dmy(range.to)}{conds ? ` (bản lọc: ${conds})` : ""}</div>
      </div>
      {conds && <div className="alert info noprint" role="status">Chỉ xem hóa đơn {conds}. <button type="button" className="btn small" onClick={() => setP({ rate: "", mst: "", party: "", m: "" })}>Xem đủ bảng kê</button></div>}
      {data && !loading && <DrillCheck p={p} value={picked.reduce((t, r) => t + (p.m === "vat" ? r.vat : r.base), 0)} />}
      <DataTable cols={cols} rows={rows} onOpen={(r) => void open({ voucher_no: r.voucher_no, voucher_id: r.voucher_id })} canOpen={(r) => !!r.voucher_no} rowClass={(r) => (r.sub ? "lvl1" : "")} sumLabel={byRate ? `Tổng (${picked.length} dòng)` : undefined} rowKey={(r, i) => (r.sub ? `cong-${r.vat_code}` : r.voucher_no + i)} loading={loading} error={error} empty="Không có hóa đơn trong kỳ." />
      {data && (
        <div className="reportfoot small">
          Thuế trên bảng kê {moneyZ(data.total_vat)} · trên sổ cái {moneyZ(data.ledger_vat)} ·{" "}
          <span className={data.difference ? "bad" : "ok"}>{data.difference ? `lệch ${moneyZ(data.difference)}` : "khớp"}</span>
        </div>
      )}
      {!!data?.removed?.length && <div className="reportfoot small">Dòng đã bỏ, không cộng vào bảng kê: {data.removed.map((r) => `${r.number || "(không số)"} (${moneyZ(r.base)}, thuế ${moneyZ(r.vat)})`).join("; ")}</div>}
      <Duty />
    </div>
  );
}

function VatSummaryView() {
  const { bump } = useApp();
  const [p, setP] = useReportParams("tax-summary");
  const range = useTaxRange(p);
  const setRange = (r: Range) => setP(rangeParams(r));
  const drill = useDrillTo("Tổng hợp thuế GTGT");
  const books = { input: drill("tax", "input"), output: drill("tax", "output"), ledger: drill("reports", "ledger") };
  const list = (dir: "input" | "output", v: number | undefined, m: "base" | "vat", name: string, rate?: string) => {
    const f = books[dir];
    return <CellLink open={!!v && f && (() => f({ ...rangeParams(range), m, ...(rate === undefined ? {} : { rate: orNone(rate) }) }, { name, value: v ?? 0 }))} title="Xem các hóa đơn">{moneyZ(v)}</CellLink>;
  };
  const [err, setErr] = useState("");
  const [msg, setMsg] = useState("");
  const { data, error, loading } = useLoad(() => api.get<VatSummary>("/reports/vat/summary", { from: range.from, to: range.to }), [range.from, range.to]);
  const offs = useLoad(() => api.get<VatOffsetView[]>("/vat/offsets"), []);
  const offset = async () => {
    if (!(await askConfirm("Khấu trừ thuế GTGT", `Kỳ ${dmy(range.from)} - ${dmy(range.to)}: lập bút toán Nợ 33311 / Có 133, nhiều nhất bằng thuế đầu ra của kỳ?`, { ok: "Lập bút toán" }))) return;
    setErr(""); setMsg("");
    try {
      const r = await api.post<VatOffsetView>("/vat/offset", { from: range.from, to: range.to });
      setMsg(r.id ? `Đã khấu trừ ${moneyZ(r.amount)} (${r.voucher_no}). Còn phải nộp ${moneyZ(r.payable_after)}, còn được khấu trừ ${moneyZ(r.carry_forward_after)}.` : r.reason ?? "Không có số nào để khấu trừ trong kỳ.");
      bump();
    } catch (e) { setErr(errText(e)); }
  };
  const cancel = async (o: VatOffsetView) => {
    const reason = await askReason(`Hủy bút toán khấu trừ ${o.voucher_no ?? ""}`, "Chỉ hủy được lần khấu trừ gần nhất.", { ok: "Hủy bút toán" });
    if (!reason) return;
    try { await api.post(`/vat/offsets/${o.id}/cancel`, { reason }); bump(); } catch (e) { setErr(errText(e)); }
  };
  const line = (label: string, v: number | undefined, strong = false, dir?: "input" | "output", m: "base" | "vat" = "base") => (
    <tr><td>{strong ? <b>{label}</b> : label}</td><td className="u-ta-right">{dir ? list(dir, v, m, label) : strong ? <b>{moneyZ(v)}</b> : moneyZ(v)}</td></tr>
  );
  return (
    <div className="listpage">
      <BackBar />
      <div className="toolbar">
        <RangeBar value={range} onChange={setRange} />
        <div className="spacer" />
        <Act note="Lập bút toán Nợ 33311 / Có 133, nhiều nhất bằng thuế đầu ra của kỳ"><button className="btn primary" onClick={offset}>Khấu trừ thuế GTGT</button></Act>
      </div>
      <ReportTop title="Tổng hợp, khấu trừ thuế GTGT" sub={`Từ ngày ${dmy(range.from)} đến ngày ${dmy(range.to)}`} />
      {err && <div className="alert err">{err}</div>}
      {msg && <div className="alert ok">{msg}</div>}
      {error && <div className="alert err">{error}</div>}
      <Review text={data?.review} />
      <div className="dashrow">
        <div className="panel">
          <div className="panelhead">Tổng hợp thuế GTGT {dmy(range.from)} - {dmy(range.to)}</div>
          {loading ? <p className="muted u-p-12">Đang tải…</p> : (
            <table className="grid"><tbody>
              {line("Doanh thu chịu thuế (bán ra)", data?.output_base, false, "output")}
              {line("Thuế GTGT đầu ra", data?.output_vat, false, "output", "vat")}
              {line("Giá trị hàng hóa, dịch vụ mua vào", data?.input_base, false, "input")}
              {line("Thuế GTGT đầu vào trong kỳ", data?.input_vat, false, "input", "vat")}
              {line("Thuế còn được khấu trừ kỳ trước chuyển sang", data?.carried_in)}
              {line("Tổng thuế được khấu trừ", data?.deductible)}
              {line("Thuế GTGT phải nộp", data?.payable, true)}
              {line("Thuế còn được khấu trừ chuyển kỳ sau", data?.carry_forward, true)}
            </tbody></table>
          )}
        </div>
        <div className="panel">
          <div className="panelhead">Theo thuế suất</div>
          <table className="grid">
            <thead><tr><th>Thuế suất</th><th className="u-ta-right">Bán ra</th><th className="u-ta-right">Thuế ra</th><th className="u-ta-right">Mua vào</th><th className="u-ta-right">Thuế vào</th></tr></thead>
            <tbody>
              {(data?.rows ?? []).map((r) => (
                <tr key={r.vat_code}><td>{rateText(r.vat_code)}</td>
                  {([["output", r.output_base, "base", "Bán ra"], ["output", r.output_vat, "vat", "Thuế ra"], ["input", r.input_base, "base", "Mua vào"], ["input", r.input_vat, "vat", "Thuế vào"]] as const).map(([dir, v, m, n]) => <td key={n} className="u-ta-right">{v ? list(dir, v, m, `${n} ${rateText(r.vat_code)}`, r.vat_code) : ""}</td>)}</tr>
              ))}
              {data && !data.rows.length && <tr className="emptyrow"><td colSpan={5}>Không có hóa đơn trong kỳ.</td></tr>}
            </tbody>
          </table>
          {data && <p className="muted small" style={{ padding: "6px 12px" }}>Sổ cái cuối kỳ: <CellLink open={books.ledger && (() => books.ledger!({ account: "33311", ...rangeParams(range) }))} title="Xem sổ cái TK 33311">33311 còn phải nộp {moneyZ(data.ledger_payable)}</CellLink>, <CellLink open={books.ledger && (() => books.ledger!({ account: "133", ...rangeParams(range) }))} title="Xem sổ cái TK 133">133 còn được khấu trừ {moneyZ(data.ledger_deductible)}</CellLink>.</p>}
        </div>
      </div>
      <div className="panel">
        <div className="panelhead">Các lần khấu trừ thuế GTGT</div>
        <DataTable<VatOffsetView>
          cols={[
            { key: "p", title: "Kỳ", width: 200, render: (o) => `${dmy(o.from)} - ${dmy(o.to)}` },
            { key: "n", title: "Số chứng từ", width: 140, render: (o) => vnoCell(o), text: (o) => o.voucher_no ?? "" },
            { key: "a", title: "Số khấu trừ", align: "right", render: (o) => money(o.amount) },
            { key: "pa", title: "Còn phải nộp", align: "right", render: (o) => money(o.payable_after) },
            { key: "cf", title: "Còn được khấu trừ", align: "right", render: (o) => money(o.carry_forward_after) },
            { key: "s", title: "", width: 90, render: (o) => (o.active ? <button className="btn ghost small" onClick={() => void cancel(o)}>Hủy</button> : <span className="muted small">Đã hủy</span>) },
          ]}
          rows={offs.data ?? []} rowKey={(o) => String(o.id)} loading={offs.loading} error={offs.error} empty="Chưa khấu trừ lần nào." />
      </div>
    </div>
  );
}

export const GTGT_LINES: Record<string, { dir: "input" | "output"; rate: string; m: "base" | "vat" }> = {
  "23": { dir: "input", rate: "KCT,0,5,8,10", m: "base" }, "24": { dir: "input", rate: "0,5,8,10", m: "vat" }, "25": { dir: "input", rate: "0,5,8,10", m: "vat" },
  "26": { dir: "output", rate: "KCT", m: "base" }, "27": { dir: "output", rate: "0,5,8,10,KKKNT", m: "base" }, "28": { dir: "output", rate: "5,8,10", m: "vat" },
  "29": { dir: "output", rate: "0", m: "base" }, "30": { dir: "output", rate: "5", m: "base" }, "31": { dir: "output", rate: "5", m: "vat" },
  "32": { dir: "output", rate: "8,10", m: "base" }, "33": { dir: "output", rate: "8,10", m: "vat" }, "32a": { dir: "output", rate: "KKKNT", m: "base" },
  "34": { dir: "output", rate: "KCT,0,5,8,10,KKKNT", m: "base" }, "35": { dir: "output", rate: "5,8,10", m: "vat" },
};

const cell = (c?: FormCell | null, open?: (() => void) | false, base?: number) => (c ? (
  <span title={`Nguồn: ${c.source}${c.overridden ? " (đã sửa tay)" : ""}${c.overridden && base !== undefined ? `. Số từ sổ: ${moneyZ(base)}` : ""}`}>
    <span className="muted small">[{c.code}]</span> {c.unit === "bp" ? `${(c.amount / 100).toLocaleString("vi-VN")}%` : <CellLink open={!!c.amount && open} title="Xem các hóa đơn của chỉ tiêu">{moneyZ(c.amount)}</CellLink>}
    {c.overridden && <> <span className="badge draft">đã sửa</span></>}
  </span>
) : null);

function SaveReturn({ kind, from, to }: { kind: string; from: string; to: string }) {
  const M = useModern();
  const { bump } = useApp();
  const [msg, setMsg] = useState("");
  const save = async () => {
    setMsg("");
    try {
      if (M) {
        const old = (await api.get<TaxReturnMeta[]>("/tax-returns").catch(() => [] as TaxReturnMeta[])).find((x) => x.kind === kind && x.from === from && x.to === to);
        if (old && !(await askConfirm("Kỳ này đã có bản lưu", `Tờ khai ${KIND_LABEL[kind] ?? kind} ${old.label} đã lưu ngày ${dmy(old.updated_at)}, trạng thái ${old.status === "filed" ? "đã nộp" : "bản nháp"}. Lưu số liệu hiện tại?`, { ok: "Lưu" }))) return;
      }
      const r = await api.post<TaxReturnMeta>("/tax-returns", { kind, from, to, note: "" });
      if (M) toast(`Đã lưu bản nháp ${r.label}: ${r.headline_label} ${moneyZ(r.headline_amount)}.`);
      else setMsg(`Đã lưu bản nháp ${r.label}: ${r.headline_label} ${moneyZ(r.headline_amount)}.`);
      bump();
    } catch (e) { setMsg(errText(e)); }
  };
  return <><button className="btn" onClick={save}>Lưu bản nháp tờ khai</button>{msg && <span className="small muted">{msg}</span>}</>;
}

function Gtgt01View() {
  const { company } = useApp();
  const [p, setP] = useReportParams("tax-gtgt");
  const range = useTaxRange(p);
  const setRange = (r: Range) => setP(rangeParams(r));
  const drill = useDrillTo("Tờ khai 01/GTGT");
  const books = { input: drill("tax", "input"), output: drill("tax", "output") };
  const opener = (c?: FormCell | null) => {
    const t = c && GTGT_LINES[c.code], f = t && books[t.dir];
    return !!c && !!f && (() => f({ ...rangeParams(range), rate: t.rate, m: t.m }, { name: `Chỉ tiêu [${c.code}]`, value: c.amount }));
  };
  const { data, error, loading } = useLoad(() => api.get<Gtgt01Form & { base?: Record<string, number> }>("/reports/vat/return-01gtgt", { from: range.from, to: range.to }), [range.from, range.to]);
  return (
    <div className="listpage">
      <div className="toolbar">
        <RangeBar value={range} onChange={setRange} />
        <SaveReturn kind="gtgt01" from={range.from} to={range.to} />
        <TaxXmlButton kind="gtgt01" q={{ from: range.from, to: range.to }} name={`01GTGT-${range.from}.xml`} disabled={!data || data.period_kind === "custom"} why={data?.period_kind === "custom" ? "Tệp XML chỉ xuất cho đúng một tháng hoặc một quý. Chọn lại kỳ." : undefined} />
        <EditLink what="gtgt" params={rangeParams(range)} />
        <div className="spacer" />
        <button className="iconbtn" aria-label="In" title="In" onClick={() => window.print()}><Icon name="print" /></button>
      </div>
      <Review text={data?.review} />
      {(data?.warnings ?? []).map((w, i) => <div key={i} className="alert warn">{w}</div>)}
      <div className="reporthead"><ReportMeta />
        <div className="rh-company">{company}</div>
        <RhTitle>TỜ KHAI THUẾ GIÁ TRỊ GIA TĂNG</RhTitle>
        <div className="rh-sub">{data ? `${data.form_name} · ${data.period_label}` : ""}</div>
      </div>
      {error && <div className="alert err">{error}</div>}
      {loading && <p className="muted">Đang tải…</p>}
      {data && (
        <div className="gridwrap">
          <table className="grid">
            <thead><tr><th className="u-w-50">STT</th><th>Chỉ tiêu</th><th className="u-w-200 u-ta-right">Giá trị HHDV</th><th className="u-w-200 u-ta-right">Thuế GTGT</th></tr></thead>
            <tbody>
              {data.rows.map((r, i) => (
                <tr key={i} className={r.kind === "heading" ? "lvl1" : ""}>
                  <td className="center">{r.stt}</td>
                  <td>{r.kind === "heading" ? <b>{r.label}</b> : r.label}{r.formula && <span className="muted small"> ({r.formula})</span>}</td>
                  <td className="u-ta-right">{r.kind === "flag" ? (r.value?.amount ? "☑" : "☐") : cell(r.value, opener(r.value), data.base?.[r.value?.code ?? ""])}</td>
                  <td className="u-ta-right">{cell(r.tax, opener(r.tax), data.base?.[r.tax?.code ?? ""])}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
      <Duty />
      <div className="reportfoot muted small">VAB chỉ lập và lưu tờ khai. Nộp tờ khai do bạn thực hiện trên cổng thuế điện tử.</div>
    </div>
  );
}

function Tndn03View() {
  const { company } = useApp();
  const [p, setP] = useReportParams("tax-tndn");
  const year = Number(p.year) || new Date().getFullYear();
  const setYear = (v: number) => setP({ year: String(v) });
  const drill = useDrillTo("Quyết toán thuế TNDN");
  const toB02 = drill("reports", "fs"), toCit = drill("tax", "cit");
  const b02 = toB02 && (() => toB02({ code: "B02", from: `${year}-01-01`, to: `${year}-12-31`, rk: "custom" }));
  const { data, error, loading } = useLoad(() => api.get<Tndn03Form & { base?: Record<string, number> }>("/cit/return-03tndn", { year }), [year]);
  const pl = useLoad(() => api.get<Pl031a>("/cit/return-03tndn/appendix-1a", { year }), [year]);
  return (
    <div className="listpage">
      <div className="toolbar">
        <label className="tlabel">Năm</label>
        <select value={year} onChange={(e) => setYear(Number(e.target.value))}>{[0, 1, 2].map((d) => new Date().getFullYear() - d).map((y) => <option key={y} value={y}>{y}</option>)}</select>
        {data && <SaveReturn kind="tndn03" from={data.from} to={data.to} />}
        <TaxXmlButton kind="tndn03" q={{ year: String(year) }} name={`03TNDN-${year}.xml`} disabled={!data} />
        <EditLink what="tndn" params={{ year: String(year) }} />
        <div className="spacer" />
        <button className="iconbtn" aria-label="In" title="In" onClick={() => window.print()}><Icon name="print" /></button>
      </div>
      <Review text={data?.review} />
      {(data?.warnings ?? []).map((w, i) => <div key={i} className="alert warn">{w}</div>)}
      <div className="reporthead"><ReportMeta />
        <div className="rh-company">{company}</div>
        <RhTitle>TỜ KHAI QUYẾT TOÁN THUẾ THU NHẬP DOANH NGHIỆP</RhTitle>
        <div className="rh-sub">{data ? `${data.form_name} · Năm ${data.year}` : ""}</div>
      </div>
      {error && <div className="alert err">{error}</div>}
      {loading && <p className="muted">Đang tải…</p>}
      {data && (
        <div className="gridwrap">
          <table className="grid">
            <thead><tr><th className="u-w-50">STT</th><th>Chỉ tiêu</th><th className="u-w-220 u-ta-right">Số tiền</th></tr></thead>
            <tbody>
              {data.rows.map((r, i) => (
                <tr key={i} className={r.kind === "heading" ? "lvl1" : ""}>
                  <td className="center">{r.stt}</td>
                  <td>{r.kind === "heading" ? <b>{r.label}</b> : r.kind === "memo" ? <span className="muted">{r.label}</span> : r.label}</td>
                  <td className="u-ta-right">{cell(r.cell, r.cell?.source === "sổ cái" ? b02 : r.cell?.source === "điều chỉnh" ? toCit && (() => toCit({})) : undefined, data.base?.[r.cell?.code ?? ""])}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
      {pl.data && (
        <>
          <div className="reporthead"><ReportMeta /><RhTitle>PHỤ LỤC 03-1A/TNDN: KẾT QUẢ HOẠT ĐỘNG SẢN XUẤT KINH DOANH</RhTitle><div className="rh-sub">Năm {pl.data.year}</div></div>
          <Review text={pl.data.review} />
          {pl.data.warnings.map((w, i) => <div key={i} className="alert warn">{w}</div>)}
          <div className="toolbar noprint"><EditLink what="pl031a" params={{ year: String(year) }} /></div>
          <div className="gridwrap">
            <table className="grid">
              <thead><tr><th className="u-w-60">Mã</th><th>Chỉ tiêu</th><th className="u-w-110">Nguồn</th><th className="u-w-200 u-ta-right">Số tiền</th></tr></thead>
              <tbody>{pl.data.rows.map((r) => <tr key={r.code}><td className="center">[{r.code}]</td><td>{r.label}{r.formula && <span className="muted small"> ({r.formula})</span>}</td><td className="muted small">{r.source}</td><td className="u-ta-right"><CellLink open={!!r.amount && /^B02/.test(r.source) && b02} title="Xem báo cáo kết quả kinh doanh B02">{moneyZ(r.amount)}</CellLink>{r.source === "nhập tay" && !!pl.data?.base && <> <span className="badge draft">đã sửa</span></>}</td></tr>)}</tbody>
            </table>
          </div>
        </>
      )}
      {data && (
        <>
          <div className="reporthead"><ReportMeta /><RhTitle>PHỤ LỤC 03-2A/TNDN: CHUYỂN LỖ TỪ HOẠT ĐỘNG SẢN XUẤT KINH DOANH</RhTitle></div>
          <div className="toolbar noprint"><EditLink what="losses" params={{ year: String(year) }} /></div>
          <div className="gridwrap">
            <table className="grid">
              <thead><tr><th className="u-w-90">Năm phát sinh lỗ</th><th className="u-ta-right">Số lỗ phát sinh</th><th className="u-ta-right">Đã chuyển các kỳ trước</th><th className="u-ta-right">Chuyển kỳ này</th><th className="u-ta-right">Còn được chuyển</th><th className="u-w-120">Chuyển đến hết năm</th></tr></thead>
              <tbody>
                {data.losses.map((l) => <tr key={l.year}><td className="center">{l.year}</td><td className="u-ta-right">{moneyZ(l.amount)}</td><td className="u-ta-right">{moneyZ(l.used_before)}</td><td className="u-ta-right">{moneyZ(l.used_now)}</td><td className="u-ta-right">{moneyZ(l.remaining)}</td><td className="center">{l.last_year}</td></tr>)}
                {data.losses.length === 0 && <tr className="emptyrow"><td colSpan={6}>Không có lỗ được chuyển.</td></tr>}
              </tbody>
            </table>
          </div>
        </>
      )}
      <Duty />
      <div className="reportfoot muted small">VAB chỉ lập và lưu tờ khai. Nộp tờ khai do bạn thực hiện trên cổng thuế điện tử.</div>
    </div>
  );
}

const KIND_LABEL: Record<string, string> = { gtgt01: "01/GTGT", tndn03: "03/TNDN", kk05: "05/KK-TNCN", qtt05: "05/QTT-TNCN" };

function ReturnsView() {
  const { bump } = useApp();
  const [err, setErr] = useState("");
  const { data, error, loading } = useLoad(() => api.get<TaxReturnMeta[]>("/tax-returns"), []);
  const del = async (r: TaxReturnMeta) => {
    if (!(await askConfirm("Xóa bản nháp tờ khai", `Xóa bản nháp tờ khai ${KIND_LABEL[r.kind] ?? r.kind} ${r.label}?`, { ok: "Xóa", danger: true }))) return;
    try { await api.del(`/tax-returns/${r.id}`); bump(); } catch (e) { setErr(errText(e)); }
  };
  return (
    <div className="listpage">
      <div className="toolbar"><span className="muted small">Bản nháp lưu lại số liệu tại lúc lưu. Ghi nhận đã nộp và nộp tờ khai do bạn làm trên cổng thuế.</span></div>
      {err && <div className="alert err">{err}</div>}
      <DataTable<TaxReturnMeta>
        cols={[
          { key: "k", title: "Tờ khai", width: 110, render: (r) => KIND_LABEL[r.kind] ?? r.kind },
          { key: "l", title: "Kỳ", width: 140, render: (r) => r.label },
          { key: "h", title: "Chỉ tiêu chính", render: (r) => r.headline_label },
          { key: "a", title: "Số tiền", width: 140, align: "right", render: (r) => moneyZ(r.headline_amount) },
          { key: "s", title: "Trạng thái", width: 120, render: (r) => <span className={"badge " + (r.status === "filed" ? "posted" : "draft")}>{r.status === "filed" ? "Đã nộp" : "Bản nháp"}</span> },
          { key: "u", title: "Cập nhật", width: 110, render: (r) => dmy(r.updated_at) },
          { key: "x", title: "", width: 60, render: (r) => (r.status === "draft" ? <button className="btn ghost small" onClick={() => void del(r)}>Xóa</button> : null) },
        ]}
        rows={data ?? []} rowKey={(r) => String(r.id)} loading={loading} error={error} empty="Chưa lưu tờ khai nào." />
    </div>
  );
}

export function TaxModule({ tab, setTab, go }: P) {
  const tabs = SCREENS.tax;
  return (
    <Page title="Thuế" tabs={tabs} tab={tab} setTab={setTab}>
      {tab === "flow" && (
        <ProcessFlow
          title="Quy trình kê khai thuế"
          nodes={[
            { id: "buy", label: "Hóa đơn mua vào", icon: "buy", col: 0, row: 0, onClick: () => go("buy", "list") },
            { id: "sell", label: "Hóa đơn bán ra", icon: "sell", col: 0, row: 1, onClick: () => go("sell", "list") },
            { id: "in", label: "Bảng kê mua vào", icon: "count", col: 1, row: 0, onClick: () => setTab("input"), tone: "book" },
            { id: "out", label: "Bảng kê bán ra", icon: "count", col: 1, row: 1, onClick: () => setTab("output"), tone: "book" },
            { id: "sum", label: "Khấu trừ thuế GTGT", icon: "balance", col: 2, row: 0, onClick: () => setTab("summary") },
            { id: "gtgt", label: "Tờ khai 01/GTGT", icon: "tax", col: 3, row: 0, onClick: () => setTab("gtgt"), tone: "end" },
            { id: "tndn", label: "Quyết toán TNDN", icon: "report", col: 3, row: 1, onClick: () => setTab("tndn"), tone: "end" },
          ]}
          edges={[["buy", "in"], ["sell", "out"], ["in", "sum"], ["out", "sum"], ["sum", "gtgt"], ["gtgt", "tndn"]]}
          links={[
            { label: "Bảng kê hóa đơn mua vào", onClick: () => setTab("input") },
            { label: "Bảng kê hóa đơn bán ra", onClick: () => setTab("output") },
            { label: "Tờ khai đã lưu", onClick: () => setTab("returns") },
          ]}
        />
      )}
      {tab === "input" && <InvoiceBook direction="input" />}
      {tab === "output" && <InvoiceBook direction="output" />}
      {tab === "summary" && <VatSummaryView />}
      {tab === "gtgt" && <Gtgt01View />}
      {tab === "tndn" && <Tndn03View />}
      {tab === "returns" && <ReturnsView />}
      {tab === "edit" && <TaxEdit />}
      {tab === "cit" && <CitScreen />}
    </Page>
  );
}
