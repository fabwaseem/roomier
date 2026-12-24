// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

// Pictures of states that pass quickly or need something to go wrong.
// Run with the test app open: node e2e/states.ts
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { connect, invoke, size, theme } from "./drive.ts";
import { BASE, build, HOME } from "./fixture.ts";

interface Internals {
  invoke: (command: string, args: unknown) => Promise<unknown>;
  transformCallback: (f: () => void) => number;
}

const { page } = await connect();
page.setDefaultTimeout(20_000);
const shut = path.join(HOME, "Photos", "Best of");
const away = path.join(BASE, "Moved away");
const big = path.join(BASE, "Archive drive");

if (!fs.existsSync(big)) {
  const names = ["Maps", "Field notes", "Photographs", "Aerial", "Elevation", "Letters", "Prints", "Tiles"];
  // Hard links make it large enough to take a second without filling the disk.
  for (const [n, name] of names.entries())
    for (let d = 0; d < 240; d++) {
      const dir = path.join(big, name, `Sheet ${d + 1}`);
      const first = path.join(big, name, `Sheet ${(d % 60) + 1}`);
      fs.mkdirSync(dir, { recursive: true });
      await Promise.all(
        Array.from({ length: 420 }, (_, i) =>
          d < 60
            ? fs.promises.writeFile(path.join(dir, `${i}.tif`), Buffer.alloc((n + 1) * 700))
            : fs.promises.link(path.join(first, `${i}.tif`), path.join(dir, `${i}.tif`)),
        ),
      );
    }
}
await size(page, 1440, 900);
// Start from the usual view, whatever was open before.
await page.evaluate(() => localStorage.clear());
for (const t of ["light", "dark"] as const) {
  const out = path.join("docs", "screenshots", t);
  const shot = (name: string) => page.screenshot({ path: path.join(out, `${name}.png`) });
  build();
  await invoke(page, "close_survey");
  await page.reload();
  await page.getByText("Which place should").waitFor();
  await theme(page, t);

  // One survey puts the folder in the recent list; the second is the picture.
  await page.evaluate((root) => {
    const i = (window as unknown as { __TAURI_INTERNALS__: Internals }).__TAURI_INTERNALS__;
    const onProgress = `__CHANNEL__:${i.transformCallback(() => {})}`;
    return i.invoke("start_survey", { path: root, mode: "folders", onProgress });
  }, big);
  await invoke(page, "close_survey");
  await page.reload();
  // Read one folder at a time, so that there is something to see.
  const { settings } = await invoke<{ settings: Record<string, unknown> }>(page, "list_volumes");
  await invoke(page, "save_settings", { settings: { ...settings, threads: 1 } });
  // It is still over in a moment, so try until the picture was taken in time.
  const live = page.getByText("Hatched folders are still being read.");
  for (let i = 0; i < 12; i++) {
    await page.getByRole("button", { name: big }).click();
    await live.waitFor();
    // The first figures have arrived once a folder is drawn.
    await page
      .locator("main .place, .hatch")
      .first()
      .waitFor({ timeout: 1500 })
      .catch(() => {});
    await page.waitForTimeout(20 * (i % 6));
    await shot("19-surveying");
    const inTime = (await live.isVisible()) && (await page.locator(".hatch").count()) > 0;
    await page.getByRole("application").waitFor();
    if (inTime) break;
    if (i === 11) throw new Error("the survey always finished before the picture");
    await invoke(page, "close_survey");
    await page.reload();
  }
  await invoke(page, "save_settings", { settings: { ...settings, threads: 0 } });
  await invoke(page, "close_survey");
  await page.reload();
  await page.getByText("Which place should").waitFor();
  await theme(page, t);

  execFileSync("icacls", [shut, "/deny", `${process.env.USERNAME}:(RD)`]);
  try {
    await page.keyboard.press("Control+o");
    await page.getByRole("button", { name: /could not be opened/ }).click();
    await page.getByRole("dialog").waitFor();
    await page.waitForTimeout(300);
    await shot("33-not-opened");
    await page.keyboard.press("Escape");
    await page.getByRole("dialog").waitFor({ state: "detached" });
  } finally {
    execFileSync("icacls", [shut, "/remove:d", `${process.env.USERNAME}`]);
  }
  fs.renameSync(HOME, away);
  try {
    await page.keyboard.press("F5");
    await page.getByRole("status").getByText(/\w/).first().waitFor();
    await page.waitForTimeout(300);
    await shot("34-survey-failed");
  } finally {
    fs.renameSync(away, HOME);
  }
}
process.exit(0);
