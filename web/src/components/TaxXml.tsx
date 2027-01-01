import { useEffect, useState } from "react";
import { api, errText } from "../api";
import { Icon } from "./Icons";
import { Modal } from "./Modal";

const SIGNER_KEY = "vab.tax.signer";

export function TaxXmlButton({ kind, q, name, disabled, why }: { kind: "gtgt01" | "tndn03"; q: Record<string, string>; name: string; disabled?: boolean;  why?: string }) {
  const [open, setOpen] = useState(false);
  return (
    <>
      <button className="btn" disabled={disabled} title={why} onClick={() => setOpen(true)}><Icon name="down" size={14} /> Xuất XML (HTKK)</button>
      {open && <TaxXmlDialog kind={kind} q={q} name={name} onClose={() => setOpen(false)} />}
    </>
  );
}

function TaxXmlDialog({ kind, q, name, onClose }: { kind: string; q: Record<string, string>; name: string; onClose: () => void }) {
  const [signer, setSigner] = useState(() => localStorage.getItem(SIGNER_KEY) ?? "");
  useEffect(() => {
    void api.get<{ value: string }>("/settings/app/tax_xml_signer").then((r) => { if (r.value) { const v = JSON.parse(r.value) as string; if (typeof v === "string" && v) setSigner(v); } }).catch(() => undefined);
  }, []);
  const [times, setTimes] = useState("0");
  const [err, setErr] = useState("");
  const [busy, setBusy] = useState(false);
  const go = async () => {
    setErr(""); setBusy(true);
    try {
      localStorage.setItem(SIGNER_KEY, signer.trim());
      void api.put("/settings/app/tax_xml_signer", { value: JSON.stringify(signer.trim()) }).catch(() => undefined);
      await api.download(`/reports/tax-xml/${kind}`, name, { ...q, signer: signer.trim(), times });
      onClose();
    } catch (e) { setErr(errText(e)); } finally { setBusy(false); }
  };
  return (
    <Modal guard={false} title="Xuất tệp XML tờ khai" onClose={onClose} footer={<><div className="spacer" /><button className="btn ghost" onClick={onClose}>Đóng</button><button className="btn primary" disabled={busy} onClick={go}>Tải tệp XML</button></>}>
      {err && <div className="alert err">{err}</div>}
      <div className="form2">
        <label>Người ký</label><input value={signer} onChange={(e) => setSigner(e.target.value)} placeholder="Họ tên người đại diện theo pháp luật" />
        <label>Loại tờ khai</label>
        <select value={times} onChange={(e) => setTimes(e.target.value)}>
          <option value="0">Tờ khai lần đầu</option>
          {[1, 2, 3, 4, 5].map((n) => <option key={n} value={String(n)}>Khai bổ sung lần {n}</option>)}
        </select>
      </div>
      <div className="alert info">Tệp XML lấy đúng số đang xem, gồm cả số bạn đã sửa tay. VAB chỉ hỗ trợ tổng hợp số liệu, người lập chịu trách nhiệm tính chính xác của số liệu báo cáo thuế.</div>
      <div className="alert warn">Tệp XML là bản nháp theo bố cục HTKK, chưa đối chiếu lược đồ của Tổng cục Thuế. Mở tệp bằng HTKK hoặc iTaxViewer, kiểm tra từng chỉ tiêu rồi mới nộp trên cổng thuế điện tử. VAB không nộp tờ khai thay bạn.</div>
    </Modal>
  );
}
