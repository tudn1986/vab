// @vitest-environment node
import { spawn, type ChildProcess } from "node:child_process";
import fs from "node:fs";
import http from "node:http";
import net from "node:net";
import os from "node:os";
import path from "node:path";
import { afterAll, beforeAll, describe, expect, it } from "vitest";

const SERVE = path.resolve(__dirname, "..", "server", "serve.mjs");
const wait = (ms: number) => new Promise((r) => setTimeout(r, ms));

let dir: string, core: http.Server, corePort: number, ui: ChildProcess, port: number;
let log = "";
let seen: { method?: string; url?: string; headers: http.IncomingHttpHeaders }[] = [];
let dropped = 0;

async function freePort() {
  const s = net.createServer();
  await new Promise<void>((r) => s.listen(0, "127.0.0.1", r));
  const p = (s.address() as net.AddressInfo).port;
  await new Promise((r) => s.close(r));
  return p;
}

function raw(text: string | Buffer, ms = 5000): Promise<string> {
  return new Promise((resolve) => {
    let out = "";
    const k = net.connect(port, "127.0.0.1", () => k.write(text));
    k.on("data", (d) => { out += d.toString("latin1"); });
    k.on("error", () => resolve(out));
    k.on("close", () => resolve(out));
    k.setTimeout(ms, () => { k.destroy(); });
  });
}
const get = (target: string, host = `127.0.0.1:${port}`, more = "") =>
  raw(`GET ${target} HTTP/1.1\r\nHost: ${host}\r\n${more}Connection: close\r\n\r\n`);
const status = (r: string) => Number(r.split(" ")[1] ?? 0);

async function send(method: string, target: string, headers: Record<string, string> = {}, body = "") {
  const more = Object.entries({ "Content-Type": "application/json", "Content-Length": String(Buffer.byteLength(body)), ...headers }).map(([k, v]) => `${k}: ${v}\r\n`).join("");
  return raw(`${method} ${target} HTTP/1.1\r\nHost: 127.0.0.1:${port}\r\n${more}Connection: close\r\n\r\n${body}`);
}

beforeAll(async () => {
  dir = fs.mkdtempSync(path.join(os.tmpdir(), "vab-pgv13-"));
  fs.mkdirSync(path.join(dir, "dist", "assets"), { recursive: true });
  fs.mkdirSync(path.join(dir, "dist-cu"));
  fs.writeFileSync(path.join(dir, "dist", "index.html"), "<p>trang chu</p>");
  fs.writeFileSync(path.join(dir, "dist", "assets", "to.js"), Buffer.alloc(30_000_000, 65));
  fs.writeFileSync(path.join(dir, "dist-cu", "a.txt"), "noi dung cu");
  core = http.createServer((req, res) => {
    seen.push({ method: req.method, url: req.url, headers: req.headers });
    if (req.url === "/api/v1/dut") { res.writeHead(200, { "Content-Length": "100" }); res.write("x"); setTimeout(() => res.destroy(), 50); return; }
    if (req.url === "/api/v1/cho") { res.on("close", () => { if (!res.writableEnded) dropped++; }); return; }
    req.resume();
    req.on("end", () => { res.writeHead(200, { "Content-Type": "application/json" }); res.end("{\"ok\":true}"); });
  });
  await new Promise<void>((r) => core.listen(0, "127.0.0.1", r));
  corePort = (core.address() as net.AddressInfo).port;
  port = await freePort();
  ui = spawn(process.execPath, [SERVE], { env: { ...process.env, PORT: String(port), DIST: path.join(dir, "dist"), VAB_UPSTREAM: `127.0.0.1:${corePort}`, VAB_WEB_HOSTS: "vab.congty.local, VAB2.congty.local:9000", TLS_CERT: "", TLS_KEY: "" } });
  ui.stdout?.on("data", (d) => { log += d; });
  ui.stderr?.on("data", (d) => { log += d; });
  for (let i = 0; i < 100 && !log.includes("VAB Web:"); i++) await wait(50);
});
afterAll(() => { ui.kill(); core.closeAllConnections(); core.close(); fs.rmSync(dir, { recursive: true, force: true }); });

const alive = async () => {
  await wait(100);
  expect(ui.exitCode, log).toBeNull();
  expect(await get("/")).toContain("trang chu");
};

