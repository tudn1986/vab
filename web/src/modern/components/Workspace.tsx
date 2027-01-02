import { watchNames } from "../../names";
import { Fragment, useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { defaultTab, moduleOf, Pane, tabLabel } from "../../App";
import { isAiKey, setBaseTitle } from "../../a11y";
import { ONE_PERIOD_NOTE, useOnePeriod } from "../../period";
import { reportBranch } from "../../api";
import { AskHost } from "../../components/Ask";
import { AssistantPanel } from "../../components/Assistant";
import { Icon } from "../../components/Icons";
import { MODULES, quickBackup, Stopped, useBigFont, useLeave, useShutdown } from "../../components/Shell";
import { fitTabs } from "../../components/TabBar";
import { toast, ToastHost } from "../../components/Toast";
import { VoucherSearch } from "../../components/VoucherSearch";
import { buildHash, parseHash } from "../../drill";
import { topicForModule } from "../../help/content";
import { BranchFields, limitedBranches, scopeText, useBranchScope } from "../../modules/Branches";
import { useRegime, REGIME_NAMES } from "../../regime";
import { SCREENS } from "../../screens";
import { useApp, type WorkTab } from "../../store";
import { canModule, firstOpen, lockText, screensOf } from "../access";
import { MENU, modernTabs } from "../nav";
import { Palette } from "./Palette";
import { Pop } from "./Pop";

const NARROW_KEY = "vab.m.narrow";
const NARROW_AT = "screen and (max-width: 1100px)";
const LABEL = new Map(MODULES.map((m) => [m.id, m]));

function useNarrow(): [boolean, () => void] {
  const small = () => typeof window !== "undefined" && typeof window.matchMedia === "function" && window.matchMedia(NARROW_AT).matches;
  const [n, setN] = useState(() => { try { const s = localStorage.getItem(NARROW_KEY); return s === null ? small() : s === "1"; } catch { return small(); } });
  useEffect(() => {
    if (typeof window.matchMedia !== "function") return;
    const m = window.matchMedia(NARROW_AT), f = () => { try { if (localStorage.getItem(NARROW_KEY) !== null) return; } catch {  } setN(m.matches); };
    m.addEventListener?.("change", f);
    return () => m.removeEventListener?.("change", f);
  }, []);
  return [n, () => setN((x) => { try { localStorage.setItem(NARROW_KEY, x ? "0" : "1"); } catch {  } return !x; })];
}

export function openHash(me: Parameters<typeof firstOpen>[0], mod: string): string {
  const order = modernTabs(mod, (SCREENS[mod] ?? []).filter((s) => !s.dup)).map((t) => t.id);
  return buildHash(mod, firstOpen(me, mod, defaultTab(mod), order.length ? order : screensOf(mod)));
}

function OrgCard() {
  const { company } = useApp();
  const s = useBranchScope();
  const regime = (REGIME_NAMES[useRegime()] ?? "").replace(/ \(.*\)$/, "").replace("Thông tư", "TT").replace("/TT-BTC", "");
  const branch = reportBranch();
  const sub = `${s.all.length > 1 ? (branch || limitedBranches() ? `Số liệu: ${scopeText(branch)}` : "Toàn công ty") : ""}${s.all.length > 1 && regime ? " · " : ""}${regime}`;
  const body = <><Icon name="folder" size={17} className="m-orgicon" /><b>{company}</b><small>{sub}</small></>;
  if (s.all.length < 2) return <div className="m-org" title={`${company}. ${sub}`}>{body}</div>;
  return (
    <div className={"m-orgbox" + (branch ? " narrowed" : "")}>
      <Pop menu={false} cls="m-org" title="Đổi chi nhánh làm việc và phạm vi số liệu báo cáo" button={body}><div className="m-orgpick"><BranchFields s={s} /></div></Pop>
    </div>
  );
}

function Nav({ current, onModule }: { current: string; onModule: (id: string) => void }) {
  const { me } = useApp();
  return (
    <nav className="m-nav" aria-label="Phân hệ">
      {MENU.map(([group, ids]) => (
        <Fragment key={group || "home"}>
          {group && <h6>{group}</h6>}
          {ids.map((id) => {
            const m = LABEL.get(id)!;
            const locked = !canModule(me, id);
            const why = locked ? `${m.label}: ${lockText(id, screensOf(id)[0] ?? "")}` : m.label;
            return (
              <a key={id} href={`#/${id}`} className={(id === current ? "on" : "") + (locked ? " no" : "")} aria-current={id === current ? "page" : undefined} aria-disabled={locked || undefined} title={why}
                onClick={(e) => {
                  if (locked) { e.preventDefault(); toast(why, "info"); return; }
                  if (e.ctrlKey || e.metaKey || e.shiftKey || e.button !== 0) return;
                  e.preventDefault(); onModule(id);
                }}>
                <Icon name={id === "system" ? "sliders" : m.icon} size={18} />
                <span>{m.label}</span>
                {locked && <Icon name="lock" size={13} className="m-lock" />}
              </a>
            );
          })}
        </Fragment>
      ))}
    </nav>
  );
}

function WorkTabs() {
  const { work } = useApp();
  const bar = useRef<HTMLDivElement>(null);
  const sizes = useRef(new Map<string, number>());
  const [on, setOn] = useState<Set<number> | null>(null);
  const key = work.tabs.map((t) => `${t.uid}:${tabLabel(t)}:${t.dirty ? 1 : 0}`).join("|");
  const measure = useCallback(() => {
    const el = bar.current;
    if (!el || !el.clientWidth) return;
    el.querySelectorAll<HTMLElement>("[data-uid]").forEach((b) => sizes.current.set(b.dataset.uid!, b.offsetWidth + 2));
    if (work.tabs.some((t) => !sizes.current.has(t.uid))) { setOn(null); return; }
    const next = fitTabs(work.tabs.map((t) => sizes.current.get(t.uid)!), work.tabs.findIndex((t) => t.uid === work.active), el.clientWidth - (work.closedCount ? 34 : 0), 96);
    setOn((o) => (o && o.size === next.size && [...next].every((i) => o.has(i)) ? o : next));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key, work.active, work.closedCount > 0]);
  useLayoutEffect(measure, [measure]);
  useLayoutEffect(() => { if (on === null) measure(); }, [on, measure]);
  useEffect(() => {
    if (typeof ResizeObserver === "undefined" || !bar.current) return;
    const r = new ResizeObserver(() => measure());
    r.observe(bar.current);
    return () => r.disconnect();
  }, [measure]);
  const hidden = on ? work.tabs.filter((_, i) => !on.has(i)) : [];
  const canClose = (t: WorkTab) => work.tabs.length > 1 || t.kind !== "page";
  return (
    <div className="m-worktabs" ref={bar}>
      <div role="tablist" aria-label="Thẻ làm việc" className="m-wlist">
        {work.tabs.map((t, i) => {
          if (on && !on.has(i)) return null;
          const cur = t.uid === work.active, label = tabLabel(t);
          return (
            <div key={t.uid} data-uid={t.uid} className={"m-wtab" + (cur ? " active" : "")}>
              <a role="tab" aria-selected={cur} href={t.hash || "#"} title={t.dirty ? `${label} (chưa cất)` : label}
                onClick={(e) => { if (e.ctrlKey || e.metaKey || e.shiftKey || e.button !== 0) return; e.preventDefault(); work.show(t.uid); }}
                onAuxClick={(e) => { if (e.button === 1) { e.preventDefault(); void work.close(t.uid); } }}>
                <span>{label}</span>{t.dirty && <i className="m-dirty" role="img" aria-label="chưa cất" />}
              </a>
              {canClose(t) && <button type="button" className="m-wclose" aria-label={`Đóng thẻ ${label}`} title="Đóng thẻ" onClick={() => void work.close(t.uid)}><Icon name="close" size={12} /></button>}
            </div>
          );
        })}
      </div>
      {hidden.length > 0 && (
        <Pop cls="m-wmore" title={`Còn ${hidden.length} thẻ: ${hidden.map(tabLabel).join(", ")}`} button={<>Thêm thẻ ({hidden.length}) <Icon name="down" size={12} /></>}>
          {hidden.map((t) => <button key={t.uid} role="menuitem" onClick={() => work.show(t.uid)}>{tabLabel(t)}{t.dirty ? " (chưa cất)" : ""}</button>)}
        </Pop>
      )}
      {work.closedCount > 0 && <button type="button" className="m-ib" title="Mở lại thẻ vừa đóng" aria-label="Mở lại thẻ vừa đóng" onClick={work.reopen}><Icon name="undo" size={15} /></button>}
    </div>
  );
}

function UserMenu({ onStop }: { onStop: { onServer: boolean; quit: () => Promise<void> } }) {
  const { me } = useApp();
  const [big, toggleBig] = useBigFont();
  const [one, toggleOne] = useOnePeriod();
  const leave = useLeave();
  const name = me.display_name || me.username;
  return (
    <Pop right cls="m-user" title={name} label={`Người dùng ${name}`} button={<><span className="m-ava">{name.slice(0, 1).toUpperCase()}</span><Icon name="down" size={12} /></>}>
      <h6>{name} · {me.username} · {me.is_admin ? "Quản trị" : "Kế toán"}</h6>
      <button role="menuitem" onClick={() => { location.hash = "/system/password"; }}>Đổi mật khẩu</button>
      <button role="menuitem" onClick={toggleBig}>{big ? "Cỡ chữ thường" : "Cỡ chữ lớn"}</button>
      <button role="menuitem" title={ONE_PERIOD_NOTE} onClick={toggleOne}>{one ? "Mỗi báo cáo nhớ kỳ riêng" : "Một kỳ cho mọi báo cáo"}</button>
      {me.is_admin && <><hr /><button role="menuitem" onClick={() => quickBackup(false)}>Sao lưu ngay</button><button role="menuitem" onClick={() => quickBackup(true)}>Tải bản sao lưu</button></>}
      <hr />
      {me.is_admin && onStop.onServer && <button role="menuitem" onClick={() => void onStop.quit()}>Thoát VAB</button>}
      <button role="menuitem" onClick={leave}>Đăng xuất</button>
    </Pop>
  );
}

function nextRegion(d: 1 | -1): boolean {
  if (document.querySelector(".overlay")) return false;
  const pane = [...document.querySelectorAll<HTMLElement>(".pane")].find((p) => !p.hidden);
  const see = (e?: HTMLElement | null) => (e && e.offsetParent !== null ? e : null);
  const first = (q: string) => { for (const e of pane?.querySelectorAll<HTMLElement>(q) ?? []) if (see(e)) return e; return null; };
  const CTL = ":is(button, input, select, a[href], [tabindex='0']):not(:disabled):not([tabindex='-1'])";
  const at: [string, HTMLElement | null][] = [
    [".m-nav", document.querySelector<HTMLElement>(".m-nav a.on") ?? document.querySelector<HTMLElement>(".m-nav a")],
    [".m-tabs", first(".m-tabs .tab.active") ?? first(".m-tabs .tab")],
    [".toolbar", first(`.toolbar ${CTL}`)],
    ["table.grid", first("table.grid[tabindex='0']") ?? first(`table.grid ${CTL}`)],
    [".m-act, .m-foot", first(`.m-act ${CTL}`)],
  ];
  const l = at.filter(([, e]) => e), cur = l.findIndex(([q]) => document.activeElement?.closest(q));
  if (!l.length) return false;
  const to = cur < 0 ? (d > 0 ? Math.min(1, l.length - 1) : l.length - 1) : (cur + d + l.length) % l.length;
  l[to][1]!.focus();
  return true;
}

export function Workspace() {
  const { me, work, company, remote, refresh } = useApp();
  const stop = useShutdown();
  const [taking, setTaking] = useState(false);
  const [narrow, toggleNarrow] = useNarrow();
  const [ai, setAi] = useState(false);
  const [find, setFind] = useState(false);
  const [search, setSearch] = useState<string | null>(null);
  const cur = work.tabs.find((t) => t.uid === work.active);
  const mod = moduleOf(cur);
  useEffect(() => { setBaseTitle(`${LABEL.get(mod)?.label ?? "VAB"} · ${company} · VAB Kế toán`); }, [mod, company]);
  const move = useRef(work.move);
  move.current = work.move;
  useEffect(() => {
    const k = (e: KeyboardEvent) => {
      if (e.altKey && (e.key === "PageUp" || e.key === "PageDown")) { if (document.querySelector(".overlay.ask")) return; e.preventDefault(); move.current(e.key === "PageUp" ? -1 : 1); }
      else if (e.key === "F6" && !e.ctrlKey && !e.altKey) { if (nextRegion(e.shiftKey ? -1 : 1)) e.preventDefault(); }
      else if (isAiKey(e)) { e.preventDefault(); setAi((x) => !x); }
      else if (e.ctrlKey && !e.shiftKey && !e.altKey && e.key.toLowerCase() === "s") e.preventDefault();
      else if (e.ctrlKey && !e.shiftKey && !e.altKey && e.key.toLowerCase() === "k") { e.preventDefault(); setFind(true); }
    };
    window.addEventListener("keydown", k);
    return () => window.removeEventListener("keydown", k);
  }, []);
  useEffect(watchNames, []);
  const openModule = (id: string) => work.openModule(id, openHash(me, id));
  if (stop.stopped) return <Stopped text={stop.stopped} />;
  return (
    <div className={"m-app" + (narrow ? " min" : "") + (ai ? " with-ai" : "")}>
      <a className="m-skip" href="#m-main" onClick={(e) => { e.preventDefault(); document.getElementById("m-main")?.focus(); }}>Tới nội dung</a>
      <div className="m-side">
        <div className="m-brand">
          <button type="button" className="m-ib" aria-pressed={narrow} aria-label={narrow ? "Mở rộng menu" : "Thu gọn menu"} title={narrow ? "Mở rộng menu" : "Thu gọn menu"} onClick={toggleNarrow}><Icon name="menu" size={16} /></button>
          <span className="m-logo" aria-hidden="true">V</span><span className="m-name">VAB Modern</span>
        </div>
        <OrgCard />
        <Nav current={mod} onModule={openModule} />
      </div>
      <div className="m-main">
        <header className="m-top">
          <WorkTabs />
          <div className="m-right">
            <button type="button" className="m-cmd" aria-haspopup="dialog" onClick={() => setFind(true)} title="Tìm phân hệ, chứng từ, báo cáo, danh mục, thao tác (Ctrl+K)"><Icon name="search" size={15} /><span>Tìm mọi thứ</span><kbd>Ctrl K</kbd></button>
            <button type="button" className="m-ib" aria-pressed={ai} aria-label="Trợ lý AI" title="Trợ lý AI (Alt+T)" onClick={() => setAi((x) => !x)}><Icon name="spark" size={16} /></button>
            <button type="button" className="m-ib" aria-label="Hướng dẫn sử dụng phân hệ này" title="Hướng dẫn sử dụng phân hệ này" onClick={() => { location.hash = `/help/${topicForModule(mod)}`; }}><Icon name="help" size={17} /></button>
            <UserMenu onStop={stop} />
          </div>
        </header>
        {stop.banner}
        {remote && (
          <div className="newdata" role="status">
            Có số liệu mới từ máy khác lúc {new Date(remote.at).toLocaleTimeString("vi-VN", { hour: "2-digit", minute: "2-digit" })}. Danh sách chứng từ đã tự cập nhật; sổ, báo cáo và các danh sách khác vẫn giữ số đang xem.
            <button type="button" className="btn small" disabled={taking} onClick={() => { setTaking(true); void refresh().then((e) => { setTaking(false); if (e) toast(`Chưa cập nhật được số liệu: ${e}`, "err"); }); }}>{taking ? "Đang cập nhật…" : "Cập nhật"}</button>
          </div>
        )}
        <main className="panes m-panes" id="m-main" tabIndex={-1}>
          {work.tabs.map((t) => <Pane key={t.uid} tab={t} active={t.uid === work.active} />)}
        </main>
      </div>
      {ai && <AssistantPanel onClose={() => setAi(false)} context={{ module: mod, hash: location.hash }} />}
      {find && <Palette module={mod} tab={parseHash(cur?.hash ?? "").tab} onModule={openModule} onVouchers={setSearch} onAssistant={() => setAi(true)} onClose={() => setFind(false)} />}
      {search !== null && <VoucherSearch q0={search} modules={MODULES} onModule={openModule} onClose={() => setSearch(null)} />}
      <AskHost />
      <ToastHost />
    </div>
  );
}
