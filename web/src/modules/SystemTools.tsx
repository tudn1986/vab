import { Icon } from "../components/Icons";
import { useEffect, useMemo, useRef, useState } from "react";
import { RangeBar, type Range } from "../components/RangeBar";
import { api, errLines, errText, setToken } from "../api";
import { askConfirm, askReason } from "../components/Ask";
import { ImportPreview } from "../components/ImportPreview";
import { useStockCatalog } from "../components/TradeForm";
import { DataTable, type Col } from "../components/DataTable";
import type { LoginOut } from "../types";
import { dmy, moneyZ } from "../format";
import { useApp, useLoad } from "../store";
import { BackupList } from "../components/RestoreBackup";
import { AutoBackup } from "../components/AutoBackup";
import { Picker } from "../components/Picker";

const Msg = ({ m }: { m: { ok: boolean; t: string } | null }) => (m ? <div className={`alert ${m.ok ? "ok" : "err"}`}>{m.t}</div> : null);
const dt = (s: string) => (s ? new Date(s).toLocaleString("vi-VN") : "");

interface AuditRow { seq: number; at: string; actor: string; kind: string; subject: string; detail: string }
export { AUDIT_KIND, auditDetail } from "../audit";
import { AUDIT_KIND, auditDetail } from "../audit";

export function AuditView() {
  const { me } = useApp();
  const [tab, setTab] = useState<"log" | "cancelled" | "convert">("log");
  return (
    <div className="listpage">
      <div className="tabbar" role="tablist" aria-label="Nhật ký">
        <button role="tab" aria-selected={tab === "log"} className={"tab" + (tab === "log" ? " active" : "")} onClick={() => setTab("log")}>Nhật ký chung</button>
        <button role="tab" aria-selected={tab === "cancelled"} className={"tab" + (tab === "cancelled" ? " active" : "")} onClick={() => setTab("cancelled")}>Chứng từ đã hủy</button>
        {me.is_admin && <button role="tab" aria-selected={tab === "convert"} className={"tab" + (tab === "convert" ? " active" : "")} onClick={() => setTab("convert")}>Chuyển chứng từ đã đảo</button>}
      </div>
      {tab === "log" ? <AuditLog /> : tab === "cancelled" ? <CancelledVouchers /> : <ConvertReversed />}
    </div>
  );
}

