import { useMemo, useState, type ReactNode } from "react";
import { linkKey } from "../a11y";
import { api, ApiError, errText } from "../api";
import { DataTable, type Col } from "../components/DataTable";
import { DateInput } from "../components/DateInput";
import { Icon } from "../components/Icons";
import { RefreshButton } from "../components/Refresh";
import { askConfirm } from "../components/Ask";
import { dmy } from "../format";
import { REGIME_NAMES } from "../regime";
import { useApp, useLoad } from "../store";
import { modern } from "../skin";
import { findSettings, LOCK_LABEL, SETTING_ALIASES, SETTING_GROUPS, SETTING_META, settingMeta, type LockLevel, type SettingMeta } from "../places";
import type { AccObject } from "../types";
import { RolesView, UsersView } from "./Admin";
import { has, modeText, noRight, RIGHT } from "./fxreval/model";
import { CompanyInfoView, NumberRulesView } from "./CatalogMore";
import { ReportSignersView } from "./Ledgers";
import { AuditView, ChangePasswordForm, ImportCenter, IntegrityView, PoliciesView, ReviewItemsView } from "./SystemTools";
import { PayrollSettingView } from "./Payroll";
import { ParamsScreen } from "./PayrollMore";
import { GdtAccountPanel, GdtSettingsForm } from "./gdtTools";

interface CompanyLite { name: string; tax_code: string; address: string; regime: string; fy_start_month: number; books_start_date: string; functional_currency: string; foreign_enabled: boolean; vat_method: string; vat_period: string; extra?: Record<string, string> }
interface VatPeriodView { initial: string; books_start_date: string; current: string; history: { effective_from: string; period: string; reason: string; changed_by: string; changed_at: string }[] }

export const VAT_METHOD: Record<string, string> = { deduction: "Khấu trừ", direct: "Trực tiếp trên doanh thu", direct_revenue: "Trực tiếp trên doanh thu" };
export const VAT_PERIOD: Record<string, string> = { month: "Tháng", quarter: "Quý" };

const go = (id: string) => { location.hash = `/system/${id}`; };

export function LockBadge({ level, reason }: { level?: LockLevel; reason?: string }) {
  if (!level) return null;
  return <span className={"lockbadge " + level} title={reason ?? LOCK_LABEL[level]}>{level === "locked" && <Icon name="lock" size={12} />} {LOCK_LABEL[level]}</span>;
}

export function SettingRow({ name, effect, value, lock, reason, history, children }: { name: string; effect: string; value: ReactNode; lock: LockLevel; reason?: string; history?: string; children?: ReactNode }) {
  return (
    <div className="setrow">
      <div className="setname"><b>{name}</b><div className="muted small">{effect}</div></div>
      <div className="setvalue">{value}{children}</div>
      <div className="setlock"><LockBadge level={lock} reason={reason} />{reason && <div className="muted small">{reason}</div>}{history && <div className="muted small">{history}</div>}</div>
    </div>
  );
}

function RegimeView() {
  const c = useLoad(() => api.get<CompanyLite>("/company"), []);
  const v = c.data;
  const why = "Đã dùng để ghi sổ. Muốn đổi thì tạo dữ liệu kế toán mới và chuyển số dư.";
  return (
    <div className="listpage setlist">
      {c.error && <div className="alert err">{c.error}</div>}
      {v && <>
        <SettingRow name="Chế độ kế toán" effect="Hệ thống tài khoản, mẫu báo cáo tài chính" value={REGIME_NAMES[v.regime] ?? v.regime} lock="locked" reason={why} />
        <SettingRow name="Năm tài chính" effect="Kỳ của báo cáo năm, kết chuyển cuối năm" value={`Bắt đầu tháng ${v.fy_start_month}`} lock="locked" reason={why} />
        <SettingRow name="Ngày bắt đầu ghi sổ" effect="Số dư ban đầu tính đến ngày này" value={dmy(v.books_start_date)} lock="locked" reason={why} />
      </>}
    </div>
  );
}

