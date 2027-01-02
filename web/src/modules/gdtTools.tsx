import { useEffect, useState, type ReactNode } from "react";
import { api, ApiError, errText } from "../api";
import { askConfirm } from "../components/Ask";
import { Modal } from "../components/Modal";
import { dmy } from "../format";
import { MoneyInput } from "../components/MoneyInput";
import { checkConfig, readConfig, SUG_DEFAULTS, SUG_KEY, type SugConfig } from "../suggest";
import { useApp, useLoad } from "../store";
import { monthWindows, type InboxRow } from "./Inbox";

export interface GdtSettings {
  delayMs: number;
  retryWaitS: number;
  retries: number;
  followRelated: boolean;
  followMonths: number;
}
export const GDT_DEFAULTS: GdtSettings = { delayMs: 2000, retryWaitS: 60, retries: 3, followRelated: true, followMonths: 3 };
export const GDT_LIMITS = { delayMs: [250, 10000], retryWaitS: [10, 600], retries: [0, 10], followMonths: [0, 12] } as const;
const KEY = "vab.gdt.settings";

const clamp = (v: unknown, [lo, hi]: readonly [number, number], d: number) => {
  const n = Math.round(Number(v));
  return v === "" || v === null || v === undefined || !Number.isFinite(n) ? d : Math.min(hi, Math.max(lo, n));
};
export function normSettings(x?: Partial<Record<keyof GdtSettings, unknown>> | null): GdtSettings {
  const s = x ?? {};
  return {
    delayMs: clamp(s.delayMs, GDT_LIMITS.delayMs, GDT_DEFAULTS.delayMs),
    retryWaitS: clamp(s.retryWaitS, GDT_LIMITS.retryWaitS, GDT_DEFAULTS.retryWaitS),
    retries: clamp(s.retries, GDT_LIMITS.retries, GDT_DEFAULTS.retries),
    followRelated: typeof s.followRelated === "boolean" ? s.followRelated : GDT_DEFAULTS.followRelated,
    followMonths: clamp(s.followMonths, GDT_LIMITS.followMonths, GDT_DEFAULTS.followMonths),
  };
}
export function loadSettings(): GdtSettings {
  try { return normSettings(JSON.parse(localStorage.getItem(KEY) ?? "null")); } catch { return { ...GDT_DEFAULTS }; }
}
export function saveSettings(s: GdtSettings): GdtSettings {
  const n = normSettings(s);
  try { localStorage.setItem(KEY, JSON.stringify(n)); } catch {  }
  return n;
}
export async function syncSettings(): Promise<GdtSettings> {
  try {
    const r = await api.get<{ value: string }>("/settings/app/gdt_lookup");
    if (r.value) return saveSettings(normSettings(JSON.parse(r.value)));
  } catch {  }
  return loadSettings();
}
export async function storeSettings(s: GdtSettings): Promise<{ s: GdtSettings; err: string }> {
  const n = saveSettings(s);
  try { await api.put("/settings/app/gdt_lookup", { value: JSON.stringify(n) }); return { s: n, err: "" }; }
  catch (e) { return { s: n, err: errText(e) }; }
}

export interface GdtAccount { state: "none" | "ready" | "paused" | "company" | "unreadable"; username: string; updated_by: string; updated_at: string }
export const ACCOUNT_STATE: Partial<Record<GdtAccount["state"], string>> = {
  paused: "Cổng đã từ chối tài khoản đã lưu nhiều lần liền, nên VAB tạm ngừng dùng để tránh Cổng khóa tài khoản. Lưu lại đúng mật khẩu ở Thiết lập, Cổng hóa đơn điện tử để dùng tiếp.",
  company: "Mã số thuế của công ty đã khác lúc lưu tài khoản Cổng. Lưu lại tài khoản ở Thiết lập, Cổng hóa đơn điện tử.",
  unreadable: "Máy chủ không giải mã được tài khoản Cổng đã lưu. Lưu lại tài khoản ở Thiết lập, Cổng hóa đơn điện tử.",
};

