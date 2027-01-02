import { Act } from "../components/Act";
import { useLeaveGuard, useNavGuard } from "../a11y";
import { linkKey } from "../a11y";
import { MoneyInput } from "../components/MoneyInput";
import { useEffect, useMemo, useRef, useState } from "react";
import { api, ApiError, errLines, errText } from "../api";
import { Icon } from "../components/Icons";
import { Modal } from "../components/Modal";
import { Picker, type PickItem } from "../components/Picker";
import { TabBar } from "../components/TabBar";
import { qtyShow, qtyToApi } from "../components/TradeForm";
import { askConfirm } from "../components/Ask";
import { dmy, fxConvert, minorParse, minorText, money, moneyZ, rateParse, rateText, uid } from "../format";
import { useApp, useLoad } from "../store";
import { OpeningInvoices } from "./CatalogMore";
import type { AssetView } from "./Assets";
import { OpeningWipScreen } from "./Production";
import { DeferredScreen } from "./Deferred";
import { bankText, missingBankAccs, sharedBankAccs, type BankLite } from "../bankOpening";
import type { Account, OpeningAffected, OpeningRemoved, OpeningResult, OpeningView, OpeningViewLine, StockItem, Warehouse } from "../types";

type TabId = "acc" | "bank" | "kh" | "ncc" | "other" | "fx" | "stock" | "inv" | "assets" | "wip" | "dt";
const TABS: { id: TabId; label: string }[] = [
  { id: "acc", label: "Tài khoản" },
  { id: "bank", label: "Tài khoản ngân hàng" },
  { id: "kh", label: "Công nợ khách hàng" },
  { id: "ncc", label: "Công nợ nhà cung cấp" },
  { id: "other", label: "Công nợ khác" },
  { id: "stock", label: "Tồn kho" },
  { id: "fx", label: "Ngoại tệ" },
  { id: "inv", label: "Công nợ theo hóa đơn" },
  { id: "assets", label: "TSCĐ, CCDC" },
  { id: "wip", label: "Dở dang theo đối tượng" },
  { id: "dt", label: "Doanh thu chưa thực hiện" },
];
const SEPARATE: TabId[] = ["stock", "inv", "assets", "wip", "dt"];

interface Line { k: string; tab?: TabId; acc: string; obj: string; debit: number; credit: number; cur: string; orig: string; rate: string;  auto?: Third }
type Third = "orig" | "rate" | "amt";
interface Cur { code: string; name: string; minor_units: number; active: boolean }

const isStale = (e: unknown) => e instanceof ApiError && e.code === "version_conflict";
const classOk = (code: string) => /^[1-4]/.test(code);
function tabOfAccount(a: Account | undefined, hasCur: boolean): TabId {
  switch (a?.object_kind) {
    case "customer": return "kh";
    case "supplier": return "ncc";
    case "employee":
    case "other": return "other";
  }
  if (hasCur) return "fx";
  return a?.code.startsWith("112") ? "bank" : "acc";
}
const owedSide = (a: Account | undefined): "debit" | "credit" =>
  a?.nature === "credit" || (a?.nature === "both" && a.code.startsWith("3")) ? "credit" : "debit";

export function fillThird<T extends { debit: number; credit: number; orig: string; rate: string; auto?: Third }>(l: T, edited: Third, minor: number, side: "debit" | "credit"): T {
  const has = { orig: !!l.orig.trim(), rate: !!l.rate.trim(), amt: !!(l.debit || l.credit) };
  const auto = l.auto === edited ? undefined : l.auto;
  const target = auto ?? (["amt", "rate", "orig"] as const).find((k) => k !== edited && !has[k]);
  if (!target) return { ...l, auto };
  const original = minorParse(l.orig, minor);
  const rate = Number(rateParse(l.rate));
  const amount = l.debit || l.credit;
  const col = l.credit ? "credit" : l.debit ? "debit" : side;
  if (target === "amt") {
    const v = original && rate > 0 ? fxConvert(original, minor, String(rate)) : 0;
    return v || auto ? { ...l, debit: col === "debit" ? v : 0, credit: col === "credit" ? v : 0, auto: target } : { ...l, auto };
  }
  if (target === "rate") {
    const v = original && amount ? rateText(String(Number((amount / (original / 10 ** minor)).toFixed(6)))) : "";
    return v || auto ? { ...l, rate: v, auto: target } : { ...l, auto };
  }
  const v = rate > 0 && amount ? minorText(Math.round((amount / rate) * 10 ** minor), minor) : "";
  return v || auto ? { ...l, orig: v, auto: target } : { ...l, auto };
}

const entered = (v: OpeningView) => v.lines.filter((l) => !l.balancing);
const stampOf = (v: OpeningView) => `${v.date}|${v.version ?? ""}|${v.entry_no ?? ""}`;