export function VatSettingsView() {
  const { me } = useApp();
  const c = useLoad(() => api.get<CompanyLite>("/company"), []);
  const vp = useLoad(() => api.get<VatPeriodView>("/settings/vat-period").catch((e) => { if (e instanceof ApiError && e.status === 404) return null; throw e; }), []);
  const [f, setF] = useState({ period: "", from: "", reason: "" });
  const [msg, setMsg] = useState<{ ok: boolean; t: string } | null>(null);
  const [busy, setBusy] = useState(false);
  const canEdit = me.is_admin || (me.grants ?? []).some((g) => g.function === "settings" && (g.actions & 4) !== 0);
  const v = vp.data;
  const current = v?.current ?? c.data?.vat_period ?? "";
  const target = f.period || (current === "month" ? "quarter" : "month");
  const save = async () => {
    if (!f.from) return setMsg({ ok: false, t: "Chọn ngày áp dụng." });
    if (!(await askConfirm("Đổi kỳ kê khai GTGT", `Kê khai theo ${VAT_PERIOD[target].toLowerCase()} từ ngày ${dmy(f.from)}. Tờ khai đã lập không đổi. Mốc đã cất không sửa, không xóa được.`, { ok: "Đổi kỳ kê khai" }))) return;
    setBusy(true); setMsg(null);
    try { await api.post("/settings/vat-period", { period: target, effective_from: f.from, reason: f.reason.trim() }); setF({ period: "", from: "", reason: "" }); vp.reload(); c.reload(); setMsg({ ok: true, t: "Đã cất mốc đổi kỳ kê khai." }); }
    catch (e) { setMsg({ ok: false, t: errText(e) }); } finally { setBusy(false); }
  };
  const cols: Col<VatPeriodView["history"][number]>[] = [
    { key: "d", title: "Áp dụng từ", width: 110, render: (r) => dmy(r.effective_from) },
    { key: "p", title: "Kỳ kê khai", width: 100, render: (r) => VAT_PERIOD[r.period] ?? r.period },
    { key: "r", title: "Lý do", render: (r) => r.reason },
    { key: "u", title: "Người đổi", width: 170, render: (r) => `${r.changed_by}, ${dmy(r.changed_at.slice(0, 10))}` },
  ];
  return (
    <div className="listpage setlist">
      {(c.error || vp.error) && <div className="alert err">{c.error || vp.error}</div>}
      {msg && <div className={`alert ${msg.ok ? "ok" : "err"}`}>{msg.t}</div>}
      {c.data && <SettingRow name="Phương pháp tính thuế GTGT" effect="Cách lập tờ khai, hạch toán thuế đầu vào" value={VAT_METHOD[c.data.vat_method] ?? c.data.vat_method} lock="locked" reason="Đã dùng để ghi sổ; đổi phương pháp cần tạo dữ liệu mới." />}
      <SettingRow name="Kỳ kê khai GTGT" effect="Tháng hay quý khi lập tờ khai, nhắc hạn nộp" value={current ? `${VAT_PERIOD[current] ?? current}${v ? ` (ban đầu: ${VAT_PERIOD[v.initial] ?? v.initial} từ ${dmy(v.books_start_date)})` : ""}` : ""} lock="dated"
        reason="Đổi từ một ngày áp dụng; tờ khai các kỳ trước không đổi." history={v?.history.length ? `Đổi lần gần nhất: ${v.history[v.history.length - 1].changed_by}, ${dmy(v.history[v.history.length - 1].changed_at.slice(0, 10))}` : "Chưa đổi lần nào."} />
      {vp.data === null && !vp.loading && <div className="alert warn">Lõi VAB đang chạy chưa có chức năng đổi kỳ kê khai theo mốc (cần bản lõi từ 22/12/2026).</div>}
      {v && <>
        {v.history.length > 0 && <DataTable cols={cols} rows={v.history} rowKey={(r) => r.effective_from} noExport />}
        {canEdit && <div className="panel u-p-12 u-maxw-680">
          <div className="formsection u-mt-0">Đổi kỳ kê khai</div>
          <div className="form2">
            <label htmlFor="vat-p">Kê khai theo</label>
            <select id="vat-p" value={target} onChange={(e) => setF({ ...f, period: e.target.value })}><option value="month">Tháng</option><option value="quarter">Quý</option></select>
            <label htmlFor="vat-d">Áp dụng từ ngày</label><DateInput id="vat-d" value={f.from} onChange={(e) => setF({ ...f, from: e.target.value })} />
            <label htmlFor="vat-r">Lý do</label><input id="vat-r" value={f.reason} onChange={(e) => setF({ ...f, reason: e.target.value })} placeholder="Ví dụ: Thông báo số ... của cơ quan thuế" />
          </div>
          <p className="muted small">Ngày áp dụng là ngày đầu tháng; kê khai theo quý thì ngày đầu quý. Điều kiện chuyển kỳ tháng, quý do kế toán trưởng đối chiếu với quy định quản lý thuế đang hiệu lực.</p>
          <div className="toolbar"><div className="spacer" /><button className="btn primary" disabled={busy} onClick={() => void save()}>Cất</button></div>
        </div>}
      </>}
    </div>
  );
}