interface AuditPage { rows: AuditRow[]; total: number; all: number; actors: string[] }
export const auditKindsOf = (text: string): string[] => {
  const t = text.trim().toLowerCase();
  return t ? Object.keys(AUDIT_KIND).filter((k) => AUDIT_KIND[k].toLowerCase().includes(t)) : [];
};
const AUDIT_STEPS = [200, 500, 2000, 5000];
function AuditLog() {
  const [limit, setLimit] = useState(500);
  const [text, setText] = useState("");
  const [q, setQ] = useState("");
  const [actor, setActor] = useState("");
  const [range, setRange] = useState<Range>({ key: "custom", from: "", to: "" });
  useEffect(() => { const t = setTimeout(() => setQ(text.trim()), 400); return () => clearTimeout(t); }, [text]);
  const query = { q, kinds: auditKindsOf(q).join(","), actor, from: range.from, to: range.to, limit };
  const key = JSON.stringify(query);
  const list = useLoad(() => api.get<AuditPage>("/audit/search", query), [key]);
  const [more, setMore] = useState<{ key: string; rows: AuditRow[] }>({ key: "", rows: [] });
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState("");
  const got = [...(list.data?.rows ?? []), ...(more.key === key ? more.rows : [])];
  const next = async () => {
    setBusy(true); setErr("");
    try { const p = await api.get<AuditPage>("/audit/search", { ...query, before: got[got.length - 1].seq }); setMore({ key, rows: [...(more.key === key ? more.rows : []), ...p.rows] }); }
    catch (e) { setErr(errText(e)); } finally { setBusy(false); }
  };
  const rows = got.map((r) => ({ ...r, detail: auditDetail(r.detail), kind: AUDIT_KIND[r.kind] ? `${AUDIT_KIND[r.kind]} (${r.kind})` : r.kind }));
  const total = list.data?.total ?? 0;
  const vn = (n: number) => n.toLocaleString("vi-VN");
  const filtered = !!(q || actor || range.from || range.to);
  const cols: Col<AuditRow>[] = [
    { key: "s", title: "STT", width: 70, align: "right", render: (r) => r.seq },
    { key: "t", title: "Thời điểm", width: 160, render: (r) => dt(r.at) },
    { key: "a", title: "Người thực hiện", width: 130, render: (r) => r.actor },
    { key: "k", title: "Hành động", width: 220, render: (r) => r.kind },
    { key: "o", title: "Đối tượng", width: 160, render: (r) => r.subject },
    { key: "d", title: "Chi tiết", render: (r) => <span className="muted">{r.detail}</span> },
  ];
  return (
    <>
      <div className="toolbar">
        <input className="u-w-220" aria-label="Tìm trong nhật ký" placeholder="Tìm hành động, đối tượng, chi tiết" value={text} onChange={(e) => setText(e.target.value)} />
        <select aria-label="Lọc người thực hiện" value={actor} onChange={(e) => setActor(e.target.value)}><option value="">Tất cả người dùng</option>{(list.data?.actors ?? (actor ? [actor] : [])).map((a) => <option key={a}>{a}</option>)}</select>
        <RangeBar value={range} onChange={setRange} />
        {(range.from || range.to) && <button className="btn small" onClick={() => setRange({ key: "custom", from: "", to: "" })}>Mọi ngày</button>}
        <div className="spacer" />
        <label>Mỗi lần tải</label>
        <select aria-label="Số dòng mỗi lần tải" value={limit} onChange={(e) => setLimit(Number(e.target.value))}>{AUDIT_STEPS.map((n) => <option key={n} value={n}>{n}</option>)}</select>
        <button className="btn ghost" onClick={() => { setMore({ key: "", rows: [] }); list.reload(); }}>Tải lại</button>
      </div>
      {err && <div className="alert err" role="alert">{err}</div>}
      {list.data && <div className="toolbar noprint" role="status">
        <span className="muted">{filtered ? `Có ${vn(total)} dòng khớp trong ${vn(list.data.all)} dòng của cả nhật ký.` : `Cả nhật ký có ${vn(total)} dòng.`}{got.length < total ? ` Đang hiện ${vn(got.length)} dòng mới nhất.` : ""}</span>
        {got.length < total && got.length > 0 && <button type="button" className="btn small" disabled={busy} onClick={() => void next()}>Tải thêm {vn(Math.min(limit, total - got.length))} dòng</button>}
      </div>}
      <DataTable cols={cols} rows={rows} rowKey={(r) => String(r.seq)} loading={list.loading} error={list.error} empty="Không có dòng nhật ký phù hợp." />
    </>
  );
}

export interface CancelledRow {
  id: string; voucher_type: string; voucher_no: string; voucher_date: string; posting_date: string; memo: string;
  object_code: string; object_name: string; total: number; cancelled_at: string; cancelled_by: string; reason: string; created_by: string; converted: boolean;
}
function CancelledVouchers() {
  const { openVoucher } = useApp();
  const [text, setText] = useState("");
  const list = useLoad(() => api.get<CancelledRow[]>("/vouchers/cancelled", { q: text.trim() || undefined }), [text]);
  const cols: Col<CancelledRow>[] = [
    { key: "t", title: "Ngày giờ hủy", width: 160, render: (r) => dt(r.cancelled_at), text: (r) => dt(r.cancelled_at) },
    { key: "w", title: "Người hủy", width: 130, render: (r) => r.cancelled_by, text: (r) => r.cancelled_by },
    { key: "r", title: "Lý do", width: 200, render: (r) => r.reason, text: (r) => r.reason },
    { key: "k", title: "Loại", width: 70, render: (r) => r.voucher_type, text: (r) => r.voucher_type },
    { key: "n", title: "Số cũ", width: 130, render: (r) => r.voucher_no, text: (r) => r.voucher_no },
    { key: "d", title: "Ngày hạch toán", width: 110, render: (r) => dmy(r.posting_date), text: (r) => r.posting_date },
    { key: "o", title: "Đối tượng", width: 180, render: (r) => (r.object_code ? `${r.object_code} ${r.object_name}` : ""), text: (r) => `${r.object_code} ${r.object_name}` },
    { key: "m", title: "Diễn giải", render: (r) => <>{r.memo}{r.converted && <span className="muted small"> (chuyển từ chứng từ đã đảo)</span>}</>, text: (r) => r.memo },
    { key: "a", title: "Số tiền", width: 130, align: "right", render: (r) => moneyZ(r.total), text: (r) => String(r.total) },
  ];
  return (
    <>
      <div className="toolbar">
        <input style={{ width: 280 }} placeholder="Tìm số cũ, diễn giải, lý do, đối tượng" value={text} onChange={(e) => setText(e.target.value)} />
        <div className="spacer" />
        <span className="muted small">Chứng từ đã hủy không còn trên danh sách, sổ, báo cáo. Bấm đúp để xem (chỉ đọc).</span>
        <button className="btn ghost" onClick={list.reload}>Tải lại</button>
      </div>
      <DataTable cols={cols} rows={list.data ?? []} rowKey={(r) => r.id} loading={list.loading} error={list.error} exportTitle="Chứng từ đã hủy"
        onOpen={(r) => openVoucher({ type: r.voucher_type, id: r.id })} empty="Chưa có chứng từ nào bị hủy." />
    </>
  );
}

