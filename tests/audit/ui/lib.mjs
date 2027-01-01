import { chromium } from "playwright-core"; import C from "@sparticuz/chromium"; import fs from "node:fs";
import path from "node:path"; export const OUT = process.env.AUDIT_OUT || path.resolve(import.meta.dirname, "../../../target/audit");
export const S = JSON.parse(fs.readFileSync(`${OUT}/srv.json`)); export const U = `http://127.0.0.1:${S.port}/`;
export const launch = async () => chromium.launch({ executablePath: await C.executablePath(), args: C.args, headless: true });
export async function login(p, code, user = "admin", pw = "matkhau-123") { if (!p.url().startsWith(U)) await p.goto(U); await p.waitForSelector("#dataFile option", { state: "attached", timeout: 8000 }); await p.selectOption("#dataFile", code); await p.fill("#user", user); await p.fill("#pass", pw); await p.click("button.btn.primary.block"); await p.waitForSelector("#pass", { state: "detached", timeout: 15000 }); }
export const shot = (p, n) => p.screenshot({ path: `${OUT}/shots/${n}.png`, timeout: 20000 }).catch(() => {});
export const go = async (p, h, ms = 900) => { await p.evaluate((x) => { location.hash = x; }, h); await p.waitForTimeout(ms); };
fs.mkdirSync(`${OUT}/shots`, { recursive: true });
