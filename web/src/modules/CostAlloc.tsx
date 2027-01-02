import { BackBar, CellLink, useDrillTo } from "../components/Drill";
import { orNone, rangeFrom, rangeParams, useReportParams } from "../drill";
import { useMemo, useState } from "react";
import { api, errText } from "../api";
import { askConfirm } from "../components/Ask";
import { DataTable, type Col } from "../components/DataTable";
import { Icon } from "../components/Icons";
import { Modal } from "../components/Modal";
import { initRange, RangeBar, type Range } from "../components/RangeBar";
import { dmy, moneyZ, parseDec, uid } from "../format";
import { useApp, useLoad } from "../store";

interface AllocLine { dim: string; code: string; name: string; ratio: number; amount: number }
interface AllocCost { account: string; account_name: string; source: number; source_now: number; percent: number; amount: number; lines: AllocLine[] }
export interface Alloc { id: number; code: string; name: string; kind: string; kind_label: string; from: string; to: string; basis: string; note: string; total: number; stale: boolean; costs: AllocCost[]; version: number }
interface Source { account: string; name: string; amount: number; used_in?: string | null }
interface Basis { dim: string; code: string; name: string; value: number; ratio: number }
interface DimValue { id: string; kind: string; code: string; name: string; active: boolean }
interface ReportRow { dim: string; code: string; name: string; revenue: number; direct_cost: number; allocated: number; result: number }
interface Report { kind_label: string; rows: ReportRow[]; total: ReportRow; sheets: string[]; warnings: string[] }

export const ALLOC_KINDS: [string, string][] = [["department", "Phòng ban, đơn vị"], ["project", "Công trình, vụ việc"], ["contract", "Hợp đồng"]];
const BASIS: [string, string][] = [["manual", "Tự nhập tỷ lệ"], ["revenue", "Theo doanh thu"], ["direct_cost", "Theo chi phí trực tiếp"]];
const FULL = 10_000;

export const toBp = (s: string) => Math.round(parseDec(s.replace(".", ",")) * 100);
export const fromBp = (n: number) => (n / 100).toLocaleString("vi-VN", { maximumFractionDigits: 2 });

export function splitByWeight(total: number, weights: number[]): number[] {
  const w = weights.map((x) => BigInt(Math.max(x, 0)));
  const sum = w.reduce((a, b) => a + b, 0n);
  if (sum === 0n || total <= 0) return weights.map(() => 0);
  const parts = w.map((x) => (BigInt(total) * x) / sum);
  const rest = w.map((x, i) => ({ i, r: (BigInt(total) * x) % sum })).sort((a, b) => (a.r === b.r ? a.i - b.i : a.r > b.r ? -1 : 1));
  const out = parts.map(Number);
  let left = total - out.reduce((a, b) => a + b, 0);
  for (const { i } of rest) { if (left <= 0) break; out[i] += 1; left -= 1; }
  return out;
}

export interface AllocForm { code: string; name: string; kind: string; from: string; to: string; basis: string; note: string; ratios: Record<string, string>; costs: Record<string, { on: boolean; percent: string; own: boolean; ratios: Record<string, string> }> }

const listRatios = (r: Record<string, string>) => Object.entries(r).map(([dim, t]) => ({ dim, ratio: toBp(t) })).filter((x) => x.ratio > 0);
const sumBp = (r: Record<string, string>) => listRatios(r).reduce((a, x) => a + x.ratio, 0);

export function buildAlloc(f: AllocForm): { body?: object; error?: string } {
  if (!f.code.trim() || /\s/.test(f.code.trim())) return { error: "Nhập mã bảng, không có khoảng trắng." };
  if (!f.name.trim()) return { error: "Nhập tên bảng." };
  if (!f.from || !f.to || f.from > f.to) return { error: "Chọn kỳ phân bổ." };
  const costs = Object.entries(f.costs).filter(([, c]) => c.on);
  if (!costs.length) return { error: "Chọn ít nhất một tài khoản chi phí." };
  const shared = costs.some(([, c]) => !c.own);
  if (shared && sumBp(f.ratios) !== FULL) return { error: `Tổng tỷ lệ chung đang là ${fromBp(sumBp(f.ratios))} %, phải đúng 100 %.` };
  for (const [account, c] of costs) {
    if (c.own && sumBp(c.ratios) !== FULL) return { error: `Tổng tỷ lệ của TK ${account} đang là ${fromBp(sumBp(c.ratios))} %, phải đúng 100 %.` };
    const p = toBp(c.percent);
    if (p < 1 || p > FULL) return { error: `TK ${account}: phần đem phân bổ phải từ 0,01 % đến 100 %.` };
  }
  return { body: { code: f.code.trim(), name: f.name.trim(), kind: f.kind, from: f.from, to: f.to, basis: f.basis, note: f.note.trim(), ratios: listRatios(f.ratios), costs: costs.map(([account, c]) => ({ account, percent: toBp(c.percent), ratios: c.own ? listRatios(c.ratios) : [] })) } };
}

