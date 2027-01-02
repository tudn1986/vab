import { Act } from "../components/Act";
import { linkKey } from "../a11y";
import { useEffect, useState } from "react";
import { api, errLines, errText } from "../api";
import { DataTable, type Col } from "../components/DataTable";
import { Icon } from "../components/Icons";
import { Modal } from "../components/Modal";
import { askConfirm, askWide } from "../components/Ask";
import { useOpenVoucherLink } from "../components/Assistant";
import { dmy, money } from "../format";
import { useApp, useLoad } from "../store";
import { Page, type P } from "./Modules";
import { FUNCTIONS } from "./Admin";
import {
  SCOPE_LABEL, SKILL_STATUS,
  type AiSetting, type AiStatus, type DraftRow, type Memory, type PluginRow, type SkillDetail, type SkillRow, type ToolCall, type TurnRow,
} from "../ai";

const VSTATUS: Record<string, string> = { draft: "Nháp", submitted: "Chờ duyệt", approved: "Đã duyệt", posted: "Đã ghi sổ", cancelled: "Đã hủy" };
const when = (s: string) => (s ? `${dmy(s.slice(0, 10))} ${s.slice(11, 16)}` : "");

export function AiModule({ tab, setTab }: P) {
  const st = useLoad(() => api.get<AiStatus>("/ai/status"), []);
  const s = st.data;
  const tabs = [
    { id: "drafts", label: "Do AI lập, chờ duyệt" },
    ...(s?.can_skills ? [{ id: "skills", label: "Kỹ năng" }, { id: "plugins", label: "Plugin" }] : []),
    { id: "memory", label: "Ghi nhớ" },
    ...(s?.is_admin || s?.can_approve ? [{ id: "logs", label: "Nhật ký" }] : []),
    ...(s?.is_admin ? [{ id: "settings", label: "Cấu hình" }] : []),
  ];
  return (
    <Page title="Trợ lý AI" tabs={tabs} tab={tab} setTab={setTab} also={s ? undefined : ["skills", "plugins", "logs", "settings"]}>
      {st.error && <div className="alert err">{st.error}</div>}
      {s && !s.can_use && !s.is_admin && <div className="alert warn">Bạn chưa được giao quyền dùng Trợ lý AI.</div>}
      {tab === "drafts" && <DraftsView />}
      {tab === "skills" && s && <SkillsView status={s} />}
      {tab === "plugins" && s && <PluginsView status={s} />}
      {tab === "memory" && <MemoryView />}
      {tab === "logs" && <LogsView />}
      {tab === "settings" && s?.is_admin && <SettingsView onSaved={st.reload} />}
    </Page>
  );
}

function DraftsView() {
  const open = useOpenVoucherLink();
  const { data, error, loading } = useLoad(() => api.get<DraftRow[]>("/ai/drafts"), []);
  const [only, setOnly] = useState(true);
  const rows = (data ?? []).filter((d) => !only || d.kind === "invoice" || d.voucher_status === "draft" || d.voucher_status === "submitted");
  const cols: Col<DraftRow>[] = [
    { key: "created_at", title: "Lập lúc", width: 130, render: (r) => when(r.created_at) },
    { key: "label", title: "Chứng từ", render: (r) => (r.voucher_id ? <a className="link" role="button" tabIndex={0} onKeyDown={linkKey} onClick={() => void open(`#/vouchers/${r.voucher_id}`)}>{r.label}</a> : r.label) },
    { key: "amount", title: "Số tiền", align: "right", width: 130, render: (r) => money(r.amount) },
    { key: "status", title: "Trạng thái", width: 120, render: (r) => (r.kind === "invoice" ? "Hóa đơn chờ nhập" : <span className={"badge " + r.voucher_status}>{VSTATUS[r.voucher_status] ?? r.voucher_status}</span>) },
    { key: "username", title: "Người lập", width: 110 },
    { key: "skill", title: "Kỹ năng", width: 200 },
  ];
  return (
    <div className="listpage">
      <div className="toolbar">
        <label className="chk"><input type="checkbox" checked={only} onChange={(e) => setOnly(e.target.checked)} /> Chỉ chứng từ chưa ghi sổ</label>
        <span className="muted">Trợ lý không ghi sổ. Người hỏi là người lập; chứng từ được duyệt và ghi sổ như mọi chứng từ khác.</span>
      </div>
      <div className="panel"><DataTable cols={cols} rows={rows} rowKey={(r) => String(r.id)} loading={loading} error={error} empty="Chưa có chứng từ nào do trợ lý lập." /></div>
    </div>
  );
}

