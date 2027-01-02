import { MonthInput } from "../components/MonthInput";
import { Act } from "../components/Act";
import { ReportTop } from "../components/ReportHead";
import { fold } from "../places";
import { accountPick } from "../accpick";
import { VNo } from "./Books";
import { BackBar, CellLink, useDrillTo } from "../components/Drill";
import { useReportParams } from "../drill";
import { MoneyInput } from "../components/MoneyInput";
import { DateInput } from "../components/DateInput";
import { useMemo, useState } from "react";
import { api, errText } from "../api";
import { askConfirm, askReason } from "../components/Ask";
import { DataTable, ReportExcel, type Col } from "../components/DataTable";
import { exportTable, ExportButtons } from "../components/Export";
import { Icon } from "../components/Icons";
import { Modal } from "../components/Modal";
import { Picker, type PickItem } from "../components/Picker";
import { dmy, isoToday, money, moneyZ, parseMoney, uid } from "../format";
import { AssetChangeDialog, AssetChanges, AssetOutputPanel, type Revalue, type Upgrade } from "./AssetsMore";
import { useApp, useLoad } from "../store";
import { saveExt, useExt, type CatalogRow, type Data } from "./CatalogMore";
import { DisposeDialog } from "./AssetDispose";
import { WorkMenu } from "../components/WorkMenu";
import { useModern } from "../skin";
import { toast } from "../components/Toast";
import { missIssues, type Issue } from "../formcheck";
import { buildIncrease, useIncreaseRows, IncreaseDialog, IncreaseFields, increaseText, type AssetIncrease, type IncreaseForm } from "./AssetIncrease";

export type AssetKind = "fixed" | "prepaid";
export interface AssetView {
  id: number; code: string; name: string; kind: AssetKind; cost_account: string; credit_account: string; expense_account: string;
  cost: number; salvage: number; life_months: number; in_service: string; start_rule: string; method: string; total_units: number;
  depreciated_before: number; first_month: string; monthly: number; months: number; accumulated: number; remaining: number; runs: number;
  active: boolean; disposed_on: string | null; note: string; upgrades: number; version?: number; warnings?: string[];
}
interface ScheduleLine { month: string; amount: number; accumulated: number; remaining: number; posted: boolean; voucher_no: string | null }
interface AssetDetail { asset: AssetView; schedule: ScheduleLine[]; disposal: { date: string; remaining_value: number; write_off_voucher_no: string | null } | null; revalues?: Revalue[]; upgrades?: Upgrade[]; increase?: AssetIncrease | null }
interface RunLine { code: string; name: string; kind: string; amount: number; expense_account: string; credit_account: string }
interface RunView { month: string; date: string; total: number; lines: RunLine[]; vouchers: string[]; warnings?: string[]; catch_up?: number }
interface RunRecord { month: string; assets: number; total: number; vouchers: string[] }
interface RecRow { account: string; role: string; cards: number; ledger: number; difference: number }

export const KIND_NAME: Record<AssetKind, string> = { fixed: "Tài sản cố định", prepaid: "Công cụ dụng cụ, chi phí trả trước" };
const METHODS: [string, string][] = [["straight", "Đường thẳng"], ["declining", "Số dư giảm dần có điều chỉnh"], ["units", "Theo sản lượng"]];
const thisMonth = () => isoToday().slice(0, 7);
export const categoryList = (kind: AssetKind) => (kind === "fixed" ? "asset_category" : "tool_category");
export function fillFromCategory<T extends { life: string; cost_account: string; credit_account: string; expense_account: string }>(kind: AssetKind, f: T, d: Data | undefined): T {
  if (!d) return f;
  const life = kind === "fixed" ? d.life_months : d.alloc_months;
  const cost = kind === "fixed" ? d.cost_account : d.account;
  const cred = kind === "fixed" ? d.dep_account : d.account;
  return { ...f, life: f.life || (life ?? "").replace(/\D/g, ""), cost_account: f.cost_account || cost || "", credit_account: f.credit_account || cred || "", expense_account: f.expense_account || d.expense_account || "" };
}

type AssetForm = { code: string; name: string; cost: number; salvage: number; life: string; in_service: string; start_rule: string; method: string; total_units: string; cost_account: string; credit_account: string; expense_account: string; before: string; note: string };
export function assetIssues(kind: AssetKind, f: AssetForm): Issue[] {
  const out: Issue[] = [], life = Number(f.life), add = (bad: boolean, at: string, msg: string) => { if (bad) out.push({ f: at, msg }); };
  add(!f.code.trim(), "code", "Nhập mã tài sản.");
  add(!f.name.trim(), "name", "Nhập tên tài sản.");
  add(!(f.cost > 0), "cost", kind === "fixed" ? "Nguyên giá phải lớn hơn 0." : "Giá trị phân bổ phải lớn hơn 0.");
  add(!(life > 0) || !Number.isInteger(life), "life", kind === "fixed" ? "Số tháng sử dụng phải là số nguyên dương." : "Số tháng phân bổ phải là số nguyên dương.");
  add(!f.expense_account, "expense", "Chọn TK chi phí (ví dụ 6274, 6414, 6424).");
  add(f.method === "units" && !(Number(f.total_units) > 0), "units", "Khấu hao theo sản lượng cần tổng sản lượng thiết kế.");
  return out;
}
export function buildAsset(kind: AssetKind, f: AssetForm) {
  const bad = assetIssues(kind, f)[0];
  if (bad) return bad.msg;
  const life = Number(f.life);
  return {
    code: f.code.trim(), name: f.name.trim(), kind, cost: f.cost, salvage: kind === "fixed" ? f.salvage : 0, life_months: life,
    in_service: f.in_service, start_rule: f.start_rule, method: kind === "fixed" ? f.method : "straight",
    total_units: f.method === "units" ? Number(f.total_units) : 0,
    cost_account: f.cost_account, credit_account: f.credit_account, expense_account: f.expense_account,
    depreciated_before: f.before.trim() ? parseMoney(f.before) : null, note: f.note.trim(),
  };
}

