import { Act } from "../components/Act";
import { DateInput } from "../components/DateInput";
import { useMemo, useState } from "react";
import { api, ApiError, errText } from "../api";
import { askConfirm } from "../components/Ask";
import { Picker } from "../components/Picker";
import { dmy, isoToday, minorParse, minorText, moneyZ, parseMoney } from "../format";
import { useCurrencies } from "../fx";
import { useApp, useLoad } from "../store";
import type { DebtDoc, DebtDocs, OffsetRow } from "../types";
import { partnerPick, type Side } from "./Adjust";

export const docLabel = (d: DebtDoc) =>
  d.invoice_no && d.voucher_no ? `${d.voucher_no} (HĐ ${d.invoice_no})` : d.invoice_no ? `HĐ ${d.invoice_no}` : d.voucher_no || d.memo;

export function pairUp(raises: { ref: string; amount: number }[], settles: { ref: string; amount: number }[]) {
  const r = raises.map((x) => ({ ...x }));
  const out: { raise_ref: string; settle_ref: string; amount: number }[] = [];
  let i = 0;
  for (const s of settles) {
    let left = s.amount;
    while (left > 0 && i < r.length) {
      const take = Math.min(left, r[i].amount);
      if (take > 0) out.push({ raise_ref: r[i].ref, settle_ref: s.ref, amount: take });
      left -= take;
      r[i].amount -= take;
      if (r[i].amount <= 0) i++;
    }
  }
  return out;
}

const foreign = (d: DebtDoc) => !!d.currency && d.open_original != null;
const left = (d: DebtDoc) => (foreign(d) ? d.open_original ?? 0 : d.open);

