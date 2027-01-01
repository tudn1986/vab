import { linkKey } from "../a11y";
import { useEffect, useState } from "react";
import { api, ApiError, errText } from "../api";
import { askConfirm } from "../components/Ask";
import { DataTable, type Col } from "../components/DataTable";
import { Icon } from "../components/Icons";
import { Modal } from "../components/Modal";
import { useApp, useLoad } from "../store";
import type { UserBranches, Versioned } from "../types";
import type { Branch } from "./Branches";

export interface UserRow extends UserBranches { id: string; username: string; display_name: string; is_admin: boolean; self_posting: boolean; active: boolean; roles: string[];  locked_until?: string | null }
export interface RoleRow extends Versioned { code: string; name: string; is_admin: boolean; grants: [string, number][] }

export const PARENT: Record<string, string> = {
  sale: "trade", purchase: "trade", stock_costing: "stock", depreciation: "assets",
  employees: "payroll", attendance: "payroll", pit_reports: "payroll",
  cash_books: "reports", debt_reports: "reports", tax_reports: "reports", tax_returns: "period_closing", fx_revaluation: "period_closing",
};
const CHILD_LABEL: Record<string, string> = {
  sale: "Bán hàng", purchase: "Mua hàng", stock_costing: "Tính giá xuất kho", depreciation: "Khấu hao, phân bổ",
  employees: "Nhân viên, người phụ thuộc", attendance: "Chấm công, nghỉ dài ngày", pit_reports: "Thuế TNCN, quyết toán",
  cash_books: "Sổ quỹ, tiền gửi, kiểm kê quỹ, đối chiếu ngân hàng", debt_reports: "Công nợ, tuổi nợ, đối trừ chứng từ",
  tax_reports: "Thuế GTGT, tệp XML tờ khai", tax_returns: "Tờ khai thuế đã lập", fx_revaluation: "Đánh giá lại ngoại tệ",
};
const TOP: [string, string][] = [
  ["cash_receipt", "Thu tiền mặt"], ["cash_payment", "Chi tiền mặt"], ["bank_credit", "Thu tiền gửi"], ["bank_debit", "Chi tiền gửi"],
  ["trade", "Mua hàng, bán hàng"], ["stock", "Kho"], ["assets", "Tài sản, CCDC"], ["payroll", "Tiền lương"],
  ["general_journal", "Chứng từ nghiệp vụ khác"], ["opening_balance", "Số dư ban đầu"], ["period_closing", "Kết chuyển cuối kỳ"],
  ["period_lock", "Khóa kỳ"], ["period_unlock", "Mở khóa kỳ"], ["reports", "Báo cáo"], ["financial_statements", "Báo cáo tài chính"],
  ["accounts", "Hệ thống tài khoản"], ["account_override", "Đổi tài khoản trên chứng từ (Sửa), quy tắc cặp tài khoản (Duyệt)"], ["objects", "Danh mục: đối tượng, ngân hàng, chiều phân tích, danh mục phụ"], ["currencies", "Loại tiền"], ["number_rules", "Đánh số chứng từ"],
  ["settings", "Thiết lập: tùy chọn, chi nhánh, mục thu chi"], ["users", "Người dùng"], ["roles", "Vai trò"], ["audit_log", "Nhật ký truy cập"], ["view_templates", "Mẫu hiển thị dùng chung của danh sách (Sửa)"],
  ["ai_assistant", "Trợ lý AI"], ["ai_skills", "Kỹ năng trợ lý AI"],
];
export const FUNCTIONS: [string, string][] = TOP.flatMap(([f, l]) => [
  [f, l] as [string, string],
  ...Object.keys(PARENT).filter((c) => PARENT[c] === f).map((c) => [c, CHILD_LABEL[c]] as [string, string]),
]);
export const effectiveGrant = (m: Record<string, number>, f: string): number =>
  f in m ? m[f] : PARENT[f] ? m[PARENT[f]] ?? 0 : 0;
export const ACTIONS: [number, string][] = [
  [1, "Xem"], [2, "Thêm"], [4, "Sửa"], [8, "Xóa"], [16, "In"], [32, "Duyệt"], [64, "Ghi sổ"], [128, "Bỏ ghi"], [256, "Bỏ ghi của người khác"], [512, "Sửa, xóa của người khác"],
];
const LOCK_FNS = new Set(["period_lock", "period_unlock"]);
export const mayHold = (role: string, f: string) => !LOCK_FNS.has(f) || role === "KTT";
const FN_LABEL = Object.fromEntries(FUNCTIONS);

