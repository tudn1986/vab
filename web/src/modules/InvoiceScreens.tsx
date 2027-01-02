import { useEffect, useRef, useState, type FormEvent } from "react";
import { ApiError, api, errText, type MatchField } from "../api";
import type { InvModel, TvanChallenge, TvanInfo } from "./InvoiceView";

export function reasonLines(info: Pick<TvanInfo, "why" | "name" | "others">): string[] {
  const name = info.name;
  switch (info.why) {
    case "no_code":
      if (info.others?.length) return ["VAB không nhận ra mã tra cứu trên hóa đơn này."];
      return [`Nhà cung cấp ${name} không ghi mã tra cứu trong dữ liệu hóa đơn gửi cơ quan thuế.`, "VAB lấy dữ liệu từ Cổng thuế nên cũng không có mã này."];
    case "need_xml": return ["Dữ liệu chi tiết không có mã. Đăng nhập Cổng thuế để VAB tìm tiếp trong tệp XML."];
    case "google": return [`Trang của ${name} dùng xác nhận của Google, chỉ làm được trên trình duyệt.`];
    case "cloudflare": return [`Trang của ${name} dùng xác nhận của Cloudflare, chỉ làm được trên trình duyệt.`];
    case "login": return ["Trang của điện lực đòi đăng nhập bằng mã khách hàng."];
    case "not_built": return [`VAB chưa tải thẳng được từ ${name}.`];
    case "no_page": return [`VAB chưa tìm được trang tra cứu công khai của ${name}.`];
    case "unknown": return ["Dữ liệu hóa đơn không cho biết nhà cung cấp, hoặc nhà này chưa có trong danh bạ VAB."];
    default: return [];
  }
}

export interface Field { label: string; value: string; kind: "seller" | "series" | "number" | "code" }

const upper = (s: string) => s.charAt(0).toUpperCase() + s.slice(1);

export function fieldsOf(info: Pick<TvanInfo, "need" | "lookup_code">, m: Pick<InvModel, "seller" | "series" | "number">, code = ""): Field[] {
  const lookup = info.lookup_code || code;
  const out: Field[] = [];
  const first = info.need.split(/[.;]/)[0].trim();
  if (/^mở /i.test(first)) return out;
  const add = (label: string, value: string, kind: Field["kind"]) => { if (value && !out.some((f) => f.kind === kind)) out.push({ label, value, kind }); };
  parts: for (const chunk of first.split(",")) {
    const c = chunk.trim();
    if (/^(rồi|hoặc)\b/i.test(c)) break parts;
    for (const item of c.split(" và ").map((x) => x.trim()).filter(Boolean)) {
      if (/theo ảnh|xác nhận/i.test(item)) continue;
      const low = item.toLowerCase();
      if (low.includes("mã số thuế")) add(upper(item), m.seller.tax, "seller");
      else if (low.includes("số hóa đơn")) add(upper(item), m.number, "number");
      else add(upper(item), lookup, "code");
    }
  }
  if (!first) {
    add("Mã số thuế người bán", m.seller.tax, "seller");
    add("Ký hiệu hóa đơn", m.series, "series");
    add("Số hóa đơn", m.number, "number");
    add("Mã tra cứu", lookup, "code");
  }
  return out;
}

export const identityOf = (m: Pick<InvModel, "seller" | "series" | "number">): Field[] => [
  { label: "Mã số thuế người bán", value: m.seller.tax, kind: "seller" as const },
  { label: "Ký hiệu hóa đơn", value: m.series, kind: "series" as const },
  { label: "Số hóa đơn", value: m.number, kind: "number" as const },
].filter((f) => f.value);

export const askSellerText = (m: Pick<InvModel, "series" | "number">) =>
  `Nhờ công ty gửi giúp bản PDF hoặc mã tra cứu của hóa đơn ký hiệu ${m.series}, số ${m.number}. Cảm ơn.`;

async function copy(text: string, box?: HTMLInputElement | HTMLTextAreaElement | null): Promise<string> {
  try { await navigator.clipboard.writeText(text); return "Đã chép"; }
  catch { box?.select(); return "Bấm Ctrl+C để chép"; }
}

