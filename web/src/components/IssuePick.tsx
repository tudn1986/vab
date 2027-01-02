import { Fragment, useMemo, useState } from "react";
import { linkKey } from "../a11y";
import { api } from "../api";
import { dmy } from "../format";
import { sourceRoom, type IssueSourceRow, type LinkView, type SourcePick } from "../stockdoc";
import { useApp, useLoad } from "../store";
import { Modal } from "./Modal";
import { Picker } from "./Picker";
import { initRange, RangeBar, type Range } from "./RangeBar";
import { qtyNum, qtyShow, qtyToApi, useStockCatalog } from "./TradeForm";

export const srcId = (s: { key: string; line: number }) => `${s.key}#${s.line}`;

export function useReceiptRows(key: string | null | undefined, as_of?: string): IssueSourceRow[] {
  const q = useLoad(() => (key ? api.get<IssueSourceRow[]>("/stock/issue-sources", { keys: key, as_of }).catch(() => [] as IssueSourceRow[]) : Promise.resolve([] as IssueSourceRow[])), [key, as_of]);
  return q.data ?? [];
}

export const outText = (r: Pick<IssueSourceRow, "issued" | "received">) => `${qtyShow(r.issued) || "0"}/${qtyShow(r.received) || "0"}`;

interface PickProps {
  warehouse?: string;
  asOf?: string;
  exceptDoc?: number | null;
  taken?: Set<string>;
  onClose: () => void;
  onPick: (picks: SourcePick[]) => void;
}

