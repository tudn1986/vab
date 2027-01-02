import { cellWarn, missWarn, type AccModes } from "../accwarn";
import type { PairFinding } from "../pairs";
import type { StockItem } from "../types";
import { CellText } from "./CellText";
import { Picker, type PickItem } from "./Picker";
import { PostingPreview } from "./PostingPreview";

export interface AccLine { k: string; item: string; desc: string; account: string; stockAcc: string; cogsAcc: string; vatAcc: string; direct: boolean; transit: boolean; nonDed: boolean }

export function TradeAccounts({ purchase, lines, itemOf, stockPick, accPick, cogsPick, vatPick, accOf, hasInv, onLine, path, method, body, modes, findings, onFindings, noOf, warnOf }: {
  purchase: boolean; lines: AccLine[]; itemOf: (c: string) => StockItem | undefined; stockPick: PickItem[]; accPick: PickItem[]; cogsPick: PickItem[]; vatPick: PickItem[];
  accOf: (l: AccLine) => string; hasInv: boolean; onLine: (k: string, p: Partial<AccLine>) => void; path: string; method: "POST" | "PUT"; body: unknown;
  modes: AccModes; findings: PairFinding[]; onFindings: (fs: PairFinding[]) => void;
  noOf: (k: string) => number;
  warnOf: (l: AccLine) => string;
}) {
  const none = <span className="muted small">—</span>;
  return <>
    <table className="grid edit">
      <thead><tr><th className="center u-w-32">#</th><th className="u-w-120">Mã hàng</th><th>Diễn giải</th>
        <th className="u-w-130" title={purchase ? "Bỏ trống là TK kho khai ở thẻ mặt hàng" : "Chỉ cần khi mặt hàng tồn ở nhiều TK kho"}>{purchase ? "TK kho" : "TK kho xuất"}</th>
        <th className="u-w-130">{purchase ? "TK chi phí" : "TK doanh thu"}</th>
        {!purchase && <th className="u-w-130" title="Bỏ trống là TK giá vốn khai ở thẻ mặt hàng">TK giá vốn</th>}
        {purchase && hasInv && <th className="u-w-130" title="Bỏ trống: 1332 khi mua sắm, xây dựng tài sản, 1331 với phần còn lại. Chọn TK chi phí (6427, 811...) khi thuế không được khấu trừ">TK thuế đầu vào</th>}
        {purchase && hasInv && <th className="center u-w-90" title="Tích mà không chọn TK thuế: thuế cộng vào TK Nợ của dòng">Không khấu trừ</th>}
      </tr></thead>
      <tbody>
        {lines.map((l, i) => {
          const it = itemOf(l.item);
          const viaStock = !!l.item && !(purchase && l.direct);
          const n = noOf(l.k);
          const core = (fields: string[], code: string) => (n ? cellWarn(findings, n, fields, code, l.item) : "");
          const own = accOf(l);
          const waiting = purchase && !viaStock && !own;
          return (
            <tr key={l.k}>
              <td className="center muted">{i + 1}</td><td className="muted">{l.item || "—"}</td><td className="muted"><CellText>{l.desc || it?.name || ""}</CellText></td>
              <td>{!viaStock ? none : purchase && l.transit ? <span className="muted">{l.account || "151"}</span>
                : <Picker label={`Dòng ${i + 1}, ${purchase ? "TK kho" : "TK kho xuất"}`} items={stockPick} value={l.stockAcc} placeholder={it?.inventory_account ?? ""} warn={core(["stock"], l.stockAcc || (it?.inventory_account ?? ""))} onChange={(v) => onLine(l.k, { stockAcc: v === it?.inventory_account ? "" : v })} />}</td>
              <td>{purchase && viaStock ? none : <Picker label={`Dòng ${i + 1}, TK ${purchase ? "chi phí" : "doanh thu"} hạch toán`} items={accPick} value={l.account}
                placeholder={own || (!purchase ? "511" : modes.missing === "block" ? "Chọn TK" : `${modes.debit} (tạm)`)}
                warn={warnOf(l) || (waiting ? missWarn(modes, "debit", "TK chi phí") : core([purchase ? "debit" : "credit"], own))} onChange={(v) => onLine(l.k, { account: v })} />}</td>
              {!purchase && <td>{l.item ? <Picker label={`Dòng ${i + 1}, TK giá vốn`} items={cogsPick} value={l.cogsAcc} placeholder={it?.cogs_account ?? "632"} warn={core(["cogs"], l.cogsAcc || (it?.cogs_account ?? "632"))} onChange={(v) => onLine(l.k, { cogsAcc: v === it?.cogs_account ? "" : v })} /> : none}</td>}
              {purchase && hasInv && <td>{l.nonDed ? <span className="muted small" title="Thuế cộng vào TK Nợ của dòng. Bỏ dấu Không khấu trừ để chọn TK thuế riêng">Cộng vào TK Nợ</span> : <Picker label={`Dòng ${i + 1}, TK thuế đầu vào`} items={vatPick} value={l.vatAcc} placeholder={/^(21|241)/.test(l.account) ? "1332" : "1331"} warn={core(["vat"], l.vatAcc || (/^(21|241)/.test(l.account) ? "1332" : "1331"))} onChange={(v) => onLine(l.k, { vatAcc: v })} />}</td>}
              {purchase && hasInv && <td className="center"><input type="checkbox" aria-label={`Dòng ${i + 1}, thuế không khấu trừ`} checked={l.nonDed || (!!l.vatAcc && !l.vatAcc.startsWith("133"))} onChange={(e) => onLine(l.k, { nonDed: e.target.checked, ...(e.target.checked ? {} : { vatAcc: "" }) })} /></td>}
            </tr>
          );
        })}
      </tbody>
    </table>
    <div className="muted small u-p-8">Chữ mờ là tài khoản mặc định theo thẻ mặt hàng hoặc tài khoản ngầm định; bỏ trống thì dùng tài khoản đó. Ô vàng có dấu ! là chỗ cần xem lại, vẫn ghi sổ được.</div>
    <PostingPreview method={method} path={path} body={body} onFindings={onFindings} note="Các vế còn lại của bút toán lấy theo Chưa thanh toán, Tiền mặt, Tiền gửi ở trên." />
  </>;
}
