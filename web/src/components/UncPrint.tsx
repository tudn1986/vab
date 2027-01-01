import { useEffect, useState } from "react";
import { api } from "../api";
import { useLoad } from "../store";
import { moneyZ } from "../format";
import type { BankAccountRow } from "../modules/Catalog";
import { printHtml, type PrintUnit } from "../print";
import { payerBank, uncHtml, type UncParty } from "../printUnc";
import { Modal } from "./Modal";

export interface UncSource { no: string; date: string; memo: string; amount: number; credit: string; payee: { code: string; name: string; address: string; tax_code: string } | null }

const KEY = (code: string) => `vab.unc.payee.${code}`;

export function UncPrintDialog({ src, unit, onClose }: { src: UncSource; unit: PrintUnit; onClose: () => void }) {
  const banks = useLoad(() => api.get<BankAccountRow[]>("/bank-accounts"), []);
  const [bankId, setBankId] = useState("");
  const saved = (() => { try { return JSON.parse(localStorage.getItem(KEY(src.payee?.code ?? "")) ?? "null") as Partial<UncParty> | null; } catch { return null; } })();
  const [payee, setPayee] = useState({ name: src.payee?.name ?? "", number: saved?.number ?? "", bank: saved?.bank ?? "", branch: saved?.branch ?? "" });
  const [memo, setMemo] = useState(src.memo);
  const [err, setErr] = useState("");
  useEffect(() => {
    if (!bankId && banks.data) setBankId(payerBank(banks.data, src.credit)?.id ?? banks.data.find((b) => b.active)?.id ?? "");
  }, [banks.data, bankId, src.credit]);
  const go = () => {
    const b = banks.data?.find((x) => x.id === bankId);
    if (!b) { setErr("Chưa có tài khoản ngân hàng của đơn vị. Thêm ở Danh mục › Tài khoản ngân hàng."); return; }
    if (!payee.name.trim()) { setErr("Nhập tên đơn vị nhận tiền."); return; }
    if (src.payee?.code) localStorage.setItem(KEY(src.payee.code), JSON.stringify({ number: payee.number, bank: payee.bank, branch: payee.branch }));
    const html = uncHtml({
      no: src.no, date: src.date, amount: src.amount, memo,
      payer: { name: b.holder || unit.name, number: b.number, bank: b.bank_name, branch: b.branch, address: unit.address, tax_code: unit.tax_code },
      payee: { ...payee, address: src.payee?.address, tax_code: src.payee?.tax_code },
    }, unit);
    if (printHtml(`UNC ${src.no}`, html)) onClose(); else setErr("Trình duyệt chặn cửa sổ in. Hãy cho phép cửa sổ bật lên với trang này rồi bấm In lại.");
  };
  return (
    <Modal guard={false} title={`In ủy nhiệm chi ${src.no}`} onClose={onClose}
      footer={<><button className="btn ghost" onClick={onClose}>Đóng</button><button className="btn primary" onClick={go}>In</button></>}>
      {err && <div className="alert err" role="alert">{err}</div>}
      {banks.error && <div className="alert err">{banks.error}</div>}
      <p>Số tiền <b>{moneyZ(src.amount)}</b> đồng, ghi Có TK {src.credit}.</p>
      <div className="form2">
        <label>Tài khoản trả</label>
        <select aria-label="Tài khoản trả" value={bankId} onChange={(e) => setBankId(e.target.value)}>
          {(banks.data ?? []).filter((b) => b.active).map((b) => <option key={b.id} value={b.id}>{b.number} - {b.bank_name} ({b.gl_account})</option>)}
        </select>
        <label>Đơn vị nhận tiền</label><input aria-label="Đơn vị nhận tiền" value={payee.name} onChange={(e) => setPayee({ ...payee, name: e.target.value })} />
        <label>Số tài khoản nhận</label><input aria-label="Số tài khoản nhận" value={payee.number} onChange={(e) => setPayee({ ...payee, number: e.target.value })} />
        <label>Ngân hàng nhận</label><input aria-label="Ngân hàng nhận" value={payee.bank} onChange={(e) => setPayee({ ...payee, bank: e.target.value })} />
        <label>Chi nhánh</label><input aria-label="Chi nhánh nhận" value={payee.branch} onChange={(e) => setPayee({ ...payee, branch: e.target.value })} />
        <label>Nội dung thanh toán</label><input aria-label="Nội dung thanh toán" value={memo} onChange={(e) => setMemo(e.target.value)} />
      </div>
      <p className="muted small">Tài khoản nhận được nhớ theo đối tượng trên máy này để lần sau khỏi gõ lại.</p>
    </Modal>
  );
}
