import { useEffect, useMemo, useRef, useState } from "react";
import { useNavGuard, useLeaveGuard, useEscape } from "../../a11y";
import { api, errText } from "../../api";
import { Act } from "../../components/Act";
import { askChoice, askConfirm } from "../../components/Ask";
import { DateInput } from "../../components/DateInput";
import { toast } from "../../components/Toast";
import { dmy, isoToday, minorText, moneyZ, rateParse, rateText } from "../../format";
import { useApp } from "../../store";
import { printUnitOf, usePrintHeader } from "../Books";
import { ExclusionDialog } from "./Exclusions";
import {
  CLASS, HANDLING, RIGHT, STATUS, confirmPost, exportStatement, go, groupOfLine, has, itemKey, modeText, netText, noRight,
  openTrial, parseItemKey, printStatement, rateKey, signed,
  type FxDoc, type Line, type Plan, type RateRow,
} from "./model";

interface Override { row: RateRow; edited: boolean; base: boolean }
type Overrides = Record<string, Override>;
interface Meta { id: string | null; doc_no: string; version: number; status: string }

const GROUPS: [string, string][] = [["", "Tất cả"], ["cash", "Tiền"], ["receivable", "Phải thu"], ["payable", "Phải trả và vay"], ["advance", "Ứng trước"]];
const KINDS: [string, string][] = [["avg", "Trung bình mua, bán"], ["buy", "Mua vào"], ["sell", "Bán ra"]];
const periodEnd = () => {
  const [y, m] = isoToday().split("-").map(Number);
  const d = new Date(y, m, 0).getDate();
  return `${y}-${String(m).padStart(2, "0")}-${String(d).padStart(2, "0")}`;
};
const plain = (s: string) => s.normalize("NFD").replace(/[\u0300-\u036f]/g, "").replace(/đ/g, "d").replace(/Đ/g, "D").toLowerCase();
const lineText = (l: Line) => plain(`${l.account_code} ${l.account_name} ${l.object_code ?? ""} ${l.object_name ?? ""} ${l.bank_name ?? ""} ${l.currency}`);
const lineName = (l: Line) => (l.object_name ? `${l.object_code} - ${l.object_name}` : l.bank_name ?? l.account_name);

const draftJson = (date: string, memo: string, reason: string, ov: Overrides, skips: string[]) =>
  JSON.stringify([date, memo, reason, Object.keys(ov).sort().map((k) => ov[k].row), [...skips].sort()]);

