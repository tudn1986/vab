import type { ReactNode } from "react";
import { Icon } from "../../components/Icons";
import { Pop } from "./Pop";

export function Menu({ label, children }: { label: string; children: ReactNode }) {
  return <Pop cls="btn" button={<>{label} <Icon name="down" size={12} /></>}>{children}</Pop>;
}
