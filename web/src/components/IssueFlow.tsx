import { useEffect, useMemo, useState } from "react";
import { api, errText } from "../api";
import { dmy } from "../format";
import { prefillFrom, type IssueSourceRow, type LotBalance, type SlipPrefill, type SourcePick, type StockDocView } from "../stockdoc";
import { Modal } from "./Modal";
import { StockSlipDialog } from "./StockSlip";
import { qtyShow } from "./TradeForm";

export function whyNot(r: IssueSourceRow): string {
  const who = `${r.doc_no}, ${r.item}`;
  if (r.blocked) return `${who}: ${r.blocked}.`;
  if (!(Number(r.remaining) > 0)) return `${who}: đã xuất hết theo phiếu nhập.`;
  if (!(Number(r.suggest) > 0)) return `${who}: phiếu còn ${qtyShow(r.remaining)} nhưng kho chưa có hàng để xuất tại ngày ${dmy(r.date)}, hoặc đã nằm hết ở phiếu xuất nháp.`;
  return "";
}

export function buildPrefill(rows: IssueSourceRow[], wh: string, lots: LotBalance[], other: string[]): SlipPrefill {
  const notes = [...other];
  const picks: SourcePick[] = [];
  for (const r of rows.filter((x) => x.warehouse === wh && !whyNot(x))) {
    let q = Number(r.suggest);
    if (r.lot_no && r.method !== "specific") {
      const have = Number(lots.find((x) => x.item === r.item && x.lot_no === r.lot_no)?.qty ?? 0);
      if (have < q) {
        if (!(have > 0)) { notes.push(`${r.doc_no}, ${r.item}, lô ${r.lot_no}: lô đã hết, VAB bỏ dòng này.`); continue; }
        notes.push(`${r.doc_no}, ${r.item}, lô ${r.lot_no}: lô chỉ còn ${qtyShow(String(have))}, VAB lấy số còn của lô.`);
        q = have;
      }
    }
    picks.push({ row: r, qty: String(Math.round(q * 1e4) / 1e4) });
  }
  return prefillFrom(picks, notes);
}

export function IssueFromReceipts({ keys, onClose, onSaved }: { keys: string[]; onClose: () => void; onSaved?: (v: StockDocView) => void }) {
  const id = keys.join(",");
  const [rows, setRows] = useState<IssueSourceRow[] | null>(null);
  const [err, setErr] = useState("");
  const [wh, setWh] = useState("");
  const [prefill, setPrefill] = useState<SlipPrefill | null>(null);

  useEffect(() => {
    let live = true;
    (async () => {
      const first = await api.get<IssueSourceRow[]>("/stock/issue-sources", { keys: id });
      const date = first.reduce((d, r) => (r.date > d ? r.date : d), "");
      const rs = date ? await api.get<IssueSourceRow[]>("/stock/issue-sources", { keys: id, as_of: date }) : first;
      if (live) setRows(rs);
    })().catch((e: unknown) => { if (live) setErr(errText(e)); });
    return () => { live = false; };
  }, [id]);

  const usable = useMemo(() => (rows ?? []).filter((r) => !whyNot(r)), [rows]);
  const whs = useMemo(() => [...new Set(usable.map((r) => r.warehouse))], [usable]);
  useEffect(() => { if (rows && whs.length === 1) setWh(whs[0]); }, [rows, whs]);

  useEffect(() => {
    if (!rows || !wh) return;
    let live = true;
    const mine = usable.filter((r) => r.warehouse === wh);
    const date = mine.reduce((d, r) => (r.date > d ? r.date : d), "");
    const skipped = rows.map(whyNot).filter(Boolean);
    const elsewhere = whs.filter((w) => w !== wh).map((w) => `${usable.filter((r) => r.warehouse === w).length} dòng ở kho ${w} chưa đưa vào: một phiếu xuất chỉ lấy hàng của một kho, lập phiếu riêng cho kho đó.`);
    api.get<LotBalance[]>("/stock/lot-balance", { as_of: date, warehouse: wh }).catch(() => [] as LotBalance[])
      .then((lots) => { if (live) setPrefill(buildPrefill(rows, wh, lots, [...elsewhere, ...skipped])); });
    return () => { live = false; };
  }, [rows, wh, usable, whs]);

  if (prefill) return <StockSlipDialog kind="issue" prefill={prefill} onClose={onClose} onSaved={onSaved} />;

  const pick = rows && whs.length > 1 && !wh;
  const none = rows && !usable.length;
  return (
    <Modal title="Lập phiếu xuất từ phiếu nhập" onClose={onClose} guard={false}
      footer={<button className="btn ghost" onClick={onClose}>Đóng</button>}>
      {err && <div className="alert err" role="alert">{err}</div>}
      {!rows && !err && <p className="muted">Đang lấy số liệu của phiếu nhập…</p>}
      {pick && (
        <>
          <p className="u-mt-0">Các phiếu nhập có hàng ở nhiều kho. Một phiếu xuất chỉ lấy hàng của một kho: chọn kho lập phiếu trước, kho còn lại lập phiếu riêng.</p>
          <div className="gridbtns">
            {whs.map((w) => <button key={w} className="btn" onClick={() => setWh(w)}>Kho {w}: {usable.filter((r) => r.warehouse === w).length} dòng</button>)}
          </div>
        </>
      )}
      {none && (
        <>
          <p className="u-mt-0">Chưa có dòng hàng nào lấy được để lập phiếu xuất.</p>
          {(rows ?? []).length === 0
            ? <p className="muted small">Phiếu đã chọn không có dòng hàng nhập kho (dịch vụ, hàng dùng ngay, hàng đang đi đường), hoặc phiếu chưa ghi sổ kho.</p>
            : <ul className="small">{(rows ?? []).map(whyNot).filter(Boolean).map((t) => <li key={t}>{t}</li>)}</ul>}
          <p className="muted small u-mb-0">Vẫn muốn xuất thêm: lập phiếu xuất kho rồi bấm Lấy từ phiếu nhập, bỏ dấu Chỉ dòng còn hàng.</p>
        </>
      )}
    </Modal>
  );
}