function CurrencySettingsView() {
  const { me } = useApp();
  const c = useLoad(() => api.get<CompanyLite>("/company"), []);
  const [msg, setMsg] = useState<{ ok: boolean; t: string } | null>(null);
  const canEdit = me.is_admin || (me.grants ?? []).some((g) => g.function === "settings" && (g.actions & 4) !== 0);
  const toggle = async (on: boolean) => {
    const v = c.data;
    if (!v) return;
    if (!on && !(await askConfirm("Tắt phát sinh ngoại tệ", "Chứng từ sẽ không còn ô loại tiền và tỷ giá. Đã có chứng từ ngoại tệ thì không tắt được.", { ok: "Tắt" }))) return;
    try { await api.put("/company", { name: v.name, tax_code: v.tax_code, address: v.address, extra: v.extra ?? {}, foreign_enabled: on }); c.reload(); setMsg({ ok: true, t: on ? "Đã bật phát sinh ngoại tệ." : "Đã tắt phát sinh ngoại tệ." }); }
    catch (e) { setMsg({ ok: false, t: errText(e) }); }
  };
  const v = c.data;
  return (
    <div className="listpage setlist">
      {c.error && <div className="alert err">{c.error}</div>}
      {msg && <div className={`alert ${msg.ok ? "ok" : "err"}`}>{msg.t}</div>}
      {v && <>
        <SettingRow name="Đồng tiền hạch toán" effect="Đơn vị tiền của sổ sách, báo cáo" value={v.functional_currency} lock="locked" reason="Đã dùng để ghi sổ; đổi cần tạo dữ liệu mới." />
        <SettingRow name="Có phát sinh ngoại tệ" effect="Chứng từ có ô loại tiền và tỷ giá" value={v.foreign_enabled ? "Có" : "Không"} lock="locked" reason="Bật được bất cứ lúc nào; đã có chứng từ ngoại tệ thì không tắt được.">
          {canEdit && <div><label className="chk"><input type="checkbox" checked={v.foreign_enabled} onChange={(e) => void toggle(e.target.checked)} /> Bật</label></div>}
        </SettingRow>
      </>}
      {v?.foreign_enabled && <FxRevalModeSetting />}
      <SettingRow name="Loại tiền, tỷ giá" effect="Danh mục ngoại tệ và tỷ giá theo ngày" value={<span><a className="link" role="button" tabIndex={0} onKeyDown={linkKey} onClick={() => { location.hash = "/catalog/currencies"; }}>Loại tiền</a>, <a className="link" role="button" tabIndex={0} onKeyDown={linkKey} onClick={() => { location.hash = "/catalog/rates"; }}>Tỷ giá</a> (ở Danh mục)</span>} lock="free" />
      <SettingRow name="Tỷ giá xuất quỹ ngoại tệ" effect="Cách tính tỷ giá ghi sổ khi chi ngoại tệ" value={<a className="link" role="button" tabIndex={0} onKeyDown={linkKey} onClick={() => { location.hash = "/cash/fxissue"; }}>Mở Tính tỷ giá xuất quỹ (Tiền mặt)</a>} lock="dated" reason="Áp dụng cho các lần tính sau; lần tính đã ghi sổ không đổi." />
    </div>
  );
}

