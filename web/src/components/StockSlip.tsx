import { useAccWarn } from "../accwarn";
import { Fragment, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { api, errText } from "../api";
import { dmy, isoToday, moneyZ, uid } from "../format";
import { lotHint, lotsOf } from "../lots";
import { printDocView } from "../stockprint";
import { cellQty, normLines, parsePasted, prefillFrom, setDims, DOC_STATUS, SLIP_TITLE, sourceRoom, type IssueSourceRow, type LineSource, type LotBalance, type LotPick, type Norm, type OnHandRow, type SlipKind, type SlipPrefill, type SourcePick, type StockDocInput, type StockDocView, type StockReason } from "../stockdoc";
import { useApp, useLoad } from "../store";
import { PickSourcesDialog, srcId } from "./IssuePick";
import { PostingPreview } from "./PostingPreview";
import { confirmPairs } from "../pairs";
import { baseQty, parseUnits } from "../units";
import { DateInput } from "./DateInput";
import { Icon } from "./Icons";
import { Modal } from "./Modal";
import { MoneyInput } from "./MoneyInput";
import { focusDateMiss } from "../datemiss";
import { missIssues, NO_MARK, type Issue, type Mark } from "../formcheck";
import { useModern } from "../skin";
import { LoadErr } from "./LoadErr";
import { focusNewRow } from "../a11y";
import { Picker, type PickItem } from "./Picker";
import { toast } from "./Toast";
import { qtyNum, qtyShow, qtyToApi, useStockCatalog } from "./TradeForm";
import { printUnitOf, usePrintHeader } from "../modules/Books";
import { docSo, openPrintWindow } from "../print";

export { SLIP_TITLE, type LotPick, type SlipKind } from "../stockdoc";

export interface SlipLine {
  k: string; item: string; qty: string; amount: number; memo: string; price?: number; lots?: LotPick[]; account?: string; inv?: string | null;
  cu?: string; cf?: number; lot_no?: string; expiry?: string;
  src?: LineSource; dims?: Record<string, string>;
}

export const slipQty = (l: { qty: string; cf?: number }) => (l.cf && l.cf !== 1 ? baseQty(Number(qtyToApi(l.qty)) || 0, l.cf) : qtyToApi(l.qty));
export const slipNote = (l: { qty: string; cf?: number; cu?: string }) => (l.cf && l.cf !== 1 && l.cu ? ` (${l.qty} ${l.cu})` : "");
interface StockLot { move_id: number; date: string; kind: string; qty: string; remaining_qty: string; amount: number; memo: string }
export const slipDims = (costObject: string, project: string): Record<string, string> | null =>
  costObject || project ? { ...(costObject ? { cost_object: costObject } : {}), ...(project ? { project } : {}) } : null;
const blank = (): SlipLine => ({ k: uid(), item: "", qty: "", amount: 0, memo: "" });
const r4 = (n: number) => Math.round(n * 1e4) / 1e4;
const DIM_LABEL: Record<string, string> = { cost_object: "Đối tượng THCP", project: "Công trình", contract: "Hợp đồng", statistic: "Mã thống kê" };

function fillLine(p: SourcePick): { line: SlipLine; row: IssueSourceRow; auto: string[] } {
  const r = p.row;
  const dims = setDims(r.dims);
  const line: SlipLine = {
    k: uid(), item: r.item, qty: qtyShow(p.qty), amount: 0, memo: "", inv: r.account || null, lot_no: r.lot_no, expiry: r.expiry ?? "", account: "",
    lots: r.method === "specific" ? [{ receipt_move_id: r.receipt_move_id, qty: p.qty }] : [],
    src: { key: r.key, line: r.line }, ...(Object.keys(dims).length ? { dims } : {}),
  };
  const auto = [`${line.k}:item`, `${line.k}:qty`, ...(r.account ? [`${line.k}:inv`] : []), ...(r.lot_no ? [`${line.k}:lot_no`, `${line.k}:expiry`] : []), ...(line.dims ? [`${line.k}:dims`] : [])];
  return { line, row: r, auto };
}

const Fill = ({ on, className, children }: { on: boolean; className?: string; children: ReactNode }) => (
  <span className={on ? "vabfill" + (className ? ` ${className}` : "") : "fillbox"}>{children}</span>
);
const withDim = (d: Record<string, string> | undefined, k: string, v: string): Record<string, string> => {
  const n = { ...(d ?? {}) };
  if (v) n[k] = v; else delete n[k];
  return n;
};

export function slipIssues(kind: SlipKind, lines: SlipLine[], specific: (item: string) => boolean = () => false, noOf: (l: SlipLine, i: number) => number = (_l, i) => i + 1): { used: SlipLine[]; issues: Issue[] } {
  const used = lines.filter((l) => l.item || l.qty.trim() || l.amount);
  const issues: Issue[] = [];
  if (!used.length) issues.push({ msg: "Phiếu chưa có mặt hàng nào.", name: "chưa có mặt hàng nào", tab: "lines" });
  for (const [i, l] of used.entries()) {
    const n = noOf(l, i);
    const at = (c: string, msg: string) => { issues.push({ msg: `Dòng ${n}: ${msg}`, k: l.k, n, c, tab: "lines" }); };
    const hasQty = Number(qtyToApi(l.qty)) > 0;
    if (!l.item) at("item", "chọn mặt hàng.");
    if (!hasQty) at("qty", "số lượng phải lớn hơn 0.");
    if (kind === "receipt" && !(l.amount > 0)) at("amount", "nhập giá trị nhập kho (đơn giá hoặc thành tiền).");
    if (kind === "transfer" && specific(l.item)) at("item", "mặt hàng tính giá đích danh chưa chuyển kho được. Dùng phiếu xuất chọn lô, rồi phiếu nhập ở kho mới.");
    if (kind === "issue" && specific(l.item)) {
      const sum = (l.lots ?? []).reduce((s, x) => s + Number(x.qty), 0);
      if (!l.lots?.length) at("item", "mặt hàng tính giá đích danh, bấm Chọn lô để chọn lô xuất.");
      else if (hasQty && Math.abs(sum - Number(slipQty(l))) > 1e-9) at("qty", `tổng số lượng các lô (${sum}) phải bằng số lượng xuất.`);
    }
  }
  return { used, issues };
}
export function checkSlipLines(kind: SlipKind, lines: SlipLine[], specific: (item: string) => boolean = () => false): { used: SlipLine[]; error: string } {
  const { used, issues } = slipIssues(kind, lines, specific);
  return { used, error: issues[0]?.msg ?? "" };
}

export function LotDialog({ item, warehouse, qty, value, onClose, onPick }: { item: string; warehouse: string; qty: string; value: LotPick[]; onClose: () => void; onPick: (l: LotPick[]) => void }) {
  const [lots, setLots] = useState<StockLot[] | null>(null);
  const [err, setErr] = useState("");
  const [pick, setPick] = useState<Record<number, string>>(() => Object.fromEntries(value.map((v) => [v.receipt_move_id, qtyShow(v.qty)])));
  useEffect(() => { api.get<StockLot[]>("/stock/lots", { item, warehouse }).then(setLots, (e) => setErr(errText(e))); }, [item, warehouse]);
  const sum = Object.values(pick).reduce((s, q) => s + (Number(qtyToApi(q)) || 0), 0);
  const ok = () => {
    const out = Object.entries(pick).filter(([, q]) => Number(qtyToApi(q)) > 0).map(([id, q]) => ({ receipt_move_id: Number(id), qty: qtyToApi(q) }));
    for (const o of out) { const l = lots?.find((x) => x.move_id === o.receipt_move_id); if (l && Number(o.qty) > Number(l.remaining_qty)) { setErr(`Lô ngày ${dmy(l.date)} chỉ còn ${qtyShow(l.remaining_qty)}.`); return; } }
    onPick(out); onClose();
  };
  return (
    <Modal title={`Chọn lô xuất: ${item} tại kho ${warehouse}`} onClose={onClose} footer={<><button className="btn ghost" onClick={onClose}>Đóng</button><button className="btn primary" onClick={ok}>Chọn</button></>}>
      {err && <div className="alert err" role="alert">{err}</div>}
      {!lots ? <p className="muted">Đang tải…</p> : lots.length === 0 ? <p className="muted">Mặt hàng không còn lô nào tồn ở kho này.</p> : (
        <table className="grid compact">
          <thead><tr><th>Ngày nhập</th><th>Loại</th><th>Diễn giải</th><th className="num">Còn</th><th className="num">Giá trị lô</th><th className="num u-w-100">Xuất</th></tr></thead>
          <tbody>{lots.map((l) => <tr key={l.move_id}><td>{dmy(l.date)}</td><td>{l.kind === "opening" ? "Tồn đầu" : "Nhập kho"}</td><td>{l.memo}</td><td className="num">{qtyShow(l.remaining_qty)}</td><td className="num">{moneyZ(l.amount)}</td>
            <td><input className="num" aria-label={`Xuất từ lô ${l.move_id}`} value={pick[l.move_id] ?? ""} onChange={(e) => setPick({ ...pick, [l.move_id]: e.target.value })} /></td></tr>)}</tbody>
        </table>
      )}
      <p className="small">Đã chọn {qtyShow(String(sum)) || 0} / cần xuất {qty || 0}.</p>
    </Modal>
  );
}

function PasteDialog({ kind, items, onClose, onAdd }: { kind: SlipKind; items: { code: string }[]; onClose: () => void; onAdd: (l: SlipLine[]) => void }) {
  const [text, setText] = useState("");
  const r = useMemo(() => parsePasted(kind, text, items), [kind, text, items]);
  const order = kind === "receipt" ? "Mã hàng, Số lượng, Đơn giá, Thành tiền, Số lô, Diễn giải" : "Mã hàng, Số lượng, Số lô, Diễn giải";
  const ok = () => {
    onAdd(r.lines.map((l) => ({ ...blank(), item: l.item, qty: qtyShow(l.qty), price: l.price, amount: l.amount, lot_no: l.lot_no, memo: l.memo })));
    onClose();
  };
  return (
    <Modal wide title="Dán dòng hàng từ Excel" onClose={onClose} footer={<><span className="muted small u-mr-auto">{r.lines.length} dòng đọc được{r.errors.length ? `, ${r.errors.length} dòng lỗi` : ""}</span><button className="btn ghost" onClick={onClose}>Đóng</button><button className="btn primary" disabled={!r.lines.length || !!r.errors.length} onClick={ok}>Thêm vào phiếu</button></>}>
      <p className="u-mt-0">Chọn vùng trong Excel, bấm Ctrl+C rồi dán vào ô dưới. Thứ tự cột: {order}.</p>
      <textarea aria-label="Vùng dán" rows={10} style={{ width: "100%", fontFamily: "monospace" }} value={text} onChange={(e) => setText(e.target.value)} />
      {r.errors.slice(0, 8).map((e) => <div key={e} className="bad small">{e}</div>)}
      {r.errors.length > 8 && <div className="bad small">… và {r.errors.length - 8} dòng khác.</div>}
    </Modal>
  );
}

function NormDialog({ onClose, onAdd }: { onClose: () => void; onAdd: (l: SlipLine[]) => void }) {
  const norms = useLoad(() => api.get<Norm[]>("/stock/norms"), []);
  const [p, setP] = useState("");
  const [q, setQ] = useState("1");
  const n = norms.data?.find((x) => x.product === p);
  const lines = normLines(n, qtyNum(q));
  return (
    <Modal title="Lấy vật liệu theo định mức" onClose={onClose} footer={<><button className="btn ghost" onClick={onClose}>Đóng</button><button className="btn primary" disabled={!lines.length} onClick={() => { onAdd(lines.map((l) => ({ ...blank(), item: l.item, qty: qtyShow(l.qty), memo: `Theo định mức ${p}` }))); onClose(); }}>Đưa vào phiếu</button></>}>
      {norms.error && <div className="alert err">{norms.error}</div>}
      <div className="form2">
        <label>Thành phẩm</label><Picker items={(norms.data ?? []).map((x) => ({ value: x.product, code: x.product, name: x.product_name, hint: x.unit }))} value={p} onChange={setP} placeholder="Mã thành phẩm" />
        <label>Số lượng sản xuất</label><input className="num" aria-label="Số lượng sản xuất" value={q} onChange={(e) => setQ(e.target.value)} />
      </div>
      {norms.data && !norms.data.length && <p className="muted small">Chưa khai định mức nào. Khai ở Kho, thẻ Định mức vật liệu.</p>}
      {!!lines.length && <table className="grid compact u-mt-10"><thead><tr><th>Vật liệu</th><th className="num">Số lượng</th></tr></thead><tbody>{lines.map((l) => <tr key={l.item}><td>{l.item}</td><td className="num">{qtyShow(l.qty)}</td></tr>)}</tbody></table>}
    </Modal>
  );
}

const BY_VAB = ["CK_DEN", "XK_DD"];
const TWO_STEP = "CK_DI";
const VIA_KEY = "vab.transitWarehouse";
const viaLast = () => { try { return localStorage.getItem(VIA_KEY) ?? ""; } catch { return ""; } };

interface Head {
  reason: string; no: string; wh: string; to: string; last: string; date: string; account: string; obj: string; person: string; dept: string; memo: string;
  ref: string; refDate: string; att: string; lsx: string; prj: string; other: Record<string, string>;
}
const headOf = (kind: SlipKind, i?: StockDocInput | null, copy = false): Head => {
  const { cost_object = "", project = "", ...other } = i?.dims ?? {};
  return {
    reason: i?.reason ?? "", no: copy ? "" : i?.doc_no ?? "", wh: i?.warehouse ?? "", to: i?.to_warehouse ?? "", last: i?.final_warehouse ?? "", date: copy || !i ? isoToday() : i.date,
    account: i?.account ?? "", obj: i?.object_code ?? "", person: i?.person ?? "", dept: i?.department ?? "", memo: i?.memo ?? "", ref: copy ? "" : i?.ref_no ?? "",
    refDate: copy ? "" : i?.ref_date ?? "", att: copy ? "" : i?.attachments ?? "", lsx: cost_object, prj: project, other: kind === "issue" ? other : i?.dims ?? {},
  };
};

export interface SlipProps { kind: SlipKind; source?: StockDocView | null; edit?: boolean; preset?: Partial<Head>; prefill?: SlipPrefill | null; onClose: () => void; onSaved?: (v: StockDocView) => void }
export function StockSlipDialog(p: SlipProps) {
  const [gen, setGen] = useState(0);
  return <SlipBody key={gen} {...p} restart={() => setGen((n) => n + 1)} />;
}

function SlipBody({ kind, source, edit, preset, prefill, onClose, onSaved, restart }: SlipProps & { restart: () => void }) {
  const M = useModern();
  const { me, leafAccounts, objects, bump } = useApp();
  const cat = useStockCatalog();
  const input = source?.input;
  const editing = edit && source?.id ? source : null;
  const itemOf = useMemo(() => new Map(cat.items.map((i) => [i.code, i])), [cat.items]);
  const itemPick: PickItem[] = useMemo(() => cat.items.filter((i) => i.active).map((i) => ({ value: i.code, code: i.code, name: i.name, hint: i.unit })), [cat.items]);
  const whPick: PickItem[] = useMemo(() => cat.warehouses.filter((w) => w.active).map((w) => ({ value: w.code, code: w.code, name: w.name })), [cat.warehouses]);
  const [seed] = useState(() => (prefill?.picks ?? []).map(fillLine));
  const [h, setH] = useState<Head>(() => ({
    ...headOf(kind, input, !edit),
    ...(prefill ? { wh: prefill.warehouse, date: prefill.date, ref: prefill.ref, refDate: prefill.refDate, memo: prefill.memo } : {}),
    ...preset,
  }));
  const [lines, setLines] = useState<SlipLine[]>(() => (prefill ? seed.map((x) => x.line) : input ? input.lines.map((l) => {
    const alt = l.alt_unit && l.alt_qty && Number(l.alt_qty) > 0;
    const qty = alt ? qtyShow(l.alt_qty) : qtyShow(l.qty);
    const dims = setDims(l.dims);
    return { k: uid(), item: l.item, qty, amount: l.amount ?? 0, price: l.amount && Number(l.qty) ? Math.round(l.amount / qtyNum(qty)) : 0, memo: l.memo ?? "", lots: edit ? l.lots ?? [] : [], account: l.account ?? "",
      inv: l.inventory_account ?? null, cu: alt ? l.alt_unit : "", cf: alt ? Number(l.qty) / Number(l.alt_qty) : 1, lot_no: l.lot_no ?? "", expiry: l.expiry ?? "",
      ...(edit && l.source ? { src: l.source } : {}), ...(Object.keys(dims).length ? { dims } : {}) };
  }) : [blank(), blank(), blank()]));
  const [reg, setReg] = useState<Record<string, IssueSourceRow>>(() => Object.fromEntries(seed.map((x) => [srcId(x.row), x.row])));
  const [auto, setAuto] = useState<Set<string>>(() => new Set(prefill ? [...["wh", "date", "ref", "refDate", "memo"].map((f) => `h:${f}`), ...seed.flatMap((x) => x.auto)] : []));
  const mark = (ids: string[]) => setAuto((a) => new Set([...a, ...ids]));
  const clear = (ids: string[]) => setAuto((a) => (ids.some((i) => a.has(i)) ? new Set([...a].filter((x) => !ids.includes(x))) : a));
  const isAuto = (k: string, f: string) => auto.has(`${k}:${f}`);
  const dateTouched = useRef(false);
  const set = (p: Partial<Head>) => { setH((x) => ({ ...x, ...p })); clear(Object.keys(p).map((f) => `h:${f}`)); };
  const [err, setErr] = useState("");
  const [tried, setTried] = useState(0);
  const [touched, setTouched] = useState(false);
  const [busy, setBusy] = useState(false);
  const [printAfter, setPrintAfter] = useState(false);
  const [dlg, setDlg] = useState<"" | "paste" | "norm" | "src">("");
  const [lotFor, setLotFor] = useState<string | null>(null);
  const [idem, setIdem] = useState(uid);
  const header = usePrintHeader();

  const reasons = useLoad(() => api.get<StockReason[]>("/stock/reasons"), []);
  const mine = useMemo(() => (reasons.data ?? []).filter((r) => r.kind === kind && !BY_VAB.includes(r.code) && (r.active || r.code === h.reason)), [reasons.data, kind, h.reason]);
  const reason = mine.find((r) => r.code === h.reason);
  const pickReason = (code: string) => { const r = mine.find((x) => x.code === code); set({ reason: code, account: r?.default_account ?? "", ...(code === TWO_STEP && !h.to ? { to: viaLast() } : {}) }); };
  useEffect(() => { if (!prefill && !h.reason && mine[0]) setH((x) => (x.reason ? x : { ...x, reason: mine[0].code, account: x.account || mine[0].default_account })); }, [mine, h.reason, prefill]);
  useEffect(() => { if (!h.wh && whPick[0]) setH((x) => (x.wh ? x : { ...x, wh: whPick[0].value })); }, [whPick, h.wh]);

  const dimVals = useLoad(() => (kind === "issue" ? api.get<{ id: string; kind: string; code: string; name: string; active: boolean }[]>("/dimensions").catch(() => []) : Promise.resolve([])), [kind]).data ?? [];
  const dimPick = (k: string) => dimVals.filter((d) => d.kind === k && d.active).map((d) => ({ value: d.id, code: d.code, name: d.name }));
  const otherDims = (d?: Record<string, string>) => Object.entries(d ?? {}).filter(([k]) => k !== "department" && k !== "expense_item")
    .map(([k, id]) => `${DIM_LABEL[k] ?? k} ${dimVals.find((x) => x.id === id)?.code ?? ""}`.trim()).join(", ");
  const accPick = useMemo(() => leafAccounts.filter((a) => (kind === "transfer" ? /^15/.test(a.code) : true)).map((a) => ({ value: a.code, code: a.code, name: a.name })), [leafAccounts, kind]);
  const objPick = useMemo(() => objects.filter((o) => o.active).map((o) => ({ value: o.code, code: o.code, name: o.name, hint: o.tax_code })), [objects]);
  const ext = useLoad(() => api.get<{ key: string; data: Record<string, string> }[]>("/catalog/ext/item").catch(() => []), []).data ?? [];
  const extOf = (code: string) => ext.find((r) => r.key === code)?.data;
  const specific = (code: string) => itemOf.get(code)?.method === "specific";
  const unit = (code: string) => itemOf.get(code)?.unit ?? "";
  const altUnits = (code: string) => (specific(code) ? [] : parseUnits(extOf(code)?.conversions, unit(code)));
  const two = kind === "transfer" && h.reason === TWO_STEP;
  const lotBal = useLoad(() => (kind !== "receipt" && h.wh ? api.get<LotBalance[]>("/stock/lot-balance", { as_of: h.date || isoToday(), warehouse: h.wh }).catch(() => [] as LotBalance[]) : Promise.resolve([] as LotBalance[])), [kind, h.wh, h.date]).data ?? [];
  const needObj = [h.account, ...lines.map((l) => l.account ?? "")].some((a) => a && leafAccounts.find((x) => x.code === a)?.object_kind);

  const hand = useLoad(() => (kind !== "receipt" && h.wh && h.date ? api.get<OnHandRow[]>("/stock/on-hand", { date: h.date, warehouse: h.wh }) : Promise.resolve([])), [kind, h.wh, h.date]);
  const free = (code: string): number | null => {
    if (!hand.data) return null;
    const own = editing?.status === "posted" && input?.warehouse === h.wh ? input.lines.filter((l) => l.item === code).reduce((s, l) => s + Number(l.qty), 0) : 0;
    return Math.round((hand.data.filter((r) => r.item === code).reduce((s, r) => s + Number(r.available), 0) + own) * 1e4) / 1e4;
  };
  const wanted = (code: string) => lines.filter((l) => l.item === code).reduce((s, l) => s + (Number(slipQty(l)) || 0), 0);

  const aw = useAccWarn();
  const setLine = (k: string, p: Partial<SlipLine>) => {
    clear(Object.keys(p).map((f) => `${k}:${f}`));
    setLines((ls) => ls.map((l) => {
      if (l.k !== k) return l;
      const n = { ...l, ...p };
      const q = qtyNum(n.qty);
      if (kind === "receipt" && ("qty" in p || "price" in p) && n.price && q > 0) n.amount = Math.round(q * n.price);
      else if (kind === "receipt" && ("amount" in p || "qty" in p) && n.amount && q > 0) n.price = Math.round(n.amount / q);
      if (("qty" in p || "cu" in p || "cf" in p) && n.src && n.lots?.length === 1 && n.lots[0].receipt_move_id === reg[srcId(n.src)]?.receipt_move_id) n.lots = [{ ...n.lots[0], qty: slipQty(n) }];
      return n;
    }));
  };
  const addLine = () => { const l = blank(); setLines((ls) => [...ls, l]); if (M) setShowAcc(false); focusNewRow(l.k); };
  const dropLine = (k: string) => { setTouched(true); setLines((ls) => ls.filter((x) => x.k !== k)); };
  const addMany = (more: SlipLine[]) => { setTouched(true); setLines((ls) => [...ls.filter((l) => l.item || l.qty.trim() || l.amount), ...more]); };
  const hasSrc = lines.some((l) => l.src);
  const srcOf = (l: SlipLine) => (l.src ? reg[srcId(l.src)] : undefined);
  const taken = useMemo(() => new Set(lines.flatMap((l) => (l.src ? [srcId(l.src)] : []))), [lines]);
  const docNoOf = (key: string) => source?.sources?.find((d) => d.key === key)?.doc_no ?? "";
  const addPicks = (ps: SourcePick[]) => {
    if (!ps.length) return;
    setTouched(true);
    const w = ps[0].row.warehouse;
    const fills = ps.map(fillLine);
    const latest = ps.reduce((d, x) => (x.row.date > d ? x.row.date : d), "");
    const pf = prefillFrom(ps);
    const date = (!hasSrc && !dateTouched.current) || h.date < latest ? latest : h.date;
    setReg((r) => ({ ...r, ...Object.fromEntries(fills.map((f) => [srcId(f.row), f.row])) }));
    setLines((ls) => [...ls.filter((l) => l.item || l.qty.trim() || l.amount).map((l) => (w === h.wh ? l : { ...l, lots: [], inv: null, src: undefined })), ...fills.map((f) => f.line)]);
    mark([...fills.flatMap((f) => f.auto), ...(w !== h.wh ? ["h:wh"] : []), ...(date !== h.date ? ["h:date"] : [])]);
    setH((x) => ({ ...x, wh: w, date, ref: x.ref || pf.ref, refDate: x.refDate || pf.refDate, memo: x.memo || pf.memo }));
  };
  useEffect(() => {
    const keys = [...new Set(lines.flatMap((l) => (l.src && !reg[srcId(l.src)] ? [l.src.key] : [])))];
    if (!keys.length) return;
    let live = true;
    void api.get<IssueSourceRow[]>("/stock/issue-sources", { keys: keys.join(","), as_of: h.date || undefined, except_doc: editing?.id ?? undefined })
      .then((rows) => { if (live) setReg((r) => ({ ...Object.fromEntries(rows.map((x) => [srcId(x), x])), ...r })); }, () => undefined);
    return () => { live = false; };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
  const total = lines.reduce((s, l) => s + (l.amount || 0), 0);
  const count = lines.filter((l) => l.item).length;
  const lotLine = lines.find((l) => l.k === lotFor);

  const check = (look = false): Issue[] => {
    const bad = look ? missIssues().filter((m) => !m.el || !m.el.closest(".dateinput")) : missIssues();
    const add = (f: string, msg: string) => { bad.push({ f, msg }); };
    const { used, issues } = slipIssues(kind, lines, specific, (l) => lines.indexOf(l) + 1);
    if (!h.reason) add("reason", "Chọn loại nghiệp vụ.");
    if (!h.wh) add("wh", "Chọn kho.");
    bad.push(...issues);
    for (const l of used) {
      const r = srcOf(l), n = lines.indexOf(l) + 1;
      if (r && h.date < r.date) bad.push({ msg: `Dòng ${n}: ngày xuất ${dmy(h.date)} trước ngày nhập kho ${dmy(r.date)} của phiếu ${r.doc_no}. Đổi ngày phiếu, hoặc bỏ dòng này.`, k: l.k, n, tab: "lines" });
    }
    if (kind === "transfer" && (!h.to || h.to === h.wh)) add("to", two ? "Chọn kho trung chuyển khác kho xuất." : "Chọn kho nhận khác kho xuất.");
    if (two && (!h.last || h.last === h.wh || h.last === h.to)) add("last", "Chọn kho nhận cuối, khác kho xuất và kho trung chuyển.");
    if (aw.mustPick && kind === "receipt" && !h.account && used.some((l) => !l.account)) add("account", "Chọn tài khoản đối ứng (Có) của phiếu nhập.");
    if (!look && needObj && !h.obj) add("obj", "Tài khoản đối ứng theo dõi theo đối tượng: chọn đối tượng.");
    return bad;
  };
  const build = (post: boolean, look = false): StockDocInput | string => {
    const bad = check(look)[0];
    if (bad) return bad.msg;
    const { used } = slipIssues(kind, lines, specific);
    const dims = { ...h.other, ...(kind === "issue" ? slipDims(h.lsx, h.prj) ?? {} : {}) };
    return {
      kind, reason: h.reason, doc_no: h.no.trim() || null, date: h.date, warehouse: h.wh, to_warehouse: kind === "transfer" ? h.to : null, final_warehouse: two ? h.last : null, object_code: h.obj || null,
      person: h.person.trim(), department: h.dept.trim(), account: h.account || null, memo: h.memo.trim() || reason?.name || SLIP_TITLE[kind], ref_no: h.ref.trim(), ref_date: h.refDate || null,
      attachments: h.att.trim(), dims,
      lines: used.map((l) => ({
        item: l.item, qty: slipQty(l), amount: kind === "receipt" ? l.amount : null, memo: l.memo.trim(), inventory_account: l.inv ?? null, account: l.account || null, lots: l.lots ?? [],
        lot_no: l.lot_no?.trim() ?? "", expiry: l.expiry || null, alt_unit: l.cf && l.cf !== 1 ? l.cu ?? "" : "", alt_qty: l.cf && l.cf !== 1 ? qtyToApi(l.qty) : "",
        ...(kind === "issue" && l.src ? { source: l.src } : {}), ...(kind === "issue" && l.dims && Object.keys(l.dims).length ? { dims: l.dims } : {}),
      })),
      post, version: editing?.version ?? null,
    };
  };
  const lineNo = (k: string) => checkSlipLines(kind, lines, specific).used.findIndex((x) => x.k === k) + 1;
  const [showAcc, setShowAcc] = useState(false);
  const docPath: { method: "POST" | "PUT"; path: string } = editing ? { method: "PUT", path: `/stock/docs/${editing.id}` } : { method: "POST", path: "/stock/docs" };
  const stockPick = useMemo(() => leafAccounts.filter((a) => /^15[1-35-8]/.test(a.code)).map((a) => ({ value: a.code, code: a.code, name: a.name })), [leafAccounts]);

  const save = async (post: boolean) => {
    const body = build(post);
    if (typeof body === "string") {
      if (M) { setErr(""); setTried((n) => n + 1); } else { setErr(body); focusDateMiss(); }
      return;
    }
    setTried(0);
    setBusy(true);
    setErr("");
    if (post) try {
      if (!(await confirmPairs(docPath.method, docPath.path, body))) { setBusy(false); return; }
    } catch (e) { setErr(errText(e)); setBusy(false); return; }
    const pw = printAfter ? openPrintWindow() : null;
    try {
      const v = editing ? await api.put<StockDocView>(`/stock/docs/${editing.id}`, body) : await api.post<StockDocView>("/stock/docs", body, idem);
      if (two) try { localStorage.setItem(VIA_KEY, h.to); } catch {  }
      setIdem(uid());
      bump();
      toast(post ? `Đã ghi sổ kho phiếu ${v.doc_no}.` : `Đã cất nháp phiếu ${v.doc_no}.`, "ok");
      if (v.link_notes?.length) toast(v.link_notes.join(" "), "info");
      if (pw) printDocView(pw, v, cat, printUnitOf(header));
      onSaved?.(v);
      onClose();
    } catch (e) {
      pw?.close();
      setErr(errText(e));
    } finally {
      setBusy(false);
    }
  };

  const accLabel = kind === "receipt" ? "TK Có (đối ứng)" : kind === "issue" ? "TK Nợ (chi phí)" : "TK kho nhận";

  const ctl = {
    reason: <select aria-label="Loại nghiệp vụ" value={h.reason} onChange={(e) => pickReason(e.target.value)}>{!mine.length && <option value="">Đang tải…</option>}{prefill && !h.reason && !!mine.length && <option value="">Chọn loại nghiệp vụ…</option>}{mine.map((r) => <option key={r.code} value={r.code}>{r.name}</option>)}</select>,
    no: <input aria-label="Số phiếu" value={h.no} onChange={(e) => set({ no: e.target.value })} placeholder="Tự cấp khi cất" />,
    date: (hasSrc
          ? <span className="dategroup"><Fill on={auto.has("h:date")}><DateInput aria-label="Ngày" value={h.date} onChange={(e) => { dateTouched.current = true; set({ date: e.target.value }); }} /></Fill>
            <button type="button" className="btn small" title="Đặt ngày phiếu là ngày hôm nay" onClick={() => { dateTouched.current = true; set({ date: isoToday() }); }}>Hôm nay</button></span>
          : <DateInput aria-label="Ngày" value={h.date} onChange={(e) => { dateTouched.current = true; set({ date: e.target.value }); }} />),
    wh: <Fill on={auto.has("h:wh")}><Picker items={whPick} value={h.wh} label="Kho" onChange={(v) => { set({ wh: v }); setLines((ls) => ls.map((l) => (l.src && srcOf(l)?.warehouse === v ? l : { ...l, lots: [], inv: null, src: undefined }))); }} /></Fill>,
    to: <Picker items={whPick} value={h.to} label={two ? "Kho trung chuyển" : "Kho nhận"} onChange={(v) => set({ to: v })} />,
    last: <Picker items={whPick} value={h.last} label="Kho nhận cuối" onChange={(v) => set({ last: v })} />,
    account: <Picker items={accPick} value={h.account} label={accLabel} warn={kind === "receipt" && !h.account && lines.some((l) => l.item && !l.account) ? aw.cell({ fields: ["credit"], code: "", side: "credit", what: "tài khoản đối ứng (Có)" }) : aw.cell({ fields: ["account"], code: h.account })} placeholder={kind === "receipt" ? "Tài khoản đối ứng" : kind === "issue" ? "TK giá vốn của mặt hàng" : "Cùng tài khoản kho xuất"} onChange={(v) => set({ account: v })} />,
    obj: <Picker items={objPick} value={h.obj} label="Đối tượng" placeholder={kind === "receipt" ? "Nhà cung cấp, nhân viên…" : "Khách hàng, đại lý, nhân viên…"} onChange={(v) => { const o = objects.find((x) => x.code === v); set({ obj: v, person: h.person || (o?.name ?? "") }); }} />,
    person: <input aria-label="Người giao nhận" value={h.person} onChange={(e) => set({ person: e.target.value })} />,
    dept: <input aria-label="Bộ phận" value={h.dept} onChange={(e) => set({ dept: e.target.value })} />,
    lsx: <Picker items={dimPick("cost_object")} value={h.lsx} placeholder="Không gắn" onChange={(v) => set({ lsx: v })} />,
    prj: <Picker items={dimPick("project")} value={h.prj} placeholder="Không gắn" onChange={(v) => set({ prj: v })} />,
    ref: <Fill on={auto.has("h:ref")}><input aria-label="Chứng từ gốc số" value={h.ref} onChange={(e) => set({ ref: e.target.value })} placeholder={kind === "transfer" ? "Lệnh điều động" : kind === "issue" ? "Lệnh sản xuất, giấy đề nghị" : "Hóa đơn, phiếu giao hàng"} /></Fill>,
    refDate: <Fill on={auto.has("h:refDate")}><DateInput aria-label="Ngày chứng từ gốc" value={h.refDate} onChange={(e) => set({ refDate: e.target.value })} /></Fill>,
    memo: <Fill on={auto.has("h:memo")} className="full"><input className="full" aria-label="Diễn giải" value={h.memo} onChange={(e) => set({ memo: e.target.value })} placeholder={reason?.name ?? SLIP_TITLE[kind]} /></Fill>,
    att: <input aria-label="Số chứng từ gốc kèm theo" value={h.att} onChange={(e) => set({ att: e.target.value })} placeholder="Số chứng từ gốc" />,
  };
  const span = kind === "receipt" ? 12 : kind === "issue" ? 13 : 9;
  const grid = (m: Mark) => (
    <>
        <table className="grid edit">
        <thead>
          <tr>
            <th className="center u-w-32">#</th>
            <th className="u-w-130">Mã hàng</th>
            <th style={{ minWidth: 150 }}>Tên hàng, diễn giải dòng</th>
            <th className="u-w-80">ĐVT</th>
            {kind !== "receipt" && <th className="u-w-90 u-ta-right">Xuất được</th>}
            <th className="u-w-90 u-ta-right">Số lượng</th>
            {kind === "receipt" && <><th className="u-w-110 u-ta-right">Đơn giá</th><th className="u-w-130 u-ta-right">Thành tiền</th></>}
            {kind !== "transfer" && <th className="u-w-110">{kind === "receipt" ? "TK Có" : "TK Nợ"}</th>}
            {kind !== "transfer" && <th className="u-w-100" title={kind === "receipt" ? "Bỏ trống là TK kho khai ở thẻ mặt hàng" : "Chỉ cần khi mặt hàng tồn ở nhiều TK kho"}>{kind === "receipt" ? "TK Nợ (kho)" : "TK Có (kho)"}</th>}
            {kind === "issue" && <><th className="u-w-130" title="Chiều phân tích riêng của dòng; để trống là theo phiếu">Bộ phận</th><th className="u-w-130" title="Chiều phân tích riêng của dòng; để trống là theo phiếu">Khoản mục</th></>}
            <th className="u-w-95">Số lô</th>
            <th className="u-w-120">Hạn dùng</th>
            <th className="u-w-32" />
          </tr>
        </thead>
        <tbody>
          {lines.map((l, i) => {
            const f = l.item && kind !== "receipt" ? free(l.item) : null;
            const short = f !== null && wanted(l.item) > f;
            const low = !short && f !== null && Number(extOf(l.item)?.min_stock) > 0 && f - wanted(l.item) < Number(extOf(l.item)?.min_stock);
            const last = i === lines.length - 1;
            const info = srcOf(l);
            const room = info ? sourceRoom(info) : null;
            const want = Number(slipQty(l)) || 0;
            const over = room !== null && want > room;
            return (
              <Fragment key={l.k}><tr data-k={l.k}>
                <td {...m.td(l.k, "#", "center muted")}>{i + 1}</td>
                <td {...m.td(l.k, "item")}><Fill on={isAuto(l.k, "item")}><Picker items={itemPick} value={l.item} placeholder="Mã hàng" label={`Mã hàng dòng ${i + 1}`} onChange={(v) => (l.src && v === l.item ? undefined : setLine(l.k, { item: v, lots: [], cu: "", cf: 1, inv: null, src: undefined }))} /></Fill>
                  {kind === "issue" && specific(l.item) && <button className="btn small lotpick" onClick={() => (h.wh ? setLotFor(l.k) : setErr("Chọn kho trước."))}>{l.lots?.length ? `Lô: ${l.lots.length}` : "Chọn lô"}</button>}</td>
                <td><input aria-label={`Diễn giải dòng ${i + 1}`} value={l.memo} onChange={(e) => setLine(l.k, { memo: e.target.value })} placeholder={itemOf.get(l.item)?.name ?? ""} />
                  {l.src && <div className="srcnote">{info
                    ? <>Từ {info.doc_no} ngày {dmy(info.date)}, dòng {info.line}{info.unit_price !== null && <>. Giá nhập {moneyZ(info.unit_price)}, chỉ tham khảo</>}</>
                    : <>Từ phiếu nhập {docNoOf(l.src.key)}, dòng {l.src.line}</>}{otherDims(l.dims) && <>. {otherDims(l.dims)}</>}</div>}</td>
                <td>{altUnits(l.item).length ? (
                  <select aria-label={`Đơn vị tính dòng ${i + 1}`} value={l.cu ?? ""} title="Nhập theo đơn vị quy đổi; khi cất đổi về đơn vị tính chính"
                    onChange={(e) => { const u = altUnits(l.item).find((x) => x.unit === e.target.value); setLine(l.k, { cu: u?.unit ?? "", cf: u?.factor ?? 1 }); }}>
                    <option value="">{unit(l.item)}</option>
                    {altUnits(l.item).map((u) => <option key={u.unit} value={u.unit}>{u.unit} (= {String(u.factor).replace(".", ",")})</option>)}
                  </select>
                ) : <span className="muted">{unit(l.item)}</span>}</td>
                {kind !== "receipt" && <td className="num" title={short ? "Không đủ hàng vào ngày phiếu" : low ? `Còn lại dưới mức tồn tối thiểu ${extOf(l.item)?.min_stock}` : "Số xuất được vào ngày phiếu mà không làm âm kho ngày nào sau đó"}><span className={short ? "short" : low ? "warn" : "muted"}>{f === null ? "" : qtyShow(String(f)) || "0"}{low ? " !" : ""}</span></td>}
                <td {...m.td(l.k, "qty")}><Fill on={isAuto(l.k, "qty")}><input className={"num" + (short ? " invalid" : "")} aria-label={`Số lượng dòng ${i + 1}`} value={l.qty} onChange={(e) => setLine(l.k, { qty: e.target.value })}
                  onBlur={(e) => { const v = cellQty(e.target.value); if (v && /^\d+\.\d{1,2}$/.test(e.target.value.trim())) setLine(l.k, { qty: qtyShow(v) }); }}
                  onKeyDown={(e) => { if (e.key === "Enter" && kind !== "receipt" && last) addLine(); }} /></Fill>
                  {info && room !== null && <div className={"srcnote" + (over ? " warn" : "")} title={over ? "Vượt số còn của phiếu nhập: vẫn cất được nếu kho đủ hàng" : undefined}>
                    {over ? `vượt phiếu ${qtyShow(String(r4(want - room)))}` : `phiếu còn ${qtyShow(String(room)) || "0"}`}{Number(info.drafted) > 0 && !over && `, nháp ${qtyShow(info.drafted)}`}</div>}</td>
                {kind === "receipt" && <><td {...m.td(l.k, "price")}><MoneyInput className="num" aria-label={`Đơn giá dòng ${i + 1}`} value={l.price ?? 0} onValue={(n) => setLine(l.k, { price: n })} /></td>
                  <td {...m.td(l.k, "amount", M ? "calc" : undefined)}><MoneyInput className="num" aria-label={`Thành tiền dòng ${i + 1}`} value={l.amount} onValue={(n) => setLine(l.k, { amount: n })}
                    onKeyDown={(e) => { if (e.key === "Enter" && last) addLine(); }} /></td></>}
                {kind !== "transfer" && <td><Picker items={accPick} value={l.account ?? ""} label={`TK ${kind === "receipt" ? "Có" : "Nợ"} dòng ${i + 1}`} warn={l.item ? aw.cell({ line: lineNo(l.k), fields: [kind === "receipt" ? "credit" : "debit"], code: l.account || h.account || (kind === "issue" ? itemOf.get(l.item)?.cogs_account ?? "" : ""), item: l.item, side: kind === "receipt" ? "credit" : undefined, what: "TK Có" }) : ""} placeholder={h.account || (kind === "issue" ? itemOf.get(l.item)?.cogs_account ?? "" : l.item ? aw.blankHint("credit") : "")} onChange={(v) => setLine(l.k, { account: v })} /></td>}
                {kind !== "transfer" && <td><Fill on={isAuto(l.k, "inv")}><Picker items={stockPick} value={l.inv ?? ""} label={`TK kho dòng ${i + 1}`} warn={l.item ? aw.cell({ line: lineNo(l.k), fields: ["stock"], code: l.inv ?? itemOf.get(l.item)?.inventory_account ?? "", item: l.item }) : ""} placeholder={itemOf.get(l.item)?.inventory_account ?? ""} onChange={(v) => setLine(l.k, { inv: v && v !== itemOf.get(l.item)?.inventory_account ? v : null })} /></Fill></td>}
                {kind === "issue" && (["department", "expense_item"] as const).map((dk) => (
                  <td key={dk}><Fill on={isAuto(l.k, "dims") && !!l.dims?.[dk]}><Picker items={dimPick(dk)} value={l.dims?.[dk] ?? ""} label={`${dk === "department" ? "Bộ phận" : "Khoản mục"} dòng ${i + 1}`} placeholder="—"
                    onChange={(v) => setLine(l.k, { dims: withDim(l.dims, dk, v) })} /></Fill></td>
                ))}
                <td {...m.td(l.k, "lot")}><Fill on={isAuto(l.k, "lot_no")}><input aria-label={`Số lô dòng ${i + 1}`} list={l.item && lotsOf(lotBal, l.item, h.wh).length ? `lo-${l.k}` : undefined} value={l.lot_no ?? ""}
                  onChange={(e) => { const x = lotsOf(lotBal, l.item, h.wh).find((y) => y.lot_no === e.target.value); setLine(l.k, { lot_no: e.target.value, ...(x?.expiry ? { expiry: x.expiry } : {}) }); }} />
                  {l.item && !!lotsOf(lotBal, l.item, h.wh).length && <datalist id={`lo-${l.k}`}>{lotsOf(lotBal, l.item, h.wh).map((x) => <option key={x.lot_no} value={x.lot_no}>{lotHint(x)}</option>)}</datalist>}</Fill></td>
                <td><Fill on={isAuto(l.k, "expiry")}><DateInput aria-label={`Hạn dùng dòng ${i + 1}`} value={l.expiry ?? ""} onChange={(e) => setLine(l.k, { expiry: e.target.value })} /></Fill></td>
                <td className="center">{lines.length > 1 && <button className="iconbtn small" aria-label="Xóa dòng" title="Xóa dòng" onClick={() => dropLine(l.k)}><Icon name="trash" size={15} /></button>}</td>
              </tr>{m.under(l.k, span)}</Fragment>
            );
          })}
        </tbody>
        {M && <tfoot><tr><td /><td colSpan={kind === "receipt" ? 5 : span - 1}>Cộng {count} mặt hàng</td>{kind === "receipt" && <><td className="u-ta-right">{moneyZ(total)}</td><td colSpan={5} /></>}</tr></tfoot>}
      </table>
    </>
  );
  const notices = (
    <>
      {editing?.status === "posted" && <div className="alert info">Phiếu đã ghi sổ kho. Khi cất, VAB bỏ ghi nội dung cũ và ghi lại nội dung mới trong một lần, giữ nguyên số phiếu.</div>}
      {prefill && <div className="alert info">Phiếu xuất lập từ phiếu nhập {prefill.ref}: VAB điền sẵn mặt hàng, số lượng còn lại, kho, lô. Ô nền xanh là ô VAB điền, sửa được. Chọn loại nghiệp vụ rồi cất; chưa cất thì chưa ghi gì.</div>}
      {prefill?.notes.map((n) => <div key={n} className="alert warn">{n}</div>)}
    </>
  );
  const moreBtns = (
    <>
        {kind === "issue" && <button className="btn" onClick={() => setDlg("src")} title="Chọn dòng hàng của một hay nhiều phiếu nhập mua hàng, nhập kho">Lấy từ phiếu nhập</button>}
        {kind === "issue" && <button className="btn" onClick={() => setDlg("norm")}>Lấy theo định mức</button>}
    </>
  );
  const foot = (
    <>
        {kind === "receipt" && "Cất nháp chưa đổi tồn kho. Cất và ghi sổ thì ghi một chứng từ nhập kho Nợ TK kho, Có TK đối ứng."}
        {kind === "issue" && "Phiếu xuất ghi số lượng; giá vốn ghi vào đúng ngày xuất, Nợ TK đã chọn (để trống là TK giá vốn của mặt hàng), khi chạy Tính giá xuất kho."}
        {kind === "issue" && hasSrc && " Giá nhập chỉ để tham khảo: giá xuất do Tính giá xuất kho tính theo phương pháp của từng mặt hàng."}
        {two && "Hàng nằm ở kho trung chuyển đến khi kho nhận xác nhận ở thẻ Hàng đang chuyển kho; chưa sinh bút toán. "}
        {kind === "transfer" && !two && "Cùng một tài khoản kho thì không sinh bút toán. TK kho nhận khác TK kho xuất (gửi bán 157) thì bút toán ghi khi tính giá xuất kho."}
    </>
  );
  const dlgs = (
    <>
      {lotLine && <LotDialog item={lotLine.item} warehouse={h.wh} qty={lotLine.qty} value={lotLine.lots ?? []} onClose={() => setLotFor(null)} onPick={(lots) => setLine(lotLine.k, { lots })} />}
      {dlg === "paste" && <PasteDialog kind={kind} items={cat.items} onClose={() => setDlg("")} onAdd={addMany} />}
      {dlg === "norm" && <NormDialog onClose={() => setDlg("")} onAdd={addMany} />}
      {dlg === "src" && <PickSourcesDialog warehouse={h.wh} asOf={h.date} exceptDoc={editing?.id ?? null} taken={taken} onClose={() => setDlg("")} onPick={addPicks} />}
    </>
  );

  if (M) {
    const name = `Phiếu ${SLIP_TITLE[kind].toLowerCase()}`, posted = editing?.status === "posted";
    const canAdd = !M.lockOf(me, ["objects"], 2);
    return (
      <M.Form vm={{
        cls: "m-slip", name, no: h.no || editing?.doc_no || "", state: editing ? "Đang sửa" : "Chưa cất",
        badge: editing && <span className={`badge ${editing.status}`}>{DOC_STATUS[editing.status]}</span>,
        tools: <><button type="button" className="btn small" onClick={() => setDlg("paste")}>Dán từ Excel</button>{moreBtns}</>,
        notices: <><LoadErr what="danh mục hàng, kho" error={cat.error} onRetry={cat.reload} />{notices}</>, dialogs: dlgs,
        fields: [
          { f: "reason", label: "Loại nghiệp vụ", col: 1, req: true, node: ctl.reason },
          { f: "obj", label: "Đối tượng", col: 1, req: needObj, node: <>{ctl.obj}<input className="grow" readOnly tabIndex={-1} aria-label="Tên đối tượng" placeholder="Tên đối tượng" value={objects.find((o) => o.code === h.obj)?.name ?? ""} /></>, add: canAdd ? { text: "Thêm ở Danh mục", hash: `#/catalog/${kind === "receipt" ? "supplier" : "customer"}` } : undefined },
          { f: "person", label: kind === "receipt" ? "Người giao" : kind === "issue" ? "Người nhận" : "Người vận chuyển", col: 1, node: <>{ctl.person}<label className="inl" title="Bộ phận, địa chỉ">Bộ phận</label>{ctl.dept}</> },
          { f: "memo", label: "Diễn giải", col: 1, node: ctl.memo },
          { f: "ref", label: "Chứng từ gốc", col: 1, node: <>{ctl.ref}<label className="inl">Ngày</label>{ctl.refDate}</> },
          { f: "att", label: "Kèm theo", col: 1, node: ctl.att },
          { f: "date", label: "Ngày", col: 2, req: true, node: ctl.date },
          { f: "no", label: "Số phiếu", col: 2, node: ctl.no },
          { f: "wh", label: kind === "receipt" ? "Kho nhập" : "Kho xuất", col: 2, req: true, node: ctl.wh },
          ...(kind === "transfer" ? [{ f: "to", label: two ? "Kho trung chuyển" : "Kho nhận", col: 2 as const, req: true, node: ctl.to }] : []),
          ...(two ? [{ f: "last", label: "Kho nhận cuối", col: 2 as const, req: true, node: ctl.last }] : [{ f: "account", label: kind === "receipt" ? "TK Có đối ứng" : kind === "issue" ? "TK Nợ chi phí" : "TK kho nhận", col: 2 as const, req: kind === "receipt" && aw.mustPick, node: ctl.account }]),
          ...(kind === "issue" ? [{ f: "lsx", label: "Lệnh sản xuất", title: "Lệnh sản xuất, đối tượng THCP", col: 2 as const, node: ctl.lsx }, { f: "prj", label: "Công trình", title: "Công trình, vụ việc", col: 2 as const, node: ctl.prj }] : []),
        ],
        sum: kind === "receipt" ? { label: "Giá trị nhập", value: moneyZ(total), words: total ? docSo(total) : undefined, sub: `${count} mặt hàng` }
          : { label: "Số mặt hàng", value: count, sub: kind === "issue" ? "Giá vốn ghi khi tính giá xuất kho" : two ? "Chờ kho nhận xác nhận" : undefined },
        tabs: [{ id: "lines", label: kind === "receipt" ? "Hàng nhập" : kind === "issue" ? "Hàng xuất" : "Hàng chuyển" }, { id: "acc", label: "Bút toán sẽ ghi" }],
        tab: showAcc ? "acc" : "lines", setTab: (t) => setShowAcc(t === "acc"),
        panes: (m) => (
          <>
            <div className={"gridwrap vgrid slipgrid" + (showAcc ? " m-hide" : "")} data-tab="lines">{grid(m)}</div>
            {showAcc && <div className="gridwrap vgrid" data-tab="acc"><PostingPreview method={docPath.method} path={docPath.path} body={build(true, true)} onFindings={aw.setFound} /></div>}
          </>
        ),
        actions: !showAcc && <button type="button" className="btn" onClick={addLine}><Icon name="plus" size={15} /> Thêm dòng</button>, hint: !showAcc && reason?.hint,
        below: <p className="muted small">{foot}</p>,
        editing: true, dirty: touched, busy, check: () => check(), tried, err, what: editing ? `${name} ${editing.doc_no}` : `${name} mới`, leave: onClose,
        saveDraft: posted ? undefined : async () => { await save(false); return false; },
        discard: { run: restart }, over: { save: posted ? undefined : () => void save(false), noSave: "Ctrl+S chỉ để Cất. Phiếu đã ghi sổ không có Cất riêng: muốn ghi lại thì bấm nút Cất và ghi sổ.", addLine },
        note: posted ? undefined : "Cất chưa đổi tồn kho",
        foot: (
          <>
            <label className="chk"><input type="checkbox" checked={printAfter} onChange={(e) => setPrintAfter(e.target.checked)} /> In phiếu sau khi cất</label>
            {!posted && <button type="button" className="btn" data-kbd="Ctrl S" disabled={busy} onClick={() => void save(false)}>Cất</button>}
            <button type="button" className="btn primary" disabled={busy} onClick={() => void save(true)}>Cất và ghi sổ</button>
          </>
        ),
      }} />
    );
  }

  return (
    <Modal wide="xl" title={editing ? `Sửa phiếu ${SLIP_TITLE[kind].toLowerCase()} ${editing.doc_no}` : `Phiếu ${SLIP_TITLE[kind].toLowerCase()}`} onClose={onClose}
      footer={<><label className="chk u-mr-auto"><input type="checkbox" checked={printAfter} onChange={(e) => setPrintAfter(e.target.checked)} /> In phiếu sau khi cất</label>
        <button className="btn ghost" onClick={onClose}>Đóng</button>
        {editing?.status !== "posted" && <button className="btn" data-save="" disabled={busy} onClick={() => void save(false)}>Cất nháp</button>}
        <button className="btn primary" disabled={busy} onClick={() => void save(true)}>Cất và ghi sổ</button></>}>
      <LoadErr what="danh mục hàng, kho" error={cat.error} onRetry={cat.reload} />
      {err && <div className="alert err" role="alert">{err}</div>}
      {notices}
      <div className="form4 sliphead">
        <label>Loại nghiệp vụ</label>
        {ctl.reason}
        <label>Số phiếu</label>{ctl.no}
        <label>Ngày</label>{ctl.date}
        <label>{kind === "transfer" ? "Kho xuất (*)" : "Kho (*)"}</label>{ctl.wh}
        {kind === "transfer" && <><label>{two ? "Kho trung chuyển (*)" : "Kho nhận (*)"}</label>{ctl.to}</>}
        {two && <><label>Kho nhận cuối (*)</label>{ctl.last}</>}
        {!two && <><label>{accLabel}</label>{ctl.account}</>}
        <label>Đối tượng{needObj ? " (*)" : ""}</label>{ctl.obj}
        <label>{kind === "receipt" ? "Người giao" : kind === "issue" ? "Người nhận" : "Người vận chuyển"}</label>{ctl.person}
        <label>Bộ phận, địa chỉ</label>{ctl.dept}
        {kind === "issue" && <><label>Lệnh SX, đối tượng THCP</label>{ctl.lsx}
          <label>Công trình, vụ việc</label>{ctl.prj}</>}
        <label>Chứng từ gốc số</label>{ctl.ref}
        <label>Ngày chứng từ gốc</label>{ctl.refDate}
        <label>Diễn giải</label>{ctl.memo}
        <label>Kèm theo</label>{ctl.att}
      </div>
      {reason?.hint && <p className="muted small" style={{ margin: "8px 0 0" }}>{reason.hint}.</p>}
      <div className="slipgrid">
        {grid(NO_MARK)}
      </div>
      <div className="slipfoot">
        <button className="btn" onClick={addLine}><Icon name="plus" size={15} /> Thêm dòng</button>
        <button className="btn" onClick={() => setDlg("paste")}>Dán từ Excel</button>
        <button className="btn" aria-expanded={showAcc} onClick={() => setShowAcc(!showAcc)}>{showAcc ? "Ẩn hạch toán" : "Xem hạch toán"}</button>
        {moreBtns}
        <span style={{ marginLeft: "auto" }}>{count} mặt hàng{kind === "receipt" && <>, tổng <b>{moneyZ(total)}</b></>}</span>
      </div>
      {showAcc && <PostingPreview method={docPath.method} path={docPath.path} body={build(true, true)} onFindings={aw.setFound} />}
      <p className="muted small u-mb-0">
        {foot}
      </p>
      {dlgs}
    </Modal>
  );
}