export function DocOffsetView({ side }: { side: Side }) {
  const { objects, leafAccounts, bump } = useApp();
  const sale = side === "sale";
  const partners = useMemo(() => partnerPick(objects, sale ? "customer" : "supplier"), [objects, sale]);
  const root = sale ? "131" : "331";
  const accPick = useMemo(() => leafAccounts.filter((a) => a.code.startsWith(root)).map((a) => ({ value: a.code, code: a.code, name: a.name })), [leafAccounts, root]);
  const [accSel, setAcc] = useState("");
  const account = accSel || accPick[0]?.value || root;
  const [partner, setPartner] = useState("");
  const [date, setDate] = useState(isoToday());
  const [pickR, setPickR] = useState<Record<string, number>>({});
  const [pickS, setPickS] = useState<Record<string, number>>({});
  const [err, setErr] = useState("");
  const [done, setDone] = useState("");
  const [busy, setBusy] = useState(false);
  const [n, setN] = useState(0);
  const { minorOf } = useCurrencies();
  const show = (d: DebtDoc, v: number) => (foreign(d) ? `${minorText(v, minorOf(d.currency ?? ""))} ${d.currency}` : moneyZ(v));

  const load = useLoad(async () => {
    if (!partner) return null;
    const [docs, list] = await Promise.all([
      api.get<DebtDocs>("/partners/open-docs", { account, object: partner, as_of: date }),
      api.get<OffsetRow[]>("/partners/offsets", { account, object: partner }),
    ]);
    return { docs, list };
  }, [partner, date, account, n]);
  const raises = (load.data?.docs.raises ?? []).filter((d) => d.open > 0);
  const settles = (load.data?.docs.settles ?? []).filter((d) => d.open > 0);
  const list = load.data?.list ?? [];
  const sumR = Object.values(pickR).reduce((s, v) => s + v, 0);
  const sumS = Object.values(pickS).reduce((s, v) => s + v, 0);
  const reset = () => { setPickR({}); setPickS({}); };
  const kinds = [...new Set([...raises.filter((d) => pickR[d.doc_ref] > 0), ...settles.filter((d) => pickS[d.doc_ref] > 0)].map((d) => (foreign(d) ? d.currency ?? "" : "")))];
  const cur = kinds.length === 1 ? kinds[0] : "";
  const sum = (v: number) => (cur ? `${minorText(v, minorOf(cur))} ${cur}` : moneyZ(v));
  const refresh = () => { reset(); setN((x) => x + 1); bump(); };

  const save = async () => {
    setErr(""); setDone("");
    const over = [...raises.filter((d) => (pickR[d.doc_ref] ?? 0) > left(d)), ...settles.filter((d) => (pickS[d.doc_ref] ?? 0) > left(d))][0];
    if (over) { setErr(`Số đối trừ của ${docLabel(over)} lớn hơn số còn lại ${show(over, left(over))}.`); return; }
    if (sumR <= 0 || sumS <= 0) { setErr(`Chọn ít nhất một hóa đơn và một chứng từ ${sale ? "thu tiền" : "trả tiền"} để đối trừ.`); return; }
    if (kinds.length > 1) { setErr("Chỉ đối trừ các chứng từ cùng một loại tiền với nhau."); return; }
    if (sumR !== sumS) { setErr(`Tổng hai bên phải bằng nhau: hóa đơn ${sum(sumR)}, thanh toán ${sum(sumS)}.`); return; }
    const matched = pairUp(
      raises.filter((d) => pickR[d.doc_ref] > 0).map((d) => ({ ref: d.doc_ref, amount: pickR[d.doc_ref] })),
      settles.filter((d) => pickS[d.doc_ref] > 0).map((d) => ({ ref: d.doc_ref, amount: pickS[d.doc_ref] })),
    );
    const pairs = !cur ? matched : matched.map((p) => {
      const r = raises.find((d) => d.doc_ref === p.raise_ref)!;
      return { ...p, original: p.amount, amount: Math.max(1, Math.round((r.open * p.amount) / left(r))) };
    });
    setBusy(true);
    try {
      const rows = await api.post<OffsetRow[]>("/partners/offsets", { account, object_code: partner, date, pairs });
      setDone(`Đã đối trừ ${sum(sumR)} (${rows.length} dòng).`);
      refresh();
    } catch (e) { setErr(errText(e)); } finally { setBusy(false); }
  };

  const auto = async () => {
    setErr(""); setDone("");
    setBusy(true);
    try {
      const rows = await api.post<OffsetRow[]>("/partners/offsets", { account, object_code: partner, date, auto: true });
      setDone(`Đã đối trừ tự động ${moneyZ(rows.reduce((s, r) => s + r.amount, 0))} vào các hóa đơn cũ nhất (${rows.length} dòng).`);
      refresh();
    } catch (e) { setErr(errText(e)); } finally { setBusy(false); }
  };

  const undo = async (r: OffsetRow) => {
    if (!(await askConfirm("Bỏ đối trừ", `Bỏ đối trừ ${moneyZ(r.amount)} giữa ${r.raise_no || "hóa đơn"} và ${r.settle_no || "chứng từ thanh toán"}?`, { ok: "Bỏ đối trừ", danger: true }))) return;
    setErr(""); setDone("");
    try { await api.del(`/partners/offsets/${r.id}`); setDone("Đã bỏ đối trừ."); refresh(); } catch (e) { setErr(errText(e)); }
  };

  const oldCore = load.error && /404|không tìm/i.test(load.error);
  const table = (title: string, rows: DebtDoc[], pick: Record<string, number>, set: (p: Record<string, number>) => void) => (
    <div className="gridwrap" style={{ flex: 1, minWidth: 0 }}>
      <div className="gridnote u-fw-600">{title}</div>
      <table className="grid">
        <thead><tr>
          <th className="center u-w-34"><input type="checkbox" aria-label={`Chọn tất cả ${title}`} checked={rows.length > 0 && rows.every((d) => pick[d.doc_ref])} onChange={(e) => set(e.target.checked ? Object.fromEntries(rows.map((d) => [d.doc_ref, left(d)])) : {})} /></th>
          <th className="u-w-92">Ngày</th><th>Chứng từ</th>
          <th className="u-w-110 u-ta-right">Số tiền</th><th className="u-w-110 u-ta-right">Còn lại</th>
          <th className="u-w-120 u-ta-right">Đối trừ</th>
        </tr></thead>
        <tbody>
          {rows.map((d) => (
            <tr key={d.doc_ref}>
              <td className="center"><input type="checkbox" aria-label={`Chọn ${docLabel(d)}`} checked={!!pick[d.doc_ref]} onChange={(e) => { const p = { ...pick }; if (e.target.checked) p[d.doc_ref] = left(d); else delete p[d.doc_ref]; set(p); }} /></td>
              <td>{dmy(d.date)}</td>
              <td title={d.memo}>{docLabel(d)}{d.account !== account ? <span className="muted"> ({d.account})</span> : null}</td>
              <td className="num">{moneyZ(d.amount)}</td>
              <td className="num">{moneyZ(d.open)}{foreign(d) ? <div className="muted small">{show(d, left(d))}</div> : null}</td>
              <td><input className="num" aria-label={`Số đối trừ ${docLabel(d)}`} value={!pick[d.doc_ref] ? "" : foreign(d) ? minorText(pick[d.doc_ref], minorOf(d.currency ?? "")) : moneyZ(pick[d.doc_ref])} onChange={(e) => { const v = foreign(d) ? minorParse(e.target.value, minorOf(d.currency ?? "")) ?? 0 : parseMoney(e.target.value); const p = { ...pick }; if (v > 0) p[d.doc_ref] = v; else delete p[d.doc_ref]; set(p); }} /></td>
            </tr>
          ))}
          {partner && !load.loading && !load.error && rows.length === 0 && <tr className="emptyrow"><td colSpan={6}>Không còn chứng từ chưa đối trừ.</td></tr>}
        </tbody>
      </table>
    </div>
  );

  return (
    <div className="listpage">
      <div className="toolbar">
        <label className="tlabel">{sale ? "Khách hàng" : "Nhà cung cấp"}</label>
        <Picker items={partners} value={partner} onChange={(v) => { setPartner(v); reset(); setDone(""); setErr(""); }} placeholder="Gõ mã hoặc tên" width={170} />
        <span className="muted">{load.data?.docs.object_name ?? ""}</span>
        <label className="tlabel">Tài khoản</label>
        <Picker items={accPick} value={account} onChange={(v) => { setAcc(v); reset(); }} width={100} />
        <label className="tlabel">Ngày đối trừ</label><DateInput aria-label="Ngày đối trừ" value={date} onChange={(e) => { setDate(e.target.value); reset(); }} />
        <button className="btn" disabled={busy || !partner} onClick={() => void auto()}>Đối trừ tự động</button>
        <Act note={sumR > 0 || sumS > 0 ? <>Hóa đơn đã chọn <b>{sum(sumR)}</b>, thanh toán đã chọn <b>{sum(sumS)}</b>{sumR === sumS ? ", tổng bằng nhau" : `, lệch ${sum(Math.abs(sumR - sumS))}`}</> : "Chọn hóa đơn và chứng từ thanh toán có tổng bằng nhau"}><button className="btn primary" disabled={busy || !partner || sumR <= 0} onClick={() => void save()}>Đối trừ {sumR > 0 ? sum(sumR) : ""}</button></Act>
      </div>
      {err && <div className="alert err" role="alert">{err}</div>}
      {done && <div className="alert ok" role="status">{done}</div>}
      {oldCore ? <div className="alert warn">Lõi VAB đang chạy chưa có đối trừ chứng từ (cần lõi lô 101h phần 2 trở lên).</div> : load.error ? <div className="alert err">{load.error}</div> : null}
      {!partner && <p className="muted u-p-8-12">Chọn {sale ? "khách hàng" : "nhà cung cấp"} để xem hóa đơn còn nợ và các chứng từ {sale ? "thu tiền" : "trả tiền"} chưa đối trừ.</p>}
      {partner && !oldCore && (
        <>
          <div style={{ display: "flex", gap: 12, alignItems: "flex-start", flexWrap: "wrap" }}>
            {table(sale ? "Hóa đơn, chứng từ phát sinh nợ phải thu" : "Hóa đơn, chứng từ phát sinh nợ phải trả", raises, pickR, setPickR)}
            {table(sale ? "Chứng từ thu tiền, trả lại, giảm giá" : "Chứng từ trả tiền, trả lại, giảm giá", settles, pickS, setPickS)}
          </div>
          <p className="muted small u-p-4-12">Đã chọn: hóa đơn {sum(sumR)}, thanh toán {sum(sumS)}. Hai bên phải bằng nhau; khoản thanh toán được ghép vào các hóa đơn đã chọn theo thứ tự ngày.</p>
          <div className="gridwrap">
            <div className="gridnote u-fw-600">Đã đối trừ</div>
            <table className="grid">
              <thead><tr>
                <th className="u-w-92">Ngày đối trừ</th><th>Hóa đơn</th><th className="u-w-92">Ngày HĐ</th><th>Chứng từ thanh toán</th><th className="u-w-92">Ngày CT</th>
                <th className="u-w-120 u-ta-right">Số tiền</th><th className="u-w-90">Người làm</th><th className="u-w-100" />
              </tr></thead>
              <tbody>
                {list.map((r) => (
                  <tr key={r.id} className={r.valid ? undefined : "muted"} title={r.valid ? undefined : "Chứng từ đã bị hủy, sửa hoặc thay sau khi đối trừ: dòng này không còn tác dụng."}>
                    <td>{dmy(r.date)}</td><td>{r.raise_no || <span className="muted">(không còn)</span>}</td><td>{r.raise_date ? dmy(r.raise_date) : ""}</td>
                    <td>{r.settle_no || <span className="muted">(không còn)</span>}</td><td>{r.settle_date ? dmy(r.settle_date) : ""}</td>
                    <td className="num">{moneyZ(r.amount)}</td><td>{r.created_by}</td>
                    <td><button className="btn small" onClick={() => void undo(r)}>Bỏ đối trừ</button></td>
                  </tr>
                ))}
                {!load.loading && list.length === 0 && <tr className="emptyrow"><td colSpan={8}>Chưa đối trừ chứng từ nào của đối tượng này trên TK {account}.</td></tr>}
              </tbody>
            </table>
          </div>
        </>
      )}
      {load.loading && partner && <div className="gridnote">Đang tải…</div>}
    </div>
  );
}