interface ConvertReport {
  items: { voucher_id: string; voucher_type: string; voucher_no: string; posting_date: string; reversal_date: string; plan: string; total: number; reason: string }[];
  deltas: { month: string; account: string; debit: number; credit: number }[];
  new_entries: number; applied: boolean;
}
const PLAN: Record<string, string> = { same_day: "Cùng ngày: đánh dấu vô hiệu cặp bút toán", two_dates: "Khác ngày: ghi thêm hai bút toán đối ứng", locked: "Có kỳ đã khóa: không chuyển" };
function ConvertReversed() {
  const { bump } = useApp();
  const [rep, setRep] = useState<ConvertReport | null>(null);
  const [busy, setBusy] = useState(false);
  const [msg, setMsg] = useState<{ ok: boolean; t: string } | null>(null);
  const run = async (apply: boolean) => {
    setBusy(true); setMsg(null);
    try {
      const r = apply ? await api.post<ConvertReport>("/system/convert-cancelled", {}) : await api.get<ConvertReport>("/system/convert-cancelled");
      setRep(r);
      if (apply) { bump(); setMsg({ ok: true, t: `Đã chuyển ${r.items.filter((i) => i.plan !== "locked").length} chứng từ sang Đã hủy.` }); }
    } catch (e) { setMsg({ ok: false, t: errText(e) }); } finally { setBusy(false); }
  };
  const live = rep?.items.filter((i) => i.plan !== "locked").length ?? 0;
  return (
    <>
      <div className="toolbar">
        <span>Chứng từ đã lập bút toán đảo theo cách cũ (bút toán đảo hiện trên sổ) chuyển sang Đã hủy: gỡ khỏi sổ ở chính kỳ phát sinh. Sao lưu dữ liệu trước khi chuyển.</span>
        <div className="spacer" />
        <button className="btn" disabled={busy} onClick={() => void run(false)}>Xem trước</button>
        <button className="btn dangerfill" disabled={busy || !rep || rep.applied || !live} onClick={() => void run(true)}>Chuyển {live} chứng từ</button>
      </div>
      <Msg m={msg} />
      {rep && (
        <>
          <DataTable cols={[
            { key: "n", title: "Số", width: 130, render: (r) => r.voucher_no },
            { key: "d", title: "Ngày ghi", width: 100, render: (r) => dmy(r.posting_date) },
            { key: "r", title: "Ngày đảo", width: 100, render: (r) => dmy(r.reversal_date) },
            { key: "p", title: "Cách chuyển", width: 300, render: (r) => PLAN[r.plan] ?? r.plan },
            { key: "a", title: "Số tiền", width: 130, align: "right", render: (r) => moneyZ(r.total) },
            { key: "l", title: "Lý do đảo", render: (r) => r.reason },
          ] as Col<ConvertReport["items"][number]>[]} rows={rep.items} rowKey={(r) => r.voucher_id} exportTitle="Chuyển chứng từ đã đảo" empty="Không còn chứng từ nào đảo theo cách cũ." />
          <h4>Phát sinh trên sổ giảm theo tháng, tài khoản ({rep.new_entries} bút toán đối ứng {rep.applied ? "đã ghi" : "sẽ ghi"})</h4>
          <DataTable cols={[
            { key: "m", title: "Tháng", width: 90, render: (r) => r.month },
            { key: "a", title: "Tài khoản", width: 100, render: (r) => r.account },
            { key: "d", title: "Phát sinh Nợ", width: 150, align: "right", render: (r) => moneyZ(r.debit) },
            { key: "c", title: "Phát sinh Có", width: 150, align: "right", render: (r) => moneyZ(r.credit) },
          ] as Col<ConvertReport["deltas"][number]>[]} rows={rep.deltas} rowKey={(r) => r.month + r.account} exportTitle="Thay đổi phát sinh" empty="Không có thay đổi." />
        </>
      )}
    </>
  );
}