function FxRevalModeSetting() {
  const { me } = useApp();
  const s = useLoad(() => api.get<{ mode: string }>("/fx-revaluation/settings"), []);
  const [err, setErr] = useState("");
  if (!s.data?.mode) return null;
  const canEdit = has(me, RIGHT.post);
  const save = async (mode: string) => {
    try { await api.put("/fx-revaluation/settings", { mode }); setErr(""); s.reload(); }
    catch (e) { setErr(errText(e)); }
  };
  return (
    <SettingRow name="Cách ghi chênh lệch đánh giá lại" effect="Bút toán của phiếu Đánh giá lại ngoại tệ" value={modeText(s.data.mode)} lock="free"
      reason="Áp dụng cho phiếu ghi sổ sau khi đổi; phiếu đã ghi không đổi.">
      <div>
        <select aria-label="Cách ghi chênh lệch đánh giá lại" value={s.data.mode} disabled={!canEdit} title={canEdit ? undefined : noRight("Ghi sổ")} onChange={(e) => void save(e.target.value)}>
          <option value="net">Bù trừ lãi, lỗ (số thuần)</option>
          <option value="direct">Ghi gộp</option>
        </select>
        {err && <div className="alert err" role="alert">{err}</div>}
      </div>
    </SettingRow>
  );
}

interface ItemLite { code: string; method: string; inventory_account: string; cogs_account?: string; active: boolean }
const METHOD: Record<string, string> = { moving_average: "Bình quân tức thời", period_average: "Bình quân cuối kỳ", fifo: "Nhập trước, xuất trước", specific: "Đích danh" };
function StockCostView() {
  const items = useLoad(() => api.get<ItemLite[]>("/stock/items"), []);
  const counts = useMemo(() => {
    const m = new Map<string, number>();
    for (const i of (items.data ?? []).filter((x) => x.active)) m.set(i.method, (m.get(i.method) ?? 0) + 1);
    return [...m.entries()].map(([k, n]) => `${METHOD[k] ?? k}: ${n} mặt hàng`).join("; ");
  }, [items.data]);
  const accs = useMemo(() => [...new Set((items.data ?? []).filter((x) => x.active).map((x) => x.inventory_account))].join(", "), [items.data]);
  return (
    <div className="listpage setlist">
      {items.error && <div className="alert err">{items.error}</div>}
      <SettingRow name="Cách tính giá xuất kho" effect="Giá vốn hàng xuất, tồn kho cuối kỳ" value={counts || "Chưa có mặt hàng"} lock="free" reason="Khai theo từng mặt hàng ở Danh mục, Vật tư, hàng hóa; đổi cách tính áp dụng cho lần tính giá sau." />
      <SettingRow name="Tài khoản kho đang dùng" effect="Tài khoản hạch toán nhập, xuất kho" value={accs || "Chưa có"} lock="free" />
      <SettingRow name="Tính giá xuất kho" effect="Chạy cuối kỳ, đối chiếu kho và sổ cái" value={<a className="link" role="button" tabIndex={0} onKeyDown={linkKey} onClick={() => { location.hash = "/stock/costing"; }}>Mở Tính giá xuất kho (Kho)</a>} lock="free" />
    </div>
  );
}

function LinkPanel({ text, links }: { text: string; links: [string, string][] }) {
  return (
    <div className="listpage"><div className="panel u-p-16 u-maxw-640">
      <p className="u-mt-0">{text}</p>
      <div className="toolbar">{links.map(([label, hash], i) => <button key={hash} className={"btn" + (i === 0 ? " primary" : "")} onClick={() => { location.hash = hash; }}>{label}</button>)}</div>
    </div></div>
  );
}

function PayrollSettings() {
  const [sub, setSub] = useState<"params" | "setting">("params");
  return (
    <div>
      <div className="toolbar"><button aria-pressed={sub === "params"} className={"btn" + (sub === "params" ? " primary" : "")} onClick={() => setSub("params")}>Tham số lương</button><button aria-pressed={sub === "setting"} className={"btn" + (sub === "setting" ? " primary" : "")} onClick={() => setSub("setting")}>Thiết lập bảng lương</button></div>
      {sub === "params" ? <ParamsScreen /> : <PayrollSettingView />}
    </div>
  );
}

