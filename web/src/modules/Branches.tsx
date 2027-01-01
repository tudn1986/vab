import { toast } from "../components/Toast";
import { useRef, useState } from "react";
import { linkKey, useDismiss } from "../a11y";
import { api, errText, reportBranch, setReportBranch } from "../api";
import { askConfirm } from "../components/Ask";
import { DataTable, type Col } from "../components/DataTable";
import { Icon } from "../components/Icons";
import { Modal } from "../components/Modal";
import { useApp, useLoad } from "../store";

export interface Branch { id: string; code: string; name: string; parent: string; is_head: boolean; independent: boolean; tax_code: string; address: string; note: string; active: boolean; vouchers: number;  member?: boolean }
export interface UserBranchRow { user_id: string; username: string; display_name: string; is_admin: boolean; active: boolean; all_branches: boolean; branches: string[] }

const isMine = (b: Branch) => b.member !== false;
let mine: string[] | null = null;
export const limitedBranches = () => mine;
const loadBranches = async () => {
  const list = await api.get<Branch[]>("/branches");
  mine = list.every(isMine) ? null : list.filter(isMine).map((b) => b.code);
  return list;
};

export function branchTree(list: Branch[]): { b: Branch; level: number }[] {
  const out: { b: Branch; level: number }[] = [];
  const seen = new Set<string>();
  const walk = (parent: string, level: number) => {
    for (const b of list.filter((x) => x.parent === parent && !seen.has(x.code)).sort((x, y) => x.code.localeCompare(y.code))) {
      seen.add(b.code);
      out.push({ b, level });
      walk(b.code, level + 1);
    }
  };
  walk("", 0);
  for (const b of list) if (!seen.has(b.code)) out.push({ b, level: 0 });
  return out;
}

export function checkBranch(f: { code: string; name: string; tax_code: string }): string {
  if (!f.code.trim() || /\s/.test(f.code.trim()) || f.code.trim().length > 20) return "Mã chi nhánh không được để trống, không chứa khoảng trắng, tối đa 20 ký tự.";
  if (!f.name.trim()) return "Cần nhập tên chi nhánh.";
  if (f.tax_code.trim() && !/^\d{10}(-\d{3})?$/.test(f.tax_code.trim())) return "Mã số thuế gồm 10 chữ số, hoặc 10 chữ số, gạch nối và 3 chữ số.";
  return "";
}

export function BranchesView() {
  const { me } = useApp();
  const [edit, setEdit] = useState<Branch | "new" | null>(null);
  const list = useLoad(loadBranches, []);
  const rows = branchTree(list.data ?? []);
  const cols: Col<{ b: Branch; level: number }>[] = [
    { key: "code", title: "Mã", width: 160, render: (r) => <span style={{ paddingLeft: r.level * 16 }}>{r.b.code}</span>, text: (r) => r.b.code },
    { key: "name", title: "Tên đơn vị", render: (r) => r.b.name, text: (r) => r.b.name },
    { key: "kind", title: "Hạch toán", width: 130, render: (r) => (r.b.is_head ? "Trụ sở chính" : r.b.independent ? "Độc lập" : "Phụ thuộc") },
    { key: "tax", title: "Mã số thuế", width: 140, render: (r) => r.b.tax_code },
    { key: "n", title: "Số chứng từ", width: 110, render: (r) => <span className="num">{r.b.vouchers}</span>, text: (r) => String(r.b.vouchers) },
    { key: "active", title: "Trạng thái", width: 130, render: (r) => (r.b.active ? "Đang theo dõi" : "Ngừng theo dõi") },
  ];
  return (
    <div className="listpage">
      <div className="toolbar">
        <span className="muted">Chứng từ thuộc chi nhánh làm việc của người lập. Báo cáo xem theo chi nhánh: chọn ở thanh trên cùng.</span>
        <div className="spacer" />
        <button className="btn primary" onClick={() => setEdit("new")}><Icon name="plus" size={15} /> Thêm</button>
      </div>
      <DataTable cols={cols} rows={rows} rowKey={(r) => r.b.id} onOpen={(r) => setEdit(r.b)} loading={list.loading} error={list.error} empty="Chưa có chi nhánh." />
      {me?.is_admin && (list.data ?? []).filter((b) => b.active).length > 1 && <UserBranchesPanel branches={(list.data ?? []).filter((b) => b.active)} />}
      {edit && <BranchDialog branch={edit === "new" ? null : edit} all={list.data ?? []} onClose={() => setEdit(null)} onSaved={() => { setEdit(null); list.reload(); }} />}
    </div>
  );
}

