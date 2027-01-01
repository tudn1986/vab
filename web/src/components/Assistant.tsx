import { askWide } from "./Ask";
import { linkKey } from "../a11y";
import { useCallback, useEffect, useRef, useState, type ReactNode } from "react";
import { api, errText } from "../api";
import { money, dmy } from "../format";
import { useApp, VOUCHER_TYPES } from "../store";
import { Icon } from "./Icons";
import {
  FILE_ACCEPT, sevLabel, sha256Hex, uploadFile, waitTurn,
  type AiMessage, type AiStatus, type ConvDetail, type Conversation, type DraftRow, type FileMeta, type PreviewRow, type SkillRow,
} from "../ai";

interface Pending { key: string; file: File; sha: string; warn: string; done: number; meta?: FileMeta; err?: string }

export function useOpenVoucherLink() {
  const { openVoucher } = useApp();
  return useCallback(async (link: string) => {
    const m = /^#\/vouchers\/(.+)$/.exec(link);
    if (!m) return;
    try {
      const v = await api.get<{ voucher: { id: string; voucher_type: string } }>(`/vouchers/${m[1]}`);
      openVoucher({ type: v.voucher.voucher_type, id: v.voucher.id });
    } catch {
      openVoucher({ type: "PKT", id: m[1] });
    }
  }, [openVoucher]);
}

function Checks({ checks }: { checks: PreviewRow["payload"]["checks"] }) {
  if (!checks.length) return null;
  return (
    <ul className="ai-checks">
      {checks.map((c, i) => (
        <li key={i} className={c.ok ? "ok" : c.blocking ? "block" : "warn"}>
          <span aria-hidden>{c.ok ? "✓" : c.blocking ? "✕" : "!"}</span> {c.note}
        </li>
      ))}
    </ul>
  );
}