export function CopyRow({ label, value, onUse }: { label: string; value: string; onUse?: (v: string) => void }) {
  const [said, setSaid] = useState("");
  const box = useRef<HTMLInputElement>(null);
  return <>
    <span className="invwin-label">{label}</span>
    <span className="invwin-copy">
      <input ref={box} readOnly aria-label={label} value={value} onFocus={(e) => e.target.select()} />
      <button type="button" className="btn small" aria-label={`Chép ${label}`} onClick={() => void copy(value, box.current).then(setSaid)}>Chép</button>
      {onUse && <button type="button" className="btn small" aria-label={`Dùng ${label} làm mã tra cứu`} onClick={() => onUse(value)}>Dùng làm mã tra cứu</button>}
      <span className="small muted" role="status">{said}</span>
    </span>
  </>;
}

export const FieldRows = ({ fields }: { fields: Field[] }) => fields.length ? <div className="invwin-grid">{fields.map((f) => <CopyRow key={f.kind + f.label} label={f.label} value={f.value} />)}</div> : null;

const Open = ({ info }: { info: Pick<TvanInfo, "page" | "name"> }) => info.page
  ? <a className="btn" href={info.page} target="_blank" rel="noopener noreferrer">Mở trang tra cứu của {info.name}</a> : null;

const Link = ({ link }: { link: string }) => link ? <div className="small invwin-wrap">Địa chỉ tra cứu người bán ghi trên hóa đơn (VAB không kiểm chứng): <code>{link}</code></div> : null;

const Reason = ({ info, tone }: { info: Pick<TvanInfo, "why" | "name" | "others">; tone: "warn" | "info" }) => {
  const lines = reasonLines(info);
  return lines.length ? <div className={`alert ${tone}`} role="status">{lines.map((l) => <div key={l}>{l}</div>)}</div> : null;
};

const FIELD_NAME: Record<MatchField, string> = { seller: "người bán", series: "ký hiệu", number: "số hóa đơn" };
const LIST = (f: MatchField[]) => f.map((x) => FIELD_NAME[x]).join(", ");

export function MatchLine({ matched }: { matched: MatchField[] }) {
  const all: MatchField[] = ["seller", "series", "number"];
  const got = all.filter((f) => matched.includes(f)), miss = all.filter((f) => !matched.includes(f));
  if (!miss.length) return <div className="alert ok" role="status">Đã khớp với hóa đơn đang xem: người bán, ký hiệu và số hóa đơn.</div>;
  return <div className="alert warn" role="status">
    {got.length ? `Đã khớp: ${LIST(got)}. ` : "VAB chưa đối chiếu được trường nào của tệp này với hóa đơn đang xem. "}
    {`Chưa đối chiếu được: ${LIST(miss)} (nhà cung cấp không cho biết, hoặc hóa đơn đang xem thiếu). Hãy xem kỹ bản gốc trước khi dùng.`}
  </div>;
}

const byCaptcha = (code: string) => code.startsWith("tvan_captcha_") || code === "tvan_not_found";