export function FxRevalForm({ doc, date0, onSaved }: { doc: FxDoc | null; date0?: string; onSaved: (d: FxDoc) => void }) {
  const { me, bump, company } = useApp();
  const header = usePrintHeader();

  const initial = useMemo(() => {
    const ov: Overrides = {};
    const skips: string[] = [];
    if (doc) {
      for (const r of doc.plan.rates) if (r.manual) ov[rateKey(r)] = { row: r, edited: true, base: !r.account_code };
      const off = new Set(doc.plan.rates.filter((r) => !r.account_code && !r.picked).map((r) => r.currency));
      for (const l of doc.plan.lines) if (l.selectable && !l.selected && !off.has(l.currency)) skips.push(itemKey(l));
    }
    return { date: doc?.reval_date ?? date0 ?? periodEnd(), memo: doc && doc.memo !== `Đánh giá lại ngoại tệ ngày ${dmy(doc.reval_date)}` ? doc.memo : "", reason: doc?.skip_reason ?? "", ov, skips };
  }, [doc, date0]);

  const [meta, setMeta] = useState<Meta>({ id: doc?.id ?? null, doc_no: doc?.doc_no ?? "", version: doc?.version ?? 0, status: doc?.status ?? "draft" });
  const [date, setDate] = useState(initial.date);
  const [memo, setMemo] = useState(initial.memo);
  const [reason, setReason] = useState(initial.reason);
  const [overrides, setOverrides] = useState<Overrides>(initial.ov);
  const [skips, setSkips] = useState<string[]>(initial.skips);
  const [plan, setPlan] = useState<Plan | null>(doc?.plan ?? null);
  const [loading, setLoading] = useState(false);
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState("");
  const [tick, setTick] = useState(0);
  const [q, setQ] = useState("");
  const [group, setGroup] = useState("");
  const [tags, setTags] = useState<Record<string, string>>({});
  const [reloadMsg, setReloadMsg] = useState("");
  const compareWith = useRef<Line[] | null>(null);
  const seq = useRef(0);
  const reasonBox = useRef<HTMLInputElement>(null);
  const searchBox = useRef<HTMLInputElement>(null);

  const current = draftJson(date, memo, reason, overrides, skips);
  const saved = useRef(doc ? current : draftJson(initial.date, "", "", {}, []));
  const now = useRef(current);
  now.current = current;
  const dirty = () => now.current !== saved.current;
  useNavGuard(dirty, "Phiếu đánh giá lại chưa cất. Rời trang thì phần vừa chọn, vừa sửa sẽ mất.");
  useLeaveGuard(current !== saved.current);

  const body = () => ({
    reval_date: date, memo, skip_reason: reason, rates: Object.values(overrides).map((o) => o.row),
    skips: skips.map(parseItemKey), doc_id: meta.id, version: meta.id ? meta.version : null,
  });

  const planKey = JSON.stringify([date, Object.values(overrides).map((o) => o.row), skips, tick]);
  useEffect(() => {
    if (!/^\d{4}-\d{2}-\d{2}$/.test(date)) return;
    const n = ++seq.current;
    setLoading(true);
    const t = setTimeout(() => {
      api.post<Plan>("/fx-revaluation/plan", body())
        .then((p) => {
          if (n !== seq.current) return;
          setPlan(p);
          setErr("");
          const old = compareWith.current;
          if (old) {
            compareWith.current = null;
            const before = new Map(old.map((l) => [itemKey(l), l]));
            const next: Record<string, string> = {};
            let added = 0, changed = 0;
            for (const l of p.lines) {
              const b = before.get(itemKey(l));
              if (!b) { next[itemKey(l)] = "Mới"; added++; }
              else if (b.fc_net !== l.fc_net || b.conv_before !== l.conv_before) { next[itemKey(l)] = "Đổi số"; changed++; }
              before.delete(itemKey(l));
            }
            const gone = [...before.values()].map((l) => `${l.account_code} ${l.object_code ?? ""} ${l.currency}`.replace("  ", " "));
            setTags(next);
            setReloadMsg(!added && !changed && !gone.length ? "Đã nạp lại: không có khoản mới, không có số dư đổi."
              : `Đã nạp lại: ${added} khoản mới, ${changed} khoản đổi số${gone.length ? `, ${gone.length} khoản hết số dư (${gone.join("; ")})` : ""}.`);
          }
        })
        .catch((e) => { if (n === seq.current) { setErr(errText(e)); compareWith.current = null; } })
        .finally(() => { if (n === seq.current) setLoading(false); });
    }, 250);
    return () => clearTimeout(t);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [planKey]);

  const rates = plan?.rates ?? [];
  const lines = plan?.lines ?? [];
  const totals = plan?.totals;
  const offCurrencies = new Set(rates.filter((r) => !r.account_code && !r.picked).map((r) => r.currency));
  const needle = plain(q.trim());
  const visible = lines.filter((l) => (!group || groupOfLine(l) === group) && (!needle || lineText(l).includes(needle)));
  const pickable = visible.filter((l) => l.selectable);
  const allOn = pickable.length > 0 && pickable.every((l) => l.selected);
  const counts: Record<string, number> = {};
  for (const l of lines) counts[groupOfLine(l)] = (counts[groupOfLine(l)] ?? 0) + 1;

  const setRate = (r: RateRow, patch: Partial<RateRow>, edited: boolean) => setOverrides((all) => {
    const k = rateKey(r);
    const prev = all[k];
    const next: Override = { row: { ...r, ...patch, manual: true }, edited: edited || !!prev?.edited, base: prev?.base ?? r.picked };
    const out = { ...all };
    if (!next.edited && next.row.picked === next.base) delete out[k]; else out[k] = next;
    return out;
  });

  const choose = (chosen: Line[], on: boolean) => {
    const keys = new Set(chosen.map(itemKey));
    if (!on) { setSkips((s) => [...new Set([...s, ...keys])]); return; }
    const back = new Set(chosen.map((l) => l.currency).filter((c) => offCurrencies.has(c)));
    setSkips((s) => {
      const out = new Set(s);
      for (const l of lines) if (l.selectable && back.has(l.currency)) out.add(itemKey(l));
      for (const k of keys) out.delete(k);
      return [...out];
    });
    for (const r of rates) if (!r.account_code && back.has(r.currency)) setRate(r, { picked: true }, false);
  };
  const pickRate = (r: RateRow, on: boolean) => {
    if (!r.account_code && on) {
      const mine = new Set(lines.filter((l) => l.currency === r.currency).map(itemKey));
      setSkips((s) => s.filter((k) => !mine.has(k)));
    }
    setRate(r, { picked: on }, false);
  };

  const reloadRates = () => { setTick((t) => t + 1); setReloadMsg("Đã nạp lại tỷ giá; dòng sửa tay được giữ nguyên."); };
  const reloadList = () => { compareWith.current = lines; setTags({}); setTick((t) => t + 1); };

  const missing = totals?.need_rate ?? [];
  const needReason = !!totals && totals.skipped > 0 && !reason.trim();
  const lock = !plan ? "Đang tính." : loading ? "Đang tính lại." : !has(me, RIGHT.post) ? noRight("Ghi sổ") : plan.can_post ? "" : plan.block_message ?? "Chưa ghi sổ được.";
  const canSave = has(me, meta.id ? RIGHT.edit : RIGHT.create);
  const sameDay = !!plan?.same_day.length;

  const save = async (quiet = false): Promise<FxDoc | null> => {
    if (meta.id && !dirty()) {
      return api.get<FxDoc>(`/fx-revaluation/docs/${meta.id}`).catch((e) => { setErr(errText(e)); return null; });
    }
    if (!canSave) { setErr(noRight(meta.id ? "Sửa" : "Thêm")); return null; }
    const sent = now.current;
    try {
      const d = meta.id ? await api.put<FxDoc>(`/fx-revaluation/docs/${meta.id}`, body()) : await api.post<FxDoc>("/fx-revaluation/docs", body());
      saved.current = sent;
      setMeta({ id: d.id, doc_no: d.doc_no, version: d.version, status: d.status });
      setPlan(d.plan);
      setErr("");
      bump();
      if (!quiet) toast(`Đã cất phiếu ${d.doc_no}.`, "ok");
      return d;
    } catch (e) { setErr(errText(e)); return null; }
  };
  const guarded = async (fn: () => Promise<void>) => {
    if (busy) return;
    setBusy(true);
    try { await fn(); } catch (e) { setErr(errText(e)); setTick((t) => t + 1); } finally { setBusy(false); }
  };
  const doSave = () => guarded(async () => { const d = await save(); if (d && !doc) onSaved(d); });
  const doPost = () => guarded(async () => {
    if (needReason) { setErr("Còn khoản không chọn: ghi lý do rồi mới ghi sổ."); reasonBox.current?.focus(); return; }
    const d = await save(true);
    if (!d) return;
    const posted = d.plan.can_post ? await confirmPost(d) : null;
    if (posted) { toast(`Đã ghi sổ phiếu ${posted.doc_no}.`, "ok"); bump(); saved.current = now.current; onSaved(posted); }
    else { if (!d.plan.can_post) setErr(d.plan.block_message ?? "Chưa ghi sổ được."); if (!doc) onSaved(d); }
  });
  const doTrial = () => guarded(async () => {
    const d = await save(true);
    if (d) openTrial(d);
  });
  const close = async () => {
    if (!dirty()) { go(); return; }
    const a = await askChoice("Đóng phiếu", "Phiếu còn thay đổi chưa cất.", { ok: "Cất nháp", alt: "Bỏ thay đổi", cancel: "Ở lại" });
    if (a === "ok") { if (await save()) go(); }
    else if (a === "alt") { saved.current = now.current; go(); }
  };
  const remove = () => guarded(async () => {
    if (!meta.id || !(await askConfirm("Xóa phiếu đánh giá lại", `Xóa phiếu ${meta.doc_no} (chưa từng ghi sổ).`, { ok: "Xóa", danger: true }))) return;
    await api.del(`/fx-revaluation/docs/${meta.id}`);
    saved.current = now.current;
    toast(`Đã xóa phiếu ${meta.doc_no}.`, "ok");
    bump();
    go();
  });
  const shown = (): FxDoc | null => plan && {
    id: meta.id ?? "", doc_no: meta.doc_no || "(chưa cất)", reval_date: date, memo: memo.trim() || `Đánh giá lại ngoại tệ ngày ${dmy(date)}`, status: "draft", version: meta.version, skip_reason: reason,
    legacy: false, plan, entry_no: null, entry_lines: [], history: [], changed_after: false, can_unpost: false, unpost_block: null,
  };

  const keys = useRef({ doSave, doPost, close });
  keys.current = { doSave, doPost, close };
  useEffect(() => {
    const f = (e: KeyboardEvent) => {
      if (!(e.ctrlKey || e.metaKey) || document.querySelector('[role="dialog"], [role="alertdialog"]')) return;
      const k = e.key.toLowerCase();
      if (k === "f") { e.preventDefault(); searchBox.current?.focus(); return; }
      if (k !== "s" && k !== "enter") return;
      e.preventDefault();
      (document.activeElement as HTMLElement | null)?.blur?.();
      setTimeout(() => void (k === "s" ? keys.current.doSave() : keys.current.doPost()), 0);
    };
    window.addEventListener("keydown", f);
    return () => window.removeEventListener("keydown", f);
  }, []);
  useEscape(() => void keys.current.close());

  const skipped = lines.filter((l) => l.selectable && !l.selected);
  const [excluding, setExcluding] = useState(false);

  return (
    <div className="listpage fxreval">
      <div className="panelhead fxr-head">
        <h2>{meta.id ? `Phiếu đánh giá lại ${meta.doc_no}` : "Lập phiếu đánh giá lại ngoại tệ"}</h2>
        <span className={`badge ${meta.status}`}>{STATUS[meta.status]}</span>
      </div>
      <div className="fxr-fields">
        <label>Ngày đánh giá<DateInput value={date} onChange={(e) => { setDate(e.target.value); setTags({}); setReloadMsg(""); }} aria-label="Ngày đánh giá" /></label>
        <label className="fxr-memo">Diễn giải<input value={memo} onChange={(e) => setMemo(e.target.value)} placeholder={`Đánh giá lại ngoại tệ ngày ${dmy(date)}`} /></label>
        <div><span className="muted small">Cách ghi</span><div>{modeText(plan?.mode ?? "net")} <a className="link small" href="#/system/currency">Đổi ở Thiết lập</a></div></div>
      </div>
      <div className={"alert " + (err ? "err" : reloadMsg ? "info" : lock && !loading ? "warn" : "info")} role="status">
        {err || reloadMsg || (loading ? "Đang tính lại." : lock || "Đủ điều kiện ghi sổ.")}
        {!err && !reloadMsg && plan?.blocking_doc && <> <a className="link" href={`#/general/fxreval?doc=${plan.blocking_doc.id}`}>Mở phiếu {plan.blocking_doc.doc_no}</a></>}
        {!err && plan?.mid_period && <> Ngày này ở giữa kỳ: nếu chỉ cần số liệu cho báo cáo thì dùng Lập báo cáo thử, không cần ghi sổ.</>}
        {!err && sameDay && <> Đã có phiếu ghi sổ cùng ngày ({plan!.same_day.map((d) => d.doc_no).join(", ")}).</>}
        {!err && !!plan?.rate_conflicts?.length && <> <b>Tỷ giá khác phiếu đã ghi cùng ngày:</b> {plan.rate_conflicts.map((x) => `${x.currency}${x.account_code ? ` (TK ${x.account_code})` : ""} ${x.doc_no} dùng ${rateText(x.rate)}`).join("; ")}.</>}
      </div>

      <section aria-label="Tỷ giá đánh giá" className="panel">
        <div className="toolbar">
          <h3>Tỷ giá đánh giá</h3>
          <div className="spacer" />
          <button type="button" className="btn small" onClick={reloadRates}>Nạp lại tỷ giá</button>
        </div>
        <div className="gridwrap">
          <table className="grid fxr-rates">
            <thead><tr><th>Chọn</th><th>Loại tiền</th><th>Áp dụng cho</th><th>Loại tỷ giá</th><th className="num">Mua</th><th className="num">Bán</th><th className="num">Tỷ giá dùng</th><th>Nguồn</th></tr></thead>
            <tbody>
              {rates.map((r) => {
                const who = r.account_code ? `TK ${r.account_code}${r.bank_name ? ` - ${r.bank_name}` : ""}` : "Chung";
                const name = `${r.currency} ${who}`;
                const lack = r.picked && !r.rate;
                return (
                  <tr key={rateKey(r)} className={lack ? "fxr-lack" : undefined}>
                    <td><input type="checkbox" aria-label={`Chọn tỷ giá ${name}`} checked={r.picked} onChange={(e) => pickRate(r, e.target.checked)} /></td>
                    <td><b>{r.currency}</b></td>
                    <td>{who}{r.account_code && !r.picked && <span className="muted small"> dùng tỷ giá chung</span>}</td>
                    <td>
                      <select aria-label={`Loại tỷ giá ${name}`} value={r.kind} disabled={!r.picked} onChange={(e) => setRate(r, { kind: e.target.value, source: "Nhập tay", carried_from: null }, true)}>
                        {KINDS.map(([k, l]) => <option key={k} value={k}>{l}</option>)}
                      </select>
                    </td>
                    <td><RateInput label={`Tỷ giá mua ${name}`} value={r.buy} off={!r.picked} onCommit={(v) => setRate(r, { buy: v, source: "Nhập tay", carried_from: null }, true)} /></td>
                    <td><RateInput label={`Tỷ giá bán ${name}`} value={r.sell} off={!r.picked} onCommit={(v) => setRate(r, { sell: v, source: "Nhập tay", carried_from: null }, true)} /></td>
                    <td><RateInput label={`Tỷ giá dùng ${name}`} value={r.rate} off={!r.picked} missing={lack} onCommit={(v) => setRate(r, { rate: v, buy: null, sell: null, kind: "avg", source: "Nhập tay", carried_from: null }, true)} /></td>
                    <td>
                      {lack ? <span className="fxr-warn">Chưa có tỷ giá ngày {dmy(date)}</span> : r.source}
                      {r.carried_from && <span className="muted small"> (lấy của ngày {dmy(r.carried_from)})</span>}
                      {lack && r.nearest_rate && r.nearest_date && (
                        <button type="button" className="btn small" onClick={() => setRate(r, { rate: r.nearest_rate, buy: null, sell: null, kind: "avg", carried_from: r.nearest_date, source: `Tỷ giá ngày ${dmy(r.nearest_date!)}` }, true)}>
                          Dùng tỷ giá ngày {dmy(r.nearest_date)}: {rateText(r.nearest_rate)}
                        </button>
                      )}
                    </td>
                  </tr>
                );
              })}
              {!rates.length && <tr><td colSpan={8} className="muted">{loading ? "Đang tính." : "Không có khoản mục ngoại tệ nào còn số dư đến ngày này."}</td></tr>}
            </tbody>
          </table>
        </div>
      </section>

      <section aria-label="Khoản mục cần đánh giá" className="panel">
        <div className="toolbar">
          <h3>Khoản mục cần đánh giá</h3>
          <b>Đã chọn {totals?.selected ?? 0}/{totals?.selectable ?? 0}</b>
          <div className="spacer" />
          <input ref={searchBox} aria-label="Tìm khoản mục" placeholder="Tìm tài khoản, đối tượng, ngân hàng, loại tiền (Ctrl+F)" className="fxr-search" value={q} onChange={(e) => setQ(e.target.value)} />
          <button type="button" className="btn small" onClick={reloadList}>Nạp lại danh sách</button>
          <button type="button" className="btn small" disabled={!plan} onClick={() => setExcluding(true)}>Phần không đánh giá lại</button>
        </div>
        <div className="tabbar" role="tablist" aria-label="Nhóm khoản mục">
          {GROUPS.map(([k, l]) => <button key={k} type="button" role="tab" aria-selected={group === k} className={"tab" + (group === k ? " active" : "")} onClick={() => setGroup(k)}>{l} ({k ? counts[k] ?? 0 : lines.length})</button>)}
        </div>
        <div className="gridwrap">
          <table className="grid fxr-items">
            <thead>
              <tr>
                <th><input type="checkbox" aria-label="Chọn hoặc bỏ mọi khoản đang hiện" checked={allOn} disabled={!pickable.length} onChange={(e) => choose(pickable, e.target.checked)} /></th>
                <th>TK</th><th>Tên và đối tượng</th><th>Nhóm</th><th className="num">Nguyên tệ</th><th className="num">Số trên sổ</th><th className="num">Tỷ giá sổ</th><th className="num">Tỷ giá mới</th><th className="num">Theo tỷ giá mới</th><th className="num">Chênh lệch</th>
              </tr>
            </thead>
            <tbody>
              {visible.map((l) => {
                const k = itemKey(l);
                const d = l.selected ? l.diff : l.skipped_diff;
                return (
                  <tr key={k} className={!l.selected ? "fxr-off" : undefined}>
                    <td><input type="checkbox" aria-label={`Chọn ${l.account_code} ${lineName(l)} ${l.currency}`} checked={l.selected} disabled={!l.selectable} title={l.selectable ? undefined : HANDLING[l.handling]} onChange={(e) => choose([l], e.target.checked)} /></td>
                    <td>{l.account_code}</td>
                    <td>{lineName(l)}{tags[k] && <span className="badge draft">{tags[k]}</span>}</td>
                    <td>{l.handling === "advance" ? "Ứng trước" : CLASS[l.item_class]}{l.handling !== "adjust" && <div className="muted small">{HANDLING[l.handling]}</div>}</td>
                    <td className="num">{minorText(l.fc_net, l.minor_units)} {l.currency}{!!l.fc_excluded && <div className="muted small">không đánh giá {minorText(l.fc_excluded, l.minor_units)}</div>}</td>
                    <td className="num">{moneyZ(l.conv_before)}</td>
                    <td className="num">{rateText(l.book_rate)}</td>
                    <td className="num">{rateText(l.rate)}{l.rate_source === "account" && <div className="muted small">theo ngân hàng</div>}</td>
                    <td className="num">{l.handling === "advance" || l.handling === "need_rate" ? "" : moneyZ(l.conv_after)}</td>
                    <td className="num">{l.handling === "advance" || l.handling === "need_rate" ? "" : l.selected ? signed(d) : <span className="muted">({signed(d)})</span>}</td>
                  </tr>
                );
              })}
              {!visible.length && <tr><td colSpan={10} className="muted">{lines.length ? "Không có khoản khớp ô tìm hoặc nhóm đang chọn." : loading ? "Đang tính." : "Không có khoản mục nào."}</td></tr>}
            </tbody>
          </table>
        </div>
        {!!skipped.length && (
          <div className="fxr-skip">
            <span>Không chọn {skipped.length} khoản, chênh lệch {signed(totals?.skipped_diff ?? 0)}. Khoản không chọn giữ nguyên trên sổ.</span>
            <label>Lý do<input ref={reasonBox} value={reason} aria-invalid={needReason} className={needReason ? "invalid" : undefined} onChange={(e) => setReason(e.target.value)} placeholder="Bắt buộc trước khi ghi sổ" /></label>
          </div>
        )}
        {!!missing.length && <div className="alert warn">Thiếu tỷ giá: {missing.join(", ")}.</div>}
      </section>

      {excluding && <ExclusionDialog date={date} lines={lines} canEdit={has(me, RIGHT.edit)} onClose={(changed) => { setExcluding(false); if (changed) setTick((t) => t + 1); }} />}

      <Act note={<>Lãi <b>{moneyZ(totals?.gain ?? 0)}</b> · Lỗ <b>{moneyZ(totals?.loss ?? 0)}</b> · Ghi thuần <b>{netText(totals?.net ?? 0)}</b></>}>
        <button type="button" className="btn" onClick={() => void close()}>Đóng</button>
        {meta.id && meta.status === "draft" && <button type="button" className="btn danger" disabled={busy || !has(me, RIGHT.del)} title={has(me, RIGHT.del) ? undefined : noRight("Xóa")} onClick={() => void remove()}>Xóa phiếu</button>}
        <div className="spacer" />
        <button type="button" className="btn" disabled={!plan} onClick={() => { const d = shown(); if (d) void exportStatement(d).catch((e) => setErr(errText(e))); }}>Xuất Excel</button>
        <button type="button" className="btn" disabled={!plan || !has(me, RIGHT.print)} title={has(me, RIGHT.print) ? undefined : noRight("In")} onClick={() => { const d = shown(); if (d && !printStatement(d, printUnitOf(header, company))) setErr("Trình duyệt chặn cửa sổ in. Hãy cho phép mở cửa sổ mới."); }}>In bảng kê</button>
        <button type="button" className="btn" disabled={busy || !plan || !canSave || !!missing.length || !totals?.selected} title={missing.length ? "Còn thiếu tỷ giá." : !totals?.selected ? "Chưa chọn khoản nào." : "Xem B01, B02, B03 với số của phiếu này, không ghi sổ"} onClick={() => void doTrial()}>Lập báo cáo thử</button>
        <button type="button" className="btn" disabled={busy || !canSave} title={canSave ? "Ctrl+S" : noRight(meta.id ? "Sửa" : "Thêm")} onClick={() => void doSave()}>Cất</button>
        <button type="button" className="btn primary" disabled={busy || !!lock} title={lock || "Ctrl+Enter"} onClick={() => void doPost()}>Ghi sổ</button>
      </Act>
    </div>
  );
}

function RateInput({ value, label, off, missing, onCommit }: { value: string | null; label: string; off?: boolean; missing?: boolean; onCommit: (v: string | null) => void }) {
  const [text, setText] = useState<string | null>(null);
  const commit = () => {
    if (text === null) return;
    const v = text.trim() ? rateParse(text) : null;
    setText(null);
    if (v !== (value ?? null)) onCommit(v);
  };
  return (
    <input className={"num fxr-rate" + (missing ? " invalid" : "")} inputMode="decimal" aria-label={label} disabled={off}
      value={text ?? rateText(value)} onChange={(e) => setText(e.target.value)} onBlur={commit} onKeyDown={(e) => { if (e.key === "Enter" && !e.ctrlKey) commit(); }} />
  );
}
