import { createContext } from "react";

export interface PickApi { cols: { key: string; title: string; on: boolean; must: boolean }[]; toggle: (key: string) => void; reset: () => void }
export const ColumnPick = createContext<{ set: (api: PickApi | null) => void } | null>(null);
