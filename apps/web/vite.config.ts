import { svelte } from "@sveltejs/vite-plugin-svelte";
import { defineConfig } from "vite";

const proxy = { target: "https://workshop.perish", changeOrigin: true, ws: true };

export default defineConfig({
  plugins: [svelte()],
  server: { proxy: { "/api": proxy, "/auth": proxy } },
  build: { outDir: "dist", emptyOutDir: true },
});
