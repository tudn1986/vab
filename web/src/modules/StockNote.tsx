import { reportBranch } from "../api";

export function StockBranchNote() {
  const b = reportBranch();
  return b ? <div className="alert info noprint" role="status">Số liệu kho là của toàn công ty, không lọc theo chi nhánh đang chọn. Sổ cái đang lọc theo chi nhánh nên hai bên có thể khác nhau.</div> : null;
}