export function GdtAccountPanel() {
  const { me } = useApp();
  const canEdit = me.is_admin || (me.grants ?? []).some((g) => g.function === "settings" && (g.actions & 4) !== 0);
  const acc = useLoad(() => api.get<GdtAccount>("/gdt/account").catch((e) => { if (e instanceof ApiError && e.status === 404) return null; throw e; }), []);
  const company = useLoad(() => api.get<{ tax_code?: string }>("/company").catch(() => ({} as { tax_code?: string })), []);
  const [f, setF] = useState<{ username: string | null; password: string }>({ username: null, password: "" });
  const [msg, setMsg] = useState<{ ok: boolean; t: string } | null>(null);
  const [busy, setBusy] = useState(false);
  const a = acc.data;
  const username = f.username ?? (a?.username || company.data?.tax_code || "");
  const has = !!a && a.state !== "none";
  const act = async (go: () => Promise<unknown>, done: string) => {
    setBusy(true); setMsg(null);
    try { await go(); setF({ username: null, password: "" }); acc.reload(); setMsg({ ok: true, t: done }); }
    catch (e) { setMsg({ ok: false, t: errText(e) }); } finally { setBusy(false); }
  };
  const save = () => {
    if (!username.trim() || !f.password) return setMsg({ ok: false, t: "Nhập tên đăng nhập và mật khẩu của Cổng." });
    void act(() => api.put("/gdt/account", { username: username.trim(), password: f.password }), "Đã lưu tài khoản Cổng. Từ lần tra cứu sau chỉ cần nhập mã xác nhận.");
  };
  const remove = async () => {
    if (await askConfirm("Xóa tài khoản Cổng đã lưu", "Các lần tra cứu sau phải nhập tay tên đăng nhập và mật khẩu.", { ok: "Xóa", danger: true })) void act(() => api.del("/gdt/account"), "Đã xóa tài khoản Cổng.");
  };
  if (!acc.loading && !acc.error && !a) return <div className="alert warn">Lõi VAB đang chạy chưa có chức năng lưu tài khoản Cổng (cần bản lõi từ 25/12/2026).</div>;
  return (
    <div className="panel" style={{ padding: 12, marginBottom: 12 }}>
      <div className="formsection u-mt-0">Tài khoản đăng nhập Cổng</div>
      {acc.error && <div className="alert err">{acc.error}</div>}
      {msg && <div className={`alert ${msg.ok ? "ok" : "err"}`} role={msg.ok ? "status" : "alert"}>{msg.t}</div>}
      {a && ACCOUNT_STATE[a.state] && <div className="alert warn">{ACCOUNT_STATE[a.state]}</div>}
      {a && <p className="u-mt-0">{has ? <>Đã lưu tài khoản <b>{a.username || "không đọc được"}</b>{a.updated_at ? `, ${a.updated_by} lưu ngày ${dmy(a.updated_at.slice(0, 10))}` : ""}.</> : "Chưa lưu tài khoản: mỗi lần tra cứu phải nhập tên đăng nhập, mật khẩu và mã xác nhận."}</p>}
      {canEdit ? <>
        {location.protocol !== "https:" && !["localhost", "127.0.0.1"].includes(location.hostname) && <div className="alert warn">Trang đang chạy HTTP: mật khẩu đi qua mạng nội bộ không mã hóa trong lần lưu này. Nên lưu khi mở VAB bằng HTTPS hoặc trên chính máy chủ.</div>}
        <div className="form2">
          <label htmlFor="gdtacc-user">Tên đăng nhập (mã số thuế)</label>
          <input id="gdtacc-user" autoComplete="off" value={username} onChange={(e) => setF({ ...f, username: e.target.value })} />
          <label htmlFor="gdtacc-pw">{has ? "Mật khẩu mới" : "Mật khẩu"}</label>
          <input id="gdtacc-pw" type="password" autoComplete="new-password" value={f.password} onChange={(e) => setF({ ...f, password: e.target.value })} />
        </div>
        <p className="muted small">Mật khẩu được mã hóa và cất trên máy chủ VAB, ngoài tệp dữ liệu và bản sao lưu; không ai xem lại được trên màn hình. Người có quyền lập chứng từ mua bán dùng được tài khoản này để tra cứu, vẫn phải nhập mã xác nhận.</p>
        <div className="toolbar">{has && <button className="btn ghost" disabled={busy} onClick={() => void remove()}>Xóa tài khoản đã lưu</button>}<div className="spacer" /><button className="btn primary" disabled={busy} onClick={save}>Lưu tài khoản</button></div>
      </> : <p className="muted small">Lưu, đổi, xóa tài khoản cần quyền Sửa của chức năng Thiết lập.</p>}
    </div>
  );
}