export async function resetPassword(user: UserRow): Promise<{ temp: string } | { err: string }> {
  try { return { temp: (await api.post<{ temp_password: string }>(`/users/${user.id}/reset-password`, {})).temp_password }; }
  catch (e) {
    if (e instanceof ApiError && e.status === 404 && e.code !== "not_found") return { err: "Lõi VAB đang chạy chưa có chức năng đặt lại mật khẩu (cần bản lõi từ 22/12/2026)." };
    return { err: errText(e) };
  }
}

function UserDialog({ user, roles, onClose }: { user: UserRow | null; roles: RoleRow[]; onClose: () => void }) {
  const { bump, me } = useApp();
  const [temp, setTemp] = useState("");
  const [locked, setLocked] = useState(!!user?.locked_until);
  const [f, setF] = useState({ username: user?.username ?? "", display_name: user?.display_name ?? "", password: "", password2: "", self_posting: user?.self_posting ?? true, active: user?.active ?? true, roles: user?.roles ?? [] as string[] });
  const [err, setErr] = useState("");
  const [busy, setBusy] = useState(false);
  const branches = (useLoad<Branch[]>(() => (user ? Promise.resolve([]) : api.get<Branch[]>("/branches").catch(() => [])), [user?.id]).data ?? []).filter((b) => b.active);
  const pickBranch = !user && branches.length > 1;
  const [place, setPlace] = useState<{ all: boolean; codes: string[] }>({ all: false, codes: [] });
  const togglePlace = (c: string) => setPlace((x) => ({ ...x, codes: x.codes.includes(c) ? x.codes.filter((y) => y !== c) : [...x.codes, c] }));
  const toggle = (c: string) => setF({ ...f, roles: f.roles.includes(c) ? f.roles.filter((x) => x !== c) : [...f.roles, c] });
  const save = async () => {
    if (!user) {
      if (!/^[A-Za-z0-9._-]{3,}$/.test(f.username)) { setErr("Tên đăng nhập từ 3 ký tự, chỉ gồm chữ không dấu, số, dấu chấm, gạch."); return; }
      if (f.password.length < 8) { setErr("Mật khẩu cần ít nhất 8 ký tự."); return; }
      if (f.password !== f.password2) { setErr("Hai lần nhập mật khẩu không khớp."); return; }
    }
    if (!f.roles.length) { setErr("Chọn ít nhất một vai trò."); return; }
    if (pickBranch && !place.all && !place.codes.length) { setErr("Chọn chi nhánh của người dùng, hoặc chọn Mọi chi nhánh."); return; }
    setBusy(true); setErr("");
    try {
      if (user) await api.put(`/users/${user.id}`, { display_name: f.display_name, role_codes: f.roles, self_posting: f.self_posting, active: f.active });
      else await api.post("/users", { username: f.username, password: f.password, display_name: f.display_name, role_codes: f.roles, self_posting: f.self_posting, ...(pickBranch ? { all_branches: place.all, branches: place.all ? [] : place.codes } : {}) });
      bump();
      onClose();
    } catch (e) { setErr(errText(e)); } finally { setBusy(false); }
  };
  const canReset = !!user && user.username !== me.username && (!user.is_admin || me.is_admin);
  const reset = async () => {
    if (!user) return;
    if (!(await askConfirm("Đặt lại mật khẩu", `Đặt mật khẩu tạm cho ${user.username}. Nếu ${user.username} đang đăng nhập sẽ bị đăng xuất; lần đăng nhập tới phải đổi sang mật khẩu mới.`, { ok: "Đặt lại mật khẩu" }))) return;
    setBusy(true); setErr("");
    const r = await resetPassword(user);
    setBusy(false);
    if ("temp" in r) setTemp(r.temp); else setErr(r.err);
  };
  const unlock = async () => {
    setBusy(true); setErr("");
    try { await api.put(`/users/${user?.id}`, { unlock: true }); setLocked(false); bump(); } catch (e) { setErr(errText(e)); } finally { setBusy(false); }
  };
  return (
    <Modal title={user ? `Sửa người dùng ${user.username}` : "Thêm người dùng"} onClose={onClose}
      footer={<>{canReset && <button className="btn ghost" disabled={busy} onClick={reset}>Đặt lại mật khẩu</button>}<div className="spacer" /><button className="btn ghost" onClick={onClose}>Đóng</button><button className="btn primary" disabled={busy} onClick={save}>Cất</button></>}>
      {temp && <div className="alert ok" role="status">Mật khẩu tạm của {user?.username}: <b className="mono" style={{ userSelect: "all" }}>{temp}</b>. Mật khẩu chỉ hiện lần này; báo trực tiếp cho người dùng. Khi đăng nhập, họ phải đổi sang mật khẩu của mình.</div>}
      {err && <div className="alert err" role="alert">{err}</div>}
      {locked && <div className="alert warn">Đang tạm khóa đăng nhập do nhập sai mật khẩu nhiều lần. <button type="button" className="btn small" disabled={busy} onClick={unlock}>Mở khóa đăng nhập</button></div>}
      <div className="form2">
        <label>Tên đăng nhập (*)</label><input aria-label="Tên đăng nhập" value={f.username} readOnly={!!user} autoComplete="off" onChange={(e) => setF({ ...f, username: e.target.value.trim() })} />
        <label>Họ và tên</label><input aria-label="Họ và tên" value={f.display_name} onChange={(e) => setF({ ...f, display_name: e.target.value })} />
        {!user && <><label>Mật khẩu (*)</label><input type="password" aria-label="Mật khẩu" autoComplete="new-password" value={f.password} onChange={(e) => setF({ ...f, password: e.target.value })} /></>}
        {!user && <><label>Nhập lại mật khẩu</label><input type="password" aria-label="Nhập lại mật khẩu" autoComplete="new-password" value={f.password2} onChange={(e) => setF({ ...f, password2: e.target.value })} /></>}
        <label>Vai trò (*)</label>
        <div>{roles.map((r) => <label key={r.code} className="chk u-d-block"><input type="checkbox" checked={f.roles.includes(r.code)} onChange={() => toggle(r.code)} /> {r.name} ({r.code})</label>)}</div>
        {pickBranch && <><label>Chi nhánh (*)</label>
        <div>
          <label className="chk u-d-block"><input type="checkbox" checked={place.all} onChange={(e) => setPlace({ ...place, all: e.target.checked })} /> Mọi chi nhánh</label>
          {branches.map((b) => <label key={b.code} className="chk u-d-block"><input type="checkbox" disabled={place.all} checked={place.all || place.codes.includes(b.code)} onChange={() => togglePlace(b.code)} /> {b.name} ({b.code})</label>)}
          <p className="muted small">Chi nhánh cấp trên không gồm chi nhánh trực thuộc: chọn đủ từng chi nhánh.</p>
        </div></>}
        <label>Tùy chọn</label>
        <div>
          <label className="chk u-d-block"><input type="checkbox" checked={f.self_posting} onChange={(e) => setF({ ...f, self_posting: e.target.checked })} /> Được tự ghi sổ chứng từ mình lập</label>
          {user && <label className="chk u-d-block"><input type="checkbox" checked={f.active} onChange={(e) => setF({ ...f, active: e.target.checked })} /> Đang hoạt động (bỏ chọn để ngừng cho đăng nhập)</label>}
        </div>
      </div>
      {!user && <p className="muted small">Báo mật khẩu này trực tiếp cho người dùng. Lần đăng nhập đầu, họ phải đổi sang mật khẩu của mình.</p>}
      {user && <p className="muted small">Người dùng tự đổi mật khẩu sau khi đăng nhập. Quên mật khẩu thì bấm Đặt lại mật khẩu để cấp mật khẩu tạm.</p>}
    </Modal>
  );
}

