import { defineConfig } from "@playwright/test"

export default defineConfig({
  testDir: "e2e",
  testMatch: ["run-throughs.ts", "site.ts"],
  // Each run-through has a program and a folder of its own.
  fullyParallel: true,
  workers: 3,
  // Longer than the slowest figure takes.
  timeout: 60_000,
  expect: { timeout: 20_000 },
  reporter: "list",
  use: {
    channel: "chrome",
    viewport: { width: 1440, height: 900 },
    locale: "en-GB",
    // "Another computer" finds this one by its name in the network without asking the network.
    launchOptions: { args: ["--host-resolver-rules=MAP *.local 127.0.0.1"] },
  },
  outputDir: "node_modules/.playwright",
})