const TEMPLATE = `---
name: ten-ky-nang
description: Mô tả khi nào dùng kỹ năng này (trợ lý chọn kỹ năng theo mô tả).
allowed-tools: doc_excel tim_tai_khoan tinh_tong lap_nhap_chung_tu
metadata:
  vab-version: "1.0.0"
---
# Tên kỹ năng

## Các bước
1. Đọc tệp đính kèm.
2. Lập bản xem trước; mỗi số tiền ghi rõ ô nguồn.
`;

function SkillDialog({ id, status, onClose }: { id: number | null; status: AiStatus; onClose: () => void }) {
  const [d, setD] = useState<SkillDetail | null>(null);
  const [md, setMd] = useState(TEMPLATE);
  const [scope, setScope] = useState("personal");
  const [err, setErr] = useState("");
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    if (id === null) return;
    api.get<SkillDetail>(`/ai/skills/${id}`).then((x) => { setD(x); setMd(x.skill_md); setScope(x.skill.scope); }, (e) => setErr(errText(e)));
  }, [id]);
  const run = async (fn: () => Promise<unknown>, close = true) => {
    setBusy(true);
    setErr("");
    try {
      await fn();
      if (close) onClose();
    } catch (e) {
      setErr(errLines(e));
    } finally {
      setBusy(false);
    }
  };
  const sk = d?.skill;
  const editable = id === null || !!d?.can_edit;
  const to = (s: string) => run(() => api.post(`/ai/skills/${id}/status`, { to: s }));
  const newVersion = () => {
    const m = /vab-version:\s*"?([0-9.]+)"?/.exec(md);
    const parts = (m?.[1] ?? "1.0.0").split(".").map(Number);
    parts[parts.length - 1] += 1;
    const v = parts.join(".");
    const body = m ? md.replace(m[0], `vab-version: "${v}"`) : md;
    return run(() => api.post("/ai/skills", { scope: sk?.scope === "company" ? "company" : "personal", skill_md: body }));
  };
  const footer = (
    <>
      {editable && <button className="btn primary" disabled={busy} onClick={() => void run(() => (id === null ? api.post("/ai/skills", { scope, skill_md: md }) : api.put(`/ai/skills/${id}`, { scope, skill_md: md })))}>Lưu</button>}
      {sk && d?.can_edit && sk.status === "draft" && <button className="btn" disabled={busy} onClick={() => void to("testing")}>Chạy thử</button>}
      {sk && d?.can_edit && sk.scope === "company" && <button className="btn" disabled={busy} onClick={() => void to("pending")}>Gửi duyệt</button>}
      {sk && d?.can_edit && sk.scope === "personal" && <button className="btn" disabled={busy} onClick={() => void to("active")}>Dùng</button>}
      {sk && sk.status === "pending" && d?.can_approve && <button className="btn primary" disabled={busy} onClick={() => void to("active")}>Duyệt</button>}
      {sk && sk.status === "pending" && d?.can_approve && <button className="btn" disabled={busy} onClick={() => void to("draft")}>Trả lại</button>}
      {sk && sk.status === "active" && !sk.plugin_id && (sk.scope === "personal" || d?.can_approve) && <button className="btn" disabled={busy} onClick={() => void to("retired")}>Ngừng dùng</button>}
      {sk && sk.status === "active" && sk.scope !== "system" && !sk.plugin_id && status.can_create_skill && <button className="btn" disabled={busy} onClick={() => void newVersion()}>Tạo phiên bản mới</button>}
      {sk && <button className="btn" onClick={() => void api.download(`/ai/skills/${sk.id}/export`, `${sk.name}-${sk.version}.zip`).catch((e) => { setErr(errText(e)); })}>Xuất .zip</button>}
      {sk && d?.can_edit && <button className="btn danger" disabled={busy} onClick={() => void askConfirm("Xóa kỹ năng", "Xóa bản kỹ năng đang soạn hoặc chạy thử này?", { ok: "Xóa", danger: true }).then((ok) => { if (ok) void run(() => api.del(`/ai/skills/${sk.id}`)); })}>Xóa</button>}
    </>
  );
  return (
    <Modal wide title={sk ? `${sk.name}@${sk.version} · ${SKILL_STATUS[sk.status]}` : "Soạn kỹ năng"} onClose={onClose} footer={footer}>
      {err && <div className="alert err u-ws-pre-wrap">{err}</div>}
      {d?.errors.map((e) => <div key={e} className="alert err">{e}</div>)}
      {d?.warnings.map((e) => <div key={e} className="alert warn">{e}</div>)}
      <div className="form2">
        <label>Phạm vi</label>
        <select value={scope} disabled={id !== null} onChange={(e) => setScope(e.target.value)} aria-label="Phạm vi">
          <option value="personal">Cá nhân (chỉ bạn dùng)</option>
          <option value="company">Công ty (người có quyền duyệt duyệt trước khi dùng)</option>
          {scope === "system" && <option value="system">Hệ thống</option>}
        </select>
      </div>
      <textarea className="mono u-w-100pc" aria-label="SKILL.md" rows={22} value={md} readOnly={!editable} onChange={(e) => setMd(e.target.value)} />
      {!!d?.files.length && <div className="muted">Tệp kèm: {d.files.map((f) => f.path).join(", ")}</div>}
      <div className="muted">Kỹ năng theo chuẩn Agent Skills: SKILL.md có name, description, allowed-tools; không có thư mục scripts/. Bản Đang dùng không sửa được.</div>
    </Modal>
  );
}

