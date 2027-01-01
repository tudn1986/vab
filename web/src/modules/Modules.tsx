import { SCREENS } from "../screens";
import { AdvancesScreen } from "./Advances";
import { ComparativesScreen } from "./Comparatives";
import { CostAllocScreen } from "./CostAlloc";
import { CatalogPage } from "./CatalogHome";
import { useEffect, useMemo, useState } from "react";
import { MgmtReportsView } from "./MgmtReports";
import { DetailLinesView } from "./DetailLines";
import { PurchaseReports } from "./Purchase";
import { findReports, frequentReports, recentReports, recordReport, REPORT_ALIASES, reportCatalog, reportTarget, type ReportGroup } from "../reportcat";
import { buildHash, parseHash, replaceHash } from "../drill";
import { TabBar, type TabDef } from "../components/TabBar";
import { ProcessFlow } from "../components/ProcessFlow";
import { RefreshButton } from "../components/Refresh";
import { Icon } from "../components/Icons";
import { toast } from "../components/Toast";
import { useApp, usePane } from "../store";
import { JournalView, LedgerView, StatementView, STATEMENTS, TrialBalanceView } from "./Books";
import { VoucherList } from "./VoucherList";
import { OpeningScreen } from "./Opening";
import { BankRecView } from "./BankRec";
import { CashForecastScreen } from "./CashForecast";
import { TransferScreen } from "./Transfer";
import { LoansScreen } from "./Loans";
import { ClosingScreen, FxRevaluation } from "./Closing";
import { FxRevalPage } from "./fxreval";
import { FxIssue } from "./FxIssue";
import { NotesB09aView, NotesB09View } from "./Notes";
import { CashCountScreen, RecurringScreen } from "./Periodic";
import { ByDimensionView, CashBookView, DepositBookView, DetailLedgerView, DNSN_BOOKS, S61View, SetBookView } from "./Ledgers";
import { useRegime } from "../regime";
import { modern, MODERN_DEFAULT } from "../skin";

type Go = (module: string, tab?: string, params?: Record<string, string>) => void;
export interface P { tab: string; setTab: (t: string) => void; go: Go }

