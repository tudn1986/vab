import { DateInput } from "../components/DateInput";
import { useMemo, useState } from "react";
import { api, ApiError, errText } from "../api";
import { Modal } from "../components/Modal";
import { Picker } from "../components/Picker";
import { addDays } from "../components/DateInput";
import { dmy, isoToday, moneyZ } from "../format";
import { useApp } from "../store";
import type { PartnerBalances, StockSummaryRow } from "../types";

export type MergeKind = "object" | "item";

export interface MergeResult {
  kind: string;
  from_code: string;
  into_code: string;
  date: string;
  reason: string;
  vouchers: string[];
  moved: number;
  merged_by: string;
  merged_at: string;
  balances?: { account: string; amount: number }[];
  refs?: { label: string; count: number }[];
}

const FAR = "2199-12-31";
export interface MergePreview { rows: { key: string; label: string; amount: number; text: string }[]; later: boolean; negative: string[]; unread: string; refs?: MergeResult["refs"] }

export function withTrial(p: MergePreview, r: MergeResult, nameOf: (account: string) => string): MergePreview {
  const more = (r.balances ?? []).filter((b) => !p.rows.some((x) => x.key === b.account));
  return { ...p, refs: r.refs ?? [], rows: [...p.rows, ...more.map((b) => ({ key: b.account, label: `TK ${b.account} ${nameOf(b.account)}`.trim(), amount: Math.abs(b.amount), text: b.amount > 0 ? "Dư Nợ" : "Dư Có" }))] };
}

export async function previewObject(code: string, date: string, accounts: { code: string; name: string }[]): Promise<MergePreview> {
  const out: MergePreview = { rows: [], later: false, negative: [], unread: "" };
  const got = await Promise.all(accounts.map(async (a) => ({ a, r: await api.get<PartnerBalances>("/reports/partner-balances", { account: a.code, from: addDays(date, 1), to: FAR, branch: "", branch_only: "" }) })));
  for (const { a, r } of got) for (const x of r.rows.filter((y) => y.object_code === code)) {
    if (x.debit || x.credit) out.later = true;
    const net = x.opening_debit - x.opening_credit;
    if (net) out.rows.push({ key: a.code, label: `TK ${a.code} ${a.name}`, amount: Math.abs(net), text: net > 0 ? "Dư Nợ" : "Dư Có" });
  }
  return out;
}
export async function previewItem(code: string, date: string): Promise<MergePreview> {
  const q = { item: code, branch: "", branch_only: "" };
  const [now, after] = await Promise.all([
    api.get<StockSummaryRow[]>("/stock/summary", { ...q, from: date, to: date }),
    api.get<StockSummaryRow[]>("/stock/summary", { ...q, from: addDays(date, 1), to: FAR }),
  ]);
  const mine = (r: StockSummaryRow) => r.item === code, qty = (s: string) => String(Number(s)).replace(".", ",");
  const left = now.filter((r) => mine(r) && Number(r.closing_qty) !== 0);
  return {
    rows: left.map((r) => ({ key: `${r.warehouse}|${r.account ?? ""}`, label: `Kho ${r.warehouse}${r.account ? `, TK ${r.account}` : ""}`, amount: r.closing_amount, text: `${qty(r.closing_qty)} ${r.unit}` })),
    later: after.some((r) => mine(r) && (Number(r.in_qty) !== 0 || Number(r.out_qty) !== 0)), negative: left.filter((r) => Number(r.closing_qty) < 0).map((r) => r.warehouse), unread: "",
  };
}

