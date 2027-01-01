import { Act } from "../components/Act";
import { DateInput } from "../components/DateInput";
import { useMemo, useRef, useState } from "react";
import { api, errText } from "../api";
import { DataTable, type Col } from "../components/DataTable";
import { dmy, isoToday, money, parseMoney, uid } from "../format";
import { useApp, useLoad } from "../store";
import type { VoucherIn, VoucherRow } from "../types";
import type { BankAccountRow } from "./Catalog";

export const TRANSFER_PREFIX = "Chuyển tiền nội bộ";
export interface Place { key: string; label: string; gl: string; bank: boolean }

export function transferVoucher(from: Place | undefined, to: Place | undefined, date: string, amount: number | null, memo: string): VoucherIn | string {
  if (!from || !to) return "Hãy chọn nơi chuyển và nơi nhận.";
  if (from.key === to.key) return "Nơi chuyển và nơi nhận phải khác nhau.";
  if (from.gl === to.gl) return `Hai nơi cùng hạch toán vào TK ${from.gl}: chuyển như vậy không làm đổi sổ cái. Hãy gắn mỗi tài khoản ngân hàng với một TK 112x riêng.`;
  if (!amount || amount <= 0) return "Số tiền phải lớn hơn 0.";
  if (!date) return "Hãy nhập ngày.";
  const m = `${TRANSFER_PREFIX}: ${from.label} → ${to.label}${memo.trim() ? ". " + memo.trim() : ""}`;
  return {
    voucher_type: from.bank ? "BN" : "PC",
    voucher_date: date,
    posting_date: date,
    memo: m,
    lines: [{ debit_code: to.gl, credit_code: from.gl, amount, memo: m }],
  };
}

export function TransferScreen() {
  const { leafAccounts, openVoucher, bump } = useApp();
  const banks = useLoad(() => api.get<BankAccountRow[]>("/bank-accounts"), []);
  const places = useMemo<Place[]>(() => [
    ...leafAccounts.filter((a) => a.code.startsWith("111") || a.code.startsWith("113")).map((a) => ({ key: "gl:" + a.code, label: `${a.code} ${a.name}`, gl: a.code, bank: false })),
    ...(banks.data ?? []).filter((b) => b.active).map((b) => ({ key: "bank:" + b.id, label: `${b.code} ${b.bank_name} ${b.number}`.trim(), gl: b.gl_account, bank: true })),
  ], [leafAccounts, banks.data]);
  const [f, setF] = useState({ from: "", to: "", date: isoToday(), amount: "", memo: "" });
  const [msg, setMsg] = useState<{ ok: boolean; t: string } | null>(null);
  const [busy, setBusy] = useState(false);
  const idem = useRef(uid());
  const list = useLoad(() => api.get<VoucherRow[]>("/vouchers", { purpose: "transfer", limit: 500 }), []);
  const save = async (post: boolean) => {
    const v = transferVoucher(places.find((p) => p.key === f.from), places.find((p) => p.key === f.to), f.date, parseMoney(f.amount), f.memo);
    if (typeof v === "string") return setMsg({ ok: false, t: v });
    setBusy(true);
    try {
      const r = await api.post<{ voucher: { id: string; voucher_no: string } }>(post ? "/vouchers/save-and-post" : "/vouchers", v, idem.current);
      idem.current = uid();
      setMsg({ ok: true, t: `Đã lập ${v.voucher_type === "BN" ? "giấy báo nợ" : "phiếu chi"} ${r.voucher.voucher_no}${post ? " và ghi sổ" : " (chưa ghi sổ)"}.` });
      setF({ ...f, amount: "", memo: "" });
      list.reload(); bump();
    } catch (e) { setMsg({ ok: false, t: errText(e) }); }
    setBusy(false);
  };
  const rows = list.data ?? [];
  const cols: Col<VoucherRow>[] = [
    { key: "d", title: "Ngày", width: 100, render: (r) => dmy(r.posting_date) },
    { key: "n", title: "Số chứng từ", width: 120, render: (r) => r.voucher_no },
    { key: "m", title: "Diễn giải", render: (r) => (r.memo.startsWith(TRANSFER_PREFIX + ": ") ? r.memo.slice(TRANSFER_PREFIX.length + 2) : r.memo) },
    { key: "a", title: "Số tiền", width: 130, align: "right", render: (r) => money(r.total), sum: (r) => r.total },
    { key: "s", title: "Trạng thái", width: 100, render: (r) => (r.status === "posted" ? "Đã ghi sổ" : r.status === "draft" ? "Nháp" : r.status) },
  ];
  return (
    <div className="listpage">
      <div className="toolbar">
        <select aria-label="Nơi chuyển" value={f.from} onChange={(e) => setF({ ...f, from: e.target.value })}><option value="">Chuyển từ…</option>{places.map((p) => <option key={p.key} value={p.key}>{p.label}</option>)}</select>
        <select aria-label="Nơi nhận" value={f.to} onChange={(e) => setF({ ...f, to: e.target.value })}><option value="">Chuyển đến…</option>{places.map((p) => <option key={p.key} value={p.key}>{p.label}</option>)}</select>
        <DateInput aria-label="Ngày chuyển tiền" value={f.date} onChange={(e) => setF({ ...f, date: e.target.value })} />
        <input className="num u-w-140" placeholder="Số tiền" value={f.amount} onChange={(e) => setF({ ...f, amount: e.target.value })} />
        <input className="u-w-200" placeholder="Ghi chú" value={f.memo} onChange={(e) => setF({ ...f, memo: e.target.value })} />
        <Act note={"Lập một chứng từ chuyển tiền từ nơi chuyển sang nơi nhận"}><button className="btn" disabled={busy} onClick={() => void save(false)}>Lưu nháp</button>
        <button className="btn primary" disabled={busy} onClick={() => void save(true)}>Lưu và ghi sổ</button></Act>
      </div>
      {msg && <div className={`alert ${msg.ok ? "ok" : "err"}`}>{msg.t}</div>}
      <p className="muted u-m-4-12">Chuyển qua tiền đang chuyển (113) khi tiền chưa về ngay: lập lần một từ nơi chuyển sang 113, lần hai từ 113 sang nơi nhận khi có giấy báo có.</p>
      <DataTable cols={cols} rows={rows} rowKey={(r) => r.id} onOpen={(r) => openVoucher({ type: r.voucher_type, id: r.id })} loading={list.loading} error={list.error} empty="Chưa có lần chuyển tiền nội bộ nào." sumLabel="Cộng" />
    </div>
  );
}