interface VerifyOut { ok: boolean; entries: number; audit_events: number; issues: string[]; warnings?: string[] }
export function IntegrityView() {
  const { me } = useApp();
  const [v, setV] = useState<VerifyOut | null>(null);
  const [busy, setBusy] = useState("");
  const [msg, setMsg] = useState<{ ok: boolean; t: string } | null>(null);
  const [made, setMade] = useState(0);
  if (!me.is_admin) return <div className="alert warn">Chỉ quản trị viên được kiểm tra toàn vẹn và sao lưu dữ liệu.</div>;
  const verify = async () => {
    setBusy("verify"); setMsg(null);
    try { setV(await api.get<VerifyOut>("/system/verify")); } catch (e) { setMsg({ ok: false, t: errText(e) }); } finally { setBusy(""); }
  };
  return (
    <div className="listpage">
      <Msg m={msg} />
      <div className="setsec">
        <h3>Kiểm tra toàn vẹn sổ sách</h3>
        <p className="muted u-m-4-12">Đối chiếu chuỗi bút toán và nhật ký truy cập để phát hiện dữ liệu bị sửa ngoài phần mềm.</p>
        <div className="toolbar"><button className="btn" disabled={!!busy} onClick={verify}>{busy === "verify" ? "Đang kiểm tra…" : "Kiểm tra ngay"}</button></div>
        {v && <div className={`alert ${v.ok ? "ok" : "err"}`} style={{ margin: "0 12px" }}>
          {v.ok ? "Sổ sách toàn vẹn." : "Phát hiện bất thường."} Đã kiểm {v.entries.toLocaleString("vi-VN")} bút toán và {v.audit_events.toLocaleString("vi-VN")} dòng nhật ký.
          {v.issues.length > 0 && <ul>{v.issues.map((i, k) => <li key={k}>{i}</li>)}</ul>}
          {!!v.warnings?.length && <>
            <div>Cần soát thêm:</div>
            <ul>{v.warnings.map((i, k) => <li key={k}>{i}</li>)}</ul>
          </>}
        </div>}
      </div>
      <AutoBackup refresh={made} onMade={() => setMade((n) => n + 1)} />
      <div className="setsec">
        <h3>Phục hồi</h3>
        <p className="muted u-m-4-12">Quay về một bản sao lưu (bản hiện tại được giữ lại trước), tải về để mở ở máy khác, hoặc phục hồi thành dữ liệu riêng để đối chiếu.</p>
        <BackupList refresh={made} />
      </div>
    </div>
  );
}