const RENDER: Record<string, () => ReactNode> = {
  company: () => <CompanyInfoView />,
  signers: () => <ReportSignersView />,
  regime: () => <RegimeView />,
  vat: () => <VatSettingsView />,
  currency: () => <CurrencySettingsView />,
  stockcost: () => <StockCostView />,
  numbering: () => <NumberRulesView />,
  review: () => <ReviewItemsView />,
  policies: () => <PoliciesView />,
  periods: () => <LinkPanel text="Khóa sổ, mở khóa sổ theo kỳ làm ở Tổng hợp, Kết chuyển, khóa sổ (cần quyền Khóa kỳ, Mở khóa kỳ)." links={[["Mở Kết chuyển, khóa sổ", "/general/closing"]]} />,
  users: () => <UsersView />,
  roles: () => <RolesView />,
  payroll: () => <PayrollSettings />,
  gdt: () => <div className="listpage" style={{ maxWidth: 720 }}><GdtAccountPanel /><GdtSettingsForm /></div>,
  ai: () => <LinkPanel text="Mô hình, khóa truy cập và kỹ năng của trợ lý AI khai ở Trợ lý AI, Cấu hình (người quản trị)." links={[["Mở Trợ lý AI, Cấu hình", "/ai/settings"], ["Kỹ năng", "/ai/skills"]]} />,
  import: () => <ImportCenter />,
  backup: () => <IntegrityView />,
  audit: () => <AuditView />,
  password: () => <ChangePasswordForm />,
};

interface Signers { chief_accountant_name: string; director_name: string }
interface InitStep { id: string; label: string; done: boolean; hash: string }

export function initSteps(x: { company?: CompanyLite | null; signers?: Signers | null; objects: AccObject[]; banks?: unknown[] | null; users?: unknown[] | null; opening?: { lines: unknown[] } | null }): InitStep[] {
  return [
    { id: "company", label: "Nhập tên, mã số thuế, địa chỉ doanh nghiệp", done: !!(x.company?.name && x.company?.tax_code), hash: "/system/company" },
    { id: "signers", label: "Khai người ký: kế toán trưởng, người đại diện", done: !!(x.signers?.chief_accountant_name || x.signers?.director_name), hash: "/system/signers" },
    { id: "objects", label: "Thêm khách hàng, nhà cung cấp", done: x.objects.length > 0, hash: "/catalog/customer" },
    { id: "banks", label: "Thêm tài khoản ngân hàng", done: (x.banks?.length ?? 0) > 0, hash: "/catalog/banks" },
    { id: "opening", label: "Nhập số dư ban đầu", done: (x.opening?.lines.length ?? 0) > 0, hash: "/general/opening" },
    { id: "users", label: "Thêm người dùng và chia quyền", done: (x.users?.length ?? 0) > 1, hash: "/system/users" },
  ];
}

function SettingsHomeView() {
  const { objects } = useApp();
  const opt = <T,>(p: Promise<T>) => p.catch(() => null);
  const d = useLoad(async () => {
    const [company, signers, banks, users, opening, vp, policies] = await Promise.all([
      opt(api.get<CompanyLite>("/company")), opt(api.get<Signers>("/settings/report-signers")), opt(api.get<unknown[]>("/bank-accounts")),
      opt(api.get<unknown[]>("/users")), opt(api.get<{ lines: unknown[] }>("/opening")), opt(api.get<VatPeriodView>("/settings/vat-period")),
      opt(api.get<{ mode: string }[]>("/settings/policies")),
    ]);
    return { company, signers, banks, users, opening, vp, policies };
  }, []);
  const [q, setQ] = useState("");
  const x = d.data;
  const value = (id: string): string => {
    const c = x?.company;
    if (!c) return "";
    switch (id) {
      case "company": return c.name;
      case "regime": return `${(REGIME_NAMES[c.regime] ?? c.regime).replace(/ \(.*\)$/, "")}, năm tài chính từ tháng ${c.fy_start_month}`;
      case "vat": return `${VAT_METHOD[c.vat_method] ?? c.vat_method} theo ${(VAT_PERIOD[x?.vp?.current ?? c.vat_period] ?? c.vat_period).toLowerCase()}`;
      case "currency": return `${c.functional_currency}${c.foreign_enabled ? ", có ngoại tệ" : ""}`;
      case "signers": return x?.signers?.chief_accountant_name ? `KTT ${x.signers.chief_accountant_name}` : "Chưa khai kế toán trưởng";
      case "users": return x?.users ? `${x.users.length} người dùng` : "";
      case "policies": { const p = x?.policies ?? []; return p.length ? `${p.filter((r) => r.mode === "block").length} chặn, ${p.filter((r) => r.mode !== "block").length} cảnh báo` : ""; }
      default: return "";
    }
  };
  const steps = initSteps({ company: x?.company, signers: x?.signers, objects, banks: x?.banks, users: x?.users, opening: x?.opening });
  const left = steps.filter((s) => !s.done);
  const hits = q.trim() ? findSettings(q) : null;
  const row = (e: SettingMeta) => (
    <a key={e.id} className="setlink" role="button" tabIndex={0} onKeyDown={linkKey} onClick={() => go(e.id)}>
      <span><b>{e.label}</b> <span className="setdesc muted small">{e.desc}</span></span>
      <span className="setcur">{value(e.id)}</span>
      <span className="setlvl"><LockBadge level={e.lock} /></span>
      <span className="setown muted small" title="Người phụ trách">{e.owner}</span>
    </a>
  );
  return (
    <div className="sethome">
      <div className="searchbox big"><Icon name="search" size={16} /><input autoFocus aria-label="Tìm thiết lập" value={q} onChange={(e) => setQ(e.target.value)} placeholder="Tìm thiết lập, ví dụ kỳ kê khai, người ký, tồn quỹ âm" /></div>
      {hits && <div className="panel u-mt-8">{hits.length ? hits.map(row) : <div className="muted u-p-10">Không thấy thiết lập nào khớp.</div>}</div>}
      {!hits && x && left.length > 0 && (
        <div className="panel initsteps">
          <div className="panelhead">Khởi tạo dữ liệu <span className="muted small">{steps.length - left.length}/{steps.length} việc đã xong, làm theo thứ tự nào cũng được</span></div>
          {steps.map((s) => <a key={s.id} className={"initstep" + (s.done ? " done" : "")} role="button" tabIndex={0} onKeyDown={linkKey} onClick={() => { location.hash = s.hash; }}>{s.done ? "✓" : "○"} {s.label}</a>)}
        </div>
      )}
      {!hits && (
        <div className="setgroups">
          {SETTING_GROUPS.map((g) => <div key={g} className="panel"><div className="panelhead">{g}</div>{SETTING_META.filter((e) => e.group === g).map(row)}</div>)}
        </div>
      )}
      <p className="muted small">Đổi mật khẩu, cỡ chữ và chi nhánh làm việc ở menu tên người dùng, góc trên bên phải.</p>
    </div>
  );
}

