import { beforeEach } from "vitest";

if (process.env.VAB_SKIN === "modern" && typeof window !== "undefined") {
  const { setSkin } = await import("../src/skin");
  beforeEach(async () => { localStorage.setItem("vab.trade.cols", "1"); await setSkin("modern"); });
}