function AssetDialog({ kind, asset, ext, onClose }: { kind: AssetKind; asset: AssetView | null; ext: Data; onClose: () => void }) {
  const cats = useLoad(() => api.get<CatalogRow[]>(`/catalog/lists/${categoryList(kind)}`).catch(() => [] as CatalogRow[]), [kind]);
  const catPick: PickItem[] = useMemo(() => (cats.data ?? []).filter((x) => x.active).map((x) => ({ value: x.code, code: x.code, name: x.name })), [cats.data]);
  const [cat, setCat] = useState(ext.category ?? "");
  const { leafAccounts, bump, me } = useApp();
  const M = useModern();
  const [tried, setTried] = useState(0);
  const pick = (re: RegExp): PickItem[] => leafAccounts.filter((a) => re.test(a.code)).map((a) => ({ value: a.code, code: a.code, name: a.name }));
  const costPick = useMemo(() => pick(kind === "fixed" ? /^21[1-7]/ : /^242/), [leafAccounts, kind]); // eslint-disable-line react-hooks/exhaustive-deps
  const credPick = useMemo(() => pick(kind === "fixed" ? /^214/ : /^242/), [leafAccounts, kind]); // eslint-disable-line react-hooks/exhaustive-deps
  const expPick = useMemo(() => accountPick(leafAccounts, /^(15|24|6|8)/, /^(11|131|133|21|331|3331|911)/), [leafAccounts]); // eslint-disable-line react-hooks/exhaustive-deps
  const [f, setF] = useState({
    code: asset?.code ?? "", name: asset?.name ?? "", cost: asset?.cost ?? 0, salvage: asset?.salvage ?? 0, life: asset ? String(asset.life_months) : "",
    in_service: asset?.in_service ?? isoToday(), start_rule: asset?.start_rule || "next_month", method: asset?.method || "straight", total_units: asset?.total_units ? String(asset.total_units) : "",
    cost_account: asset?.cost_account ?? "", credit_account: asset?.credit_account ?? "", expense_account: asset?.expense_account ?? "",
    before: asset?.depreciated_before ? moneyZ(asset.depreciated_before) : "", note: asset?.note ?? "",
  });
  const [inc, setInc] = useState<IncreaseForm>({ on: false, source: "", object: "", date: "" });
  const increaseRows = useIncreaseRows(inc, setInc);
  const [err, setErr] = useState("");
  const [busy, setBusy] = useState(false);
  const idem = useState(uid)[0];
  const incIdem = useState(uid)[0];
  const monthly = f.cost > 0 && Number(f.life) > 0 && f.method === "straight" ? Math.round((f.cost - (kind === "fixed" ? f.salvage : 0)) / Number(f.life)) : 0;
  const save = async () => {
    const b = buildAsset(kind, f);
    if (typeof b === "string") { setErr(b); setTried((n) => n + 1); return; }
    const ib = !asset && inc.on ? buildIncrease(inc, f.cost_account) : null;
    if (ib?.error) { setErr(ib.error); setTried((n) => n + 1); return; }
    setBusy(true); setErr("");
    try {
      if (asset) {
        const r = await api.put<AssetView>(`/assets/${asset.id}`, { ...b, expected_version: asset.version ?? null });
        if (r?.warnings?.length) toast(r.warnings.join(" "), "info");
        if (cat !== (ext.category ?? "")) await saveExt("asset", asset.code, { ...ext, category: cat });
      } else {
        const r = await api.post<{ asset?: { id: number }; id?: number; warnings?: string[] }>("/assets", b, idem);
        if (r?.warnings?.length) toast(r.warnings.join(" "), "info");
        const nid = r?.asset?.id ?? r?.id;
        if (cat) await saveExt("asset", b.code, { ...ext, category: cat });
        if (ib?.body && nid != null) {
          try { await api.post(`/assets/${nid}/increase`, ib.body, incIdem); }
          catch (e) { bump(); setErr(`Đã cất thẻ nhưng chưa ghi tăng: ${errText(e)} Mở thẻ để ghi tăng lại.`); return; }
        }
      }
      bump(); onClose();
    } catch (e) { setErr(errText(e)); } finally { setBusy(false); }
  };
  const fixed = kind === "fixed";
  const T = {
    title: (asset ? "Sửa " : "Ghi tăng ") + (fixed ? "tài sản cố định" : "công cụ dụng cụ, chi phí trả trước"),
    cat: fixed ? "Loại tài sản" : "Loại công cụ dụng cụ", start: fixed ? "Bắt đầu khấu hao" : "Bắt đầu phân bổ", cost: fixed ? "Nguyên giá" : "Giá trị phân bổ", life: fixed ? "Số tháng sử dụng" : "Số tháng phân bổ",
    costAcc: fixed ? "TK nguyên giá" : "TK chờ phân bổ", credAcc: fixed ? "TK hao mòn" : "TK ghi Có khi phân bổ", before: fixed ? "Đã khấu hao trước khi dùng phần mềm" : "Đã phân bổ trước khi dùng phần mềm",
  };
  const ctl = {
    code: <input aria-label="Mã tài sản" autoFocus={!!M} value={f.code} onChange={(e) => setF({ ...f, code: e.target.value })} />,
    name: <input aria-label="Tên tài sản" value={f.name} onChange={(e) => setF({ ...f, name: e.target.value })} />,
    cat: <Picker items={catPick} value={cat} onChange={(v) => { setCat(v); if (!asset) setF(fillFromCategory(kind, f, cats.data?.find((x) => x.code === v)?.data)); }} placeholder="Chọn hoặc để trống" />,
    date: <DateInput aria-label="Ngày bắt đầu sử dụng" value={f.in_service} onChange={(e) => setF({ ...f, in_service: e.target.value })} />,
    start: <select aria-label="Bắt đầu tính" value={f.start_rule} onChange={(e) => setF({ ...f, start_rule: e.target.value })}><option value="next_month">Từ tháng sau tháng sử dụng</option><option value="same_month">Ngay tháng sử dụng</option>{f.method === "straight" && <option value="by_day">Theo ngày bắt đầu sử dụng</option>}</select>,
    cost: <MoneyInput className="num" aria-label="Nguyên giá" value={f.cost} onValue={(n) => setF({ ...f, cost: n })} />,
    salvage: <MoneyInput className="num" aria-label="Giá trị thu hồi" value={f.salvage} onValue={(n) => setF({ ...f, salvage: n })} />,
    life: <input className="num" aria-label="Số tháng" value={f.life} onChange={(e) => setF({ ...f, life: e.target.value.replace(/\D/g, "") })} />,
    method: <select aria-label="Phương pháp khấu hao" value={f.method} onChange={(e) => setF({ ...f, method: e.target.value })}>{METHODS.map(([v, l]) => <option key={v} value={v}>{l}</option>)}</select>,
    units: <input className="num" aria-label="Tổng sản lượng" value={f.total_units} onChange={(e) => setF({ ...f, total_units: e.target.value.replace(/\D/g, "") })} />,
    costAcc: <Picker items={costPick} value={f.cost_account} onChange={(v) => setF({ ...f, cost_account: v })} placeholder={fixed ? "Theo loại (211)" : "242"} />,
    credAcc: <Picker items={credPick} value={f.credit_account} onChange={(v) => setF({ ...f, credit_account: v })} placeholder={fixed ? "Theo TK nguyên giá (2141)" : "242"} />,
    expAcc: <Picker label="TK chi phí" items={expPick} value={f.expense_account} onChange={(v) => setF({ ...f, expense_account: v })} placeholder="6274, 6414, 6424…" />,
    before: <input className="num" aria-label="Đã tính trước" value={f.before} placeholder="Để trống: tính theo số tháng đã qua" onChange={(e) => setF({ ...f, before: e.target.value })} />,
    note: <input aria-label="Ghi chú" value={f.note} onChange={(e) => setF({ ...f, note: e.target.value })} />,
  };
  const byDay = f.start_rule === "by_day" ? "Theo ngày: tháng đầu tính theo số ngày còn lại trong tháng, phần thiếu dồn vào tháng cuối." : "";
  const showInc = !asset && !f.before.trim();

  if (M) {
    const canCat = !M.lockOf(me, ["objects"], 2);
    const check = (): Issue[] => {
      const ib = showInc && inc.on ? buildIncrease(inc, f.cost_account).error : undefined;
      return [...missIssues(), ...assetIssues(kind, f), ...(ib ? [{ f: /nhà cung cấp/.test(ib) ? "incObj" : "incSrc", msg: ib }] : [])];
    };
    const posts = !asset && inc.on;
    return (
      <M.Form vm={{
        cls: "m-asset", name: T.title, no: asset?.code ?? "", state: asset ? "Đang sửa" : "Chưa cất",
        fields: [
          { f: "code", label: "Mã", col: 1, req: true, node: ctl.code },
          { f: "name", label: "Tên", col: 1, req: true, node: ctl.name },
          { f: "cat", label: T.cat, name: T.cat, col: 1, node: ctl.cat, add: canCat ? { text: "Thêm ở Danh mục", hash: `#/catalog/${categoryList(kind)}` } : undefined },
          { f: "note", label: "Ghi chú", col: 1, node: ctl.note },
          { f: "cost", label: T.cost, col: 2, req: true, node: ctl.cost },
          { f: "life", label: "Số tháng", name: T.life, title: T.life, col: 2, req: true, node: ctl.life },
          { f: "date", label: "Ngày sử dụng", title: "Ngày bắt đầu sử dụng", col: 2, node: ctl.date },
        ],
        sum: { label: `Mức ${fixed ? "khấu hao" : "phân bổ"} mỗi tháng`, value: monthly > 0 ? moneyZ(monthly) : "—", sub: monthly > 0 ? "Ước tính. Máy chủ tính lại khi cất." : f.method === "straight" ? "Nhập giá trị và số tháng để ước tính." : "Tính theo từng kỳ, xem ở lịch của thẻ sau khi cất." },
        groups: [
          { title: fixed ? "Khấu hao" : "Phân bổ", note: byDay || undefined, fields: [
            { f: "start", label: T.start, col: 1, node: ctl.start },
            ...(fixed ? [{ f: "method", label: "Phương pháp", title: "Phương pháp khấu hao", col: 1 as const, node: ctl.method }] : []),
            ...(fixed && f.method === "units" ? [{ f: "units", label: "Tổng sản lượng", title: "Tổng sản lượng thiết kế", col: 1 as const, req: true, node: ctl.units }] : []),
            ...(fixed ? [{ f: "salvage", label: "Thu hồi ước tính", title: "Giá trị thu hồi ước tính", col: 1 as const, node: ctl.salvage }] : []),
            { f: "before", label: fixed ? "Đã khấu hao trước" : "Đã phân bổ trước", title: T.before, col: 1, node: ctl.before },
          ] },
          { title: "Hạch toán", note: asset ? undefined : "Tài sản đã hạch toán ở chứng từ mua hàng thì để trống ô ghi tăng. Chưa hạch toán thì chọn TK nguồn, VAB lập chứng từ bằng đúng nguyên giá.", fields: [
            { f: "costAcc", label: T.costAcc, col: 1, node: ctl.costAcc },
            { f: "credAcc", label: T.credAcc, col: 1, node: ctl.credAcc },
            { f: "expense", label: "TK chi phí", col: 1, req: true, node: ctl.expAcc },
            ...(showInc ? increaseRows : []),
          ] },
        ],
        tabs: [], tab: "", setTab: () => undefined, panes: () => null,
        editing: true, busy, check, tried, err, what: T.title, leave: onClose,
        note: posts ? "Cất thẻ và ghi sổ chứng từ ghi tăng cùng lúc" : undefined,
        over: { save: posts ? undefined : () => void save(), noSave: "Ctrl+S chỉ để Cất. Đang chọn lập chứng từ ghi tăng: muốn cất thẻ và ghi sổ thì bấm nút Cất và ghi tăng." },
        foot: <button type="button" className="btn primary" data-kbd={posts ? undefined : "Ctrl+S"} disabled={busy} onClick={() => void save()}>{posts ? "Cất và ghi tăng" : "Cất"}</button>,
      }} />
    );
  }

  return (
    <Modal wide title={T.title} onClose={onClose}
      footer={<><button className="btn ghost" onClick={onClose}>Đóng</button><button className="btn primary" data-nosave={!asset && inc.on ? "" : undefined} disabled={busy} onClick={save}>Cất</button></>}>
      {err && <div className="alert err" role="alert">{err}</div>}
      <div className="form2">
        <label>Mã (*)</label>{ctl.code}
        <label>Tên (*)</label>{ctl.name}
        <label>{T.cat}</label>{ctl.cat}
        <label>Ngày bắt đầu sử dụng</label>{ctl.date}
        <label>{T.start}</label>
        {ctl.start}
        <label>{T.cost} (*)</label>{ctl.cost}
        {fixed && <><label>Giá trị thu hồi ước tính</label>{ctl.salvage}</>}
        <label>{T.life} (*)</label>{ctl.life}
        {fixed && <><label>Phương pháp khấu hao</label>{ctl.method}</>}
        {fixed && f.method === "units" && <><label>Tổng sản lượng thiết kế</label>{ctl.units}</>}
        <label>{T.costAcc}</label>{ctl.costAcc}
        <label>{T.credAcc}</label>{ctl.credAcc}
        <label>TK chi phí (*)</label>{ctl.expAcc}
        <label>{T.before}</label>{ctl.before}
        <label>Ghi chú</label>{ctl.note}
        {showInc && <IncreaseFields f={inc} set={setInc} />}
      </div>
      {monthly > 0 && <p className="muted small">Mức {fixed ? "khấu hao" : "phân bổ"} ước tính mỗi tháng: <b>{moneyZ(monthly)}</b>. Máy chủ tính lại khi cất.</p>}
      <p className="muted small">Tài sản đã hạch toán ở chứng từ mua hàng thì để trống ô hạch toán ghi tăng. Tài sản chưa hạch toán thì chọn TK nguồn, VAB lập chứng từ Nợ TK nguyên giá / Có TK nguồn bằng đúng nguyên giá. {byDay}</p>
    </Modal>
  );
}