export function PreviewCard({ row, onChanged }: { row: PreviewRow; onChanged: () => void }) {
  const { openVoucher, bump } = useApp();
  const p = row.payload;
  const [busy, setBusy] = useState(false);
  const [msg, setMsg] = useState("");
  const blocked = p.checks.some((c) => c.blocking && !c.ok);
  const draft = async (edit: boolean) => {
    setBusy(true);
    setMsg("");
    try {
      const r = await api.post<{ drafts: DraftRow[]; errors: string[] }>(`/ai/previews/${row.id}/draft`);
      bump();
      setMsg([r.drafts.length ? `Đã tạo ${r.drafts.length} bản nháp chờ duyệt.` : "", ...r.errors].filter(Boolean).join("\n"));
      const first = r.drafts.find((d) => d.voucher_id);
      if (edit && first?.voucher_id) openVoucher({ type: p.vouchers[0]?.voucher_type ?? "PKT", id: first.voucher_id });
      onChanged();
    } catch (e) {
      setMsg(errText(e));
    } finally {
      setBusy(false);
    }
  };
  const discard = async () => {
    if (!(await askWide("Bỏ bản xem trước", "Bỏ bản xem trước này? Chưa có chứng từ nào được tạo từ bản này.", { ok: "Bỏ", danger: true }))) return;
    setBusy(true);
    try {
      await api.post(`/ai/previews/${row.id}/discard`);
      onChanged();
    } catch (e) {
      setMsg(errText(e));
    } finally {
      setBusy(false);
    }
  };
  return (
    <div className="ai-preview" data-testid="ai-preview">
      <div className="ai-preview-head">
        <b>{p.title || (p.kind === "invoice" ? "Hóa đơn" : "Chứng từ")}</b>
        {p.skill && <span className="badge">{p.skill}</span>}
        {row.status !== "open" && <span className={"badge " + (row.status === "drafted" ? "posted" : "cancelled")}>{row.status === "drafted" ? "Đã tạo nháp" : "Đã bỏ"}</span>}
      </div>
      {p.vouchers.map((v, i) => (
        <div key={i} className="ai-voucher">
          <div>{VOUCHER_TYPES[v.voucher_type]?.name ?? v.voucher_type} · {dmy(v.date)}{v.object ? ` · ${v.object}` : ""}</div>
          <div className="muted">{v.memo}</div>
          <table className="ai-lines">
            <thead><tr><th>Nợ</th><th>Có</th><th className="num">Số tiền</th><th>Nguồn</th></tr></thead>
            <tbody>
              {v.lines.map((l, k) => (
                <tr key={k} title={l.memo}>
                  <td>{l.debit}{l.debit_object ? ` (${l.debit_object})` : ""}</td>
                  <td>{l.credit}{l.credit_object ? ` (${l.credit_object})` : ""}</td>
                  <td className="num">{money(l.amount)}</td>
                  <td className="src">{l.source}</td>
                </tr>
              ))}
            </tbody>
            <tfoot><tr><td colSpan={2}>Cộng</td><td className="num">{money(v.total)}</td><td /></tr></tfoot>
          </table>
        </div>
      ))}
      {p.invoices.length > 0 && (
        <table className="ai-lines">
          <thead><tr><th>Ký hiệu, số</th><th>Ngày</th><th>{p.invoices[0].direction === "purchase" ? "Người bán" : "Người mua"}</th><th className="num">Tổng</th></tr></thead>
          <tbody>
            {p.invoices.map((v, i) => (
              <tr key={i}>
                <td>{v.series}-{v.number}</td>
                <td>{dmy(v.date)}</td>
                <td>{v.direction === "purchase" ? v.seller : v.buyer}</td>
                <td className="num">{money(v.gross)}</td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
      <Checks checks={p.checks} />
      {p.preview_only && <div className="muted">Kỹ năng đang chạy thử: chỉ xem trước, chưa tạo nháp được.</div>}
      {msg && <div className="ai-note">{msg}</div>}
      {row.status === "open" && (
        <div className="ai-actions">
          <button className="btn primary small" disabled={busy || blocked || p.preview_only} onClick={() => void draft(false)}>Tạo nháp</button>
          {p.kind !== "invoice" && <button className="btn small" disabled={busy || blocked || p.preview_only} onClick={() => void draft(true)}>Sửa trước khi tạo</button>}
          <button className="btn ghost small" disabled={busy} onClick={() => void discard()}>Bỏ</button>
        </div>
      )}
    </div>
  );
}

function Bubble({ m, previews, onChoice, onChanged, busy }: { m: AiMessage; previews: Map<number, PreviewRow>; onChoice: (s: string) => void; onChanged: () => void; busy: boolean }) {
  const openLink = useOpenVoucherLink();
  const pl = m.payload ?? {};
  const linkify = (t: string): ReactNode[] =>
    t.split(/(#\/vouchers\/[A-Za-z0-9-]+)/).map((s, i) =>
      s.startsWith("#/vouchers/") ? <a key={i} className="link" role="button" tabIndex={0} onKeyDown={linkKey} onClick={() => void openLink(s)}>mở chứng từ</a> : <span key={i}>{s}</span>,
    );
  return (
    <div className={"ai-msg " + (pl.error ? "error" : m.role)}>
      {pl.skill && <div className="ai-skilltag">{m.role === "user" ? "/" : ""}{pl.skill}</div>}
      <div className="ai-text">{linkify(m.text)}</div>
      {!!pl.files?.length && <div className="ai-files">{pl.files.map((f) => <span key={f.id} className="badge"><Icon name="clip" size={12} /> {f.name}</span>)}</div>}
      {pl.question && (
        <div className="ai-question">
          <div>{pl.question.question}</div>
          <div className="ai-choices">{pl.question.choices.map((c) => <button key={c} className="btn small" disabled={busy} onClick={() => onChoice(c)}>{c}</button>)}</div>
        </div>
      )}
      {(pl.previews ?? []).map((id) => previews.get(id)).filter(Boolean).map((r) => <PreviewCard key={r!.id} row={r!} onChanged={onChanged} />)}
      {!!pl.findings?.length && (
        <ul className="ai-findings">
          {pl.findings.map((f, i) => (
            <li key={i}><span className={"badge sev-" + f.severity}>{sevLabel(f.severity)}</span> {f.text} {f.link && <a className="link" role="button" tabIndex={0} onKeyDown={linkKey} onClick={() => void openLink(f.link)}>Mở</a>}</li>
          ))}
        </ul>
      )}
      {!!pl.suggestions?.length && <div className="muted">Đề xuất bổ sung danh mục: {pl.suggestions.map((s) => String(s.ten ?? s.ma ?? "")).join(", ")}. Bạn tự thêm ở màn hình Danh mục.</div>}
    </div>
  );
}

export function AssistantPanel({ onClose, context }: { onClose: () => void; context: { module: string; hash: string } }) {
  const { me } = useApp();
  const [status, setStatus] = useState<AiStatus | null>(null);
  const [convs, setConvs] = useState<Conversation[]>([]);
  const [conv, setConv] = useState<ConvDetail | null>(null);
  const [text, setText] = useState("");
  const [skill, setSkill] = useState<SkillRow | null>(null);
  const [skills, setSkills] = useState<SkillRow[]>([]);
  const [files, setFiles] = useState<Pending[]>([]);
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState("");
  const fileRef = useRef<HTMLInputElement>(null);
  const endRef = useRef<HTMLDivElement>(null);
  const closed = useRef(false);

  useEffect(() => {
    closed.current = false;
    api.get<AiStatus>("/ai/status").then(setStatus, (e) => setErr(errText(e)));
    return () => { closed.current = true; };
  }, []);
  const reloadList = useCallback(async () => setConvs(await api.get<Conversation[]>("/ai/conversations")), []);
  const load = useCallback(async (id: number) => setConv(await api.get<ConvDetail>(`/ai/conversations/${id}`)), []);
  useEffect(() => {
    if (!status?.can_use) return;
    void reloadList().catch((e) => setErr(errText(e)));
    if (status.can_skills) void api.get<SkillRow[]>("/ai/skills").then((s) => setSkills(s.filter((x) => x.status === "active" || x.status === "testing")), () => undefined);
  }, [status, reloadList]);
  useEffect(() => { endRef.current?.scrollIntoView?.({ block: "end" }); }, [conv, busy]);

  const [turn, setTurn] = useState<number | null>(null);
  const [stopping, setStopping] = useState(false);
  const stop = async () => {
    if (turn === null) return;
    setStopping(true);
    try { await api.post(`/ai/turns/${turn}/cancel`, {}); } catch (e) { setErr(errText(e)); setStopping(false); }
  };
  const follow = useCallback(async (convId: number, turnId: number) => {
    setBusy(true); setTurn(turnId); setStopping(false);
    try {
      await waitTurn(turnId, () => closed.current);
      if (!closed.current) {
        await load(convId);
        await reloadList();
      }
    } catch (e) {
      setErr(errText(e));
    } finally {
      setTurn(null); setStopping(false);
      setBusy(false);
    }
  }, [load, reloadList]);

  useEffect(() => {
    if (conv?.running_turn && !busy) void follow(conv.id, conv.running_turn);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [conv?.id]);

  const pick = async (list: FileList | null) => {
    if (!list?.length) return;
    let drafts: DraftRow[] = [];
    try { drafts = await api.get<DraftRow[]>("/ai/drafts"); } catch {  }
    const add: Pending[] = [];
    for (const f of Array.from(list)) {
      const sha = await sha256Hex(f);
      const used = drafts.filter((d) => d.file_sha === sha);
      const warn = used.length ? `Tệp này đã lập ${used.length} bản nháp (${used.map((d) => d.label).slice(0, 2).join("; ")}).` : "";
      add.push({ key: `${f.name}-${f.size}-${Date.now()}-${Math.random()}`, file: f, sha, warn, done: 0 });
    }
    setFiles((x) => [...x, ...add]);
    if (fileRef.current) fileRef.current.value = "";
  };

  const send = async (override?: string) => {
    const t = (override ?? text).trim();
    if (!t || busy) return;
    setErr("");
    setBusy(true);
    try {
      let id = conv?.id;
      if (!id) {
        id = (await api.post<{ id: number }>("/ai/conversations", {})).id;
      }
      const ids: number[] = [];
      for (const p of files) {
        const meta = p.meta ?? (await uploadFile(p.file, id, (done) => setFiles((xs) => xs.map((x) => (x.key === p.key ? { ...x, done } : x)))));
        p.meta = meta;
        ids.push(meta.id);
      }
      const r = await api.post<{ turn_id: number }>(`/ai/conversations/${id}/turns`, {
        text: t, files: ids, skill: skill?.name ?? null, context: { man_hinh: context.module, dia_chi: context.hash },
      });
      setText("");
      setFiles([]);
      setSkill(null);
      await load(id);
      setBusy(false);
      await follow(id, r.turn_id);
    } catch (e) {
      setErr(errText(e));
      setBusy(false);
    }
  };

  const slash = text.startsWith("/") && !skill ? text.slice(1).toLowerCase() : null;
  const previews = new Map((conv?.previews ?? []).map((p) => [p.id, p]));

  let body: ReactNode;
  if (!status) body = <div className="muted pad">{err || "Đang tải…"}</div>;
  else if (!status.can_use) body = <div className="pad">Bạn chưa được giao quyền dùng Trợ lý AI. Quản trị cấp ở Thiết lập, Vai trò và quyền.</div>;
  else if (!status.enabled || !status.configured)
    body = <div className="pad">Trợ lý AI chưa bật cho dữ liệu này. {status.is_admin ? "Mở Trợ lý AI, Cấu hình để chọn nhà cung cấp, mô hình và nhập khóa API của công ty." : "Nhờ Quản trị bật ở Trợ lý AI, Cấu hình."}</div>;
  else
    body = (
      <>
        <div className="ai-bar">
          <select aria-label="Cuộc trò chuyện" value={conv?.id ?? ""} onChange={(e) => (e.target.value ? void load(Number(e.target.value)) : setConv(null))}>
            <option value="">Cuộc trò chuyện mới</option>
            {convs.map((c) => <option key={c.id} value={c.id}>{c.title || `Trò chuyện ${c.id}`}</option>)}
          </select>
          <button className="btn small" onClick={() => setConv(null)} title="Cuộc trò chuyện mới"><Icon name="plus" size={14} /></button>
        </div>
        <div className="ai-log">
          {!conv?.messages.length && (
            <div className="muted pad">
              Hỏi về số liệu, hoặc đính kèm tệp (xlsx, csv, xml, zip, pdf) để trợ lý lập bản xem trước. Gõ / để chọn kỹ năng. Trợ lý không ghi sổ;
              chứng từ chỉ tạo khi bạn bấm Tạo nháp, và vẫn chờ duyệt như thường lệ.
            </div>
          )}
          {conv?.messages.map((m) => <Bubble key={m.id} m={m} previews={previews} busy={busy} onChoice={(c) => void send(c)} onChanged={() => conv && void load(conv.id)} />)}
          {busy && <div className="ai-msg assistant"><span className="muted">{stopping ? "Đang dừng…" : "Trợ lý đang làm…"}</span></div>}
          <div ref={endRef} />
        </div>
        {err && <div className="alert err">{err}</div>}
        {files.length > 0 && (
          <div className="ai-pending">
            {files.map((p) => (
              <div key={p.key} className="ai-pfile">
                <span><Icon name="clip" size={12} /> {p.file.name}{p.done > 0 && p.done < p.file.size ? ` (${Math.round((p.done * 100) / p.file.size)}%)` : ""}</span>
                <button className="iconbtn small" aria-label="Bỏ tệp" title="Bỏ tệp" onClick={() => setFiles((x) => x.filter((y) => y.key !== p.key))}><Icon name="close" size={12} /></button>
                {p.warn && <div className="ai-warn">{p.warn}</div>}
              </div>
            ))}
          </div>
        )}
        {slash !== null && (
          <div className="ai-skillpick" role="listbox">
            {skills.filter((s) => s.name.includes(slash) || s.description.toLowerCase().includes(slash)).slice(0, 8).map((s) => (
              <button key={s.id} role="option" onClick={() => { setSkill(s); setText(""); }}>
                <b>{s.name}</b> <span className="muted">@{s.version}{s.status === "testing" ? " · chạy thử" : ""}</span>
                <div className="muted">{s.description.slice(0, 120)}</div>
              </button>
            ))}
            {!skills.length && <div className="muted pad">Chưa có kỹ năng nào.</div>}
          </div>
        )}
        <div className="ai-input">
          {skill && <span className="ai-chip">/{skill.name}@{skill.version}<button className="iconbtn small" aria-label="Bỏ kỹ năng" title="Bỏ kỹ năng" onClick={() => setSkill(null)}><Icon name="close" size={11} /></button></span>}
          <textarea
            aria-label="Câu hỏi cho trợ lý"
            placeholder={`Hỏi trợ lý, ${me.display_name || me.username}…`}
            value={text}
            rows={2}
            onChange={(e) => setText(e.target.value)}
            onKeyDown={(e) => { if (e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing) { e.preventDefault(); void send(); } }}
          />
          <div className="ai-inputbtns">
            <input ref={fileRef} type="file" multiple accept={FILE_ACCEPT} hidden aria-label="Đính kèm tệp" onChange={(e) => void pick(e.target.files)} />
            <button className="iconbtn" aria-label="Đính kèm tệp" title="Đính kèm tệp" onClick={() => fileRef.current?.click()}><Icon name="clip" /></button>
            {busy && turn !== null
              ? <button className="btn small" disabled={stopping} onClick={() => void stop()} title="Dừng lượt trả lời đang chạy; chưa có gì được tạo"><Icon name="close" size={14} /> Dừng</button>
              : <button className="btn primary small" disabled={busy || !text.trim()} onClick={() => void send()} title="Gửi (Enter)"><Icon name="send" size={14} /> Gửi</button>}
          </div>
        </div>
      </>
    );
  return (
    <aside className="ai-panel" aria-label="Trợ lý AI">
      <div className="ai-head">
        <Icon name="spark" /> <b>Trợ lý</b>
        {status?.model && <span className="muted small">{status.model}</span>}
        <button className="iconbtn" aria-label="Đóng (Alt+T)" title="Đóng (Alt+T)" onClick={onClose}><Icon name="close" /></button>
      </div>
      {body}
    </aside>
  );
}
