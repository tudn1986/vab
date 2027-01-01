import { useEffect, useState } from "react";
import { api, errText, setToken } from "./api";
import type { DataFile, LoginOut, Me } from "./types";
import { ChangePasswordForm } from "./modules/SystemTools";
import { CreateDataForm } from "./CreateData";
import { OpenBackup } from "./components/OpenBackup";
import { ConnectServer, HttpsError, LanSettings, ServerBackups, size, when, type StartInfo } from "./components/StartPanels";
import { resetRegime } from "./regime";

export function Login({ onIn, notice }: { onIn: (me: Me, company: string, data: string) => void; notice?: string }) {
  const [files, setFiles] = useState<DataFile[]>([]);
  const [data, setData] = useState("");
  const [user, setUser] = useState("");
  const [pass, setPass] = useState("");
  const [caps, setCaps] = useState(false);
  const seeCaps = (e: React.KeyboardEvent) => setCaps(e.getModifierState?.("CapsLock") ?? false);
  const [err, setErr] = useState(notice ?? "");
  const [busy, setBusy] = useState(false);
  const [creating, setCreating] = useState(false);
  const [panel, setPanel] = useState<"" | "backups" | "connect" | "lan">("");
  const [info, setInfo] = useState<StartInfo | null>(null);
  useEffect(() => { api.get<StartInfo>("/start/info").then(setInfo, () => setInfo(null)); }, []);
  const [made, setMade] = useState("");
  const [allowSetup, setAllowSetup] = useState(false);
  useEffect(() => {
    fetch("/vab-web/config.json")
      .then((r) => (r.ok ? r.json() : null))
      .then((j: { allow_setup?: boolean } | null) => setAllowSetup(j?.allow_setup === true), () => setAllowSetup(false));
  }, []);
  const loadFiles = (pick?: string) =>
    api.get<DataFile[]>("/data-files").then((f) => { setFiles(f); const p = pick && f.some((x) => x.code === pick) ? pick : f[0]?.code; if (p) setData(p); }, (e) => setErr(errText(e)));
  useEffect(() => { void loadFiles(); }, []);
  const [mustChange, setMustChange] = useState(false);
  const canSetup = allowSetup && (info?.can_setup ?? true);
  const onServer = info?.on_server ?? false;
  const picked = files.find((f) => f.code === data);
  const back = () => setPanel("");
  const opened = (code: string) => { setPanel(""); setErr(""); setMade(""); void loadFiles(code); };
  const enter = async () => {
    const me = await api.get<Me>("/auth/me");
    onIn(me, files.find((f) => f.code === data)?.name ?? data, data);
  };
  const submit = async (e: React.FormEvent) => {
    e.preventDefault();
    setBusy(true);
    setErr("");
    try {
      const r = await api.post<LoginOut>("/auth/login", { data, username: user.trim(), password: pass });
      setToken(r.token);
      resetRegime();
      if (r.must_change_password) { setMustChange(true); return; }
      await enter();
    } catch (e2) {
      setToken(null);
      setErr(errText(e2));
    } finally {
      setBusy(false);
    }
  };
  return (
    <div className="loginpage">
      <div className="loginart">
        <div className="loginbrand"><span className="logo big">V</span> VAB - Phần mềm kế toán miễn phí</div>
      </div>
      {panel === "backups" ? (
        <div className="loginbox"><ServerBackups onBack={back} onDone={opened} /></div>
      ) : panel === "connect" ? (
        <div className="loginbox"><ConnectServer onBack={back} /></div>
      ) : panel === "lan" && info ? (
        <div className="loginbox"><LanSettings info={info} onSaved={setInfo} onBack={back} /></div>
      ) : creating ? (
        <CreateDataForm onCancel={() => setCreating(false)} onDone={(code) => { setCreating(false); setMade(code); setErr(""); void loadFiles(code); }} />
      ) : mustChange ? (
        <div className="loginbox">
          <h2>Đổi mật khẩu</h2>
          <ChangePasswordForm note="Mật khẩu này do quản trị viên cấp hoặc đã hết hạn. Hãy đặt mật khẩu mới trước khi làm việc." onDone={() => void enter().catch((e) => { setMustChange(false); setToken(null); setErr(errText(e)); })} />
        </div>
      ) : (
      <form className="loginbox" onSubmit={submit}>
        <h2>Đăng nhập</h2>
        <PortNotice info={info} />
        {err && <div className="alert err">{err}</div>}
        {made && <div className="alert ok" role="status">Đã tạo dữ liệu {made}. Đăng nhập bằng tài khoản quản trị vừa đặt.</div>}
        <label>Dữ liệu kế toán</label>
        <select id="dataFile" value={data} onChange={(e) => setData(e.target.value)}>
          {files.map((f) => <option key={f.code} value={f.code}>{f.name} ({f.code})</option>)}
        </select>
        {picked && <DataFacts f={picked} />}
        <label>Tên đăng nhập</label>
        <input id="user" value={user} onChange={(e) => setUser(e.target.value)} autoFocus autoComplete="username" />
        <label>Mật khẩu</label>
        <input id="pass" type="password" value={pass} onChange={(e) => setPass(e.target.value)} onKeyDown={seeCaps} onKeyUp={seeCaps} onBlur={() => setCaps(false)} aria-describedby={caps ? "capsNote" : undefined} autoComplete="current-password" />
        {caps && <p id="capsNote" className="alert warn" role="status">Caps Lock đang bật.</p>}
        <fieldset className="skinpick" disabled>
          <legend>Giao diện</legend>
          <label className="on"><span>VAB Modern<small>Giao diện mới</small></span></label>
        </fieldset>
        <button className="btn primary block" disabled={busy || !data}>{busy ? "Đang vào…" : "Đăng nhập"}</button>
        {files.length === 0 && !err && <p className="muted small">Chưa có dữ liệu kế toán. Tạo dữ liệu đầu tiên để bắt đầu.</p>}
        <div className="startactions" role="group" aria-label="Việc khác với dữ liệu">
          {canSetup ? (
            <button type="button" id="newData" className="btn ghost block" onClick={() => setCreating(true)}>Tạo dữ liệu kế toán mới</button>
          ) : (
            <p className="muted small" id="newDataHint">{info && !info.on_server && info.lan ? "Dữ liệu kế toán mới, bản sao lưu do người quản trị mở trên máy chủ VAB." : "Dữ liệu kế toán mới (chế độ TT 99, TT 133 hoặc TT 58) do quản trị viên tạo ở lõi VAB."}</p>
          )}
          {canSetup && <OpenBackup onDone={opened} />}
          {canSetup && onServer && <button type="button" id="serverBackups" className="btn ghost block" onClick={() => setPanel("backups")}>Khôi phục bản sao lưu trên máy này</button>}
          {onServer && <button type="button" id="connectServer" className="btn ghost block" onClick={() => setPanel("connect")}>Kết nối máy chủ VAB khác</button>}
        </div>
        {info && <ServerBar info={info} onLan={() => setPanel("lan")} />}
      </form>
      )}
    </div>
  );
}

