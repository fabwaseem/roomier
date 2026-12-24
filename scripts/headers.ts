// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

// Every source file written for this project starts with its licence.
//   node scripts/headers.ts        say which files lack it, for CI
//   node scripts/headers.ts --fix  add it
import fs from "node:fs";
import path from "node:path";

const LINES = ["SPDX-License-Identifier: AGPL-3.0-only", "Copyright (C) 2026 Waseem Anjum"];
/** Folders that hold built, downloaded or private things. */
const AWAY = new Set([
  "node_modules",
  "target",
  "dist",
  "release",
  "gen",
  "test-results",
  "playwright-report",
  "ISSUE_TEMPLATE",
]);
/** Folders with a dot in front are skipped, except this one. */
const DOTTED = new Set([".github"]);
/** Written by a program, or kept as its tool wants it. */
const SKIP = new Set([
  "src/lib/bindings.ts",
  "pnpm-lock.yaml",
  "pnpm-workspace.yaml",
  "rust-toolchain.toml",
  "src-tauri/Cargo.toml",
]);
const STYLE: Record<string, [string, string]> = {
  ".rs": ["// ", ""],
  ".ts": ["// ", ""],
  ".tsx": ["// ", ""],
  ".js": ["// ", ""],
  ".mjs": ["// ", ""],
  ".css": ["/* ", " */"],
  ".html": ["<!-- ", " -->"],
  ".sh": ["# ", ""],
  ".ps1": ["# ", ""],
  ".py": ["# ", ""],
  ".yml": ["# ", ""],
  ".yaml": ["# ", ""],
  ".toml": ["# ", ""],
  ".nsh": ["; ", ""],
};

function* files(dir: string): Generator<string> {
  for (const e of fs.readdirSync(dir, { withFileTypes: true })) {
    const at = path.posix.join(dir, e.name);
    if (e.isDirectory()) {
      if (!AWAY.has(e.name) && (!e.name.startsWith(".") || DOTTED.has(e.name))) yield* files(at);
    } else if (e.isFile() && !SKIP.has(at)) yield at;
  }
}

const fix = process.argv.includes("--fix");
const missing: string[] = [];
let checked = 0;
for (const f of files(".")) {
  const style = STYLE[path.extname(f)];
  if (!style) continue;
  checked++;
  const text = fs.readFileSync(f, "utf8");
  const header = LINES.map((l) => `${style[0]}${l}${style[1]}`);
  const start = text.split(/\r?\n/, 4);
  // A shebang or a doctype has to stay on the first line.
  const first = /^(#!(?!\[)|<!doctype)/i.test(text) ? 1 : 0;
  if (header.every((h, i) => start[first + i] === h)) continue;
  missing.push(f);
  if (fix) {
    const cut = first ? text.indexOf("\n") + 1 : 0;
    fs.writeFileSync(f, `${text.slice(0, cut)}${header.join("\n")}\n\n${text.slice(cut)}`);
  }
}

if (missing.length === 0) console.log(`All ${checked} source files name their licence.`);
else if (fix) console.log(`Added to ${missing.length} files.`);
else {
  console.error(`No licence header in:\n  ${missing.join("\n  ")}\nRun: node scripts/headers.ts --fix`);
  process.exitCode = 1;
}
