import { useRef, useState } from "react";
import { dmy, money, moneyZ } from "../format";
import { useApp } from "../store";
import { FIELD_NAME, basisShort, cellOf, needsPick, ratio, relatedText, shownValue, type FillField, type FormLine, type InvTotals, type SugAnswer, type SugField, type SugLine, type SugOption } from "../suggest";
import type { SuggestState } from "./useSuggest";

export function nextPending(from: HTMLElement) {
  const all = [...(from.closest(".vform") ?? document).querySelectorAll<HTMLElement>("[data-sug-pending]")];
  const after = (x: HTMLElement) => !!(from.compareDocumentPosition(x) & Node.DOCUMENT_POSITION_FOLLOWING);
  const order = [...all.filter(after), ...all.filter((x) => x !== from && !after(x))];
  setTimeout(() => order.find((x) => x.isConnected && x.hasAttribute("data-sug-pending"))?.focus(), 0);
}

export function SuggestBar({ s, count, inv, now, onSeeAll, onDrop, saved }: {
  s?: SuggestState; count: { filled: number; unseen: number }; inv: InvTotals | null; now: InvTotals; onSeeAll: () => void; onDrop?: () => void; saved?: boolean;
}) {
  const off: string[] = [];
  if (inv) {
    if (inv.net !== now.net) off.push(`tiền hàng ${moneyZ(now.net)}, hóa đơn ${moneyZ(inv.net)}`);
    if (inv.disc !== now.disc) off.push(`chiết khấu ${moneyZ(now.disc)}, hóa đơn ${moneyZ(inv.disc)}`);
    if (inv.vat !== null && inv.vat !== now.vat) off.push(`thuế ${moneyZ(now.vat ?? 0)}, hóa đơn ${moneyZ(inv.vat)}`);
  }
  if (!s?.on && !count.filled && !inv) return null;
  return (
    <div className="sugbar" role="status" aria-label="Gợi ý từ các phiếu đã lập">
      {inv && (off.length
        ? <span className="sugdiff">Lệch hóa đơn: {off.join("; ")}</span>
        : <span className="sugok" title={`Tiền hàng ${moneyZ(inv.net)}${inv.disc ? `, chiết khấu ${moneyZ(inv.disc)}` : ""}${inv.vat !== null ? `, thuế ${moneyZ(inv.vat)}` : ""}`}>Khớp hóa đơn</span>)}
      {count.filled > 0 && <span className={count.unseen ? "sugcount" : "muted"}>VAB điền {count.filled} ô, chưa xem {count.unseen}</span>}
      {s?.on && s.busy && !s.answer && <span className="muted">Đang tìm căn cứ ở các phiếu đã lập…</span>}
      {s?.on && s.error && <span className="muted" title={s.error}>Chưa lấy được gợi ý; phiếu vẫn lập bình thường.</span>}
      {s?.on && s.answer && !s.busy && count.filled === 0 && s.answer.mode === "show" && <span className="muted">Mức Chỉ hiện: VAB không điền ô nào.</span>}
      {count.unseen > 0 && <button type="button" className="btn small" onClick={onSeeAll}>Đã xem cả phiếu</button>}
      {count.filled > 0 && onDrop && !saved && <button type="button" className="btn small" onClick={onDrop} title="Xóa các ô VAB đã điền, giữ ô bạn đã gõ">Bỏ ô VAB điền</button>}
      {s?.on && <label className="chk small" title="Chỉ áp dụng cho trình duyệt này; mức chung do kế toán trưởng đặt"><input type="checkbox" checked={s.showOnly} onChange={(e) => s.setShowOnly(e.target.checked)} /> Chỉ hiện, không điền</label>}
    </div>
  );
}

export function SuggestRelated({ a }: { a: SugAnswer | null }) {
  const open = useOpenVoucher();
  const list = a?.related ?? [];
  if (!list.length) return null;
  return (
    <div className={"alert " + (list.some((r) => r.kind !== "cancelled") ? "warn" : "info")} aria-label="Phiếu có thể liên quan">
      {list.slice(0, 5).map((r, i) => <div key={i}>{relatedText(r, dmy)}{r.voucher_id && <> <button type="button" className="linkbtn" onClick={() => open(r)}>Mở phiếu</button></>}</div>)}
    </div>
  );
}

