import { useEffect, useState } from "react";
import { api, errText } from "../../api";
import { buildHash, HASH_EVENT, parseHash, replaceHash } from "../../drill";
import { useApp } from "../../store";
import { FxRevalForm } from "./Form";
import { FxRevalList } from "./List";
import { go, type FxDoc, type StateView } from "./model";
import { FxRevalView } from "./View";

function useHashParams() {
  const read = () => parseHash(location.hash).params;
  const [p, setP] = useState(read);
  useEffect(() => {
    const f = () => { if (parseHash(location.hash).tab === "fxreval") setP(read()); };
    window.addEventListener("hashchange", f);
    window.addEventListener(HASH_EVENT, f);
    return () => { window.removeEventListener("hashchange", f); window.removeEventListener(HASH_EVENT, f); };
  }, []);
  return p;
}

export function FxRevalPage() {
  const { doc, date } = useHashParams();
  if (!doc) return date ? <AtDate key={date} date={date} /> : <FxRevalList />;
  if (doc === "new") return <FxRevalForm key={`new${date ?? ""}`} doc={null} date0={date} onSaved={(d) => go({ doc: d.id })} />;
  return <DocScreen key={doc} id={doc} />;
}

function AtDate({ date }: { date: string }) {
  const [stay, setStay] = useState(false);
  useEffect(() => {
    let live = true;
    api.get<StateView>("/fx-revaluation/state", { date })
      .then((s) => { if (!live) return; if (s.doc) replaceHash(buildHash("general", "fxreval", { doc: s.doc.id })); else if (s.state === "pending" || s.state === "need_rate") replaceHash(buildHash("general", "fxreval", { doc: "new", date })); else setStay(true); })
      .catch(() => { if (live) setStay(true); });
    return () => { live = false; };
  }, [date]);
  return stay ? <FxRevalList /> : <div className="listpage muted">Đang mở phiếu.</div>;
}

function DocScreen({ id }: { id: string }) {
  const { me } = useApp();
  const [doc, setDoc] = useState<FxDoc | null>(null);
  const [err, setErr] = useState("");
  const [rev, setRev] = useState(0);
  useEffect(() => {
    let live = true;
    api.get<FxDoc>(`/fx-revaluation/docs/${id}`).then((d) => { if (live) { setDoc(d); setErr(""); } }).catch((e) => { if (live) setErr(errText(e)); });
    return () => { live = false; };
  }, [id, rev, me?.data]);
  const changed = (d: FxDoc) => { setDoc(d); setRev((r) => r + 1); };
  if (err) return <div className="listpage"><div className="alert err" role="alert">{err}</div><button type="button" className="btn" onClick={() => go()}>Về danh sách</button></div>;
  if (!doc) return <div className="listpage muted">Đang mở phiếu.</div>;
  return doc.status === "posted"
    ? <FxRevalView doc={doc} onChanged={changed} />
    : <FxRevalForm key={`${doc.id}-${doc.status}`} doc={doc} onSaved={changed} />;
}