export function AssetDetailDialog({ id, onClose, onEdit }: { id: number; onClose: () => void;  onEdit?: (a: AssetView) => void }) {
  const { bump } = useApp();
  const d = useLoad(() => api.get<AssetDetail>(`/assets/${id}`), [id]);
  const [err, setErr] = useState("");
  const [change, setChange] = useState<"revalue" | "upgrade" | null>(null);
  const [incOpen, setIncOpen] = useState(false);
  const a = d.data?.asset;
  const inc = d.data?.increase ?? null;
  const canIncrease = !!a && !inc && !a.disposed_on && !a.depreciated_before && !(d.data?.upgrades ?? []).length;
  const act = async (fn: () => Promise<unknown>) => { setErr(""); try { await fn(); bump(); d.reload(); } catch (e) { setErr(errText(e)); } };
  const [disposing, setDisposing] = useState(false);
  const undispose = () => act(async () => {
    const reason = await askReason("Bỏ ghi giảm", "Nhập lý do bỏ ghi giảm.", { ok: "Bỏ ghi giảm" });
    if (reason) await api.post(`/assets/${id}/undispose`, { reason });
  });
  const cancelInc = () => act(async () => {
    const reason = await askReason("Hủy ghi tăng", `Hủy chứng từ ghi tăng ${inc?.voucher_no ?? ""} của thẻ ${a?.code}. VAB lập bút toán đảo. Nhập lý do.`, { ok: "Hủy ghi tăng" });
    if (reason) await api.post(`/assets/${id}/increase/cancel`, { reason });
  });
  const del = () => act(async () => {
    if (await askConfirm("Xóa thẻ", `Xóa thẻ ${a?.code}. Chỉ xóa được thẻ chưa tính khấu hao, phân bổ tháng nào.`, { ok: "Xóa", danger: true })) { await api.del(`/assets/${id}`); onClose(); }
  });
  const cols: Col<ScheduleLine>[] = [
    { key: "m", title: "Tháng", width: 90, render: (s) => s.month },
    { key: "a", title: "Số tiền", width: 130, align: "right", render: (s) => moneyZ(s.amount) },
    { key: "acc", title: "Lũy kế", width: 140, align: "right", render: (s) => moneyZ(s.accumulated) },
    { key: "r", title: "Còn lại", width: 140, align: "right", render: (s) => moneyZ(s.remaining) },
    { key: "v", title: "Chứng từ", render: (s) => (s.posted ? (s.voucher_no ? <VNo no={s.voucher_no} /> : "Đã ghi") : <span className="muted">Chưa ghi</span>), text: (s) => (s.posted ? s.voucher_no ?? "Đã ghi" : "Chưa ghi") },
  ];
  const work = { role: "menuitem" };
  const acts = a && (
    <>
      {a.disposed_on ? <button {...work} onClick={undispose}>Bỏ ghi giảm</button> : <button {...work} onClick={() => setDisposing(true)}>Ghi giảm</button>}
      {!a.disposed_on && <button {...work} onClick={() => setChange("revalue")}>{a.kind === "fixed" ? "Đánh giá lại" : "Điều chỉnh"}</button>}
      {!a.disposed_on && <button {...work} onClick={() => setChange("upgrade")}>Nâng cấp</button>}
      {canIncrease && <button {...work} onClick={() => setIncOpen(true)}>Ghi tăng</button>}
      {inc && !a.disposed_on && <button {...work} onClick={cancelInc}>Hủy ghi tăng</button>}
    </>
  );
  return (
    <Modal wide title={a ? `${a.code} - ${a.name}` : "Thẻ tài sản"} onClose={onClose}
      footer={a && <>
        {a.runs === 0 && <button className="btn danger" onClick={del}>Xóa thẻ</button>}
        <span className="spacer" />
        <WorkMenu label="Nghiệp vụ" up>{acts}</WorkMenu>
        {!a.disposed_on && onEdit && <button className="btn" onClick={() => onEdit(a)}>Sửa thẻ</button>}
        <button className="btn primary" onClick={onClose}>Đóng</button>
      </>}>
      {err && <div className="alert err" role="alert">{err}</div>}
      {d.error && <div className="alert err">{d.error}</div>}
      {a && (
        <div className="balstrip">
          <span>{a.kind === "fixed" ? "Nguyên giá" : "Giá trị"} <b>{moneyZ(a.cost)}</b></span>
          <span>Đã tính <b>{moneyZ(a.accumulated)}</b></span>
          <span>Còn lại <b>{moneyZ(a.remaining)}</b></span>
          <span>{a.life_months} tháng, từ {a.first_month}, TK {a.cost_account} / {a.credit_account} → {a.expense_account}</span>
          {inc ? <span>{increaseText(inc)}</span> : <span className="muted">Chưa lập chứng từ ghi tăng từ thẻ</span>}
          {a.disposed_on && <span className="bad">Đã ghi giảm ngày {dmy(a.disposed_on)}</span>}
        </div>
      )}
      <DataTable cols={cols} rows={d.data?.schedule ?? []} rowKey={(s) => s.month} loading={d.loading} empty="Chưa có lịch" />
      {a && <AssetChanges id={a.id} revalues={d.data?.revalues ?? []} upgrades={d.data?.upgrades ?? []} onChanged={() => { bump(); d.reload(); }} />}
      {a && a.total_units > 0 && <AssetOutputPanel id={a.id} totalUnits={a.total_units} onChanged={() => d.reload()} />}
      {a && disposing && <DisposeDialog asset={a} onClose={() => setDisposing(false)} onDone={() => { setDisposing(false); bump(); d.reload(); }} />}
      {a && incOpen && <IncreaseDialog asset={a} onClose={() => setIncOpen(false)} onDone={() => { setIncOpen(false); bump(); d.reload(); }} />}
      {a && change && <AssetChangeDialog change={{ kind: change, asset: a }} onClose={() => setChange(null)} onDone={() => { setChange(null); bump(); d.reload(); }} />}
    </Modal>
  );
}

