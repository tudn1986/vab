import { expect, it, vi } from "vitest";
import { writePrint } from "../src/print";

it("cửa sổ in không có script nội tuyến và vẫn tự mở hộp in đúng một lần", async () => {
  const f = document.createElement("iframe");
  document.body.append(f);
  const w = f.contentWindow as Window;
  const print = vi.fn();
  w.focus = () => undefined;
  w.print = print;
  writePrint(w, "Phiếu thu", "<p>PT00001</p>");
  w.print = print;
  expect(w.document.documentElement.outerHTML).toContain("PT00001");
  expect(w.document.querySelector("script")).toBeNull();
  await vi.waitFor(() => expect(print).toHaveBeenCalledTimes(1));
  await new Promise((r) => setTimeout(r, 50));
  expect(print).toHaveBeenCalledTimes(1);
});
