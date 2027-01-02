import { backupAndDownload, backupNow, localName } from "../backup";
import { api, errText } from "../api";
import { Fragment, useEffect, useRef, useState, type ReactNode } from "react";
import { BIGFONT_KEY, isAiKey, useDismiss } from "../a11y";
import { ONE_PERIOD_NOTE, useOnePeriod } from "../period";
import { useApp } from "../store";
import { Icon } from "./Icons";
import { QuickFind } from "./QuickFind";
import { VoucherSearch } from "./VoucherSearch";
import { askChoice, askConfirm } from "./Ask";
import { STOP_PLAN, StopBanner } from "./StopBanner";
import { BranchBar } from "../modules/Branches";
import { AssistantPanel } from "./Assistant";
import { topicForModule } from "../help/content";
import { useSwitchSkin } from "../skinswitch";
import { watchNames } from "../names";

interface StopPlan { users: { name: string; data: string; idle_minutes: number }[] }

export interface ModuleDef { id: string; label: string; icon: string; group?: string }

export function quickBackup(download: boolean) {
  const job = download ? backupAndDownload() : backupNow().then(localName);
  void job.then(
    (f) => askConfirm(download ? "Đã tải bản sao lưu" : "Đã sao lưu", f, { ok: "Đóng" }),
    (e) => askConfirm("Không sao lưu được", errText(e), { ok: "Đóng" }),
  );
}

const NV = "Nghiệp vụ", CK = "Thuế, sổ sách, báo cáo", TL = "Thiết lập", HT = "Hỗ trợ";

export const MODULES: ModuleDef[] = [
  { id: "dashboard", label: "Tổng quan", icon: "home" },
  { id: "cash", label: "Tiền mặt", icon: "cash", group: NV },
  { id: "bank", label: "Tiền gửi", icon: "bank", group: NV },
  { id: "buy", label: "Mua hàng", icon: "buy", group: NV },
  { id: "sell", label: "Bán hàng", icon: "sell", group: NV },
  { id: "stock", label: "Kho", icon: "stock", group: NV },
  { id: "costing", label: "Giá thành", icon: "count", group: NV },
  { id: "assets", label: "Tài sản", icon: "folder", group: NV },
  { id: "payroll", label: "Tiền lương", icon: "person", group: NV },
  { id: "tax", label: "Thuế", icon: "tax", group: CK },
  { id: "general", label: "Tổng hợp", icon: "ledger", group: CK },
  { id: "reports", label: "Báo cáo", icon: "report", group: CK },
  { id: "catalog", label: "Danh mục", icon: "catalog", group: TL },
  { id: "system", label: "Thiết lập", icon: "user", group: TL },
  { id: "ai", label: "Trợ lý AI", icon: "spark", group: HT },
  { id: "help", label: "Hướng dẫn", icon: "help", group: HT },
];