export function AssetList({ kind }: { kind: AssetKind }) {
  const list = useLoad(() => api.get<AssetView[]>("/assets"), []);
  const ext = useExt("asset");
  const cats = useLoad(() => api.get<CatalogRow[]>(`/catalog/lists/${categoryList(kind)}`).catch(() => [] as CatalogRow[]), [kind]);
  const catName = (a: AssetView) => { const c = String(ext.map.get(a.code)?.category ?? ""); return c ? `${c} - ${cats.data?.find((x) => x.code === c)?.name ?? ""}`.replace(/ - $/, "") : ""; };
  const [catF, setCatF] = useState("");
  const [q, setQ] = useState("");
  const [p, setP] = useReportParams(`assets-${kind}`);
  const account = p.account ?? "";
  const [showOld, setShowOld] = useState(false);
  const [edit, setEdit] = useState<AssetView | null | "new">(null);
  const [open, setOpen] = useState<number | null>(null);
  const rows = (list.data ?? []).filter((a) => a.kind === kind && (!account || a.cost_account === account || a.credit_account === account) && (showOld || !a.disposed_on) && (!q || fold(a.code + " " + a.name).includes(fold(q)))
    && (!catF || (catF === "-" ? !ext.map.get(a.code)?.category : String(ext.map.get(a.code)?.category ?? "") === catF)));
  const fixed = kind === "fixed";
  const cols: Col<AssetView>[] = [
    { key: "c", title: fixed ? "Mã tài sản" : "Mã CCDC", width: 110, render: (a) => a.code },
    { key: "n", title: fixed ? "Tên tài sản" : "Tên công cụ dụng cụ", render: (a) => a.name },
    { key: "t", title: "Loại", width: 160, render: (a) => catName(a) },
    { key: "d", title: "Ngày sử dụng", width: 105, render: (a) => dmy(a.in_service) },
    { key: "cost", title: fixed ? "Nguyên giá" : "Giá trị", width: 130, align: "right", render: (a) => moneyZ(a.cost), sum: (a) => a.cost },
    { key: "l", title: "Số tháng", width: 75, align: "center", render: (a) => a.life_months },
    { key: "m", title: fixed ? "Khấu hao tháng" : "Phân bổ tháng", width: 120, align: "right", render: (a) => money(a.monthly) },
    { key: "acc", title: fixed ? "Hao mòn lũy kế" : "Đã phân bổ", width: 130, align: "right", render: (a) => moneyZ(a.accumulated), sum: (a) => a.accumulated },
    { key: "r", title: "Giá trị còn lại", width: 130, align: "right", render: (a) => moneyZ(a.remaining), sum: (a) => a.remaining },
    { key: "s", title: "Tình trạng", width: 110, render: (a) => (a.disposed_on ? <span className="badge cancelled">Đã ghi giảm</span> : a.remaining === 0 ? <span className="badge">Đã hết</span> : <span className="badge posted">Đang dùng</span>) },
  ];
  const excel = () => exportTable({
    title: fixed ? "SỔ TÀI SẢN CỐ ĐỊNH" : "SỔ THEO DÕI CÔNG CỤ DỤNG CỤ, CHI PHÍ TRẢ TRƯỚC", period: `Đến ngày ${dmy(isoToday())}`, form: fixed ? "Mẫu số S21-DN" : "",
    columns: [{ label: "Mã" }, { label: "Tên" }, { label: "Loại" }, { label: "Ngày sử dụng" }, { label: fixed ? "Nguyên giá" : "Giá trị", numeric: true }, { label: "Số tháng", numeric: true }, { label: "Mỗi tháng", numeric: true }, { label: "Lũy kế", numeric: true }, { label: "Còn lại", numeric: true }],
    rows: rows.map((a) => ({ cells: [a.code, a.name, catName(a), dmy(a.in_service), moneyZ(a.cost), String(a.life_months), moneyZ(a.monthly), moneyZ(a.accumulated), moneyZ(a.remaining)] })),
  }, fixed ? "so-tai-san.xlsx" : "so-ccdc.xlsx");
  return (
    <div className="listpage">
      <BackBar />
      {account && <div className="alert info noprint" role="status">Chỉ xem thẻ dùng tài khoản {account}. <button type="button" className="btn small" onClick={() => setP({ account: "" })}>Xem đủ thẻ</button></div>}
      <div className="toolbar">
        <button className="btn primary" onClick={() => setEdit("new")}><Icon name="plus" size={15} /> Ghi tăng</button>
        <div className="searchbox"><input aria-label="Tìm" placeholder="Tìm theo mã, tên" value={q} onChange={(e) => setQ(e.target.value)} /></div>
        <select aria-label="Loại" value={catF} onChange={(e) => setCatF(e.target.value)}><option value="">Tất cả loại</option>{(cats.data ?? []).map((c) => <option key={c.code} value={c.code}>{c.code} - {c.name}</option>)}<option value="-">(Chưa chọn loại)</option></select>
        <label className="chk"><input type="checkbox" checked={showOld} onChange={(e) => setShowOld(e.target.checked)} /> Hiện cả đã ghi giảm</label>
        <div className="spacer" />
        <ExportButtons excel={excel} />
      </div>
      <ReportExcel.Provider value><DataTable cols={cols} rows={rows} rowKey={(a) => String(a.id)} loading={list.loading} error={list.error} onOpen={(a) => setOpen(a.id)} openCol="c" openTitle="Xem thẻ tài sản, lịch khấu hao" empty={fixed ? "Chưa có tài sản cố định" : "Chưa có công cụ dụng cụ"} /></ReportExcel.Provider>
      {edit && <AssetDialog kind={kind} asset={edit === "new" ? null : edit} ext={edit === "new" ? {} : (ext.map.get(edit.code) as Data | undefined) ?? {}} onClose={() => { setEdit(null); ext.reload(); }} />}
      {open !== null && <AssetDetailDialog id={open} onClose={() => setOpen(null)} onEdit={(a) => { setOpen(null); setEdit(a); }} />}
    </div>
  );
}