export function CaptchaScreen({ info, body, code, onPdf, onError }: {
  info: TvanInfo;  body: () => Record<string, unknown>; code: string; onPdf: (r: { blob: Blob; matched: MatchField[] }) => void;
  onError: (e: { code: string; message: string }) => void;
}) {
  const [ch, setCh] = useState<TvanChallenge | null>(null);
  const [val, setVal] = useState("");
  const [x, setX] = useState(0);
  const [err, setErr] = useState("");
  const [busy, setBusy] = useState("");
  const [retry, setRetry] = useState(0);
  const live = useRef(true);
  const field = useRef<HTMLInputElement>(null);
  async function load(typed?: { id: string; answer: string }, allowRetry = true): Promise<void> {
    setBusy(`Đang lấy bản gốc từ ${info.name}…`);
    try {
      const r = await api.fileMatch("/gdt/tvan/pdf", { ...body(), ...(typed ? { captcha: typed } : {}) });
      if (live.current) onPdf(r);
    } catch (e) {
      if (!live.current) return;
      const code = e instanceof ApiError ? e.code : "";
      if (!byCaptcha(code)) { onError({ code, message: errText(e) }); return; }
      setErr(errText(e)); setBusy(""); setCh(null);
      if (allowRetry) setRetry((n) => n + 1);
    }
  }
  async function ask(retryNow = false): Promise<void> {
    if (!retryNow) setErr("");
    setBusy(`Đang lấy mã xác nhận của ${info.name}…`); setCh(null); setVal(""); setX(0);
    try {
      const c = await api.ask<TvanChallenge>("/gdt/tvan/captcha", body());
      if (!live.current) return;
      if (c.ready) { setErr(""); await load(undefined, !retryNow); return; }
      setCh(c); setBusy("");
    } catch (e) {
      if (!live.current) return;
      if (e instanceof ApiError && (e.code === "tvan_no_code" || e.code === "tvan_mismatch")) { onError({ code: e.code, message: errText(e) }); return; }
      setErr(errText(e)); setBusy("");
    }
  }
  useEffect(() => { live.current = true; void ask(); return () => { live.current = false; }; }, []); // eslint-disable-line react-hooks/exhaustive-deps
  useEffect(() => { if (retry) void ask(true); }, [retry]); // eslint-disable-line react-hooks/exhaustive-deps
  useEffect(() => { if (ch) field.current?.focus(); }, [ch]);
  const slider = ch?.kind === "slider";
  const send = (e: FormEvent) => {
    e.preventDefault();
    if (!ch || busy) return;
    if (!slider && !val.trim()) { setErr("Nhập mã xác nhận."); field.current?.focus(); return; }
    setErr("");
    void load({ id: ch.id, answer: slider ? String(x) : val.trim() });
  };
  const pct = (n: number, of: number) => `${(of ? n / of : 0) * 100}%`;
  return (
    <form onSubmit={send} className="invwin-stack">
      {err && <div className="alert err" role="alert">{err}</div>}
      {busy && <div role="status">{busy}</div>}
      {ch && !busy && (slider
        ? <>
          <label htmlFor="tvan-slide">{info.name} cần xác nhận: kéo thanh trượt để mảnh ghép khớp vào chỗ khuyết.</label>
          <div className="invwin-slide" style={{ width: ch.width }}>
            <img src={ch.image} alt="Ảnh có chỗ khuyết" />
            <img className="invwin-piece" src={ch.piece} alt="Mảnh ghép" style={{ left: pct(x, ch.width), top: pct(ch.piece_y, ch.height), width: pct(ch.piece_width, ch.width) }} />
          </div>
          <input id="tvan-slide" ref={field} className="invwin-range" type="range" min={0} max={Math.max(1, ch.width - ch.piece_width)} value={x} onChange={(e) => setX(Number(e.target.value))} style={{ width: ch.width }} />
        </>
        : <label className="field">{info.name} cần mã xác nhận, gõ các ký tự trong ảnh
          <span className="invwin-copy">
            <img className="invwin-captcha" src={ch.image} alt="Ảnh mã xác nhận" />
            <input ref={field} className="invwin-short" aria-label="Mã xác nhận" autoComplete="off" autoCapitalize="off" spellCheck={false} maxLength={32} value={val} onChange={(e) => setVal(e.target.value)} />
          </span></label>)}
      {!busy && <span className="invwin-copy">
        {ch && <button type="submit" className="btn primary">Xem bản gốc</button>}
        <button type="button" className="btn" onClick={() => void ask()}>{ch ? "Đổi ảnh khác" : "Lấy mã xác nhận"}</button>
      </span>}
      {}
      {(info.lookup_code || code) && <div className="invwin-grid"><CopyRow label="Mã tra cứu" value={info.lookup_code || code} /></div>}
      <Open info={info} />
    </form>
  );
}

function CodeForm({ info, code, onCode }: { info: TvanInfo; code: string; onCode: (c: string) => void }) {
  const [typed, setTyped] = useState(code);
  return (
    <form className="invwin-copy invwin-end" onSubmit={(e) => { e.preventDefault(); if (typed.trim()) onCode(typed.trim()); }}>
      <label className="field invwin-fieldbox">Nhập mã tra cứu
        <input autoComplete="off" spellCheck={false} maxLength={100} value={typed} onChange={(e) => setTyped(e.target.value)} /></label>
      <button type="submit" className="btn primary" disabled={!typed.trim()}>{info.pdf ? "Xem bản gốc" : "Dùng mã này"}</button>
    </form>
  );
}