export function useShutdown() {
  const { unsaved } = useApp();
  const [onServer, setOnServer] = useState(false);
  const [stopped, setStopped] = useState<string | null>(null);
  useEffect(() => { api.peek<{ on_server?: boolean }>("/start/info").then((i) => setOnServer(i?.on_server === true), () => setOnServer(false)); }, []);
  const stopNow = async () => {
    try {
      const r = await api.post<{ backed_up: number; failed: string[] }>("/system/shutdown");
      setStopped(r.failed?.length ? `VAB đã dừng. Không sao lưu được: ${r.failed.join(", ")}.` : `VAB đã sao lưu ${r.backed_up} dữ liệu và dừng.`);
    } catch (e) {
      void askConfirm("Không thoát được", errText(e), { ok: "Đóng" });
    }
  };
  const quit = async () => {
    const u = unsaved();
    const lost = u ? `${u} Phần chưa cất sẽ mất. ` : "";
    const plan = await api.peek<StopPlan>("/system/shutdown/plan").catch(() => null);
    const info = await api.peek<{ lan?: boolean }>("/start/info").catch(() => null);
    const others = info?.lan ? plan?.users ?? [] : [];
    if (others.length) {
      const who = others.map((p) => `${p.name} (${p.data})`).join("; ");
      const choice = await askChoice(`Còn ${others.length} người đang mở VAB`, `${lost}Đang mở: ${who}. Báo trước thì mọi máy thấy đồng hồ đếm ngược 5 phút để cất phần đang nhập.`, { ok: "Báo trước 5 phút", alt: "Dừng ngay", danger: !!u });
      if (choice === "alt") return stopNow();
      if (choice !== "ok") return;
      try {
        await api.post("/system/shutdown/schedule", { minutes: 5 });
        window.dispatchEvent(new Event(STOP_PLAN));
      } catch (e) {
        void askConfirm("Không hẹn dừng được", errText(e), { ok: "Đóng" });
      }
      return;
    }
    const ok = await askConfirm("Sao lưu và thoát VAB?", `${lost}VAB sao lưu mọi dữ liệu đang mở rồi dừng chương trình. Muốn dùng lại thì mở lại VAB.`, { ok: "Thoát VAB", danger: !!u });
    if (ok) await stopNow();
  };
  const banner = <StopBanner onServer={onServer} onStopNow={() => void stopNow()} onStopped={() => setStopped("VAB đã sao lưu và dừng.")} />;
  return { onServer, stopped, quit, banner };
}
export function Stopped({ text }: { text: string }) {
  return (
    <div className="stopped" role="status">
      <h2>{text}</h2>
      <p>Có thể đóng thẻ trình duyệt này.</p>
    </div>
  );
}
export function useBigFont(): [boolean, () => void] {
  const [big, setBig] = useState(() => typeof document !== "undefined" && document.documentElement.classList.contains("bigfont"));
  return [big, () => {
    const n = !big;
    setBig(n);
    document.documentElement.classList.toggle("bigfont", n);
    try { localStorage.setItem(BIGFONT_KEY, n ? "1" : "0"); } catch {  }
  }];
}
export function useLeave() {
  const { unsaved, logout } = useApp();
  return () => { const u = unsaved(); if (!u) { logout(); return; } void askConfirm("Đăng xuất khi chưa cất?", `${u} Đăng xuất thì phần này sẽ mất.`, { ok: "Đăng xuất", danger: true }).then((ok) => { if (ok) logout(); }); };
}