const toForm = (s: GdtSettings) => ({ ...s, delayMs: String(s.delayMs), retryWaitS: String(s.retryWaitS), retries: String(s.retries), followMonths: String(s.followMonths) });

export function GdtSettingsForm({ onSaved, footer }: { onSaved?: (s: GdtSettings, err: string) => void; footer?: (save: () => void, reset: () => void, busy: boolean) => ReactNode }) {
  const [f, setF] = useState(() => toForm(loadSettings()));
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState("");
  useEffect(() => { void syncSettings().then((s) => setF(toForm(s))); }, []);
  const save = () => { setBusy(true); void storeSettings(normSettings(f)).then(({ s, err }) => { setBusy(false); setErr(err ? `Đã cất trong trình duyệt này, chưa cất được vào dữ liệu kế toán: ${err}` : ""); onSaved?.(s, err); }); };
  const reset = () => setF(toForm(GDT_DEFAULTS));
  const num = (k: "delayMs" | "retryWaitS" | "retries" | "followMonths", label: string, unit: string) => (
    <>
      <label htmlFor={`gdtset-${k}`}>{label}</label>
      <div><input id={`gdtset-${k}`} type="number" min={GDT_LIMITS[k][0]} max={GDT_LIMITS[k][1]} className="u-w-110" value={f[k]} onChange={(e) => setF({ ...f, [k]: e.target.value })} />{" "}
        <span className="small muted">{unit} (từ {GDT_LIMITS[k][0]} đến {GDT_LIMITS[k][1]}, mặc định {GDT_DEFAULTS[k]})</span></div>
    </>
  );
  return (
    <>
      {err && <div className="alert warn">{err}</div>}
      <p className="muted small">Cổng chặn khi gọi dồn (lỗi 429). Tăng thời gian chờ nếu hay gặp lỗi này. Cấu hình lưu theo dữ liệu kế toán, dùng chung cho mọi máy.</p>
      <div className="form2">
        {num("delayMs", "Thời gian chờ giữa hai lần gọi Cổng", "mili giây")}
        {num("retryWaitS", "Gặp lỗi 429 thì chờ", "giây")}
        {num("retries", "Số lần thử lại khi gặp lỗi 429", "lần")}
        <label htmlFor="gdtset-follow">Hóa đơn đối ứng ngoài kỳ</label>
        <label className="chk"><input id="gdtset-follow" type="checkbox" checked={f.followRelated} onChange={(e) => setF({ ...f, followRelated: e.target.checked })} /> Tự tra cứu thêm hóa đơn bị thay thế, bị điều chỉnh, hóa đơn thay thế, điều chỉnh nằm ngoài kỳ</label>
        {num("followMonths", "Tìm hóa đơn thay thế, điều chỉnh sau kỳ trong", "tháng")}
      </div>
      {footer ? footer(save, reset, busy) : <div className="toolbar"><button className="btn ghost" onClick={reset}>Về mặc định</button><div className="spacer" /><button className="btn primary" disabled={busy} onClick={save}>Cất</button></div>}
    </>
  );
}