function PortNotice({ info }: { info: StartInfo | null }) {
  const locPort = typeof window !== "undefined" ? window.location.port : "";
  const actual = info?.port && info.port > 0 ? info.port : 0;
  const shown = locPort || (actual ? String(actual) : String(info?.default_port ?? 2945));
  return (
    <>
      <p className="portinfo" id="portInfo" role="status">Cổng sử dụng: <b>{shown}</b></p>
      {info?.port_warning && <div className="alert warn" id="portWarning" role="alert">{info.port_warning}</div>}
    </>
  );
}

const DAY = 86_400;

function DataFacts({ f }: { f: DataFile }) {
  if (f.size_bytes == null && f.modified_at == null) return null;
  const now = Date.now() / 1000;
  const stale = f.modified_at != null && (f.last_backup_at == null ? true : f.modified_at - f.last_backup_at > 7 * DAY && now - f.last_backup_at > 7 * DAY);
  return (
    <p className={"small " + (stale ? "warntext" : "muted")} id="dataFacts">
      {f.modified_at ? `Ghi lần cuối ${when(f.modified_at)}` : ""}{f.size_bytes != null ? ` · ${size(f.size_bytes)}` : ""}
      {" · "}{f.last_backup_at ? `sao lưu lần cuối ${when(f.last_backup_at)}` : "chưa có bản sao lưu trên máy chủ"}
    </p>
  );
}

function ServerBar({ info, onLan }: { info: StartInfo; onLan: () => void }) {
  if (!info.on_server) {
    return <p className="serverbar muted small" id="serverBar">Máy chủ VAB {info.version} tại {window.location.host}</p>;
  }
  return (
    <div className="serverbar small" id="serverBar">
      <HttpsError info={info} />
      <span className="muted">{info.lan ? `Đang chia sẻ trong mạng LAN${info.lan_urls[0] ? `: ${info.lan_urls[0]}` : ""}` : "Chỉ dùng trên máy này"} · VAB {info.version}</span>
      <button type="button" className="btn ghost" onClick={onLan}>{info.lan ? "Thiết lập LAN" : "Chia sẻ trong mạng LAN"}</button>
      {info.restart_needed && !info.https_error && <span className="warntext"> Chạy lại VAB để áp dụng thiết lập LAN.</span>}
    </div>
  );
}
