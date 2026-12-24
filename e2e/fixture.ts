// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

// Builds the folders the tests work on. Everything lives in `.fixtures/`, and
// nothing outside it is ever written or removed.
import { randomBytes } from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

export const BASE = path.join(path.dirname(fileURLToPath(import.meta.url)), "..", ".fixtures");
export const HOME = path.join(BASE, "Demo drive");
const MB = 1024 ** 2;
const DAY = 86_400_000;

function put(rel: string, size: number, ageDays = 3, body?: Buffer): string {
  const p = path.join(HOME, rel);
  fs.mkdirSync(path.dirname(p), { recursive: true });
  fs.writeFileSync(p, body ?? randomBytes(size));
  const t = new Date(Date.now() - ageDays * DAY);
  fs.utimesSync(p, t, t);
  return p;
}

export function build(): string {
  fs.rmSync(HOME, { recursive: true, force: true, maxRetries: 5 });
  put("Projects/web-shop/package.json", 0, 400, Buffer.from('{"name":"web-shop"}'));
  put("Projects/web-shop/src/main.ts", 9000, 400);
  for (let i = 0; i < 40; i++) put(`Projects/web-shop/node_modules/lib-${i}/index.js`, 60_000, 420);
  put("Projects/api-server/Cargo.toml", 0, 12, Buffer.from("[package]\nname='api'\n"));
  put("Projects/api-server/src/main.rs", 14_000, 12);
  put("Projects/api-server/target/debug/api.exe", 9 * MB, 12);
  put("Projects/api-server/target/debug/deps/api.pdb", 14 * MB, 12);
  put("Projects/tide-app/build.gradle.kts", 900, 250);
  put("Projects/tide-app/app/src/Main.kt", 12_000, 250);
  put("Projects/tide-app/.gradle/8.9/fileHashes.bin", 3 * MB, 250);
  put("Downloads/PhotoEditor-Setup-4.2.exe", 11 * MB, 300);
  put("Downloads/printer-driver.msi", 5 * MB, 700);
  put("Downloads/linux-desktop.iso", 26 * MB, 500);
  put("Downloads/invoice-march.pdf", 300_000, 200);
  const film = randomBytes(18 * MB);
  put("Videos/Coast walk 2023.mp4", 0, 800, film);
  put("Videos/Old copies/Coast walk 2023 (1).mp4", 0, 700, film);
  put("Backup/Coast walk.mp4", 0, 650, film);
  put("Videos/Harbour at night.mkv", 120 * MB, 1200);
  const photo = randomBytes(4 * MB);
  put("Photos/2022/IMG_0412.jpg", 0, 900, photo);
  put("Photos/Best of/harbour.jpg", 0, 880, photo);
  for (let i = 0; i < 24; i++) put(`Photos/2022/IMG_05${10 + i}.jpg`, 1.5 * MB, 900);
  put(
    "Documents/A folder with quite a long name, as people do write/Annual report, final version (2), checked and signed off by everyone.docx",
    2 * MB,
    90,
  );
  put("Documents/Unicode/Fähre 船 ⛴.txt", 2000, 90);
  // Two names for one file: not a duplicate.
  const linked = put("Music/album.flac", 8 * MB, 60);
  fs.linkSync(linked, path.join(HOME, "Music", "album (same file).flac"));
  // A junction that must never be followed.
  fs.symlinkSync(path.join(HOME, "Photos"), path.join(HOME, "Documents", "Link to photos"), "junction");
  fs.mkdirSync(path.join(HOME, "Empty folder"));
  return HOME;
}

export function fresh(name: string): string {
  const p = path.join(BASE, name);
  fs.rmSync(p, { recursive: true, force: true, maxRetries: 5 });
  fs.mkdirSync(p, { recursive: true });
  return p;
}
