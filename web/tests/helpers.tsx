import { render } from "@testing-library/react";
import type { ReactNode } from "react";
import { vi } from "vitest";
import { AppProvider } from "../src/store";
import type { Me } from "../src/types";

export interface Call { key: string; body: any; url: URL }
type Route = unknown | ((body: any, url: URL) => unknown);
export const fail = (status: number, code: string, message_vi: string) => ({ __status: status, code, message_vi });

export function mockApi(routes: Record<string, Route>): Call[] {
  const calls: Call[] = [];
  globalThis.fetch = vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
    const url = new URL(String(input), "http://vab.test");
    const preview = !!(init?.headers as Record<string, string> | undefined)?.["X-VAB-Preview"];
    const key = `${preview ? "PREVIEW " : ""}${init?.method ?? "GET"} ${url.pathname.replace(/^\/api\/v1/, "")}`;
    const body = typeof init?.body === "string" ? JSON.parse(init.body) : undefined;
    calls.push({ key, body, url });
    const r = routes[key] ?? (preview ? { lines: [], later: [], findings: [] } : undefined);
    if (r === undefined) return new Response(JSON.stringify({ code: "not_found", message_vi: `Không có ${key}` }), { status: 404 });
    const data = await (typeof r === "function" ? (r as (b: any, u: URL) => unknown)(body, url) : r);
    if (data && typeof data === "object" && "__status" in data) {
      const { __status, ...rest } = data as { __status: number };
      return new Response(JSON.stringify(rest), { status: __status });
    }
    if (data && typeof data === "object" && "__headers" in data) {
      const { __headers, ...rest } = data as { __headers: Record<string, string> };
      return new Response(JSON.stringify(rest), { status: 200, headers: { "content-type": "application/json", ...__headers } });
    }
    return new Response(JSON.stringify(data), { status: 200, headers: { "content-type": "application/json" } });
  }) as typeof fetch;
  return calls;
}

export const ME = { username: "ketoan", display_name: "Kế toán", role: "accountant" } as unknown as Me;

export const CATALOG = {
  "GET /accounts": [
    { id: "a1111", code: "1111", name: "Tiền mặt VND", active: true, parent: null, object_kind: null },
    { id: "a1121", code: "1121", name: "Tiền gửi VND", active: true, parent: null, object_kind: null },
    { id: "a131", code: "131", name: "Phải thu của khách hàng", active: true, parent: null, object_kind: "customer" },
    { id: "a1561", code: "1561", name: "Giá mua hàng hóa", active: true, parent: null, object_kind: null },
    { id: "a3311", code: "3311", name: "Phải trả người bán", active: true, parent: null, object_kind: "supplier" },
    { id: "a521", code: "521", name: "Các khoản giảm trừ doanh thu", active: true, parent: null, object_kind: null },
  ],
  "GET /objects": [
    { id: "o-kh1", code: "KH1", name: "Công ty An Phát", kind: "customer", tax_code: "0101", address: "", active: true },
    { id: "o-ncc1", code: "NCC1", name: "Công ty Bình Minh", kind: "supplier", tax_code: "0202", address: "", active: true },
  ],
  "GET /stock/items": [
    { code: "H1", name: "Bút bi", unit: "hộp", active: true, inventory_account: "1561" },
    { code: "H2", name: "Giấy A4", unit: "ram", active: true, inventory_account: "1561" },
  ],
  "GET /stock/warehouses": [{ code: "K1", name: "Kho chính", active: true }, { code: "K2", name: "Kho phụ", active: true }],
  "GET /vat-rates": [{ code: "10", name: "10%", percent: "10" }, { code: "8", name: "8%", percent: "8" }],
};

export function renderApp(ui: ReactNode) {
  return render(<AppProvider me={ME} company="Công ty thử" onLogout={() => {}}>{ui}</AppProvider>);
}

export const find = (calls: Call[], key: string) => calls.filter((c) => c.key === key);

export const formErr = () => document.querySelector(".alert.err, .m-sr");
export const SAVE_DRAFT = /^Cất( nháp)?$/;
export const ON_MODERN = process.env.VAB_SKIN === "modern";
export const headPicks = (): HTMLInputElement[] => {
  const m = document.querySelector(".m-slip .m-za");
  if (!m) return [...document.querySelectorAll<HTMLInputElement>(".sliphead .picker input")];
  return ["wh", "to", "last", "account", "obj", "lsx", "prj"].map((f) => m.querySelector<HTMLInputElement>(`[data-f="${f}"] .picker input`)).filter((x) => !!x);
};
export const PARTNER = '.vleft .picker input, [data-f="partner"] .picker input';