export function Page({ title, tabs, tab, setTab, also, children }: { title: string; tabs: TabDef[]; tab: string; setTab: (t: string) => void; also?: string[]; children: React.ReactNode }) {
  const pane = usePane();
  const lost = !!tab && !tabs.some((t) => t.id === tab) && !also?.includes(tab) && pane?.active !== false;
  const M = modern();
  const start = M ? MODERN_DEFAULT[parseHash(location.hash).mod] : undefined;
  const open = tabs.find((t) => t.id === start) ?? tabs[0];
  const first = open?.id;
  useEffect(() => {
    if (!lost || !first) return;
    setTimeout(() => toast(`${title} không có trang con "${tab}". Đã mở ${open.label}.`, "info"), 0);
    history.replaceState(history.state, "", buildHash(parseHash(location.hash).mod, first));
    window.dispatchEvent(new HashChangeEvent("hashchange"));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [lost, first, tab]);
  if (M) return <M.Page title={title} tabs={tabs} tab={tab} setTab={setTab}>{children}</M.Page>;
  return (
    <div className="page">
      {}
      <div className="pagehead"><h1>{title}</h1><TabBar tabs={tabs} value={tab} onChange={setTab} />{tab !== "flow" && !(title === "Báo cáo" && tab === "home") && <RefreshButton scope={tab} />}</div>
      <div className="pagebody">{children}</div>
    </div>
  );
}

export function CashModule({ tab, setTab, go }: P) {
  const { openVoucher } = useApp();
  const tabs = SCREENS.cash;
  return (
    <Page title="Tiền mặt" tabs={tabs} tab={tab} setTab={setTab}>
      {tab === "flow" && (
        <ProcessFlow
          title="Quy trình quản lý tiền mặt"
          nodes={[
            { id: "kh", label: "Khách hàng", icon: "person", col: 0, row: 1, onClick: () => go("catalog", "customer"), tone: "book" },
            { id: "pt", label: "Thu tiền", icon: "receipt", col: 0, row: 0, onClick: () => openVoucher({ type: "PT" }) },
            { id: "book", label: "Sổ quỹ tiền mặt", icon: "book", col: 1, row: 0, onClick: () => setTab("book"), tone: "book" },
            { id: "pc", label: "Chi tiền", icon: "payment", col: 2, row: 0, onClick: () => openVoucher({ type: "PC" }) },
            { id: "ncc", label: "Nhà cung cấp", icon: "person", col: 2, row: 1, onClick: () => go("catalog", "supplier"), tone: "book" },
            { id: "list", label: "Danh sách thu, chi", icon: "count", col: 1, row: 1, onClick: () => setTab("list"), tone: "end" },
          ]}
          edges={[["kh", "pt"], ["pt", "book"], ["pc", "book"], ["ncc", "pc"], ["book", "list"]]}
          links={[
            { label: "Sổ quỹ tiền mặt", onClick: () => setTab("book") },
            { label: "Sổ cái TK 111", onClick: () => go("general", "ledger", { account: "111" }) },
            { label: "Sổ nhật ký chung", onClick: () => go("general", "journal") },
          ]}
        />
      )}
      {tab === "list" && <VoucherList types={["PT", "PC"]} addLabel="Thu tiền" />}
      {tab === "book" && <CashBookView />}
      {tab === "book7a" && <SetBookView book="cash" choices={["cash"]} />}
      {tab === "count" && <CashCountScreen />}
      {tab === "fxissue" && <div className="listpage"><FxIssue /></div>}
    </Page>
  );
}

export function BankModule({ tab, setTab, go }: P) {
  const { openVoucher } = useApp();
  const tabs = SCREENS.bank;
  return (
    <Page title="Tiền gửi" tabs={tabs} tab={tab} setTab={setTab}>
      {tab === "flow" && (
        <ProcessFlow
          title="Quy trình quản lý tiền gửi ngân hàng"
          nodes={[
            { id: "bc", label: "Thu tiền gửi", icon: "receipt", col: 0, row: 0, onClick: () => openVoucher({ type: "BC" }) },
            { id: "book", label: "Sổ tiền gửi", icon: "book", col: 1, row: 0, onClick: () => setTab("book"), tone: "book" },
            { id: "bn", label: "Chi tiền gửi", icon: "payment", col: 2, row: 0, onClick: () => openVoucher({ type: "BN" }) },
            { id: "list", label: "Danh sách thu, chi", icon: "count", col: 1, row: 1, onClick: () => setTab("list"), tone: "end" },
          ]}
          edges={[["bc", "book"], ["bn", "book"], ["book", "list"]]}
          links={[{ label: "Sổ tiền gửi ngân hàng", onClick: () => setTab("book") }, { label: "Đối chiếu ngân hàng", onClick: () => setTab("rec") }, { label: "Khế ước vay, cho vay", onClick: () => setTab("loans") }, { label: "Dự báo dòng tiền", onClick: () => setTab("forecast") }, { label: "Sổ cái", onClick: () => go("general", "ledger") }]}
        />
      )}
      {tab === "list" && <VoucherList types={["BC", "BN"]} addLabel="Thu tiền gửi" />}
      {tab === "book" && <DepositBookView />}
      {tab === "rec" && <BankRecView />}
      {tab === "transfer" && <TransferScreen />}
      {tab === "loans" && <LoansScreen />}
      {tab === "forecast" && <CashForecastScreen />}
    </Page>
  );
}

export function GeneralModule({ tab, setTab, go }: P) {
  const { openVoucher } = useApp();
  const tabs = SCREENS.general;
  return (
    <Page title="Tổng hợp" tabs={tabs} tab={tab} setTab={setTab}>
      {tab === "flow" && (
        <ProcessFlow
          title="Quy trình kế toán tổng hợp"
          nodes={[
            { id: "money", label: "Thu, chi tiền", icon: "cash", col: 0, row: 0, onClick: () => go("cash", "list") },
            { id: "pkt", label: "Chứng từ nghiệp vụ khác", icon: "journal", col: 0, row: 1, onClick: () => openVoucher({ type: "PKT" }) },
            { id: "sdbd", label: "Số dư ban đầu", icon: "balance", col: 1, row: 1, onClick: () => setTab("opening"), tone: "book" },
            { id: "nkc", label: "Sổ nhật ký chung", icon: "book", col: 1, row: 0, onClick: () => setTab("journal"), tone: "book" },
            { id: "sc", label: "Sổ cái", icon: "ledger", col: 2, row: 0, onClick: () => setTab("ledger"), tone: "book" },
            { id: "tb", label: "Bảng cân đối tài khoản", icon: "balance", col: 2, row: 1, onClick: () => setTab("tb"), tone: "book" },
            { id: "close", label: "Kết chuyển, khóa sổ", icon: "closing", col: 3, row: 0, onClick: () => setTab("closing") },
            { id: "bctc", label: "Báo cáo tài chính", icon: "report", col: 3, row: 1, onClick: () => go("reports", "fs"), tone: "end" },
          ]}
          edges={[["money", "nkc"], ["pkt", "nkc"], ["sdbd", "sc"], ["nkc", "sc"], ["sc", "close"], ["sc", "tb"], ["tb", "bctc"]]}
          links={[{ label: "Quyết toán tạm ứng", onClick: () => setTab("advances") }, { label: "Chứng từ định kỳ", onClick: () => setTab("recurring") }, { label: "Phân bổ chi phí theo tỷ lệ", onClick: () => setTab("alloc") }, { label: "Số so sánh, điều chỉnh hồi tố", onClick: () => setTab("compare") }, ...STATEMENTS.slice(0, 2).map((s) => ({ label: s.label, onClick: () => go("reports", "fs", { code: s.code }) }))]}
        />
      )}
      {tab === "pkt" && <VoucherList types={["PKT"]} />}
      {tab === "list" && <VoucherList types={["PT", "PC", "BC", "BN", "PKT"]} addLabel="Chứng từ nghiệp vụ khác" addType="PKT" />}
      {tab === "journal" && <JournalView />}
      {tab === "ledger" && <LedgerView />}
      {tab === "tb" && <TrialBalanceView />}
      {tab === "opening" && <OpeningScreen />}
      {tab === "closing" && <ClosingScreen />}
      {tab === "fxreval" && (modern() ? <FxRevalPage /> : <FxRevaluation />)}
      {tab === "recurring" && <RecurringScreen />}
      {tab === "advances" && <AdvancesScreen />}
      {tab === "alloc" && <CostAllocScreen />}
      {tab === "compare" && <ComparativesScreen />}
    </Page>
  );
}

export function ReportsModule({ tab, setTab, go }: P) {
  const tabs = [...SCREENS.reports];
  const regime = useRegime();
  if (regime === "TT58") tabs.splice(tabs.findIndex((t) => t.id === "books") + 1, 0, { id: "dnsn", label: "Sổ DN siêu nhỏ (TT 58)" });
  const groups = useMemo(() => reportCatalog(regime), [regime]);
  const [hp, setHp] = useState(() => parseHash(location.hash).params);
  useEffect(() => {
    const f = () => { const h = parseHash(location.hash); if (h.mod === "reports") setHp(h.params); };
    window.addEventListener("hashchange", f);
    return () => window.removeEventListener("hashchange", f);
  }, []);
  const setView = (v: string) => {
    replaceHash(buildHash("reports", tab, { view: v }));
    setHp({ view: v });
  };
  const mview = tab === "mgmt" && hp.view ? hp.view : "pnl";
  const pview = tab === "purchase" && hp.view ? hp.view : "detail";
  const alias = REPORT_ALIASES[tab];
  useEffect(() => {
    if (!alias) return;
    const t = reportTarget(alias);
    history.replaceState(history.state, "", buildHash(t.mod, t.tab, { ...t.params, ...parseHash(location.hash).params }));
    window.dispatchEvent(new HashChangeEvent("hashchange"));
  }, [alias]);
  const open = (k: string) => {
    recordReport(k);
    const t = reportTarget(k);
    go(t.mod, t.tab, t.params);
  };
  return (
    <Page title="Báo cáo" tabs={tabs} tab={tab} setTab={setTab} also={["dnsn", ...Object.keys(REPORT_ALIASES)]}>
      {tab === "home" && <ReportCenter groups={groups} open={open} />}
      {tab === "fs" && <StatementView />}
      {tab === "b09" && <NotesB09View />}
      {tab === "b09a" && <NotesB09aView />}
      {tab === "tb" && <TrialBalanceView />}
      {tab === "journal" && <JournalView />}
      {tab === "ledger" && <LedgerView />}
      {tab === "cash" && <CashBookView />}
      {tab === "bank" && <DepositBookView />}
      {tab === "books" && <SetBookView />}
      {tab === "dnsn" && <SetBookView book="s2d" choices={DNSN_BOOKS} />}
      {tab === "detail" && <DetailLedgerView />}
      {tab === "lines" && <DetailLinesView />}
      {tab === "s61" && <S61View />}
      {tab === "dims" && <ByDimensionView />}
      {tab === "mgmt" && <MgmtReportsView view={mview} setView={setView} />}
      {tab === "purchase" && <PurchaseReports view={pview} setView={setView} />}
    </Page>
  );
}

function ReportCenter(p: { groups: ReportGroup[]; open: (k: string) => void }) {
  const M = modern();
  return M ? <M.ReportHome {...p} /> : <ClassicReportCenter {...p} />;
}

function ClassicReportCenter({ groups, open }: { groups: ReportGroup[]; open: (k: string) => void }) {
  const [q, setQ] = useState("");
  const [shut, setShut] = useState<Set<string>>(new Set());
  const label = useMemo(() => new Map(groups.flatMap(([, xs]) => xs)), [groups]);
  const found = q.trim() ? findReports(groups, q) : null;
  const recent = recentReports().filter((k) => label.has(k)).slice(0, 6);
  const often = frequentReports().filter((k) => label.has(k));
  const addr = (k: string) => { const t = reportTarget(k); return buildHash(t.mod, t.tab, t.params); };
  const item = (k: string, l: string, hint?: string) => (
    <button key={k + l} className="replink" title={`Địa chỉ: ${addr(k)}`} onClick={() => open(k)}><Icon name="report" size={15} /> {l}{hint && <span className="muted small"> · {hint}</span>}</button>
  );
  return (
    <div className="rcenter">
      <div className="rtop">
        <div className="searchbox">
          <Icon name="search" size={15} />
          <input value={q} onChange={(e) => setQ(e.target.value)} placeholder="Tìm báo cáo, ví dụ so cai, s35, cong no (gõ không dấu được)" aria-label="Tìm báo cáo"
            onKeyDown={(e) => { if (e.key === "Enter" && found?.length) open(found[0][0]); }} />
        </div>
        <span className="muted small">Ctrl+K ở bất kỳ đâu cũng tìm được báo cáo.</span>
      </div>
      {found ? (
        <div className="panel">
          <div className="panelhead">{found.length ? `${found.length} báo cáo khớp` : "Không có báo cáo nào khớp"}</div>
          {found.map(([k, l, g]) => item(k, l, g))}
        </div>
      ) : (
        <>
          {often.length > 0 && <div className="chips"><span className="lbl">Hay dùng</span>{often.map((k) => <button key={k} onClick={() => open(k)}>{label.get(k)}</button>)}</div>}
          {recent.length > 0 && <div className="chips"><span className="lbl">Gần đây</span>{recent.map((k) => <button key={k} onClick={() => open(k)}>{label.get(k)}</button>)}</div>}
          <div className="reportcat">
            {groups.map(([g, items]) => (
              <div key={g} className="panel">
                <div className="panelhead">
                  <button className="fold" aria-expanded={!shut.has(g)} onClick={() => setShut((s) => { const n = new Set(s); if (n.has(g)) n.delete(g); else n.add(g); return n; })}>
                    <span aria-hidden="true">{shut.has(g) ? "▸" : "▾"}</span>{g} <span className="muted small">({items.length})</span>
                  </button>
                </div>
                {!shut.has(g) && items.map(([k, l]) => item(k, l))}
              </div>
            ))}
          </div>
        </>
      )}
    </div>
  );
}

export function CatalogModule({ tab }: P) {
  return <CatalogPage tab={tab} />;
}
