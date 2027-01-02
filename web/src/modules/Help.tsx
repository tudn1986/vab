import { useMemo, useState } from "react";
import { Icon } from "../components/Icons";
import { HELP_GROUPS, HELP_TOPICS, helpTopic, type HelpTopic } from "../help/content";
import type { P } from "./Modules";

const fold = (s: string) => s.normalize("NFD").replace(/[\u0300-\u036f]/g, "").replace(/đ/g, "d").replace(/Đ/g, "D").toLowerCase();
const textOf = (t: HelpTopic) => fold([t.title, t.summary, ...(t.steps ?? []), ...(t.notes ?? []), ...(t.limits ?? []), ...(t.screens ?? []).flat()].join(" "));

export function HelpModule({ tab, setTab, go }: P) {
  const [q, setQ] = useState("");
  const topic = helpTopic(tab) ?? HELP_TOPICS[0];
  const shown = useMemo(() => {
    const k = fold(q.trim());
    return k ? HELP_TOPICS.filter((t) => textOf(t).includes(k)) : HELP_TOPICS;
  }, [q]);
  return (
    <div className="page">
      <div className="pagehead"><h1>Hướng dẫn sử dụng</h1></div>
      <div className="pagebody helppage">
        <nav className="helpnav" aria-label="Mục lục hướng dẫn">
          <div className="helpsearch">
            <Icon name="search" size={15} />
            <input placeholder="Tìm trong hướng dẫn" value={q} onChange={(e) => setQ(e.target.value)} aria-label="Tìm trong hướng dẫn" />
          </div>
          {HELP_GROUPS.map((g) => {
            const items = shown.filter((t) => t.group === g);
            return items.length === 0 ? null : (
              <div key={g} className="helpgroup">
                <div className="helpgroup-title">{g}</div>
                {items.map((t) => (
                  <button key={t.id} className={"helpitem" + (t.id === topic.id ? " active" : "")} onClick={() => setTab(t.id)}>{t.title}</button>
                ))}
              </div>
            );
          })}
          {shown.length === 0 && <div className="muted small helpempty">Không có bài nào khớp.</div>}
        </nav>
        <article className="helpdoc">
          <div className="helpcrumb muted small">{topic.group}</div>
          <h2>{topic.title}</h2>
          <p className="helpsummary">{topic.summary}</p>
          {topic.steps && (
            <section>
              <h3>Các bước</h3>
              <ol>{topic.steps.map((s) => <li key={s}>{s}</li>)}</ol>
            </section>
          )}
          {topic.screens && (
            <section>
              <h3>Màn hình và mục chính</h3>
              <dl className="helpdl">{topic.screens.map(([a, b]) => <div key={a}><dt>{a}</dt><dd>{b}</dd></div>)}</dl>
            </section>
          )}
          {topic.notes && (
            <section className="helpbox note">
              <h3>Lưu ý của kế toán trưởng</h3>
              <ul>{topic.notes.map((s) => <li key={s}>{s}</li>)}</ul>
            </section>
          )}
          {topic.limits && (
            <section className="helpbox limit">
              <h3>Giới hạn hiện có</h3>
              <ul>{topic.limits.map((s) => <li key={s}>{s}</li>)}</ul>
            </section>
          )}
          {topic.links && (
            <section>
              <h3>Mở màn hình</h3>
              <div className="helplinks">
                {topic.links.map((l) => <button key={l.label} className="btn" onClick={() => go(l.m, l.t)}><Icon name="report" size={15} /> {l.label}</button>)}
              </div>
            </section>
          )}
        </article>
      </div>
    </div>
  );
}
