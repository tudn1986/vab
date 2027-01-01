import type { ComponentType, ReactNode } from "react";
import type { ListFrameProps, ListGrid } from "../components/ListFrame";
import type { Range } from "../components/RangeBar";
import type { TabDef } from "../components/TabBar";
import type { GridColDef, GridRow } from "../gridcols";
import type { GridPage } from "../listing";
import type { ReportFrameProps } from "../modules/Books";
import type { DashProps } from "../modules/Dashboard";
import type { ReportGroup } from "../reportcat";
import type { lockOf } from "./access";
import type { Issue, Mark } from "../formcheck";

export interface ListVM {
  p: ListFrameProps;
  table: (x?: ListGrid) => ReactNode;
  dialogs: ReactNode;
  rows: GridRow[];
  data?: GridPage<GridRow> & { partial?: boolean };
  loading: boolean;
  template: { name: string; dirty: boolean; canEdit: boolean; list: ReactNode; menu: ReactNode; save: () => void; saveAs: () => void; revert: () => void; customize: () => void };
  range: { value: Range; set: (r: Range) => void; own?: () => void };
  find: { q: string; set: (q: string) => void; applied: string };
  status: { value: string; set: (k: string) => void; counts: Record<string, number>; all: number };
  conds: { label: string; edit: () => void; drop: () => void }[];
  clear: () => void;
  pick: { rows: GridRow[]; all: boolean; more?: () => void; clear: () => void; done: () => void };
  excel: { busy: boolean; run: () => void };
  sums?: GridPage<GridRow>["totals"];
  canFilter: boolean;
  page: { page: number; size: number; total: number; count: number; go: (n: number) => void; setSize: (n: number) => void };
  fields: Map<string, GridColDef>;
  shown: string[];
  lines: (r: GridRow) => ReactNode;
}

export interface PlainListProps {
  primary?: ReactNode;
  tools?: ReactNode;
  range?: { value: Range; set: (r: Range) => void };
  status?: { value: string; set: (k: string) => void; tabs: [string, string, number?][] };
  filters?: ReactNode;
  notice?: ReactNode;
  children: ReactNode;
  foot?: ReactNode;
}

export interface GridToolsProps {
  filter?: { on: boolean; active: boolean; flip: () => void };
  cols: { key: string; title: string; on: boolean; must: boolean }[];
  toggle: (key: string) => void;
  reset: () => void;
  changed: boolean;
  views?: { names: string[]; apply: (name: string) => void; save: (name: string) => void; remove: (name: string) => void };
  peek?: () => void;
}

export interface PageProps { title: string; tabs: TabDef[]; tab: string; setTab: (t: string) => void; children: ReactNode }

export interface PlaceTab { id: string; label: string; group: string; lock?: string }

export interface FormField {
  f: string;
  label: ReactNode;
  col: 1 | 2;
  node: ReactNode;
  name?: string;
  req?: boolean;
  title?: string;
  cls?: string;
  add?: { text: string; hash: string };
}
export interface FormGroup { title: string; fields: FormField[]; note?: ReactNode }
export interface FormTab { id: string; label: string; title?: string; warn?: ReactNode }

export interface FormVM {
  cls?: string;
  name: string;
  no: string;
  badge?: ReactNode;
  state?: string;
  tools?: ReactNode;
  notices?: ReactNode;
  top?: ReactNode;
  fields: FormField[];
  sum: { label: string; value: ReactNode; words?: string; rows?: [string, ReactNode][]; sub?: ReactNode };
  above?: ReactNode;
  groups?: FormGroup[];
  tabs: FormTab[];
  tab: string;
  setTab: (t: string) => void;
  panes: (m: Mark) => ReactNode;
  onGridFocus?: (e: React.FocusEvent<HTMLElement>) => void;
  actions?: ReactNode;
  hint?: ReactNode;
  below?: ReactNode;
  editing: boolean;
  dirty?: boolean;
  busy?: boolean;
  check?: () => Issue[];
  tried?: number;
  err?: string;
  errMore?: ReactNode;
  what: string;
  leave: () => void;
  close?: () => void;
  saveDraft?: () => Promise<boolean>;
  discard?: { run: () => void; idle?: string };
  undo?: ReactNode;
  foot: ReactNode;
  note?: ReactNode;
  side?: ReactNode;
  dialogs?: ReactNode;
  over?: {  own?: boolean; save?: () => void; noSave?: string; addLine?: () => void };
  compare?: { rows: { label: string; mine: string; now: string }[]; close: () => void } | null;
}

export interface ModernModule {
  Form: ComponentType<{ vm: FormVM }>;
  leaveForm: (x: Pick<FormVM, "what" | "leave" | "saveDraft"> & { dirty: boolean }) => Promise<void>;
  GridTools: ComponentType<GridToolsProps>;
  Grip: ComponentType<{ title: string; set: (w: number | null) => void }>;
  grid: typeof import("../gridPrefs");
  Menu: ComponentType<{ label: string; children: ReactNode }>;
  PlaceTabs: ComponentType<{ tabs: PlaceTab[]; value: string; go: (id: string) => void }>;
  Workspace: ComponentType;
  Act: ComponentType<{ note?: ReactNode; children: ReactNode }>;
  Page: ComponentType<PageProps>;
  List: ComponentType<ListVM>;
  PlainList: ComponentType<PlainListProps>;
  Range: ComponentType<{ value: Range; onChange: (r: Range) => void }>;
  Report: ComponentType<ReportFrameProps>;
  ReportTitle: ComponentType<{ children: ReactNode }>;
  ReportMeta: ComponentType<{ form?: string; source?: string }>;
  Dashboard: ComponentType<DashProps>;
  ReportHome: ComponentType<{ groups: ReportGroup[]; open: (k: string) => void }>;
  PageHead: ComponentType<{ title: string; note?: ReactNode; children?: ReactNode; scope?: string }>;
  Denied: ComponentType<{ text: string }>;
  lockView: (me: Parameters<typeof lockOf>[0], mod: string, id: string) => string;
  lockOf: typeof lockOf;
}