function UserBranchesPanel({ branches }: { branches: Branch[] }) {
  const users = useLoad(() => api.get<UserBranchRow[]>("/user-branches"), []);
  const [edit, setEdit] = useState<UserBranchRow | null>(null);
  const place = (u: UserBranchRow) => (u.all_branches ? "Mọi chi nhánh" : u.branches.join(", ") || "Chưa gán chi nhánh nào");
  const cols: Col<UserBranchRow>[] = [
    { key: "user", title: "Tên đăng nhập", width: 160, render: (u) => u.username },
    { key: "name", title: "Họ tên", render: (u) => u.display_name },
    { key: "place", title: "Thuộc chi nhánh", render: place, text: place },
    { key: "st", title: "Trạng thái", width: 150, render: (u) => (u.is_admin ? "Quản trị dữ liệu" : u.active ? "Đang dùng" : "Ngừng dùng") },
  ];
  return (
    <section className="u-mt-8" aria-label="Người dùng theo chi nhánh">
      <h3>Người dùng theo chi nhánh</h3>
      <p className="muted">Người không thuộc mọi chi nhánh chỉ thấy và làm được với chứng từ của các chi nhánh được gán, và không làm được việc chung như khóa sổ, kết chuyển, tờ khai thuế. Bấm đúp vào một người để đổi.</p>
      <DataTable cols={cols} rows={users.data ?? []} rowKey={(u) => u.user_id} onOpen={(u) => { if (!u.is_admin) setEdit(u); else toast("Quản trị dữ liệu luôn thuộc mọi chi nhánh."); }} loading={users.loading} error={users.error} empty="Chưa có người dùng." />
      {edit && <UserBranchesDialog user={edit} branches={branches} onClose={() => setEdit(null)} onSaved={() => { setEdit(null); users.reload(); }} />}
    </section>
  );
}

function UserBranchesDialog({ user, branches, onClose, onSaved }: { user: UserBranchRow; branches: Branch[]; onClose: () => void; onSaved: () => void }) {
  const [all, setAll] = useState(user.all_branches);
  const [codes, setCodes] = useState(user.branches);
  const [err, setErr] = useState("");
  const [busy, setBusy] = useState(false);
  const toggle = (c: string) => setCodes((x) => (x.includes(c) ? x.filter((y) => y !== c) : [...x, c]));
  const save = async () => {
    const picked = codes.filter((c) => branches.some((b) => b.code === c));
    if (!all && !picked.length) return setErr("Chọn ít nhất một chi nhánh, hoặc chọn Mọi chi nhánh.");
    setBusy(true); setErr("");
    try {
      await api.put(`/user-branches/${user.user_id}`, { all_branches: all, branches: all ? [] : picked });
      toast(`Đã đổi chi nhánh của ${user.username}. Có hiệu lực ngay, không cần đăng nhập lại.`);
      onSaved();
    } catch (e) { setErr(errText(e)); } finally { setBusy(false); }
  };
  return (
    <Modal title={`Chi nhánh của ${user.username}`} onClose={onClose} footer={<><div className="spacer" /><button className="btn ghost" onClick={onClose}>Đóng</button><button className="btn primary" disabled={busy} onClick={() => void save()}>Cất</button></>}>
      {err && <div className="alert err" role="alert">{err}</div>}
      <label className="chk"><input type="checkbox" checked={all} onChange={(e) => setAll(e.target.checked)} /> Mọi chi nhánh</label>
      {!all && <fieldset className="u-mt-8"><legend>Chỉ các chi nhánh</legend>
        {branchTree(branches).map(({ b, level }) => (
          <label key={b.code} className="chk" style={{ paddingLeft: level * 16 }}><input type="checkbox" checked={codes.includes(b.code)} onChange={() => toggle(b.code)} /> {b.code} - {b.name}</label>
        ))}
        <p className="muted">Chọn chi nhánh cấp trên không gồm đơn vị trực thuộc: chọn đủ từng chi nhánh.</p></fieldset>}
    </Modal>
  );
}