function useOpenVoucher() {
  const { openTrade, openVoucher } = useApp();
  return (v: { voucher_id: string; trade: boolean }) => (v.trade ? openTrade({ kind: "purchase", id: v.voucher_id }) : openVoucher({ type: "PKT", id: v.voucher_id }));
}

export interface RowProps {
  n: number; l: FormLine; s?: SugLine; diffs: string[]; itemUnit: string; units: string[];
  same: number; onSee: (field: string) => void; onPick: (field: string, o: SugOption) => void; onRestore: () => void; onSame: () => void; onFactor: (k: number) => void; onBasis: () => void;
}

export function SuggestRow({ n, l, s, diffs, itemUnit, units, same, onSee, onPick, onRestore, onSame, onFactor, onBasis }: RowProps) {
  const [open, setOpen] = useState("");
  const [k, setK] = useState("");
  const chips: React.ReactNode[] = [];
  const stocked = !!l.item && !l.direct;
  const known = s?.fields ?? [];
  const fields = [...known, ...Object.entries(l.fill ?? {}).filter(([field]) => !known.some((f) => f.field === field)).map(([field, c]): SugField => ({ field, label: "thong_nhat", prefill: true, note: "", options: [{ value: c!.value, name: "", basis: "", count: 0, total: 0, last_date: "", why: "VAB điền từ các phiếu đã lập", evidence: [], hidden: 0 }] }))];
  for (const f of fields) {
    const name = FIELD_NAME[f.field] ?? f.field;
    const fill = l.fill?.[f.field as FillField];
    const o = f.options[0];
    if (fill && fill.state !== "edited") {
      const shown = f.field === "factor" && !o?.name ? `1 ${l.cu} = ${fill.value.replace(".", ",")} ${itemUnit}` : o && o.value === fill.value ? shownValue(f.field, o) : fill.value;
      const at = o && o.value === fill.value ? ratio(o) : "";
      chips.push(fill.state === "new"
        ? <button key={f.field} type="button" className="sug new" data-sug-pending title={`${o?.why ?? ""}. Enter hoặc bấm: đã xem ô này.`} aria-label={`Dòng ${n}, ${name} ${shown}, VAB điền${at ? `, ${at} phiếu` : ""}, chưa xem`}
            onClick={(e) => { nextPending(e.currentTarget); onSee(f.field); }}>{name} <b>{shown}</b>{at && <> · {at}</>}</button>
        : <span key={f.field} className="sug seen" title={o?.why}>{name} {shown} ✓</span>);
      continue;
    }
    if (fill || (l.touched ?? []).includes(f.field) || !f.options.length) continue;
    if (f.field !== "mode" && cellOf(l, f.field)) continue;
    if (f.field === "warehouse" && !stocked) continue;
    if (f.field === "account" && stocked) continue;
    if (f.field === "factor" && !l.item) continue;
    if (f.field === "mode") {
      if (f.options.length === 1 && (o.value === "none" || o.value === cellOf(l, "mode"))) { if (o.value === "none" && !l.item) chips.push(<span key="mode" className="sug info" title={o.why}>Không qua kho</span>); continue; }
      if (!l.item) continue;
    }
    if (needsPick(l, f)) {
      const list = f.options.filter((x) => f.field !== "item" || x.value).slice(0, 3).map((x) => shownValue(f.field, x));
      chips.push(<button key={f.field} type="button" className="sug pick" data-sug-pending aria-expanded={open === f.field} title={f.note} aria-label={`Dòng ${n}, ${name}: cần chọn ${list.join(" hoặc ")}`}
        onClick={() => setOpen(open === f.field ? "" : f.field)}>{name}: chọn <b>{list.join(" hoặc ")}</b></button>);
      if (open === f.field) chips.push(
        <span key={f.field + "-o"} className="sugopts" role="group" aria-label={`Các cách đã ghi của ${name}`}>
          {f.options.map((x) => <button key={x.value} type="button" className="btn small" title={x.why} onClick={(e) => { nextPending(e.currentTarget); setOpen(""); onPick(f.field, x); }}>{shownValue(f.field, x)} · {basisShort(x)}{x.last_date && <> · {dmy(x.last_date)}</>}</button>)}
        </span>);
      continue;
    }
    if (!o.value) continue;
    chips.push(<button key={f.field} type="button" className="sug ref" title={`${o.why}. ${f.note} Bấm để dùng giá trị này.`.replace(/\.\s*\./g, ".")} aria-label={`Dòng ${n}, tham khảo ${name} ${shownValue(f.field, o)}, bấm để dùng`} onClick={() => onPick(f.field, o)}>{name} {shownValue(f.field, o)} · {f.label === "thong_nhat" ? ratio(o) : basisShort(o)}</button>);
  }
  const su = l.seller?.unit ?? "";
  if (l.item && su && itemUnit && l.cf === 1 && su.trim().toLowerCase() !== itemUnit.trim().toLowerCase() && !units.length) {
    const put = () => { const v = Number(k.replace(/\./g, "").replace(",", ".")); if (v > 0) { onFactor(v); setK(""); } };
    chips.push(<span key="k" className="sugfactor">Hóa đơn ghi {su}, mã hàng tính theo {itemUnit}: 1 {su} = <input className="num" aria-label={`Dòng ${n}, 1 ${su} bằng bao nhiêu ${itemUnit}`} value={k} onChange={(e) => setK(e.target.value)} onBlur={put} onKeyDown={(e) => { if (e.key === "Enter") put(); }} /> {itemUnit}</span>);
  }
  for (const h of s?.holds ?? []) chips.push(<span key={h} className="sughold" title="VAB không điền sẵn dòng này">{h}</span>);
  for (const h of s?.notes ?? []) chips.push(<span key={h} className="muted small">{h}</span>);
  if (diffs.length) chips.push(<span key="d" className="sugdiff">Khác hóa đơn: {diffs.join(", ")} <button type="button" className="linkbtn" onClick={onRestore}>Lấy lại</button></span>);
  if (same > 0) chips.push(<button key="same" type="button" className="btn small" onClick={onSame}>Áp cho {same} dòng giống</button>);
  if (s && (s.sources.length > 0 || s.fields.length > 0)) chips.push(<button key="b" type="button" className="linkbtn small" onClick={onBasis}>Căn cứ</button>);
  if (!chips.length) return null;
  return <div className="sugrow">{chips}</div>;
}

