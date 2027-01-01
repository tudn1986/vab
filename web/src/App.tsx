import { useCallback, useEffect, useRef, useState, type ReactNode } from "react";
import { onSessionExpired, onTokenChange, setToken, api, getToken } from "./api";
import { dropPrefs, loadPrefs } from "./prefs";
import { announceExpired, announceLogout, askSession, askSessions, keepSession, keptSession, openSeparate, provideSession, readPdfHash, rememberData, rememberWindowSize, sidOf, wantedData, type Handoff } from "./session";
import { setActiveData } from "./invwin";
import { InvoiceWindow } from "./modules/InvoiceWindow";
import { Shell, MODULES } from "./components/Shell";
import { VoucherForm } from "./components/VoucherForm";
import { TradeForm } from "./components/TradeForm";
import { AskHost } from "./components/Ask";
import { RefreshButton } from "./components/Refresh";
import { ToastHost, toast } from "./components/Toast";
import { ReLogin } from "./components/ReLogin";
import { Login } from "./Login";
import { Dashboard } from "./modules/Dashboard";
import { BankModule, CashModule, CatalogModule, GeneralModule, ReportsModule } from "./modules/Modules";
import { StockModule } from "./modules/Stock";
import { AssetsModule, PayrollModule, SystemModule } from "./modules/More";
import { TaxModule } from "./modules/Tax";
import { BuyModule, SellModule } from "./modules/Trade";
import { AppProvider, PaneScope, useApp, VOUCHER_TYPES, type WorkTab } from "./store";
import { CostingModule } from "./modules/Costing";
import { resetPrintHeader } from "./modules/Books";
import { resetRegime } from "./regime";
import { AiModule } from "./modules/AiModule";
import { HelpModule } from "./modules/Help";
import type { Me } from "./types";
import { dmy, isoToday } from "./format";
import { buildHash } from "./drill";
import { setBaseTitle } from "./a11y";
import { Icon } from "./components/Icons";
import { ErrorBoundary, PaneError } from "./components/ErrorBoundary";
import { clearHeld } from "./inboxheld";
import { modern, MODERN_DEFAULT, skin, useModern } from "./skin";

const DEFAULT_TAB: Record<string, string> = { cash: "flow", bank: "flow", buy: "flow", sell: "flow", stock: "flow", tax: "flow", general: "flow", reports: "home", catalog: "home", assets: "flow", payroll: "flow", system: "home", ai: "drafts", help: "start" };

export const defaultTab = (m: string) => (skin() === "modern" ? MODERN_DEFAULT[m] : undefined) ?? DEFAULT_TAB[m] ?? "";

