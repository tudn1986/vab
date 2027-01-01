import { useState, type FormEvent } from "react";
import { api, errText, setToken } from "../api";
import type { LoginOut } from "../types";

export function ReLogin({ data, username, onDone, onLogout }: { data: string; username: string; onDone: () => void; onLogout: () => void }) {
  const [pass, setPass] = useState("");
  const [err, setErr] = useState("");
  const [busy, setBusy] = useState(false);
  const submit = async (e: FormEvent) => {
    e.preventDefault();
    if (!pass) return;
    setBusy(true);
    setErr("");
    try {
      const r = await api.post<LoginOut>("/auth/login", { data, username, password: pass });
      setToken(r.token);
      if (r.must_change_password) { onLogout(); return; }
      onDone();
    } catch (x) {
      setErr(errText(x));
    } finally {
      setBusy(false);
    }
  };
  return (
    <div className="overlay ask relogin">
      <form className="modal" role="alertdialog" aria-modal="true" aria-label="Phiên làm việc đã hết hạn" onSubmit={submit}>
        <div className="modalhead"><div className="modaltitle">Phiên làm việc đã hết hạn</div></div>
        <div className="modalbody">
          <p className="u-mt-0">Đăng nhập lại để làm tiếp. Chứng từ đang mở vẫn giữ nguyên; vào lại xong, bấm Cất lần nữa.</p>
          <div className="frow"><label htmlFor="relogin-user">Tên đăng nhập</label><input id="relogin-user" readOnly value={username} /></div>
          <div className="frow"><label htmlFor="relogin-pass">Mật khẩu</label><input id="relogin-pass" className="grow" type="password" autoFocus autoComplete="current-password" value={pass} onChange={(e) => setPass(e.target.value)} /></div>
          {err && <div className="alert err">{err}</div>}
        </div>
        <div className="modalfoot">
          <button type="button" className="btn ghost" onClick={onLogout}>Thoát</button>
          <button type="submit" className="btn primary" disabled={busy || !pass}>{busy ? "Đang vào…" : "Đăng nhập lại"}</button>
        </div>
      </form>
    </div>
  );
}
