import { createContext, useContext, useEffect, useState, type ReactNode } from "react";
import { BackBar } from "../../components/Drill";
import { ReportExcel } from "../../components/DataTable";
import { ExportButtons } from "../../components/Export";
import { MODE_KEY, PrintHead, reportMode, SignBlock, type ReportFrameProps, type ReportMode } from "../../modules/Books";
import { reportScope, scopeText } from "../../modules/Branches";
import { REGIME_NAMES, useRegime } from "../../regime";
import { useApp } from "../../store";

export const StampCtx = createContext<{ at: string; mark: () => void } | null>(null);
export const nowText = (d = new Date()) => `${String(d.getDate()).padStart(2, "0")}/${String(d.getMonth() + 1).padStart(2, "0")}/${d.getFullYear()} ${String(d.getHours()).padStart(2, "0")}:${String(d.getMinutes()).padStart(2, "0")}`;

const KEEP = /^(TK|GTGT|TNCN|TNDN|TSCĐ|CCDC|BHXH|BHYT|BHTN|KPCĐ|DN|NVL|VND|USD|EUR|XML|MST|HĐ|TT|VAT|VTHH|NCC|KH|P&L|[IVX]{2,}|[A-Z]*\d[\w/.-]*)$/;
export function sentence(t: string): string {
  const letters = t.replace(/[^\p{L}]/gu, "");
  const up = [...letters].filter((c) => c !== c.toLocaleLowerCase("vi")).length;
  if (!letters || up / letters.length < 0.7) return t;
  let first = true;
  return t.split(/(\s+)/).map((w) => {
    if (!w.trim()) return w;
    const core = w.replace(/^[("]+|[)",.:;]+$/g, "");
    const out = KEEP.test(core) || core !== core.toLocaleUpperCase("vi") ? w : w.toLocaleLowerCase("vi");
    if (first) { first = false; return out.charAt(0).toLocaleUpperCase("vi") + out.slice(1); }
    return out;
  }).join("");
}
const textOf = (n: ReactNode): string | null => (typeof n === "string" ? n : typeof n === "number" ? String(n) : n === null || n === undefined || typeof n === "boolean" ? "" : Array.isArray(n) ? n.reduce<string | null>((s, x) => { const t = textOf(x); return s === null || t === null ? null : s + t; }, "") : null);

export function ReportTitle({ children }: { children: ReactNode }) {
  const t = textOf(children);
  return t === null ? <>{children}</> : <><span className="m-screen">{sentence(t)}</span><span className="m-print">{children}</span></>;
}

const useScope = (form?: string) => { const s = reportScope(form); return s ? scopeText(s) : "Toàn công ty"; };

export function ReportMeta({ form, source = "từ sổ VAB" }: { form?: string; source?: string }) {
  const regime = REGIME_NAMES[useRegime()]?.replace(/ \(.*\)$/, "") ?? "";
  const at = useContext(StampCtx)?.at;
  const scope = useScope(form);
  return (
    <div className="m-meta">
      {form && <span>Mẫu {form}</span>}
      <span>{regime}{form ? "" : ` · ${scope}`}</span>
      {at && <span>Lập lúc {at}, {source}</span>}
    </div>
  );
}

export function Report({ title, sub, tools, children, excel, form, sign = true, signDate, filtered }: ReportFrameProps) {
  const { dataRev } = useApp();
  const [mode, setMode] = useState<ReportMode>(reportMode);
  const stamp = useContext(StampCtx);
  const mark = stamp?.mark;
  useEffect(() => { mark?.(); }, [mark, dataRev, title]);
  const scope = useScope(form);
  const flip = () => setMode((m) => { const n = m === "print" ? "work" : "print"; try { localStorage.setItem(MODE_KEY, n); } catch {  } return n; });
  return (
    <div className={"listpage m-report report-" + mode}>
      <BackBar />
      <div className="toolbar m-bar">
        {tools}
        <div className="spacer" />
        <button type="button" className={"btn t" + (mode === "print" ? " on" : "")} aria-pressed={mode === "print"} onClick={flip} title="Xem đúng như khi in: đơn vị, mã mẫu, phần ký">Bản in</button>
        <ExportButtons excel={excel} />
      </div>
      {mode === "work" && (
        <div className="m-rh noprint">
          <div>
            <h2>{sentence(title)}{filtered ? " (bản lọc)" : ""}</h2>
            <p>{[sub, `Phạm vi: ${scope}`].filter(Boolean).join(" · ")}</p>
            {filtered && <p className="m-warn">Bản lọc: {filtered}. Không phải mẫu sổ theo quy định{form ? ` (${form})` : ""}.</p>}
          </div>
          <ReportMeta form={filtered ? undefined : form} />
        </div>
      )}
      <div className="m-printhead"><PrintHead title={title} sub={sub} form={form} filtered={filtered} /></div>
      <ReportExcel.Provider value={!!excel}>{children}</ReportExcel.Provider>
      {sign && <SignBlock date={signDate} />}
    </div>
  );
}