const Msg = ({ m }: { m: { ok: boolean; t: string } | null }) => (m ? <div className={`alert ${m.ok ? "ok" : "err"}`} role={m.ok ? "status" : "alert"}>{m.t}</div> : null);

export function CostAllocScreen() {
  const [view, setView] = useState<"list" | "report">("list");
  const [edit, setEdit] = useState<Alloc | "new" | null>(null);
  const list = useLoad(() => api.get<Alloc[]>("/cost-allocations"), []);
  const cols: Col<Alloc>[] = [
    { key: "c", title: "Mã", width: 110, render: (a) => a.code },
    { key: "n", title: "Tên bảng", render: (a) => a.name },
    { key: "k", title: "Phân bổ cho", width: 170, render: (a) => a.kind_label },
    { key: "p", title: "Kỳ", width: 200, render: (a) => `${dmy(a.from)} đến ${dmy(a.to)}` },
    { key: "a", title: "Tài khoản", width: 160, render: (a) => a.costs.map((x) => x.account).join(", ") },
    { key: "t", title: "Số phân bổ", width: 140, align: "right", render: (a) => moneyZ(a.total) },
    { key: "s", title: "Tình trạng", width: 150, render: (a) => (a.stale ? <span className="errc">Cần tính lại</span> : "Khớp sổ") },
  ];
  return (
    <div className="listpage">
      <div className="toolbar">
        <button className={"btn small" + (view === "list" ? " primary" : "")} aria-pressed={view === "list"} onClick={() => setView("list")}>Bảng phân bổ</button>
        <button className={"btn small" + (view === "report" ? " primary" : "")} aria-pressed={view === "report"} onClick={() => setView("report")}>Kết quả sau phân bổ</button>
        <span className="muted small">Chỉ dùng cho báo cáo quản trị, không ghi sổ kế toán.</span><div className="spacer" />
        {view === "list" && <button className="btn primary" onClick={() => setEdit("new")}><Icon name="plus" size={15} /> Thêm bảng</button>}
      </div>
      {view === "list" ? <DataTable cols={cols} rows={list.data ?? []} rowKey={(a) => String(a.id)} onOpen={setEdit} loading={list.loading} error={list.error} empty="Chưa có bảng phân bổ. Lập bảng để chia chi phí chung chưa gắn phòng ban, công trình, hợp đồng." /> : <AllocReportView />}
      {edit && <AllocDialog key={edit === "new" ? "new" : edit.id} item={edit === "new" ? null : edit} onClose={() => setEdit(null)} onSaved={() => { setEdit(null); list.reload(); }} onStale={list.reload} />}
    </div>
  );
}

const REVENUE = "511,521,515,711";
const COSTS = "632,635,641,642,811";

