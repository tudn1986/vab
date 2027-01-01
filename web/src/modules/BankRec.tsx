import { BankDialog } from "./Catalog";
import { useModern } from "../skin";
import { Act } from "../components/Act";
import { DateInput } from "../components/DateInput";
import { toast } from "../components/Toast";
import { useMemo, useRef, useState } from "react";
import { api, errLines, errText } from "../api";
import { askConfirm } from "../components/Ask";
import { ExportButtons } from "../components/Export";
import { Icon } from "../components/Icons";
import { ImportPreview } from "../components/ImportPreview";
import { Modal } from "../components/Modal";
import { Picker } from "../components/Picker";
import { initRange, RangeBar } from "../components/RangeBar";
import { dmy, isoToday, minorParse, minorText, parseMoney, uid } from "../format";
import { useApp, useLoad } from "../store";
import type { Currency } from "../types";
import { BankRulesDialog, BankVoucherDialog, batchText, type StmtLine } from "./BankVoucher";

interface BookLine { date: string; entry_no: number; line_no: number; amount: number; memo: string; voucher_no?: string | null; stmt_id?: number | null }
interface RecView { account: string; currency: string; minor_units: number; from: string; to: string; book: BookLine[]; statement: StmtLine[]; book_balance: number; book_unmatched: number; stmt_unmatched: number;
  expected_balance?: number; stmt_balance?: { as_of: string; balance: number; updated_by: string; updated_at: string } | null; balance_difference?: number | null }
interface BankAccount { id: string; code: string; bank_name: string; branch: string; number: string; holder: string; gl_account: string; active: boolean; note: string }

const NONE = {};
const bookKey = (b: { entry_no: number; line_no: number }) => `${b.entry_no}/${b.line_no}`;

export function parseStmtLines(rows: { date: string; amount: string; description: string; reference: string }[], minor = 0) {
  const out: { date: string; amount: number; description: string; reference: string }[] = [];
  for (const [i, r] of rows.entries()) {
    if (!r.date && !r.amount.trim() && !r.description.trim()) continue;
    const t = r.amount.trim();
    const neg = t.startsWith("-") || t.startsWith("(");
    const raw = t.replace(/[()-]/g, "");
    const v = minor ? minorParse(raw, minor) : parseMoney(raw);
    if (!r.date) return `Dòng ${i + 1}: thiếu ngày.`;
    if (!v) return `Dòng ${i + 1}: số tiền phải khác 0.`;
    out.push({ date: r.date, amount: neg ? -v : v, description: r.description.trim(), reference: r.reference.trim() });
  }
  if (!out.length) return "Chưa có dòng sao kê nào.";
  return out;
}

