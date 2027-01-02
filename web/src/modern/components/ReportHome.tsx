import { useMemo, useState } from "react";
import { Icon } from "../../components/Icons";
import { buildHash } from "../../drill";
import { findReports, frequentReports, recentReports, reportTarget, type ReportGroup, type ReportItem } from "../../reportcat";
import { useApp } from "../../store";
import { canView, lockText } from "../access";

const BIG: [string, (g: string) => boolean][] = [
  ["Báo cáo tài chính", (g) => g === "Báo cáo tài chính"],
  ["Sổ kế toán", () => true],
  ["Báo cáo quản trị", (g) => g === "Báo cáo quản trị"],
  ["Báo cáo thuế", (g) => g === "Thuế"],
];
export function bigGroups(groups: ReportGroup[]): [string, ReportGroup[]][] {
  const own = (g: string) => BIG.find(([n, f]) => n !== "Sổ kế toán" && f(g))?.[0] ?? "Sổ kế toán";
  return BIG.map(([n]): [string, ReportGroup[]] => [n, groups.filter(([g]) => own(g) === n)]).filter(([, l]) => l.length);
}

export function ReportHome({ groups, open }: { groups: ReportGroup[]; open: (k: string) => void }) {
  const { me } = useApp();
  const [q, setQ] = useState("");
  const label = useMemo(() => new Map(groups.flatMap(([, xs]) => xs)), [groups]);
  const big = useMemo(() => bigGroups(groups), [groups]);
  const found = q.trim() ? findReports(groups, q) : null;
  const fresh = [...new Set([...frequentReports(), ...recentReports()])].filter((k) => label.has(k)).slice(0, 8);
  const item = ([k, l]: ReportItem, hint?: string) => {
    const t = reportTarget(k), ok = canView(me, t.mod, t.tab);
    return (
      <a key={k + l} href={buildHash(t.mod, t.tab, t.params)} className={ok ? "" : "no"} aria-disabled={!ok || undefined} title={ok ? undefined : lockText(t.mod, t.tab)}
        onClick={(e) => { if (!ok) { e.preventDefault(); return; } if (e.ctrlKey || e.metaKey || e.shiftKey || e.button !== 0) return; e.preventDefault(); open(k); }}>
        <span>{l}</span>{hint && <small>{hint}</small>}{!ok && <Icon name="lock" size={13} className="m-lock" />}
      </a>
    );
  };
  return (
    <div className="m-home">
      <div className="m-homefind searchbox"><Icon name="search" size={15} />
        <input value={q} onChange={(e) => setQ(e.target.value)} placeholder="Tìm báo cáo, ví dụ so cai, s35, cong no" aria-label="Tìm báo cáo" onKeyDown={(e) => { if (e.key === "Enter" && found?.length) open(found[0][0]); }} /></div>
      {found ? (
        <section className="m-card m-links"><h2>{found.length ? `${found.length} báo cáo khớp` : "Không có báo cáo nào khớp"}</h2>{found.map(([k, l, g]) => item([k, l], g))}</section>
      ) : <>
        {fresh.length > 0 && <div className="m-chips"><span className="m-dim">Hay dùng, gần đây</span>{fresh.map((k) => <button key={k} type="button" className="btn" onClick={() => open(k)}>{label.get(k)}</button>)}</div>}
        {big.map(([name, subs]) => (
          <section key={name} className="m-card">
            <h2>{name} <span className="m-dim">{subs.reduce((s, [, x]) => s + x.length, 0)}</span></h2>
            <div className="m-linkcols">
              {subs.map(([g, items]) => <div key={g} className="m-links">{subs.length > 1 && <h3>{g}</h3>}{items.map((x) => item(x))}</div>)}
            </div>
          </section>
        ))}
      </>}
    </div>
  );
}