export function AssetRuns() {
  const { bump } = useApp();
  const [month, setMonth] = useState(thisMonth());
  const [late, setLate] = useState("");
  const catchUp = late === month;
  const pv = useLoad(() => api.get<RunView>("/assets/runs/preview", catchUp ? { month, catch_up: "1" } : { month }), [month, catchUp]);
  const runs = useLoad(() => api.get<RunRecord[]>("/assets/runs"), []);
  const [err, setErr] = useState("");
  const [msg, setMsg] = useState("");
  const done = runs.data?.find((r) => r.month === month);
  const post = async () => {
    if (!(await askConfirm("Tính khấu hao, phân bổ", `Ghi sổ khấu hao TSCĐ và phân bổ CCDC tháng ${month}: ${moneyZ(pv.data?.total ?? 0)}${catchUp ? `, gồm ${moneyZ(pv.data?.catch_up ?? 0)} ghi bù các tháng thiếu thuộc kỳ đã khóa` : ""}.`, { ok: "Ghi sổ" }))) return;
    setErr(""); setMsg("");
    try { const r = await api.post<RunView>("/assets/runs", catchUp ? { month, catch_up: true } : { month }); setMsg(`Đã ghi ${r.vouchers.join(", ") || "chứng từ"}.`); setLate(""); bump(); } catch (e) { setErr(errText(e)); }
  };
  const cancel = async (m: string) => {
    const reason = await askReason("Hủy khấu hao, phân bổ", `Hủy chứng từ khấu hao, phân bổ tháng ${m}. Nhập lý do.`, { ok: "Hủy" });
    if (!reason) return;
    setErr(""); setMsg("");
    try { await api.post(`/assets/runs/${m}/cancel`, { reason }); setMsg(`Đã hủy khấu hao, phân bổ tháng ${m}.`); bump(); } catch (e) { setErr(errText(e)); }
  };
  const cols: Col<RunLine>[] = [
    { key: "k", title: "Loại", width: 70, render: (l) => (l.kind === "fixed" ? "TSCĐ" : "CCDC") },
    { key: "c", title: "Mã", width: 110, render: (l) => l.code },
    { key: "n", title: "Tên", render: (l) => l.name },
    { key: "dr", title: "TK Nợ", width: 80, render: (l) => l.expense_account },
    { key: "cr", title: "TK Có", width: 80, render: (l) => l.credit_account },
    { key: "a", title: "Số tiền", width: 140, align: "right", render: (l) => moneyZ(l.amount), sum: (l) => l.amount },
  ];
  const last = (runs.data ?? []).reduce((m, r) => (r.month > m ? r.month : m), "");
  const rcols: Col<RunRecord>[] = [
    { key: "m", title: "Tháng", width: 90, render: (r) => r.month },
    { key: "n", title: "Số thẻ", width: 80, align: "center", render: (r) => r.assets },
    { key: "t", title: "Tổng tiền", width: 140, align: "right", render: (r) => moneyZ(r.total) },
    { key: "v", title: "Chứng từ", render: (r) => r.vouchers.map((v, i) => <span key={v}>{i ? ", " : ""}<VNo no={v} /></span>), text: (r) => r.vouchers.join(", ") },
    { key: "x", title: "", width: 80, render: (r) => (r.month !== last ? <span className="muted small" title="Chỉ hủy được tháng gần nhất đã ghi sổ. Hủy các tháng sau trước.">—</span> : <button className="btn small" onClick={() => cancel(r.month)}>Hủy</button>) },
  ];
  return (
    <div className="listpage">
      <div className="toolbar">
        <label className="tlabel">Tháng</label><MonthInput aria-label="Tháng" value={month} onChange={(e) => e.target.value && setMonth(e.target.value)} />
        <div className="spacer" />
        {done ? <span className="badge posted">Đã tính tháng {month}</span> : <Act note={pv.data?.lines.length ? <>Ghi sổ khấu hao, phân bổ tháng {month.split("-").reverse().join("/")}: <b>{moneyZ(pv.data.total)}</b> của {pv.data.lines.length} dòng</> : "Tháng này không có gì để tính"}><button className="btn primary" disabled={!pv.data?.lines.length} onClick={post}>Tính và ghi sổ</button></Act>}
      </div>
      {err && <div className="alert err" role="alert">{err}</div>}
      {msg && <div className="alert ok">{msg}</div>}
      {!!pv.data?.warnings?.length && <div className="alert warn" role="status">{pv.data.warnings.map((w) => <div key={w}>{w}</div>)}</div>}
      {!!pv.data?.catch_up && <label className="chk"><input type="checkbox" checked={catchUp} onChange={(e) => setLate(e.target.checked ? month : "")} /> Ghi bù {moneyZ(pv.data.catch_up)} của các tháng thiếu thuộc kỳ đã khóa vào tháng này</label>}
      <DataTable cols={cols} rows={pv.data?.lines ?? []} rowKey={(l, i) => l.code + i} loading={pv.loading} error={pv.error} empty="Tháng này không có khấu hao, phân bổ" />
      <div className="panel"><div className="panelhead">Các tháng đã tính</div>
        <DataTable cols={rcols} rows={(runs.data ?? []).slice().reverse()} rowKey={(r) => r.month} loading={runs.loading} error={runs.error} empty="Chưa tính tháng nào" />
      </div>
    </div>
  );
}

