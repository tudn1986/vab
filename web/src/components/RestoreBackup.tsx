import { useState } from "react";
import { api, errText } from "../api";
import { downloadBackup, parseBackupName } from "../backup";
import { askConfirm } from "./Ask";
import { DataTable } from "./DataTable";
import { Modal } from "./Modal";
import { useLoad } from "../store";

interface BackupFile { file: string; size: number }
interface RestoreOut { code: string; entries: number; audit_events: number }
interface Info { vouchers: number; last_voucher_date: string | null; current_vouchers: number; current_last_voucher_date: string | null }

const p2 = (n: number) => String(n).padStart(2, "0");

export function backupLabel(file: string): string {
  const x = parseBackupName(file);
  if (!x) return file;
  const d = x.at;
  const note = x.note.startsWith("-before-restore") ? " (trước khi phục hồi)" : x.note.startsWith("-before-migrate") ? " (trước khi nâng cấp)" : "";
  return `${p2(d.getDate())}/${p2(d.getMonth() + 1)}/${d.getFullYear()} ${p2(d.getHours())}:${p2(d.getMinutes())}${note}`;
}

export function suggestCode(file: string): string {
  const m = /^(.*)-(\d{8})-(\d{4})(-before-restore)?\.vab$/.exec(file);
  if (!m) return "phuc-hoi";
  return `${m[1]}-ph-${m[2]}${m[3]}`.slice(0, 40);
}

export const validCode = (c: string) => /^[A-Za-z0-9_-]{1,40}$/.test(c);

const size = (n: number) => (n >= 1048576 ? `${(n / 1048576).toLocaleString("vi-VN", { maximumFractionDigits: 1 })} MB` : `${Math.max(1, Math.round(n / 1024))} KB`);
const day = (s: string | null) => (s ? s.split("-").reverse().join("/") : "chưa có");

export function BackupList({ refresh }: { refresh: number }) {
  const list = useLoad(() => api.get<BackupFile[]>("/system/backups"), [refresh]);
  const [pick, setPick] = useState<BackupFile | null>(null);
  const [f, setF] = useState({ code: "", name: "" });
  const [err, setErr] = useState("");
  const [busy, setBusy] = useState(false);
  const [done, setDone] = useState("");
  const [fail, setFail] = useState("");
  const open = (b: BackupFile) => { setPick(b); setErr(""); setF({ code: suggestCode(b.file), name: `Phục hồi bản sao lưu ${backupLabel(b.file)}` }); };
  const back = async (b: BackupFile) => {
    setFail(""); setBusy(true);
    try {
      const i = await api.get<Info>(`/system/backups/${encodeURIComponent(b.file)}/info`);
      const lost = i.current_vouchers - i.vouchers;
      const text = `Bản ${backupLabel(b.file)} có ${i.vouchers} chứng từ, ngày cuối ${day(i.last_voucher_date)}. Dữ liệu đang dùng có ${i.current_vouchers} chứng từ, ngày cuối ${day(i.current_last_voucher_date)}.`
        + (lost > 0 ? ` Sẽ bớt ${lost} chứng từ.` : "")
        + " Mọi thay đổi sau thời điểm sao lưu sẽ không còn. VAB tự giữ bản hiện tại trước, và mọi người phải đăng nhập lại.";
      if (!(await askConfirm("Quay về bản sao lưu này?", text, { ok: "Quay về bản này", danger: true }))) return;
      await api.post("/system/restore", { file: b.file });
      await askConfirm("Đã quay về bản sao lưu", "Đăng nhập lại để tiếp tục.", { ok: "Đăng nhập lại" });
      location.reload();
    } catch (e) { setFail(errText(e)); } finally { setBusy(false); }
  };
  const get = async (b: BackupFile) => { setFail(""); try { await downloadBackup(b.file); } catch (e) { setFail(errText(e)); } };
  const run = async () => {
    if (!pick) return;
    if (!validCode(f.code)) { setErr("Mã dữ liệu mới chỉ gồm chữ, số, dấu - và _ (tối đa 40 ký tự)."); return; }
    if (!f.name.trim()) { setErr("Nhập tên dữ liệu mới."); return; }
    setBusy(true); setErr("");
    try {
      const r = await api.post<RestoreOut>("/system/backups/restore-copy", { file: pick.file, new_code: f.code, new_name: f.name.trim() });
      setDone(`Đã phục hồi thành dữ liệu mã ${r.code} (đã kiểm tra ${r.entries.toLocaleString("vi-VN")} bút toán, sổ sách toàn vẹn). Để mở, đăng xuất rồi chọn dữ liệu ${r.code} ở màn hình đăng nhập.`);
      setPick(null);
    } catch (e) { setErr(errText(e)); } finally { setBusy(false); }
  };
  return (
    <>
      {done && <div className="alert ok u-m-0-12">{done}</div>}
      {fail && <div className="alert err u-m-0-12" role="alert">{fail}</div>}
      <DataTable<BackupFile>
        cols={[
          { key: "t", title: "Thời điểm sao lưu", width: 220, render: (r) => backupLabel(r.file) },
          { key: "f", title: "Tệp", render: (r) => <span className="muted">{r.file}</span> },
          { key: "s", title: "Dung lượng", width: 100, align: "right", render: (r) => size(r.size) },
          { key: "a", title: "", width: 380, render: (r) => <>
            <button className="btn small" disabled={busy} onClick={() => back(r)}>Quay về bản này</button>
            <button className="btn ghost small" onClick={() => get(r)}>Tải về</button>
            <button className="btn ghost small" onClick={() => open(r)}>Phục hồi thành dữ liệu mới</button>
          </> },
        ]}
        rows={list.data ?? []} rowKey={(r) => r.file} loading={list.loading} error={list.error} empty="Chưa có bản sao lưu nào của dữ liệu này." />
      {pick && (
        <Modal guard={false} title="Phục hồi bản sao lưu" onClose={() => setPick(null)} footer={<><button className="btn ghost" onClick={() => setPick(null)}>Đóng</button><button className="btn primary" data-nosave="" disabled={busy} onClick={run}>{busy ? "Đang phục hồi…" : "Phục hồi"}</button></>}>
          {err && <div className="alert err" role="alert">{err}</div>}
          <p className="muted">Bản sao lưu {backupLabel(pick.file)} được phục hồi thành một dữ liệu kế toán mới. Dữ liệu đang dùng giữ nguyên. VAB kiểm tra toàn vẹn bản phục hồi trước khi đưa vào danh sách dữ liệu.</p>
          <div className="form2">
            <label>Mã dữ liệu mới (*)</label><input aria-label="Mã dữ liệu mới" value={f.code} onChange={(e) => setF({ ...f, code: e.target.value.trim() })} />
            <label>Tên dữ liệu mới (*)</label><input aria-label="Tên dữ liệu mới" value={f.name} onChange={(e) => setF({ ...f, name: e.target.value })} />
          </div>
        </Modal>
      )}
    </>
  );
}
