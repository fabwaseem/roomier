// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

// Pictures of every main screen, from the sample and from generated folders.
// Run with the test app open: node e2e/tour.ts [folder] [width] [height] [scale]
import fs from "node:fs";
import path from "node:path";
import { connect, invoke, size, theme } from "./drive.ts";
import { build, HOME } from "./fixture.ts";

const [, , root = "docs/screenshots", w = "1440", h = "900", scale = "1"] = process.argv;
const MB = 1024 ** 2;
const { page } = await connect();
page.setDefaultTimeout(12_000);
page.setDefaultNavigationTimeout(30_000);
const faults: string[] = [];
page.on("pageerror", (e) => faults.push(e.message));
const key = (k: string) => page.keyboard.press(k);
const button = (name: string | RegExp) => page.getByRole("button", { name });
const row = (grid: string, text: string | RegExp) =>
  page.getByRole("grid", { name: grid }).getByRole("row").filter({ hasText: text });
const closed = () => page.getByRole("dialog").waitFor({ state: "detached" });

await size(page, Number(w), Number(h), Number(scale));
await page.evaluate(() => localStorage.clear());
for (const t of ["light", "dark"] as const) {
  const out = path.join(root, t);
  fs.mkdirSync(out, { recursive: true });
  const shot = async (name: string, wait = 450) => {
    await page.waitForTimeout(wait);
    await page.screenshot({ path: path.join(out, `${name}.png`) });
  };
  const start = async () => {
    await invoke(page, "close_survey");
    await page.reload();
    await page.getByText("Which place should").waitFor();
  };
  build();
  await invoke(page, "clear_recent");
  for (const s of await invoke<{ id: number }[]>(page, "snapshots"))
    await invoke(page, "snapshot_delete", { id: s.id });
  await start();
  await theme(page, t);
  await page.mouse.move(5, 400);
  await shot("01-start");
  await key("Control+4");
  await shot("31-needs-survey");
  await key("Control+1");

  // The sample.
  await button("Open the sample survey").click();
  await page.getByRole("application").waitFor();
  await shot("02-map", 900);
  await row("Contents of this folder", "Code").click();
  await shot("03-map-selected");
  await key("Control+r");
  await shot("04-rings", 700);
  await key("Control+r");
  await row("Contents of this folder", "Models").getByRole("checkbox").click();
  await shot("05-basket", 700);
  await button("Empty basket").click();
  await key("Control+k");
  await shot("07-palette");
  await page.keyboard.type("harbour");
  await shot("08-palette-find", 700);
  await key("Escape");
  await closed();
  await key("Control+2");
  await page.getByText(/holds .* more than on/).waitFor();
  await shot("14-changes", 700);
  await key("Control+3");
  await page.getByText(/Windows hold/).waitFor();
  await shot("29-programs", 700);
  await page.getByRole("button", { name: /No program found/ }).click();
  await shot("35-no-program", 700);
  for (const [k, name] of [
    ["4", "09-caches"],
    ["5", "10-duplicates-empty"],
    ["6", "12-large"],
    ["7", "13-installers"],
    ["8", "15-log"],
  ] as const) {
    await key(`Control+${k}`);
    await shot(name, 700);
  }
  await key("Control+,");
  await shot("16-settings");
  await button("Read all explanations").click();
  await shot("17-rules", 700);
  await key("Escape");
  await closed();
  await key("?");
  await shot("18-shortcuts");
  await key("Escape");
  await closed();

  // Generated folders: a first visit.
  await key("Control+o");
  await page.getByText("Every folder was opened.").waitFor({ state: "attached" });
  await shot("20-fixture", 900);
  const map = await page.getByRole("application").boundingBox();
  if (map) await page.mouse.move(map.x + map.width * 0.3, map.y + map.height * 0.4);
  await shot("22-hover", 900);
  await page.mouse.move(5, 400);
  await row("Contents of this folder", "Downloads").click({ button: "right" });
  await shot("21-context-menu");
  await key("Escape");
  await key("Control+5");
  await button("Find duplicates").click();
  await button("Add all but the oldest copy").waitFor();
  await shot("23-duplicates");
  await key("Control+4");
  await button(/Add those unused for 6 months/).click();
  await page.getByText("2 items in the basket").waitFor();
  await key("Control+Enter");
  await page.getByRole("button", { name: /Move 2 items/ }).waitFor();
  await shot("24-review", 700);
  await page.getByRole("button", { name: /Move 2 items/ }).click();
  await page.getByRole("dialog", { name: /2 items moved/ }).waitFor();
  await shot("25-result");
  await button("Done").click();
  await closed();
  await key("Control+8");
  await shot("26-log", 700);

  // A later visit: a cache is back, and an album has arrived.
  const gone = (await invoke<{ id: number; state: string }[]>(page, "removal_log")).filter(
    (r) => r.state === "recycled",
  );
  const caches = ["Projects/tide-app/.gradle", "Projects/web-shop/node_modules"].map((p) =>
    path.join(HOME, p),
  );
  try {
    for (const [i, c] of caches.entries()) {
      fs.mkdirSync(path.join(c, "new"), { recursive: true });
      fs.writeFileSync(path.join(c, "new", "index.bin"), Buffer.alloc((5 + i * 4) * MB, 3));
    }
    fs.writeFileSync(path.join(HOME, "Music", "Harbour songs.flac"), Buffer.alloc(48 * MB, 7));
    await key("Control+1");
    await key("F5");
    await button(/^Since /).waitFor();
    await key("Control+2");
    await page.getByRole("heading", { name: "You cleared these before" }).waitFor();
    await shot("28-changes", 700);
  } finally {
    // Nothing stays in the Recycle Bin.
    for (const c of caches) fs.rmSync(c, { recursive: true, force: true });
    await invoke(page, "undo_removals", { ids: gone.map((r) => r.id) });
  }
  await key("Control+1");
  await key("Control+8");
  await shot("27-log-undone", 900);

  // Deleting for good, as far as the question.
  const info = await invoke<{ settings: object }>(page, "app_info");
  await invoke(page, "save_settings", { settings: { ...info.settings, offerPermanent: true } });
  await start();
  await key("Control+o");
  await page.getByRole("application").waitFor();
  await key("Control+7");
  await row("Installers in Downloads", "linux-desktop.iso").getByRole("checkbox").click();
  await page.getByText("1 item in the basket").waitFor();
  await key("Control+Enter");
  await page.getByRole("checkbox", { name: /Delete for good/ }).click();
  await shot("32-permanent", 700);
  await key("Escape");
  await closed();
  await invoke(page, "save_settings", { settings: info.settings });
  await start();
  await shot("30-start-recent");
}
const left = await invoke<{ state: string }[]>(page, "removal_log");
if (left.some((r) => r.state === "recycled")) throw new Error("something was left in the Recycle Bin");
if (faults.length > 0) throw new Error(faults.join("\n"));
process.exit(0);
