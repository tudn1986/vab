import { Act } from "../components/Act";
import { useMemo, useState } from "react";
import { api, errText } from "../api";
import { Picker, type PickItem } from "../components/Picker";
import { toast } from "../components/Toast";
import { DEFAULT_ACCOUNT_SLOTS, LINE_SUGGEST, parseDefaultAccounts, type DefaultAccounts } from "../components/TradeForm";
import { accountPick } from "../accpick";
import { useApp, useLoad } from "../store";

const SUGGEST: Record<"sale_revenue" | "sale_service" | "purchase_service" | "purchase_direct" | "pending_debit" | "pending_credit", RegExp> = { pending_debit: /^138/, pending_credit: /^338/, sale_revenue: LINE_SUGGEST.sale, sale_service: LINE_SUGGEST.sale, purchase_service: LINE_SUGGEST.purchase, purchase_direct: LINE_SUGGEST.purchase };
const ONLY: Partial<Record<keyof DefaultAccounts, string>> = { receivable: "131", payable: "331", cash: "111", bank: "112", sale_return: "521", sale_discount: "521", cost_wip: "154", cost_finished: "155", cost_cogs: "632", fx_gain: "515", fx_loss: "635" };

export function DefaultAccountsView() {
  const { leafAccounts } = useApp();
  const cur = useLoad(() => api.get<{ value: string; updated_by: string; updated_at: string }>("/settings/app/default_accounts"), []);
  const [edit, setEdit] = useState<DefaultAccounts | null>(null);
  const f: DefaultAccounts = edit ?? parseDefaultAccounts(cur.data?.value);
  const setF = (fn: (x: DefaultAccounts) => DefaultAccounts) => setEdit(fn(f));
  const [busy, setBusy] = useState(false);
  const picks = useMemo(() => {
    const m = {} as Record<keyof DefaultAccounts, PickItem[]>;
    for (const s of DEFAULT_ACCOUNT_SLOTS) {
      const only = ONLY[s.key];
      m[s.key] = only ? leafAccounts.filter((a) => a.code.startsWith(only)).map((a) => ({ value: a.code, code: a.code, name: a.name })) : accountPick(leafAccounts, SUGGEST[s.key as keyof typeof SUGGEST]);
    }
    return m;
  }, [leafAccounts]);
  const save = async () => {
    setBusy(true);
    try {
      const value: DefaultAccounts = {};
      for (const s of DEFAULT_ACCOUNT_SLOTS) if (f[s.key]) value[s.key] = f[s.key];
      await api.put("/settings/app/default_accounts", { value: JSON.stringify(value) });
      toast("Đã cất tài khoản ngầm định.");
      setEdit(null);
      cur.reload();
    } catch (e) { toast(errText(e), "err"); } finally { setBusy(false); }
  };
  return (
    <div className="listpage">
      <div className="panel u-p-16 u-maxw-680">
        <p className="muted u-mt-0">Chứng từ mua, bán dùng các tài khoản này khi dòng chưa chọn tài khoản. Để trống là không ngầm định: VAB dùng tài khoản chi tiết duy nhất, có nhiều tài khoản chi tiết thì lấy tài khoản đầu và cảnh báo tại ô.</p>
        {cur.error && <div className="alert err">{cur.error}</div>}
        {DEFAULT_ACCOUNT_SLOTS.map((s) => (
          <div className="field" key={s.key}>
            <label>{s.label}</label>
            <Picker label={s.label} items={picks[s.key]} value={f[s.key] ?? ""} onChange={(v) => setF((x) => ({ ...x, [s.key]: v }))} placeholder={s.key === "pending_debit" ? "1381" : s.key === "pending_credit" ? "3381" : "Không ngầm định"} />
            <div className="muted small">{s.hint}</div>
          </div>
        ))}
        {cur.data?.updated_at && <div className="muted small">Sửa lần cuối: {cur.data.updated_by}, {cur.data.updated_at.slice(0, 16).replace("T", " ")}</div>}
        <div className="toolbar u-mt-12">
          <Act note={"Áp dụng cho chứng từ lập từ lúc cất, chứng từ đã ghi sổ không đổi"}><button className="btn primary" disabled={busy || !!cur.error} onClick={save}>Cất</button></Act>
        </div>
      </div>
    </div>
  );
}
