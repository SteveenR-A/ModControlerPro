import { defineConfig } from "@playwright/test";

export default defineConfig({
  testDir: "./tests/ui",
  fullyParallel: true,
  forbidOnly: !!process.env.CI,
  retries: process.env.CI ? 1 : 0,
  workers: 2,
  reporter: "list",
  use: { channel: "chromium", baseURL: "http://127.0.0.1:1422", viewport: { width: 1280, height: 820 }, trace: "retain-on-failure" },
  webServer: { command: "npm run dev -- --host 127.0.0.1 --port 1422", url: "http://127.0.0.1:1422", reuseExistingServer: false, timeout: 30_000 },
});