export function GdtSettingsDialog({ onClose, onSaved }: { onClose: () => void; onSaved?: (s: GdtSettings) => void }) {
  const [f, setF] = useState(() => toForm(loadSettings()));
  const [sug, setSug] = useState<SugConfig | null>(null);
  const [sug0, setSug0] = useState("");
  const [sugErr, setSugErr] = useState("");
  useEffect(() => { let live = true; api.get<{ value: string }>(`/settings/app/${SUG_KEY}`).then((r) => { if (!live) return; const c = readConfig(r.value); setSug(c); setSug0(JSON.stringify(c)); }, () => undefined); return () => { live = false; }; }, []);
  const save = async () => {
    if (sug && JSON.stringify(sug) !== sug0) {
      const bad = checkConfig(sug);
      if (bad) { setSugErr(bad); return; }
      try { await api.put(`/settings/app/${SUG_KEY}`, { value: JSON.stringify(sug) }); } catch (e) { setSugErr(errText(e)); return; }
    }
    const { s } = await storeSettings(normSettings(f));
    onSaved?.(s);
    onClose();
  };
  const num = (k: "delayMs" | "retryWaitS" | "retries" | "followMonths", label: string, unit: string) => (
    <>
      <label htmlFor={`gdtset-${k}`}>{label}</label>
      <div><input id={`gdtset-${k}`} type="number" min={GDT_LIMITS[k][0]} max={GDT_LIMITS[k][1]} className="u-w-110" value={f[k]} onChange={(e) => setF({ ...f, [k]: e.target.value })} />{" "}
        <span className="small muted">{unit} (từ {GDT_LIMITS[k][0]} đến {GDT_LIMITS[k][1]}, mặc định {GDT_DEFAULTS[k]})</span></div>
    </>
  );
  return (
    <Modal title="Cấu hình tra cứu Cổng" onClose={onClose}
      footer={<><button className="btn ghost" onClick={() => setF({ ...GDT_DEFAULTS, delayMs: String(GDT_DEFAULTS.delayMs), retryWaitS: String(GDT_DEFAULTS.retryWaitS), retries: String(GDT_DEFAULTS.retries), followMonths: String(GDT_DEFAULTS.followMonths) })}>Về mặc định</button>
        <span className="spacer" /><button className="btn ghost" onClick={onClose}>Đóng</button><button className="btn primary" onClick={() => void save()}>Cất</button></>}>
      <p className="muted small">Cổng chặn khi gọi dồn (lỗi 429). Tăng thời gian chờ nếu hay gặp lỗi này. Cấu hình lưu theo dữ liệu kế toán, dùng chung cho mọi máy; cũng sửa được ở Thiết lập, Cổng hóa đơn điện tử.</p>
      <div className="form2">
        {num("delayMs", "Thời gian chờ giữa hai lần gọi Cổng", "mili giây")}
        {num("retryWaitS", "Gặp lỗi 429 thì chờ", "giây")}
        {num("retries", "Số lần thử lại khi gặp lỗi 429", "lần")}
        <label htmlFor="gdtset-follow">Hóa đơn đối ứng ngoài kỳ</label>
        <label className="chk"><input id="gdtset-follow" type="checkbox" checked={f.followRelated} onChange={(e) => setF({ ...f, followRelated: e.target.checked })} /> Tự tra cứu thêm hóa đơn bị thay thế, bị điều chỉnh, hóa đơn thay thế, điều chỉnh nằm ngoài kỳ</label>
        {num("followMonths", "Tìm hóa đơn thay thế, điều chỉnh sau kỳ trong", "tháng")}
      </div>
      {sug && (
        <>
          <div className="vsection u-mt-12">Gợi ý lập phiếu mua</div>
          <p className="muted small">VAB đọc các phiếu mua đã ghi sổ để gợi ý mã hàng, cách ghi, kho, TK Nợ, bộ phận, khoản mục. Tên hàng, số lượng, đơn giá, tiền, thuế luôn lấy theo hóa đơn. Mọi ô đều sửa, xóa được; không tự ghi sổ.</p>
          <div className="form2">
            <label htmlFor="sug-mode">Mức trợ giúp</label>
            <select id="sug-mode" value={sug.mode} onChange={(e) => setSug({ ...sug, mode: e.target.value as SugConfig["mode"] })}>
              <option value="fill">Điền sẵn ô chắc chắn, tô nền xanh</option><option value="show">Chỉ hiện gợi ý, không điền</option><option value="off">Tắt</option>
            </select>
            <label htmlFor="sug-months">Xem lại phiếu trong</label>
            <div><input id="sug-months" type="number" min={1} max={60} className="u-w-110" value={sug.months} onChange={(e) => setSug({ ...sug, months: Number(e.target.value) })} /> <span className="small muted">tháng (từ 1 đến 60, mặc định {SUG_DEFAULTS.months})</span></div>
            <label htmlFor="sug-others">Nhà cung cấp khác</label>
            <label className="chk"><input id="sug-others" type="checkbox" checked={sug.others} onChange={(e) => setSug({ ...sug, others: e.target.checked })} /> Xem thêm phiếu của nhà cung cấp khác (chỉ để tham khảo, không điền)</label>
            <label htmlFor="sug-price">Không điền khi đơn giá lệch quá</label>
            <div><input id="sug-price" type="number" min={1} max={1000} className="u-w-110" value={sug.price_pct} onChange={(e) => setSug({ ...sug, price_pct: Number(e.target.value) })} /> <span className="small muted">phần trăm so với các lần trước (mặc định {SUG_DEFAULTS.price_pct})</span></div>
            <label htmlFor="sug-asset">Không điền khi đơn giá từ</label>
            <div><MoneyInput aria-label="Ngưỡng có thể là tài sản" className="u-w-130" value={sug.asset_floor} onValue={(v) => setSug({ ...sug, asset_floor: v })} /> <span className="small muted">đồng, vì có thể là tài sản cố định</span></div>
          </div>
          {sugErr && <div className="alert err" role="alert">{sugErr}</div>}
        </>
      )}
    </Modal>
  );
}

