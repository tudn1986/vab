import { linkKey } from "../a11y";
import { DateInput } from "./DateInput";
import { HELP_TOPICS } from "../help/content";
import { findPlaces, fold } from "../places";
import { buildHash } from "../drill";
import { findReports, recordReport, reportCatalog, reportTarget } from "../reportcat";
import { useRegime } from "../regime";
import { useEffect, useState } from "react";
import { api, errText } from "../api";
import { dmy, money, STATUS_LABEL } from "../format";
import { useApp, VOUCHER_TYPES } from "../store";
import type { VoucherRow } from "../types";
import { DataTable, type Col } from "./DataTable";
import { Modal } from "./Modal";

export const ALL_TYPES = ["PT", "PC", "BC", "BN", "PKT"];

export function matchModules<T extends { label: string }>(mods: T[], q: string): T[] {
  const n = (s: string) => s.normalize("NFD").replace(/[̀-ͯ]/g, "").replace(/đ/g, "d").replace(/Đ/g, "D").toLowerCase().trim();
  const k = n(q);
  return k ? mods.filter((m) => n(m.label).includes(k)) : [];
}

export function VoucherSearch<T extends { id: string; label: string }>({ q0, modules, onModule, onClose }: { q0: string; modules: T[]; onModule: (id: string) => void; onClose: () => void }) {
  const { openVoucher, objects } = useApp();
  const [q, setQ] = useState(q0);
  const [from, setFrom] = useState("");
  const [to, setTo] = useState("");
  const [rows, setRows] = useState<VoucherRow[] | null>(null);
  const [total, setTotal] = useState<number | null>(null);
  const [err, setErr] = useState("");
  const [busy, setBusy] = useState(false);
  const run = async (s: string) => {
    if (!s.trim()) { setRows(null); return; }
    setBusy(true); setErr("");
    try {
      const r = await api.page<VoucherRow>("/vouchers", { types: ALL_TYPES.join(","), q: s.trim(), from: from || undefined, to: to || undefined, limit: 200, offset: 0 });
      setRows(r.rows); setTotal(r.total);
    } catch (e) { setErr(errText(e)); setRows(null); }
    setBusy(false);
  };
  useEffect(() => { void run(q0); }, []); // eslint-disable-line react-hooks/exhaustive-deps
  const mods = matchModules(modules, q);
  const helps = q.trim() ? HELP_TOPICS.filter((t) => matchModules([{ label: t.title }], q).length > 0).slice(0, 6) : [];
  const places = findPlaces(q).slice(0, 10);
  const regime = useRegime();
  const reports = findReports(reportCatalog(regime), q).slice(0, 8);
  const k = fold(q);
  const objs = k.length < 2 ? [] : (objects ?? []).filter((o) => fold(o.code).includes(k) || fold(o.name).includes(k) || (!!o.tax_code && o.tax_code.includes(q.trim()))).slice(0, 6);
  const goHash = (h: string) => { location.hash = h; onClose(); };
  const cols: Col<VoucherRow>[] = [
    { key: "d", title: "Ngày hạch toán", width: 110, render: (r) => dmy(r.posting_date) },
    { key: "n", title: "Số chứng từ", width: 120, render: (r) => r.voucher_no },
    { key: "t", title: "Loại", width: 170, render: (r) => VOUCHER_TYPES[r.voucher_type]?.name ?? r.voucher_type },
    { key: "m", title: "Diễn giải", render: (r) => r.memo },
    { key: "a", title: "Số tiền", width: 120, align: "right", render: (r) => money(r.total) },
    { key: "s", title: "Trạng thái", width: 100, render: (r) => STATUS_LABEL[r.status] ?? r.status },
  ];
  return (
    <Modal title="Tìm chứng từ" onClose={onClose} wide footer={<button className="btn" onClick={onClose}>Đóng</button>}>
      <div className="toolbar">
        <input autoFocus className="u-w-260" value={q} placeholder="Số chứng từ, diễn giải" onChange={(e) => setQ(e.target.value)} onKeyDown={(e) => e.key === "Enter" && void run(q)} />
        <label>Từ <DateInput value={from} onChange={(e) => setFrom(e.target.value)} /></label>
        <label>Đến <DateInput value={to} onChange={(e) => setTo(e.target.value)} /></label>
        <button className="btn primary" disabled={busy} onClick={() => void run(q)}>Tìm</button>
      </div>
      {mods.length > 0 && (
        <p className="u-m-4-0">Phân hệ: {mods.map((m) => <a key={m.id} className="link u-mr-12" role="button" tabIndex={0} onKeyDown={linkKey} onClick={() => { onModule(m.id); onClose(); }}>{m.label}</a>)}</p>
      )}
      {places.length > 0 && (
        <p className="u-m-4-0">Danh mục, thiết lập: {places.map((p) => <a key={p.id} className="link u-mr-12" role="button" tabIndex={0} onKeyDown={linkKey} title={p.hint} onClick={() => goHash(p.hash)}>{p.label}</a>)}</p>
      )}
      {reports.length > 0 && (
        <p className="u-m-4-0">Báo cáo, sổ: {reports.map(([k, l, g]) => <a key={k} className="link u-mr-12" role="button" tabIndex={0} onKeyDown={linkKey} title={g}
          onClick={() => { recordReport(k); const t = reportTarget(k); location.hash = buildHash(t.mod, t.tab, t.params); onClose(); }}>{l}</a>)}</p>
      )}
      {objs.length > 0 && (
        <p className="u-m-4-0">Đối tượng: {objs.map((o) => <a key={o.id} className="link u-mr-12" role="button" tabIndex={0} onKeyDown={linkKey} onClick={() => goHash(`/catalog/${o.kind === "internal_unit" ? "internal" : o.kind}?q=${encodeURIComponent(o.code)}`)}>{o.code} {o.name}</a>)}</p>
      )}
      {helps.length > 0 && (
        <p className="u-m-4-0">Hướng dẫn: {helps.map((t) => <a key={t.id} className="link u-mr-12" role="button" tabIndex={0} onKeyDown={linkKey} onClick={() => { location.hash = `/help/${t.id}`; onClose(); }}>{t.title}</a>)}</p>
      )}
      {err && <div className="alert err">{err}</div>}
      {rows && (
        <>
          <p className="muted u-m-4-0">{total !== null && total > rows.length ? `Có ${total} chứng từ khớp, đang hiện ${rows.length} chứng từ mới nhất. Thu hẹp khoảng ngày để xem các chứng từ khác.` : `${rows.length} chứng từ khớp.`} Chứng từ mua hàng, bán hàng, kho nằm trong loại Chứng từ nghiệp vụ khác; mở ra sẽ có liên kết sang chứng từ gốc.</p>
          <DataTable cols={cols} rows={rows} rowKey={(r) => r.id} onOpen={(r) => { openVoucher({ type: r.voucher_type, id: r.id }); onClose(); }} loading={busy} empty="Không tìm thấy chứng từ nào." />
        </>
      )}
    </Modal>
  );
}