function SkillsView({ status }: { status: AiStatus }) {
  const { data, error, loading, reload } = useLoad(() => api.get<SkillRow[]>("/ai/skills"), []);
  const [open, setOpen] = useState<number | null | undefined>(undefined);
  const [scope, setScope] = useState("personal");
  const [msg, setMsg] = useState("");
  const importZip = async (f: File | undefined) => {
    if (!f) return;
    setMsg("");
    try {
      const r = await api.upload<{ kind: string; skills: string[]; status: string; warnings: string[] }>("/ai/skills/import", f, { scope });
      setMsg(`Đã nhập ${r.kind === "plugin" ? "plugin" : "kỹ năng"} (${r.skills.join(", ")}), trạng thái ${SKILL_STATUS[r.status] ?? r.status}.${r.warnings.length ? " Lưu ý: " + r.warnings.join("; ") : ""}`);
      reload();
    } catch (e) {
      setMsg(errLines(e));
    }
  };
  const cols: Col<SkillRow>[] = [
    { key: "name", title: "Kỹ năng", width: 220, render: (r) => <a className="link" role="button" tabIndex={0} onKeyDown={linkKey} onClick={() => setOpen(r.id)}>{r.name}</a> },
    { key: "version", title: "Phiên bản", width: 80 },
    { key: "scope", title: "Phạm vi", width: 90, render: (r) => SCOPE_LABEL[r.scope] + (r.plugin ? ` · ${r.plugin}` : "") },
    { key: "status", title: "Trạng thái", width: 100, render: (r) => SKILL_STATUS[r.status] ?? r.status },
    { key: "description", title: "Mô tả" },
    { key: "approved_by", title: "Người duyệt", width: 110 },
  ];
  return (
    <div className="listpage">
      <div className="toolbar">
        {status.can_create_skill && <button className="btn primary" onClick={() => setOpen(null)}><Icon name="plus" size={15} /> Soạn kỹ năng</button>}
        {status.can_create_skill && (
          <>
            <select aria-label="Phạm vi nhập" value={scope} onChange={(e) => setScope(e.target.value)}>
              <option value="personal">Nhập cho riêng tôi</option>
              <option value="company">Nhập cho công ty (chờ duyệt)</option>
            </select>
            <label className="btn">Nhập gói .zip<input type="file" accept=".zip" hidden aria-label="Nhập gói kỹ năng" onChange={(e) => void importZip(e.target.files?.[0])} /></label>
          </>
        )}
      </div>
      {msg && <div className="alert u-ws-pre-wrap">{msg}</div>}
      <div className="panel"><DataTable cols={cols} rows={data ?? []} rowKey={(r) => String(r.id)} loading={loading} error={error} onOpen={(r) => setOpen(r.id)} /></div>
      {open !== undefined && <SkillDialog id={open} status={status} onClose={() => { setOpen(undefined); reload(); }} />}
    </div>
  );
}

