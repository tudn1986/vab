import { readdirSync, readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { SCREEN_FUNC } from "../src/drill";
import { DRILL_MAP, undeclared } from "../src/drillmap";
import { reportCatalog } from "../src/reportcat";
import type { Regime } from "../src/regime";

const SRC = `${process.cwd()}/src`;
const files = ["modules", "components"].flatMap((d) => readdirSync(`${SRC}/${d}`).filter((f) => f.endsWith(".tsx")).map((f) => `${d}/${f}`));

function tables(src: string): { fn: string; tag: string }[] {
  const out: { fn: string; tag: string }[] = [];
  for (const m of src.matchAll(/<DataTable(<[^>]*(?:\["rows"\]\[number\])?>)?(?=\s)/g)) {
    const start = m.index!;
    let j = start + m[0].length, depth = 0;
    for (; j < src.length; j++) {
      const c = src[j];
      if (c === "{") depth++;
      else if (c === "}") depth--;
      else if (c === ">" && depth === 0) break;
    }
    const names = [...src.slice(0, start).matchAll(/function (\w+)/g)];
    out.push({ fn: names.length ? names[names.length - 1][1] : "", tag: src.slice(start, j) });
  }
  return out;
}

const VNO = "có cột số chứng từ bấm được";
const WORK = "màn làm việc, không phải báo cáo: chọn dòng, xem trước trước khi ghi";
const SETUP = "màn thiết lập, hệ thống";
const BASE = "là tầng chi tiết cuối của phiếu hoặc thẻ đang mở";
const NO_OPEN: Record<string, string> = {
  "components/PurchaseTools.tsx SupplierDebtDialog": "hộp xem nhanh công nợ khi đang nhập chứng từ; mở chứng từ khác sẽ rời phần đang nhập",
  "components/PurchaseTools.tsx CustomerDebtDialog": "hộp xem nhanh công nợ khi đang nhập chứng từ; mở chứng từ khác sẽ rời phần đang nhập",
  "components/RestoreBackup.tsx BackupList": SETUP,
  "modules/AccountPairs.tsx AccountPairsView": SETUP, "modules/AccountPairs.tsx Scan": VNO,
  "modules/Adjust.tsx AdjustList": VNO,
  "modules/AiModule.tsx DraftsView": WORK, "modules/AiModule.tsx PluginsView": SETUP,
  "modules/Assets.tsx AssetDetailDialog": BASE, "modules/Assets.tsx AssetRuns": VNO, "modules/AssetsMore.tsx AssetCountDialog": BASE,
  "modules/Closing.tsx CarryForward": WORK, "modules/Closing.tsx FxRevaluation": WORK, "modules/Closing.tsx Periods": SETUP,
  "modules/Costing.tsx ProdCostScreen": VNO, "modules/Costing.tsx JobCostScreen": VNO, "modules/Deferred.tsx RunPanel": VNO,
  "modules/FxIssue.tsx PickDialog": WORK, "modules/FxIssue.tsx FxIssue": WORK, "modules/Inbox.tsx InboxView": WORK,
  "modules/MgmtReports.tsx TradeSumTable": "nhận onOpen qua thuộc tính dùng chung của ba cách cộng",
  "modules/Overhead.tsx OverheadScreen": WORK, "modules/StageCost.tsx StageResult": "bảng giá thành theo khoản mục của từng công đoạn; bảng công đoạn phía trên mở được chứng từ",
  "modules/Payroll.tsx RunDetail": BASE, "modules/PayrollMore.tsx LeavesScreen": SETUP, "modules/PayrollMore.tsx InsuranceScreen": "bảng tăng, giảm lao động: mỗi dòng đã ghi đủ lý do",
  "modules/Periodic.tsx RecurringScreen": VNO, "modules/Periodic.tsx CurrenciesView": SETUP, "modules/Periodic.tsx CitScreen": VNO,
  "modules/Purchase.tsx InvoiceReceiptViewDialog": BASE, "modules/Purchase.tsx TransitArrivalViewDialog": BASE, "modules/Purchase.tsx TransitScreen": WORK,
  "modules/Purchase.tsx PurchaseCostDialog": WORK, "modules/Purchase.tsx PurchaseCostViewDialog": BASE, "modules/SettingsHome.tsx VatSettingsView": SETUP,
  "modules/StockCosting.tsx RedoDialog": WORK, "modules/StockCosting.tsx CostingView": VNO, "modules/StockCounts.tsx StockCountsView": VNO,
  "modules/StockDocs.tsx StockDocDialog": BASE, "modules/StockProvision.tsx ProvisionView": WORK,
  "modules/SystemTools.tsx AuditLog": SETUP, "modules/SystemTools.tsx ConvertReversed": SETUP, "modules/SystemTools.tsx PoliciesView": SETUP, "modules/SystemTools.tsx ReviewItemsView": SETUP,
  "modules/Tax.tsx VatSummaryView": VNO, "modules/Tax.tsx ReturnsView": "danh sách tờ khai đã lưu, tải lại bằng nút ở từng dòng",
};

describe("đường đi từ báo cáo tổng hợp xuống chi tiết", () => {
  it.each(["TT99", "TT133", "TT58"] as Regime[])("mọi báo cáo của chế độ %s đều khai đích", (r) => expect(undeclared(r)).toEqual([]));

  it("không còn dòng khai thừa cho báo cáo đã bỏ", () => {
    const all = new Set((["TT99", "TT133", "TT58"] as Regime[]).flatMap((r) => reportCatalog(r).flatMap(([, items]) => items.map(([k]) => k))));
    const extra = ["@sell/orderpl", "@assets/prepaid", "@payroll/insurance", "@payroll/pit", "@payroll/advances", "@general/advances", "@costing/job", "@costing/s37", "@costing/stage", "@costing/overhead", "@bank/forecast", "@bank/loans", "@stock/custody", "@stock/transit", "@catalog/cashitems", "@tax/summary"];
    expect(Object.keys(DRILL_MAP).filter((k) => !all.has(k) && !extra.includes(k))).toEqual([]);
  });

  it("mỗi đích là màn có khai quyền xem, chứng từ hoặc hộp chi tiết", () => {
    const bad = Object.entries(DRILL_MAP).flatMap(([k, d]) => d.to.filter((t) => t !== "voucher" && t !== "dialog" && !(t in SCREEN_FUNC)).map((t) => `${k} -> ${t}`));
    expect(bad).toEqual([]);
    expect(Object.values(DRILL_MAP).every((d) => d.to.length > 0 && d.how.length > 0)).toBe(true);
  });

  it("bảng số liệu nào không mở dòng thì phải có lý do", () => {
    const found = new Set<string>();
    let total = 0;
    for (const f of files) {
      if (f === "components/DataTable.tsx") continue;
      for (const t of tables(readFileSync(`${SRC}/${f}`, "utf8"))) { total++; if (!t.tag.includes("onOpen")) found.add(`${f} ${t.fn}`); }
    }
    expect(total).toBeGreaterThan(80);
    expect([...found].filter((k) => !NO_OPEN[k]).sort()).toEqual([]);
    expect(Object.keys(NO_OPEN).filter((k) => !found.has(k)).sort()).toEqual([]);
  });
});