export function UsersView() {
  const users = useLoad(() => api.get<UserRow[]>("/users"), []);
  const roles = useLoad(() => api.get<RoleRow[]>("/roles"), []);
  const [edit, setEdit] = useState<UserRow | null | "new">(null);
  const roleName = (c: string) => roles.data?.find((r) => r.code === c)?.name ?? c;
  const cols: Col<UserRow>[] = [
    { key: "u", title: "Tên đăng nhập", width: 160, render: (u) => <a className="link" role="button" tabIndex={0} onKeyDown={linkKey} onClick={() => setEdit(u)}>{u.username}</a> },
    { key: "n", title: "Họ và tên", render: (u) => u.display_name },
    { key: "r", title: "Vai trò", render: (u) => u.roles.map(roleName).join(", ") },
    { key: "p", title: "Tự ghi sổ", width: 90, align: "center", render: (u) => (u.self_posting ? "✓" : "") },
    { key: "s", title: "Tình trạng", width: 130, render: (u) => (!u.active ? <span className="badge cancelled">Ngừng</span> : u.locked_until ? <span className="badge draft">Tạm khóa</span> : <span className="badge posted">Đang hoạt động</span>) },
  ];
  return (
    <div className="listpage">
      <div className="toolbar">
        <button className="btn primary" onClick={() => setEdit("new")}><Icon name="plus" size={15} /> Thêm người dùng</button>
        <div className="spacer" />
      </div>
      <DataTable cols={cols} rows={users.data ?? []} rowKey={(u) => u.id} loading={users.loading} error={users.error} onOpen={(u) => setEdit(u)} />
      {edit && <UserDialog user={edit === "new" ? null : edit} roles={roles.data ?? []} onClose={() => setEdit(null)} />}
    </div>
  );
}

