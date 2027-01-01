import { useEffect, useState } from "react";
import { api } from "./api";

export type Regime = "TT99" | "TT133" | "TT58";

export const REGIME_NAMES: Record<string, string> = {
  TT99: "Thông tư 99/2025/TT-BTC (doanh nghiệp)",
  TT133: "Thông tư 133/2016/TT-BTC (doanh nghiệp nhỏ và vừa)",
  TT58: "Thông tư 58/2026/TT-BTC (doanh nghiệp siêu nhỏ)",
  tt200: "Thông tư 200/2014/TT-BTC",
  tt133: "Thông tư 133/2016/TT-BTC",
  tt99: "Thông tư 99/2025/TT-BTC",
};

export function normRegime(r: string | null | undefined): Regime {
  const u = (r ?? "").toUpperCase();
  return u === "TT133" || u === "TT58" ? u : "TT99";
}

let cache: Promise<Regime> | null = null;

export function loadRegime(): Promise<Regime> {
  if (cache) return cache;
  const p: Promise<Regime> = api.get<{ regime?: string }>("/company").then((c) => normRegime(c.regime), () => { if (cache === p) cache = null; return "TT99" as Regime; });
  return (cache = p);
}

export function resetRegime() {
  cache = null;
}

export function useRegime(): Regime {
  const [r, setR] = useState<Regime>("TT99");
  useEffect(() => {
    let on = true;
    void loadRegime().then((x) => { if (on) setR(x); });
    return () => { on = false; };
  }, []);
  return r;
}

export interface StatementChoice { code: string; label: string }

export function statementsFor(regime: Regime): StatementChoice[] {
  if (regime === "TT58") {
    return [
      { code: "B01", label: "Báo cáo tình hình tài chính (B01-DNSN)" },
      { code: "B02", label: "Báo cáo kết quả hoạt động kinh doanh (B02-DNSN)" },
    ];
  }
  const f = regime === "TT133" ? { b01: "B01a-DNN", b02: "B02-DNN", b03: "B03-DNN" } : { b01: "B01-DN", b02: "B02-DN", b03: "B03-DN" };
  return [
    { code: "B01", label: `Báo cáo tình hình tài chính (${f.b01})` },
    { code: "B02", label: `Báo cáo kết quả hoạt động kinh doanh (${f.b02})` },
    { code: "B03", label: `Báo cáo lưu chuyển tiền tệ, trực tiếp (${f.b03})` },
    { code: "B03G", label: `Báo cáo lưu chuyển tiền tệ, gián tiếp (${f.b03})` },
  ];
}
