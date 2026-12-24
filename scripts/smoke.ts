// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

// Starts a built app and waits until its window has asked for its settings,
// which proves that the program, its web view and the page all work.
//   node scripts/smoke.ts <program>
import { spawn } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";

const READY = "page is ready";
const LIMIT = 90_000;

const program = process.argv[2];
if (!program || !fs.existsSync(program)) throw new Error(`There is no program at ${program}`);
const dir = fs.mkdtempSync(path.join(os.tmpdir(), "smoke-"));
const app = spawn(path.resolve(program), [], {
  env: {
    ...process.env,
    RUST_LOG: "warn,roomier_lib=info",
    ROOMIER_DATA_DIR: dir,
    WEBVIEW2_USER_DATA_FOLDER: path.join(dir, "webview"),
  },
  stdio: ["ignore", "pipe", "pipe"],
});
let said = "";
let over = false;

function end(ok: boolean, why: string): void {
  if (over) return;
  over = true;
  clearTimeout(timer);
  app.kill();
  if (!ok) console.error(said);
  console.log(why);
  process.exit(ok ? 0 : 1);
}
const timer = setTimeout(() => end(false, `Not ready after ${LIMIT / 1000} seconds.`), LIMIT);
for (const out of [app.stdout, app.stderr])
  out.on("data", (d: Buffer) => {
    said += d.toString();
    // Stay a moment, so a crash right after the start is noticed too.
    if (said.includes(READY)) setTimeout(() => end(app.exitCode === null, "The app starts."), 3000);
  });
app.on("error", (e) => end(false, `It could not be started: ${e.message}`));
app.on("exit", (code) => end(false, `It ended by itself with code ${code}.`));