export const grantsToMap = (g: [string, number][]) => Object.fromEntries(g.map(([f, a]) => [f, a])) as Record<string, number>;
export const mapToGrants = (m: Record<string, number>) => Object.entries(m).filter(([f, a]) => a > 0 || PARENT[f]).map(([f, a]) => ({ function: f, actions: a }));
const editable = (r: RoleRow) => Object.fromEntries(Object.entries(grantsToMap(r.grants)).filter(([f]) => r.is_admin || mayHold(r.code, f))) as Record<string, number>;
export const rebaseGrants = (opened: Record<string, number>, mine: Record<string, number>, latest: Record<string, number>): Record<string, number> => {
  const out = { ...latest };
  for (const f of new Set([...Object.keys(opened), ...Object.keys(mine)])) {
    if (opened[f] === mine[f]) continue;
    if (f in mine) out[f] = mine[f]; else delete out[f];
  }
  return out;
};
export const flipGrant = (m: Record<string, number>, f: string, bit: number): Record<string, number> => {
  let v = effectiveGrant(m, f) ^ bit;
  if (bit !== 1 && v & bit) v |= 1;
  if (bit === 1 && !(v & 1)) v = 0;
  return { ...m, [f]: v };
};

function RoleEditor({ role, onClose }: { role: RoleRow; onClose: () => void }) {
  const { bump } = useApp();
  const [m, setM] = useState<Record<string, number>>(() => editable(role));
  const [err, setErr] = useState("");
  const [busy, setBusy] = useState(false);
  const [opened, setOpened] = useState(role);
  const [clash, setClash] = useState("");
  const [note, setNote] = useState("");
  useEffect(() => { setM(editable(role)); setOpened(role); setClash(""); setNote(""); }, [role]);
  const flip = (f: string, bit: number) => setM((x) => flipGrant(x, f, bit));
  const users = useLoad(() => api.get<UserRow[]>("/users").catch(() => null), []);
  const fill = (all: [string, number][]) => setM((x) => { const cells = all.filter(([f]) => mayHold(role.code, f)); const on = !cells.every(([f, b]) => effectiveGrant(x, f) & b); return cells.reduce((y, [f, b]) => (!!(effectiveGrant(y, f) & b) === on ? y : flipGrant(y, f, b)), x); });
  const inherit = (f: string) => setM((x) => { const y = { ...x }; delete y[f]; return y; });
  const save = async () => {
    setBusy(true); setErr(""); setClash(""); setNote("");
    try { await api.put(`/roles/${role.code}`, { grants: mapToGrants(m), expected_version: opened.version }); bump(); onClose(); }
    catch (e) {
      if (e instanceof ApiError && e.code === "version_conflict") {
        const { by, at } = (e.details ?? {}) as { by?: string | null; at?: string | null };
        setClash(errText(e) + (by ? ` Người sửa: ${by}${at ? `, lúc ${new Date(at).toLocaleString("vi-VN")}` : ""}.` : ""));
      } else setErr(errText(e));
    } finally { setBusy(false); }
  };
  const takeLatest = async () => {
    setBusy(true); setErr("");
    try {
      const latest = (await api.get<RoleRow[]>("/roles")).find((r) => r.code === role.code);
      if (!latest) { setErr("Không còn vai trò này. Đóng hộp rồi tải lại danh sách."); return; }
      setM((x) => rebaseGrants(editable(opened), x, editable(latest)));
      setOpened(latest); setClash("");
      setNote("Đã tải bản mới. Các ô bạn vừa đổi vẫn giữ; kiểm lại rồi bấm Cất.");
    } catch (e) { setErr(errText(e)); } finally { setBusy(false); }
  };
  return (
    <Modal wide title={`Phân quyền vai trò ${role.name} (${role.code})`} onClose={onClose}
      footer={<><button className="btn ghost" onClick={onClose}>Đóng</button>{!role.is_admin && <button className="btn primary" disabled={busy} onClick={save}>Cất</button>}</>}>
      {err && <div className="alert err" role="alert">{err}</div>}
      {clash && <div className="alert err" role="alert">{clash} <button type="button" className="btn small" disabled={busy} onClick={takeLatest}>Xem bản mới</button></div>}
      {note && <div className="alert ok" role="status">{note}</div>}
      {role.is_admin && <div className="alert warn">Vai trò quản trị có mọi quyền, không sửa được.</div>}
      {users.data && <div className="alert warn">Vai trò này đang gán cho {users.data.filter((u) => u.roles.includes(role.code)).length} người dùng. Đổi quyền có hiệu lực với tất cả những người đó.</div>}
      <p className="muted small">Dòng thụt vào là chức năng con: chưa đặt riêng thì theo chức năng ngay trên nó; tick ở dòng con để hạn chế hoặc mở thêm cho riêng phần đó.</p>
      {!mayHold(role.code, "period_lock") && !role.is_admin && <p className="muted small">Chỉ vai trò Quản trị dữ liệu và Kế toán trưởng được khóa, mở khóa sổ, nên các ô Khóa kỳ, Mở khóa kỳ ở đây bị mờ.</p>}
      <div className="gridwrap" style={{ maxHeight: "60vh", overflow: "auto" }}>
        <table className="grid compact">
          <thead><tr><th>Chức năng</th>{ACTIONS.map(([b, l]) => <th key={b} className="center" style={{ width: 62 }}>{!role.is_admin ? <button type="button" className="btn link small" title={`Chọn hoặc bỏ quyền ${l} ở mọi chức năng`} onClick={() => fill(FUNCTIONS.map(([f]) => [f, b]))}>{l}</button> : l}</th>)}</tr></thead>
          <tbody>
            {FUNCTIONS.map(([f, l]) => (
              <tr key={f}>
                <td style={PARENT[f] ? { paddingLeft: 24 } : undefined}>
                  {!role.is_admin ? <button type="button" className="btn link small" title={`Chọn hoặc bỏ mọi quyền của ${l}`} onClick={() => fill(ACTIONS.map(([b]) => [f, b]))}>{l}</button> : l}
                  {PARENT[f] && !role.is_admin && (f in m
                    ? <> <button className="btn link small" onClick={() => inherit(f)} title="Bỏ quyền đặt riêng, theo chức năng cha">theo chức năng cha</button></>
                    : <span className="muted small"> (theo chức năng cha)</span>)}
                </td>
                {ACTIONS.map(([b]) => (
                  <td key={b} className="center"><input type="checkbox" aria-label={`${l}: ${ACTIONS.find((a) => a[0] === b)?.[1]}`} disabled={role.is_admin || !mayHold(role.code, f)} checked={role.is_admin || !!(effectiveGrant(m, f) & b)} onChange={() => flip(f, b)} /></td>
                ))}
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </Modal>
  );
}

export function RolesView() {
  const roles = useLoad(() => api.get<RoleRow[]>("/roles"), []);
  const [edit, setEdit] = useState<RoleRow | null>(null);
  const cols: Col<RoleRow>[] = [
    { key: "c", title: "Mã vai trò", width: 120, render: (r) => <a className="link" role="button" tabIndex={0} onKeyDown={linkKey} onClick={() => setEdit(r)}>{r.code}</a> },
    { key: "n", title: "Tên vai trò", width: 220, render: (r) => r.name },
    { key: "g", title: "Chức năng được dùng", render: (r) => (r.is_admin ? "Toàn quyền" : r.grants.filter(([, a]) => a & 1).map(([f]) => FN_LABEL[f] ?? f).join(", ")) },
  ];
  return (
    <div className="listpage">
      <DataTable cols={cols} rows={roles.data ?? []} rowKey={(r) => r.code} loading={roles.loading} error={roles.error} onOpen={setEdit} />
      <p className="muted small">Bấm vào một vai trò để xem và sửa bảng phân quyền. Người dùng nhận quyền theo các vai trò được gán.</p>
      {edit && <RoleEditor role={edit} onClose={() => setEdit(null)} />}
    </div>
  );
}
