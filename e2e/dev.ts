// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

// Starts `tauri dev` for hands-on testing: own data folder, own web view
// profile, debugging on port 9340. Stops with Ctrl+C or when its parent ends.
import { spawn } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { BASE, build, fresh, HOME } from "./fixture.ts";

build();
fresh("data");
fs.mkdirSync(path.join(BASE, "exports"), { recursive: true });
const child = spawn("pnpm", ["tauri", "dev", "--no-watch"], {
  stdio: "inherit",
  shell: true,
  env: {
    ...process.env,
    ROOMIER_DATA_DIR: path.join(BASE, "data"),
    ROOMIER_TEST_EXPORT_DIR: path.join(BASE, "exports"),
    ROOMIER_TEST_FOLDER: HOME,
    ROOMIER_DEMO_DRIVES: "1",
    ROOMIER_TEST_TASKS: "1",
    WEBVIEW2_USER_DATA_FOLDER: path.join(BASE, "webview"),
    WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS:
      // Keep drawing while another window covers this one.
      "--remote-debugging-port=9340 --disable-features=CalculateNativeWinOcclusion --disable-backgrounding-occluded-windows",
  },
});
child.on("exit", (c) => process.exit(c ?? 0));