function BranchDialog({ branch, all, onClose, onSaved }: { branch: Branch | null; all: Branch[]; onClose: () => void; onSaved: () => void }) {
  const head = all.find((b) => b.is_head)?.code ?? "";
  const [f, setF] = useState({ code: branch?.code ?? "", name: branch?.name ?? "", parent: branch ? branch.parent : head, independent: branch?.independent ?? false, tax_code: branch?.tax_code ?? "", address: branch?.address ?? "", note: branch?.note ?? "", active: branch?.active ?? true });
  const [err, setErr] = useState("");
  const [busy, setBusy] = useState(false);
  const run = async (fn: () => Promise<unknown>) => {
    setBusy(true); setErr("");
    try { await fn(); toast("Đã cất thay đổi."); onSaved(); } catch (e) { setErr(errText(e)); } finally { setBusy(false); }
  };
  const save = () => {
    const e = checkBranch(f);
    if (e) return setErr(e);
    void run(() => api.post("/branches", { ...f, id: branch?.id ?? null, code: f.code.trim(), name: f.name.trim(), tax_code: f.tax_code.trim() }));
  };
  const del = async () => {
    if (!branch || !(await askConfirm("Xóa chi nhánh", `Xóa chi nhánh ${branch.code}? Chỉ xóa được chi nhánh chưa có chứng từ và không có đơn vị trực thuộc.`, { ok: "Xóa", danger: true }))) return;
    void run(() => api.del(`/branches/${encodeURIComponent(branch.code)}`));
  };
  const parents = all.filter((b) => b.code !== branch?.code && b.active);
  return (
    <Modal title={branch ? `Chi nhánh ${branch.code}` : "Thêm chi nhánh"} onClose={onClose} footer={<>
      {branch && !branch.is_head && <button className="btn ghost danger" disabled={busy} onClick={() => void del()}>Xóa</button>}
      <div className="spacer" />
      <button className="btn ghost" onClick={onClose}>Đóng</button><button className="btn primary" disabled={busy} onClick={save}>Cất</button></>}>
      {err && <div className="alert err">{err}</div>}
      <div className="form2">
        <label>Mã (*)</label><input value={f.code} autoFocus={!branch} onChange={(e) => setF({ ...f, code: e.target.value })} />
        <label>Tên (*)</label><input value={f.name} onChange={(e) => setF({ ...f, name: e.target.value })} />
        {!branch?.is_head && <><label>Trực thuộc</label>
          <select value={f.parent} onChange={(e) => setF({ ...f, parent: e.target.value })}>{parents.map((b) => <option key={b.code} value={b.code}>{b.code} - {b.name}</option>)}</select>
          <label>Hạch toán</label>
          <select value={f.independent ? "1" : "0"} onChange={(e) => setF({ ...f, independent: e.target.value === "1" })}><option value="0">Phụ thuộc</option><option value="1">Độc lập</option></select></>}
        <label>Mã số thuế</label><input value={f.tax_code} onChange={(e) => setF({ ...f, tax_code: e.target.value })} />
        <label>Địa chỉ</label><input value={f.address} onChange={(e) => setF({ ...f, address: e.target.value })} />
        <label>Ghi chú</label><input value={f.note} onChange={(e) => setF({ ...f, note: e.target.value })} />
        {!branch?.is_head && <><label>Trạng thái</label>
          <label className="chk"><input type="checkbox" checked={f.active} onChange={(e) => setF({ ...f, active: e.target.checked })} /> Đang theo dõi</label></>}
      </div>
    </Modal>
  );
}

