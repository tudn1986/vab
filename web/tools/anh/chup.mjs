import { spawn } from "node:child_process";
import { mkdirSync } from "node:fs";
import { createRequire } from "node:module";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const HERE = dirname(fileURLToPath(import.meta.url)), OUT = process.argv[2] ?? join(HERE, "../../anh"), PORT = Number(process.env.PORT ?? 9190);
const SIZES = [[1024, 768], [1366, 768], [1920, 1080], [960, 1080]];
const SCREENS = { "tong-quan": "#/dashboard", "thu-chi": "#/cash/list", "mua-hang": "#/buy/list", "so-cai": "#/general/ledger", "can-doi": "#/general/tb", "cuoi-ky": "#/general/closing", "bctc": "#/reports/fs", "danh-muc": "#/catalog/supplier", "xem-mua": "#/t/purchase/v1", "phieu-chi": "#/v/PC/v2" };
let chromium;
try { ({ chromium } = createRequire(import.meta.url)(process.env.PLAYWRIGHT ?? "playwright")); } catch { console.error("Chưa có Playwright. Cài trên máy hoặc đặt PLAYWRIGHT=<đường dẫn gói playwright>."); process.exit(1); }
mkdirSync(OUT, { recursive: true });
const srv = spawn(process.execPath, [join(HERE, "may-chu-gia.mjs")], { env: { ...process.env, PORT: String(PORT), MODE: process.env.MODE ?? "worst" }, stdio: ["ignore", "pipe", "inherit"] });
await new Promise((r) => srv.stdout.once("data", r));
let bad = 0;
try {
  await Promise.all(SIZES.map(async ([width, height]) => {
    const b = await chromium.launch({ executablePath: process.env.CHROMIUM || undefined, args: ["--no-sandbox", "--no-proxy-server", ...(process.env.CHROMIUM ? ["--headless=shell"] : [])] });
    const p = await b.newPage({ viewport: { width, height }, locale: "vi-VN" });
    p.on("pageerror", (e) => { bad++; console.error(`${width}: lỗi trang: ${String(e).slice(0, 200)}`); });
    await p.goto(`http://127.0.0.1:${PORT}/`);
    await p.fill("#user", "a"); await p.fill("#pass", "b"); await p.click("button.btn.primary.block"); await p.waitForSelector(".app");
    for (const [name, hash] of Object.entries(SCREENS)) {
      await p.evaluate((h) => { location.hash = h; }, hash);
      await p.waitForTimeout(600);
      const over = await p.evaluate(() => document.documentElement.scrollWidth - innerWidth);
      if (over > 0) { bad++; console.error(`${width} ${name}: tràn ngang ${over} px`); }
      await p.screenshot({ path: join(OUT, `${name}-${width}.png`) });
    }
    await b.close();
  }));
} finally { srv.kill(); }
console.log(`Đã chụp ${SIZES.length * Object.keys(SCREENS).length} ảnh vào ${OUT}${bad ? `, ${bad} chỗ cần xem` : ", không lỗi trang, không tràn ngang"}.`);
process.exitCode = bad ? 1 : 0;