const ROLE: Record<string, string> = { cost: "Nguyên giá", accumulated: "Hao mòn lũy kế", remaining: "Giá trị còn lại" };

export function AssetReconciliation() {
  const [p, setP] = useReportParams("assetrecon");
  const asOf = p.to || isoToday();
  const setAsOf = (v: string) => v && setP({ to: v });
  const drill = useDrillTo("Đối chiếu tài sản với sổ cái");
  const toLedger = drill("reports", "ledger");
  const cards = { fixed: drill("assets", "fixed"), prepaid: drill("assets", "prepaid", "fixed") };
  const openLedger = (x: RecRow) => toLedger && (() => toLedger({ account: x.account, from: `${asOf.slice(0, 4)}-01-01`, to: asOf, rk: "custom" }, { name: `Theo sổ cái TK ${x.account}`, value: x.role === "accumulated" ? -x.ledger : x.ledger }));
  const openCards = (x: RecRow) => { const f = /^(153|242)/.test(x.account) ? cards.prepaid : cards.fixed; return f && (() => f({ account: x.account })); };
  const r = useLoad(() => api.get<RecRow[]>("/assets/reconciliation", { as_of: asOf }), [asOf]);
  const cols: Col<RecRow>[] = [
    { key: "a", title: "Tài khoản", width: 100, render: (x) => x.account },
    { key: "r", title: "Vai trò", render: (x) => ROLE[x.role] ?? x.role },
    { key: "c", title: "Theo thẻ", width: 150, align: "right", render: (x) => <CellLink open={openCards(x)} title="Xem các thẻ dùng tài khoản này">{moneyZ(x.cards)}</CellLink>, text: (x) => moneyZ(x.cards) },
    { key: "l", title: "Theo sổ cái", width: 150, align: "right", render: (x) => <CellLink open={openLedger(x)} title="Xem sổ cái">{moneyZ(x.ledger)}</CellLink>, text: (x) => moneyZ(x.ledger) },
    { key: "d", title: "Chênh lệch", width: 140, align: "right", render: (x) => (x.difference ? <span className="bad">{moneyZ(x.difference)}</span> : "0") },
  ];
  return (
    <div className="listpage">
      <div className="toolbar"><label className="tlabel">Đến ngày</label><DateInput aria-label="Đến ngày" value={asOf} onChange={(e) => setAsOf(e.target.value)} /><div className="spacer" /><ExportButtons /></div>
      <ReportTop title="Đối chiếu tài sản với sổ cái" sub={`Đến ngày ${dmy(asOf)}`} />
      <DataTable cols={cols} rows={r.data ?? []} rowKey={(x) => x.account + x.role} onOpen={toLedger && ((x) => (openLedger(x) || undefined)?.())} openCol="a" openTitle="Xem sổ cái của tài khoản" loading={r.loading} error={r.error} empty="Chưa có thẻ tài sản" />
    </div>
  );
}
