import { fold } from "../places";
import { useEffect, useMemo, useState } from "react";
import { api, errText } from "../api";
import { RestoreConflict, type UploadOut } from "./OpenBackup";

export interface StartInfo {
  version: string; on_server: boolean; lan: boolean; lan_urls: string[]; can_setup: boolean;
  saved_lan: boolean; saved_port: number; restart_needed: boolean;
  port?: number; default_port?: number; port_warning?: string | null;
  https?: boolean; saved_https?: boolean; fingerprint?: string | null; ca_download?: boolean;
  icon?: number; windows?: boolean; autostart?: boolean;
  https_error?: string | null;
}
export interface ServerBackup { file: string; code: string; name: string | null; size_bytes: number; modified_at: number | null }
export interface SavedServer { url: string; name: string; last_used: number | null }
interface ProbeOut { url: string; version: string; same_version: boolean; own_certificate?: boolean }

const p2 = (n: number) => String(n).padStart(2, "0");
export function when(s: number | null | undefined): string {
  if (!s) return "";
  const d = new Date(s * 1000);
  return `${p2(d.getDate())}/${p2(d.getMonth() + 1)}/${d.getFullYear()} ${p2(d.getHours())}:${p2(d.getMinutes())}`;
}
export function size(b: number | null | undefined): string {
  if (b == null) return "";
  if (b < 1024 * 1024) return `${Math.max(1, Math.round(b / 1024))} KB`;
  return `${(b / 1024 / 1024).toLocaleString("vi-VN", { maximumFractionDigits: 1 })} MB`;
}

function Back({ onBack }: { onBack: () => void }) {
  return <button type="button" className="btn ghost block" onClick={onBack}>Quay lại đăng nhập</button>;
}

export function ServerBackups({ onDone, onBack }: { onDone: (code: string) => void; onBack: () => void }) {
  const [rows, setRows] = useState<ServerBackup[] | null>(null);
  const [err, setErr] = useState("");
  const [busy, setBusy] = useState("");
  const [ask, setAsk] = useState<UploadOut | null>(null);
  const [q, setQ] = useState("");
  useEffect(() => { api.get<ServerBackup[]>("/setup/backups").then(setRows, (e) => { setErr(errText(e)); setRows([]); }); }, []);
  const shown = useMemo(() => {
    const t = fold(q);
    return (rows ?? []).filter((r) => !t || fold(r.code).includes(t) || fold(r.name ?? "").includes(t)).slice(0, 100);
  }, [rows, q]);
  const open = async (r: ServerBackup) => {
    setBusy(r.file); setErr("");
    try {
      const out = await api.post<UploadOut>(`/setup/backups/${encodeURIComponent(r.file)}/open`);
      if (out.status === "conflict") setAsk(out);
      else onDone(out.code);
    } catch (e) { setErr(errText(e)); } finally { setBusy(""); }
  };
  return (
    <section className="startpanel" aria-label="Bản sao lưu trên máy chủ">
      <h2>Khôi phục bản sao lưu</h2>
      <p className="muted small">Các bản trong thư mục sao lưu của máy chủ, mới nhất trước. Bản mở ra không ghi đè dữ liệu đang có trừ khi bạn chọn thay.</p>
      {err && <div className="alert err" role="alert">{err}</div>}
      {ask ? (
        <RestoreConflict ask={ask} onDone={onDone} onCancel={() => setAsk(null)} />
      ) : (
        <>
          {(rows?.length ?? 0) > 8 && <input aria-label="Tìm bản sao lưu" placeholder="Tìm theo tên hoặc mã dữ liệu" value={q} onChange={(e) => setQ(e.target.value)} />}
          {rows === null && <p className="muted">Đang đọc thư mục sao lưu…</p>}
          {rows?.length === 0 && !err && <p className="muted">Máy chủ chưa có bản sao lưu nào.</p>}
          <ul className="startlist">
            {shown.map((r) => (
              <li key={r.file}>
                <div>
                  <b>{r.name ?? r.code}</b> <span className="muted small">({r.code})</span>
                  <div className="muted small">{when(r.modified_at)} · {size(r.size_bytes)}{r.name ? "" : " · máy chủ không còn dữ liệu này"}</div>
                </div>
                <button type="button" className="btn" disabled={!!busy} onClick={() => void open(r)} aria-label={`Mở bản ${r.file}`}>{busy === r.file ? "Đang mở…" : "Mở"}</button>
              </li>
            ))}
          </ul>
        </>
      )}
      <Back onBack={onBack} />
    </section>
  );
}