export function PickSourcesDialog({ warehouse, asOf, exceptDoc, taken, onClose, onPick }: PickProps) {
  const { objects } = useApp();
  const cat = useStockCatalog();
  const [range, setRange] = useState<Range>(() => initRange("month"));
  const [wh, setWh] = useState(warehouse ?? "");
  const [partner, setPartner] = useState("");
  const [item, setItem] = useState("");
  const [open, setOpen] = useState(true);
  const [chosen, setChosen] = useState<Record<string, SourcePick>>({});
  const [err, setErr] = useState("");
  const q = useLoad(() => api.get<IssueSourceRow[]>("/stock/issue-sources", {
    from: range.from, to: range.to, warehouse: wh || undefined, partner: partner || undefined, item: item || undefined, only_open: open ? "1" : undefined,
    as_of: asOf || undefined, except_doc: exceptDoc ?? undefined,
  }), [range.from, range.to, wh, partner, item, open, asOf, exceptDoc]);
  const rows = q.data ?? [];
  const whPick = useMemo(() => cat.warehouses.filter((w) => w.active).map((w) => ({ value: w.code, code: w.code, name: w.name })), [cat.warehouses]);
  const itemPick = useMemo(() => cat.items.filter((i) => i.active).map((i) => ({ value: i.code, code: i.code, name: i.name, hint: i.unit })), [cat.items]);
  const partnerPick = useMemo(() => objects.filter((o) => o.active).map((o) => ({ value: o.code, code: o.code, name: o.name })), [objects]);
  const picks = Object.values(chosen);
  const docs = new Set(picks.map((p) => p.row.key)).size;

  const toggle = (r: IssueSourceRow) => setChosen((c) => {
    const id = srcId(r);
    if (c[id]) { const rest = { ...c }; delete rest[id]; return rest; }
    return { ...c, [id]: { row: r, qty: Number(r.suggest) > 0 ? qtyShow(r.suggest) : "" } };
  });
  const setQty = (r: IssueSourceRow, qty: string) => setChosen((c) => ({ ...c, [srcId(r)]: { row: r, qty } }));

  const ok = () => {
    const bad = picks.find((p) => !(qtyNum(p.qty) > 0));
    if (bad) { setErr(`Nhập số lượng lấy lớn hơn 0 cho ${bad.row.item} của phiếu nhập ${bad.row.doc_no}, hoặc bỏ dấu chọn dòng đó.`); return; }
    const whs = [...new Set(picks.map((p) => p.row.warehouse))];
    if (whs.length > 1) { setErr(`Một phiếu xuất chỉ lấy hàng của một kho. Các dòng đã chọn ở ${whs.join(", ")}: bỏ chọn bớt, rồi lập phiếu riêng cho kho còn lại.`); return; }
    onPick(picks.map((p) => ({ row: p.row, qty: qtyToApi(p.qty) })));
    onClose();
  };

  return (
    <Modal wide="xl" title="Lấy dòng hàng từ phiếu nhập" onClose={onClose} guard={false}
      footer={<><span className="muted small u-mr-auto">Đã chọn {picks.length} dòng, {docs} phiếu nhập</span><button className="btn ghost" onClick={onClose}>Đóng</button>
        <button className="btn primary" disabled={!picks.length} onClick={ok}>Đưa vào phiếu xuất</button></>}>
      {err && <div className="alert err" role="alert">{err}</div>}
      {q.error && <div className="alert err" role="alert">{q.error}</div>}
      <div className="toolbar u-p-0">
        <RangeBar value={range} onChange={setRange} />
      </div>
      <div className="toolbar u-p-0">
        <label className="tlabel">Kho</label>
        <Picker items={whPick} value={wh} label="Lọc theo kho" placeholder="Tất cả kho" onChange={setWh} width={150} />
        <label className="tlabel">Nhà cung cấp</label>
        <Picker items={partnerPick} value={partner} label="Lọc theo nhà cung cấp" placeholder="Tất cả" onChange={setPartner} width={190} />
        <label className="tlabel">Mặt hàng</label>
        <Picker items={itemPick} value={item} label="Lọc theo mặt hàng" placeholder="Tất cả" onChange={setItem} width={190} />
        <label className="chk"><input type="checkbox" checked={open} onChange={(e) => setOpen(e.target.checked)} /> Chỉ dòng còn hàng</label>
      </div>
      <div className="pickgrid">
        <table className="grid compact" aria-label="Dòng nhập có thể lấy hàng">
          <thead><tr>
            <th className="u-w-32" /><th>Phiếu nhập</th><th className="u-w-90">Ngày</th><th className="u-w-60">Kho</th><th>Mã hàng</th><th>Tên hàng</th><th className="u-w-60">ĐVT</th>
            <th className="u-w-90 u-ta-right">Nhập</th><th className="u-w-90 u-ta-right">Đã xuất</th><th className="u-w-110 u-ta-right">Còn của phiếu</th><th className="u-w-110 u-ta-right">Kho xuất được</th><th className="u-w-110 u-ta-right">Lấy</th>
          </tr></thead>
          <tbody>
            {rows.map((r) => {
              const id = srcId(r), on = chosen[id], used = taken?.has(id), off = !!r.blocked || !!used;
              const room = sourceRoom(r), thin = Number(r.available) < room;
              return (
                <Fragment key={id}>
                  <tr className={off ? "muted" : undefined}>
                    <td className="center"><input type="checkbox" aria-label={`Chọn ${r.item} của phiếu ${r.doc_no}`} checked={!!on} disabled={off} onChange={() => toggle(r)} /></td>
                    <td>{r.doc_no}</td><td>{dmy(r.date)}</td><td>{r.warehouse}</td>
                    <td>{r.item}{r.lot_no && <span className="muted small">, lô {r.lot_no}</span>}</td><td>{r.item_name}</td><td>{r.unit}</td>
                    <td className="num">{qtyShow(r.received)}</td>
                    <td className="num" title={Number(r.drafted) > 0 ? `Còn ${qtyShow(r.drafted)} nằm ở phiếu xuất nháp` : undefined}>{qtyShow(r.issued) || "0"}{Number(r.drafted) > 0 && <span className="muted small"> (+{qtyShow(r.drafted)} nháp)</span>}</td>
                    <td className="num">{qtyShow(r.remaining) || "0"}</td>
                    <td className="num"><span className={thin ? "warn" : undefined}>{qtyShow(r.available) || "0"}</span></td>
                    <td className="num">{on
                      ? <input className="num" aria-label={`Số lượng lấy ${r.item} của phiếu ${r.doc_no}`} value={on.qty} onChange={(e) => setQty(r, e.target.value)} />
                      : off ? <span className="small">{r.blocked || "đã có trên phiếu"}</span> : ""}</td>
                  </tr>
                  {!off && thin && (
                    <tr className="pickrow-note"><td /><td colSpan={11} className="small warn">
                      {r.item}: phiếu còn {qtyShow(String(room))} nhưng kho chỉ xuất được {qtyShow(r.available) || "0"}, vì phần chênh đã xuất ở phiếu không gắn liên kết hoặc tồn kho ngày xuất chưa đủ.
                    </td></tr>
                  )}
                </Fragment>
              );
            })}
            {!rows.length && <tr><td colSpan={12} className="muted">{q.loading ? "Đang tải…" : open ? "Không có dòng nhập nào còn hàng theo bộ lọc. Bỏ dấu Chỉ dòng còn hàng hoặc mở rộng kỳ." : "Không có dòng nhập nào theo bộ lọc."}</td></tr>}
          </tbody>
        </table>
      </div>
      <p className="muted small u-mb-0">Còn của phiếu = số nhập trừ số đã xuất qua các phiếu xuất gắn với phiếu này; phiếu xuất cũ chưa gắn không được tính. Kho xuất được là giới hạn chặn thật, tính riêng từng kho và TK kho.</p>
    </Modal>
  );
}