export function checkNewPassword(oldPw: string, pw: string, again: string): string {
  if (!oldPw) return "Nhập mật khẩu hiện tại.";
  if (pw.length < 8) return "Mật khẩu mới cần ít nhất 8 ký tự.";
  if (pw === oldPw) return "Mật khẩu mới phải khác mật khẩu hiện tại.";
  if (pw !== again) return "Hai lần nhập mật khẩu mới không khớp.";
  return "";
}
export function ChangePasswordForm({ onDone, note }: { onDone?: (r: LoginOut) => void; note?: string }) {
  const [f, setF] = useState({ old: "", pw: "", again: "" });
  const [msg, setMsg] = useState<{ ok: boolean; t: string } | null>(note ? { ok: false, t: note } : null);
  const [busy, setBusy] = useState(false);
  const submit = async (e: React.FormEvent) => {
    e.preventDefault();
    const bad = checkNewPassword(f.old, f.pw, f.again);
    if (bad) return setMsg({ ok: false, t: bad });
    setBusy(true);
    try {
      const r = await api.post<LoginOut>("/auth/change-password", { old_password: f.old, new_password: f.pw });
      setToken(r.token);
      setF({ old: "", pw: "", again: "" });
      setMsg({ ok: true, t: "Đã đổi mật khẩu." });
      onDone?.(r);
    } catch (e2) { setMsg({ ok: false, t: errText(e2) }); } finally { setBusy(false); }
  };
  return (
    <form className="form2" style={{ maxWidth: 420, padding: 12 }} onSubmit={submit}>
      <div style={{ gridColumn: "1 / -1" }}><Msg m={msg} /></div>
      <label>Mật khẩu hiện tại</label><input type="password" autoComplete="current-password" value={f.old} onChange={(e) => setF({ ...f, old: e.target.value })} />
      <label>Mật khẩu mới</label><input type="password" autoComplete="new-password" value={f.pw} onChange={(e) => setF({ ...f, pw: e.target.value })} />
      <label>Nhập lại</label><input type="password" autoComplete="new-password" value={f.again} onChange={(e) => setF({ ...f, again: e.target.value })} />
      <span /><div><button className="btn primary" disabled={busy}>Đổi mật khẩu</button></div>
    </form>
  );
}