export function useBranchScope() {
  const { bump } = useApp();
  const list = useLoad(loadBranches, []);
  const cur = useLoad(() => api.get<Branch>("/branches/current").catch(() => null), []);
  const [err, setErr] = useState("");
  const all = list.data ?? [];
  const scope = reportBranch();
  const pickWork = async (code: string) => {
    setErr("");
    try { await api.put("/branches/current", { branch: code }); cur.reload(); } catch (e) { setErr(errText(e)); }
  };
  const pickScope = (v: string) => {
    if (!v) setReportBranch(null);
    else { const [code, only] = v.split("|"); setReportBranch({ branch: code, only: only === "1" }); }
    bump();
  };
  return { all, scope, err, work: cur.data?.code ?? "", pickWork, pickScope };
}
export const scopeText = (s: ReturnType<typeof reportBranch>) => (s ? `${s.branch}${s.only ? " (riêng)" : ""}` : mine ? mine.join(", ") : "toàn công ty");

export const reportScope = (form?: string) => {
  if (form === "S10-DN" || /^#\/stock/.test(location.hash)) return null;
  const own = mine && { branch: mine.join(", "), only: false };
  return /^#\/tax\/(input|output|gtgt)/.test(location.hash) ? own : reportBranch() ?? own;
};

export function BranchFields({ s }: { s: ReturnType<typeof useBranchScope> }) {
  const own = s.all.filter(isMine);
  const active = branchTree(own.filter((b) => b.active));
  return (
    <>
      {s.err && <div className="alert err">{s.err}</div>}
      <div className="form2">
        <label>Chi nhánh làm việc</label>
        <select value={s.work} onChange={(e) => void s.pickWork(e.target.value)}>
          {active.map(({ b, level }) => <option key={b.code} value={b.code}>{"\u00a0".repeat(level * 3)}{b.code} - {b.name}</option>)}
        </select>
        <label>Xem số liệu</label>
        <select value={s.scope ? `${s.scope.branch}|${s.scope.only ? "1" : "0"}` : ""} onChange={(e) => s.pickScope(e.target.value)}>
          <option value="">{own.length < s.all.length ? `Mọi chi nhánh của tôi (${own.map((b) => b.code).join(", ")})` : "Toàn công ty"}</option>
          {branchTree(own).flatMap(({ b }) => {
            const hasKids = own.some((x) => x.parent === b.code);
            return hasKids
              ? [<option key={b.code + "|0"} value={`${b.code}|0`}>{b.code} gồm đơn vị trực thuộc</option>, <option key={b.code + "|1"} value={`${b.code}|1`}>{b.code} riêng</option>]
              : [<option key={b.code + "|1"} value={`${b.code}|1`}>{b.code} - {b.name}</option>];
          })}
        </select>
      </div>
      <div className="muted u-mt-8">Chứng từ bạn lập thuộc chi nhánh làm việc. Báo cáo, sổ sách lấy số liệu theo phạm vi đã chọn; số dư đầu kỳ và bút toán kết chuyển thuộc trụ sở chính.</div>
    </>
  );
}

export function BranchBar() {
  const s = useBranchScope();
  const [open, setOpen] = useState(false);
  const box = useRef<HTMLDivElement>(null);
  useDismiss(open, () => setOpen(false), box);
  if (s.all.length < 2) return null;
  return (
    <div ref={box} className="company" style={{ cursor: "pointer", position: "relative" }} role="button" tabIndex={0} aria-haspopup="true" aria-expanded={open} title="Chi nhánh làm việc và phạm vi số liệu báo cáo" onClick={() => setOpen((o) => !o)}
      onKeyDown={(e) => { if (e.target === e.currentTarget) linkKey(e); }}>
      <Icon name="catalog" size={16} />
      <span>{s.work}</span>
      <span className={s.scope ? "badge draft" : "muted"} style={{ marginLeft: 6 }}>Số liệu: {scopeText(s.scope)}</span>
      {open && (
        <div className="dropdown" style={{ minWidth: 320, padding: 10 }} onClick={(e) => e.stopPropagation()}>
          <BranchFields s={s} />
        </div>
      )}
    </div>
  );
}
