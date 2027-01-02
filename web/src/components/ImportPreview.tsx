import { useEffect, useMemo, useState } from "react";
import { errText } from "../api";
import { decShow, money, moneyZ } from "../format";
import { checkImport, type ImportCheck, type Known } from "../importcheck";
import { readXlsx } from "../xlsxread";

const SHOWN = 200;
const MAX_FILE = 20 * 1024 * 1024;
const amount = (n: number) => (Number.isInteger(n) ? moneyZ(n) : decShow(n));

export function ImportPreview({ kind, file, known, busy, note, error, onImport, onCancel }: {
  kind: string; file: File; known: Known; busy: boolean;
  note?: string;
  error?: string;
  onImport: () => void; onCancel: () => void;
}) {
  const [raw, setRaw] = useState<Awaited<ReturnType<typeof readXlsx>> | null>(null);
  const [fail, setFail] = useState("");
  const [onlyBad, setOnlyBad] = useState(false);
  const tooBig = file.size > MAX_FILE;
  useEffect(() => {
    let live = true;
    setRaw(null); setFail(""); setOnlyBad(false);
    if (tooBig) return;
    readXlsx(file).then((r) => { if (live) setRaw(r); }, (e) => { if (live) setFail(errText(e)); });
    return () => { live = false; };
  }, [file, tooBig]);
  const c: ImportCheck | null = useMemo(() => (raw ? checkImport(kind, raw, known, (n) => (Number.isInteger(n) ? money(n) || "0" : decShow(n))) : null), [raw, kind, known]);
  const list = c ? (onlyBad ? c.rows.filter((r) => r.bad.length) : c.rows) : [];
  return (
    <div className="imppreview" role="region" aria-label="Xem trước tệp Excel">
      <div className="imphead">
        <b>{file.name}</b>
        {!c && !fail && !tooBig && <span className="muted">Đang đọc tệp…</span>}
        {c && <span>{c.vouchers !== null ? <>{moneyZ(c.vouchers)} chứng từ, </> : null}{moneyZ(c.rows.length)} dòng{c.total !== null ? <>, tổng <b>{moneyZ(c.total)}</b></> : null}</span>}
        {c && c.bad > 0 && <label className="chk"><input type="checkbox" checked={onlyBad} onChange={(e) => setOnlyBad(e.target.checked)} /> Chỉ {moneyZ(c.bad)} dòng cần sửa</label>}
        <span className="spacer" />
        <button type="button" className="btn ghost" disabled={busy} onClick={onCancel}>Bỏ tệp này</button>
        <button type="button" className={"btn" + (c && c.bad > 0 ? "" : " primary")} disabled={busy || (!c && !fail) || (!!c && !c.rows.length)} onClick={onImport}>{busy ? "Đang nhập…" : fail ? "Nhập không xem trước" : `Nhập ${moneyZ(c?.rows.length ?? 0)} dòng`}</button>
      </div>
      {tooBig && <div className="alert err" role="alert">Tệp vượt mức cho phép: tối đa 20 MB. Bỏ hình ảnh, định dạng thừa hoặc chia tệp rồi nhập lại.</div>}
      {c && c.totals.length > 0 && <p className="muted small" aria-label="Tổng từng cột tiền">Tổng để đối chiếu với tệp gốc. {c.totals.map((t) => `${t.name}: ${amount(t.total)}`).join("; ")}.</p>}
      {note && <div className="alert warn">{note}</div>}
      {error && <div className="alert err u-ws-pre-wrap" role="alert">{error}</div>}
      {fail && <div className="alert err" role="alert">Không xem trước được tệp này: {fail} Vẫn nhập được, VAB kiểm cả tệp và không ghi dòng nào nếu có lỗi.</div>}
      {c?.warn.map((w) => <div key={w} className="alert warn">{w}</div>)}
      {c && c.bad > 0 && !error && <div className="alert err">{moneyZ(c.bad)} dòng cần sửa trong tệp rồi chọn lại. Nhập lúc này thì VAB từ chối cả tệp, không ghi dòng nào.</div>}
      {c && c.rows.length > 0 && (
        <div className="gridwrap impgrid">
          <table className="grid compact">
            <thead><tr><th className="u-w-60">Dòng</th><th className="u-w-220">Cần sửa</th>{c.head.map((h, i) => <th key={h} className={c.num[i] ? "num" : undefined}>{h}</th>)}</tr></thead>
            <tbody>
              {list.slice(0, SHOWN).map((r) => <tr key={r.n} className={r.bad.length ? "badrow" : undefined}><td className="muted">{r.n}</td><td className="bad" title={r.bad.join("; ")}>{r.bad.join("; ")}</td>{r.cells.map((x, i) => <td key={i} className={c.num[i] ? "num" : undefined} title={x.length > 30 ? x : undefined}>{x}</td>)}</tr>)}
            </tbody>
          </table>
        </div>
      )}
      {list.length > SHOWN && <p className="muted small">Hiện {SHOWN} dòng đầu trong {moneyZ(list.length)} dòng.</p>}
    </div>
  );
}
