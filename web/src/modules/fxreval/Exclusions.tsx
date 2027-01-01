import { useState } from "react";
import { api, errText } from "../../api";
import { askConfirm } from "../../components/Ask";
import { DateInput } from "../../components/DateInput";
import { Modal } from "../../components/Modal";
import { toast } from "../../components/Toast";
import { dmy, minorParse, minorText, moneyZ } from "../../format";
import { useLoad } from "../../store";
import { itemKey, type Line } from "./model";

export interface Exclusion {
  id: number; account_code: string; object_code: string | null; currency: string; fc_excluded: number; conv_kept: number;
  from_date: string; to_date: string | null; reason: string; created_by: string;
}

const title = (l: Line) => `${l.account_code} ${l.object_code ?? ""} ${l.currency}`.replace("  ", " ");

export function ExclusionDialog({ date, lines, canEdit, onClose }: { date: string; lines: Line[]; canEdit: boolean; onClose: (changed: boolean) => void }) {
  const list = useLoad(() => api.get<Exclusion[]>("/fx-revaluation/exclusions"), []);
  const [changed, setChanged] = useState(false);
  const [pick, setPick] = useState("");
  const [fc, setFc] = useState("");
  const [kept, setKept] = useState("");
  const [from, setFrom] = useState(date);
  const [to, setTo] = useState("");
  const [reason, setReason] = useState("");
  const [err, setErr] = useState("");
  const [busy, setBusy] = useState(false);
  const receivables = lines.filter((l) => l.item_class === "receivable" && l.handling !== "advance" && l.fc_net !== 0);
  const line = receivables.find((l) => itemKey(l) === pick);
  const minor = (currency: string) => lines.find((l) => l.currency === currency)?.minor_units ?? 2;

  const add = async () => {
    if (!line) { setErr("Chọn khoản phải thu."); return; }
    const amount = minorParse(fc, line.minor_units);
    if (amount == null || amount <= 0) { setErr("Nhập số nguyên tệ không đánh giá lại."); return; }
    const conv = kept.trim() ? minorParse(kept, 0) : null;
    if (kept.trim() && conv == null) { setErr("Số đồng giữ nguyên chưa đúng."); return; }
    if (!reason.trim()) { setErr("Ghi lý do không đánh giá lại."); return; }
    setBusy(true);
    try {
      await api.post("/fx-revaluation/exclusions", {
        account_code: line.account_code, object_code: line.object_code, currency: line.currency,
        fc_excluded: amount, conv_kept: conv, from_date: from, to_date: to || null, reason: reason.trim(),
      });
      toast("Đã khai phần không đánh giá lại.", "ok");
      setPick(""); setFc(""); setKept(""); setReason(""); setErr(""); setChanged(true);
      list.reload();
    } catch (e) { setErr(errText(e)); }
    finally { setBusy(false); }
  };
  const remove = async (x: Exclusion) => {
    if (!(await askConfirm("Bỏ khai phần không đánh giá lại", `Bỏ khai ${x.account_code} ${x.object_code ?? ""} ${x.currency} từ ngày ${dmy(x.from_date)}. Phiếu chưa ghi sổ sẽ đánh giá cả phần này.`, { ok: "Bỏ khai", danger: true }))) return;
    try { await api.del(`/fx-revaluation/exclusions/${x.id}`); setChanged(true); list.reload(); }
    catch (e) { setErr(errText(e)); }
  };

  const rows = list.data ?? [];
  return (
    <Modal title="Phần không đánh giá lại" wide onClose={() => onClose(changed)} changed={!!(fc.trim() || reason.trim())}
      footer={<>
        <button type="button" className="btn" onClick={() => onClose(changed)}>Đóng</button>
        <div className="spacer" />
        <button type="button" className="btn primary" disabled={busy || !canEdit} title={canEdit ? undefined : "Cần quyền Đánh giá lại ngoại tệ: Sửa."} onClick={() => void add()}>Cất khai báo</button>
      </>}>
      <p className="muted small">Dùng cho phần nợ phải thu đã trích lập dự phòng: giữ nguyên số đồng, không đánh giá lại. Phiếu đã ghi sổ không đổi.</p>
      {(err || list.error) && <div className="alert err" role="alert">{err || list.error}</div>}
      <div className="gridwrap">
        <table className="grid">
          <thead><tr><th>TK</th><th>Đối tượng</th><th className="num">Nguyên tệ</th><th className="num">Số đồng giữ nguyên</th><th>Từ ngày</th><th>Đến ngày</th><th>Lý do</th><th></th></tr></thead>
          <tbody>
            {rows.map((x) => (
              <tr key={x.id}>
                <td>{x.account_code}</td><td>{x.object_code ?? ""}</td>
                <td className="num">{minorText(x.fc_excluded, minor(x.currency))} {x.currency}</td>
                <td className="num">{moneyZ(x.conv_kept)}</td>
                <td>{dmy(x.from_date)}</td><td>{x.to_date ? dmy(x.to_date) : ""}</td><td>{x.reason}</td>
                <td><button type="button" className="btn small" disabled={!canEdit} aria-label={`Bỏ khai ${x.account_code} ${x.object_code ?? ""} ${x.currency}`} onClick={() => void remove(x)}>Bỏ khai</button></td>
              </tr>
            ))}
            {!rows.length && <tr><td colSpan={8} className="muted">{list.loading ? "Đang nạp." : "Chưa khai phần nào."}</td></tr>}
          </tbody>
        </table>
      </div>
      <div className="formsection">Khai thêm</div>
      <div className="form2">
        <label htmlFor="fxx-item">Khoản phải thu</label>
        <select id="fxx-item" value={pick} onChange={(e) => setPick(e.target.value)}>
          <option value="">Chọn khoản</option>
          {receivables.map((l) => <option key={itemKey(l)} value={itemKey(l)}>{title(l)} (còn {minorText(l.fc_net, l.minor_units)})</option>)}
        </select>
        <label htmlFor="fxx-fc">Số nguyên tệ không đánh giá</label>
        <input id="fxx-fc" inputMode="decimal" value={fc} onChange={(e) => setFc(e.target.value)} />
        <label htmlFor="fxx-kept">Số đồng giữ nguyên</label>
        <input id="fxx-kept" inputMode="numeric" value={kept} onChange={(e) => setKept(e.target.value)} placeholder="Bỏ trống: tính theo tỷ giá sổ" />
        <label htmlFor="fxx-from">Từ ngày</label><DateInput id="fxx-from" value={from} onChange={(e) => setFrom(e.target.value)} />
        <label htmlFor="fxx-to">Đến ngày</label><DateInput id="fxx-to" value={to} onChange={(e) => setTo(e.target.value)} />
        <label htmlFor="fxx-reason">Lý do</label><input id="fxx-reason" value={reason} onChange={(e) => setReason(e.target.value)} placeholder="Ví dụ: đã trích lập dự phòng theo biên bản số ..." />
      </div>
    </Modal>
  );
}