export interface Paid { ref: string; amount: number; original?: number; open?: number; openOriginal?: number }

export async function offsetAfterSettle(account: string, object: string, date: string, voucherNo: string, paid: Paid[]): Promise<string> {
  try {
    const docs = await api.get<DebtDocs>("/partners/open-docs", { account, object, as_of: date });
    const s = docs.settles.find((d) => d.voucher_no === voucherNo && d.open > 0);
    if (!s) return "Chưa tìm thấy chứng từ vừa ghi để đối trừ; có thể đối trừ ở mục Đối trừ chứng từ.";
    const fc = paid.every((p) => p.original != null) && foreign(s);
    const matched = pairUp(fc ? paid.map((p) => ({ ref: p.ref, amount: p.original! })) : paid, [{ ref: s.doc_ref, amount: left(s) }]);
    const pairs = !fc ? matched : matched.map((m) => {
      const p = paid.find((x) => x.ref === m.raise_ref)!;
      return { ...m, original: m.amount, amount: Math.max(1, Math.round(((p.open ?? p.amount) * m.amount) / (p.openOriginal || m.amount))) };
    });
    if (!pairs.length) return "";
    await api.post<OffsetRow[]>("/partners/offsets", { account, object_code: object, date, pairs });
    return "";
  } catch (e) {
    if (e instanceof ApiError && e.status === 404) return "";
    return `Chứng từ đã ghi nhưng chưa lưu được đối trừ với hóa đơn: ${errText(e)}`;
  }
}
