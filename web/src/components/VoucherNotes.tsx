import type { Diff } from "../voucherform";
import type { VoucherView } from "../types";

export function CompareNote({ rows, close }: { rows: Diff; close: () => void }) {
  return (
    <div className="alert info">
      <b>Đã tải bản mới nhất.</b> {rows.length ? "Phần bạn đang gõ khác bản này ở các chỗ dưới đây; gõ lại chỗ nào còn cần." : "Phần bạn đang gõ giống hệt bản này."}
      {rows.length > 0 && (
        <table className="grid compact">
          <thead><tr><th>Mục</th><th>Bạn đang gõ</th><th>Bản mới nhất</th></tr></thead>
          <tbody>{rows.map((r) => <tr key={r.label}><td>{r.label}</td><td>{r.mine || "(trống)"}</td><td>{r.now || "(trống)"}</td></tr>)}</tbody>
        </table>
      )}
      <button type="button" className="btn small" onClick={close}>Đã xem</button>
    </div>
  );
}

export const Hint911 = () => (
  <div className="alert info">
    TK 911 thường do VAB tự ghi khi kết chuyển cuối kỳ. Lập ở màn Kết chuyển để đủ tài khoản và không kết chuyển hai lần.{" "}
    <a className="link" href="#/general/closing">Mở Kết chuyển, khóa sổ</a>
  </div>
);

export const pendingOf = (v: VoucherView | null) => v?.pending_account || v?.flags?.find((f) => f.kind === "pending_account")?.detail || "";
export const PendingBadge = ({ detail }: { detail: string }) => <span className="badge draft" title={detail}>Có dòng ở TK chờ</span>;
export const PendingNote = ({ detail }: { detail: string }) => (
  <div className="alert warn">Còn dòng ghi tạm vào TK chờ xử lý ({detail}). Sửa chứng từ, chọn đúng tài khoản cho dòng đó. Còn treo thì VAB nhắc khi khóa kỳ.</div>
);