export const goTo = { open: (url: string) => window.location.assign(url) };

export function ConnectServer({ onBack }: { onBack: () => void }) {
  const [list, setList] = useState<SavedServer[]>([]);
  const [addr, setAddr] = useState("");
  const [name, setName] = useState("");
  const [found, setFound] = useState<ProbeOut | null>(null);
  const [err, setErr] = useState("");
  const [busy, setBusy] = useState(false);
  useEffect(() => { api.get<SavedServer[]>("/start/servers").then(setList, () => setList([])); }, []);
  const check = async (e?: React.FormEvent) => {
    e?.preventDefault();
    setBusy(true); setErr(""); setFound(null);
    try { setFound(await api.post<ProbeOut>("/start/probe", { address: addr })); } catch (e2) { setErr(errText(e2)); } finally { setBusy(false); }
  };
  const go = async (url: string, label: string) => {
    const now = Math.floor(Date.now() / 1000);
    const rest = list.filter((s) => s.url !== url);
    const old = list.find((s) => s.url === url);
    try { await api.put<SavedServer[]>("/start/servers", { servers: [{ url, name: label || old?.name || "", last_used: now }, ...rest].slice(0, 20) }); } catch {  }
    goTo.open(url);
  };
  const drop = async (url: string) => {
    try { setList(await api.put<SavedServer[]>("/start/servers", { servers: list.filter((s) => s.url !== url) })); } catch (e) { setErr(errText(e)); }
  };
  return (
    <section className="startpanel" aria-label="Kết nối máy chủ VAB">
      <h2>Kết nối máy chủ VAB</h2>
      <p className="muted small">Dùng dữ liệu đặt trên một máy khác trong mạng LAN (máy chủ). Máy chủ phải đang chạy VAB và đã bật chia sẻ trong mạng LAN.</p>
      {err && <div className="alert err" role="alert">{err}</div>}
      <form onSubmit={(e) => void check(e)}>
        <label htmlFor="serverAddr">Địa chỉ máy chủ</label>
        <input id="serverAddr" value={addr} onChange={(e) => { setAddr(e.target.value); setFound(null); }} placeholder="ví dụ 192.168.1.10 hoặc ketoan-pc" autoComplete="off" />
        <button className="btn block" disabled={busy || !addr.trim()}>{busy ? "Đang kiểm tra…" : "Kiểm tra kết nối"}</button>
      </form>
      {found && (
        <div className="alert info" role="status">
          <p>Đã thấy máy chủ VAB {found.version} tại {found.url}</p>
          {found.url.startsWith("http:") && <p>Kết nối này không mã hóa: mật khẩu và số liệu đi trong mạng ở dạng đọc được. Bật Mã hóa kết nối (HTTPS) trên máy chủ.</p>}
          {found.own_certificate && <p>Máy chủ dùng chứng chỉ HTTPS riêng của VAB. Trình duyệt sẽ cảnh báo cho tới khi máy này cài chứng chỉ gốc của máy chủ: tải ở {found.url.replace(/^https:/, "http:")}vab-ca.crt, so dấu vân tay với số hiện trên máy chủ rồi cài vào mục Trusted Root Certification Authorities.</p>}
          {!found.same_version && <p>Máy chủ khác phiên bản với chương trình trên máy này. Dữ liệu nằm trên máy chủ nên vẫn dùng được; nên cài cùng phiên bản để hướng dẫn và mẫu in giống nhau.</p>}
          <label htmlFor="serverName">Tên gợi nhớ (không bắt buộc)</label>
          <input id="serverName" value={name} onChange={(e) => setName(e.target.value)} placeholder="ví dụ Máy kế toán trưởng" />
          <button type="button" className="btn primary block" onClick={() => void go(found.url, name.trim())}>Mở máy chủ này</button>
        </div>
      )}
      {list.length > 0 && (
        <>
          <h3>Máy chủ đã dùng</h3>
          <ul className="startlist">
            {list.map((s) => (
              <li key={s.url}>
                <div>
                  <b>{s.name || s.url}</b>
                  <div className="muted small">{s.name ? s.url : ""}{s.last_used ? `${s.name ? " · " : ""}dùng lần cuối ${when(s.last_used)}` : ""}</div>
                </div>
                <span className="rowbtns">
                  <button type="button" className="btn" onClick={() => void go(s.url, s.name)} aria-label={`Mở ${s.name || s.url}`}>Mở</button>
                  <button type="button" className="btn ghost" onClick={() => void drop(s.url)} aria-label={`Bỏ ${s.name || s.url}`}>Bỏ</button>
                </span>
              </li>
            ))}
          </ul>
        </>
      )}
      <p className="muted small">Máy chủ mở trong thẻ này. Muốn quay lại dữ liệu trên máy này thì mở lại VAB.</p>
      <Back onBack={onBack} />
    </section>
  );
}