export function readHash(h: string = location.hash): [string, string] {
  const [, m = "dashboard", t = ""] = h.replace(/^#/, "").split("?")[0].split("/");
  const mod = MODULES.some((x) => x.id === m) ? m : "dashboard";
  return [mod, t || defaultTab(mod)];
}

const go = (m: string, t?: string, params?: Record<string, string>) => {
  location.hash = buildHash(m, t ?? defaultTab(m), params);
};

function ModuleView({ mod, tab }: { mod: string; tab: string }) {
  const p = { tab, setTab: (t: string) => go(mod, t), go };
  switch (mod) {
    case "cash": return <CashModule {...p} />;
    case "bank": return <BankModule {...p} />;
    case "general": return <GeneralModule {...p} />;
    case "reports": return <ReportsModule {...p} />;
    case "buy": return <BuyModule {...p} />;
    case "sell": return <SellModule {...p} />;
    case "stock": return <StockModule {...p} />;
    case "costing": return <CostingModule {...p} />;
    case "tax": return <TaxModule {...p} />;
    case "catalog": return <CatalogModule {...p} />;
    case "assets": return <AssetsModule {...p} />;
    case "payroll": return <PayrollModule {...p} />;
    case "system": return <SystemModule {...p} />;
    case "ai": return <AiModule {...p} />;
    case "help": return <HelpModule {...p} />;
    default:
      if (modern()) return <ModernHome go={go} />;
      return (
        <div className="page">
          <div className="pagehead"><h1>Tổng quan</h1><RefreshButton scope="dashboard" /></div>
          <div className="pagebody"><Dashboard go={go} /></div>
        </div>
      );
  }
}

function ModernHome({ go: open }: { go: typeof go }) {
  const M = modern()!;
  return (
    <div className="page">
      <M.PageHead title="Tổng quan" note={`Số liệu đến ${dmy(isoToday())}`} scope="dashboard" />
      <div className="pagebody m-soft"><Dashboard go={open} /></div>
    </div>
  );
}

export function tabLabel(t: WorkTab): string {
  if (t.kind === "page") return MODULES.find((m) => m.id === t.mod)?.label ?? "Tổng quan";
  if (t.label) return t.label;
  if (t.kind === "voucher") return `${VOUCHER_TYPES[t.voucher?.type ?? ""]?.name ?? "Chứng từ"} mới`;
  return t.trade?.kind === "sale" ? "Chứng từ bán hàng mới" : "Chứng từ mua hàng mới";
}
export const moduleOf = (t?: WorkTab) => (!t ? "dashboard" : t.kind === "page" ? t.mod ?? "dashboard" : t.kind === "trade" ? (t.trade?.kind === "sale" ? "sell" : "buy") : VOUCHER_TYPES[t.voucher?.type ?? ""]?.module ?? "general");

function WorkTabs() {
  const { work, me } = useApp();
  return (
    <div className="worktabs" role="tablist" aria-label="Thẻ làm việc">
      {work.tabs.map((t) => {
        const on = t.uid === work.active;
        const label = tabLabel(t);
        return (
          <div key={t.uid} className={"wtab" + (on ? " active" : "") + (t.kind !== "page" ? " doc" : "")}>
            <a role="tab" aria-selected={on} href={t.hash || "#"} title={t.dirty ? `${label} (chưa cất)` : label}
              onClick={(e) => { if (e.ctrlKey || e.metaKey || e.shiftKey || e.button !== 0) return; e.preventDefault(); work.show(t.uid); }}
              onAuxClick={(e) => { if (e.button === 1) { e.preventDefault(); void work.close(t.uid); } }}>
              <span className="wlabel">{label}</span>
              {t.dirty && <span className="dot" aria-label="chưa cất" />}
            </a>
            {on && (
              <button type="button" className="wsep" aria-label={`Mở thẻ ${label} ở cửa sổ riêng`} title="Mở ở cửa sổ riêng (màn hình thứ hai)"
                onClick={() => {
                  if (t.dirty) { toast("Chứng từ còn phần chưa cất. Cất hoặc cất nháp rồi mới mở ở cửa sổ riêng.", "info"); return; }
                  const e = openSeparate(t.hash, t.key, me.data);
                  if (e) { toast(e, "err"); return; }
                  if (work.tabs.length > 1) void work.close(t.uid, true);
                }}>⧉</button>
            )}
            {(work.tabs.length > 1 || t.kind !== "page") && (
              <button type="button" className="wclose" aria-label={`Đóng thẻ ${label}`} title="Đóng thẻ (bấm chuột giữa vào thẻ cũng đóng)" onClick={() => void work.close(t.uid)}>
                <Icon name="close" size={12} />
              </button>
            )}
          </div>
        );
      })}
      {work.closedCount > 0 && (
        <button type="button" className="wreopen" title="Mở lại thẻ vừa đóng" onClick={work.reopen}>Mở lại thẻ vừa đóng</button>
      )}
    </div>
  );
}

export function Pane({ tab, active }: { tab: WorkTab; active: boolean }) {
  const { work } = useApp();
  let body: ReactNode = null;
  if (tab.kind === "page") body = <ModuleView mod={tab.mod ?? "dashboard"} tab={readHash(tab.hash)[1]} />;
  else if (tab.kind === "voucher" && tab.voucher) body = <VoucherForm key={tab.voucher._n} target={tab.voucher} />;
  else if (tab.kind === "trade" && tab.trade) body = <TradeForm key={tab.trade._n} target={tab.trade} />;
  return (
    <div className={"pane" + (tab.kind !== "page" ? " docpane" : "")} hidden={!active} role="tabpanel">
      <PaneScope tab={tab} active={active}>
        <ErrorBoundary resetKey={tab.hash} fallback={(error, retry) => (
          <PaneError error={error} name={tabLabel(tab)} recover={tab.kind === "voucher" && tab.dirty} onRetry={retry} onClose={() => void work.close(tab.uid, true)} />
        )}>{body}</ErrorBoundary>
      </PaneScope>
    </div>
  );
}

export function Workspace() {
  const { work, company, remote, refresh } = useApp();
  const [taking, setTaking] = useState(false);
  const cur = work.tabs.find((t) => t.uid === work.active);
  const mod = moduleOf(cur);
  useEffect(() => { setBaseTitle(`${MODULES.find((x) => x.id === mod)?.label ?? "VAB"} · ${company} · VAB Kế toán`); }, [mod, company]);
  const move = useRef(work.move);
  move.current = work.move;
  useEffect(() => {
    const k = (e: KeyboardEvent) => {
      if (!e.altKey || (e.key !== "PageUp" && e.key !== "PageDown")) return;
      if (document.querySelector(".overlay.ask")) return;
      e.preventDefault();
      move.current(e.key === "PageUp" ? -1 : 1);
    };
    window.addEventListener("keydown", k);
    return () => window.removeEventListener("keydown", k);
  }, []);
  return (
    <Shell module={mod} onModule={(m) => work.openModule(m, buildHash(m, defaultTab(m)))}>
      <WorkTabs />
      {remote && (
        <div className="newdata" role="status">
          Có số liệu mới từ máy khác lúc {new Date(remote.at).toLocaleTimeString("vi-VN", { hour: "2-digit", minute: "2-digit" })}. Danh sách chứng từ đã tự cập nhật; sổ, báo cáo và các danh sách khác vẫn giữ số đang xem.
          <button type="button" className="btn small" disabled={taking} onClick={() => { setTaking(true); void refresh().then((e) => { setTaking(false); if (e) toast(`Chưa cập nhật được số liệu: ${e}`, "err"); }); }}>{taking ? "Đang cập nhật…" : "Cập nhật"}</button>
        </div>
      )}
      <div className="panes">
        {work.tabs.map((t) => <Pane key={t.uid} tab={t} active={t.uid === work.active} />)}
      </div>
      <AskHost />
      <ToastHost />
    </Shell>
  );
}

export function App() {
  return readPdfHash() ? <InvoiceWindow /> : <MainApp />;
}

export function resetCaches() {
  resetPrintHeader();
  resetRegime();
}

function hasUnsaved(): boolean {
  const e = new Event("beforeunload", { cancelable: true });
  window.dispatchEvent(e);
  return e.defaultPrevented;
}

function PickData({ found, onPick, onOther }: { found: Handoff[]; onPick: (h: Handoff) => void; onOther: () => void }) {
  const [names, setNames] = useState<Record<string, string>>({});
  useEffect(() => { void api.get<{ code: string; name: string }[]>("/data-files").then((l) => setNames(Object.fromEntries(l.map((f) => [f.code, f.name]))), () => undefined); }, []);
  return (
    <div className="loginpage">
      <div className="loginart"><div className="loginbrand"><span className="logo big">V</span> VAB - Phần mềm kế toán miễn phí</div></div>
      <div className="loginbox">
        <h2>Chọn dữ liệu kế toán</h2>
        <p>Trình duyệt này đang mở {found.length} dữ liệu kế toán. Thẻ này làm việc với dữ liệu nào?</p>
        {found.map((h) => <button key={h.data} type="button" className="btn block" onClick={() => onPick(h)}>{names[h.data] ? `${names[h.data]} (${h.data})` : h.data}</button>)}
        <button type="button" className="btn ghost block" onClick={onOther}>Đăng nhập dữ liệu khác</button>
      </div>
    </div>
  );
}

function MainApp() {
  const M = useModern();
  const [session, setSession] = useState<{ me: Me; company: string; data: string } | null>(null);
  const [notice, setNotice] = useState("");
  const [expired, setExpired] = useState(false);
  const lastSession = useRef<typeof session>(null);
  const live = useRef(false);
  live.current = !!session;
  const dataRef = useRef("");
  if (session && session !== lastSession.current) { lastSession.current = session; resetCaches(); }
  dataRef.current = session?.data ?? "";
  const [probing, setProbing] = useState(true);
  const [choices, setChoices] = useState<Handoff[]>([]);
  const take = useCallback(async (h: Handoff, on: () => boolean = () => true) => {
    setToken(h.token);
    try {
      const me = await api.get<Me>("/auth/me");
      const files = await api.get<{ code: string; name: string }[]>("/data-files").catch(() => [] as { code: string; name: string }[]);
      if (on()) setSession({ me, company: files.find((f) => f.code === h.data)?.name ?? h.data, data: h.data });
    } catch { setToken(null); keepSession(null); }
  }, []);
  useEffect(() => {
    rememberWindowSize();
    let on = true;
    const want = wantedData();
    const kept = keptSession();
    const ask = async (): Promise<Handoff[]> => {
      if (kept && (!want || kept.data === want)) return [kept];
      if (!want) return askSessions(500);
      const h = await askSession(500, want);
      return h ? [h] : [];
    };
    void ask().then(async (found) => {
      if (!on) return;
      if (found.length === 1) await take(found[0], () => on);
      else setChoices(found);
      if (on) setProbing(false);
    });
    return () => { on = false; };
  }, [take]);
  useEffect(() => {
    if (!session) { onTokenChange(null); keepSession(null); dropPrefs(); return; }
    const data = session.data;
    rememberData(data);
    let on = true;
    void loadPrefs(`${data}.${session.me.username}`);
    void api.get<{ on: boolean }>("/me/keep-session").then((r) => {
      if (!on) return;
      const put = (t: string | null) => keepSession(r.on && t ? { token: t, data } : null);
      onTokenChange(put);
      put(getToken());
    }).catch(() => keepSession(null));
    return () => { on = false; onTokenChange(null); };
  }, [session]);
  useEffect(() => {
    provideSession(
      session ? () => { const t = getToken(); return t ? { token: t, data: session.data } : null; } : null,
      (data) => {
        if (!session || data !== session.data) return;
        setToken(null);
        if (hasUnsaved()) { setExpired(true); return; }
        setSession(null);
        setExpired(false);
        setNotice("Đã đăng xuất ở cửa sổ khác. Đăng nhập lại để làm tiếp.");
      },
      (data) => { if (session && data === session.data) setExpired(true); },
    );
  }, [session]);
  const logout = useCallback(() => {
    if (dataRef.current) announceLogout(dataRef.current, sidOf(getToken()));
    void api.post("/auth/logout").catch(() => undefined);
    setToken(null);
    setSession(null);
    setExpired(false);
  }, []);
  useEffect(() => {
    onSessionExpired(() => {
      if (dataRef.current) announceExpired(dataRef.current, sidOf(getToken()));
      if (live.current) { setExpired(true); return; }
      setToken(null);
      setSession(null);
      setNotice("Phiên làm việc đã hết hạn. Đăng nhập lại.");
    });
  }, []);
  useEffect(() => { if (!session) clearHeld(); }, [session]);
  useEffect(() => { setActiveData(session?.data ?? ""); }, [session]);
  if (!session && probing) return <div className="loginwait" aria-busy="true">Đang mở VAB…</div>;
  if (!session && choices.length > 0) return <PickData found={choices} onOther={() => setChoices([])} onPick={(h) => { setProbing(true); setChoices([]); void take(h).then(() => setProbing(false)); }} />;
  if (!session) return <Login notice={notice} onIn={(me, company, data) => { setNotice(""); setExpired(false); setSession({ me, company, data }); }} />;
  return (
    <AppProvider me={session.me} company={session.company} onLogout={logout} pageOf={readHash}>
      {M ? <M.Workspace /> : <Workspace />}
      {expired && <ReLogin data={session.data} username={session.me.username} onDone={() => setExpired(false)} onLogout={logout} />}
    </AppProvider>
  );
}