export function LinkedDocs({ docs, mode, onOpen }: { docs: LinkView[]; mode: "issued" | "sources"; onOpen?: (d: LinkView) => void }) {
  if (!docs.length) return null;
  return (
    <div className="linkdocs">
      <b>{mode === "issued" ? "Phiếu xuất đã lập từ phiếu này" : "Lấy hàng từ phiếu nhập"}</b>
      <ul>
        {docs.map((d) => (
          <li key={d.key}>
            {onOpen
              ? <a className="link" role="button" tabIndex={0} onKeyDown={linkKey} onClick={() => onOpen(d)}>{d.doc_no || "(chưa có số)"}</a>
              : <span>{d.doc_no}</span>}
            {" "}ngày {dmy(d.date)}{d.status === "draft" && <> <span className="badge draft">Nháp</span></>}:{" "}
            {d.lines.map((l) => (mode === "issued"
              ? `${l.item} ${qtyShow(l.qty)} ${l.unit}`
              : `dòng ${l.line} lấy ${l.item} ${qtyShow(l.qty)} ${l.unit} từ dòng ${l.source_line}`)).join("; ")}
          </li>
        ))}
      </ul>
    </div>
  );
}

export function ReceiptIssued({ rows, issued, onOpen }: { rows: IssueSourceRow[]; issued: LinkView[]; onOpen?: (d: LinkView) => void }) {
  if (!rows.length && !issued.length) return null;
  const over = rows.filter((r) => Number(r.over) > 0);
  return (
    <div className="issuedbox">
      {!!rows.length && (
        <table className="grid compact" aria-label="Hàng đã xuất của phiếu nhập">
          <thead><tr><th className="u-w-50">Dòng</th><th>Mã hàng</th><th>Tên hàng</th><th className="u-w-70">ĐVT</th><th className="u-w-90 u-ta-right">Nhập</th><th className="u-w-90 u-ta-right">Đã xuất</th><th className="u-w-100 u-ta-right">Đang nháp</th><th className="u-w-110 u-ta-right">Còn của phiếu</th></tr></thead>
          <tbody>{rows.map((r) => (
            <tr key={srcId(r)}><td className="center">{r.line}</td><td>{r.item}</td><td>{r.item_name}</td><td>{r.unit}</td><td className="num">{qtyShow(r.received)}</td>
              <td className="num">{qtyShow(r.issued) || "0"}</td><td className="num">{Number(r.drafted) > 0 ? qtyShow(r.drafted) : ""}</td><td className="num">{qtyShow(r.remaining) || "0"}</td></tr>
          ))}</tbody>
        </table>
      )}
      {!!over.length && <p className="small warn u-mb-0">Đã xuất nhiều hơn số nhập ở {over.map((r) => `${r.item} (thừa ${qtyShow(r.over)})`).join(", ")}: phần thừa lấy từ hàng tồn khác của kho.</p>}
      <LinkedDocs docs={issued} mode="issued" onOpen={onOpen} />
    </div>
  );
}
