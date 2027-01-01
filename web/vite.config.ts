import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

const api = process.env.VAB_API ?? "http://127.0.0.1:8083";

export default defineConfig({
  plugins: [react()],
  server: { port: 5190, proxy: { "/api": { target: api, changeOrigin: true, headers: { origin: new URL(api).origin } } } },
  build: { outDir: "dist", sourcemap: false },
});
