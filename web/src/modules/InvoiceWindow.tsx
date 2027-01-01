import { useEffect, useRef, useState, type ReactNode } from "react";
import { getToken, onSessionExpired, setToken } from "../api";
import { askInvoice, watchInvoice, type InvState } from "../invwin";
import { askSession, provideSession, readPdfHash, rememberPdfBox } from "../session";
import type { InboxRow } from "./Inbox";
import { InvoiceBody, InvoiceFoot, InvoiceTabs, dialogKey, useInvoiceView } from "./InvoiceView";

type Boot =
  | { k: "wait" }
  | { k: "none" }
  | { k: "ended"; why: "logout" | "expired" }
  | { k: "state"; s: InvState };

const CLOSE = () => window.close();

function Foot({ retry }: { retry?: () => void }) {
  return <footer className="invwin-foot"><span className="spacer" />
    {retry && <button type="button" className="btn" onClick={retry}>Thử lại</button>}
    <button type="button" className="btn primary" onClick={CLOSE}>Đóng</button></footer>;
}

const Plain = ({ children, retry, tone }: { children: ReactNode; retry?: () => void; tone?: "err" | "info" }) => <>
  <div className="invwin-main">{tone ? <div className={`alert ${tone}`} role={tone === "err" ? "alert" : "status"}>{children}</div> : <div role="status">{children}</div>}</div>
  <Foot retry={retry} />
</>;

function Viewer({ row, blocked }: { row: InboxRow; blocked?: ReactNode }) {
  const v = useInvoiceView(row, blocked);
  return <>
    <InvoiceTabs v={v} />
    <div className="invwin-main"><InvoiceBody v={v} /></div>
    <footer className="invwin-foot"><InvoiceFoot v={v} onClose={CLOSE} /></footer>
  </>;
}

export function InvoiceWindow() {
  const [target, setTarget] = useState(() => readPdfHash());
  const [boot, setBoot] = useState<Boot>({ k: "wait" });
  const [turn, setTurn] = useState(0);
  const held = useRef("");
  const title = useRef<HTMLHeadingElement>(null);
  const data = target?.data ?? "", key = target?.key ?? "";

  useEffect(() => rememberPdfBox(), []);
  useEffect(() => {
    const f = () => setTarget(readPdfHash());
    window.addEventListener("hashchange", f);
    return () => window.removeEventListener("hashchange", f);
  }, []);
  useEffect(() => {
    const end = (why: "logout" | "expired") => (d?: string) => {
      if (d && d !== data) return;
      setToken(null); held.current = "";
      setBoot({ k: "ended", why });
    };
    provideSession(null, end("logout"), end("expired"));
    onSessionExpired(() => end("expired")());
    return () => { provideSession(null, null, null); onSessionExpired(() => undefined); };
  }, [data]);
  useEffect(() => {
    if (!data || !key) { setBoot({ k: "none" }); return; }
    let on = true;
    setBoot({ k: "wait" });
    const show = (s: InvState) => setBoot((p) => (p.k === "state" && JSON.stringify(p.s) === JSON.stringify(s) ? p : { k: "state", s }));
    void (async () => {
      if (!getToken() || held.current !== data) {
        setToken(null); held.current = "";
        const h = await askSession(1500, data);
        if (!on) return;
        if (!h) { setBoot({ k: "none" }); return; }
        setToken(h.token); held.current = h.data;
      }
      const s = await askInvoice(data, key);
      if (!on) return;
      if (s) show(s); else setBoot({ k: "none" });
    })();
    const off = watchInvoice(data, key, (s) => { if (on && getToken() && held.current === data) show(s); });
    return () => { on = false; off(); };
  }, [data, key, turn]);

  const row = boot.k === "state" && boot.s.kind !== "loading" ? boot.s.row : null;
  const num = row ? `${row.series}-${row.number}` : "";
  useEffect(() => { document.title = num ? `Hóa đơn ${num} · VAB` : "Hóa đơn · VAB"; }, [num]);
  useEffect(() => { title.current?.focus(); }, [key]);

  let body: ReactNode;
  if (boot.k === "wait") body = <Plain>Đang mở hóa đơn…</Plain>;
  else if (boot.k === "none") body = <Plain tone="info">Cửa sổ này không còn hóa đơn để xem: không thấy cửa sổ VAB đang đăng nhập bộ dữ liệu này, hoặc VAB đã đóng. Đóng cửa sổ này rồi mở lại từ Hóa đơn chờ nhập, bằng nút PDF.</Plain>;
  else if (boot.k === "ended") {
    body = boot.why === "logout"
      ? <Plain tone="info">Đã đăng xuất ở cửa sổ VAB nên VAB đã bỏ hóa đơn này khỏi cửa sổ. Đăng nhập lại, rồi mở lại từ Hóa đơn chờ nhập bằng nút PDF.</Plain>
      : <Plain tone="info" retry={() => setTurn((n) => n + 1)}>Phiên làm việc đã hết hạn nên VAB đã bỏ hóa đơn này khỏi cửa sổ. Đăng nhập lại ở cửa sổ VAB, rồi bấm Thử lại.</Plain>;
  } else if (boot.s.kind === "loading") body = <Plain>Đang lấy chi tiết hóa đơn từ Cổng thuế…</Plain>;
  else if (boot.s.kind === "nodetail") {
    const e = boot.s.error;
    body = <Viewer key={dialogKey(boot.s.row)} row={boot.s.row} blocked={
      <div className="invwin-stack">
        <div className="alert err" role="alert">Chưa lấy được chi tiết hóa đơn từ Cổng thuế: {e}</div>
        <div>VAB cần chi tiết hóa đơn để biết nhà cung cấp và mã tra cứu. Đăng nhập Cổng thuế ở cửa sổ VAB rồi bấm PDF lại. Bản VAB dựng chỉ có số liệu tổng của dòng danh sách.</div>
      </div>} />;
  } else body = <Viewer key={dialogKey(boot.s.row)} row={boot.s.row} />;

  return (
    <div className="invwin">
      <header className="invwin-head"><h1 ref={title} tabIndex={-1}>{num ? `Hóa đơn ${num}` : "Hóa đơn"}</h1></header>
      {body}
    </div>
  );
}
