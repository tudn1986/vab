import { useState } from "react";
import { useEscape } from "../../a11y";
import { api, errText } from "../../api";
import { Act } from "../../components/Act";
import { askReason } from "../../components/Ask";
import { toast } from "../../components/Toast";
import { dmy, minorText, moneyZ, rateText } from "../../format";
import { useApp } from "../../store";
import { printUnitOf, usePrintHeader } from "../Books";
import {
  CLASS, HANDLING, RIGHT, STATUS, exportStatement, go, has, itemKey, modeText, netText, noRight, printStatement, signed,
  type FxDoc,
} from "./model";

export function FxRevalView({ doc, onChanged }: { doc: FxDoc; onChanged: (d: FxDoc) => void }) {
  const { me, bump, company } = useApp();
  const header = usePrintHeader();
  const [err, setErr] = useState("");
  const [busy, setBusy] = useState(false);
  useEscape(() => go());
  const chosen = doc.plan.lines.filter((l) => l.selected);
  const skipped = doc.plan.lines.filter((l) => l.selectable && !l.selected);
  const t = doc.plan.totals;
  const end = doc.reval_date;

  const unpost = async () => {
    const reason = await askReason("Bỏ ghi phiếu đánh giá lại", `Bỏ ghi phiếu ${doc.doc_no} ngày ${dmy(doc.reval_date)}: VAB đảo bút toán cùng ngày, phiếu giữ nguyên số để sửa rồi ghi lại. Đã kết chuyển lãi lỗ khoảng có ngày này thì kết chuyển lại sau đó.`, { ok: "Bỏ ghi" });
    if (!reason) return;
    setBusy(true);
    try {
      const d = await api.post<FxDoc>(`/fx-revaluation/docs/${doc.id}/unpost`, { reason });
      toast(`Đã bỏ ghi phiếu ${doc.doc_no}.`, "ok");
      bump();
      onChanged(d);
    } catch (e) { setErr(errText(e)); }
    finally { setBusy(false); }
  };

  return (
    <div className="listpage fxreval">
      <div className="panelhead fxr-head">
        <h2>Phiếu đánh giá lại {doc.doc_no}</h2>
        <span className={`badge ${doc.status}`}>{STATUS[doc.status] ?? doc.status}</span>
      </div>
      <div className="fxr-fields">
        <div><span className="muted small">Ngày đánh giá</span><div>{dmy(doc.reval_date)}</div></div>
        <div className="fxr-memo"><span className="muted small">Diễn giải</span><div>{doc.memo}</div></div>
        <div><span className="muted small">Cách ghi</span><div>{modeText(doc.plan.mode)}</div></div>
        <div><span className="muted small">Bút toán</span><div>{doc.entry_no ? `Số ${doc.entry_no}` : ""}</div></div>
      </div>
      {err && <div className="alert err" role="alert">{err}</div>}
      {doc.legacy && <div className="alert info">Lần đánh giá lập bằng bản cũ: xem bút toán và bỏ ghi; không có bảng kê chi tiết đã lưu.</div>}
      {doc.changed_after && (
        <div className="alert warn" role="status">
          Có chứng từ ghi hoặc sửa sau phiếu này làm số dư ngoại tệ đến ngày {dmy(end)} thay đổi.{" "}
          <a className="link" href={`#/reports/books?from=${end.slice(0, 4)}-01-01&to=${end}&rk=custom`}>Xem chứng từ</a>{" · "}
          <a className="link" href={`#/general/fxreval?doc=new&date=${end}`}>Lập phiếu bổ sung</a>
        </div>
      )}
      {doc.unpost_block && !doc.can_unpost && <div className="alert info">{doc.unpost_block}</div>}
      {!doc.legacy && (
        <section aria-label="Khoản đã đánh giá lại" className="panel">
          <div className="toolbar"><h3>Khoản đã đánh giá lại ({chosen.length})</h3></div>
          <div className="gridwrap">
            <table className="grid fxr-items">
              <thead><tr><th>TK</th><th>Tên và đối tượng</th><th>Nhóm</th><th className="num">Nguyên tệ</th><th className="num">Số trên sổ</th><th className="num">Tỷ giá sổ</th><th className="num">Tỷ giá mới</th><th className="num">Theo tỷ giá mới</th><th className="num">Chênh lệch</th></tr></thead>
              <tbody>
                {chosen.map((l) => (
                  <tr key={itemKey(l)}>
                    <td>{l.account_code}</td>
                    <td>{l.object_name ? `${l.object_code} - ${l.object_name}` : l.bank_name ?? l.account_name}</td>
                    <td>{CLASS[l.item_class]}{l.handling !== "adjust" && <div className="muted small">{HANDLING[l.handling]}</div>}</td>
                    <td className="num">{minorText(l.fc_net, l.minor_units)} {l.currency}</td>
                    <td className="num">{moneyZ(l.conv_before)}</td>
                    <td className="num">{rateText(l.book_rate)}</td>
                    <td className="num">{rateText(l.rate)}</td>
                    <td className="num">{moneyZ(l.conv_after)}</td>
                    <td className="num">{signed(l.diff)}</td>
                  </tr>
                ))}
              </tbody>
              <tfoot><tr><td colSpan={8}>Lãi {moneyZ(t.gain)}, lỗ {moneyZ(t.loss)}</td><td className="num">{netText(t.net)}</td></tr></tfoot>
            </table>
          </div>
        </section>
      )}
      {!!skipped.length && (
        <div className="alert info">
          Không đánh giá lại {skipped.length} khoản, lý do: {doc.skip_reason}. {skipped.map((l) => `${l.account_code} ${l.object_code ?? ""} ${l.currency} (chênh lệch ${signed(l.skipped_diff)})`).join("; ")}.
        </div>
      )}
      {!!doc.entry_lines.length && (
        <section aria-label="Bút toán" className="panel">
          <div className="toolbar"><h3>Bút toán{doc.entry_no ? ` số ${doc.entry_no}` : ""}</h3></div>
          <div className="gridwrap">
            <table className="grid">
              <thead><tr><th>TK</th><th>Đối tượng</th><th>Diễn giải</th><th className="num">Nợ</th><th className="num">Có</th></tr></thead>
              <tbody>
                {doc.entry_lines.map((l, i) => <tr key={i}><td>{l.account_code}</td><td>{l.object_code ?? ""}</td><td>{l.memo}</td><td className="num">{l.debit ? moneyZ(l.amount) : ""}</td><td className="num">{l.debit ? "" : moneyZ(l.amount)}</td></tr>)}
              </tbody>
            </table>
          </div>
        </section>
      )}
      {!!doc.history.length && (
        <section aria-label="Lịch sử" className="panel">
          <div className="toolbar"><h3>Lịch sử</h3></div>
          <ul className="fxr-history">
            {doc.history.map((h, i) => <li key={i}>{h.at.slice(0, 16).replace("T", " ")} · {h.user} · {ACTION[h.action] ?? h.action}{h.detail ? `: ${h.detail}` : ""}</li>)}
          </ul>
        </section>
      )}
      <Act note={<>Lãi <b>{moneyZ(t.gain)}</b> · Lỗ <b>{moneyZ(t.loss)}</b> · Ghi thuần <b>{netText(t.net)}</b></>}>
        <button type="button" className="btn" onClick={() => go()}>Đóng</button>
        <button type="button" className="btn danger" disabled={busy || !doc.can_unpost || !has(me, RIGHT.unpost)} title={!has(me, RIGHT.unpost) ? noRight("Bỏ ghi") : doc.unpost_block ?? undefined} onClick={() => void unpost()}>Bỏ ghi</button>
        <div className="spacer" />
        {!doc.legacy && <button type="button" className="btn" onClick={() => void exportStatement(doc).catch((e) => setErr(errText(e)))}>Xuất Excel</button>}
        {!doc.legacy && <button type="button" className="btn" disabled={!has(me, RIGHT.print)} title={has(me, RIGHT.print) ? undefined : noRight("In")} onClick={() => { if (!printStatement(doc, printUnitOf(header, company))) setErr("Trình duyệt chặn cửa sổ in. Hãy cho phép mở cửa sổ mới."); }}>In bảng kê</button>}
        <a className="btn primary" href={`#/general/closing?to=${end}`}>Tiếp: Kết chuyển lãi lỗ</a>
      </Act>
    </div>
  );
}

const ACTION: Record<string, string> = { created: "Lập phiếu", saved: "Cất", posted: "Ghi sổ", unposted: "Bỏ ghi", deleted: "Xóa" };