export function HttpsError({ info }: { info: StartInfo }) {
  if (!info.https_error) return null;
  return <div className="alert err" role="alert">{info.https_error} Máy khác trong mạng chưa vào được. Sửa lỗi này rồi chạy lại VAB.</div>;
}

export function showIcon(n: number) {
  const link = document.querySelector<HTMLLinkElement>("link[rel~='icon']");
  if (link) link.href = `/favicon.svg?v=${n}`;
}

const ICON_NAMES = ["Xanh VAB", "Sổ cái", "Biểu đồ", "Đồng xu", "Bàn tính", "Con dấu"];

export function LanSettings({ info, onSaved, onBack }: { info: StartInfo; onSaved: (i: StartInfo) => void; onBack: () => void }) {
  const [on, setOn] = useState(info.saved_lan);
  const [port, setPort] = useState(String(info.saved_port || info.default_port || 2945));
  const [https, setHttps] = useState(info.saved_https ?? true);
  const [auto, setAuto] = useState(!!info.autostart);
  const [err, setErr] = useState("");
  const [busy, setBusy] = useState(false);
  const [saved, setSaved] = useState(false);
  const [iconMsg, setIconMsg] = useState("");
  const save = async (e: React.FormEvent) => {
    e.preventDefault();
    const p = Number(port);
    if (on && (!Number.isInteger(p) || p < 1024 || p > 65535)) return setErr("Cổng cần là số từ 1024 đến 65535.");
    setBusy(true); setErr("");
    try {
      const body: Record<string, unknown> = { enabled: on, port: on ? p : null, https };
      if (info.windows) body.autostart = auto;
      const i = await api.put<StartInfo>("/start/lan", body);
      setSaved(true); onSaved(i);
    } catch (e2) { setErr(errText(e2)); } finally { setBusy(false); }
  };
  const pick = async (n: number) => {
    setIconMsg(""); setErr("");
    try {
      const i = await api.put<StartInfo>("/start/icon", { icon: n });
      onSaved(i); showIcon(n);
      setIconMsg(info.windows ? "Đã đổi biểu tượng. Lối tắt VAB trên màn hình nền dùng biểu tượng này." : "Đã đổi biểu tượng.");
    } catch (e2) { setErr(errText(e2)); }
  };
  const changed = saved || (info.restart_needed && !info.https_error);
  return (
    <section className="startpanel" aria-label="Chia sẻ trong mạng LAN">
      <h2>Chia sẻ trong mạng LAN</h2>
      <HttpsError info={info} />
      {info.lan ? (
        <div className="alert info">
          <p>Máy này đang là máy chủ VAB. Máy khác trong mạng mở VAB, chọn Kết nối máy chủ và nhập:</p>
          {info.lan_urls.length ? info.lan_urls.map((u) => <p key={u}><b>{u}</b></p>) : <p>địa chỉ IP của máy này và cổng {info.saved_port}</p>}
          {info.https && info.fingerprint && (
            <>
              <p>Kết nối được mã hóa (HTTPS). Dấu vân tay chứng chỉ (SHA-256):</p>
              <p className="fingerprint"><code>{info.fingerprint}</code></p>
              {info.ca_download && <p className="small">Mỗi máy khác cài chứng chỉ gốc một lần để trình duyệt không cảnh báo: mở địa chỉ máy chủ thêm <b>/vab-ca.crt</b> (bắt đầu bằng http://), so dấu vân tay ở trên, rồi cài vào Trusted Root Certification Authorities. <a href="/vab-ca.crt" download>Tải chứng chỉ gốc</a></p>}
            </>
          )}
        </div>
      ) : (
        <p className="muted small">Máy này đang chỉ dùng một mình. Bật chia sẻ để máy khác trong cùng mạng dùng chung dữ liệu đặt trên máy này.</p>
      )}
      {err && <div className="alert err" role="alert">{err}</div>}
      <form onSubmit={(e) => void save(e)}>
        <label className="check"><input type="checkbox" checked={on} onChange={(e) => { setOn(e.target.checked); setSaved(false); }} /> Cho máy khác trong mạng LAN dùng dữ liệu trên máy này</label>
        {on && (
          <>
            <label htmlFor="lanPort">Cổng</label>
            <input id="lanPort" inputMode="numeric" value={port} onChange={(e) => { setPort(e.target.value); setSaved(false); }} />
            <label className="check"><input type="checkbox" checked={https} onChange={(e) => { setHttps(e.target.checked); setSaved(false); }} /> Mã hóa kết nối (HTTPS)</label>
            <ul className="muted small">
              <li>Máy này phải bật và chạy VAB khi người khác làm việc. Không cần mở trình duyệt trên máy này.</li>
              <li>Tường lửa của máy này cần cho phép cổng {port || "đã chọn"}.</li>
              {https
                ? <li>VAB tự tạo chứng chỉ cho máy này; mỗi máy khác cài chứng chỉ gốc một lần. Có chứng chỉ của công ty thì đặt custom.crt và custom.key vào thư mục tls.</li>
                : <li>Dữ liệu đi trong mạng không mã hóa: chỉ tắt HTTPS trong mạng nội bộ tin cậy.</li>}
              <li>Máy khác chỉ chọn dữ liệu và đăng nhập; không tạo dữ liệu, không mở bản sao lưu, không tắt được máy chủ.</li>
            </ul>
          </>
        )}
        {info.windows && (
          <label className="check"><input type="checkbox" checked={auto} onChange={(e) => { setAuto(e.target.checked); setSaved(false); }} /> Chạy VAB ngầm mỗi khi đăng nhập Windows (không mở cửa sổ, không mở trình duyệt)</label>
        )}
        <button className="btn primary block" disabled={busy}>{busy ? "Đang cất…" : "Cất"}</button>
      </form>
      {changed && <div className="alert warn" role="status">Đã cất. Đăng nhập, bấm Thoát VAB ở menu người dùng rồi mở lại VAB để áp dụng.</div>}
      {info.on_server && info.icon != null && (
        <>
          <h3>Biểu tượng VAB</h3>
          <div className="iconpick" role="radiogroup" aria-label="Biểu tượng VAB">
            {ICON_NAMES.map((name, i) => (
              <button key={name} type="button" role="radio" aria-checked={info.icon === i + 1} className={info.icon === i + 1 ? "on" : ""} onClick={() => void pick(i + 1)} title={name}>
                <img src={`/icons/vab-${i + 1}.svg`} alt="" width={40} height={40} />
                <span className="small">{name}</span>
              </button>
            ))}
          </div>
          {iconMsg && <p className="muted small" role="status">{iconMsg}</p>}
        </>
      )}
      <Back onBack={onBack} />
    </section>
  );
}