function PluginsView({ status }: { status: AiStatus }) {
  const { data, error, loading, reload } = useLoad(() => api.get<PluginRow[]>("/ai/plugins"), []);
  const [err, setErr] = useState("");
  const { me } = useApp();
  const set = async (id: number, to: string) => {
    const p = data?.find((x) => x.id === id), on = to === "active";
    if (!(await askWide(on ? "Cho dùng plugin" : "Ngừng dùng plugin", `${on ? "Cho dùng" : "Ngừng dùng"} plugin ${p?.name ?? ""} ${p?.version ?? ""}, ${p?.skills ?? 0} kỹ năng, phạm vi ${(SCOPE_LABEL[p?.scope ?? ""] ?? "").toLowerCase()}.`, { ok: on ? "Cho dùng" : "Ngừng dùng" }))) return;
    try { await api.post(`/ai/plugins/${id}/status`, { to }); reload(); } catch (e) { setErr(errText(e)); }
  };
  const cols: Col<PluginRow>[] = [
    { key: "name", title: "Plugin", width: 200 },
    { key: "version", title: "Phiên bản", width: 80 },
    { key: "scope", title: "Phạm vi", width: 90, render: (r) => SCOPE_LABEL[r.scope] ?? r.scope },
    { key: "status", title: "Trạng thái", width: 100, render: (r) => SKILL_STATUS[r.status] ?? r.status },
    { key: "skills", title: "Số kỹ năng", width: 80, align: "right" },
    { key: "description", title: "Mô tả" },
    {
      key: "act", title: "", width: 220, render: (r) => {
        const may = status.can_approve || (r.scope === "personal" && r.installed_by === me.username);
        return (
          <>
            {may && r.status !== "active" && <button className="btn small" onClick={() => void set(r.id, "active")}>{r.status === "pending" ? "Duyệt" : "Dùng"}</button>}
            {may && r.status === "active" && <button className="btn small" onClick={() => void set(r.id, "retired")}>Ngừng dùng</button>}
            <button className="btn small" onClick={() => void api.download(`/ai/plugins/${r.id}/export`, `${r.name}-${r.version}.zip`).catch((e) => { setErr(errText(e)); })}>Xuất</button>
          </>
        );
      },
    },
  ];
  return (
    <div className="listpage">
      {err && <div className="alert err">{err}</div>}
      <div className="panel"><DataTable cols={cols} rows={data ?? []} rowKey={(r) => String(r.id)} loading={loading} error={error} /></div>
    </div>
  );
}

function MemoryView() {
  const { data, error, reload } = useLoad(() => api.get<Memory>("/ai/memory"), []);
  const [user, setUser] = useState("");
  const [company, setCompany] = useState("");
  const [msg, setMsg] = useState("");
  useEffect(() => { if (data) { setUser(data.user); setCompany(data.company); } }, [data]);
  const save = async (which: "user" | "company") => {
    try {
      await api.put(`/ai/memory/${which}`, { text: which === "user" ? user : company });
      setMsg("Đã lưu ghi nhớ.");
      reload();
    } catch (e) {
      setMsg(errText(e));
    }
  };
  return (
    <div className="listpage">
      {error && <div className="alert err">{error}</div>}
      {msg && <div className="alert">{msg}</div>}
      <div className="panel">
        <div className="panelhead">Ghi nhớ của tôi <span className="muted">{when(data?.user_updated_at ?? "")}</span></div>
        <textarea aria-label="Ghi nhớ của tôi" rows={6} className="u-w-100pc" value={user} onChange={(e) => setUser(e.target.value)} placeholder="Ví dụ: Lương tháng hạch toán ngày cuối tháng; diễn giải viết hoa chữ đầu." />
        <button className="btn" onClick={() => void save("user")}>Lưu</button>
      </div>
      <div className="panel">
        <div className="panelhead">Ghi nhớ của công ty <span className="muted">{when(data?.company_updated_at ?? "")}</span></div>
        <textarea aria-label="Ghi nhớ của công ty" rows={6} className="u-w-100pc" value={company} readOnly={!data?.can_edit_company} onChange={(e) => setCompany(e.target.value)} />
        {data?.can_edit_company && <button className="btn" onClick={() => void save("company")}>Lưu</button>}
      </div>
      <div className="muted">Không ghi mật khẩu, số tài khoản hay thông tin cá nhân vào ghi nhớ; nội dung này gửi kèm mỗi câu hỏi cho mô hình.</div>
    </div>
  );
}