export function OpeningScreen() {
  const { leafAccounts, accByCode, objects, me } = useApp();
  const [tab, setTab] = useState<TabId>("acc");
  const [rev, setRev] = useState(0);
  const view = useLoad(() => api.get<OpeningView>("/opening"), [rev]);
  const curs = useLoad(() => api.get<Cur[]>("/currencies").catch(() => [] as Cur[]), []);
  const company = useLoad(() => api.get<{ foreign_enabled: boolean }>("/company").catch(() => ({ foreign_enabled: false })), []);
  const minor = useMemo(() => new Map((curs.data ?? []).map((c) => [c.code, c.minor_units])), [curs.data]);
  const objByCode = useMemo(() => new Map(objects.map((o) => [o.code, o])), [objects]);
  const [lines, setLines] = useState<Line[]>([]);
  const [dirty, setDirty] = useState(false);
  const [err, setErr] = useState("");
  const [msg, setMsg] = useState("");
  const [confirm, setConfirm] = useState<{ res: OpeningResult; body: object; clear: number } | null>(null);
  const [base, setBase] = useState<OpeningView | null>(null);
  const [newer, setNewer] = useState(false);
  const mine = useRef<number | null>(null);
  const at = useRef<TabId | null>(null);
  const [importing, setImporting] = useState(false);
  const canEdit = me.is_admin || me.grants.some((g) => g.function === "opening_balance" && (g.actions & 2) !== 0);
  useNavGuard(() => dirty && canEdit, "Số dư ban đầu đang nhập chưa ghi. Rời trang thì phần vừa nhập sẽ mất.");
  useLeaveGuard(dirty && canEdit);

  const digits = (cur: string) => minor.get(cur) ?? 2;
  const rowsOf = (v: OpeningView): Line[] => entered(v).map((l: OpeningViewLine) => ({
    k: uid(),
    acc: l.account_code,
    obj: l.object_code ?? "",
    debit: l.side === "debit" ? l.amount : 0,
    credit: l.side === "credit" ? l.amount : 0,
    cur: l.currency ?? "",
    orig: l.original != null ? minorText(l.original, digits(l.currency ?? "")) : "",
    rate: rateText(l.rate),
    auto: l.original != null && l.rate != null && fxConvert(l.original, digits(l.currency ?? ""), l.rate) === l.amount ? "amt" as const : undefined,
  }));
  const fill = (v: OpeningView) => { setLines(rowsOf(v)); setBase(v); setDirty(false); setNewer(false); };
  useEffect(() => {
    const v = view.data;
    if (!v || !curs.data) return;
    if (!base) {
      if (dirty) { setLines((ls) => [...rowsOf(v), ...ls]); setBase(v); } else fill(v);
    } else if (stampOf(v) === stampOf(base) || (dirty && mine.current !== null && mine.current === (v.entry_no ?? 0))) setBase(v);
    else if (dirty) setNewer(true);
    else fill(v);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [view.data, curs.data]);

  if (view.error && !base) {
    const old = /404|không tìm/i.test(view.error);
    return (
      <div className="listpage">
        <div className="alert warn">{old ? "Lõi VAB đang chạy chưa có màn hình số dư ban đầu (cần lõi lô 101d trở lên). Có thể nhập số dư đầu kỳ bằng tệp Excel trong VAB." : view.error}</div>
      </div>
    );
  }
  const v = view.data ?? base;
  const tabOf = (l: Line): TabId => l.tab ?? tabOfAccount(accByCode.get(l.acc), !!l.cur);
  const set = (k: string, p: Partial<Line>) => {
    const edited: Third | null = "orig" in p ? "orig" : "rate" in p ? "rate" : "debit" in p ? "amt" : null;
    setLines((ls) => ls.map((l) => {
      if (l.k !== k) return l;
      const next = { ...l, tab: tabOf(l), ...p };
      return next.cur && edited ? fillThird(next, edited, digits(next.cur), owedSide(accByCode.get(next.acc))) : next;
    }));
    setDirty(true);
  };
  const add = () => { setLines((ls) => [...ls, { k: uid(), tab, acc: "", obj: "", debit: 0, credit: 0, cur: "", orig: "", rate: "" }]); setDirty(true); };
  const del = (k: string) => { setLines((ls) => ls.filter((l) => l.k !== k)); setDirty(true); };
  const addAccs = (accs: string[]) => { if (!accs.length) return; setLines((ls) => [...ls, ...accs.map((acc) => ({ k: uid(), tab, acc, obj: "", debit: 0, credit: 0, cur: "", orig: "", rate: "" }))]); setDirty(true); };
  const totD = lines.reduce((s, l) => s + l.debit, 0);
  const totC = lines.reduce((s, l) => s + l.credit, 0);
  const reload = async () => {
    if (dirty && !(await askConfirm("Tải lại số dư đầu kỳ", "Lấy số vừa được ghi về lưới. Phần đang nhập chưa ghi trên màn hình này sẽ mất.", { ok: "Tải lại", danger: true }))) return;
    if (view.data) fill(view.data);
  };

  const build = () => {
    const out = [];
    for (const l of lines) {
      const n = lines.filter((x) => tabOf(x) === tabOf(l)).indexOf(l) + 1;
      at.current = tabOf(l);
      if (!l.acc && !l.debit && !l.credit) continue;
      const a = accByCode.get(l.acc);
      if (!a) throw new Error(`Dòng ${n}: chọn tài khoản.`);
      if (!classOk(a.code)) throw new Error(`Dòng ${n}: TK ${a.code} thuộc loại 5–9, không có số dư đầu kỳ.`);
      if (l.debit && l.credit) throw new Error(`Dòng ${n}: chỉ nhập Dư Nợ hoặc Dư Có.`);
      if (!l.debit && !l.credit) throw new Error(`Dòng ${n}: nhập số dư.`);
      if (a.object_kind && !l.obj) throw new Error(`Dòng ${n}: TK ${a.code} cần chọn đối tượng.`);
      const o = l.obj ? objByCode.get(l.obj) : undefined;
      if (l.obj && !o) throw new Error(`Dòng ${n}: không tìm thấy đối tượng ${l.obj}.`);
      let original: number | null = null;
      if (l.cur) {
        original = minorParse(l.orig, digits(l.cur));
        if (original === null) throw new Error(`Dòng ${n}: nhập số nguyên tệ.`);
        if (!l.rate.trim()) throw new Error(`Dòng ${n}: nhập tỷ giá.`);
      }
      out.push({
        account: a.id, side: l.debit ? "debit" : "credit", amount: l.debit || l.credit,
        object_id: o?.id ?? null, currency: l.cur || null, original, rate: l.cur ? rateParse(l.rate) : null,
      });
    }
    return out;
  };

  const save = async () => {
    setErr("");
    setMsg("");
    try {
      const out = build();
      const clear = out.length ? 0 : base ? entered(base).length : 0;
      const body = { lines: out, replace: clear ? "clear" : "all", ...(base?.version != null ? { expected_version: base.version } : {}) };
      const res = await api.post<OpeningResult>("/opening", { ...body, preview: true });
      setConfirm({ res, body, clear });
    } catch (e) {
      if (isStale(e)) view.reload();
      if (!(e instanceof ApiError) && at.current && at.current !== tab) setTab(at.current);
      setErr(errText(e));
    }
  };

  return (
    <div className="listpage">
      <div className="toolbar">
        <div className="tlabel">Ngày số dư: <b>{v ? dmy(v.date) : ""}</b>{v?.entry_no ? <span className="muted"> · bút toán số {v.entry_no}</span> : null}</div>
        <div className="spacer" />
        {canEdit && !SEPARATE.includes(tab) && <button className="btn ghost" onClick={() => setImporting(true)}>Nhập từ Excel</button>}
        <Act note={dirty ? <>Có số dư chưa ghi: tổng dư Nợ <b>{moneyZ(totD)}</b>, dư Có <b>{moneyZ(totC)}</b></> : "Số dư đang hiện đã được ghi"}>{canEdit && (!SEPARATE.includes(tab) || dirty) && <button className="btn primary" disabled={!dirty} onClick={() => void save()}>Ghi số dư</button>}</Act>
      </div>
      {v?.has_postings && <div className="alert warn">Sổ đã có chứng từ phát sinh. Sửa số dư đầu kỳ lúc này cần nêu lý do và quyền sửa số dư ban đầu.</div>}
      {newer && <div className="alert warn" role="status">Số dư đầu vừa được người khác ghi, hoặc ghi từ cửa sổ khác, tệp Excel. Phần đang nhập ở đây vẫn giữ nguyên nhưng chưa ghi đè được. <button className="btn small" onClick={() => void reload()}>Tải lại</button></div>}
      {view.error && <div className="alert err">Chưa tải lại được số dư đã ghi: {view.error}</div>}
      {err && <div className="alert err">{err}</div>}
      {msg && <div className="alert ok">{msg}</div>}
      {totD !== totC && <div className="alert warn">Số dư đầu kỳ chưa cân: tổng {totD > totC ? "Nợ" : "Có"} lớn hơn tổng {totD > totC ? "Có" : "Nợ"} {moneyZ(Math.abs(totD - totC))}. Vẫn ghi được; phần lệch nằm ở một dòng chờ xử lý và chưa khóa được sổ năm cho tới khi cân.</div>}
      <div className="opsum">
        <span>Tổng Dư Nợ <b>{moneyZ(totD)}</b></span>
        <span>Tổng Dư Có <b>{moneyZ(totC)}</b></span>
        <span className={totD === totC ? "okc" : "errc"}>Chênh lệch <b>{moneyZ(totD - totC)}</b></span>
        {dirty && <span className="muted">Có thay đổi chưa ghi</span>}
      </div>
      <TabBar tabs={TABS} value={tab} onChange={(t) => setTab(t as TabId)} />
      {tab === "stock" && <StockOpening view={v} canEdit={canEdit} onChanged={() => setRev((r) => r + 1)} />}
      {tab === "inv" && <OpeningInvoices view={v} canEdit={canEdit} />}
      {tab === "assets" && <AssetsOpening date={v?.date ?? ""} />}
      {tab === "wip" && <OpeningWipScreen canEdit={canEdit} />}
      {tab === "dt" && <DeferredScreen withRuns={false} asOf={v?.date || undefined} />}
      {!SEPARATE.includes(tab) && <LineGrid tab={tab} lines={lines.filter((l) => tabOf(l) === tab)} accounts={leafAccounts} set={set} del={del} add={add} addAccs={addAccs} canEdit={canEdit} curs={curs.data ?? []} fxOn={!!company.data?.foreign_enabled} />}
      {v && v.checks.length > 0 && <Checks view={v} />}
      {confirm && (
        <ConfirmSave res={confirm.res} clear={confirm.clear} hasPostings={!!v?.has_postings} onClose={() => setConfirm(null)} onOk={async (reason) => {
          try {
            mine.current = (await api.post<OpeningResult>("/opening", { ...confirm.body, reason: reason || null, preview: false })).entry_no;
          } catch (e) {
            if (!isStale(e)) throw e;
            setConfirm(null);
            setErr(errText(e));
            view.reload();
            return;
          }
          setConfirm(null);
          setDirty(false);
          setMsg(confirm.clear ? "Đã xóa toàn bộ số dư đầu kỳ." : "Đã ghi số dư đầu kỳ.");
          setRev((r) => r + 1);
        }} />
      )}
      {importing && <ImportOpening hasPostings={!!v?.has_postings} onClose={() => setImporting(false)} onDone={() => { setImporting(false); setMsg("Đã nhập số dư đầu kỳ từ tệp Excel."); setRev((r) => r + 1); }} />}
    </div>
  );
}

function LineGrid({ tab, lines, accounts, set, del, add, addAccs, canEdit, curs, fxOn }: {
  tab: TabId; lines: Line[]; accounts: Account[]; set: (k: string, p: Partial<Line>) => void; del: (k: string) => void; add: () => void; addAccs: (accs: string[]) => void; canEdit: boolean; curs: Cur[]; fxOn: boolean;
}) {
  const { objects, accByCode } = useApp();
  const isBank = tab === "bank";
  const bankList = useLoad(() => (isBank ? api.get<BankLite[]>("/bank-accounts").catch(() => [] as BankLite[]) : Promise.resolve([] as BankLite[])), [isBank]);
  const banks = bankList.data ?? [];
  const missing = isBank ? missingBankAccs(lines.map((l) => l.acc), banks) : [];
  const shared = isBank ? sharedBankAccs(banks) : [];
  const accPick: PickItem[] = useMemo(() => accounts
    .filter((a) => classOk(a.code))
    .filter((a) => (tab === "fx" ? a.track_fx && tabOfAccount(a, true) === "fx" : tab === tabOfAccount(a, false)))
    .map((a) => ({ value: a.code, code: a.code, name: a.name })), [accounts, tab]);
  const curPick = curs.filter((c) => c.active && c.code !== "VND");
  const objPick = (acc: string): PickItem[] => {
    const kind = accByCode.get(acc)?.object_kind;
    return objects
      .filter((o) => o.active && (!kind || kind === "other" || o.kind === kind || o.roles?.some((r) => r.role === kind && r.active)))
      .map((o) => ({ value: o.code, code: o.code, name: o.name }));
  };
  const debt = tab === "kh" || tab === "ncc" || tab === "other";
  const withObj = debt || tab === "fx";
  const withFx = tab === "fx" || (debt && (fxOn || lines.some((l) => l.cur)));
  const advance = (l: Line) => {
    const a = accByCode.get(l.acc);
    return debt && a?.nature === "both" && !!(owedSide(a) === "debit" ? l.credit : l.debit);
  };
  const lead = withObj ? (withFx ? 6 : 3) : isBank ? 3 : 2;
  const d = lines.reduce((s, l) => s + l.debit, 0);
  const c = lines.reduce((s, l) => s + l.credit, 0);
  return (
    <div className="gridwrap">
      <table className="grid edit">
        <thead>
          <tr>
            <th className="u-w-36">#</th>
            <th className="u-w-120">Tài khoản</th>
            <th>Tên tài khoản</th>
            {isBank && <th>Tài khoản ngân hàng</th>}
            {withObj && <th className="u-w-150">Đối tượng</th>}
            {withFx && <><th className="u-w-80">Loại tiền</th><th className="u-w-120 u-ta-right">Nguyên tệ</th><th className="u-w-100 u-ta-right">Tỷ giá</th></>}
            <th className="u-w-140 u-ta-right">Dư Nợ</th>
            <th className="u-w-140 u-ta-right">Dư Có</th>
            <th className="u-w-36" />
          </tr>
        </thead>
        <tbody>
          {lines.map((l, i) => (
            <tr key={l.k}>
              <td className="center muted">{i + 1}</td>
              <td>{canEdit ? <Picker items={accPick} value={l.acc} onChange={(x) => set(l.k, { acc: x, obj: "" })} placeholder="TK" /> : l.acc}</td>
              <td className="muted">{accByCode.get(l.acc)?.name ?? ""}{advance(l) ? <span className="badge">Ứng trước</span> : null}</td>
              {isBank && <td className="muted">{bankText(l.acc, banks) || (l.acc ? "Chưa gắn tài khoản ngân hàng nào" : "")}</td>}
              {withObj && <td>{canEdit ? <Picker items={objPick(l.acc)} value={l.obj} onChange={(x) => set(l.k, { obj: x })} placeholder="Mã đối tượng" /> : l.obj}</td>}
              {withFx && (
                <>
                  <td>
                    <select aria-label="Loại tiền" value={l.cur} disabled={!canEdit || (!l.cur && accByCode.get(l.acc)?.track_fx === false)} onChange={(e) => set(l.k, e.target.value ? { cur: e.target.value } : { cur: "", orig: "", rate: "", auto: undefined })}>
                      <option value="">{debt ? "VND" : ""}</option>
                      {curPick.map((x) => <option key={x.code} value={x.code}>{x.code}</option>)}
                    </select>
                  </td>
                  <td><input className="num" aria-label="Nguyên tệ" value={l.orig} disabled={!canEdit || !l.cur} onChange={(e) => set(l.k, { orig: e.target.value })} placeholder={l.cur ? "1.250,50" : ""} /></td>
                  <td><input className="num" aria-label="Tỷ giá" value={l.rate} disabled={!canEdit || !l.cur} onChange={(e) => set(l.k, { rate: e.target.value })} placeholder={l.cur ? "25.400" : ""} /></td>
                </>
              )}
              <td><MoneyInput className="num" value={l.debit} disabled={!canEdit} onValue={(v) => set(l.k, { debit: v, credit: 0 })} /></td>
              <td><MoneyInput className="num" value={l.credit} disabled={!canEdit} onValue={(v) => set(l.k, { credit: v, debit: 0 })} /></td>
              <td className="center">{canEdit && <button className="iconbtn small" aria-label="Xóa dòng" title="Xóa dòng" onClick={() => del(l.k)}><Icon name="trash" size={14} /></button>}</td>
            </tr>
          ))}
          {lines.length === 0 && <tr className="emptyrow"><td colSpan={withObj ? (withFx ? 10 : 7) : isBank ? 7 : 6}>Chưa có số dư ở nhóm này.</td></tr>}
        </tbody>
        <tfoot>
          <tr>
            <td />
            <td colSpan={lead}>Tổng {TABS.find((t) => t.id === tab)?.label.toLowerCase()} ({lines.length} dòng)</td>
            <td className="u-ta-right">{moneyZ(d)}</td>
            <td className="u-ta-right">{moneyZ(c)}</td>
            <td />
          </tr>
        </tfoot>
      </table>
      {canEdit && <div className="gridactions"><button className="btn ghost" onClick={add}><Icon name="plus" size={14} /> Thêm dòng</button>
        {isBank && missing.length > 0 && <button className="btn ghost" onClick={() => addAccs(missing)}><Icon name="plus" size={14} /> Thêm dòng cho {missing.length} tài khoản ngân hàng chưa có số dư</button>}</div>}
      {isBank && <p className="muted small">Mỗi tài khoản ngân hàng trong danh mục Tài khoản ngân hàng gắn với một TK 112x riêng (mở TK con 11211, 11212… khi cần) để nhập số dư và theo dõi sổ tiền gửi theo từng tài khoản.</p>}
      {shared.length > 0 && <div className="alert warn">TK {shared.join(", ")} đang gắn với nhiều tài khoản ngân hàng nên số dư không tách được theo từng tài khoản. Mở TK con cho từng tài khoản ngân hàng ở Danh mục, Tài khoản ngân hàng.</div>}
      {withFx && <p className="muted small">Nhập hai trong ba số (nguyên tệ, tỷ giá, số đồng) thì màn hình điền số còn lại. Số đồng khác nguyên tệ nhân tỷ giá quá mức cho phép thì VAB không ghi; lệch ít hơn thì ghi kèm cảnh báo.</p>}
    </div>
  );
}

function Checks({ view }: { view: OpeningView }) {
  const bad = view.checks.filter((c) => c.difference !== 0);
  return (
    <div className="panel u-mt-12">
      <div className="panelhead">Đối chiếu số dư đã ghi {bad.length ? <span className="errc">· {bad.length} chỗ lệch</span> : <span className="okc">· khớp</span>}</div>
      <table className="grid">
        <thead><tr><th>Nội dung</th><th className="u-w-140 u-ta-right">Theo chi tiết</th><th className="u-w-140 u-ta-right">Theo tài khoản</th><th className="u-w-130 u-ta-right">Chênh lệch</th></tr></thead>
        <tbody>
          {view.checks.map((c) => (
            <tr key={c.key} className={c.difference ? "warnrow" : ""}>
              <td>{c.label}</td>
              <td className="u-ta-right">{moneyZ(c.left)}</td>
              <td className="u-ta-right">{moneyZ(c.right)}</td>
              <td className="u-ta-right">{c.difference ? <b className="errc">{moneyZ(c.difference)}</b> : "0"}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

const LIMIT = 20;
function ResultSummary({ r }: { r: OpeningResult | OpeningImported }) {
  const removed = r.removed ?? [];
  const affected = r.affected ?? [];
  return (
    <>
      <div className="form2">
        <label>Cách ghi</label><div>{r.replace === "clear" ? "Xóa toàn bộ số dư đầu kỳ" : r.replace === "objects" ? "Chỉ thay đúng tài khoản, đối tượng, loại tiền có trong dữ liệu mới, giữ số dư khác" : r.replace === "accounts" ? "Chỉ thay các tài khoản có trong dữ liệu mới, giữ số dư các tài khoản khác" : "Thay toàn bộ số dư đầu kỳ"}</div>
        <label>Số dòng</label><div>{r.replaced_lines} dòng cũ bị thay{r.kept_lines ? `, giữ ${r.kept_lines} dòng cũ` : ""}{"new_lines" in r ? `, ${r.new_lines} dòng mới` : ""}</div>
        <label>Tổng Dư Nợ</label><div>{moneyZ(r.old_debit)} → <b>{moneyZ(r.new_debit)}</b></div>
        <label>Tổng Dư Có</label><div>{moneyZ(r.old_credit)} → <b>{moneyZ(r.new_credit)}</b></div>
        {r.difference !== 0 && <><label>Chênh lệch</label><div className="errc">{moneyZ(Math.abs(r.difference))}, bên {r.difference > 0 ? "Nợ" : "Có"} lớn hơn (tạm ghi vào {"difference_account" in r && r.difference_account ? `TK ${r.difference_account}` : "TK chờ xử lý"} tới khi cân)</div></>}
      </div>
      {r.warnings.length > 0 && <div className="alert warn">{r.warnings.map((w) => <div key={w}>{w}</div>)}</div>}
      {removed.length > 0 && (
        <div className="alert warn" role="status">
          <b>{removed.length} dòng số dư của đối tượng sẽ mất:</b>
          {removed.slice(0, LIMIT).map((x, i) => <div key={i}>TK {x.account_code}, {x.object_code} {x.object_name}: dư {x.side === "debit" ? "Nợ" : "Có"} {moneyZ(x.amount)}{x.currency ? ` (${minorText(x.original, x.currency === "JPY" ? 0 : 2)} ${x.currency})` : ""}</div>)}
          {removed.length > LIMIT && <div>… và {removed.length - LIMIT} dòng khác.</div>}
        </div>
      )}
      {affected.length > 0 && (
        <div className="alert warn" role="status">
          <b>{affected.length} chứng từ đã tính theo số dư đầu cũ:</b>
          {affected.slice(0, LIMIT).map((x) => <div key={`${x.voucher_no} ${x.date}`}>{x.voucher_no} ngày {dmy(x.date)}, {x.currency}{x.fx_difference ? `: đã ghi ${x.fx_difference > 0 ? "lãi" : "lỗ"} tỷ giá ${moneyZ(Math.abs(x.fx_difference))}` : ""}</div>)}
          {affected.length > LIMIT && <div>… và {affected.length - LIMIT} chứng từ khác.</div>}
        </div>
      )}
    </>
  );
}

function ConfirmSave({ res, clear, hasPostings, onClose, onOk }: { res: OpeningResult;  clear: number; hasPostings: boolean; onClose: () => void; onOk: (reason: string) => Promise<void> }) {
  const [reason, setReason] = useState("");
  const [err, setErr] = useState("");
  const [busy, setBusy] = useState(false);
  const go = async () => {
    if (hasPostings && !reason.trim()) { setErr("Sổ đã có phát sinh: cần nhập lý do sửa số dư đầu kỳ."); return; }
    setBusy(true);
    setErr("");
    try { await onOk(reason.trim()); } catch (e) { setErr(errText(e)); setBusy(false); }
  };
  return (
    <Modal title={clear ? "Xóa toàn bộ số dư đầu kỳ" : "Ghi số dư đầu kỳ: thay toàn bộ"} onClose={onClose} footer={<><button className="btn ghost" onClick={onClose}>Thôi</button><button className="btn danger" disabled={busy} onClick={() => void go()}>{clear ? `Xóa ${clear} dòng` : "Thay toàn bộ số dư"}</button></>}>
      <p className="u-mt-0">{clear ? `Lưới không còn dòng nào: ${clear} dòng số dư đầu kỳ đang có sẽ bị xóa hết. VAB lập bút toán đảo cho bút toán số dư cũ.` : "Số dư đầu kỳ đang ghi sẽ được thay bằng toàn bộ các dòng trên màn hình. VAB lập bút toán đảo cho bút toán số dư cũ và ghi bút toán mới."}</p>
      <ResultSummary r={res} />
      {hasPostings && (
        <div className="frow"><label>Lý do (*)</label><input className="grow" value={reason} maxLength={200} onChange={(e) => setReason(e.target.value)} placeholder="Ví dụ: điều chỉnh theo biên bản đối chiếu công nợ" /></div>
      )}
      {err && <div className="alert err">{err}</div>}
    </Modal>
  );
}

interface OpeningImported { removed?: OpeningRemoved[]; affected?: OpeningAffected[]; imported: number; entry_no: number; difference: number; warnings: string[]; preview: boolean; replace: string; replaced_lines: number; kept_lines: number; old_debit: number; old_credit: number; new_debit: number; new_credit: number }

function ImportOpening({ hasPostings, onClose, onDone }: { hasPostings: boolean; onClose: () => void; onDone: () => void }) {
  const [file, setFile] = useState<File | null>(null);
  const [scope, setScope] = useState<"objects" | "accounts" | "all">("objects");
  const [reason, setReason] = useState("");
  const [prev, setPrev] = useState<OpeningImported | null>(null);
  const [err, setErr] = useState("");
  const [busy, setBusy] = useState(false);
  const run = async (preview: boolean) => {
    if (!file) { setErr("Chọn tệp Excel."); return; }
    if (!preview && hasPostings && !reason.trim()) { setErr("Sổ đã có phát sinh: cần nhập lý do."); return; }
    setBusy(true);
    setErr("");
    try {
      const r = await api.upload<OpeningImported>("/import/opening", file, { replace: scope, preview: preview ? 1 : undefined, reason: reason.trim() || undefined });
      if (preview) setPrev(r); else onDone();
    } catch (e) {
      setPrev(null);
      setErr(errLines(e));
    } finally {
      setBusy(false);
    }
  };
  const template = async () => {
    try { await api.download("/import/template/opening", "mau-so-du-dau-ky.xlsx"); } catch (e) { setErr(errText(e)); }
  };
  return (
    <Modal title="Nhập số dư đầu kỳ từ Excel" wide onClose={onClose} footer={<>
      <button className="btn ghost" onClick={onClose}>Đóng</button>
      <button className="btn" disabled={busy || !file} onClick={() => void run(true)}>Kiểm tra tệp</button>
      <button className="btn primary" data-nosave="" disabled={busy || !prev} onClick={() => void run(false)}>Ghi số dư</button>
    </>}>
      <div className="form2">
        <label>Tệp Excel</label>
        <div><input type="file" accept=".xlsx" onChange={(e) => { setFile(e.target.files?.[0] ?? null); setPrev(null); }} /> <a className="link" role="button" tabIndex={0} onKeyDown={linkKey} onClick={() => void template()}>Tải tệp mẫu</a></div>
        <label>Cách ghi</label>
        <div>
          <label className="radio"><input type="radio" checked={scope === "objects"} onChange={() => { setScope("objects"); setPrev(null); }} /> Thay đúng dòng trong tệp: chỉ thay theo tài khoản, đối tượng, loại tiền; giữ số dư khác</label><br />
          <label className="radio"><input type="radio" checked={scope === "accounts"} onChange={() => { setScope("accounts"); setPrev(null); }} /> Thay phần này: chỉ các tài khoản có trong tệp, giữ số dư các tài khoản khác</label><br />
          <label className="radio"><input type="radio" checked={scope === "all"} onChange={() => { setScope("all"); setPrev(null); }} /> Thay tất cả: xóa mọi số dư đầu kỳ đang có, chỉ giữ số trong tệp</label>
        </div>
        {hasPostings && <><label>Lý do (*)</label><input value={reason} maxLength={200} onChange={(e) => setReason(e.target.value)} placeholder="Sổ đã có phát sinh nên cần lý do" /></>}
      </div>
      <p className="muted small">Cột nguyên tệ ghi theo đơn vị tiền (ví dụ 1250,50 USD). Lõi VAB kiểm tra cả tệp trước khi ghi; lỗi báo theo từng dòng.</p>
      {err && <div className="alert err u-ws-pre-wrap">{err}</div>}
      {prev && <><div className="alert ok">Tệp hợp lệ: {prev.imported} dòng. Kiểm tra lại số tổng rồi bấm Ghi số dư.</div><ResultSummary r={prev} /></>}
    </Modal>
  );
}

function StockOpening({ view, canEdit, onChanged }: { view: OpeningView | null; canEdit: boolean; onChanged: () => void }) {
  const { bump } = useApp();
  const cat = useLoad(() => Promise.all([api.get<StockItem[]>("/stock/items"), api.get<Warehouse[]>("/stock/warehouses")]), []);
  const items = (cat.data?.[0] ?? []).filter((i) => i.active);
  const whs = (cat.data?.[1] ?? []).filter((w) => w.active);
  const [f, setF] = useState({ item: "", wh: "", qty: "", amount: 0 });
  const [err, setErr] = useState("");
  const rows = view?.stock ?? [];
  const totA = rows.reduce((s, r) => s + r.amount, 0);
  const addOne = async (replace: boolean) => {
    if (!view) return;
    await api.post("/stock/opening", { item: f.item, warehouse: f.wh || whs[0]?.code, date: view.date, qty: qtyToApi(f.qty), amount: f.amount, memo: "Tồn kho đầu kỳ", replace });
  };
  const add = async () => {
    setErr("");
    if (!f.item || !(f.wh || whs[0])) { setErr("Chọn mặt hàng và kho."); return; }
    if (!(Number(qtyToApi(f.qty)) > 0)) { setErr("Số lượng phải lớn hơn 0."); return; }
    try {
      try {
        await addOne(false);
      } catch (e) {
        if (!(e instanceof ApiError && e.code === "stock_opening_exists")) throw e;
        if (!(await askConfirm("Ghi đè tồn đầu kỳ", `${e.message} Ghi đè bằng số mới?`, { ok: "Ghi đè" }))) return;
        await addOne(true);
      }
      setF({ item: "", wh: f.wh, qty: "", amount: 0 });
      bump();
      onChanged();
    } catch (e) {
      setErr(errText(e));
    }
  };
  const remove = async (id: number, label: string) => {
    setErr("");
    if (!(await askConfirm("Hủy dòng tồn đầu kỳ", `Hủy tồn đầu kỳ của ${label}?`, { ok: "Hủy dòng", danger: true }))) return;
    try { await api.del(`/stock/opening/${id}`); bump(); onChanged(); } catch (e) { setErr(errText(e)); }
  };
  const itemPick = items.map((i) => ({ value: i.code, code: i.code, name: i.name, hint: i.unit }));
  const whPick = whs.map((w) => ({ value: w.code, code: w.code, name: w.name }));
  return (
    <div className="gridwrap">
      {err && <div className="alert err">{err}</div>}
      <table className="grid">
        <thead><tr><th className="u-w-80">Kho</th><th className="u-w-110">Mã hàng</th><th>Tên hàng</th><th className="u-w-80">TK kho</th><th className="u-w-100 u-ta-right">Số lượng</th><th className="u-w-140 u-ta-right">Giá trị</th><th className="u-w-36" /></tr></thead>
        <tbody>
          {rows.map((r) => (
            <tr key={r.move_id}>
              <td>{r.warehouse_code}</td><td>{r.item_code}</td><td>{r.item_name}{r.lot ? <span className="muted small"> · lô {r.lot}</span> : null}</td><td>{r.account_code}</td>
              <td className="u-ta-right">{qtyShow(r.qty)}</td><td className="u-ta-right">{money(r.amount)}</td>
              <td className="center">{canEdit && <button className="iconbtn small" aria-label="Hủy dòng tồn đầu kỳ" title="Hủy dòng tồn đầu kỳ" onClick={() => void remove(r.move_id, `${r.item_code} ở kho ${r.warehouse_code}`)}><Icon name="trash" size={14} /></button>}</td>
            </tr>
          ))}
          {rows.length === 0 && <tr className="emptyrow"><td colSpan={7}>Chưa có tồn kho đầu kỳ.</td></tr>}
          {canEdit && (
            <tr>
              <td><Picker items={whPick} value={f.wh || whs[0]?.code || ""} onChange={(x) => setF({ ...f, wh: x })} /></td>
              <td colSpan={2}><Picker items={itemPick} value={f.item} onChange={(x) => setF({ ...f, item: x })} placeholder="Mã hàng" /></td>
              <td />
              <td><input className="num" value={f.qty} onChange={(e) => setF({ ...f, qty: e.target.value })} placeholder="SL" /></td>
              <td><MoneyInput className="num" value={f.amount} onValue={(n) => setF({ ...f, amount: n })} placeholder="Giá trị" /></td>
              <td className="center"><button className="iconbtn small" aria-label="Thêm" title="Thêm" onClick={() => void add()}><Icon name="plus" size={14} /></button></td>
            </tr>
          )}
        </tbody>
        <tfoot><tr><td colSpan={5}>Tổng tồn kho đầu kỳ ({rows.length} dòng)</td><td className="u-ta-right">{moneyZ(totA)}</td><td /></tr></tfoot>
      </table>
      <p className="muted small">Tồn kho đầu kỳ chỉ ghi số lượng và giá trị của kho; số dư TK 152, 153, 155, 156 nhập ở thẻ Tài khoản. Phần Đối chiếu bên dưới so hai số này. Chỉ hủy được dòng chưa có phiếu nhập, xuất nào sau đó.</p>
    </div>
  );
}

function AssetsOpening({ date }: { date: string }) {
  const { accByCode } = useApp();
  const list = useLoad(() => api.get<AssetView[]>("/assets"), []);
  const rows = (list.data ?? []).filter((a) => !date || a.in_service <= date);
  const sum = (k: "fixed" | "prepaid", f: (a: AssetView) => number) => rows.filter((a) => a.kind === k).reduce((x, a) => x + f(a), 0);
  const line = (k: "fixed" | "prepaid") => ({ cost: sum(k, (a) => a.cost), before: sum(k, (a) => a.depreciated_before), left: sum(k, (a) => a.cost - a.depreciated_before) });
  const fx = line("fixed");
  const pp = line("prepaid");
  return (
    <div className="listpage">
      <p className="muted small">Khai báo tài sản cố định và công cụ dụng cụ có trước ngày bắt đầu hạch toán ở phân hệ Tài sản, nút Ghi tăng: nhập nguyên giá, ngày bắt đầu sử dụng và số đã khấu hao (đã phân bổ) trước khi dùng VAB. Số dư TK 211, 214, 242 nhập ở tab Tài khoản; bảng dưới giúp đối chiếu hai nơi.</p>
      {list.error && <div className="alert err">{list.error}</div>}
      <div className="gridwrap">
        <table className="grid">
          <thead><tr><th>Loại</th><th className="num">Số tài sản</th><th className="num">Nguyên giá</th><th className="num">Đã khấu hao, phân bổ trước</th><th className="num">Giá trị còn lại</th></tr></thead>
          <tbody>
            <tr><td>Tài sản cố định</td><td className="num">{rows.filter((a) => a.kind === "fixed").length}</td><td className="num">{moneyZ(fx.cost)}</td><td className="num">{moneyZ(fx.before)}</td><td className="num">{moneyZ(fx.left)}</td></tr>
            <tr><td>Công cụ dụng cụ, chi phí trả trước</td><td className="num">{rows.filter((a) => a.kind === "prepaid").length}</td><td className="num">{moneyZ(pp.cost)}</td><td className="num">{moneyZ(pp.before)}</td><td className="num">{moneyZ(pp.left)}</td></tr>
          </tbody>
        </table>
      </div>
      <div className="panel">
        <div className="panelhead">Chi tiết ({rows.length})</div>
        <table className="grid">
          <thead><tr><th>Mã</th><th>Tên</th><th>TK</th><th>Ngày sử dụng</th><th className="num">Nguyên giá</th><th className="num">Đã khấu hao trước</th></tr></thead>
          <tbody>
            {rows.map((a) => <tr key={a.id}><td>{a.code}</td><td>{a.name}</td><td title={accByCode.get(a.cost_account)?.name}>{a.cost_account}</td><td>{dmy(a.in_service)}</td><td className="num">{moneyZ(a.cost)}</td><td className="num">{money(a.depreciated_before)}</td></tr>)}
            {rows.length === 0 && <tr><td colSpan={6} className="muted">Chưa có tài sản nào bắt đầu dùng trước ngày bắt đầu hạch toán.</td></tr>}
          </tbody>
        </table>
      </div>
    </div>
  );
}
