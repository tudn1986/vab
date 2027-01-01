import { createContext, type ReactNode } from "react";
import { modern } from "../skin";

export const LoadedCtx = createContext<(() => void) | null>(null);

export function RhTitle({ children }: { children: ReactNode }) {
  const M = modern();
  return <div className="rh-title">{M ? <M.ReportTitle>{children}</M.ReportTitle> : children}</div>;
}
export function ReportMeta({ form, source }: { form?: string; source?: string }) {
  const M = modern();
  return M ? <M.ReportMeta form={form} source={source} /> : null;
}
export function ReportTop({ title, sub, source }: { title: string; sub?: ReactNode; source?: string }) {
  const M = modern();
  return M ? <div className="m-rh m-screen"><div><h2>{title}</h2>{sub && <p>{sub}</p>}</div><M.ReportMeta source={source} /></div> : null;
}