export function Shell({ module, onModule, children }: { module: string; onModule: (id: string) => void; children: ReactNode }) {
  const { me, company } = useApp();
  const leave = useLeave();
  const switchSkin = useSwitchSkin();
  const { onServer, stopped, quit, banner } = useShutdown();
  const [narrow, setNarrow] = useState(false);
  const [menu, setMenu] = useState(false);
  const [search, setSearch] = useState<string | null>(null);
  const [ai, setAi] = useState(false);
  const [big, toggleBig] = useBigFont();
  const [one, toggleOne] = useOnePeriod();
  const userRef = useRef<HTMLDivElement>(null);
  const findRef = useRef<HTMLInputElement>(null);
  useDismiss(menu, () => setMenu(false), userRef);
  useEffect(watchNames, []);
  useEffect(() => {
    const k = (e: KeyboardEvent) => {
      if (isAiKey(e)) { e.preventDefault(); setAi((x) => !x); }
      else if (e.ctrlKey && !e.shiftKey && !e.altKey && (e.key === "k" || e.key === "K")) { e.preventDefault(); findRef.current?.focus(); }
    };
    window.addEventListener("keydown", k);
    return () => window.removeEventListener("keydown", k);
  }, []);
  let group = "";
  if (stopped) return <Stopped text={stopped} />;
  return (
    <div className={"app" + (narrow ? " narrow" : "") + (ai ? " with-ai" : "")}>
      <header className="topbar">
        <button className="iconbtn light" title="Thu gọn menu" aria-label="Thu gọn menu" aria-pressed={narrow} onClick={() => setNarrow((n) => !n)}>
          <Icon name="menu" />
        </button>
        <div className="brand">
          <span className="logo">V</span>
          <span className="brandname">VAB Kế toán</span>
        </div>
        <div className="company" title={`Dữ liệu kế toán đang làm việc: ${company}`}>
          <Icon name="folder" size={16} />
          <span>{company}</span>
        </div>
        <BranchBar />
        <QuickFind inputRef={findRef} modules={MODULES} onModule={onModule} onVouchers={setSearch} />
        <div className="topright">
          <button className={"aibtn" + (ai ? " on" : "")} title="Trợ lý AI (Alt+T)" onClick={() => setAi((x) => !x)}><Icon name="spark" size={16} /> Trợ lý</button>
          <button className="iconbtn light" title="Hướng dẫn sử dụng phân hệ này" aria-label="Hướng dẫn sử dụng phân hệ này" onClick={() => { location.hash = `/help/${topicForModule(module)}`; }}><Icon name="help" /></button>
          <div className="userbox" ref={userRef}>
            <button type="button" className="userbtn" aria-haspopup="true" aria-expanded={menu} onClick={() => setMenu((m) => !m)}>
              <span className="avatar">{(me.display_name || me.username).slice(0, 1).toUpperCase()}</span>
              <span className="uname">{me.display_name || me.username}</span>
              <Icon name="down" size={14} />
            </button>
            {menu && (
              <div className="dropdown right">
                <div className="dd-head">{me.username} · {me.is_admin ? "Quản trị" : "Kế toán"}</div>
                <button onClick={() => { setMenu(false); location.hash = "/system/password"; }}>Đổi mật khẩu</button>
                {me.is_admin && <button onClick={() => { setMenu(false); quickBackup(false); }}>Sao lưu ngay</button>}
                {me.is_admin && <button onClick={() => { setMenu(false); quickBackup(true); }}>Tải bản sao lưu</button>}
                <button onClick={() => { toggleBig(); setMenu(false); }}>{big ? "Cỡ chữ thường" : "Cỡ chữ lớn"}</button>
                <button title={ONE_PERIOD_NOTE} onClick={() => { toggleOne(); setMenu(false); }}>{one ? "Mỗi báo cáo nhớ kỳ riêng" : "Một kỳ cho mọi báo cáo"}</button>
                <button onClick={() => { setMenu(false); void switchSkin("modern"); }}>Dùng VAB Modern</button>
                {me.is_admin && onServer && <button onClick={() => { setMenu(false); void quit(); }}>Thoát VAB</button>}
                <button onClick={() => { setMenu(false); leave(); }}>Đăng xuất</button>
              </div>
            )}
          </div>
        </div>
      </header>
      <nav className="sidebar" aria-label="Phân hệ">
        {MODULES.map((m) => {
          const head = m.group && m.group !== group ? m.group : "";
          if (m.group) group = m.group;
          return (
            <Fragment key={m.id}>
              {head && <div className="navgroup">{head}</div>}
              <a
                className={"navitem" + (m.id === module ? " active" : "")}
                aria-current={m.id === module ? "page" : undefined}
                href={`#/${m.id}`}
                onClick={(e) => { if (e.ctrlKey || e.metaKey || e.shiftKey || e.button !== 0) return; e.preventDefault(); onModule(m.id); }}
                title={m.label}
              >
                <Icon name={m.icon} size={20} />
                <span className="navlabel">{m.label}</span>
              </a>
            </Fragment>
          );
        })}
      </nav>
      <main className="main">{banner}{children}</main>
      {ai && <AssistantPanel onClose={() => setAi(false)} context={{ module, hash: location.hash }} />}
      {search !== null && <VoucherSearch q0={search} modules={MODULES} onModule={onModule} onClose={() => setSearch(null)} />}
    </div>
  );
}
