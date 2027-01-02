import { toast } from "./Toast";
import { useState } from "react";
import { api, errText, reportBranch } from "../api";
import { Icon } from "./Icons";

type Q = Record<string, string | number | undefined>;

export const downloadReport = (kind: string, q: Q, name?: string) =>
  api.download(`/reports/export/${encodeURIComponent(kind)}`, name ?? `${kind}-${q.to ?? ""}.xlsx`, q as Record<string, string>);

export interface TextCol { label: string; numeric?: boolean; width?: number }
const branchNote = () => { const b = reportBranch(); return b ? [`Đang chọn chi nhánh ${b.branch}${b.only ? " (riêng)" : ""}: số lấy từ sổ cái chỉ gồm chi nhánh này; số kho, bảng kê hóa đơn và danh mục là của toàn công ty.`] : []; };
export const exportTable = (t: { title: string; period?: string; form?: string; columns: TextCol[]; rows: { cells: string[]; strong?: boolean }[]; notes?: string[] }, name = "bao-cao.xlsx") =>
  api.download("/reports/export-table", name, undefined, { ...t, notes: [...(t.notes ?? []), ...branchNote()] });

export function ExportButtons({ excel }: { excel?: () => Promise<void> }) {
  const [busy, setBusy] = useState(false);
  const run = async () => {
    if (!excel) return;
    setBusy(true);
    try { await excel(); } catch (e) { toast(errText(e), "err"); } finally { setBusy(false); }
  };
  return (
    <>
      {excel && <button className="btn" disabled={busy} title="Xuất Excel" aria-label={busy ? undefined : "Xuất Excel"} onClick={run}><Icon name="report" size={15} /> {busy ? "Đang xuất…" : <><span className="btnlong">Xuất </span>Excel</>}</button>}
      <button className="btn" aria-label="In, lưu PDF" title="In, hoặc chọn Lưu dưới dạng PDF trong hộp In" onClick={() => window.print()}><Icon name="print" size={15} /> <span>In<span className="btnlong">, lưu PDF</span></span></button>
    </>
  );
}