const nn = (x?: string | null) => (x ?? "").trim().replace(/^0+(?=\d)/, "");
export const refKey = (seller: string, series: string, number: string) => [(seller ?? "").trim(), (series ?? "").trim().toUpperCase(), nn(number)].join("|");
const ownKey = (r: InboxRow) => refKey(r.seller_tax_code, r.series, r.number);
export const origKey = (r: InboxRow) => (r.rel_series && r.rel_number ? refKey(r.seller_tax_code, r.rel_series, r.rel_number) : "");
export const relKind = (r: InboxRow): "replace" | "adjust" =>
  r.invoice_status === "2" || r.invoice_status === "4" ? "replace" : r.invoice_status === "3" || r.invoice_status === "5" ? "adjust"
    : /thay|replac/i.test(r.rel_nature ?? "") ? "replace" : "adjust";

export interface RelInfo {
  role: "newer" | "older";
  kind: "replace" | "adjust";
  others: InboxRow[];
  ref?: { series: string; number: string; date: string };
}

export function relations(rows: InboxRow[]): Map<InboxRow, RelInfo> {
  const idx = new Map<string, InboxRow>();
  for (const r of rows) idx.set(ownKey(r), r);
  const out = new Map<InboxRow, RelInfo>();
  for (const r of rows) {
    const k = origKey(r);
    if (!k) continue;
    const old = idx.get(k);
    out.set(r, { role: "newer", kind: relKind(r), others: old ? [old] : [], ref: { series: r.rel_series ?? "", number: r.rel_number ?? "", date: r.rel_date ?? "" } });
    if (old) {
      const o = out.get(old);
      if (o && o.role === "older") o.others.push(r);
      else if (!o) out.set(old, { role: "older", kind: relKind(r), others: [r] });
    }
  }
  for (const r of rows) {
    if (!out.has(r) && (r.invoice_status === "4" || r.invoice_status === "5")) out.set(r, { role: "older", kind: relKind(r), others: [] });
  }
  return out;
}

