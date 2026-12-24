// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { defineConfig } from "@playwright/test";

// The tests share one running app, so they run one after another.
export default defineConfig({
  testDir: "e2e",
  testMatch: "*.spec.ts",
  workers: 1,
  use: { actionTimeout: 5000 },
  timeout: 40_000,
  reporter: "list",
  expect: { timeout: 6000 },
  webServer: {
    command: "node e2e/dev.ts",
    url: "http://127.0.0.1:9340/json/version",
    timeout: 240_000,
    reuseExistingServer: true,
  },
});
