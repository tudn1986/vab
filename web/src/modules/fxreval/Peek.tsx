import { api } from "../../api";
import { dmy, moneyZ, rateText } from "../../format";
import { useLoad } from "../../store";
import { netText, signed, STATUS, type DocRow, type FxDoc } from "./model";

export function Peek({ row }: { row: DocRow }) {
  const r = useLoad(() => api.get<FxDoc>(`/fx-revaluation/docs/${row.id}`), [row.id, row.version, row.status]);
  const d = r.data && r.data.id === row.id ? r.data : null;
  const t = d?.plan.totals;
  const rates = (d?.plan.rates ?? []).filter((x) => x.picked && x.rate);
  const warns: string[] = [];
  if (d?.changed_after) warns.push("Có chứng từ ghi hoặc sửa sau phiếu này làm số dư thay đổi.");
  if (d && d.status !== "posted" && d.plan.block_message) warns.push(d.plan.block_message);
  if (d && d.status !== "posted" && d.plan.rate_conflicts?.length) warns.push("Tỷ giá khác phiếu đã ghi sổ cùng ngày.");
  return (
    <section aria-label="Xem nhanh" className="panel fxr-peek">
      <div className="toolbar"><h3>Xem nhanh {row.doc_no}</h3><span className="muted small">{dmy(row.reval_date)}, {STATUS[row.status] ?? row.status}</span></div>
      {r.error && <div className="alert err">{r.error}</div>}
      {!d && !r.error && <div className="muted fxr-peekbody">Đang nạp.</div>}
      {d && t && (
        <div className="fxr-peekbody">
          {d.legacy
            ? <div>Lần đánh giá lập bằng bản cũ{d.entry_no ? `, bút toán số ${d.entry_no}` : ""}.</div>
            : <div>Đã chọn {t.selected}/{t.selectable} khoản · lãi {moneyZ(t.gain)} · lỗ {moneyZ(t.loss)} · ghi thuần {netText(t.net)}</div>}
          {!!rates.length && <div>Tỷ giá: {rates.map((x) => `${x.currency}${x.account_code ? ` (TK ${x.account_code})` : ""} ${rateText(x.rate)}`).join("; ")}</div>}
          {!!t.skipped && <div>Không chọn {t.skipped} khoản, chênh lệch {signed(t.skipped_diff)}{d.skip_reason ? `; lý do: ${d.skip_reason}` : ""}</div>}
          {warns.map((w) => <div key={w} className="fxr-warn">{w}</div>)}
        </div>
      )}
    </section>
  );
}
