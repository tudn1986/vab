import { api } from "./api";

export function parseBackupName(file: string): { code: string; at: Date; note: string } | null {
  const m = /^(.*)-(\d{4})(\d{2})(\d{2})-(\d{2})(\d{2})(-[A-Za-z0-9-]+)?\.vab$/.exec(file);
  if (!m) return null;
  return { code: m[1], at: new Date(Date.UTC(+m[2], +m[3] - 1, +m[4], +m[5], +m[6])), note: m[7] ?? "" };
}

const p2 = (n: number) => String(n).padStart(2, "0");

export function localName(file: string): string {
  const x = parseBackupName(file);
  if (!x) return file;
  const d = x.at;
  return `${x.code}-${d.getFullYear()}${p2(d.getMonth() + 1)}${p2(d.getDate())}-${p2(d.getHours())}${p2(d.getMinutes())}.vab`;
}

export async function backupNow(): Promise<string> {
  const r = await api.post<{ file?: string | null }>("/system/backup");
  return r.file ?? "";
}

export const downloadBackup = (file: string) => api.download(`/system/backups/${encodeURIComponent(file)}/download`, localName(file));

export async function backupAndDownload(): Promise<string> {
  const file = await backupNow();
  if (file) await downloadBackup(file);
  return localName(file);
}