function StmtDialog({ account, currency, minor, onClose, onDone }: { account: string; currency: string; minor: number; onClose: () => void; onDone: () => void }) {
  const blank = () => ({ date: isoToday(), amount: "", description: "", reference: "" });
  const [rows, setRows] = useState([blank(), blank(), blank()]);
  const [err, setErr] = useState("");
  const set = (i: number, k: string, v: string) => setRows(rows.map((r, j) => (j === i ? { ...r, [k]: v } : r)));
  const save = async () => {
    const lines = parseStmtLines(rows, minor);
    if (typeof lines === "string") { setErr(lines); return; }
    try { const r = await api.post<{ imported: number; skipped: number }>("/bank/statements", { account, currency, lines }); onDone(); onClose(); toast(`Đã thêm ${r.imported} dòng${r.skipped ? `, bỏ qua ${r.skipped} dòng trùng` : ""}.`); }
    catch (e) { setErr(errText(e)); }
  };
  return (
    <Modal wide title={`Thêm dòng sao kê TK ${account}${currency ? ` (${currency})` : ""}`} onClose={onClose} footer={<><button className="btn ghost" onClick={onClose}>Đóng</button><button className="btn primary" onClick={save}>Cất</button></>}>
      {err && <div className="alert err" role="alert">{err}</div>}
      <p className="muted small">Tiền vào ghi số dương, tiền ra ghi số âm (ví dụ -1.500.000).</p>
      <table className="grid edit">
        <thead><tr><th className="u-w-140">Ngày</th><th className="u-w-150">Số tiền</th><th>Diễn giải</th><th className="u-w-140">Số tham chiếu</th></tr></thead>
        <tbody>
          {rows.map((r, i) => (
            <tr key={i}>
              <td><DateInput aria-label={`Ngày dòng ${i + 1}`} value={r.date} onChange={(e) => set(i, "date", e.target.value)} /></td>
              <td><input className="num" aria-label={`Số tiền dòng ${i + 1}`} value={r.amount} onChange={(e) => set(i, "amount", e.target.value)} /></td>
              <td><input aria-label={`Diễn giải dòng ${i + 1}`} value={r.description} onChange={(e) => set(i, "description", e.target.value)} /></td>
              <td><input aria-label={`Tham chiếu dòng ${i + 1}`} value={r.reference} onChange={(e) => set(i, "reference", e.target.value)} /></td>
            </tr>
          ))}
        </tbody>
      </table>
      <div className="gridbtns"><button className="btn small" onClick={() => setRows([...rows, blank()])}><Icon name="plus" size={14} /> Thêm dòng</button></div>
    </Modal>
  );
}

function StmtBalanceDialog({ account, currency, minor, to, view, onClose, onDone }: { account: string; currency: string; minor: number; to: string; view: RecView; onClose: () => void; onDone: () => void }) {
  const [text, setText] = useState(view.stmt_balance ? minorText(view.stmt_balance.balance, minor) : "");
  const [err, setErr] = useState("");
  const m = (n: number) => minorText(n, minor);
  const t = text.trim();
  const neg = t.startsWith("-") || t.startsWith("(");
  const raw = t.replace(/[()-]/g, "");
  const n = (neg ? -1 : 1) * ((minor ? minorParse(raw, minor) : parseMoney(raw)) || 0);
  const valid = /\d/.test(raw);
  const expected = view.expected_balance ?? 0;
  const send = async (balance: number | null) => {
    try { await api.put("/bank/statement-balance", { account, currency, as_of: to, balance }); onDone(); onClose(); toast(balance === null ? "Đã bỏ số dư sao kê." : "Đã cất số dư sao kê."); } catch (e) { setErr(errText(e)); }
  };
  return (
    <Modal title={`Số dư sao kê TK ${account}${currency ? ` (${currency})` : ""} ngày ${dmy(to)}`} onClose={onClose}
      footer={<>{view.stmt_balance && <button className="btn ghost danger" onClick={() => void send(null)}>Bỏ số đã nhập</button>}<button className="btn ghost" onClick={onClose}>Đóng</button><button className="btn primary" disabled={!valid} onClick={() => void send(n)}>Cất</button></>}>
      {err && <div className="alert err" role="alert">{err}</div>}
      <div className="form2">
        <label>Số dư cuối ngày trên sao kê (*)</label><input className="num" autoFocus inputMode="decimal" aria-label="Số dư cuối ngày trên sao kê" value={text} onChange={(e) => setText(e.target.value)} />
        <label>Số dư theo sổ</label><div className="num">{m(view.book_balance)}</div>
        <label>Sao kê phải có</label><div className="num">{m(expected)}</div>
        <label>Chênh lệch</label><div className={"num " + (valid && n !== expected ? "warn" : "")}>{valid ? m(n - expected) : ""}</div>
      </div>
      <p className="muted small">Sao kê phải có = số dư sổ, bỏ các dòng sổ ngân hàng chưa ghi nhận, cộng các dòng sao kê chưa vào sổ. Chênh lệch khác 0 thường do nhập thiếu hoặc trùng dòng sao kê. Số này chỉ để đối chiếu, không ghi sổ.</p>
    </Modal>
  );
}

