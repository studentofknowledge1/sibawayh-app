import { defineConfig, devices } from "@playwright/test";

// The Tauri window cannot be driven: the tests run against the app's /v1 API on 127.0.0.1, served on the test db by
// e2e/server (a fresh user.db, the first-run build, the loopback server switched on), in Chromium and WebKit.
// The screens (ui-*.spec.ts) run on the built frontend, served by `vite preview` on 127.0.0.1, which passes `/v1` to
// that API (vite.config.ts).
// The machine is shared: 2 workers. No retries: a flaky test is fixed, never retried.
// The first-run build of the test db is waited for once, by the `ready` project, within its own time; the tests then
// keep Playwright's 30 s. Every project shares the server's one user.db: the tests that change what all of them read
// (the settings, the whole history) are in *.serial.spec.ts, run after the others, one browser after the other.
const port = Number(process.env.E2E_PORT ?? 28471);
export const api = `http://127.0.0.1:${port}`;
const uiPort = Number(process.env.E2E_UI_PORT ?? 28481);
const serial = /\.serial\.spec\.ts$/;
// Playwright empties its output folder at the start: each run of tools/ci.sh names its own (E2E_OUT)
const outputDir = process.env.E2E_OUT ?? "target/e2e/results";

export default defineConfig({
  testDir: "e2e/tests",
  outputDir,
  workers: 2,
  retries: 0,
  forbidOnly: !!process.env.CI,
  reporter: [["list"]],
  use: { baseURL: api, trace: "retain-on-failure" },
  projects: [
    { name: "ready", testMatch: /ready\.setup\.ts/ },
    { name: "chromium", use: { ...devices["Desktop Chrome"] }, dependencies: ["ready"], testIgnore: serial },
    { name: "webkit", use: { ...devices["Desktop Safari"] }, dependencies: ["ready"], testIgnore: serial },
    // one worker each: a repeat (--repeat-each) never runs beside another
    {
      name: "chromium-serial",
      use: { ...devices["Desktop Chrome"] },
      testMatch: serial,
      workers: 1,
      dependencies: ["chromium", "webkit"],
    },
    {
      name: "webkit-serial",
      use: { ...devices["Desktop Safari"] },
      testMatch: serial,
      workers: 1,
      dependencies: ["chromium-serial"],
    },
  ],
  webServer: [
    {
      command:
        `CARGO_BUILD_JOBS=6 cargo run --quiet --manifest-path e2e/server/Cargo.toml --target-dir target/e2e/cargo -- ` +
        `testdata target/e2e/run ${port}`,
      url: `${api}/v1/status`,
      timeout: 600_000,
      reuseExistingServer: false,
      stdout: "pipe",
      stderr: "pipe",
    },
    {
      command: `npx vite build --logLevel warn && npx vite preview --host 127.0.0.1 --port ${uiPort} --strictPort`,
      env: { API_PORT: String(port) },
      url: `http://127.0.0.1:${uiPort}/`,
      timeout: 120_000,
      reuseExistingServer: false,
    },
  ],
});