export function MergeDialog({ kind, from, candidates, onClose, onDone }: {
  kind: MergeKind;
  from: { code: string; name: string };
  candidates: { code: string; name: string }[];
  onClose: () => void;
  onDone: (r: MergeResult) => void;
}) {
  const [into, setInto] = useState("");
  const [date, setDate] = useState(isoToday());
  const [reason, setReason] = useState("");
  const [transit, setTransit] = useState("1388");
  const [err, setErr] = useState("");
  const [busy, setBusy] = useState(false);
  const [done, setDone] = useState<MergeResult | null>(null);
  const { leafAccounts } = useApp();
  const [prev, setPrev] = useState<MergePreview | null>(null);
  const path = kind === "object" ? `/objects/${encodeURIComponent(from.code)}/merge` : `/stock/items/${encodeURIComponent(from.code)}/merge`;
  const body = () => (kind === "object" ? { into, date, reason: reason.trim(), transit: transit.trim() || null } : { into, date, reason: reason.trim() });
  const look = async () => {
    if (!into) return setErr(`Hãy chọn ${what} giữ lại.`);
    if (!reason.trim()) return setErr("Hãy nhập lý do gộp.");
    setBusy(true); setErr("");
    let p: MergePreview;
    try { p = kind === "object" ? await previewObject(from.code, date, leafAccounts.filter((a) => a.object_kind)) : await previewItem(from.code, date); }
    catch (e) { p = { rows: [], later: false, negative: [], unread: errText(e) }; }
    try {
      if (!p.later && !p.negative.length) p = withTrial(p, await api.post<MergeResult>(path, { ...body(), preview: true }), (a) => leafAccounts.find((x) => x.code === a)?.name ?? "");
      setPrev(p);
    } catch (e) { setErr(errText(e)); } finally { setBusy(false); }
  };
  const items = useMemo(() => candidates.filter((c) => c.code !== from.code).map((c) => ({ value: c.code, code: c.code, name: c.name })), [candidates, from.code]);
  const what = kind === "object" ? "đối tượng" : "mặt hàng";
  const save = async () => {
    if (!into) return setErr(`Hãy chọn ${what} giữ lại.`);
    if (!reason.trim()) return setErr("Hãy nhập lý do gộp.");
    setBusy(true);
    setErr("");
    try {
      const r = await api.post<MergeResult>(path, body());
      setDone(r);
    } catch (e) {
      setErr(e instanceof ApiError && e.status === 404 && (!e.code || e.code === "http_404") ? "Lõi đang chạy chưa hỗ trợ gộp; cần lõi bản 101h." : errText(e));
    } finally { setBusy(false); }
  };
  if (done) {
    return (
      <Modal title={`Đã gộp ${what} ${done.from_code}`} onClose={() => onDone(done)} footer={<button className="btn primary" onClick={() => onDone(done)}>Đóng</button>}>
        <p>{kind === "object"
          ? (done.vouchers.length ? `Đã chuyển số dư ${done.moved} tài khoản sang ${done.into_code} bằng chứng từ ${done.vouchers.join(", ")}.` : `${done.from_code} không có số dư; không cần lập chứng từ.`)
          : (done.moved ? `Đã chuyển số tồn ở ${done.moved} kho sang ${done.into_code}. Giá trị chuyển được tính khi tính giá xuất kho.` : `${done.from_code} không còn tồn kho.`)}</p>
        <p className="muted small">{done.from_code} đã ngừng theo dõi. Báo cáo theo mã cũ vẫn giữ lịch sử trước ngày gộp.</p>
      </Modal>
    );
  }
  return (
    <Modal title={`Gộp ${what} ${from.code}`} onClose={onClose} footer={<><button className="btn ghost" onClick={onClose}>Đóng</button>{prev
      ? <button className="btn primary" disabled={busy || prev.later || prev.negative.length > 0} onClick={save}>{`Gộp ${from.code} vào ${into}`}</button>
      : <button className="btn primary" data-keep disabled={busy} onClick={() => void look()}>{busy ? "Đang đọc số…" : "Xem trước"}</button>}</>}>
      {err && <div className="alert err">{err}</div>}
      <p className="muted small">{kind === "object"
        ? `Số dư của ${from.code} ở mọi tài khoản công nợ, vay, ký quỹ đến ngày gộp được chuyển sang mã giữ lại bằng một chứng từ nghiệp vụ khác, rồi ${from.code} ngừng theo dõi. Mã giữ lại nhận thêm các vai trò của ${from.code}. Chứng từ đã ghi không bị sửa.`
        : `Số tồn của ${from.code} ở từng kho, theo từng số lô, được chuyển sang mã giữ lại bằng phiếu chuyển, rồi ${from.code} ngừng theo dõi. Hai mặt hàng phải cùng đơn vị tính; không gộp mặt hàng tính giá đích danh.`}</p>
      <div className="form2">
        <label>{kind === "object" ? "Bị gộp" : "Mặt hàng bị gộp"}</label><div>{from.code} — {from.name}</div>
        <label>Giữ lại (*)</label><Picker items={items} value={into} onChange={(v) => { setInto(v); setPrev(null); }} placeholder={`Chọn ${what} giữ lại`} />
        <label>Ngày gộp (*)</label><DateInput value={date} onChange={(e) => { setDate(e.target.value); setPrev(null); }} />
        <label>Lý do (*)</label><input value={reason} onChange={(e) => setReason(e.target.value)} placeholder="Ví dụ: trùng mã" />
        {kind === "object" && <><label>TK trung gian</label><input value={transit} onChange={(e) => setTransit(e.target.value)} /></>}
      </div>
      {kind === "object" && <p className="muted small">Một dòng chứng từ không được Nợ và Có cùng tài khoản, nên số dư đi qua TK trung gian; số dư TK trung gian không đổi.</p>}
      {prev && (
        <div className="mergeprev" role="region" aria-label="Xem trước khi gộp">
          {prev.unread ? <div className="alert warn">Không đọc được số {kind === "object" ? "dư" : "tồn"} để xem trước: {prev.unread} Vẫn gộp được; VAB chuyển toàn bộ số đang có của {from.code} đến ngày {dmy(date)}.</div> : <>
            {prev.later && <div className="alert err">{from.code} còn phát sinh sau ngày {dmy(date)}. Chọn ngày gộp từ ngày phát sinh cuối trở đi.</div>}
            {prev.negative.length > 0 && <div className="alert err">{from.code} đang âm kho ở kho {prev.negative.join(", ")}. Xử lý âm kho trước khi gộp.</div>}
            {prev.rows.length ? (
              <table className="grid compact">
                <thead><tr><th>Sẽ chuyển từ {from.code} sang {into}</th><th className="u-w-110">{kind === "object" ? "Bên" : "Số lượng"}</th><th className="num u-w-150">{kind === "object" ? "Số dư" : "Giá trị"}</th></tr></thead>
                <tbody>{prev.rows.map((x) => <tr key={x.key}><td>{x.label}</td><td>{x.text}</td><td className="num">{moneyZ(x.amount)}</td></tr>)}</tbody>
              </table>
            ) : <div className="alert info">{from.code} không có số {kind === "object" ? "dư" : "tồn"} đến ngày {dmy(date)}.</div>}
          </>}
          {!!prev.refs?.length && <p>Chuyển theo sang {into}: {prev.refs.map((x) => `${x.label} (${x.count})`).join("; ")}.</p>}
          <p className="muted small">Gộp xong thì {from.code} ngừng theo dõi. VAB không có nút gộp ngược.</p>
        </div>
      )}
    </Modal>
  );
}
