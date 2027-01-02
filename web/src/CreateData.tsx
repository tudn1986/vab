import { DateInput } from "./components/DateInput";
import { useEffect, useState } from "react";
import { api, errText } from "./api";

export interface RulePackage { code: string; name: string; regime: string; version: string; review_status: string }

const HINT: Record<string, string> = {
  TT99: "Doanh nghiệp thuộc mọi lĩnh vực, mọi thành phần kinh tế.",
  TT133: "Doanh nghiệp nhỏ và vừa (kể cả doanh nghiệp siêu nhỏ chọn áp dụng). Báo cáo B01a-DNN, B02-DNN, B03-DNN.",
  TT58: "Doanh nghiệp siêu nhỏ. Ghi sổ S1-DNSN đến S4d-DNSN theo phương pháp tính thuế, báo cáo B01-DNSN, B02-DNSN.",
};

const today = () => new Date().toISOString().slice(0, 10);

export function CreateDataForm({ onDone, onCancel }: { onDone: (code: string) => void; onCancel: () => void }) {
  const [packages, setPackages] = useState<RulePackage[]>([]);
  const [f, setF] = useState({ code: "", company_name: "", tax_code: "", address: "", rule_package: "", fy_start_month: 1, books_start_date: `${today().slice(0, 4)}-01-01`, vat_method: "deduction", vat_period: "month", admin_username: "admin", admin_display_name: "Quản trị", admin_password: "", confirm: "" });
  const [err, setErr] = useState("");
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    api.get<RulePackage[]>("/setup/rule-packages").then(
      (p) => { setPackages(p); setF((x) => ({ ...x, rule_package: x.rule_package || p[0]?.code || "" })); },
      (e) => setErr(errText(e)),
    );
  }, []);
  const set = (k: keyof typeof f) => (e: React.ChangeEvent<HTMLInputElement | HTMLSelectElement>) => setF({ ...f, [k]: k === "fy_start_month" ? Number(e.target.value) : e.target.value });
  const pkg = packages.find((p) => p.code === f.rule_package);
  const submit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (f.admin_password.length < 8) return setErr("Mật khẩu quản trị cần ít nhất 8 ký tự.");
    if (f.admin_password !== f.confirm) return setErr("Hai lần nhập mật khẩu không khớp.");
    setBusy(true);
    setErr("");
    try {
      const { confirm: _c, ...body } = f;
      void _c;
      const r = await api.post<{ code: string }>("/setup/data-files", { ...body, code: f.code.trim(), company_name: f.company_name.trim(), tax_code: f.tax_code.trim(), address: f.address.trim(), admin_username: f.admin_username.trim(), functional_currency: "VND", foreign_enabled: false });
      onDone(r.code);
    } catch (e2) {
      setErr(errText(e2));
    } finally {
      setBusy(false);
    }
  };
  return (
    <form className="loginbox" onSubmit={submit} aria-label="Tạo dữ liệu kế toán">
      <h2>Tạo dữ liệu kế toán</h2>
      {err && <div className="alert err">{err}</div>}
      <label>Chế độ kế toán</label>
      <select id="rulePackage" value={f.rule_package} onChange={set("rule_package")}>
        {packages.map((p) => <option key={p.code} value={p.code}>{p.name}</option>)}
      </select>
      {pkg && <p className="muted small">{HINT[pkg.regime] ?? ""}{/draft/i.test(pkg.review_status) ? " Bộ công thức báo cáo đang ở trạng thái DRAFT, chờ kế toán trưởng duyệt." : ""}</p>}
      <label>Mã dữ liệu</label>
      <input id="newCode" value={f.code} onChange={set("code")} placeholder="ví dụ cty-abc-2026" required />
      <label>Tên công ty</label>
      <input id="newCompany" value={f.company_name} onChange={set("company_name")} required />
      <label>Mã số thuế</label>
      <input value={f.tax_code} onChange={set("tax_code")} />
      <label>Địa chỉ</label>
      <input value={f.address} onChange={set("address")} />
      <label>Ngày bắt đầu ghi sổ</label>
      <DateInput value={f.books_start_date} onChange={set("books_start_date")} required />
      <label>Tháng bắt đầu năm tài chính</label>
      <select value={f.fy_start_month} onChange={set("fy_start_month")}>{Array.from({ length: 12 }, (_, i) => <option key={i} value={i + 1}>Tháng {i + 1}</option>)}</select>
      <label>Phương pháp tính thuế GTGT</label>
      <select value={f.vat_method} onChange={set("vat_method")}><option value="deduction">Khấu trừ</option><option value="direct">Trực tiếp trên doanh thu</option></select>
      <label>Kỳ khai thuế GTGT</label>
      <select value={f.vat_period} onChange={set("vat_period")}><option value="month">Tháng</option><option value="quarter">Quý</option></select>
      <label>Tên đăng nhập quản trị</label>
      <input value={f.admin_username} onChange={set("admin_username")} autoComplete="off" required />
      <label>Mật khẩu quản trị</label>
      <input id="newPass" type="password" value={f.admin_password} onChange={set("admin_password")} autoComplete="new-password" required />
      <label>Nhập lại mật khẩu</label>
      <input id="newPass2" type="password" value={f.confirm} onChange={set("confirm")} autoComplete="new-password" required />
      <button className="btn primary block" disabled={busy || !f.rule_package}>{busy ? "Đang tạo…" : "Tạo dữ liệu"}</button>
      <button type="button" className="btn ghost block" onClick={onCancel}>Quay lại đăng nhập</button>
    </form>
  );
}
