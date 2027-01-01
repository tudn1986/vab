import { useState } from "react";
import type { PickApi } from "../columnpick";
import { Modal } from "./Modal";

export function useColumnPick() {
  const [api, setApi] = useState<PickApi | null>(null);
  const [host] = useState(() => ({ set: setApi }));
  return { api, host };
}

export function ColumnDialog({ api, onClose }: { api: PickApi; onClose: () => void }) {
  return (
    <Modal guard={false} title="Cột hiển thị" onClose={onClose} footer={<><button className="btn ghost" onClick={api.reset}>Hiện đủ cột</button><button className="btn primary" onClick={onClose}>Đóng</button></>}>
      <div className="colpick">{api.cols.map((c) => <label key={c.key} title={c.must ? "Cột bắt buộc, không ẩn được" : undefined}><input type="checkbox" checked={c.on} disabled={c.must} onChange={() => api.toggle(c.key)} /> {c.title}</label>)}</div>
      <p className="muted small">Lựa chọn nhớ theo tài khoản của bạn. Tệp Excel và bản in vẫn đủ cột.</p>
    </Modal>
  );
}
