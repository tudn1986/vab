import type { ReactNode } from "react";
import { useModern } from "../skin";

export function Act({ note, children }: { note?: ReactNode; children: ReactNode }) {
  const M = useModern();
  return M ? <M.Act note={note}>{children}</M.Act> : <>{children}</>;
}
