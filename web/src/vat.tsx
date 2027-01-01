import { api } from "./api";
import { useLoad } from "./store";
import type { VatRate } from "./types";

export const vatLabel = (c: string) => (c === "KCT" || c === "KKKNT" ? c : c + "%");
const isDate = (d: string) => /^\d{4}-\d{2}-\d{2}$/.test(d);

export const expiredLabel = (validTo: string) => {
  const d = new Date(`${validTo}T00:00:00Z`);
  d.setUTCDate(d.getUTCDate() + 1);
  const [y, m, day] = d.toISOString().slice(0, 10).split("-");
  return `hết hiệu lực từ ${day}/${m}/${y}`;
};

export function useVatRates(dates: string[], withExpired = false): (date: string) => VatRate[] {
  const days = [...new Set(dates.filter(isDate))].sort();
  const got = useLoad(async () => {
    const lists = await Promise.all(days.map((d) => api.get<VatRate[]>("/vat-rates", withExpired ? { date: d, with_expired: "1" } : { date: d }).catch(() => [] as VatRate[])));
    return new Map(days.map((d, i) => [d, lists[i]]));
  }, [days.join(","), withExpired]).data;
  return (date) => got?.get(date) ?? (got ? [...got.values()][0] : undefined) ?? [];
}

export function VatOptions({ rates, value }: { rates: VatRate[]; value: string }) {
  const off = !!value && rates.length > 0 && !rates.some((r) => r.code === value);
  return (
    <>
      {rates.map((r) => <option key={r.code} value={r.code}>{vatLabel(r.code)}{r.valid_to ? ` (${expiredLabel(r.valid_to)})` : ""}</option>)}
      {off && <option value={value}>{vatLabel(value)} (không áp dụng vào ngày này)</option>}
    </>
  );
}
