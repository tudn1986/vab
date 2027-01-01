import { linkKey } from "../a11y";
import { DateInput } from "./DateInput";
import { Fragment, useCallback, useEffect, useMemo, useRef, useState, type FocusEvent } from "react";
import { askFindings, findingText, uniqueFindings, type PairFinding } from "../pairs";
import { useAccWarn, waitWarn } from "../accwarn";
import { CellText } from "./CellText";
import { api, ApiError, errText } from "../api";
import { DECIMAL_HINT, dmy, fxConvert, isoToday, minorParse, minorText, money, moneyZ, rateOn, rateParse, rateText, STATUS_LABEL, uid } from "../format";
import { useApp, VOUCHER_TYPES, type VoucherTarget } from "../store";
import { useModern } from "../skin";
import { digestDiff, missIssues, NO_MARK, type Issue, type Mark } from "../formcheck";
import { accountBox, digest, isLost, lastEditor, lineOf, linesOf, LOST_TEXT, ownerHash, patchLine, reasonBox, refreshLines, sameAsSent, savedIdOf, tradeScreen, takesObject, unresolved, type Diff, type Head, type Job, type Kept, type Line } from "../voucherform";
import { CompareNote, Hint911, PendingBadge, PendingNote, pendingOf } from "./VoucherNotes";
import { docSo } from "../print";
import type { VoucherCopyOut, Currency, VoucherIn, VoucherView } from "../types";
import { Icon } from "./Icons";
import { focusDateMiss } from "../datemiss";
import { Picker, type PickItem } from "./Picker";
import { askConfirm, askReason } from "./Ask";
import { printUnitOf, usePrintHeader } from "../modules/Books";
import { printHtml, voucherHtml, type PrintUnit } from "../print";
import { UncPrintDialog, type UncSource } from "./UncPrint";
import { itemsFor, type CashItem } from "../modules/CashItems";
import { AiBacklink } from "./AiBacklink";
import { flagErrorRow, focusNewRow, useDocTitle, useEscape, useLeaveGuard } from "../a11y";
import { usePane } from "../store";
import { OpenDebts, ReconPanel, readRecon, saveRecon } from "./Recon";
import { LoadErr } from "./LoadErr";
import { MoneyInput } from "./MoneyInput";
import { toast } from "./Toast";
import { cancelledToast, cancelVoucher } from "../cancel";
import { RenumberDialog } from "./Renumber";
import { HistoryDialog } from "./History";
import { DateReasonDialog } from "./DateReason";
import { LINE_DIMS, missingDims } from "../modules/DimExtra";
import type { DimValue } from "../modules/Catalog";

const UNDO = new Set(["unpost", "return", "cancel"]);
const isPost = (a: string) => a === "post" || a === "self_post";
const ACTION_LABEL: Record<string, string> = {
  post: "Ghi sổ",
  self_post: "Ghi sổ",
  unpost: "Bỏ ghi",
  submit: "Gửi duyệt",
  approve: "Duyệt",
  return: "Trả lại",
  cancel: "Hủy chứng từ",
};

export function VoucherForm({ target }: { target: VoucherTarget }) {
  const [gen, setGen] = useState(0);
  return <VoucherBody key={gen} target={target} restart={() => setGen((n) => n + 1)} />;
}

