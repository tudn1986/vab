import { money, moneyZ } from "../format";
import { CellText } from "./CellText";

export interface ReadRow {
  k: string; item: string; name: string; wh: string; acc: string; accNote: string; unit: string; qty: string; price: string; orig: string; amount: number; disc: number;
  vat: string; vatAmt: number; way: string; dims: { code: string; name: string }[]; cpk: boolean; lot: string; hsd: string; stocked: boolean;
  duties: { nk: number; cbpg: number; ttdb: number; bvmt: number; nkVat: string; nkVatAmt: number };
  out?: string;
}
export type ReadTab = "money" | "stats" | "lots" | "import";

const R = { textAlign: "right" } as const;
const sum = (rows: ReadRow[], f: (r: ReadRow) => number) => rows.reduce((s, r) => s + f(r), 0);
const First = ({ r, i }: { r: ReadRow; i: number }) => <><td className="center muted">{i + 1}</td><td>{r.item || <span className="muted">Dịch vụ</span>}</td><td><CellText>{r.name}</CellText></td></>;
const Head = () => <><th className="center u-w-32">#</th><th className="u-w-120">Mã hàng</th><th>Tên hàng, diễn giải</th></>;

export function TradeRead({ tab, rows, purchase, cur, hasInv, dimLabels }: { tab: ReadTab; rows: ReadRow[]; purchase: boolean; cur: string; hasInv: boolean; dimLabels: string[] }) {
  const disc = rows.some((r) => r.disc), way = purchase && rows.some((r) => r.way), out = purchase && rows.some((r) => r.out);
  if (tab === "money") {
    return (
      <table className="grid pin2" aria-label="Dòng hàng">
        <thead><tr><Head /><th className="u-w-90">Kho</th><th className="u-w-100">{purchase ? "TK Nợ" : "TK doanh thu"}</th><th className="u-w-70">ĐVT</th><th style={{ width: 90, ...R }}>Số lượng</th>{out && <th className="u-w-100 u-ta-right" title="Đã xuất trên số nhập, theo các phiếu xuất kho lập từ chứng từ này">Đã xuất</th>}<th style={{ width: 120, ...R }}>Đơn giá</th>
          {cur && <th style={{ width: 120, ...R }}>Nguyên tệ {cur}</th>}<th style={{ width: 144, ...R }}>Thành tiền</th>{disc && <th style={{ width: 120, ...R }}>Chiết khấu</th>}{way && <th className="u-w-120">Cách ghi</th>}
          {hasInv && <><th className="u-w-80">% thuế</th><th style={{ width: 134, ...R }}>Tiền thuế</th></>}</tr></thead>
        <tbody>
          {rows.map((r, i) => (
            <tr key={r.k}><First r={r} i={i} /><td>{r.wh}</td><td title={r.accNote || undefined}>{r.acc}</td><td>{r.unit}</td><td className="num">{r.qty}</td>{out && <td className="num">{r.out}</td>}<td className="num">{r.price}</td>
              {cur && <td className="num">{r.orig}</td>}<td className="num">{money(r.amount)}</td>{disc && <td className="num">{money(r.disc)}</td>}{way && <td>{r.way}</td>}
              {hasInv && <><td>{r.vat}</td><td className="num">{r.vat ? moneyZ(r.vatAmt) : ""}</td></>}</tr>
          ))}
        </tbody>
        <tfoot><tr><td /><td>Cộng</td><td /><td /><td /><td /><td /><td />{out && <td />}{cur && <td />}<td className="num">{moneyZ(sum(rows, (r) => r.amount))}</td>{disc && <td className="num">{moneyZ(sum(rows, (r) => r.disc))}</td>}{way && <td />}{hasInv && <><td /><td className="num">{moneyZ(sum(rows, (r) => r.vatAmt))}</td></>}</tr></tfoot>
      </table>
    );
  }
  if (tab === "stats") {
    return (
      <table className="grid pin2" aria-label="Thống kê của dòng hàng">
        <thead><tr><Head />{dimLabels.map((l) => <th key={l} className="u-w-140">{l}</th>)}{purchase && <th className="center u-w-110">CP không hợp lý</th>}</tr></thead>
        <tbody>{rows.map((r, i) => <tr key={r.k}><First r={r} i={i} />{r.dims.map((d, j) => <td key={dimLabels[j]} title={d.name || undefined}>{d.code}</td>)}{purchase && <td className="center">{r.cpk ? "Có" : ""}</td>}</tr>)}</tbody>
      </table>
    );
  }
  if (tab === "lots") {
    const ls = rows.map((r, i) => ({ r, i })).filter(({ r }) => r.stocked);
    return (
      <table className="grid pin2" aria-label="Số lô của dòng hàng">
        <thead><tr><Head /><th className="u-w-90">Kho</th><th style={{ width: 100, ...R }}>Số lượng</th><th className="u-w-180">Số lô</th><th className="u-w-120">Hạn dùng</th></tr></thead>
        <tbody>{ls.map(({ r, i }) => <tr key={r.k}><First r={r} i={i} /><td>{r.wh}</td><td className="num">{r.qty}</td><td>{r.lot}</td><td>{r.hsd}</td></tr>)}</tbody>
      </table>
    );
  }
  return (
    <table className="grid pin2" aria-label="Thuế nhập khẩu của dòng hàng">
      <thead><tr><Head />{["Thuế NK", "Thuế CBPG", "Thuế TTĐB", "Thuế BVMT"].map((t) => <th key={t} style={{ width: 130, ...R }}>{t}</th>)}<th className="u-w-90">% GTGT NK</th><th style={{ width: 134, ...R }}>Tiền GTGT NK</th></tr></thead>
      <tbody>{rows.map((r, i) => <tr key={r.k}><First r={r} i={i} /><td className="num">{money(r.duties.nk)}</td><td className="num">{money(r.duties.cbpg)}</td><td className="num">{money(r.duties.ttdb)}</td><td className="num">{money(r.duties.bvmt)}</td><td>{r.duties.nkVat}</td><td className="num">{money(r.duties.nkVatAmt)}</td></tr>)}</tbody>
      <tfoot><tr><td /><td>Cộng</td><td /><td className="num">{moneyZ(sum(rows, (r) => r.duties.nk))}</td><td className="num">{moneyZ(sum(rows, (r) => r.duties.cbpg))}</td><td className="num">{moneyZ(sum(rows, (r) => r.duties.ttdb))}</td><td className="num">{moneyZ(sum(rows, (r) => r.duties.bvmt))}</td><td /><td className="num">{moneyZ(sum(rows, (r) => r.duties.nkVatAmt))}</td></tr></tfoot>
    </table>
  );
}
