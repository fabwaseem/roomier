// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { fileURLToPath } from "node:url";
import tailwindcss from "@tailwindcss/vite";
import react from "@vitejs/plugin-react";
import { defineConfig } from "vitest/config";

export default defineConfig({
  plugins: [react(), tailwindcss()],
  clearScreen: false,
  resolve: { alias: { "@": fileURLToPath(new URL("./src", import.meta.url)) } },
  server: {
    port: 1440,
    strictPort: true,
    watch: { ignored: ["**/src-tauri/**", "**/.fixtures/**", "**/docs/**"] },
  },
  build: {
    // The content policy allows fonts from files only, so none may be inlined.
    assetsInlineLimit: 0,
    target: "chrome120",
    chunkSizeWarningLimit: 900,
  },
  test: { include: ["src/**/*.test.ts"] },
});
