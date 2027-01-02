import http from "node:http";
import https from "node:https";
import fs from "node:fs";
import net from "node:net";
import os from "node:os";
import path from "node:path";
import { pipeline } from "node:stream";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const PORT = Number(process.env.PORT ?? 8082);
const UP = process.env.VAB_UPSTREAM ?? "127.0.0.1:8081";
const DIST = path.resolve(process.env.DIST ?? path.join(here, "..", "dist"));
const [UH, UPORT] = UP.split(":");
const TYPES = { ".html": "text/html; charset=utf-8", ".js": "text/javascript", ".css": "text/css", ".svg": "image/svg+xml", ".png": "image/png", ".ico": "image/x-icon", ".json": "application/json", ".woff2": "font/woff2" };

const ALLOW_SETUP = process.env.VAB_WEB_ALLOW_SETUP === "1";

const HARDEN = {
  "Content-Security-Policy": "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; connect-src 'self'; object-src 'none'; frame-src 'self' blob:; base-uri 'none'; form-action 'self'; frame-ancestors 'none'",
  "X-Content-Type-Options": "nosniff",
  "X-Frame-Options": "DENY",
  "Referrer-Policy": "no-referrer",
};

function deny(res, status, code, msg) {
  if (res.headersSent) { res.destroy(); return; }
  res.writeHead(status, { "Content-Type": "application/json; charset=utf-8" });
  res.end(JSON.stringify({ code, message_vi: msg }));
}
const badRequest = (res) => deny(res, 400, "bad_request", "Địa chỉ không hợp lệ.");

const safely = (f) => (req, res) => {
  req.on("error", () => res.destroy());
  res.on("error", () => req.destroy());
  try { f(req, res); } catch { badRequest(res); }
};

const HOSTS = new Set([os.hostname(), ...(process.env.VAB_WEB_HOSTS ?? "").split(",")].map((h) => h.trim().toLowerCase().replace(/:\d+$/, "")).filter(Boolean).concat("localhost"));
function knownHost(host) {
  const h = (host ?? "").toLowerCase().replace(/:\d+$/, "");
  return HOSTS.has(h) || net.isIPv4(h) || (/^\[.*\]$/.test(h) && net.isIPv6(h.slice(1, -1)));
}

const serverOnly = (method, p) =>
  (/^\/api\/v1\/start(\/|$)/.test(p) && !(method === "GET" && p === "/api/v1/start/info")) ||
  /^\/api\/v1\/setup\/backups(\/|$)/.test(p) || p === "/api/v1/system/shutdown";

function proxy(req, res) {
  const p = new URL(req.url, "http://x").pathname;
  if (serverOnly(req.method, p)) {
    deny(res, 403, "server_only", "Việc này chỉ làm được trên chính máy chủ VAB.");
    return;
  }
  if (!ALLOW_SETUP && /^\/api\/v1\/setup(\/|$)/.test(p) && req.method !== "GET") {
    deny(res, 403, "setup_blocked", "Không tạo dữ liệu kế toán qua VAB Web. Hãy tạo ở lõi VAB.");
    return;
  }
  const headers = { ...req.headers, host: UP };
  headers["x-forwarded-for"] = [req.headers["x-forwarded-for"], req.socket.remoteAddress].filter(Boolean).join(", ");
  if (headers.origin) {
    let same = false;
    try { same = new URL(headers.origin).host === req.headers.host; } catch { same = false; }
    if (same) headers.origin = `http://${UP}`;
  }
  delete headers.referer;
  const down = () => deny(res, 502, "upstream_down", "Không kết nối được lõi VAB.");
  const up = http.request({ host: UH, port: Number(UPORT), method: req.method, path: req.url, headers }, (r) => {
    try { res.writeHead(r.statusCode ?? 502, r.headers); } catch { r.destroy(); down(); return; }
    pipeline(r, res, () => {});
  });
  up.on("error", down);
  res.on("close", () => { if (!res.writableFinished) up.destroy(); });
  req.pipe(up);
}

function serveStatic(req, res) {
  const u = decodeURIComponent(new URL(req.url, "http://x").pathname);
  if (u.includes("\0")) { badRequest(res); return; }
  let f = path.normalize(path.join(DIST, u));
  if (f !== DIST && !f.startsWith(DIST + path.sep)) { res.writeHead(403); res.end(); return; }
  if (!fs.statSync(f, { throwIfNoEntry: false })?.isFile()) f = path.join(DIST, "index.html");
  const file = fs.createReadStream(f);
  file.on("error", () => deny(res, 404, "not_found", "Không đọc được tệp giao diện của VAB."));
  file.on("open", () => {
    res.writeHead(200, {
      "Content-Type": TYPES[path.extname(f)] ?? "application/octet-stream",
      "Cache-Control": f.includes(`${path.sep}assets${path.sep}`) ? "public, max-age=31536000, immutable" : "no-cache",
      ...HARDEN,
    });
    pipeline(file, res, () => {});
  });
}

function config(res) {
  res.writeHead(200, { "Content-Type": "application/json; charset=utf-8", "Cache-Control": "no-cache", ...HARDEN });
  res.end(JSON.stringify({ allow_setup: ALLOW_SETUP }));
}

const handle = safely((req, res) => {
  if (!knownHost(req.headers.host)) {
    deny(res, 421, "bad_request", "Địa chỉ này chưa được khai cho VAB Web. Hãy mở bằng địa chỉ IP của máy chủ, hoặc nhờ người quản lý máy chủ thêm tên này vào VAB_WEB_HOSTS.");
  } else if (req.url?.startsWith("/api/")) proxy(req, res);
  else if (req.url === "/vab-web/config.json") config(res);
  else serveStatic(req, res);
});

function listen(server, port, note) {
  server.on("clientError", (e, sock) => {
    if (e.code === "ECONNRESET" || !sock.writable) { sock.destroy(); return; }
    sock.end(`HTTP/1.1 ${e.code === "HPE_HEADER_OVERFLOW" ? "431 Request Header Fields Too Large" : "400 Bad Request"}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n`);
  });
  server.headersTimeout = 20_000;
  server.requestTimeout = 600_000;
  server.listen(port, "0.0.0.0", () => console.log(note));
}

const CERT = process.env.TLS_CERT, KEY = process.env.TLS_KEY;
if (CERT && KEY) {
  listen(https.createServer({ cert: fs.readFileSync(CERT), key: fs.readFileSync(KEY), minVersion: "TLSv1.2" }, handle), PORT, `VAB Web: https://0.0.0.0:${PORT}  →  lõi ${UP}`);
  const RP = Number(process.env.HTTP_REDIRECT_PORT || 0);
  if (RP) {
    listen(http.createServer(safely((req, res) => {
      const h = (req.headers.host ?? "").replace(/:\d+$/, "");
      if (!/^[A-Za-z0-9.-]+$/.test(h) || !knownHost(h)) { badRequest(res); return; }
      res.writeHead(301, { Location: `https://${h}:${PORT}${req.url?.startsWith("/") ? req.url : "/"}` });
      res.end();
    })), RP, `VAB Web: http://0.0.0.0:${RP} chuyển sang HTTPS`);
  }
} else {
  listen(http.createServer(handle), PORT, `VAB Web: http://0.0.0.0:${PORT}  →  lõi ${UP}`);
}