interface Policy { key: string; label: string; description: string; mode: string; default_mode: string; value: string; value_label?: string | null; updated_by: string; updated_at: string }
export function PoliciesView() {
  const list = useLoad(() => api.get<Policy[]>("/settings/policies"), []);
  const cash = useLoad(() => api.get<{ block_negative_cash: boolean }>("/settings/cash-control"), []);
  const [msg, setMsg] = useState<{ ok: boolean; t: string } | null>(null);
  const { leafAccounts, me } = useApp();
  const keep = useLoad(() => api.get<{ on: boolean }>("/me/keep-session").catch(() => null), []);
  const setKeep = async (on: boolean) => {
    if (on && !(await askConfirm("Giữ đăng nhập khi tải lại trang", "Mọi người dùng của dữ liệu này tải lại trang không phải đăng nhập lại. Đổi lại, mã phiên được giữ trong bộ nhớ của thẻ trình duyệt: ai ngồi vào máy đang mở VAB, hoặc tiện ích lạ cài trong trình duyệt, có thể dùng phiên đó cho tới khi đóng thẻ hoặc hết 8 giờ không dùng. Chỉ nên bật khi mỗi người có máy riêng.", { ok: "Bật" }))) return;
    try { await api.put("/settings/app/keep_session", { value: on ? "true" : "false" }); keep.reload(); setMsg({ ok: true, t: on ? "Đã bật giữ đăng nhập khi tải lại trang." : "Đã tắt: tải lại trang thì đăng nhập lại." }); } catch (e) { setMsg({ ok: false, t: errText(e) }); }
  };
  const accItems = useMemo(() => leafAccounts.map((a) => ({ value: a.code, code: a.code, name: a.name })), [leafAccounts]);
  const setMode = async (p: Policy, mode: string) => {
    let reason: string | null = "";
    if (p.mode === "block" && mode === "allow") {
      reason = await askReason(`Nới lỏng "${p.label}"`, "Từ nay chỉ cảnh báo, vẫn cho ghi sổ. Ghi lý do để lưu vào nhật ký truy cập.", { ok: "Nới lỏng" });
      if (reason === null) { list.reload(); return; }
    }
    try { await api.put(`/settings/policies/${encodeURIComponent(p.key)}`, { mode, value: p.value || null, reason: reason || null }); list.reload(); setMsg({ ok: true, t: `Đã đặt "${p.label}" thành ${mode === "block" ? "chặn" : "cảnh báo, vẫn cho ghi"}.` }); } catch (e) { setMsg({ ok: false, t: errText(e) }); }
  };
  const setValue = async (p: Policy, value: string) => {
    if (!value || value === p.value) return;
    try { await api.put(`/settings/policies/${encodeURIComponent(p.key)}`, { mode: p.mode, value }); list.reload(); setMsg({ ok: true, t: `Đã đổi ${p.value_label?.toLowerCase() ?? "tài khoản"} thành ${value}.` }); } catch (e) { setMsg({ ok: false, t: errText(e) }); }
  };
  const setCash = async (v: boolean) => {
    try { await api.put("/settings/cash-control", { block_negative_cash: v }); cash.reload(); setMsg({ ok: true, t: v ? "Đã bật chặn xuất quỹ khi tồn quỹ âm." : "Đã tắt chặn tồn quỹ âm, chỉ cảnh báo." }); } catch (e) { setMsg({ ok: false, t: errText(e) }); }
  };
  const cols: Col<Policy>[] = [
    { key: "l", title: "Kiểm soát", render: (p) => <div><b>{p.label}</b><div className="muted small">{p.description}</div>
      {p.value_label && <div className="policyval"><span className="small">{p.value_label}:</span> <Picker items={accItems} value={p.value} onChange={(v) => void setValue(p, v)} width={160} /></div>}</div> },
    { key: "m", title: "Chế độ", width: 200, render: (p) => <select value={p.mode} onChange={(e) => void setMode(p, e.target.value)}><option value="block">Chặn không cho ghi</option><option value="allow">Cảnh báo, vẫn cho ghi</option></select> },
    { key: "d", title: "Mặc định", width: 90, render: (p) => (p.default_mode === "block" ? "Chặn" : "Cảnh báo") },
    { key: "u", title: "Sửa lần cuối", width: 180, render: (p) => (p.updated_by ? `${p.updated_by}, ${dt(p.updated_at)}` : "") },
  ];
  return (
    <div className="listpage">
      <Msg m={msg} />
      {me.is_admin && keep.data && <div className="toolbar"><label title="Mặc định tắt: tải lại trang thì đăng nhập lại"><input type="checkbox" checked={keep.data.on} onChange={(e) => void setKeep(e.target.checked)} /> Giữ đăng nhập khi tải lại trang (F5)</label><span className="muted small">Áp dụng từ lần đăng nhập sau của mỗi người. Đóng thẻ trình duyệt vẫn phải đăng nhập lại.</span></div>}
      {cash.data && <div className="toolbar"><label><input type="checkbox" checked={cash.data.block_negative_cash} onChange={(e) => void setCash(e.target.checked)} /> Không cho chi tiền mặt vượt tồn quỹ (chặn tồn quỹ âm)</label></div>}
      <DataTable cols={cols} rows={list.data ?? []} rowKey={(p) => p.key} loading={list.loading} error={list.error} empty="Không có tùy chọn kiểm soát." />
    </div>
  );
}

