import { useEffect, useState } from "react";
import { api, errText } from "../api";
import { backupAndDownload, backupNow, localName } from "../backup";

export interface BackupConfig { mode: "off" | "hours" | "daily"; every_hours: number; daily_time: string; tz_offset_min: number; copy_dir: string }
interface ConfigOut extends BackupConfig { last_file: string | null; last_at: number | null; error: string | null }

export function AutoBackup({ onMade, refresh }: { onMade: () => void; refresh: number }) {
  const [c, setC] = useState<ConfigOut | null>(null);
  const [busy, setBusy] = useState("");
  const [msg, setMsg] = useState<{ ok: boolean; t: string } | null>(null);
  const load = () => api.get<ConfigOut>("/system/backup-config").then(setC, (e) => setMsg({ ok: false, t: errText(e) }));
  useEffect(() => { void load(); }, [refresh]);
  const run = async (what: string, job: () => Promise<string>) => {
    setBusy(what); setMsg(null);
    try { setMsg({ ok: true, t: await job() }); onMade(); await load(); } catch (e) { setMsg({ ok: false, t: errText(e) }); } finally { setBusy(""); }
  };
  const save = () => {
    if (!c) return;
    const body: BackupConfig = { mode: c.mode, every_hours: c.every_hours, daily_time: c.daily_time, tz_offset_min: -new Date().getTimezoneOffset(), copy_dir: c.copy_dir };
    void run("save", async () => { await api.put("/system/backup-config", body); return "Đã cất cấu hình sao lưu."; });
  };
  const set = (p: Partial<ConfigOut>) => c && setC({ ...c, ...p });
  return (
    <>
      {msg && <div className={`alert ${msg.ok ? "ok" : "err"}`} role="status" style={{ margin: "0 12px" }}>{msg.t}</div>}
      <div className="setsec">
        <h3>Sao lưu thủ công</h3>
        <p className="muted u-m-4-12">
          Sao lưu gần nhất: {c?.last_at ? new Date(c.last_at * 1000).toLocaleString("vi-VN") : "chưa có"}
          {c?.last_file && <span> ({localName(c.last_file)})</span>}
        </p>
        {c?.error && <div className="alert err u-m-0-12">{c.error}</div>}
        <div className="toolbar">
          <button className="btn primary" disabled={!!busy} onClick={() => run("now", async () => `Đã sao lưu: ${localName(await backupNow())}`)}>{busy === "now" ? "Đang sao lưu…" : "Sao lưu ngay"}</button>
          <button className="btn" disabled={!!busy} onClick={() => run("get", async () => `Đã tải về: ${await backupAndDownload()}`)}>{busy === "get" ? "Đang tải…" : "Tải bản sao lưu"}</button>
        </div>
      </div>
      {c && (
        <div className="setsec">
          <h3>Sao lưu tự động</h3>
          <div className="form2" style={{ maxWidth: 560, padding: "0 12px" }}>
            <label htmlFor="bkmode">Thời gian sao lưu</label>
            <select id="bkmode" value={c.mode} onChange={(e) => set({ mode: e.target.value as BackupConfig["mode"] })}>
              <option value="hours">Cách mỗi vài giờ</option>
              <option value="daily">Mỗi ngày vào một giờ</option>
              <option value="off">Tắt</option>
            </select>
            {c.mode === "hours" && <><label htmlFor="bkhours">Số giờ</label><input id="bkhours" type="number" min={1} max={168} value={c.every_hours} onChange={(e) => set({ every_hours: Number(e.target.value) })} /></>}
            {c.mode === "daily" && <><label htmlFor="bktime">Giờ sao lưu</label><input id="bktime" type="time" value={c.daily_time} onChange={(e) => set({ daily_time: e.target.value })} /></>}
            <label htmlFor="bkdir">Thư mục thứ hai (tùy chọn)</label>
            <input id="bkdir" value={c.copy_dir} placeholder="Đường dẫn trên máy chủ, ví dụ E:\\SaoLuuVAB" onChange={(e) => set({ copy_dir: e.target.value })} />
          </div>
          <p className="muted small u-m-4-12">Chỉ tạo bản mới khi dữ liệu có thay đổi. Giữ 10 bản mới nhất và mỗi ngày một bản trong 30 ngày. VAB phải đang chạy vào lúc sao lưu.</p>
          <div className="toolbar"><button className="btn primary" disabled={!!busy} onClick={save}>Cất cấu hình</button></div>
        </div>
      )}
    </>
  );
}