export function AllocReportView() {
  const [p, setP] = useReportParams("mgmt.alloc");
  const kind = p.kind || "department";
  const setKind = (v: string) => setP({ kind: v });
  const range = rangeFrom(p, initRange("year"));
  const setRange = (v: Range) => setP(rangeParams(v));
  const lines = useDrillTo("Kết quả sau phân bổ")("reports", "lines");
  const open = (x: ReportRow, key: keyof ReportRow) => lines && !!x[key] && (() => lines(
    { account: key === "revenue" ? REVENUE : COSTS, turnover: "1", side: key === "revenue" ? "credit" : "debit", [kind]: orNone(x.code), ...rangeParams(range) },
    { name: `${key === "revenue" ? "Doanh thu, thu nhập" : "Chi phí ghi thẳng"} của ${x.name}`, value: x[key] as number }));
  const r = useLoad(() => api.get<Report>("/cost-allocations/report", { kind, from: range.from, to: range.to }), [kind, range.from, range.to]);
  const num = (key: keyof ReportRow, title: string): Col<ReportRow> => ({ key, title, width: 150, align: "right", render: (x) => <CellLink open={(key === "revenue" || key === "direct_cost") && open(x, key)}>{moneyZ(x[key] as number)}</CellLink>, text: (x) => moneyZ(x[key] as number), sum: (x) => x[key] as number });
  return (
    <>
      <BackBar />
      <div className="toolbar"><label>Theo</label><select aria-label="Theo chiều" value={kind} onChange={(e) => setKind(e.target.value)}>{ALLOC_KINDS.map(([k, l]) => <option key={k} value={k}>{l}</option>)}</select><RangeBar value={range} onChange={setRange} /></div>
      {r.data?.warnings.map((w) => <div key={w} className="alert warn">{w}</div>)}
      <DataTable cols={[
        { key: "code", title: "Mã", width: 120, render: (x: ReportRow) => x.code },
        { key: "name", title: "Tên", render: (x: ReportRow) => x.name },
        num("revenue", "Doanh thu, thu nhập"), num("direct_cost", "Chi phí ghi thẳng"), num("allocated", "Chi phí phân bổ"), num("result", "Lãi, lỗ"),
      ]} rows={r.data?.rows ?? []} rowKey={(x) => x.dim || "none"} onOpen={lines && ((x) => (open(x, "direct_cost") || open(x, "revenue") || undefined)?.())} openCol="name" canOpen={(x) => !!(x.direct_cost || x.revenue)} openTitle="Xem các chứng từ ghi thẳng cho dòng này" loading={r.loading} error={r.error} empty="Kỳ này chưa có doanh thu, chi phí." sumLabel="Cộng" />
      {r.data && <p className="muted small u-m-6-12">{r.data.sheets.length ? `Đã tính các bảng phân bổ: ${r.data.sheets.join(", ")}. ` : "Chưa có bảng phân bổ nào nằm trọn trong kỳ này. "}Tổng cộng khớp lãi, lỗ trước thuế TNDN trên sổ cái.</p>}
    </>
  );
}