export function SuggestBasis({ s, at, name }: { s: SuggestState; at: number; name: string }) {
  const open = useOpenVoucher();
  const file = useRef<HTMLInputElement>(null);
  const a = s.answer;
  const l = a?.lines.find((x) => x.line_no === at) ?? a?.lines[0];
  return (
    <section className="sugbasis" aria-label="Căn cứ gợi ý">
      <div className="vsection">Căn cứ dòng {l?.line_no ?? at}{name ? `: ${name}` : ""}</div>
      {!a && <p className="muted">{s.error ? "Chưa lấy được căn cứ." : "Đang tìm…"}</p>}
      {l?.sources.map((x) => <div key={x} className="small">{x}</div>)}
      {l && !l.sources.length && <p className="muted small">Chưa có phiếu nào ghi cùng hàng, dịch vụ này trong {a!.months} tháng.</p>}
      {l?.holds.map((x) => <div key={x} className="sughold small">Không điền sẵn: {x}</div>)}
      {l?.fields.map((f) => (
        <div key={f.field} className="sugfield">
          <b>{FIELD_NAME[f.field] ?? f.field}</b>{f.note && <span className="muted small"> {f.note}</span>}
          {f.options.map((o) => (
            <div key={o.value} className="sugopt">
              <span>{shownValue(f.field, o)}{o.name && f.field !== "factor" && f.field !== "mode" && o.value ? ` ${o.name}` : ""}</span> <span className="muted small">{o.why}</span>
              {(o.evidence.length > 0 || o.hidden > 0) && (
                <details>
                  <summary className="small">{o.evidence.length + o.hidden} phiếu</summary>
                  {o.evidence.map((e) => (
                    <div key={e.voucher_id + e.line_no} className="small"><button type="button" className="linkbtn" onClick={() => open(e)}>{e.voucher_no}</button> ngày {dmy(e.date)}, dòng {e.line_no}{e.invoice_no && <>, hóa đơn {e.invoice_no}</>}<div className="muted">{e.description}</div></div>
                  ))}
                  {o.hidden > 0 && <div className="muted small">{o.hidden} phiếu thuộc loại bạn không có quyền xem.</div>}
                </details>
              )}
            </div>
          ))}
        </div>
      ))}
      {a && a.maybe.length > 0 && (
        <div className="sugfield">
          <b>Hóa đơn cũ có thể đã ghi ở phiếu không có số hóa đơn</b>
          {a.maybe.slice(0, 8).map((m) => (
            <div key={m.series + m.number + m.voucher_id} className="small">Hóa đơn {m.series} {m.number} ngày {dmy(m.issue_date)}, {money(m.gross_amount)}: có thể là phiếu <button type="button" className="linkbtn" onClick={() => open(m)}>{m.voucher_no}</button> ngày {dmy(m.voucher_date)}{" "}
              <button type="button" className="btn small" title="Chỉ dùng làm căn cứ cho lần lập này, không lưu" onClick={() => s.confirm({ series: m.series, number: m.number, voucher_id: m.voucher_id })}>Đúng</button></div>
          ))}
        </div>
      )}
      <div className="sugfield">
        <b>Hóa đơn cũ cùng nhà cung cấp</b>
        <div className="small">Đang có {s.old.total} hóa đơn trong trình duyệt, {s.old.ready} đã có dòng hàng{a && a.portal.invoices > 0 ? `; nối được ${a.portal.linked} với phiếu, ghép ${a.portal.paired}/${a.portal.lines} dòng` : ""}.</div>
        <div className="sugbtns">
          <button type="button" className="btn small" disabled={!s.old.fetchable} title="Lấy dòng hàng từ Cổng, tối đa 12 hóa đơn gần nhất, theo nhịp gọi đã cấu hình; cần đăng nhập Cổng" onClick={() => void s.fetchOld()}>Tìm hóa đơn cũ cùng NCC{s.old.fetchable ? ` (${s.old.fetchable})` : ""}</button>
          <button type="button" className="btn small" onClick={() => file.current?.click()}>Mở thêm tệp để tra cứu</button>
          <input ref={file} type="file" accept=".json,application/json" hidden aria-label="Tệp dataset để tra cứu" onChange={(e) => { const f = e.target.files?.[0]; e.target.value = ""; if (f) void s.openFile(f); }} />
        </div>
        {s.note && <div className="small muted" role="status">{s.note}</div>}
      </div>
      {a && a.habits.length > 0 && <Habits a={a} />}
    </section>
  );
}

const HABIT: Record<string, string> = { doc_type: "Loại chứng từ", settlement: "Thanh toán", settlement_account: "TK thanh toán, công nợ", vat: "Thuế đầu vào", buyer: "NV mua hàng" };
const VALUE: Record<string, string> = { credit: "ghi nợ", cash: "tiền mặt", bank: "tiền gửi", service: "mua dịch vụ", domestic_stock: "nhập kho", domestic_direct: "không qua kho", import_stock: "nhập khẩu nhập kho", import_direct: "nhập khẩu không qua kho" };
function Habits({ a }: { a: SugAnswer }) {
  return (
    <div className="sugfield">
      <b>Thói quen với nhà cung cấp này</b>
      {a.habits.map((h) => (
        <div key={h.field} className="small">{HABIT[h.field] ?? FIELD_NAME[h.field] ?? h.field}: {VALUE[h.value] ?? h.value}{h.name && h.name !== h.value ? ` ${h.name}` : ""} <span className="muted">{h.total < 3 ? `mới có ${h.total} phiếu` : `${h.count}/${h.total} phiếu`}</span></div>
      ))}
    </div>
  );
}
