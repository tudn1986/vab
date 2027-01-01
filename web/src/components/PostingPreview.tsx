import { useEffect, useRef, useState } from "react";
import { api, errText } from "../api";
import { moneyZ } from "../format";
import { findingText, uniqueFindings, type PairFinding, type PostingPreview as Preview } from "../pairs";
import { CellText } from "./CellText";

export function PostingPreview({ method = "POST", path, body, note, onFindings }: { method?: "POST" | "PUT"; path: string; body: unknown; note?: string;  onFindings?: (fs: PairFinding[]) => void }) {
  const [p, setP] = useState<Preview | null>(null);
  const [err, setErr] = useState("");
  const [busy, setBusy] = useState(false);
  const missing = typeof body === "string" ? body : "";
  const key = missing ? "" : JSON.stringify(body);
  const seq = useRef(0);
  useEffect(() => {
    const me = ++seq.current;
    if (!key) { setP(null); setErr(""); setBusy(false); return; }
    setBusy(true);
    const t = setTimeout(() => {
      api.preview<Preview>(method, path, JSON.parse(key)).then(
        (r) => { if (me === seq.current) { setP(r); setErr(""); setBusy(false); } },
        (e) => { if (me === seq.current) { setP(null); setErr(errText(e)); setBusy(false); } },
      );
    }, 600);
    return () => clearTimeout(t);
  }, [method, path, key]);
  const tell = useRef(onFindings);
  tell.current = onFindings;
  useEffect(() => { tell.current?.(p?.findings ?? []); }, [p]);
  useEffect(() => () => tell.current?.([]), []);
  const found = uniqueFindings((p?.findings ?? []).filter((f) => f.mode !== "allow"));
  const total = (p?.lines ?? []).reduce((s, l) => s + l.amount, 0);
  return (
    <div className="pairpreview" aria-label="Bút toán sẽ ghi" aria-busy={busy}>
      <div className="vsection">Bút toán sẽ ghi {busy && <span className="muted small">đang tính…</span>}</div>
      {missing && <div className="muted small">Chưa xem được: {missing}</div>}
      {err && <div className="alert err">{err}</div>}
      {found.map((f, i) => <div key={i} className={"alert " + (f.mode === "block" ? "err" : "warn")}>{f.mode === "block" ? "Bị chặn. " : ""}{findingText(f)}</div>)}
      {p && !missing && (
        <table className="grid">
          <thead><tr><th className="u-w-90">TK Nợ</th><th>Tên, đối tượng Nợ</th><th className="u-w-90">TK Có</th><th>Tên, đối tượng Có</th><th className="u-w-140 u-ta-right">Số tiền</th><th>Diễn giải</th></tr></thead>
          <tbody>
            {p.lines.map((l, i) => (
              <tr key={i}><td><b>{l.debit}</b></td><td><CellText>{[l.debit_name, l.debit_object].filter(Boolean).join(" · ")}</CellText></td><td><b>{l.credit}</b></td><td><CellText>{[l.credit_name, l.credit_object].filter(Boolean).join(" · ")}</CellText></td><td className="u-ta-right">{moneyZ(l.amount)}</td><td className="muted"><CellText>{l.memo}</CellText></td></tr>
            ))}
            {p.later.map((l, i) => (
              <tr key={"s" + i}><td><b>{l.debit}</b></td><td><CellText>{l.debit_name}</CellText></td><td><b>{l.credit}</b></td><td><CellText>{l.credit_name}</CellText></td><td className="muted u-ta-right">chưa có</td><td className="muted"><CellText>{`Giá vốn ${l.item}, ${l.qty.replace(".", ",")}: ghi khi tính giá xuất kho`}</CellText></td></tr>
            ))}
            {!p.lines.length && !p.later.length && <tr><td colSpan={6} className="muted">Chứng từ này không ghi bút toán nào.</td></tr>}
          </tbody>
          {p.lines.length > 0 && <tfoot><tr><td colSpan={4}>Cộng phát sinh</td><td className="u-ta-right">{moneyZ(total)}</td><td /></tr></tfoot>}
        </table>
      )}
      {note && <div className="muted small">{note}</div>}
    </div>
  );
}
