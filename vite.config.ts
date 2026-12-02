import { svelte } from "@sveltejs/vite-plugin-svelte";
import { defineConfig } from "vitest/config";

// The Tauri dev server: a fixed port, the Rust side left to cargo's own watcher.
// In a browser (dev, Playwright) the page reaches the API on its own origin: `/v1` is passed to the app's loopback
// API, on $API_PORT (the e2e server's in the tests, the app's default 28461 otherwise). In the app the
// page goes through the `sibawayh://` scheme instead (src/lib/api.ts).
const api = `http://127.0.0.1:${process.env.API_PORT ?? 28461}`;
const proxy = { "/v1": { target: api, changeOrigin: true } };

export default defineConfig({
  plugins: [svelte()],
  clearScreen: false,
  server: { port: 1420, strictPort: true, proxy, watch: { ignored: ["**/src-tauri/**", "**/data/**"] } },
  preview: { proxy },
  // the palette test reads the tokens as text (src/lib/palette.test.ts)
  test: { include: ["src/**/*.test.ts"], css: { include: /styles\.css/ } },
});