function VoucherBody({ target, restart }: { target: VoucherTarget; restart: () => void }) {
  const app = useApp();
  const M = useModern();
  const { leafAccounts, accByCode, accById, objects, objById, openVoucher, openTrade, bump, catalogError, reloadCatalog } = app;
  const cfg = VOUCHER_TYPES[target.type] ?? VOUCHER_TYPES.PKT;

  const [view, setView] = useState<VoucherView | null>(null);
  const [renum, setRenum] = useState(false);
  const header = usePrintHeader();
  const [printErr, setPrintErr] = useState("");
  const [unc, setUnc] = useState<{ src: UncSource; unit: PrintUnit } | null>(null);
  const printUnit = (): PrintUnit => printUnitOf(header, app.company);
  const openUnc = () => {
    if (!view) return;
    const v = view.voucher;
    const bank = v.lines.filter((l) => (accById.get(l.credit_account)?.code ?? "").startsWith("112"));
    if (!bank.length) return;
    const lineObj = v.lines.map((l) => l.debit_object || l.credit_object).find(Boolean) ?? null;
    const o = objById.get(v.object_id ?? lineObj ?? "");
    setUnc({ unit: printUnit(), src: { no: v.voucher_no, date: v.voucher_date, memo: v.memo || bank[0].memo, amount: bank.reduce((a, l) => a + l.amount.amount, 0), credit: accById.get(bank[0].credit_account)?.code ?? "112",
      payee: o ? { code: o.code, name: o.name, address: o.address, tax_code: o.tax_code } : null } });
  };
  const printVoucher = () => {
    if (!view) return;
    const v = view.voucher;
    const lineObj = v.lines.map((l) => l.debit_object || l.credit_object).find(Boolean) ?? null;
    const o = objById.get(v.object_id ?? lineObj ?? "");
    const html = voucherHtml(
      { type: v.voucher_type, no: v.voucher_no, date: v.voucher_date, memo: v.memo, person: o ? { code: o.code, name: o.name, address: o.address } : null,
        lines: v.lines.map((l) => ({ debit: accById.get(l.debit_account)?.code ?? "", credit: accById.get(l.credit_account)?.code ?? "", amount: l.amount.amount, memo: l.memo })) },
      printUnitOf(header, app.company),
    );
    setPrintErr(printHtml(`${v.voucher_type} ${v.voucher_no}`, html) ? "" : "Trình duyệt chặn cửa sổ in. Hãy cho phép cửa sổ bật lên với trang này rồi bấm In lại.");
  };
  const [editing, setEditing] = useState(!target.id);
  const [postDate, setPostDate] = useState(isoToday());
  const [docDate, setDocDate] = useState(isoToday());
  const [no, setNo] = useState("");
  const [noTouched, setNoTouched] = useState(false);
  const [objId, setObjId] = useState("");
  const [memo, setMemo] = useState(target.preset?.memo ?? "");
  const blank = useCallback((): Line => ({
    k: uid(),
    memo: "",
    debit: cfg.side === "debit" ? cfg.cash! : target.preset?.debit ?? "",
    credit: cfg.side === "credit" ? cfg.cash! : target.preset?.credit ?? "",
    amount: 0,
    dObj: "",
    cObj: "",
    orig: "",
    manual: false,
    dims: {},
  }), [cfg, target.preset]);
  const [lines, setLines] = useState<Line[]>(() => [blank()]);
  const [err, setErr] = useState("");
  const [tried, setTried] = useState(0);
  const [compare, setCompare] = useState<Diff | null>(null);
  const [busy, setBusy] = useState(false);
  const [dirty, setDirty] = useState(false);
  const idem = useRef(uid());
  const [lost, setLost] = useState<Job | null>(null);
  const baseVer = useRef<number | null>(null);
  const [stale, setStale] = useState(false);
  const [recon, setRecon] = useState(readRecon);
  const [focusRow, setFocusRow] = useState(0);
  const [tradeKind, setTradeKind] = useState<"purchase" | "sale" | null>(null);

  const [foreignOn, setForeignOn] = useState(false);
  const [functional, setFunctional] = useState("VND");
  const [curs, setCurs] = useState<Currency[]>([]);
  const [cur, setCur] = useState("");
  const [rate, setRate] = useState("");
  const [rateTouched, setRateTouched] = useState(false);
  const [rateReason, setRateReason] = useState("");
  const [needReason, setNeedReason] = useState(false);
  const goTo = useRef<(() => HTMLElement | null | undefined) | null>(null);
  const [tableRate, setTableRate] = useState<string | null>(null);
  useEffect(() => {
    api.get<{ foreign_enabled: boolean; functional_currency: string }>("/company").then((c) => { setForeignOn(!!c.foreign_enabled); setFunctional(c.functional_currency || "VND"); }, () => setForeignOn(false));
    api.get<Currency[]>("/currencies").then(setCurs, () => setCurs([]));
  }, []);
  const minor = useMemo(() => new Map(curs.map((c) => [c.code, c.minor_units])), [curs]);
  const curMinor = minor.get(cur) ?? 2;
  const cat = useRef({ accById, minor });
  cat.current = { accById, minor };
  useEffect(() => {
    if (!cur) { setTableRate(null); return; }
    let live = true;
    api.get<{ date: string; rate: string }[]>("/exchange-rates", { currency: cur }).then((rs) => {
      if (!live) return;
      const r = rateOn(rs, postDate);
      setTableRate(r);
      if (editing && !rateTouched) setRate(r ? rateText(r) : "");
    }, () => live && setTableRate(null));
    return () => { live = false; };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [cur, postDate, editing]);
  const [cashDong, setCashDong] = useState(false);
  const hasCash = lines.some((l) => /^11[123]/.test(l.debit) || /^11[123]/.test(l.credit));
  const rateNum = rateParse(rate);
  const rateDiffers = !!cur && !!tableRate && !!rateNum && Number(rateNum) !== Number(tableRate);
  const amt = (l: Line): number => {
    if (!cur || l.manual || l.adv) return l.amount || 0;
    const o = minorParse(l.orig, curMinor);
    return o && rateNum ? fxConvert(o, curMinor, rateNum) : 0;
  };

  const [copySrc, setCopySrc] = useState<{ id: string; no: string; notes: string[] } | null>(null);
  const [history, setHistory] = useState(false);
  const [reversal, setReversal] = useState(false);
  const copied = useRef(false);
  useEffect(() => {
    if (target.id || !target.copyFrom || copied.current || !accById.size) return;
    copied.current = true;
    api.get<VoucherCopyOut>(`/vouchers/${target.copyFrom}/copy`).then((c) => {
      const x = c.input;
      setPostDate(x.posting_date);
      setDocDate(x.voucher_date);
      setObjId(x.object_id ?? "");
      setMemo(x.memo);
      setCur(x.currency ?? "");
      setRate("");
      setRateTouched(false);
      setLines(x.lines.map((l) => lineOf({ memo: l.memo, debit: l.debit_account, credit: l.credit_account, amount: l.amount ?? 0, dObj: l.debit_object, cObj: l.credit_object, orig: l.original != null ? { n: l.original, cur: x.currency ?? "" } : null, dims: l.dims }, cat.current.accById, cat.current.minor)));
      if (c.cash_item) { setCashItem(c.cash_item); setItemTouched(true); }
      setCopySrc({ id: c.copied_from, no: c.copied_from_no, notes: c.notes });
      setDirty(true);
    }, (e) => setErr(errText(e)));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [target.id, target.copyFrom, accById.size, curs.length]);
  function copyThis() {
    if (!view) return;
    const id = view.voucher.id;
    if (tradeKind && view.owner?.module === "trade") { openTrade({ kind: tradeKind, copyFrom: id }); return; }
    openVoucher({ type: view.voucher.voucher_type, copyFrom: id });
  }
  const copyBlock = view?.owner?.run ? `Chứng từ do ${view.owner.label} tạo: chép sẽ ghi trùng, hãy chạy lại ở màn hình ${view.owner.screen}.`
    : view?.owner && !(tradeKind && view.owner.module === "trade") ? `Chứng từ thuộc ${view.owner.label}: sao chép ở màn hình ${view.owner.screen}.` : "";

  useEffect(() => {
    if (target.id) api.get<VoucherView>(`/vouchers/${target.id}`).then(load, (e) => setErr(errText(e)));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [target.id]);
  useEffect(() => { setLines((ls) => refreshLines(ls, accById, minor)); }, [accById, minor]);

  function load(v: VoucherView) {
    const x = v.voucher;
    const owner = v.owner ?? (view?.voucher.id === x.id ? view.owner : null);
    setView({ ...v, owner });
    baseVer.current = x.version;
    if ((x.voucher_type === "PKT" && x.status === "posted") || owner?.module === "trade") {
      api.get<{ kind: "purchase" | "sale" }>(`/trade/documents/${x.id}`).then((t) => setTradeKind(t.kind), () => setTradeKind(null));
    }
    setPostDate(x.posting_date);
    setDocDate(x.voucher_date);
    setNo(x.voucher_no);
    setObjId(x.object_id ?? "");
    setMemo(x.memo);
    setCur(x.currency ?? "");
    setRate(rateText(x.exchange_rate));
    setRateTouched(!!x.currency);
    setRateReason(v.rate_reason ?? "");
    setNeedReason(false);
    setLines(linesOf(v, cat.current.accById, cat.current.minor));
    setCashDong(!!v.voucher.cash_functional);
    setDirty(false);
    setLost(null);
    setStale(false);
    setItemTouched(false);
    if (["PT", "PC", "BC", "BN"].includes(x.voucher_type)) {
      api.get<{ item: string }>(`/vouchers/${x.id}/cash-item`).then((r) => { if (!itemRef.current) setCashItem(r.item); }, () => { if (!itemRef.current) setCashItem(""); });
    }
  }

  useEffect(() => {
    if (target.id || noTouched) return;
    api.get<{ voucher_no: string }>("/vouchers/next-no", { type: target.type, date: postDate }).then((r) => setNo(r.voucher_no), () => setNo(""));
  }, [target.id, target.type, postDate, noTouched]);

  const accItems: PickItem[] = useMemo(() => leafAccounts.map((a) => ({ value: a.code, code: a.code, name: a.name })), [leafAccounts]);
  const objItems: PickItem[] = useMemo(() => objects.filter((o) => o.active).map((o) => ({
    value: o.id, code: o.code, name: o.name,
    hint: { customer: "Khách hàng", supplier: "Nhà cung cấp", employee: "Nhân viên", internal_unit: "Đơn vị nội bộ", other: "Khác" }[o.kind],
  })), [objects]);

  const obj = objById.get(objId);
  const total = lines.reduce((s, l) => s + amt(l), 0);
  const totalOrig = cur ? lines.reduce((s, l) => s + (minorParse(l.orig, curMinor) ?? 0), 0) : 0;
  const showFx = foreignOn || !!cur;
  const status = view?.voucher.status;
  const readOnly = !editing || !!lost;
  const showReason = rateDiffers || needReason || !!rateReason;
  const isCash = ["PT", "PC", "BC", "BN"].includes(target.type);
  const [cashItems, setCashItems] = useState<CashItem[]>([]);
  const [cashItem, setCashItem] = useState("");
  const [itemTouched, setItemTouched] = useState(false);
  const itemRef = useRef(false);
  itemRef.current = itemTouched;
  useEffect(() => {
    if (isCash) api.get<CashItem[]>("/cash-items").then(setCashItems, () => setCashItems([]));
  }, [isCash]);

  const [gridTab, setGridTab] = useState<"post" | "dims">("post");
  const [dimVals, setDimVals] = useState<DimValue[]>([]);
  useEffect(() => { api.get<DimValue[]>("/dimensions").then(setDimVals, () => setDimVals([])); }, []);
  const dimById = useMemo(() => new Map(dimVals.map((d) => [d.id, d])), [dimVals]);
  const dimItems = (kind: string, cur?: string): PickItem[] => dimVals.filter((d) => d.kind === kind && (d.active || d.id === cur)).map((d) => ({ value: d.id, code: d.code, name: d.name }));
  const needDims = (l: Line) => missingDims(l.dims, accByCode.get(l.debit)?.dim_required, accByCode.get(l.credit)?.dim_required);

  const setLine = (k: string, p: Partial<Line>) => { setLines((ls) => ls.map((l) => (l.k === k ? patchLine(l, p) : l))); setDirty(true); };
  const addLine = () => {
    const l: Line = { ...blank(), memo: memo, auto: memo };
    setLines((ls) => [...ls, l]);
    setDirty(true);
    setGridTab("post");
    focusNewRow(l.k, (tr) => { const [d, c] = Array.from(tr.querySelectorAll<HTMLInputElement>(".picker input")); return l.debit && !l.credit ? c : d; });
  };

  const aw = useAccWarn();
  const base = blank();
  const headObj = objItems.find((o) => o.value === objId)?.code ?? "";
  const usedLines = lines.filter((l) => l.amount || l.orig || l.debit !== base.debit || l.credit !== base.credit || (l.memo && l.memo !== l.auto) || l.dObj || l.cObj || Object.values(l.dims).some(Boolean));
  const gridNo = (n: number) => { const l = usedLines[n - 1]; return l ? lines.indexOf(l) + 1 : n; };
  const pairBody = { doc_type: "voucher", voucher_type: target.type, lines: usedLines.map((l) => ({ debit: l.debit, credit: l.credit, amount: amt(l) })) };
  const pairKey = editing && usedLines.some((l) => amt(l) && (l.debit || l.credit)) ? JSON.stringify(pairBody) : "";
  const setFound = aw.setFound;
  useEffect(() => {
    if (!pairKey) { setFound([]); return; }
    let live = true;
    const t = setTimeout(() => { api.ask<PairFinding[]>("/account-pairs/check", JSON.parse(pairKey)).then((r) => { if (live) setFound(Array.isArray(r) ? r : []); }, () => { if (live) setFound([]); }); }, 500);
    return () => { live = false; clearTimeout(t); };
  }, [pairKey, setFound]);
  const accWarn = (l: Line, side: "debit" | "credit"): string => {
    const n = usedLines.indexOf(l) + 1, code = l[side];
    if (!n || !(amt(l) || l.orig || l.memo.trim()) || (code && !accByCode.get(code))) return "";
    const own = !code ? aw.cell({ line: n, fields: [side], code: "", side, what: side === "debit" ? "TK Nợ" : "TK Có" }) : "";
    if (own) return own;
    const pair = uniqueFindings(aw.found.filter((f) => !f.field && f.mode !== "allow" && f.debit === l.debit && f.credit === l.credit)).map(findingText).join(" ");
    return pair || aw.cell({ line: n, fields: [side], code: "" }) || (view ? waitWarn(aw.modes, code) : "");
  };
  const warned = editing && lines.some((l) => accWarn(l, "debit") || accWarn(l, "credit"));

  function check(): Issue[] {
    const bad = missIssues();
    if (!usedLines.length) bad.push({ msg: "Chứng từ cần ít nhất một dòng hạch toán.", name: "chưa có dòng hạch toán nào", tab: "post" });
    for (const [i, l] of usedLines.entries()) {
      const n = gridNo(i + 1), at = (c: string, msg: string, tab = "post") => bad.push({ msg: `Dòng ${n}: ${msg}`, k: l.k, n, c, tab });
      const gone = unresolved(l);
      if (gone) at(gone, accById.size ? "tài khoản đã lưu không còn trong danh mục, chọn lại tài khoản." : "danh mục tài khoản chưa tải xong, chờ một chút rồi cất lại.");
      if (aw.mustPick && (!l.debit || !l.credit)) at(l.debit ? "credit" : "debit", "chưa chọn đủ TK Nợ và TK Có.");
      if ((l.debit && !accByCode.get(l.debit)) || (l.credit && !accByCode.get(l.credit))) at(l.debit && !accByCode.get(l.debit) ? "debit" : "credit", "tài khoản không có trong hệ thống tài khoản.");
      if (cur) {
        if (!((minorParse(l.orig, curMinor) ?? 0) > 0)) at("orig", "số nguyên tệ phải lớn hơn 0.");
      } else if (!(l.amount > 0)) at("amount", "số tiền phải lớn hơn 0.");
      const miss = needDims(l);
      if (miss.length) at(miss[0], `tài khoản ${l.debit}/${l.credit} cần chọn ${miss.map((k) => LINE_DIMS.find((d) => d[0] === k)?.[1].toLowerCase()).join(", ")} (tab Thống kê).`, "dims");
    }
    if (cur && !rateNum && !tableRate) bad.push({ f: "rate", msg: `Chưa có tỷ giá ${cur} cho ngày ${dmy(postDate)}. Nhập tỷ giá hoặc thêm vào danh mục tỷ giá.` });
    if ((rateDiffers || (cur && needReason)) && !rateReason.trim()) bad.push({ f: "rateReason", msg: "Tỷ giá khác tỷ giá trong danh mục: ghi lý do tỷ giá." });
    return bad;
  }

  function build(): VoucherIn | string {
    const bad = check()[0];
    if (bad) {
      if ((bad.el || bad.tab === "dims") && (bad.tab === "post" || bad.tab === "dims")) setGridTab(bad.tab);
      return bad.msg;
    }
    return {
      voucher_type: target.type,
      voucher_no: noTouched ? no.trim() || null : view ? view.voucher.voucher_no : null,
      voucher_date: docDate,
      posting_date: postDate,
      memo: memo.trim(),
      object_id: objId || null,
      version: view ? baseVer.current : null,
      currency: cur || null,
      exchange_rate: cur ? rateNum || null : null,
      rate_reason: cur ? rateReason.trim() : "",
      ...(cur && hasCash && cashDong ? { cash_functional: true } : {}),
      ...(isCash && itemTouched ? { cash_item: cashItem } : {}),
      lines: usedLines.map((l) => {
        return {
          debit_code: l.debit || null,
          credit_code: l.credit || null,
          debit_object: takesObject(accByCode.get(l.debit)) ? l.dObj || objId || null : null,
          credit_object: takesObject(accByCode.get(l.credit)) ? l.cObj || objId || null : null,
          amount: cur ? (l.manual && l.amount > 0 ? l.amount : null) : l.amount,
          original: cur ? minorParse(l.orig, curMinor) : null,
          memo: (l.memo || memo).trim(),
          dims: Object.fromEntries(LINE_DIMS.map(([k]) => [k, l.dims[k] || null])),
        };
      }),
    };
  }

  async function save(post: boolean) {
    if (lost) return recheck();
    const b = build();
    if (typeof b === "string") {
      if (M) { setErr(""); setTried((n) => n + 1); } else { setErr(b); focusDateMiss(); }
      return;
    }
    setTried(0);
    setBusy(true);
    setErr("");
    try {
      if (post) {
        const found = await api.ask<PairFinding[]>("/account-pairs/check", pairBody).catch(() => []);
        if (Array.isArray(found) && !(await askFindings(found))) return;
      }
      const copyQ = copySrc && !view ? `?copied_from=${encodeURIComponent(copySrc.id)}` : "";
      await run(view ? { kind: "update", id: view.voucher.id, version: baseVer.current ?? view.voucher.version, body: b, post, step: "put", actions: view.allowed_actions }
        : { kind: "create", path: (post ? "/vouchers/save-and-post" : "/vouchers") + copyQ, body: b, key: idem.current });
    } finally {
      setBusy(false);
    }
  }
  const withReason = (v: VoucherView, reason?: string): VoucherView => ({ ...v, rate_reason: v.rate_reason || reason || "" });
  async function run(job: Job) {
    setBusy(true);
    setErr("");
    try {
      if (job.kind === "create") return done(withReason(await api.post<VoucherView>(job.path, job.body, job.key), job.body.rate_reason));
      let v: VoucherView | null = null;
      if (job.step === "put") {
        v = await api.put<VoucherView>(`/vouchers/${job.id}`, job.body);
        if (job.post) { job = { ...job, step: "act", version: v.voucher.version, actions: v.allowed_actions }; load(v); setNoTouched(false); }
      }
      if (job.post) v = await api.post<VoucherView>(`/vouchers/${job.id}/actions/${job.actions.includes("self_post") ? "self_post" : "post"}`);
      if (v) done(withReason(v, job.body.rate_reason));
    } catch (e) {
      await failed(e, job);
    } finally {
      setBusy(false);
    }
  }
  function done(v: VoucherView) {
    setCopySrc(null);
    setCompare(null);
    load(v);
    setEditing(false);
    setNoTouched(false);
    setErr("");
    bump();
    toast(`${cfg.name} ${v.voucher.voucher_no}: ${STATUS_LABEL[v.voucher.status] ?? v.voucher.status}`);
  }
  async function failed(e: unknown, job: Job) {
    if (isLost(e)) { setLost(job); setErr(LOST_TEXT); return; }
    setLost(null);
    const msg = errText(e), code = e instanceof ApiError ? e.code : "";
    if (job.kind === "update" && job.step === "act") { bump(); setErr(`Đã cất nháp ${job.body.voucher_no ?? ""}, chưa ghi sổ: ${msg}`); return; }
    if (code === "idempotency_mismatch") {
      const id = savedIdOf(e as ApiError);
      if (id) { await openLatest(id, "Yêu cầu này đã gửi trước đó với nội dung khác. Form đang hiện chứng từ đã có trên máy chủ, chỗ khác nhau nêu ở đầu form."); return; }
    }
    if (code === "version_conflict" && view) {
      setStale(true);
      setErr(`Chứng từ đã được ${await lastEditor(view.voucher.id)}, sau khi bạn mở ra. Phần bạn đang nhập còn nguyên, chưa cất. Tải lại bản mới nhất để thấy chỗ khác nhau rồi sửa tiếp.`);
      return;
    }
    if (code === "fx_rate_reason_required") { setNeedReason(true); goTo.current = reasonBox; }
    const gap = code === "account_missing" ? (e as ApiError).details?.lines as { line: number; side: "debit" | "credit" }[] | undefined : undefined;
    const row = gap?.[0] && usedLines[gap[0].line - 1];
    if (row) { setGridTab("post"); goTo.current = () => accountBox(row.k, gap![0].side); }
    setErr(msg.replace(/([Dd])òng (\d+)/g, (_, d: string, n: string) => `${d}òng ${gridNo(Number(n))}`));
  }
  async function recheck() {
    if (!lost) return;
    if (lost.kind === "create") return run(lost);
    setBusy(true);
    try {
      const v = await api.get<VoucherView>(`/vouchers/${lost.id}`);
      const { status: st, version } = v.voucher;
      if (version === lost.version && st === "draft") return await run(lost);
      if (lost.step === "put" && !sameAsSent(v, lost.body, accById)) return await failed(new ApiError(409, "version_conflict", ""), lost);
      if (lost.post && st === "draft") return await run({ ...lost, step: "act", version, actions: v.allowed_actions });
      done(v);
    } catch (e) {
      await failed(e, lost);
    } finally {
      setBusy(false);
    }
  }

  async function act(a: string) {
    if (!view) return;
    if (a === "cancel") {
      const no = view.voucher.voucher_no;
      setErr("");
      try {
        const v = await cancelVoucher(view.voucher.id, no);
        if (!v) return;
        setBusy(true);
        bump();
        toast(cancelledToast(no));
        openVoucher(null);
      } catch (e) {
        setErr(errText(e));
      } finally {
        setBusy(false);
      }
      return;
    }
    let reason = "";
    if (a === "unpost") {
      const r = await askReason("Bỏ ghi", `Bỏ ghi chứng từ ${view.voucher.voucher_no}: chứng từ ra khỏi sổ, báo cáo, ở lại danh sách để sửa và ghi lại, giữ số. Nhập lý do:`, { ok: "Bỏ ghi" });
      if (r === null) return;
      reason = r;
    }
    setBusy(true);
    setErr("");
    try {
      const v = await api.post<VoucherView>(`/vouchers/${view.voucher.id}/actions/${a}`, reason ? { reason } : undefined);
      load(withReason(v, view.rate_reason));
      bump();
      toast(`${cfg.name} ${v.voucher.voucher_no}: ${STATUS_LABEL[v.voucher.status] ?? v.voucher.status}`);
    } catch (e) {
      setErr(errText(e));
    } finally {
      setBusy(false);
    }
  }

  async function remove() {
    if (!view || !(await askConfirm("Xóa chứng từ", `Xóa chứng từ ${view.voucher.voucher_no}?`, { ok: "Xóa", danger: true }))) return;
    try {
      await api.del(`/vouchers/${view.voucher.id}`);
      bump();
      toast(`Đã xóa ${cfg.name.toLowerCase()} ${view.voucher.voucher_no}.`);
      openVoucher(null);
    } catch (e) {
      setErr(errText(e));
    }
  }

  const close = async () => {
    if (M) {
      await M.leaveForm({ what: whatName, dirty: editing && dirty, leave: () => openVoucher(null), saveDraft: draftable.current ? saveDraft : undefined });
      return;
    }
    if (editing && dirty && !(await askConfirm("Đóng chứng từ", view ? "Phần vừa sửa chưa được cất. Bỏ phần sửa và quay về xem chứng từ?" : "Dữ liệu chưa được cất. Vẫn đóng?", { ok: view ? "Bỏ thay đổi" : "Đóng, bỏ thay đổi", danger: true }))) return;
    if (editing && dirty && view) { stopEdit(view); return; }
    openVoucher(null);
  };
  const stopEdit = (v: VoucherView) => { load(v); setEditing(false); setNoTouched(false); setErr(""); setTried(0); setCompare(null); };

  const whatName = view ? `${cfg.name} ${view.voucher.voucher_no}` : `${cfg.name} mới`;
  const isTop = useEscape(() => { void close(); });
  useLeaveGuard(editing && dirty);
  const saveRef = useRef(save);
  saveRef.current = save;
  useEffect(() => { flagErrorRow(err); goTo.current?.()?.focus(); goTo.current = null; }, [err]);
  const { setGuard, company: coName } = useApp();
  const unsavedRef = useRef(false);
  unsavedRef.current = editing && dirty;
  const draftable = useRef(true);
  draftable.current = !view || view.voucher.status === "draft";
  const saveDraft = async () => {
    if (!draftable.current) return false;
    await saveRef.current(false);
    await new Promise((r) => setTimeout(r, 0));
    return !unsavedRef.current;
  };
  useEffect(() => setGuard("voucher", () => unsavedRef.current, saveDraft), [setGuard]); // eslint-disable-line react-hooks/exhaustive-deps
  const pane = usePane();
  useEffect(() => { pane?.setDirty(editing && dirty); }, [pane, editing, dirty]);
  const vid = view?.voucher.id, vno = view?.voucher.voucher_no;
  useEffect(() => { if (vid) pane?.identify(vid, `${vno} · ${cfg.name}`); }, [pane, vid, vno, cfg.name]);
  const draftKey = pane?.key ? `vab.draft.${pane.key}` : "";
  const prevDraftKey = useRef("");
  const [recovered, setRecovered] = useState<Kept | null>(() => {
    if (!draftKey) return null;
    try { const k = JSON.parse(sessionStorage.getItem(draftKey) || "null") as Kept | null; return k && k.type === target.type && Array.isArray(k.lines) ? k : null; } catch { return null; }
  });
  useEffect(() => {
    if (prevDraftKey.current && prevDraftKey.current !== draftKey) { try { sessionStorage.removeItem(prevDraftKey.current); } catch {  } }
    prevDraftKey.current = draftKey;
    if (!draftKey || recovered) return;
    if (!(editing && dirty)) { try { sessionStorage.removeItem(draftKey); } catch {  } return; }
    const t = setTimeout(() => {
      try { sessionStorage.setItem(draftKey, JSON.stringify({ type: target.type, at: new Date().toISOString(), postDate, docDate, memo, objId, no, noTouched, lines, version: baseVer.current, idem: idem.current, cur, rate, rateTouched, rateReason, cashItem, itemTouched, copySrc } satisfies Kept)); } catch {  }
    }, 600);
    return () => clearTimeout(t);
  }, [draftKey, recovered, editing, dirty, postDate, docDate, memo, objId, no, noTouched, lines, target.type, cur, rate, rateTouched, rateReason, cashItem, itemTouched, copySrc]);
  useEffect(() => () => { if (prevDraftKey.current) { try { sessionStorage.removeItem(prevDraftKey.current); } catch {  } } }, []);
  const applyRecovered = () => {
    if (!recovered) return;
    setEditing(true);
    setPostDate(recovered.postDate);
    setDocDate(recovered.docDate);
    setMemo(recovered.memo);
    setObjId(recovered.objId);
    setNo(recovered.no);
    setNoTouched(recovered.noTouched);
    setLines(refreshLines(recovered.lines, accById, minor));
    setCur(recovered.cur ?? "");
    setRate(recovered.rate ?? "");
    setRateTouched(!!recovered.rateTouched);
    setRateReason(recovered.rateReason ?? "");
    if (recovered.itemTouched || !view) { setCashItem(recovered.cashItem ?? ""); setItemTouched(!!recovered.itemTouched); itemRef.current = !!recovered.itemTouched; }
    if (recovered.copySrc) setCopySrc(recovered.copySrc);
    if (recovered.version != null && view) baseVer.current = recovered.version;
    if (recovered.idem) idem.current = recovered.idem;
    setDirty(true);
    setRecovered(null);
  };
  const digestOf = (h: Head, ls: Line[]) => digest(h, ls, { reason: cfg.reason, functional, objById, dimById });
  const openLatest = (id: string, note: string) => api.get<VoucherView>(`/vouchers/${id}`).then((v) => {
    const x = v.voucher, own = (code: string, o: string) => (takesObject(accByCode.get(code)) ? o || objId : "");
    setCompare(digestDiff(digestOf({ postDate, docDate, objId, memo, cur, rate }, usedLines.map((l) => ({ ...l, amount: amt(l), memo: l.memo || memo, dObj: own(l.debit, l.dObj), cObj: own(l.credit, l.cObj) }))),
      digestOf({ postDate: x.posting_date, docDate: x.voucher_date, objId: x.object_id ?? "", memo: x.memo, cur: x.currency ?? "", rate: rateText(x.exchange_rate) }, linesOf(v, accById, minor))));
    setEditing(x.status === "draft" && !v.owner);
    setTried(0);
    setNoTouched(false);
    load(v);
    setErr(note);
  }, (e) => setErr(errText(e)));
  const reloadLatest = () => { const id = view?.voucher.id ?? target.id; if (id) void openLatest(id, ""); };
  useDocTitle(`${no || "Chứng từ mới"} · ${cfg.name} · ${coName}`);

  useEffect(() => {
    const k = (e: KeyboardEvent) => {
      if (!isTop()) return;
      if (editing && e.ctrlKey && (e.key.toLowerCase() === "s" || e.key === "Enter")) { e.preventDefault(); const post = e.key === "Enter"; (document.activeElement as HTMLElement | null)?.blur?.(); setTimeout(() => void saveRef.current(post), 0); }
      else if (e.ctrlKey && !e.shiftKey && e.key.toLowerCase() === "s") e.preventDefault();
      else if (!readOnly && e.ctrlKey && e.key === "Insert") { e.preventDefault(); addLine(); }
    };
    window.addEventListener("keydown", k);
    return () => window.removeEventListener("keydown", k);
  });

  const actions = (view?.allowed_actions ?? []).filter((a) => ACTION_LABEL[a] && !(a === "post" && view?.allowed_actions.includes("self_post")) && !(tradeKind && (a === "cancel" || a === "unpost")) && !(view?.owner && a !== "return"));
  const owner = status === "cancelled" ? null : view?.owner;
  const canEdit = status === "draft" && !owner;
  const ownerAt = owner && owner.module !== "trade" ? ownerHash(owner, lines) : null;
  const ownerBtn = owner?.module === "trade" ? tradeKind && <button type="button" className="btn primary" onClick={() => openTrade({ kind: tradeKind, id: view!.voucher.id })}>Mở ở {tradeScreen(tradeKind)}</button>
    : ownerAt && <a className="btn primary" href={ownerAt}>Mở ở {owner!.screen}</a>;
  const pending = pendingOf(view);

  const dialogs = (
    <>
      {history && view && <HistoryDialog id={view.voucher.id} no={view.cancel?.cancelled_no || view.voucher.voucher_no} onClose={() => setHistory(false)} />}
      {reversal && view && (
        <DateReasonDialog title={`Lập chứng từ đảo cho ${view.voucher.voucher_no}`} ok="Lập và ghi sổ" withReason
          intro={<>Chỉ dùng khi kỳ của chứng từ này đã khóa. VAB lập một chứng từ nghiệp vụ khác mới, Nợ/Có ngược lại, ở ngày bạn chọn (kỳ phải đang mở). Chứng từ {view.voucher.voucher_no} giữ nguyên và vẫn trên báo cáo kỳ cũ. Hóa đơn, thuế không chép sang: bảng kê kỳ cũ sửa bằng tờ khai bổ sung.</>}
          onClose={() => setReversal(false)}
          onOk={async (date, reason) => {
            const r = await api.post<VoucherView>(`/vouchers/${view.voucher.id}/reversal`, { date, reason });
            setReversal(false);
            bump();
            toast(`Đã lập và ghi sổ chứng từ đảo ${r.voucher.voucher_no}.`);
            openVoucher({ type: r.voucher.voucher_type, id: r.voucher.id });
          }} />
      )}
      {renum && view && (
        <RenumberDialog id={view.voucher.id} current={view.voucher.voucher_no} version={view.voucher.version} posted={view.voucher.status === "posted"}
          onClose={() => setRenum(false)}
          onDone={(v) => { const old = view.voucher.voucher_no; setRenum(false); load(withReason(v, view.rate_reason)); bump(); toast(`Đã đổi số chứng từ ${old} thành ${v.voucher.voucher_no}.`); }} />
      )}
    </>
  );
  const tools = (
    <>
      {view && !editing && <button className="btn small" disabled={!!copyBlock} title={copyBlock || "Mở form mới điền sẵn nội dung chứng từ này, ngày hôm nay; chưa lưu gì"} onClick={copyThis}>Sao chép</button>}
      {view && <button className="btn small" title="Lập, sửa, ghi sổ, bỏ ghi, đổi số, hủy của chứng từ này" onClick={() => setHistory(true)}>Lịch sử</button>}
      {view && view.voucher.status === "posted" && !view.owner && !view.reversal_of && !view.reversed_in && !editing && <button className="btn small" title="Chỉ khi kỳ của chứng từ đã khóa: lập chứng từ mới ở kỳ đang mở, Nợ/Có ngược lại; chứng từ này giữ nguyên" onClick={() => setReversal(true)}>Chứng từ đảo</button>}
      {view?.allowed_actions.includes("renumber") && <button className="btn small" title="Đổi số chứng từ đã ghi sổ (cần lý do; kỳ phải còn mở)" onClick={() => setRenum(true)}>Sửa số</button>}
    </>
  );
  const badge = status && <><span className={"badge " + (view?.unposted ? "unposted" : status)}>{view?.unposted ? "Bỏ ghi" : STATUS_LABEL[status]}</span>{pending && status !== "cancelled" && <PendingBadge detail={pending} />}</>;
  const notices = (
    <>
          {!M && compare && <CompareNote rows={compare} close={() => setCompare(null)} />}
          {pending && status !== "cancelled" && <PendingNote detail={pending} />}
          {editing && lines.some((l) => /^911/.test(l.debit) || /^911/.test(l.credit)) && <Hint911 />}
          <LoadErr what="danh mục tài khoản, đối tượng" error={catalogError} onRetry={() => void reloadCatalog()} />
          {copySrc && <div className="alert info">Sao chép từ <button type="button" className="linkbtn" onClick={() => openVoucher({ type: target.type, id: copySrc.id })}>{copySrc.no}</button>. Chưa lưu: bấm Cất mới có chứng từ và số mới.</div>}
          {copySrc?.notes.map((n) => <div key={n} className="alert warn">{n}</div>)}
          {view?.reversal_of && <div className="alert info">Chứng từ đảo của <button type="button" className="linkbtn" onClick={() => openVoucher({ type: view.reversal_of!.voucher_type, id: view.reversal_of!.id })}>{view.reversal_of.voucher_no}</button> (ngày {dmy(view.reversal_of.posting_date)}, kỳ đã khóa). Muốn gỡ chứng từ đảo thì hủy chính nó.</div>}
          {view?.reversed_in && <div className="alert warn">Đã đảo bằng chứng từ <button type="button" className="linkbtn" onClick={() => openVoucher({ type: view.reversed_in!.voucher_type, id: view.reversed_in!.id })}>{view.reversed_in.voucher_no}</button> ngày {dmy(view.reversed_in.posting_date)}. Chứng từ này vẫn trên báo cáo kỳ cũ.</div>}
          {view?.cancel && <div className="alert err cancelband"><b>ĐÃ HỦY</b> lúc {new Date(view.cancel.cancelled_at).toLocaleString("vi-VN")} bởi {view.cancel.cancelled_by}. Số cũ {view.cancel.cancelled_no}. Lý do: {view.cancel.reason}</div>}
          {view?.owner && status !== "cancelled" && <div className="alert info">Chứng từ do phân hệ lập ({view.owner.label}): sửa, ghi sổ, bỏ ghi, hủy ở màn hình {view.owner.screen}.</div>}
          {recovered && (!target.id || view) && (
            <div className="alert warn">
              Có phần nhập chưa cất lúc {new Date(recovered.at).toLocaleTimeString("vi-VN", { hour: "2-digit", minute: "2-digit" })} (trước khi tải lại trang).{" "}
              <button type="button" className="btn small" onClick={applyRecovered}>Khôi phục</button>{" "}
              <button type="button" className="btn small ghost" onClick={() => { setRecovered(null); try { sessionStorage.removeItem(draftKey); } catch {  } }}>Bỏ</button>
            </div>
          )}
          {target.id && <AiBacklink voucherId={target.id} />}
          {tradeKind && view && (
            <div className="alert warn">
              Chứng từ này lập từ phân hệ {tradeKind === "purchase" ? "Mua hàng" : "Bán hàng"}. Muốn sửa, ghi sổ, bỏ ghi hoặc hủy, mở{" "}
              <a className="link" role="button" tabIndex={0} onKeyDown={linkKey} onClick={() => { openVoucher(null); openTrade({ kind: tradeKind, id: view.voucher.id }); }}>chứng từ {tradeKind === "purchase" ? "mua hàng" : "bán hàng"}</a>: phiếu kho và hóa đơn đi cùng.
            </div>
          )}
          {view?.warnings?.map((w, i) => <div key={i} className="alert warn">{w.message_vi ?? w.message ?? JSON.stringify(w)}</div>)}
          {unc && <UncPrintDialog src={unc.src} unit={unc.unit} onClose={() => setUnc(null)} />}
    </>
  );
  const ctl = {
    docDate: <DateInput value={docDate} readOnly={readOnly} onChange={(e) => { setDocDate(e.target.value); setDirty(true); }} />,
    no: <input id="vf-no" value={no} maxLength={20} readOnly={readOnly} title={readOnly ? (view?.allowed_actions.includes("renumber") ? "Bấm Sửa số ở đầu chứng từ để đổi số" : undefined) : "Gõ đè để đặt số tay; để nguyên là số kế tiếp theo quy tắc đánh số"} onChange={(e) => { setNo(e.target.value); setNoTouched(true); setDirty(true); }} />,
    cur: (<select aria-label="Loại tiền" value={cur} disabled={readOnly} onChange={(e) => { setCur(e.target.value); setRateTouched(false); setRateReason(""); setNeedReason(false); setDirty(true); }}>
                      <option value="">{functional}</option>
                      {curs.filter((c) => c.active && c.code !== functional).map((c) => <option key={c.code} value={c.code}>{c.code}</option>)}
                    </select>),
    rate: <input aria-label="Tỷ giá" className="num" title={DECIMAL_HINT} value={rate} readOnly={readOnly} onBlur={() => { if (!readOnly && Number(rateNum)) setRate(rateText(rateNum)); }} placeholder={tableRate ? rateText(tableRate) : "Chưa có trong danh mục"} onChange={(e) => { setRate(e.target.value); setRateTouched(true); setDirty(true); }} />,
    fxDong: <label className="radio"><input type="checkbox" checked={cashDong} disabled={readOnly} onChange={(e) => { setCashDong(e.target.checked); setDirty(true); }} /> Thu, trả bằng tiền đồng</label>,
    rateReason: <input aria-label="Lý do tỷ giá" value={rateReason} readOnly={readOnly} placeholder={tableRate ? `Danh mục: ${rateText(tableRate)}` : ""} onChange={(e) => { setRateReason(e.target.value); setDirty(true); }} />,
    postDate: <DateInput value={postDate} readOnly={readOnly} onChange={(e) => { setPostDate(e.target.value); if (docDate === postDate) setDocDate(e.target.value); setDirty(true); }} />,
    obj: (readOnly ? <input readOnly aria-label="Mã đối tượng" value={obj?.code ?? ""} className="u-w-170" />
                  : <Picker items={objItems} value={objId} onChange={(v) => { setObjId(v); setDirty(true); }} placeholder="Mã đối tượng" label="Đối tượng" width={170} autoFocus />),
    objName: <input className="grow" readOnly value={obj?.name ?? ""} placeholder="Tên đối tượng" tabIndex={-1} />,
    address: <input className="grow" readOnly aria-label="Địa chỉ" title={obj?.address ?? ""} value={obj?.address ?? ""} tabIndex={-1} />,
    tax: <input className="taxcode" readOnly aria-label="Mã số thuế" value={obj?.tax_code ?? ""} tabIndex={-1} />,
    memo: <input className="grow" value={memo} readOnly={readOnly} onChange={(e) => { setMemo(e.target.value); setDirty(true); }} placeholder={target.type === "PT" ? "Ví dụ: Thu tiền hàng" : target.type === "PC" ? "Ví dụ: Chi trả tiền mua hàng" : ""} />,
    item: (<select aria-label="Mục thu chi" className="grow" value={cashItem} disabled={readOnly} onChange={(e) => { setCashItem(e.target.value); setItemTouched(true); setDirty(true); }}>
                    <option value="">Không gắn mục (B03 theo tài khoản đối ứng)</option>
                    {itemsFor(target.type, cashItems, cashItem).map((i) => <option key={i.code} value={i.code}>{i.code} - {i.name}</option>)}
                  </select>),
  };
  const panes = (m: Mark) => (
    <>
            <div className="gridwrap vgrid" data-tab="dims" style={gridTab === "dims" ? undefined : { display: "none" }}>
              <table className="grid edit">
                <thead>
                  <tr>
                    <th className="center u-w-36">#</th>
                    <th>Diễn giải</th>
                    <th className="u-w-80">TK Nợ</th>
                    <th className="u-w-80">TK Có</th>
                    <th className="u-w-130 u-ta-right">Số tiền</th>
                    {LINE_DIMS.map(([k, label]) => <th key={k} className="u-w-140">{label}</th>)}
                  </tr>
                </thead>
                <tbody>
                  {lines.map((l, i) => {
                    const miss = needDims(l);
                    return (
                      <Fragment key={l.k}><tr data-k={l.k}>
                        <td {...m.td(l.k, "#", "center muted")}>{i + 1}</td>
                        <td><CellText>{l.memo || memo}</CellText></td>
                        <td>{l.debit}</td>
                        <td>{l.credit}</td>
                        <td className="u-ta-right">{money(amt(l))}</td>
                        {LINE_DIMS.map(([k, dl]) => (
                          <td key={k} {...m.td(l.k, k)} title={dimById.get(l.dims[k] ?? "")?.name}>
                            {readOnly ? dimById.get(l.dims[k] ?? "")?.code ?? "" : (
                              <Picker label={`Dòng ${i + 1}, ${dl}`} items={dimItems(k, l.dims[k])} value={l.dims[k] ?? ""} placeholder={miss.includes(k) ? "Bắt buộc" : ""} invalid={miss.includes(k)}
                                onChange={(v) => setLine(l.k, { dims: { ...l.dims, [k]: v } })} />
                            )}
                          </td>
                        ))}
                      </tr>{m.under(l.k, 5 + LINE_DIMS.length)}</Fragment>
                    );
                  })}
                </tbody>
              </table>
            </div>
          <div className="gridwrap vgrid" data-tab="post" style={gridTab === "dims" ? { display: "none" } : undefined}>
            <table className="grid edit">
              <thead>
                <tr>
                  <th className="center u-w-36">#</th>
                  <th>Diễn giải</th>
                  <th className="u-w-130">TK Nợ</th>
                  <th className="u-w-130">TK Có</th>
                  {cur && <th className="u-w-140 u-ta-right">Số tiền ({cur})</th>}
                  <th className="u-w-160 u-ta-right">{cur ? `Quy đổi (${functional})` : "Số tiền"}</th>
                  <th className="u-w-150">Đối tượng Nợ</th>
                  <th className="u-w-150">Đối tượng Có</th>
                  <th className="u-w-36" />
                </tr>
              </thead>
              <tbody>
                {lines.map((l, i) => {
                  const needD = takesObject(accByCode.get(l.debit));
                  const needC = takesObject(accByCode.get(l.credit));
                  return (
                    <Fragment key={l.k}><tr data-k={l.k}>
                      <td {...m.td(l.k, "#", "center muted")}>{i + 1}</td>
                      <td>{readOnly ? <CellText>{l.memo}</CellText> : <input value={l.memo} placeholder={memo} onChange={(e) => setLine(l.k, { memo: e.target.value })} />}</td>
                      <td {...m.td(l.k, "debit")} title={accByCode.get(l.debit)?.name}>{readOnly ? <span className={waitWarn(aw.modes, l.debit) ? "warnacc" : ""} title={waitWarn(aw.modes, l.debit) || undefined}>{l.debit}</span> : <Picker label={`Dòng ${i + 1}, TK Nợ`} items={accItems} value={l.debit} placeholder={amt(l) || l.memo.trim() ? aw.blankHint("debit") : ""} warn={accWarn(l, "debit")} onChange={(v) => setLine(l.k, { debit: v })} invalid={!!l.debit && !accByCode.get(l.debit)} />}</td>
                      <td {...m.td(l.k, "credit")} title={accByCode.get(l.credit)?.name}>{readOnly ? <span className={waitWarn(aw.modes, l.credit) ? "warnacc" : ""} title={waitWarn(aw.modes, l.credit) || undefined}>{l.credit}</span> : <Picker label={`Dòng ${i + 1}, TK Có`} items={accItems} value={l.credit} placeholder={amt(l) || l.memo.trim() ? aw.blankHint("credit") : ""} warn={accWarn(l, "credit")} onChange={(v) => setLine(l.k, { credit: v })} invalid={!!l.credit && !accByCode.get(l.credit)} />}</td>
                      {cur && (
                        <td {...m.td(l.k, "orig", "u-ta-right")}>
                          {readOnly ? l.orig : (
                            <input className="num" aria-label={`Nguyên tệ dòng ${i + 1}`} title={DECIMAL_HINT} value={l.orig} onChange={(e) => setLine(l.k, { orig: e.target.value })} onBlur={() => { const n = minorParse(l.orig, curMinor), t = minorText(n, curMinor); if (n !== null && t !== l.orig) setLine(l.k, { orig: t }); }} onKeyDown={(e) => { if (e.key === "Enter" && i === lines.length - 1) addLine(); }} />
                          )}
                        </td>
                      )}
                      <td {...m.td(l.k, "amount", "u-ta-right")} title={cur && l.manual ? "Số quy đổi gõ tay; xóa trắng để tự tính theo tỷ giá" : cur && l.adv ? "Có cấn trừ khoản trả trước: số quy đổi theo tỷ giá sổ của khoản đó" : undefined}>
                        {cur && l.adv ? <div className="muted small">Cấn trừ ứng trước</div> : null}
                        {readOnly ? money(amt(l)) : (
                          <MoneyInput className={"num" + (cur && !l.manual ? " muted" : "")} aria-label={cur ? `Quy đổi dòng ${i + 1}` : `Số tiền dòng ${i + 1}`} value={amt(l)}
                            onValue={(v) => { setLine(l.k, cur ? { amount: v, manual: v > 0 } : { amount: v }); }}
                            onKeyDown={(e) => { if (!cur && e.key === "Enter" && i === lines.length - 1) addLine(); }} />
                        )}
                      </td>
                      <td {...m.td(l.k, "dObj")} title={objById.get(l.dObj || "")?.name}>
                        {readOnly ? objById.get(l.dObj || "")?.code ?? "" : needD ? (
                          <Picker label={`Dòng ${i + 1}, Đối tượng Nợ`} items={objItems} value={l.dObj} onChange={(v) => setLine(l.k, { dObj: v })} placeholder={headObj || "Theo chứng từ"} />
                        ) : <span className="muted small">—</span>}
                      </td>
                      <td {...m.td(l.k, "cObj")} title={objById.get(l.cObj || "")?.name}>
                        {readOnly ? objById.get(l.cObj || "")?.code ?? "" : needC ? (
                          <Picker label={`Dòng ${i + 1}, Đối tượng Có`} items={objItems} value={l.cObj} onChange={(v) => setLine(l.k, { cObj: v })} placeholder={headObj || "Theo chứng từ"} />
                        ) : <span className="muted small">—</span>}
                      </td>
                      <td className="center">
                        {!readOnly && lines.length > 1 && (
                          <button className="iconbtn small" aria-label="Xóa dòng" title="Xóa dòng" onClick={() => { setLines((ls) => ls.filter((x) => x.k !== l.k)); setDirty(true); }}><Icon name="trash" size={15} /></button>
                        )}
                      </td>
                    </tr>{m.under(l.k, cur ? 9 : 8)}</Fragment>
                  );
                })}
              </tbody>
              <tfoot>
                <tr><td /><td>Cộng</td><td /><td />{cur && <td className="u-ta-right">{minorText(totalOrig, curMinor)}</td>}<td className="u-ta-right">{moneyZ(total)}</td><td /><td /><td /></tr>
              </tfoot>
            </table>
          </div>
    </>
  );
  const onGridFocus = (e: FocusEvent<HTMLElement>) => {
    const k = (e.target as HTMLElement).closest<HTMLElement>("tbody tr[data-k]")?.dataset.k;
    if (k) setFocusRow(lines.findIndex((l) => l.k === k));
  };
  const gridBtns = (
    <>
      <button className="btn" onClick={addLine}><Icon name="plus" size={15} /> Thêm dòng</button>
      <button className="btn" onClick={async () => { if (lines.some((l) => l.amount || l.orig) && !(await askConfirm("Xóa hết dòng", `Xóa cả ${lines.length} dòng hạch toán đang nhập?`, { ok: "Xóa hết dòng", danger: true }))) return; setLines([blank()]); setDirty(true); }}>Xóa hết dòng</button>
    </>
  );
  const errMore = (stale || /người khác sửa/.test(err)) && (view || target.id) && <> <button type="button" className="btn small" onClick={reloadLatest}>Tải lại bản mới nhất</button></>;
  const undo = (
    <>
      {view && canEdit && !editing && <button className="btn ghost danger" onClick={remove}><Icon name="trash" size={15} /> Xóa</button>}
      {!editing && actions.filter((a) => UNDO.has(a)).map((a) => <button key={a} className={"btn ghost" + (a === "cancel" ? " danger" : "")} disabled={busy} onClick={() => act(a)}>{a === "cancel" && <Icon name="undo" size={15} />} {ACTION_LABEL[a]}</button>)}
    </>
  );
  const viewBtns = (
    <>
      {view && <button className="btn" onClick={printVoucher} title={printErr || "In chứng từ theo mẫu"}><Icon name="print" size={15} /> In</button>}
      {view && view.voucher.lines.some((l) => (accById.get(l.credit_account)?.code ?? "").startsWith("112")) && <button className="btn" onClick={openUnc} title="In ủy nhiệm chi gửi ngân hàng"><Icon name="print" size={15} /> Ủy nhiệm chi</button>}
      <button className="btn" onClick={() => openVoucher({ type: target.type })}><Icon name="plus" size={15} /> Thêm mới</button>
      {canEdit && <button className="btn" onClick={() => setEditing(true)}>Sửa</button>}
      {ownerBtn}
      {actions.filter((a) => !UNDO.has(a)).sort((a, b) => Number(isPost(a)) - Number(isPost(b))).map((a) => (
        <button key={a} className={"btn" + (isPost(a) ? " primary" : "")} disabled={busy} onClick={() => act(a)}>{ACTION_LABEL[a]}</button>
                ))}
    </>
  );
  const recheckBtn = <button type="button" className="btn primary" disabled={busy} onClick={() => void recheck()}>Kiểm tra lại</button>;
  const reconBtn = cfg.side && <button type="button" className={"btn small" + (recon ? " on" : "")} aria-pressed={recon} title="Khung đối chiếu: công nợ và chứng từ còn nợ của đối tượng trên dòng đang nhập" onClick={() => { setRecon(!recon); saveRecon(!recon); }}>Đối chiếu</button>;
  const side = recon && cfg.side && (() => {
        const l = lines[Math.min(focusRow, lines.length - 1)] ?? lines[0];
        const acc = l ? (cfg.side === "credit" ? l.debit : l.credit) : "";
        const oid = l ? (cfg.side === "credit" ? l.dObj : l.cObj) || objId : "";
        const o = objById.get(oid || "");
        const tracked = !!accByCode.get(acc)?.object_kind;
        return (
          <ReconPanel title="Đối chiếu công nợ" onClose={() => { setRecon(false); saveRecon(false); }}>
            <OpenDebts account={tracked ? acc : ""} object={o?.code ?? ""} name={o?.name ?? ""} date={postDate} readOnly={readOnly}
              hint={tracked ? "Chọn đối tượng trên dòng đang nhập (hoặc ở phần chung) để xem công nợ." : "Dòng đang nhập chưa có tài khoản công nợ theo dõi đối tượng (131, 331, 141...)."}
              onPick={(d) => {
                const text = `${cfg.side === "credit" ? "Trả" : "Thu"} ${d.invoice_no ? `hóa đơn ${d.invoice_no}` : d.voucher_no}`;
                const patch = cfg.side === "credit" ? { debit: acc, dObj: oid } : { credit: acc, cObj: oid };
                setLines((ls) => {
                  const k = Math.min(focusRow, ls.length - 1);
                  const cur = ls[k];
                  const empty = !!cur && !cur.amount && !cur.memo.trim();
                  const nl = { ...(empty ? cur : blank()), ...patch, memo: text, amount: d.open };
                  return empty ? ls.map((x, j) => (j === k ? nl : x)) : [...ls, nl];
                });
                setDirty(true);
              }} />
          </ReconPanel>
        );
      })();

  if (M) {
    const canAdd = !M.lockOf(app.me, ["objects"], 2);
    const newVoucher = !view && !target.id;
    return (
      <M.Form vm={{
        name: cfg.name, no: no || "(số tự động)", badge, state: newVoucher ? "Chưa cất" : editing ? "Đang sửa" : undefined,
        tools: <>{tools}{reconBtn}</>, notices, dialogs,
        fields: [
          { f: "postDate", label: "Ngày hạch toán", col: 2, req: true, node: ctl.postDate },
          { f: "docDate", label: "Ngày chứng từ", col: 2, req: true, node: ctl.docDate },
          { f: "no", label: "Số chứng từ", col: 2, node: ctl.no },
          ...(showFx ? [{ f: "cur", label: "Loại tiền", col: 2 as const, node: ctl.cur }] : []),
          ...(cur ? [{ f: "rate", label: "Tỷ giá", col: 2 as const, req: true, node: ctl.rate }] : []),
          ...(cur && hasCash ? [{ f: "fxDong", label: "Tiền đồng", col: 2 as const, node: ctl.fxDong }] : []),
          ...(cur && showReason ? [{ f: "rateReason", label: "Lý do tỷ giá", col: 2 as const, req: rateDiffers || needReason, node: ctl.rateReason }] : []),
          { f: "obj", label: "Đối tượng", col: 1, node: <>{ctl.obj}{ctl.objName}</>, add: canAdd ? { text: "Thêm ở Danh mục", hash: `#/catalog/${cfg.side === "debit" ? "customer" : "supplier"}` } : undefined },
          { f: "address", label: "Địa chỉ", col: 1, node: <>{ctl.address}<label className="inl">MST</label>{ctl.tax}</> },
          { f: "memo", label: cfg.reason, col: 1, node: ctl.memo },
          ...(isCash ? [{ f: "item", label: "Mục thu/chi", col: 1 as const, node: ctl.item }] : []),
        ],
        sum: { label: "Tổng tiền", value: moneyZ(total), words: total ? docSo(total) : undefined, sub: <>{cur && <div>{minorText(totalOrig, curMinor)} {cur}</div>}{view && <div>Lập {dmy(view.voucher.created_at)}</div>}</> },
        tabs: [
          { id: "post", label: "Hạch toán", warn: warned && <span className="tabwarn" title="Có ô tài khoản cần xem lại, vẫn ghi sổ được">!</span> },
          { id: "dims", label: "Thống kê", warn: lines.some((l) => needDims(l).length) ? " (*)" : undefined },
        ],
        tab: gridTab, setTab: (t) => setGridTab(t as "post" | "dims"), panes, onGridFocus,
        actions: !readOnly && gridBtns, hint: !readOnly && "Ctrl+Insert, hoặc Enter ở ô Số tiền cuối: thêm dòng",
        editing, dirty: editing && dirty, busy, check, tried, err: err || printErr, errMore: err ? errMore : undefined,
        what: whatName, leave: () => openVoucher(null), close: () => void close(),
        discard: lost ? undefined : view ? { run: () => stopEdit(view), idle: "Thôi sửa" } : { run: restart },
        undo, side,
        compare: compare && { rows: compare, close: () => setCompare(null) },
        foot: lost ? recheckBtn : editing ? (
          <>
            <button type="button" className="btn" data-kbd="Ctrl S" disabled={busy} onClick={() => void save(false)}>Cất</button>
            <button type="button" className="btn primary" data-kbd="Ctrl Enter" disabled={busy} onClick={() => void save(true)}>Cất và ghi sổ</button>
          </>
        ) : viewBtns,
      }} />
    );
  }

  return (
    <div className={"overlay full" + (recon && cfg.side ? " with-recon" : "")}>
      {dialogs}
      <div className="vform">
        <div className="vhead">
          <div className="vtitle">
            <span className="vtype">{cfg.name}</span>
            <span className="vno">{no || "(số tự động)"}</span>
            {tools}
            {badge}
          </div>
        </div>

        <div className="vbody">
          {notices}

          <div className="vgeneral vg-voucher">
            <div className="vright">
              <div className="vsection">Chứng từ</div>
              <div className="frow"><label>Ngày chứng từ</label>{ctl.docDate}</div>
              <div className="frow"><label htmlFor="vf-no">Số chứng từ</label>{ctl.no}</div>
              {showFx && (
                <>
                  <div className="frow">
                    <label>Loại tiền</label>
                    {ctl.cur}
                  </div>
                  {cur && (
                    <div className="frow">
                      <label>Tỷ giá</label>
                      {ctl.rate}
                    </div>
                  )}
                  {cur && hasCash && <div className="frow"><label>Tiền đồng</label>{ctl.fxDong}</div>}
                  {cur && showReason && (
                    <div className="frow">
                      <label>Lý do tỷ giá</label>
                      {ctl.rateReason}
                    </div>
                  )}
                </>
              )}
              {}
              <div className="frow first"><label>Ngày hạch toán</label>{ctl.postDate}</div>
            </div>
            <div className="vleft">
              <div className="vsection">Thông tin chung</div>
              <div className="frow">
                <label>Đối tượng</label>
                {ctl.obj}
                {ctl.objName}
              </div>
              <div className="frow">
                <label>Địa chỉ</label>
                {ctl.address}
                <label className="inl">MST</label>{ctl.tax}
              </div>
              <div className="frow">
                <label>{cfg.reason}</label>
                {ctl.memo}
              </div>
              {isCash && (
                <div className="frow">
                  <label>Mục thu/chi</label>
                  {ctl.item}
                </div>
              )}
            </div>
            <div className="vtotal">
              <div className="vtotal-label">Tổng tiền</div>
              <div className="vtotal-num">{moneyZ(total)}</div>
              {cur && <div className="vtotal-sub">{minorText(totalOrig, curMinor)} {cur}</div>}
              {view && <div className="vtotal-sub">Lập {dmy(view.voucher.created_at)}</div>}
            </div>
          </div>

          <div className="vgridbox" onFocusCapture={onGridFocus}>
          {panes(NO_MARK)}
          <div className="vtabs">
            <button type="button" className={"tab" + (gridTab === "post" ? " active" : "")} onClick={() => setGridTab("post")}>Hạch toán{warned && <span className="tabwarn" title="Có ô tài khoản cần xem lại, vẫn ghi sổ được">!</span>}</button>
            <button type="button" className={"tab" + (gridTab === "dims" ? " active" : "")} onClick={() => setGridTab("dims")}>Thống kê{lines.some((l) => needDims(l).length) ? " (*)" : ""}</button>
          </div>
          </div>
          {!readOnly && (
            <div className="gridbtns">
              {gridBtns}
              <span className="muted small">Ctrl+S: Cất · Ctrl+Enter: Cất và ghi sổ · Ctrl+Insert, hoặc Enter ở ô Số tiền cuối: thêm dòng · Shift+Tab ở Đối tượng: sửa ngày</span>
            </div>
          )}
        </div>

        {(err || printErr) && (
          <div className="vmsg" role="alert">
            {err && <div className="alert err">{err}{errMore}</div>}
            {printErr && <div className="alert err">{printErr}</div>}
          </div>
        )}
        <div className="vfoot">
          <div className="vfoot-left">
            <button className="btn ghost" onClick={close}>{editing ? "Bỏ thay đổi" : "Đóng"}</button>
            {undo}
          </div>
          <div className="vfoot-right">
            {lost ? recheckBtn : editing ? (
              <>
                <button className="btn" disabled={busy} onClick={() => save(false)}>Cất</button>
                <button className="btn primary" disabled={busy} onClick={() => save(true)}>Cất và ghi sổ</button>
              </>
            ) : (
              <>
                {viewBtns}
              </>
            )}
          </div>
        </div>
        <div className="vheadright">
          {reconBtn}
          <button className="iconbtn" aria-label="Đóng (Esc)" title="Đóng (Esc)" onClick={close}><Icon name="close" /></button>
        </div>
      </div>
      {side}
    </div>
  );
}