interface ReviewItem { code: string; group: string; title: string; text: string; note: string; status: string; version: string; signed_by: string; signed_at: string }
export function ReviewItemsView() {
  const list = useLoad(() => api.get<ReviewItem[]>("/review-items"), []);
  const [msg, setMsg] = useState<{ ok: boolean; t: string } | null>(null);
  const [open, setOpen] = useState<string>("");
  const sign = async (r: ReviewItem) => {
    const note = await askReason(`Ký xác nhận: ${r.title}`, "Căn cứ đã đối chiếu (không bắt buộc, có thể ghi \"Đã đọc\")", { ok: "Ký" });
    if (note === null) return;
    try { await api.post(`/review-items/${encodeURIComponent(r.code)}/sign`, { version: r.version, note }); list.reload(); setMsg({ ok: true, t: `Đã ký ${r.title}.` }); } catch (e) { setMsg({ ok: false, t: errText(e) }); }
  };
  const unsign = async (r: ReviewItem) => {
    const note = await askReason(`Rút chữ ký: ${r.title}`, "Lý do rút chữ ký", { ok: "Rút chữ ký" });
    if (!note) return;
    try { await api.post(`/review-items/${encodeURIComponent(r.code)}/unsign`, { version: r.version, note }); list.reload(); setMsg({ ok: true, t: `Đã rút chữ ký ${r.title}.` }); } catch (e) { setMsg({ ok: false, t: errText(e) }); }
  };
  const signed = (r: ReviewItem) => r.status === "signed";
  const cols: Col<ReviewItem>[] = [
    { key: "g", title: "Nhóm", width: 140, render: (r) => r.group },
    { key: "t", title: "Nội dung cần rà soát", render: (r) => <div><button type="button" className="btn link" aria-expanded={open === r.code} onClick={() => setOpen(open === r.code ? "" : r.code)}><Icon name={open === r.code ? "down" : "chevron"} size={12} /> {r.title}</button>{open === r.code && <div className="muted small u-ws-pre-wrap u-mt-4">{r.text}</div>}</div> },
    { key: "s", title: "Trạng thái", width: 200, render: (r) => (signed(r) ? `Đã ký: ${r.signed_by}, ${dt(r.signed_at)}` : r.status === "changed" ? "Nội dung đã đổi, cần ký lại" : "Chưa ký") },
    { key: "x", title: "", width: 110, render: (r) => (signed(r) ? <button className="btn ghost small" onClick={() => void unsign(r)}>Rút chữ ký</button> : <button className="btn small primary" onClick={() => void sign(r)}>Ký</button>) },
  ];
  const n = (list.data ?? []).filter(signed).length;
  return (
    <div className="listpage">
      <Msg m={msg} />
      <p className="muted u-m-4-12">Các mẫu biểu và quy tắc tính cần kế toán trưởng hoặc người hành nghề thuế đọc, đối chiếu và ký trước khi dùng số liệu để nộp. Đã ký {n}/{list.data?.length ?? 0}.</p>
      <DataTable cols={cols} rows={list.data ?? []} rowKey={(r) => r.code} loading={list.loading} error={list.error} empty="Không có điểm cần rà soát." />
    </div>
  );
}

