import type { ReactNode } from "react";
import { dateMisses, dateMissFull } from "./datemiss";
import { pickerMisses, pickMissText } from "./pickmiss";

export interface Issue {
  msg: string;
  f?: string;
  k?: string; n?: number; c?: string;
  tab?: string;
  el?: HTMLElement | null;
  sel?: string; name?: string;
}

const tabOf = (el?: HTMLElement | null) => el?.closest<HTMLElement>("[data-tab]")?.dataset.tab;
export const missIssues = (): Issue[] => [
  ...pickerMisses().map((m) => ({ msg: pickMissText(m), el: m.el, tab: tabOf(m.el) })),
  ...dateMisses().map((m) => ({ msg: dateMissFull(m), el: m.el, tab: tabOf(m.el) })),
];

export interface Mark {
  td: (k: string, c: string, cls?: string) => { className?: string; title?: string; "data-c"?: string };
  under: (k: string, span: number) => ReactNode;
}
export const NO_MARK: Mark = { td: (_k, _c, cls) => (cls ? { className: cls } : {}), under: () => null };

export type Digest = [label: string, text: string][];
export function digestDiff(mine: Digest, now: Digest): { label: string; mine: string; now: string }[] {
  const b = new Map(now), a = new Map(mine);
  return [...new Set([...a.keys(), ...b.keys()])].filter((k) => (a.get(k) ?? "") !== (b.get(k) ?? "")).map((k) => ({ label: k, mine: a.get(k) ?? "", now: b.get(k) ?? "" }));
}
