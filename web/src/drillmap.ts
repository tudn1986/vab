import { reportCatalog } from "./reportcat";
import type { Regime } from "./regime";

export type DrillEnd = "voucher" | "dialog";
export interface DrillPath {
  to: (string | DrillEnd)[];
  how: string;
}
const V: DrillPath = { to: ["voucher"], how: "Dòng sổ mở chứng từ gốc" };

export const DRILL_MAP: Record<string, DrillPath> = {
  "fs?code=B01": { to: ["dialog", "reports/ledger", "reports/detail"], how: "Chỉ tiêu mở hộp nguồn số liệu, từng nguồn mở sổ cùng kỳ" },
  "fs?code=B02": { to: ["dialog", "reports/ledger", "reports/detail"], how: "Chỉ tiêu mở hộp nguồn số liệu, từng nguồn mở sổ cùng kỳ" },
  "fs?code=B03": { to: ["dialog", "reports/ledger", "reports/detail"], how: "Chỉ tiêu mở hộp nguồn số liệu, từng nguồn mở sổ cùng kỳ" },
  b09: { to: ["reports/lines"], how: "Số hiệu tài khoản mở Chi tiết phát sinh cùng năm" },
  b09a: { to: ["reports/lines"], how: "Số hiệu tài khoản mở Chi tiết phát sinh cùng kỳ" },
  tb: { to: ["reports/detail", "reports/ledger"], how: "Tài khoản theo dõi đối tượng mở Sổ chi tiết, tài khoản khác mở Sổ cái" },
  journal: V, "books?book=receipts": V, ledger: V, detail: V, "books?book=s35": V, "books?book=s36": V, s61: V, lines: V, cash: V, "@cash/book7a": V,
  bank: { to: ["dialog", "voucher"], how: "Tài khoản ngân hàng mở sổ của tài khoản đó, dòng sổ mở chứng từ" },
  "@bank/forecast": { to: ["sell/debtinv", "buy/debtinv", "dialog"], how: "Khoản phải thu, phải trả mở công nợ theo hóa đơn; khoản dự kiến mở để sửa" },
  "@bank/loans": V,
  dims: { to: ["reports/lines"], how: "Dòng phòng ban, khoản mục, công trình mở Chi tiết phát sinh" },
  "@sell/debt": { to: ["sell/s31", "sell/debtinv"], how: "Số dư mở S31-DN; tuổi nợ và hạn thanh toán mở công nợ theo hóa đơn" },
  "@buy/debt": { to: ["buy/s31", "buy/debtinv"], how: "Số dư mở S31-DN; tuổi nợ và hạn thanh toán mở công nợ theo hóa đơn" },
  "@sell/s31": V, "@buy/s31": V, "@sell/debtinv": V, "@buy/debtinv": V, "@sell/recon": V, "@buy/recon": V, "@buy/list": V, "@sell/list": V,
  "@sell/orderpl": { to: ["reports/mgmt"], how: "Doanh thu, giá vốn của đơn mở từng dòng hàng của đơn" },
  "mua:detail": V, "mua:payable": V, "mua:transit": V, "mua:costrec": V,
  "mua:buyer": { to: ["reports/purchase"], how: "Nhân viên mua hàng mở Sổ chi tiết mua hàng của người đó" },
  "mua:orders": { to: ["reports/mgmt"], how: "Đơn mở các dòng hàng đã nhận theo đơn" },
  "@stock/summary": { to: ["stock/card", "stock/summary"], how: "Mặt hàng mở Thẻ kho cùng kỳ, cùng kho; nhóm hàng mở các mặt hàng của nhóm" },
  "@stock/card": { to: ["dialog", "voucher"], how: "Dòng mở phiếu kho hoặc chứng từ" },
  "@stock/s10": V,
  "@stock/stockreports": { to: ["stock/stockreports", "stock/card", "dialog"], how: "Nhóm mở các dòng phiếu; tồn nhiều kho, tuổi tồn mở Thẻ kho; lô mở các phiếu của lô; dòng phiếu mở phiếu kho" },
  "@stock/costing": { to: ["reports/ledger", "stock/summary"], how: "Sổ cái và Sổ kho của từng tài khoản kho mở riêng" },
  "@stock/transit": { to: ["dialog"], how: "Phiếu chuyển mở nội dung phiếu và các lần nhận" },
  "@stock/custody": { to: ["dialog"], how: "Mặt hàng đang giữ mở sổ chi tiết của mặt hàng đó; dòng sổ mở phiếu" },
  "@assets/fixed": { to: ["dialog"], how: "Dòng mở thẻ tài sản, có khấu hao từng tháng và chứng từ" },
  "@assets/prepaid": { to: ["dialog"], how: "Dòng mở thẻ công cụ, chi phí trả trước, có phân bổ từng tháng và chứng từ" },
  "@assets/recon": { to: ["reports/ledger", "assets/fixed", "assets/prepaid"], how: "Sổ cái và thẻ tài sản của từng tài khoản mở riêng" },
  "@payroll/runs": { to: ["dialog"], how: "Tháng mở bảng lương từng người" },
  "@payroll/insurance": { to: ["dialog"], how: "Người lao động mở lương từng tháng trong năm" },
  "@payroll/pit": { to: ["dialog"], how: "Người lao động mở lương từng tháng trong năm" },
  "@payroll/advances": { to: ["reports/lines"], how: "Nhân viên mở các lần tạm ứng, hoàn ứng trên TK 141" },
  "@general/advances": { to: ["reports/detail", "voucher"], how: "Nhân viên mở sổ chi tiết tạm ứng; từng lần tạm ứng mở chứng từ" },
  "@costing/job": { to: ["reports/lines"], how: "Từng khoản chi phí, dở dang, doanh thu mở các chứng từ" },
  "@costing/s37": V,
  "@costing/stage": { to: ["reports/lines"], how: "Công đoạn mở các chứng từ chi phí của công đoạn trong tháng" },
  "@costing/overhead": V,
  "mgmt:pnl": { to: ["reports/lines"], how: "Từng tháng, từng chỉ tiêu mở Chi tiết phát sinh" },
  "mgmt:compare": { to: ["reports/lines"], how: "Từng kỳ của dòng mở Chi tiết phát sinh" },
  "mgmt:cross": { to: ["reports/lines"], how: "Từng ô giao nhau mở Chi tiết phát sinh" },
  "mgmt:alloc": { to: ["reports/lines"], how: "Chi phí trực tiếp mở Chi tiết phát sinh; phần phân bổ mở tiêu thức" },
  "mgmt:twoway": { to: ["sell/s31", "buy/s31"], how: "Bên phải thu, bên phải trả mở S31-DN riêng" },
  "mgmt:party": { to: ["tax/input", "tax/output"], how: "Từng tháng của đối tượng mở bảng kê hóa đơn của đối tượng đó" },
  "mgmt:lines": { to: ["reports/mgmt", "voucher"], how: "Dòng cộng mở các dòng hàng; dòng hàng mở chứng từ" },
  "@catalog/cashitems": { to: ["reports/lines"], how: "Mục thu, chi mở các chứng từ gắn mục đó" },
  "@tax/input": V, "@tax/output": V,
  "@tax/summary": { to: ["tax/input", "tax/output", "reports/ledger"], how: "Thuế suất mở bảng kê; số dư TK 133, 3331 mở Sổ cái" },
  "@tax/gtgt": { to: ["tax/input", "tax/output"], how: "Chỉ tiêu lấy từ hóa đơn mở bảng kê đã lọc" },
  "@tax/tndn": { to: ["reports/fs", "tax/cit"], how: "Chỉ tiêu lấy từ kết quả kinh doanh mở B02; điều chỉnh mở Thuế TNDN tạm tính" },
};

export function drillOf(key: string): DrillPath | undefined {
  return DRILL_MAP[key] ?? (key.startsWith("dnsn?") ? V : undefined);
}

export function undeclared(regime: Regime): string[] {
  return reportCatalog(regime).flatMap(([, items]) => items.map(([k]) => k)).filter((k) => !drillOf(k));
}