export function BankRecView() {
  const { leafAccounts, bump, dataRev } = useApp();
  const banks = useLoad(() => api.get<BankAccount[]>("/bank-accounts"), [dataRev]);
  const pick = useMemo(() => leafAccounts.filter((a) => a.code.startsWith("112")).map((a) => {
    const b = banks.data?.find((x) => x.gl_account === a.code && x.active);
    return { value: a.code, code: a.code, name: b ? `${b.bank_name} ${b.number}` : a.name };
  }), [leafAccounts, banks.data]);
  const [account, setAccount] = useState("");
  const acc = account || pick[0]?.value || "";
  const fxOn = !!leafAccounts.find((a) => a.code === acc)?.track_fx;
  const cfg = useLoad(async () => {
    const [c, l] = await Promise.all([api.get<{ foreign_enabled: boolean; functional_currency: string }>("/company").catch(() => null), api.get<Currency[]>("/currencies").catch(() => [] as Currency[])]);
    return c?.foreign_enabled ? l.filter((x) => x.active && x.code !== (c.functional_currency || "VND")) : [];
  }, []);
  const [cur, setCur] = useState("");
  const currency = fxOn && cfg.data?.some((c) => c.code === cur) ? cur : "";
  const [range, setRange] = useState(() => initRange("month"));
  const [selStmt, setSelStmt] = useState<Set<number>>(new Set());
  const [selBook, setSelBook] = useState<Set<string>>(new Set());
  const [onlyOpen, setOnlyOpen] = useState(true);
  const [dlg, setDlg] = useState<"" | "stmt" | "bank" | "rules" | "bal">("");
  const [making, setMaking] = useState<StmtLine[] | null>(null);
  const [err, setErr] = useState("");
  const [msg, setMsg] = useState("");
  const fileRef = useRef<HTMLInputElement>(null);
  const rec = useLoad(() => (acc ? api.get<RecView>("/bank/reconciliation", { account: acc, currency, from: range.from, to: range.to }) : Promise.resolve(null)), [acc, currency, range.from, range.to, dataRev]);
  const v = rec.data;
  const minor = v?.minor_units ?? 0;
  const m = (n: number) => minorText(n, minor);
  const stmtOpen = (v?.statement ?? []).filter((s) => !s.entry_no);
  const bookOpen = (v?.book ?? []).filter((b) => !b.stmt_id);
  const stmt = onlyOpen ? stmtOpen : v?.statement ?? [];
  const book = onlyOpen ? bookOpen : v?.book ?? [];
  const stmtBalance = (v?.statement ?? []).reduce((s, x) => s + x.amount, 0);
  const pickS = stmtOpen.filter((s) => selStmt.has(s.id));
  const pickB = bookOpen.filter((b) => selBook.has(bookKey(b)));
  const sumS = pickS.reduce((a, x) => a + x.amount, 0);
  const sumB = pickB.reduce((a, x) => a + x.amount, 0);
  const oneWay = pickS.length > 0 && pickS.every((s) => s.amount > 0 === pickS[0].amount > 0);
  const withRule = pickS.length ? pickS.filter((s) => s.suggestion) : stmtOpen.filter((s) => s.suggestion);
  const toggle = <T,>(set: (f: (o: Set<T>) => Set<T>) => void, k: T) => set((o) => { const n = new Set(o); if (!n.delete(k)) n.add(k); return n; });
  const clear = () => { setSelBook(new Set()); setSelStmt(new Set()); };

  const run = async (fn: () => Promise<string | void>) => {
    setErr(""); setMsg("");
    try { const t = await fn(); if (t) setMsg(t); clear(); bump(); } catch (e) { setErr(errLines(e)); }
  };
  const [picked, setPicked] = useState<File | null>(null);
  const [upErr, setUpErr] = useState("");
  const [upBusy, setUpBusy] = useState(false);
  const upload = async (file: File) => {
    setUpBusy(true); setUpErr("");
    try {
      const r = await api.upload<{ imported: number; skipped: number }>("/import/bank-statement", file, currency ? { account: acc, currency } : { account: acc });
      setErr(""); setMsg(`Đã nhập ${r.imported} dòng sao kê${r.skipped ? `, bỏ qua ${r.skipped} dòng trùng` : ""}.`);
      setPicked(null); clear(); bump();
    } catch (e) { setUpErr(errLines(e)); } finally { setUpBusy(false); }
  };
  const match = () => run(async () => {
    await api.post("/bank/match-group", { stmt_ids: pickS.map((s) => s.id), book: pickB.map((b) => ({ entry_no: b.entry_no, line_no: b.line_no })) });
    return `Đã ghép ${pickS.length} dòng sao kê với ${pickB.length} dòng sổ.`;
  });
  const batch = async () => {
    const all = v?.statement ?? [];
    if (!(await askConfirm("Lập loạt chứng từ theo quy tắc", `Lập và ghi sổ ${withRule.length} chứng từ, mỗi dòng sao kê một chứng từ theo TK gợi ý.`, { ok: "Lập chứng từ" }))) return;
    await run(async () => batchText(await api.post("/bank/vouchers/batch", { stmt_ids: withRule.map((s) => s.id) }, uid()), all));
  };

  const M = useModern();
  const tb = (cls: string) => (M ? { role: "menuitem" } : { className: cls });
  const tools = (
    <>
      <button {...tb("btn")} disabled={!acc} onClick={() => fileRef.current?.click()}>Nhập sao kê từ Excel</button>
      <button {...tb("btn ghost small")} onClick={() => api.download("/import/template/bank-statement", "mau-sao-ke-ngan-hang.xlsx").catch((e) => setErr(errText(e)))}>Tải tệp mẫu</button>
      <button {...tb("btn")} disabled={!acc} onClick={() => setDlg("stmt")}>Thêm dòng sao kê</button>
      <button {...tb("btn")} disabled={!acc || !v} title="Nhập số dư cuối kỳ ghi trên sao kê để đối chiếu" onClick={() => setDlg("bal")}>Số dư theo sao kê</button>
      <button {...tb("btn ghost")} onClick={() => setDlg("rules")}>Quy tắc hạch toán</button>
    </>
  );
  const acts = (
    <Act note={pickS.length || pickB.length ? <>Đã chọn {pickS.length} dòng sao kê <b>{m(sumS)}</b>, {pickB.length} dòng sổ <b>{m(sumB)}</b>{pickS.length && pickB.length ? (sumS === sumB ? ", tổng bằng nhau" : `, lệch ${m(sumS - sumB)}`) : ""}</> : "Tích dòng ở hai bảng để ghép, hoặc chọn dòng sao kê để lập chứng từ"}>
      <button className="btn" disabled={!acc} onClick={() => run(async () => { const r = await api.post<{ matched: number }>("/bank/auto-match", { account: acc, currency, from: range.from, to: range.to }); return `Tự động ghép được ${r.matched} dòng (cùng số tiền, ngày gần nhau).`; })}>Tự động ghép</button>
      <button className="btn" disabled={!withRule.length} title="Lập chứng từ cho các dòng đã có TK gợi ý" onClick={() => void batch()}>Lập loạt theo quy tắc{withRule.length ? ` (${withRule.length})` : ""}</button>
      <button className="btn" disabled={!oneWay} title="Chọn các dòng sao kê cùng chiều tiền" onClick={() => setMaking(pickS)}>Lập chứng từ</button>
      <button className="btn primary" disabled={!pickS.length || !pickB.length || sumS !== sumB} onClick={() => void match()}>Ghép dòng đã chọn</button>
    </Act>
  );
  return (
    <div className="listpage">
      {picked && (
        <Modal wide="xl" guard={false} title={`Nhập sao kê vào TK ${acc}${currency ? ` (${currency})` : ""}`} onClose={() => setPicked(null)}>
          <ImportPreview kind="bank-statement" file={picked} known={NONE} busy={upBusy} error={upErr} onImport={() => void upload(picked)} onCancel={() => setPicked(null)} />
        </Modal>
      )}
      <div className="toolbar">
        <label className="tlabel">Tài khoản</label>
        <Picker items={pick} value={acc} onChange={(x) => { setAccount(x); clear(); }} placeholder="112" width={260} />
        <button className="btn small ghost" title="Thêm tài khoản ngân hàng" aria-label="Thêm tài khoản ngân hàng" onClick={() => setDlg("bank")}><Icon name="plus" size={14} /></button>
        {fxOn && !!cfg.data?.length && <select aria-label="Loại tiền sao kê" value={currency} onChange={(e) => { setCur(e.target.value); clear(); }}><option value="">VND</option>{cfg.data.map((c) => <option key={c.code} value={c.code}>{c.code}</option>)}</select>}
        <RangeBar value={range} onChange={setRange} />
        <label className="chk"><input type="checkbox" checked={onlyOpen} onChange={(e) => setOnlyOpen(e.target.checked)} /> Chỉ dòng chưa ghép</label>
        <div className="spacer" />
        {M && <M.Menu label="Sao kê">{tools}</M.Menu>}
        <ExportButtons />
      </div>
      <input ref={fileRef} type="file" accept=".xlsx" hidden onChange={(e) => { const f = e.target.files?.[0]; e.target.value = ""; if (f) { setUpErr(""); setPicked(f); } }} />
      {M ? acts : <div className="toolbar">
        {tools}
        <div className="spacer" />
        {acts}
      </div>}
      {err && <div className="alert err u-ws-pre-line" role="alert">{err}</div>}
      {msg && <div className="alert ok u-ws-pre-line" role="status">{msg}</div>}
      {rec.error && <div className="alert err">{rec.error}</div>}
      {!acc && <div className="alert warn">Chưa có TK tiền gửi 112 chi tiết. Thêm tài khoản ở Danh mục, Hệ thống tài khoản.</div>}
      {v && (
        <div className="balstrip">
          <span>Số dư sổ cuối kỳ <b>{m(v.book_balance)}</b></span>
          <span>Phát sinh theo sao kê trong kỳ <b>{m(stmtBalance)}</b></span>
          <span>Sổ chưa ghép <b>{bookOpen.length} dòng, {m(v.book_unmatched)}</b></span>
          <span>Sao kê chưa ghép <b>{stmtOpen.length} dòng, {m(v.stmt_unmatched)}</b></span>
          {v.stmt_balance && <span>Số dư theo sao kê <b>{m(v.stmt_balance.balance)}</b>{v.balance_difference ? <b className="warn">, lệch {m(v.balance_difference)}</b> : <span className="ok">, khớp</span>}</span>}
        </div>
      )}
      {(pickS.length > 0 || pickB.length > 0) && <div className={"alert " + (pickS.length && pickB.length && sumS !== sumB ? "warn" : "info")}>Đã chọn {pickS.length} dòng sao kê ({m(sumS)}) và {pickB.length} dòng sổ ({m(sumB)}){pickS.length && pickB.length ? (sumS === sumB ? ", tổng bằng nhau." : `, lệch ${m(sumS - sumB)}.`) : "."}</div>}
      <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 12 }}>
        <div className="panel">
          <div className="panelhead">Sao kê ngân hàng</div>
          <div className="gridwrap">
            <table className="grid compact">
              <thead><tr><th className="u-w-28" /><th className="u-w-86">Ngày</th><th>Diễn giải</th><th className="num u-w-120">Số tiền</th><th className="u-w-130">Đã ghép, gợi ý</th></tr></thead>
              <tbody>
                {stmt.length === 0 && <tr><td colSpan={5} className="muted">Không có dòng sao kê</td></tr>}
                {stmt.map((s) => (
                  <tr key={s.id} className={!s.entry_no && selStmt.has(s.id) ? "sel" : ""} onClick={() => !s.entry_no && toggle(setSelStmt, s.id)}>
                    <td>{!s.entry_no && <input type="checkbox" aria-label={`Chọn sao kê ${s.id}`} checked={selStmt.has(s.id)} onClick={(e) => e.stopPropagation()} onChange={() => toggle(setSelStmt, s.id)} />}</td>
                    <td>{dmy(s.date)}</td><td>{s.description}{s.reference && <div className="small muted">{s.reference}</div>}</td>
                    <td className="num">{m(s.amount)}</td>
                    <td>{s.entry_no
                      ? <>{s.voucher_no ?? `#${s.entry_no}`} <button className="btn small ghost" title="Bỏ ghép cả nhóm dòng đã ghép cùng nhau" onClick={(e) => { e.stopPropagation(); void run(async () => { await api.post("/bank/unmatch", { stmt_id: s.id }); return "Đã bỏ ghép."; }); }}>Bỏ ghép</button></>
                      : <>{s.suggestion && <span className="small" title={s.suggestion.memo}>TK {s.suggestion.contra_account} {s.suggestion.object_code} </span>}<button className="iconbtn" aria-label="Xóa dòng sao kê" title="Xóa dòng sao kê" onClick={(e) => { e.stopPropagation(); void run(async () => { if (await askConfirm("Xóa dòng sao kê", `Xóa dòng ngày ${dmy(s.date)}, ${m(s.amount)}.`, { ok: "Xóa", danger: true })) { await api.del(`/bank/statements/${s.id}`); return "Đã xóa dòng sao kê."; } }); }}><Icon name="trash" size={14} /></button></>}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </div>
        <div className="panel">
          <div className="panelhead">Sổ tiền gửi</div>
          <div className="gridwrap">
            <table className="grid compact">
              <thead><tr><th className="u-w-28" /><th className="u-w-86">Ngày</th><th className="u-w-110">Chứng từ</th><th>Diễn giải</th><th className="num u-w-120">Số tiền</th></tr></thead>
              <tbody>
                {book.length === 0 && <tr><td colSpan={5} className="muted">Không có dòng sổ</td></tr>}
                {book.map((b) => (
                  <tr key={bookKey(b)} className={!b.stmt_id && selBook.has(bookKey(b)) ? "sel" : ""} onClick={() => !b.stmt_id && toggle(setSelBook, bookKey(b))}>
                    <td>{!b.stmt_id ? <input type="checkbox" aria-label={`Chọn dòng sổ ${bookKey(b)}`} checked={selBook.has(bookKey(b))} onClick={(e) => e.stopPropagation()} onChange={() => toggle(setSelBook, bookKey(b))} /> : <Icon name="check" size={14} />}</td>
                    <td>{dmy(b.date)}</td><td>{b.voucher_no ?? ""}</td><td>{b.memo}</td><td className="num">{m(b.amount)}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </div>
      </div>
      <p className="muted small">Chọn các dòng hai bên có tổng bằng nhau rồi bấm Ghép dòng đã chọn. Dòng sao kê chưa có chứng từ thì chọn và bấm Lập chứng từ: VAB ghi sổ và ghép luôn. Dòng sổ còn lại chưa ghép thường là khoản ngân hàng chưa ghi nhận.</p>
      {dlg === "stmt" && <StmtDialog account={acc} currency={currency} minor={minor} onClose={() => setDlg("")} onDone={bump} />}
      {dlg === "bank" && <BankDialog bank={null} onClose={() => setDlg("")} onSaved={() => { setDlg(""); bump(); }} />}
      {dlg === "bal" && v && <StmtBalanceDialog account={acc} currency={currency} minor={minor} to={range.to} view={v} onClose={() => setDlg("")} onDone={bump} />}
      {dlg === "rules" && <BankRulesDialog onClose={() => setDlg("")} onDone={bump} />}
      {making && <BankVoucherDialog account={acc} currency={currency} minor={minor} lines={making} onClose={() => setMaking(null)} onDone={(t) => { setMsg(t); setErr(""); clear(); bump(); }} />}
    </div>
  );
}
