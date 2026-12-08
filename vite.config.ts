import { defineConfig } from "vitest/config";
import { svelte } from "@sveltejs/vite-plugin-svelte";
import { resolve } from "node:path";

// One HTML entry per Tauri window; each page is loaded only when its window opens.
const pages = ["overlay", "board", "onboarding", "settings"];

export default defineConfig({
  plugins: [svelte()],
  clearScreen: false,
  server: { port: 1420, strictPort: true, watch: { ignored: ["**/src-tauri/**", "**/target/**"] } },
  build: {
    target: "es2022",
    rollupOptions: {
      input: Object.fromEntries(pages.map((p) => [p, resolve(__dirname, `src/${p}/index.html`)])),
    },
  },
  test: { include: ["src/**/*.test.ts"] },
});
