import { useEffect, useState } from "react";
import { api } from "./api";
import { fxConvert, minorParse, rateOn, rateParse } from "./format";
import type { Currency } from "./types";

export type RateTable = Record<string, { date: string; rate: string }[]>;

export function useCurrencies() {
  const [on, setOn] = useState(false);
  const [curs, setCurs] = useState<Currency[]>([]);
  useEffect(() => {
    let live = true;
    api.get<{ foreign_enabled: boolean }>("/company").then((c) => live && setOn(!!c.foreign_enabled), () => null);
    api.get<Currency[]>("/currencies").then((c) => live && setCurs(c), () => null);
    return () => { live = false; };
  }, []);
  return { on, list: curs.filter((c) => c.active && c.code !== "VND"), minorOf: (code: string) => curs.find((c) => c.code === code)?.minor_units ?? 2 };
}

export function useRateTables(codes: string[]): RateTable {
  const [t, setT] = useState<RateTable>({});
  const key = [...new Set(codes.filter(Boolean))].sort().join(",");
  useEffect(() => {
    let live = true;
    for (const c of key.split(",").filter((x) => x && !(x in t))) {
      api.get<{ date: string; rate: string }[]>("/exchange-rates", { currency: c }).then((r) => live && setT((o) => ({ ...o, [c]: r })), () => live && setT((o) => ({ ...o, [c]: [] })));
    }
    return () => { live = false; };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key]);
  return t;
}

export function rateFor(t: RateTable, code: string, date: string, typed: string): { rate: string; table: string | null; differs: boolean } {
  const table = code ? rateOn(t[code] ?? [], date) : null;
  const own = typed.trim() ? rateParse(typed) : "";
  return { rate: own || table || "", table, differs: !!own && !!table && Number(own) !== Number(table) };
}

export const toVnd = (orig: string, minor: number, rate: string) => {
  const o = minorParse(orig, minor);
  return o && Number(rate) > 0 ? fxConvert(o, minor, rate) : 0;
};
