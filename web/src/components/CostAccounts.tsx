import { useMemo } from "react";
import { useApp } from "../store";
import { Picker } from "./Picker";

export interface CostAcc { wip: string; fin: string }
export const NO_ACC: CostAcc = { wip: "", fin: "" };
export function CostAccounts({ value, onChange, fin = "155" }: { value: CostAcc; onChange: (v: CostAcc) => void; fin?: string }) {
  const { leafAccounts } = useApp();
  const pick = useMemo(() => (...ps: string[]) => leafAccounts.filter((a) => ps.some((p) => a.code.startsWith(p))).map((a) => ({ value: a.code, code: a.code, name: a.name })), [leafAccounts]);
  return <>
    <label>TK dở dang</label><Picker label="TK dở dang" items={pick("154")} value={value.wip} placeholder="154" width={110} onChange={(v) => onChange({ ...value, wip: v })} />
    <label>TK nhận giá thành</label><Picker label="TK nhận giá thành" items={pick("155", "156", "157", "632")} value={value.fin} placeholder={fin} width={110} onChange={(v) => onChange({ ...value, fin: v })} />
  </>;
}
