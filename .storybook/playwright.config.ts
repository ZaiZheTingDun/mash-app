import { defineConfig } from "@playwright/test";

const baseURL = "http://127.0.0.1:6092";

export default defineConfig({
  testMatch: "visual.spec.ts",
  fullyParallel: true,
  workers: 2,
  reporter: "list",
  updateSnapshots: "none",
  snapshotPathTemplate: "{testDir}/snapshots/{platform}/{arg}{ext}",
  outputDir: "./test-results",
  use: {
    baseURL,
    locale: "zh-CN",
    reducedMotion: "reduce",
    deviceScaleFactor: 1,
  },
  webServer: {
    cwd: process.cwd(),
    command: "vite preview --config .storybook/vite.config.ts --outDir storybook-static --host 127.0.0.1 --port 6092 --strictPort",
    url: baseURL + "/index.json",
  },
});