const inPeriod = (d: string, from: string, to: string) => !!d && d.slice(0, 10) >= from && d.slice(0, 10) <= to;
const one = (r: InboxRow) => `${r.series}-${r.number}${r.issue_date ? ` ngày ${dmy(r.issue_date.slice(0, 10))}` : ""}`;

export function relText(info: RelInfo, from: string, to: string): string {
  const out = (r: InboxRow) => (inPeriod(r.issue_date, from, to) ? "" : " (ngoài kỳ)");
  if (info.role === "newer") {
    const verb = info.kind === "replace" ? "Thay thế" : "Điều chỉnh";
    const o = info.others[0];
    if (o) return `${verb} HĐ ${one(o)}${out(o)}`;
    const ref = info.ref;
    return `${verb} HĐ ${ref?.series ?? ""}-${ref?.number ?? ""}${ref?.date ? ` ngày ${dmy(ref.date.slice(0, 10))}` : ""}: chưa có trong dataset`;
  }
  const verb = info.kind === "replace" ? "Bị thay thế" : "Bị điều chỉnh";
  if (!info.others.length) return `${verb}: chưa có hóa đơn ${info.kind === "replace" ? "thay thế" : "điều chỉnh"} trong dataset`;
  return `${verb} bởi HĐ ${info.others.map((o) => one(o) + out(o)).join("; ")}`;
}

export interface FollowQuery { portal: string; status: string; from: string; to: string; sellers: string[]; why: "older" | "newer"; wanted: string[] }

const addDays = (iso: string, n: number) => { const d = new Date(`${iso}T00:00:00Z`); d.setUTCDate(d.getUTCDate() + n); return d.toISOString().slice(0, 10); };
const addMonths = (iso: string, n: number) => { const d = new Date(`${iso}T00:00:00Z`); return new Date(Date.UTC(d.getUTCFullYear(), d.getUTCMonth() + n + 1, 0)).toISOString().slice(0, 10); };

export function followPlan(rows: InboxRow[], from: string, to: string, months: number, today: string, cap = 60): { queries: FollowQuery[]; dropped: number } {
  const rel = relations(rows);
  const m = new Map<string, FollowQuery>();
  const add = (q: Omit<FollowQuery, "sellers" | "wanted">, seller: string, wanted: string) => {
    const k = [q.portal, q.status, q.from, q.to, q.why].join("|");
    const o = m.get(k) ?? { ...q, sellers: [], wanted: [] };
    if (!o.sellers.includes(seller)) o.sellers.push(seller);
    if (!o.wanted.includes(wanted)) o.wanted.push(wanted);
    m.set(k, o);
  };
  for (const [r, info] of rel) {
    if (!inPeriod(r.issue_date, from, to)) continue;
    const portal = r.portal === "pos" ? "pos" : "standard";
    const status = r.gdt_status || (portal === "pos" ? "8" : "5");
    if (info.role === "newer" && !info.others.length && info.ref?.date && !inPeriod(info.ref.date, from, to)) {
      const d = info.ref.date.slice(0, 10);
      add({ portal, status, from: d, to: d, why: "older" }, r.seller_tax_code.trim(), origKey(r));
    }
    if (info.role === "older" && !info.others.length && months > 0) {
      const end = addMonths(to, months) < today ? addMonths(to, months) : today;
      const start = addDays(to, 1);
      if (start > end) continue;
      for (const [wf, wt] of monthWindows(start, end)) add({ portal, status, from: wf, to: wt, why: "newer" }, r.seller_tax_code.trim(), ownKey(r));
    }
  }
  const all = [...m.values()].sort((a, b) => a.from.localeCompare(b.from));
  return { queries: all.slice(0, cap), dropped: Math.max(0, all.length - cap) };
}

export function pickFollow(q: FollowQuery, items: InboxRow[]): InboxRow[] {
  return items.filter((x) => q.sellers.includes((x.seller_tax_code ?? "").trim())
    && (q.why === "older" ? q.wanted.includes(ownKey(x)) : !!origKey(x) && q.wanted.includes(origKey(x))));
}