export function SettingsPage({ tab }: { tab: string }) {
  const id = SETTING_ALIASES[tab] ?? tab;
  const e = settingMeta(id);
  const personal = id === "password";
  const { me } = useApp();
  const M = modern();
  const lock = (x: string) => (M ? M.lockView(me, "system", x) : "");
  return (
    <div className="page">
      {M ? <M.PageHead title="Thiết lập" scope={personal ? undefined : id}><M.PlaceTabs tabs={[...SETTING_META.map((x) => ({ id: x.id, label: x.label, group: x.group, lock: lock(x.id) })), ...(personal ? [{ id: "password", label: "Đổi mật khẩu", group: "" }] : [])]} value={e?.id ?? (personal ? "password" : "home")} go={go} /></M.PageHead> : <div className="pagehead"><h1>Thiết lập</h1>{!personal && <RefreshButton scope={id} />}</div>}
      <div className="pagebody catlayout">
        {!M && <nav className="cattree" aria-label="Nhóm thiết lập">
          <button className={"cattop" + (!e && !personal ? " on" : "")} aria-current={!e && !personal ? "page" : undefined} onClick={() => go("home")}><Icon name="home" size={15} /> Trang chính</button>
          {SETTING_GROUPS.map((g) => (
            <div key={g} className="catgroupnav">
              <div className="navgroup">{g}</div>
              {SETTING_META.filter((x) => x.group === g).map((x) => <button key={x.id} className={(x.id === e?.id ? "on" : "") + (lock(x.id) ? " no" : "")} title={lock(x.id) || undefined} aria-current={x.id === e?.id ? "page" : undefined} onClick={() => go(x.id)}>{x.label}</button>)}
            </div>
          ))}
        </nav>}
        <div className="catmain">
          {e && M && lock(e.id) ? <M.Denied text={lock(e.id)} /> : e ? (
            <>
              <div className="cathead"><h2>{e.label}</h2><span className="muted small">{e.group} · phụ trách: {e.owner}</span><div className="spacer" /><LockBadge level={e.lock} /></div>
              {RENDER[e.id]?.()}
            </>
          ) : personal ? <><div className="cathead"><h2>Đổi mật khẩu</h2></div>{RENDER.password()}</> : <SettingsHomeView />}
        </div>
      </div>
      {M && <footer className="m-act" />}
    </div>
  );
}