export function NoCodeScreen({ info, m, code, onCode, note }: { info: TvanInfo; m: InvModel; code: string; onCode: (c: string) => void; note?: string }) {
  const [said, setSaid] = useState("");
  const msg = askSellerText(m);
  const known = info.why !== "unknown" && !!info.name;
  return (
    <div className="invwin-stack">
      {note && <div className="alert err" role="alert">{note}</div>}
      <Reason info={info} tone="warn" />
      {info.others.length > 0 && <>
        <div>Các ô khác trên hóa đơn, có thể một ô là mã tra cứu:</div>
        <div className="invwin-grid">{info.others.map(([k, v], i) => <CopyRow key={i} label={k} value={v} onUse={known ? onCode : undefined} />)}</div>
      </>}
      {known && <CodeForm key={code} info={info} code={code} onCode={onCode} />}
      <div className="invwin-ask">
        <div className="small muted">Hoặc nhờ người bán gửi:</div>
        <p className="invwin-msg">{msg}</p>
        <span className="invwin-copy">
          <button type="button" className="btn small" onClick={() => void copy(msg).then(setSaid)}>Chép lời nhắn</button>
          <span className="small muted" role="status">{said}</span>
        </span>
      </div>
      <FieldRows fields={identityOf(m)} />
      <Open info={info} />
      <Link link={info.link} />
    </div>
  );
}

const prefilled = (info: TvanInfo) => /[?&]mst=/.test(info.page) && /[?&]sec=/.test(info.page);

export function ExternalScreen({ info, m, code }: { info: TvanInfo; m: InvModel; code: string }) {
  const fields = info.why === "login" ? [] : fieldsOf(info, m, code);
  return (
    <div className="invwin-stack">
      <Reason info={info} tone="info" />
      {prefilled(info) && <div>Trang của {info.name} đã điền sẵn mã số thuế và mã tra cứu, bạn chỉ cần làm bước xác nhận của họ.</div>}
      {info.need && info.why !== "no_page" && !fields.length && <div>{info.need}</div>}
      {}
      {fields.length > 0 && <div>{info.why === "no_page" ? "Mở đường dẫn trong thư báo của người bán, hoặc hỏi người bán. Các giá trị của hóa đơn này:" : "Chép từng ô sang trang của họ:"}</div>}
      <FieldRows fields={fields} />
      <Open info={info} />
      <Link link={info.link} />
    </div>
  );
}

export function FailedScreen({ info, m, code, error, onRetry, onCode }: { info: TvanInfo | null; m: InvModel; code: string; error: { code: string; message: string }; onRetry: () => void; onCode?: (c: string) => void }) {
  const [other, setOther] = useState(false);
  const [typed, setTyped] = useState("");
  const wrong = error.code === "tvan_mismatch";
  const fields = info?.page && (info.lookup_code || code) ? fieldsOf(info, m, code) : [];
  return (
    <div className="invwin-stack">
      {info?.name && <b>{wrong ? `Tệp của ${info.name} không phải hóa đơn này` : `Chưa lấy được bản gốc từ ${info.name}`}</b>}
      <div className="alert err" role="alert">{error.message}</div>
      <span className="invwin-copy">
        <button type="button" className="btn primary" onClick={onRetry}>Tải lại</button>
        {info && <Open info={info} />}
        {info?.pdf && onCode && <button type="button" className="btn" aria-expanded={other} onClick={() => setOther(!other)}>Nhập mã khác</button>}
      </span>
      {other && onCode && <form className="invwin-copy invwin-end" onSubmit={(e) => { e.preventDefault(); if (typed.trim()) onCode(typed.trim()); }}>
        <label className="field invwin-fieldbox">Mã tra cứu khác
          <input autoComplete="off" spellCheck={false} maxLength={100} value={typed} onChange={(e) => setTyped(e.target.value)} /></label>
        <button type="submit" className="btn" disabled={!typed.trim()}>Thử mã này</button>
      </form>}
      {fields.length > 0 && <>
        <div>Hoặc chép từng ô sang trang của họ:</div>
        <FieldRows fields={fields} />
      </>}
      {info?.link && <Link link={info.link} />}
    </div>
  );
}
