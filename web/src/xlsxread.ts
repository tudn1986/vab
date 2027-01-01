
export type Cell = string | number;
export interface SheetRow { n: number; cells: Cell[] }

const MAX = 80 * 1024 * 1024;
const bad = (m: string) => new Error(m);

async function unzip(buf: ArrayBuffer): Promise<(name: string) => Promise<string | null>> {
  const v = new DataView(buf), dec = new TextDecoder();
  let e = -1;
  for (let i = buf.byteLength - 22; i >= Math.max(0, buf.byteLength - 65557); i--) if (v.getUint32(i, true) === 0x06054b50) { e = i; break; }
  if (e < 0) throw bad("Tệp không phải Excel .xlsx hợp lệ.");
  const files = new Map<string, { at: number; size: number; raw: number; method: number }>();
  let p = v.getUint32(e + 16, true);
  for (let k = v.getUint16(e + 10, true); k > 0 && p + 46 <= buf.byteLength && v.getUint32(p, true) === 0x02014b50; k--) {
    const nl = v.getUint16(p + 28, true), xl = v.getUint16(p + 30, true), cl = v.getUint16(p + 32, true);
    files.set(dec.decode(new Uint8Array(buf, p + 46, nl)), { method: v.getUint16(p + 10, true), size: v.getUint32(p + 20, true), raw: v.getUint32(p + 24, true), at: v.getUint32(p + 42, true) });
    p += 46 + nl + xl + cl;
  }
  return async (name) => {
    const f = files.get(name);
    if (!f) return null;
    if (f.raw > MAX) throw bad("Tệp quá lớn để xem trước.");
    const start = f.at + 30 + v.getUint16(f.at + 26, true) + v.getUint16(f.at + 28, true);
    const data = new Uint8Array(buf, start, f.size);
    if (f.method === 0) return dec.decode(data);
    if (f.method !== 8 || typeof DecompressionStream === "undefined") throw bad("Trình duyệt này chưa đọc được tệp Excel để xem trước.");
    const z = new DecompressionStream("deflate-raw"), w = z.writable.getWriter();
    void w.write(data).then(() => w.close()).catch(() => undefined);
    return new Response(z.readable).text();
  };
}

const xml = (s: string) => {
  const d = new DOMParser().parseFromString(s, "application/xml");
  if (d.getElementsByTagName("parsererror").length) throw bad("Không đọc được trang tính đầu tiên.");
  return d;
};
const tags = (e: Element | Document, t: string) => Array.from(e.getElementsByTagNameNS("*", t));
const textOf = (e: Element) => tags(e, "t").filter((t) => (t.parentNode as Element | null)?.localName !== "rPh").map((t) => t.textContent ?? "").join("");
const colOf = (ref: string) => { let n = 0; for (const c of ref) { const k = c.charCodeAt(0) - 64; if (k < 1 || k > 26) break; n = n * 26 + k; } return n - 1; };

export async function readXlsx(file: Blob): Promise<SheetRow[]> {
  const get = await unzip(await file.arrayBuffer());
  const wb = await get("xl/workbook.xml");
  if (!wb) throw bad("Tệp không phải Excel .xlsx hợp lệ.");
  const first = tags(xml(wb), "sheet")[0];
  if (!first) throw bad("Tệp Excel không có trang tính nào.");
  const rid = Array.from(first.attributes).find((a) => a.localName === "id" && a.name !== "id")?.value ?? "";
  const rel = tags(xml((await get("xl/_rels/workbook.xml.rels")) ?? "<x/>"), "Relationship").find((r) => r.getAttribute("Id") === rid)?.getAttribute("Target") ?? "worksheets/sheet1.xml";
  const body = await get(rel.startsWith("/") ? rel.slice(1) : `xl/${rel}`);
  if (!body) throw bad("Không đọc được trang tính đầu tiên.");
  const shared = await get("xl/sharedStrings.xml");
  const strings = shared ? tags(xml(shared), "si").map(textOf) : [];
  const out: SheetRow[] = [];
  let at = 0;
  for (const r of tags(xml(body), "row")) {
    at = Number(r.getAttribute("r")) || at + 1;
    const cells: Cell[] = [];
    let k = 0;
    for (const c of tags(r, "c")) {
      const ref = c.getAttribute("r");
      if (ref) k = colOf(ref);
      if (k < 0 || k > 200) { k++; continue; }
      const t = c.getAttribute("t"), raw = tags(c, "v")[0]?.textContent ?? "";
      const val: Cell = t === "s" ? strings[Number(raw)] ?? "" : t === "inlineStr" ? textOf(c) : t === "str" || t === "e" || t === "d" ? raw : t === "b" ? (raw === "1" ? "TRUE" : "FALSE") : raw === "" || Number.isNaN(Number(raw)) ? raw : Number(raw);
      while (cells.length < k) cells.push("");
      cells[k++] = typeof val === "string" ? val.trim() : val;
    }
    if (cells.some((x) => x !== "")) out.push({ n: at, cells });
  }
  return out;
}