function LogsView() {
  const { data, error, loading } = useLoad(() => api.get<TurnRow[]>("/ai/turns", { limit: 300 }), []);
  const [calls, setCalls] = useState<{ t: TurnRow; calls: ToolCall[] } | null>(null);
  const show = async (t: TurnRow) => setCalls(await api.get<{ turn: TurnRow; calls: ToolCall[] }>(`/ai/turns/${t.id}`).then((x) => ({ t: x.turn, calls: x.calls })));
  const cols: Col<TurnRow>[] = [
    { key: "started_at", title: "Lúc", width: 130, render: (r) => when(r.started_at) },
    { key: "username", title: "Người hỏi", width: 100 },
    { key: "request", title: "Câu hỏi", render: (r) => r.request.slice(0, 120) },
    { key: "skill", title: "Kỹ năng", width: 180 },
    { key: "model", title: "Mô hình", width: 140 },
    { key: "tokens", title: "Token", width: 90, align: "right", render: (r) => String(r.tokens_in + r.tokens_out) },
    { key: "status", title: "Kết quả", width: 90, render: (r) => (r.status === "done" ? "Xong" : r.status === "running" ? "Đang chạy" : r.status === "error" ? "Lỗi" : "Bị bỏ") },
  ];
  return (
    <div className="listpage">
      <div className="panel"><DataTable cols={cols} rows={data ?? []} rowKey={(r) => String(r.id)} loading={loading} error={error} onOpen={(r) => void show(r)} /></div>
      {calls && (
        <Modal wide title={`Lượt ${calls.t.id}: các lần gọi công cụ`} onClose={() => setCalls(null)}>
          {calls.t.error && <div className="alert err">{calls.t.error}</div>}
          <table className="ai-lines">
            <thead><tr><th>#</th><th>Công cụ</th><th>Kết quả</th><th>Tóm tắt</th></tr></thead>
            <tbody>{calls.calls.map((c) => <tr key={c.seq}><td>{c.seq}</td><td>{c.tool}</td><td>{c.ok ? "Được" : "Lỗi"}</td><td>{c.summary}</td></tr>)}</tbody>
          </table>
        </Modal>
      )}
    </div>
  );
}

const AI_FUNCS = FUNCTIONS.filter(([f]) => !["users", "roles", "audit_log", "settings", "period_lock", "period_unlock", "ai_assistant", "ai_skills"].includes(f));

