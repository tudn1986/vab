import { SCREENS } from "../screens";
import { SettingsPage } from "./SettingsHome";
import { ProcessFlow } from "../components/ProcessFlow";
import { AssetList, AssetReconciliation, AssetRuns } from "./Assets";
import { Page, type P } from "./Modules";
import { AssetCountScreen } from "./AssetsMore";
import { AssetYearTable } from "./AssetYear";
import { EmployeesView, PayrollRuns, PayrollSettingView } from "./Payroll";
import { AdvancesScreen, AttendanceScreen, InsuranceScreen, LeavesScreen, ParamsScreen, PitScreen } from "./PayrollMore";

export function AssetsModule({ tab, setTab, go }: P) {
  const tabs = SCREENS.assets;
  return (
    <Page title="Tài sản" tabs={tabs} tab={tab} setTab={setTab}>
      {tab === "flow" && (
        <ProcessFlow
          title="Quy trình quản lý tài sản cố định, công cụ dụng cụ"
          nodes={[
            { id: "fa", label: "Ghi tăng TSCĐ", icon: "folder", col: 0, row: 0, onClick: () => setTab("fixed") },
            { id: "cc", label: "Ghi tăng CCDC", icon: "folder", col: 0, row: 1, onClick: () => setTab("prepaid") },
            { id: "run", label: "Khấu hao, phân bổ hằng tháng", icon: "closing", col: 1, row: 0, onClick: () => setTab("runs") },
            { id: "rec", label: "Đối chiếu sổ cái", icon: "balance", col: 2, row: 0, onClick: () => setTab("recon"), tone: "book" },
            { id: "end", label: "Kết chuyển, khóa sổ", icon: "ledger", col: 2, row: 1, onClick: () => go("general", "closing"), tone: "end" },
          ]}
          edges={[["fa", "run"], ["cc", "run"], ["run", "rec"], ["run", "end"]]}
        />
      )}
      {tab === "fixed" && <AssetList kind="fixed" />}
      {tab === "prepaid" && <AssetList kind="prepaid" />}
      {tab === "runs" && <AssetRuns />}
      {tab === "year" && <AssetYearTable />}
      {tab === "recon" && <AssetReconciliation />}
      {tab === "count" && <AssetCountScreen />}
    </Page>
  );
}

export function PayrollModule({ tab, setTab }: P) {
  const tabs = SCREENS.payroll;
  return (
    <Page title="Tiền lương" tabs={tabs} tab={tab} setTab={setTab}>
      {tab === "flow" && (
        <ProcessFlow
          title="Quy trình tính và trả lương"
          nodes={[
            { id: "emp", label: "Hồ sơ lương", icon: "person", col: 0, row: 0, onClick: () => setTab("employees"), tone: "book" },
            { id: "att", label: "Chấm công", icon: "count", col: 0, row: 1, onClick: () => setTab("attendance") },
            { id: "adv", label: "Tạm ứng", icon: "cash", col: 1, row: 1, onClick: () => setTab("advances") },
            { id: "ins", label: "Bảo hiểm", icon: "book", col: 3, row: 1, onClick: () => setTab("insurance") },
            { id: "run", label: "Lập bảng lương", icon: "count", col: 1, row: 0, onClick: () => setTab("runs") },
            { id: "post", label: "Hạch toán chi phí lương", icon: "journal", col: 2, row: 0, onClick: () => setTab("runs") },
            { id: "pay", label: "Trả lương", icon: "payment", col: 3, row: 0, onClick: () => setTab("runs") },
            { id: "tax", label: "Thuế TNCN", icon: "tax", col: 2, row: 1, onClick: () => setTab("pit"), tone: "end" },
          ]}
          edges={[["emp", "run"], ["att", "run"], ["adv", "run"], ["run", "post"], ["post", "pay"], ["post", "tax"], ["post", "ins"]]}
        />
      )}
      {tab === "runs" && <PayrollRuns />}
      {tab === "employees" && <EmployeesView />}
      {tab === "setting" && <PayrollSettingView />}
      {tab === "attendance" && <AttendanceScreen />}
      {tab === "advances" && <AdvancesScreen />}
      {tab === "insurance" && <InsuranceScreen />}
      {tab === "pit" && <PitScreen />}
      {tab === "leaves" && <LeavesScreen />}
      {tab === "params" && <ParamsScreen />}
    </Page>
  );
}

export function SystemModule({ tab }: P) {
  return <SettingsPage tab={tab} />;
}