describe("VAB-SEC-005: yêu cầu hỏng không làm dừng cổng giao diện", () => {
  it.each(["/%", "/%zz", "//", "/%00", "/\0", "/%c0%ae", "/api/v1/\xff"])("địa chỉ %j bị từ chối bằng 400", async (t) => {
    const r = await raw(Buffer.from(`GET ${t} HTTP/1.1\r\nHost: 127.0.0.1:${port}\r\nConnection: close\r\n\r\n`, "latin1"));
    if (!t.startsWith("/api")) { expect(status(r)).toBe(400); }
    await alive();
  });
  it("nói rõ địa chỉ không hợp lệ", async () => {
    expect(Buffer.from(await get("/%"), "latin1").toString("utf8")).toContain("Địa chỉ không hợp lệ.");
  });
  it("địa chỉ 64 KB, dòng đầu không phải HTTP", async () => {
    expect(status(await get("/" + "a".repeat(65536)))).toBe(431);
    expect(status(await raw("khong phai http\r\n\r\n"))).toBe(400);
    await alive();
  });
  it("ngắt giữa chừng khi tải tệp lớn, khi lõi đang trả lời, khi đang gửi thân", async () => {
    for (let i = 0; i < 5; i++) {
      await new Promise<void>((done) => {
        const k = net.connect(port, "127.0.0.1", () => k.write(`GET /assets/to.js HTTP/1.1\r\nHost: 127.0.0.1:${port}\r\n\r\n`));
        k.once("data", () => { k.destroy(); done(); });
      });
    }
    await get("/api/v1/dut");
    await new Promise<void>((done) => {
      const k = net.connect(port, "127.0.0.1", () => { k.write(`POST /api/v1/vouchers HTTP/1.1\r\nHost: 127.0.0.1:${port}\r\nContent-Length: 1000\r\n\r\nx`); setTimeout(() => { k.destroy(); done(); }, 100); });
    });
    await alive();
  });
  it("người dùng ngắt thì yêu cầu lên lõi cũng bị hủy", async () => {
    const before = dropped;
    await new Promise<void>((done) => {
      const k = net.connect(port, "127.0.0.1", () => { k.write(`GET /api/v1/cho HTTP/1.1\r\nHost: 127.0.0.1:${port}\r\n\r\n`); setTimeout(() => { k.destroy(); done(); }, 200); });
    });
    await wait(300);
    expect(dropped).toBe(before + 1);
  });
  it("1.000 yêu cầu hỏng liên tiếp", async () => {
    for (let i = 0; i < 20; i++) await Promise.all(Array.from({ length: 50 }, (_, j) => get(["/%", "//", "/%zz", "/%c0"][j % 4]!)));
    await alive();
  });
});

describe("VAB-SEC-019: chỉ đọc trong thư mục giao diện", () => {
  it("không đọc thư mục cạnh dist có tên bắt đầu bằng dist", async () => {
    for (const t of ["/..%2fdist-cu%2fa.txt", "/assets/..%2f..%2fdist-cu%2fa.txt", "/..%2f..%2fetc%2fpasswd"]) {
      const r = await get(t);
      expect(status(r), t).toBe(403);
      expect(r).not.toContain("noi dung cu");
    }
    expect(status(await get("/assets/to.js", undefined, "Range: x\r\n"))).toBe(200);
    expect(await get("/ke-toan/phieu-thu")).toContain("trang chu");
  });
});

describe("VAB-SEC-011: máy khác vào qua cổng giao diện không phải chính máy chủ", () => {
  it.each([
    ["GET", "/api/v1/setup/backups"],
    ["PUT", "/api/v1/start/lan"],
    ["POST", "/api/v1/start/probe"],
    ["GET", "/api/v1/start/servers"],
    ["PUT", "/api/v1/start/icon"],
    ["PUT", "/api/v1/x/../start/lan"],
    ["POST", "/api/v1/system/shutdown"],
  ])("%s %s bị chặn", async (m, p) => {
    seen = [];
    const r = await send(m, p, {}, "{}");
    expect(status(r)).toBe(403);
    expect(r).toContain("server_only");
    expect(seen).toHaveLength(0);
  });
  it("vẫn cho đọc thông tin khởi động, và báo cho lõi biết yêu cầu đi qua proxy", async () => {
    seen = [];
    expect(status(await get("/api/v1/start/info", undefined, "X-Forwarded-For: 192.0.2.7\r\n"))).toBe(200);
    expect(status(await get("/api/v1/setup/rule-packages"))).toBe(200);
    expect(seen[0]!.headers["x-forwarded-for"]).toBe("192.0.2.7, 127.0.0.1");
    expect(seen[1]!.headers["x-forwarded-for"]).toBe("127.0.0.1");
    expect(seen[1]!.headers.host).toBe(`127.0.0.1:${corePort}`);
  });
  it("kiểm Host: nhận địa chỉ IP, localhost, tên đã khai; tên lạ thì từ chối", async () => {
    for (const h of [`127.0.0.1:${port}`, "192.0.2.45:8082", "[::1]:8082", `localhost:${port}`, `${os.hostname()}:${port}`, "vab.congty.local", "VAB.congty.local:443", "vab2.congty.local:9000"])
      expect(status(await get("/", h)), h).toBe(200);
    for (const h of ["evil.example", `evil.example:${port}`, "192.0.2.45.evil.example", "vab.congty.local.evil.example"]) {
      expect(status(await get("/", h)), h).toBe(421);
      expect(status(await get("/api/v1/health", h)), h).toBe(421);
    }
  });
  it("Origin của trang này được đổi theo lõi, Origin lạ giữ nguyên để lõi chặn", async () => {
    seen = [];
    await send("POST", "/api/v1/auth/login", { Origin: `http://127.0.0.1:${port}` }, "{}");
    await send("POST", "/api/v1/auth/login", { Origin: "http://evil.example" }, "{}");
    expect(seen.map((s) => s.headers.origin)).toEqual([`http://127.0.0.1:${corePort}`, "http://evil.example"]);
  });
});