export const IMPORT_KINDS: { kind: string; label: string; hint: string; replace?: boolean }[] = [
  { kind: "objects", label: "Khách hàng, nhà cung cấp, nhân viên", hint: "Chỉ thêm mã mới. Tệp có mã đã có trong dữ liệu thì không nhập dòng nào." },
  { kind: "stock-items", label: "Vật tư, hàng hóa", hint: "Danh mục mã hàng, đơn vị tính, tài khoản kho." },
  { kind: "stock-opening", label: "Tồn kho đầu kỳ", hint: "Số lượng và giá trị tồn đầu theo kho, mã hàng.", replace: true },
  { kind: "assets", label: "Tài sản cố định", hint: "Nguyên giá, hao mòn lũy kế, thời gian khấu hao." },
  { kind: "employees", label: "Nhân viên (hồ sơ lương)", hint: "Lương cơ bản, phụ cấp, đóng bảo hiểm." },
  { kind: "dependents", label: "Người phụ thuộc", hint: "Giảm trừ gia cảnh thuế thu nhập cá nhân." },
  { kind: "attendance", label: "Bảng chấm công", hint: "Ngày công theo tháng của từng nhân viên." },
  { kind: "leaves", label: "Nghỉ dài ngày", hint: "Thai sản, ốm đau, nghỉ không lương. Một dòng sai thì không ghi dòng nào." },
  { kind: "rates", label: "Tỷ giá ngoại tệ", hint: "Ngoại tệ phải có trong danh mục loại tiền." },
  { kind: "vouchers", label: "Chứng từ kế toán", hint: "Ghi sổ ngay theo quyền của từng loại chứng từ. Nên sao lưu trước khi nhập." },
];
export function ImportCenter({ preset }: { preset?: string } = {}) {
  const { reloadCatalog, bump, objects, accounts } = useApp();
  const cat = useStockCatalog();
  const [kind, setKind] = useState(preset && IMPORT_KINDS.some((k) => k.kind === preset) ? preset : IMPORT_KINDS[0].kind);
  const [replace, setReplace] = useState(false);
  const [busy, setBusy] = useState(false);
  const [msg, setMsg] = useState<{ ok: boolean; t: string } | null>(null);
  const [warn, setWarn] = useState<string[]>([]);
  const file = useRef<HTMLInputElement>(null);
  const k = IMPORT_KINDS.find((x) => x.kind === kind)!;
  const template = async () => { try { await api.download(`/import/template/${kind}`, `mau-nhap-${kind}.xlsx`); } catch (e) { setMsg({ ok: false, t: errText(e) }); } };
  const [picked, setPicked] = useState<File | null>(null);
  const [coreErr, setCoreErr] = useState("");
  const drop = () => { setPicked(null); setCoreErr(""); if (file.current) file.current.value = ""; };
  const known = useMemo(() => ({
    objects: objects.length ? new Set(objects.map((o) => o.code)) : undefined, accounts: accounts.length ? new Set(accounts.map((a) => a.code)) : undefined,
    items: cat.items.length ? new Set(cat.items.map((x) => x.code)) : undefined, warehouses: cat.warehouses.length ? new Set(cat.warehouses.map((x) => x.code)) : undefined,
  }), [objects, accounts, cat.items, cat.warehouses]);
  const upload = async (f: File) => {
    if (kind === "vouchers" || replace) {
      const ok = await askConfirm(`Nhập ${k.label}`, `Nhập dữ liệu từ tệp ${f.name}?${kind === "vouchers" ? " Chứng từ sẽ được ghi sổ ngay." : ""}${replace ? " Tồn kho đầu kỳ hiện có sẽ bị thay thế." : ""}`);
      if (!ok) return;
    }
    setBusy(true); setMsg(null); setWarn([]); setCoreErr("");
    try {
      const r = await api.upload<{ imported: number; warnings?: string[]; voucher_nos?: string[] }>(`/import/${kind}`, f, k.replace && replace ? { replace: 1 } : undefined);
      setMsg({ ok: true, t: `Đã nhập ${r.imported} ${kind === "vouchers" ? "chứng từ" : "dòng"}${r.voucher_nos?.length ? `: ${r.voucher_nos.slice(0, 5).join(", ")}${r.voucher_nos.length > 5 ? "..." : ""}` : ""}.` });
      setWarn(r.warnings ?? []);
      drop();
      reloadCatalog(); bump();
    } catch (e) { setCoreErr(errLines(e)); } finally { setBusy(false); }
  };
  return (
    <div className="listpage">
      <div className="toolbar">
        <select aria-label="Loại dữ liệu nhập" value={kind} onChange={(e) => { setKind(e.target.value); setMsg(null); setWarn([]); setReplace(false); drop(); }}>{IMPORT_KINDS.map((x) => <option key={x.kind} value={x.kind}>{x.label}</option>)}</select>
        <button className="btn ghost" onClick={() => void template()}>Tải tệp mẫu</button>
        {k.replace && <label><input type="checkbox" checked={replace} onChange={(e) => setReplace(e.target.checked)} /> Thay thế số đã nhập trước</label>}
        <button className={"btn" + (picked ? "" : " primary")} disabled={busy} onClick={() => file.current?.click()}>{picked ? "Chọn tệp khác" : "Chọn tệp Excel"}</button>
        <input ref={file} type="file" accept=".xlsx" aria-label="Tệp Excel để nhập" hidden onChange={(e) => { const f = e.target.files?.[0]; if (f) { setMsg(null); setWarn([]); setCoreErr(""); setPicked(f); } e.target.value = ""; }} />
      </div>
      <p className="muted u-m-4-12">{k.hint} Số dư đầu kỳ tài khoản nhập ở Tổng hợp, Số dư ban đầu; sao kê ngân hàng nhập ở Đối chiếu ngân hàng.</p>
      <Msg m={msg} />
      {picked && <ImportPreview kind={kind} file={picked} known={known} busy={busy} error={coreErr} onImport={() => void upload(picked)} onCancel={drop}
        note={kind === "vouchers" ? "Nhập là ghi sổ ngay các chứng từ này. Nên sao lưu trước." : replace ? "Tồn kho đầu kỳ hiện có của các mặt hàng trong tệp sẽ bị thay thế." : undefined} />}
      {warn.length > 0 && <div className="alert warn"><ul>{warn.map((w, i) => <li key={i}>{w}</li>)}</ul></div>}
    </div>
  );
}