function AllocDialog({ item, onClose, onSaved, onStale }: { item: Alloc | null; onClose: () => void; onSaved: () => void; onStale: () => void }) {
  const { bump } = useApp();
  const start = useMemo(() => initRange("month"), []);
  const [f, setF] = useState<AllocForm>(() => {
    const text = (c?: AllocCost) => Object.fromEntries((c?.lines ?? []).map((l) => [l.dim, fromBp(l.ratio)]));
    const first = text(item?.costs[0]);
    const same = (c: AllocCost) => JSON.stringify(Object.entries(text(c)).sort()) === JSON.stringify(Object.entries(first).sort());
    return {
      code: item?.code ?? "", name: item?.name ?? "", kind: item?.kind ?? "department", from: item?.from ?? start.from, to: item?.to ?? start.to, basis: item?.basis ?? "manual", note: item?.note ?? "", ratios: first,
      costs: Object.fromEntries((item?.costs ?? []).map((c) => [c.account, { on: true, percent: fromBp(c.percent), own: !same(c), ratios: same(c) ? {} : text(c) }])),
    };
  });
  const [msg, setMsg] = useState<{ ok: boolean; t: string } | null>(null);
  const [range, setRange] = useState(item ? { key: "custom" as const, from: item.from, to: item.to } : start);
  const okRange = !!range.from && !!range.to && range.from <= range.to;
  const dims = useLoad(() => api.get<DimValue[]>("/dimensions"), []);
  const src = useLoad(() => (okRange ? api.get<Source[]>("/cost-allocations/sources", { kind: f.kind, from: range.from, to: range.to, ...(item ? { exclude: String(item.id) } : {}) }) : Promise.resolve([] as Source[])), [f.kind, range.from, range.to]);
  const values = (dims.data ?? []).filter((d) => d.kind === f.kind && (d.active || f.ratios[d.id]));
  const sources = useMemo(() => {
    const l = [...(src.data ?? [])];
    for (const c of item?.costs ?? []) if (src.data && !l.some((x) => x.account === c.account)) l.push({ account: c.account, name: c.account_name, amount: 0 });
    return l;
  }, [src.data, item]);
  const cost = (a: string) => f.costs[a] ?? { on: false, percent: "100", own: false, ratios: {} };
  const setCost = (a: string, p: Partial<AllocForm["costs"][string]>) => setF({ ...f, costs: { ...f.costs, [a]: { ...cost(a), ...p } } });
  const chosen = sources.filter((s) => cost(s.account).on);
  const share = (s: Source) => splitByWeight(s.amount, [toBp(cost(s.account).percent), FULL - toBp(cost(s.account).percent)])[0];
  const parts = chosen.map((s) => {
    const c = cost(s.account), r = c.own ? c.ratios : f.ratios;
    const ids = values.filter((v) => toBp(r[v.id] ?? "") > 0).map((v) => v.id);
    const amounts = sumBp(r) === FULL ? splitByWeight(share(s), ids.map((id) => toBp(r[id]))) : ids.map(() => 0);
    return new Map(ids.map((id, i) => [id, amounts[i]] as const));
  });
  const fill = async () => {
    setMsg(null);
    try {
      const b = await api.get<Basis[]>("/cost-allocations/basis", { kind: f.kind, from: range.from, to: range.to, basis: f.basis });
      if (!b.length) return setMsg({ ok: false, t: "Trong kỳ chưa có số phát sinh gắn chiều này để tính tỷ lệ." });
      setF({ ...f, ratios: Object.fromEntries(b.map((x) => [x.dim, fromBp(x.ratio)])) });
    } catch (e) { setMsg({ ok: false, t: errText(e) }); }
  };
  const save = async () => {
    const b = buildAlloc({ ...f, from: range.from, to: range.to });
    if (b.error) return setMsg({ ok: false, t: b.error });
    try { if (item) await api.put(`/cost-allocations/${item.id}`, { ...b.body, expected_version: item.version }); else await api.post("/cost-allocations", b.body, uid()); bump(); onSaved(); } catch (e) { setMsg({ ok: false, t: errText(e) }); onStale(); }
  };
  const remove = async () => {
    if (!item || !(await askConfirm("Xóa bảng phân bổ", `Xóa bảng ${item.code}? Sổ kế toán không đổi.`, { ok: "Xóa", danger: true }))) return;
    try { await api.del(`/cost-allocations/${item.id}`); bump(); onSaved(); } catch (e) { setMsg({ ok: false, t: errText(e) }); }
  };
  const cell = (r: Record<string, string>, id: string, set: (t: string) => void, label: string) => <input className="num" inputMode="decimal" aria-label={label} value={r[id] ?? ""} onChange={(e) => set(e.target.value)} />;
  return (
    <Modal wide="xl" title={item ? `Bảng phân bổ ${item.code}` : "Thêm bảng phân bổ chi phí"} onClose={onClose} footer={<>
      {item && <button className="btn ghost danger" onClick={() => void remove()}>Xóa bảng</button>}<div className="spacer" />
      <button className="btn ghost" onClick={onClose}>Đóng</button><button className="btn primary" onClick={() => void save()}>{item ? "Tính lại và cất" : "Cất"}</button></>}>
      <Msg m={msg} />
      {item?.stale && <div className="alert warn">Chi phí trên sổ đã đổi sau khi lập bảng. Bấm Tính lại và cất để lấy số mới.</div>}
      <div className="form2">
        <label>Mã bảng (*)</label><input aria-label="Mã bảng" value={f.code} placeholder="VD: PB202603" onChange={(e) => setF({ ...f, code: e.target.value })} />
        <label>Tên bảng (*)</label><input aria-label="Tên bảng" value={f.name} placeholder="VD: Phân bổ chi phí quản lý tháng 3" onChange={(e) => setF({ ...f, name: e.target.value })} />
        <label>Phân bổ cho</label><select aria-label="Phân bổ cho" value={f.kind} onChange={(e) => setF({ ...f, kind: e.target.value, ratios: {}, costs: {} })}>{ALLOC_KINDS.map(([k, l]) => <option key={k} value={k}>{l}</option>)}</select>
        <label>Ghi chú</label><input aria-label="Ghi chú" value={f.note} onChange={(e) => setF({ ...f, note: e.target.value })} />
      </div>
      <RangeBar value={range} onChange={setRange} />
      <h4 className="u-m-12-0-4">1. Chi phí chưa gắn trong kỳ</h4>
      {src.error && <div className="alert err" role="alert">{src.error}</div>}
      <table className="grid edit compact">
        <thead><tr><th className="u-w-36" /><th className="u-w-80">TK</th><th>Tên</th><th className="num u-w-140">Chi phí chưa gắn</th><th className="u-w-130">Phần phân bổ (%)</th><th className="num u-w-140">Số phân bổ</th><th className="u-w-110">Tỷ lệ riêng</th></tr></thead>
        <tbody>{sources.length === 0 && <tr className="emptyrow"><td colSpan={7}>{src.loading ? "Đang tải…" : "Không có chi phí 632, 635, 641, 642, 811 nào chưa gắn trong kỳ này."}</td></tr>}
          {sources.map((s) => { const c = cost(s.account); return (
            <tr key={s.account}>
              <td className="center"><input type="checkbox" aria-label={`Phân bổ TK ${s.account}`} disabled={!!s.used_in} checked={c.on} onChange={(e) => setCost(s.account, { on: e.target.checked })} /></td>
              <td className="center">{s.account}</td><td className="muted">{s.name}{s.used_in ? ` (đã phân bổ ở bảng ${s.used_in})` : ""}</td><td className="num">{moneyZ(s.amount)}</td>
              <td>{c.on && <input className="num" aria-label={`Phần phân bổ TK ${s.account}`} value={c.percent} onChange={(e) => setCost(s.account, { percent: e.target.value })} />}</td>
              <td className="num">{c.on ? moneyZ(share(s)) : ""}</td>
              <td className="center">{c.on && <input type="checkbox" aria-label={`Tỷ lệ riêng TK ${s.account}`} checked={c.own} onChange={(e) => setCost(s.account, { own: e.target.checked, ratios: e.target.checked ? { ...f.ratios } : {} })} />}</td>
            </tr>); })}</tbody>
      </table>
      <h4 className="u-m-12-0-4">2. Tỷ lệ</h4>
      <div className="toolbar u-p-4-0 u-bd-0">
        <select aria-label="Cách lấy tỷ lệ" value={f.basis} onChange={(e) => setF({ ...f, basis: e.target.value })}>{BASIS.map(([k, l]) => <option key={k} value={k}>{l}</option>)}</select>
        {f.basis !== "manual" && <button className="btn small" onClick={() => void fill()}>Tính tỷ lệ chung</button>}
        <span className={sumBp(f.ratios) === FULL ? "muted small" : "errc small"}>Tổng tỷ lệ chung: {fromBp(sumBp(f.ratios))} %</span>
      </div>
      {dims.data && values.length === 0 ? <div className="alert warn">Chưa có {ALLOC_KINDS.find(([k]) => k === f.kind)?.[1].toLowerCase()} nào trong danh mục. Khai báo ở Danh mục trước.</div> : (
        <table className="grid edit compact">
          <thead><tr><th className="u-w-110">Mã</th><th>Tên</th><th className="u-w-110">Tỷ lệ chung (%)</th>{chosen.map((s) => <th key={s.account} className="u-w-190">TK {s.account}</th>)}<th className="num u-w-140">Cộng nhận</th></tr></thead>
          <tbody>{values.map((v) => (
            <tr key={v.id}><td className="center">{v.code}</td><td className="muted">{v.name}</td>
              <td>{cell(f.ratios, v.id, (t) => setF({ ...f, ratios: { ...f.ratios, [v.id]: t } }), `Tỷ lệ ${v.code}`)}</td>
              {chosen.map((s, i) => { const c = cost(s.account), n = moneyZ(parts[i].get(v.id) ?? 0); return <td key={s.account} className="num">{c.own ? <span style={{ display: "flex", gap: 6, alignItems: "center" }}>{cell(c.ratios, v.id, (t) => setCost(s.account, { ratios: { ...c.ratios, [v.id]: t } }), `Tỷ lệ ${v.code} TK ${s.account}`)}<span>{n}</span></span> : n}</td>; })}
              <td className="num">{moneyZ(parts.reduce((a, p) => a + (p.get(v.id) ?? 0), 0))}</td></tr>))}</tbody>
          <tfoot><tr><td colSpan={3}>Cộng</td>{chosen.map((s, i) => <td key={s.account} className="num">{moneyZ([...parts[i].values()].reduce((a, b) => a + b, 0))}</td>)}<td className="num">{moneyZ(parts.reduce((a, p) => a + [...p.values()].reduce((x, y) => x + y, 0), 0))}</td></tr></tfoot>
        </table>)}
    </Modal>
  );
}