function SettingsView({ onSaved }: { onSaved: () => void }) {
  const { data, error, reload } = useLoad(() => api.get<AiSetting>("/ai/settings"), []);
  const [f, setF] = useState<AiSetting | null>(null);
  const [key, setKey] = useState("");
  const [msg, setMsg] = useState("");
  useEffect(() => { if (data) setF(data); }, [data]);
  if (!f) return <div className="muted">{error || "Đang tải…"}</div>;
  const grant = (fn: string, bit: number) => !!((f.ai_role_grants[fn] ?? 0) & bit);
  const flip = (fn: string, bit: number) => setF({ ...f, ai_role_grants: { ...f.ai_role_grants, [fn]: (f.ai_role_grants[fn] ?? 0) ^ bit } });
  const changed = !!data && (JSON.stringify(f) !== JSON.stringify(data) || !!key);
  const save = async () => {
    const turnOn = f.enabled && (!data?.enabled || f.provider !== data.provider || f.base_url !== data.base_url);
    const to = f.provider === "local" ? `máy chủ nội bộ ${f.base_url || "(chưa có địa chỉ)"}` : `${f.provider === "openai" ? "OpenAI" : "Anthropic"}, ngoài công ty`;
    if (turnOn && !(await askWide("Bật trợ lý AI", `Câu hỏi, tệp đính kèm và số liệu sổ sách mà người hỏi được xem sẽ gửi tới ${to}. Che thông tin cá nhân đang ${f.mask_pii ? "bật" : "tắt: họ tên, số định danh nhân viên cũng được gửi"}.`, { ok: "Lưu và bật" }))) return;
    setMsg("");
    try {
      await api.put("/ai/settings", { ...f, api_key: key });
      setKey("");
      setMsg("Đã lưu cấu hình.");
      reload();
      onSaved();
    } catch (e) {
      setMsg(errText(e));
    }
  };
  const test = async () => {
    setMsg("Đang gọi thử…");
    try {
      const r = await api.post<{ ok: boolean; model: string; message: string }>("/ai/settings/test");
      setMsg(r.ok ? `${r.message} (${r.model})` : r.message);
    } catch (e) {
      setMsg(errText(e));
    }
  };
  return (
    <div className="listpage">
      {msg && <div className="alert">{msg}</div>}
      <div className="panel form2">
        <label>Bật trợ lý</label>
        <label className="chk"><input type="checkbox" checked={f.enabled} onChange={(e) => setF({ ...f, enabled: e.target.checked })} /> Đang bật (bỏ chọn để tắt ngay cho mọi người)</label>
        <label>Nhà cung cấp</label>
        <select aria-label="Nhà cung cấp" value={f.provider} onChange={(e) => setF({ ...f, provider: e.target.value })}>
          <option value="anthropic">Anthropic</option>
          <option value="openai">OpenAI</option>
          <option value="local">Máy chủ nội bộ (tương thích OpenAI)</option>
        </select>
        <label>Địa chỉ máy chủ</label>
        <input aria-label="Địa chỉ máy chủ" value={f.base_url} placeholder={f.provider === "local" ? "http://may-chu-noi-bo:8000/v1" : "Để trống: dùng địa chỉ mặc định"} onChange={(e) => setF({ ...f, base_url: e.target.value })} />
        <label>Mô hình</label>
        <input aria-label="Mô hình" value={f.model} onChange={(e) => setF({ ...f, model: e.target.value })} />
        <label>Khóa API của công ty</label>
        <div>
          <input type="password" aria-label="Khóa API" autoComplete="off" value={key} placeholder={f.has_key ? "Đã có khóa; để trống để giữ" : "Dán khóa API"} onChange={(e) => setKey(e.target.value)} />
          {f.has_key && <button type="button" className="btn small ghost danger" onClick={() => setKey(key === "-" ? "" : "-")}>{key === "-" ? "Giữ khóa đang có" : "Xóa khóa khi lưu"}</button>}
          <div className="muted">Khóa lưu trong dữ liệu kế toán, không bao giờ hiện lại.</div>
        </div>
        <label>Hạn mức token mỗi tháng</label>
        <input aria-label="Hạn mức token" type="number" value={f.monthly_token_quota} onChange={(e) => setF({ ...f, monthly_token_quota: Math.max(0, Number(e.target.value)) })} />
        <label>Số bản nháp tối đa mỗi lượt</label>
        <input aria-label="Số nháp tối đa" type="number" value={f.max_drafts_per_turn} onChange={(e) => setF({ ...f, max_drafts_per_turn: Math.max(0, Number(e.target.value)) })} />
        <label>Che thông tin cá nhân</label>
        <label className="chk"><input type="checkbox" checked={f.mask_pii} onChange={(e) => setF({ ...f, mask_pii: e.target.checked })} /> Che họ tên, số định danh nhân viên trước khi gửi cho mô hình</label>
      </div>
      <div className="panel">
        <div className="panelhead">Vai trò "Trợ lý AI": giới hạn quyền của trợ lý</div>
        <div className="muted">Quyền thực của trợ lý = quyền người hỏi ∩ các ô chọn dưới đây. Trợ lý không bao giờ ghi sổ, xóa hay quản trị.</div>
        <table className="ai-lines">
          <thead><tr><th>Chức năng</th><th>Xem</th><th>Lập nháp</th></tr></thead>
          <tbody>
            {AI_FUNCS.map(([fn, l]) => (
              <tr key={fn}>
                <td>{l}</td>
                <td><input type="checkbox" aria-label={`${l}: Xem`} checked={grant(fn, 1)} onChange={() => flip(fn, 1)} /></td>
                <td><input type="checkbox" aria-label={`${l}: Lập nháp`} checked={grant(fn, 2)} onChange={() => flip(fn, 2)} /></td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      <div className="toolbar">
        <Act note={"Cấu hình trợ lý AI dùng chung cho cả dữ liệu này"}><button className="btn primary" onClick={() => void save()}>Lưu cấu hình</button>
        <button className="btn" disabled={changed} title={changed ? "Gọi thử dùng cấu hình đã lưu. Lưu cấu hình trước." : undefined} onClick={() => void test()}>Gọi thử mô hình</button></Act>
      </div>
    </div>
  );
}
