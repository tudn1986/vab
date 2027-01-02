import { useRef, useState } from "react";
import { api, errText } from "../api";

export interface UploadOut {
  status: "done" | "conflict"; code: string; name: string; id: string | null;
  vouchers: number; last_voucher_date: string | null; current_vouchers: number | null; current_last_voucher_date: string | null;
}

const day = (s: string | null) => (s ? s.split("-").reverse().join("/") : "chưa có");

export function RestoreConflict({ ask, onDone, onCancel }: { ask: UploadOut; onDone: (code: string) => void; onCancel: () => void }) {
  const [user, setUser] = useState("");
  const [pass, setPass] = useState("");
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState("");
  const choose = async (mode: "keep_both" | "replace") => {
    setBusy(true); setErr("");
    try {
      const r = await api.post<UploadOut>(`/setup/restore/${ask.id}`, { mode, username: user.trim(), password: pass });
      setPass("");
      onDone(r.code);
    } catch (e) { setErr(errText(e)); } finally { setBusy(false); }
  };
  return (
    <div role="group" aria-label="Trùng dữ liệu" className="restoreask">
      {err && <div className="alert err" role="alert">{err}</div>}
      <p>Máy này đã có dữ liệu <b>{ask.name}</b> ({ask.code}).</p>
      <p className="muted small">Trong bản sao lưu: {ask.vouchers} chứng từ, ngày cuối {day(ask.last_voucher_date)}.<br />Đang có: {ask.current_vouchers ?? "?"} chứng từ, ngày cuối {day(ask.current_last_voucher_date)}.</p>
      <button type="button" className="btn primary block" disabled={busy} onClick={() => void choose("keep_both")}>Giữ cả hai</button>
      <p className="muted small">Hoặc thay dữ liệu đang có (được sao lưu trước). Cần tài khoản quản trị của dữ liệu đang có:</p>
      <input aria-label="Tài khoản quản trị" placeholder="Tài khoản quản trị" value={user} onChange={(e) => setUser(e.target.value)} />
      <input aria-label="Mật khẩu quản trị" type="password" placeholder="Mật khẩu" value={pass} onChange={(e) => setPass(e.target.value)} />
      <button type="button" className="btn block" disabled={busy || !user || !pass} onClick={() => void choose("replace")}>Thay dữ liệu đang có</button>
      <button type="button" className="btn ghost block" disabled={busy} onClick={onCancel}>Thôi</button>
    </div>
  );
}

export function OpenBackup({ onDone }: { onDone: (code: string) => void }) {
  const input = useRef<HTMLInputElement>(null);
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState("");
  const [ask, setAsk] = useState<UploadOut | null>(null);
  const [over, setOver] = useState(false);
  const send = async (file?: File | null) => {
    if (!file || busy) return;
    setAsk(null); setBusy(true); setErr("");
    try {
      const r = await api.upload<UploadOut>("/setup/restore", file, { name: file.name });
      if (r.status === "conflict") setAsk(r);
      else onDone(r.code);
    } catch (e) { setErr(errText(e)); } finally { setBusy(false); }
  };
  return (
    <div
      className={"openbackup" + (over ? " over" : "")}
      onDragOver={(e) => { e.preventDefault(); setOver(true); }}
      onDragLeave={() => setOver(false)}
      onDrop={(e) => { e.preventDefault(); setOver(false); void send(e.dataTransfer.files[0]); }}
    >
      {err && <div className="alert err" role="alert">{err}</div>}
      <input ref={input} type="file" accept=".vab" hidden aria-label="Tệp sao lưu" onChange={(e) => { void send(e.target.files?.[0]); e.target.value = ""; }} />
      {!ask && <button type="button" className="btn ghost block" disabled={busy} onClick={() => input.current?.click()}>{busy ? "Đang mở tệp…" : "Mở từ tệp sao lưu (.vab)"}</button>}
      {ask && <RestoreConflict ask={ask} onDone={(code) => { setAsk(null); onDone(code); }} onCancel={() => setAsk(null)} />}
    </div>
  );
}
