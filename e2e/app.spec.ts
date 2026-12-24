// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { type Browser, expect, type Page, test } from "@playwright/test";
import { connect, invoke, theme } from "./drive.ts";
import { BASE, build, HOME } from "./fixture.ts";

test.describe.configure({ mode: "serial" });

let browser: Browser;
let page: Page;
const faults: string[] = [];
const at = (rel: string) => path.join(HOME, rel);
const there = (rel: string) => fs.existsSync(at(rel));
const key = async (k: string) => {
  // Page keys are ignored while a dialog is still closing.
  if (k.startsWith("Control+") && k !== "Control+k") await expect(page.getByRole("dialog")).toHaveCount(0);
  await page.keyboard.press(k);
};
const list = (name: string | RegExp) => page.getByRole("grid", { name });
const row = (grid: string | RegExp, text: string | RegExp) =>
  list(grid).getByRole("row").filter({ hasText: text });
const tick = (grid: string | RegExp, text: string | RegExp) => row(grid, text).getByRole("checkbox").click();
const dialog = (name: string | RegExp) => page.getByRole("dialog", { name });
const button = (name: string | RegExp) => page.getByRole("button", { name });

interface Logged {
  id: number;
  state: string;
  original: string;
}
const log = () => invoke<Logged[]>(page, "removal_log");

async function openFixture(): Promise<void> {
  await key("Control+o");
  await expect(page.getByRole("application")).toBeVisible();
  await expect(page.getByRole("navigation", { name: "Folder" })).toContainText("Demo drive");
}

async function offerPermanent(on: boolean): Promise<void> {
  const box = page.getByRole("checkbox", { name: "Offer to delete for good in the review" });
  if ((await box.getAttribute("aria-checked")) !== String(on)) await box.click();
  await expect(box).toHaveAttribute("aria-checked", String(on));
}

async function emptyBasket(): Promise<void> {
  if (await button("Empty basket").isVisible()) await button("Empty basket").click();
}

test.beforeAll(async () => {
  build();
  ({ browser, page } = await connect());
  page.setDefaultTimeout(8000);
  page.setDefaultNavigationTimeout(30_000);
  page.on("console", (m) => m.type() === "error" && faults.push(m.text()));
  page.on("pageerror", (e) => faults.push(e.message));
  await invoke(page, "close_survey");
  await page.reload();
  await expect(button("Open the sample survey")).toBeVisible();
});

test.afterAll(async () => {
  // Nothing made by these tests may stay in the Recycle Bin.
  const left = (await log()).filter((r) => r.state === "recycled").map((r) => r.id);
  if (left.length > 0) await invoke(page, "undo_removals", { ids: left });
  expect((await log()).filter((r) => r.state === "recycled")).toEqual([]);
  await browser.close();
  expect(faults).toEqual([]);
});

test("the sample opens and can never be removed", async () => {
  await button("Open the sample survey").click();
  await expect(page.getByText("Sample survey, not a real drive")).toBeVisible();
  await tick("Contents of this folder", /^Photos/);
  await button("Review and remove…").click();
  await expect(dialog("Review before removing")).toContainText("so nothing here can be removed");
  await expect(dialog("Review before removing").getByRole("button", { name: /Move 1 item/ })).toBeDisabled();
  await key("Escape");
  await emptyBasket();
});

test("a folder is surveyed, with keys to move around", async () => {
  await openFixture();
  await expect(page.getByText("Every folder was opened.")).toBeVisible();
  const map = page.getByRole("application");
  await map.focus();
  await key("ArrowRight");
  await key("Home");
  const grid = list("Contents of this folder");
  await grid.focus();
  await key("Home");
  await key("Enter");
  await expect(page.getByRole("navigation", { name: "Folder" }).getByRole("button")).toHaveCount(2);
  await key("Backspace");
  await expect(page.getByRole("navigation", { name: "Folder" }).getByRole("button")).toHaveCount(1);
  await key("Alt+ArrowLeft");
  await expect(page.getByRole("navigation", { name: "Folder" }).getByRole("button")).toHaveCount(2);
  await key("Backspace");
  await key("Control+r");
  await expect(page.getByRole("button", { name: "Rings" })).toHaveAttribute("aria-pressed", "true");
  await key("Control+r");
});

test("switching pages wins over a step up that is still under way", async () => {
  await list("Contents of this folder").focus();
  await key("Home");
  await key("Enter");
  await expect(page.getByRole("navigation", { name: "Folder" }).getByRole("button")).toHaveCount(2);
  await page.evaluate(() => {
    for (const init of [{ key: "Backspace" }, { key: "4", ctrlKey: true }])
      window.dispatchEvent(new KeyboardEvent("keydown", { ...init, bubbles: true, cancelable: true }));
  });
  await page.waitForTimeout(500);
  await expect(list("Developer caches")).toBeVisible();
  await key("Control+1");
});

test("an unused cache goes to the Recycle Bin and comes back whole", async () => {
  await key("Control+4");
  await expect(row("Developer caches", "node_modules")).toContainText("Node.js");
  await expect(row("Developer caches", "target")).toContainText("Rust");
  await expect(row("Developer caches", ".gradle")).toContainText("Gradle");
  await button(/Add those unused for 6 months/).click();
  await expect(page.getByText("2 items in the basket")).toBeVisible();
  const before = fs.readFileSync(at("Projects/web-shop/node_modules/lib-7/index.js"));
  await key("Control+Enter");
  await dialog("Review before removing")
    .getByRole("button", { name: "Move 2 items to the Recycle Bin" })
    .click();
  await expect(dialog("2 items moved to the Recycle Bin")).toBeVisible();
  expect(there("Projects/web-shop/node_modules")).toBe(false);
  expect(there("Projects/tide-app/.gradle")).toBe(false);
  expect(there("Projects/web-shop/src/main.ts")).toBe(true);
  await dialog("2 items moved to the Recycle Bin").getByRole("button", { name: "Undo" }).click();
  await expect(page.getByText("2 items are back in their places.")).toBeVisible();
  expect(fs.readFileSync(at("Projects/web-shop/node_modules/lib-7/index.js")).equals(before)).toBe(true);
  await expect(row("Developer caches", "node_modules")).toBeVisible();
});

test("a file that changes after the review is left alone", async () => {
  await key("Control+7");
  await tick("Installers in Downloads", "printer-driver.msi");
  await tick("Installers in Downloads", "PhotoEditor-Setup");
  await key("Control+Enter");
  const go = dialog("Review before removing").getByRole("button", {
    name: "Move 2 items to the Recycle Bin",
  });
  await expect(go).toBeEnabled();
  fs.appendFileSync(at("Downloads/printer-driver.msi"), "changed");
  await go.click();
  const result = dialog("1 item moved to the Recycle Bin");
  await expect(result).toContainText("1 item left in place");
  await expect(result).toContainText("printer-driver.msi");
  expect(there("Downloads/printer-driver.msi")).toBe(true);
  expect(there("Downloads/PhotoEditor-Setup-4.2.exe")).toBe(false);
  await result.getByRole("button", { name: "Done" }).click();
  await key("Control+z");
  await expect(page.getByText("1 item is back in its place.")).toBeVisible();
  expect(there("Downloads/PhotoEditor-Setup-4.2.exe")).toBe(true);
  await emptyBasket();
});

test("duplicates are found, and the last copy always stays", async () => {
  await key("Control+5");
  await button("Find duplicates").click();
  await expect(page.getByText("3 copies of 18.0 MB")).toBeVisible();
  await expect(page.getByText("2 copies of 4.00 MB")).toBeVisible();
  // One file with two names is not a copy.
  await expect(page.getByText("album.flac")).toHaveCount(0);
  await button("Add all but the oldest copy").click();
  await expect(page.getByText("3 items in the basket")).toBeVisible();
  await page.getByRole("checkbox", { name: /Coast walk 2023.mp4 in Videos/ }).click();
  await expect(page.getByText("4 items in the basket")).toBeVisible();
  await key("Control+Enter");
  await expect(dialog("Review before removing")).toContainText("would remove every copy");
  await expect(
    dialog("Review before removing").getByRole("button", { name: "Move 1 item to the Recycle Bin" }),
  ).toBeEnabled();
  await key("Escape");
  await emptyBasket();
});

test("large files can be filtered and shown on the map", async () => {
  await key("Control+6");
  await expect(row("Large and old files", "Harbour at night.mkv")).toBeVisible();
  await expect(list("Large and old files").getByRole("rowgroup").getByRole("row")).toHaveCount(1);
  await page.getByRole("combobox", { name: "Smallest size" }).click();
  await page.getByRole("option", { name: "Any size" }).click();
  await page.getByRole("textbox", { name: "Part of the name" }).fill("fähre");
  await expect(list("Large and old files").getByRole("rowgroup").getByRole("row")).toHaveCount(1);
  await row("Large and old files", "Fähre").dblclick();
  await expect(page.getByRole("navigation", { name: "Folder" })).toContainText("Unicode");
});

test("the palette finds folders", async () => {
  await key("Control+k");
  await page.keyboard.type("best of");
  await expect(page.getByRole("option", { name: /Best of/ })).toBeVisible();
  await key("Enter");
  await expect(page.getByRole("navigation", { name: "Folder" })).toContainText("Best of");
});

test("a folder with a junction goes without what the junction leads to", async () => {
  await key("Control+1");
  await page.getByRole("navigation", { name: "Folder" }).getByRole("button").first().click();
  await tick("Contents of this folder", /^Documents/);
  await key("Control+Enter");
  await expect(dialog("Review before removing")).toContainText("Only the links go");
  await dialog("Review before removing")
    .getByRole("button", { name: /Move 1 item/ })
    .click();
  await expect(dialog("1 item moved to the Recycle Bin")).toBeVisible();
  expect(there("Documents")).toBe(false);
  expect(fs.readdirSync(at("Photos/2022")).length).toBe(25);
  await dialog("1 item moved to the Recycle Bin").getByRole("button", { name: "Undo" }).click();
  // The dialog closes once everything is back.
  await expect(page.getByRole("dialog")).toHaveCount(0);
  expect(fs.lstatSync(at("Documents/Link to photos")).isSymbolicLink()).toBe(true);
});

test("deleting for good has to be switched on and confirmed", async () => {
  await key("Control+,");
  await offerPermanent(true);
  await key("Control+7");
  await tick("Installers in Downloads", "linux-desktop.iso");
  await key("Control+Enter");
  const d = dialog("Review before removing");
  await d.getByRole("checkbox", { name: /Delete for good/ }).click();
  const go = d.getByRole("button", { name: "Delete 1 item for good" });
  await expect(go).toBeDisabled();
  await d.getByRole("checkbox", { name: /will be gone for good/ }).click();
  await go.click();
  await expect(dialog("1 item deleted")).toBeVisible();
  expect(there("Downloads/linux-desktop.iso")).toBe(false);
  await dialog("1 item deleted").getByRole("button", { name: "Done" }).click();
  await key("Control+8");
  await expect(page.getByText("Deleted for good").first()).toBeVisible();
  await key("Control+,");
  await offerPermanent(false);
});

test("the sample shows what changed before anything is surveyed", async () => {
  await key("Control+1");
  await key("Control+k");
  await page.keyboard.type("sample survey");
  await key("Enter");
  await expect(page.getByText("Sample survey, not a real drive")).toBeVisible();
  await key("Control+2");
  await expect(page.getByText(/holds .* more than on/)).toBeVisible();
  await expect(page.getByRole("heading", { name: "You cleared these before" })).toBeVisible();
  await expect(page.getByText("Cleared 3 times")).toBeVisible();
  await page.getByRole("row", { name: /Old phone backup/ }).scrollIntoViewIfNeeded();
  await expect(page.getByRole("row", { name: /Old phone backup/ })).toContainText("−13.9 GB");
  await openFixture();
});

test("programs show what they really hold, and why", async () => {
  await key("Control+k");
  await page.keyboard.type("sample survey");
  await key("Enter");
  await expect(page.getByText("Sample survey, not a real drive")).toBeVisible();
  await key("Control+3");
  const docker = page.getByRole("row", { name: /Docker Desktop/ });
  await expect(docker).toContainText("2.80 GB");
  await expect(docker).toContainText("33.2 GB");
  await expect(docker).toContainText("+13.3 GB");
  await docker.getByRole("button").click();
  const places = page.getByRole("complementary", { name: "Folders of Docker Desktop" });
  await expect(places).toContainText("30.4 GB more than Windows shows");
  await expect(places).toContainText("Installed here");
  await expect(places).toContainText("Known folder");
  // The arrow keys move through the list.
  await key("ArrowDown");
  await expect(page.getByRole("complementary", { name: "Folders of Rail Baron 4" })).toBeVisible();
  await button(/No program found/).click();
  await expect(list("Folders that fit no program")).toContainText("Quillpad");
  await button("Programs").last().click();
  await docker.getByRole("button").click();
  await places
    .getByRole("button", { name: /wsl|^Docker/ })
    .first()
    .click();
  await expect(page.getByRole("region", { name: "Details" })).toContainText("Belongs to Docker Desktop");

  // The summary, without touching the clipboard of whoever uses this PC.
  await key("Control+2");
  await expect(page.getByText(/Grew most: Docker Desktop/)).toBeVisible();
  await page.evaluate(() => {
    navigator.clipboard.writeText = async (t) => {
      document.documentElement.dataset.copied = t;
    };
  });
  await button("Copy summary").click();
  const copied = await page.evaluate(() => document.documentElement.dataset.copied);
  expect(copied).toMatch(/\+13\.3 GB {2}Docker Desktop/);
  await openFixture();
});

test("no main screen breaks an automated accessibility rule", async () => {
  test.setTimeout(150_000);
  const source = fs.readFileSync("node_modules/axe-core/axe.min.js", "utf8");
  await page.evaluate(source);
  const faults: string[] = [];
  const check = async (where: string) => {
    await page.waitForTimeout(400);
    const found = await page.evaluate(async () => {
      const axe = (window as unknown as { axe: { run: (o: object) => Promise<Found> } }).axe;
      interface Found {
        violations: { id: string; nodes: { html: string; failureSummary: string }[] }[];
      }
      const tags = ["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa", "best-practice"];
      const r = await axe.run({ runOnly: { type: "tag", values: tags } });
      return r.violations.map(
        (v) =>
          `${v.id} x${v.nodes.length}: ${v.nodes[0]?.html.slice(0, 170)} ${v.nodes[0]?.failureSummary.slice(0, 200)}`,
      );
    });
    faults.push(...found.map((f) => `${where}: ${f}`));
  };
  for (const t of ["light", "dark"] as const) {
    await theme(page, t);
    for (const n of [1, 2, 3, 4, 5, 6, 7, 8]) {
      await key(`Control+${n}`);
      await check(`${t} page ${n}`);
    }
    await key("Control+,");
    await check(`${t} settings`);
    await key("Control+1");
    for (const [open, name] of [
      ["Control+k", "palette"],
      ["?", "shortcuts"],
    ] as const) {
      await key(open);
      await check(`${t} ${name}`);
      await key("Escape");
      await page.getByRole("dialog").waitFor({ state: "detached" });
    }
  }
  await theme(page, "light");
  // The two places where a decision is made: what to survey, what to remove.
  await key("Control+4");
  await tick("Developer caches", "node_modules");
  await key("Control+Enter");
  await dialog("Review before removing").waitFor();
  await check("review");
  await key("Escape");
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await tick("Developer caches", "node_modules");
  await key("Control+w");
  await expect(page.getByText("Which place should")).toBeVisible();
  await check("start");
  await openFixture();
  expect(faults.join("\n")).toBe("");
});

test("the next visit shows what grew, why, and what to clear again", async () => {
  // First visit: clear one cache.
  const cache = "Projects/tide-app/.gradle";
  await key("Control+4");
  await tick("Developer caches", ".gradle");
  await key("Control+Enter");
  await dialog("Review before removing")
    .getByRole("button", { name: /Move 1 item/ })
    .click();
  await dialog("1 item moved to the Recycle Bin").getByRole("button", { name: "Done" }).click();
  expect(there(cache)).toBe(false);
  const first = (await log())[0]?.id ?? 0;

  try {
    // Meanwhile the build ran again and an album arrived.
    fs.mkdirSync(at(`${cache}/9.0`), { recursive: true });
    fs.writeFileSync(at(`${cache}/9.0/fileHashes.bin`), Buffer.alloc(5 * 1024 ** 2, 3));
    fs.writeFileSync(at("Music/new.flac"), Buffer.alloc(48 * 1024 ** 2, 7));

    // Second visit.
    await key("Control+1");
    await key("F5");
    await expect(page.getByRole("application")).toBeVisible();
    await page.getByRole("button", { name: /^Since .*\+/ }).click();
    await expect(page.getByText(/Demo drive holds .* more than on/)).toContainText("Music (+48.0 MB)");
    await expect(page.getByRole("row", { name: /Music/ })).toContainText("+48.0 MB");
    await page.getByRole("button", { name: /^Music/ }).click();
    await expect(page.getByRole("complementary", { name: "Why it changed" })).toContainText("new.flac");
    await expect(page.getByText("Cleared once, last today")).toBeVisible();
    await button(/Add to the basket again/).click();
    await expect(page.getByText("1 item in the basket")).toBeVisible();

    // The review is the same as ever, and so is undo.
    await key("Control+Enter");
    await dialog("Review before removing")
      .getByRole("button", { name: /Move 1 item/ })
      .click();
    const done = dialog("1 item moved to the Recycle Bin");
    await expect(done).toBeVisible();
    expect(there(cache)).toBe(false);
    await expect(page.getByRole("heading", { name: "You cleared these before" })).toHaveCount(0);
    await done.getByRole("button", { name: "Undo" }).click();
    await expect(page.getByRole("dialog")).toHaveCount(0);
    expect(there(`${cache}/9.0/fileHashes.bin`)).toBe(true);
  } finally {
    // Bring the first one back as well, so nothing stays in the bin.
    fs.rmSync(at(cache), { recursive: true, force: true });
    await invoke(page, "undo_removals", { ids: [first] });
  }
  expect(there(`${cache}/8.9/fileHashes.bin`)).toBe(true);
});

test("the daily look is off until it is wanted", async () => {
  await key("Control+,");
  const box = page.getByRole("checkbox", { name: "Tell me when a drive fills up" });
  await expect(box).toHaveAttribute("aria-checked", "false");
  await box.click();
  await expect(box).toHaveAttribute("aria-checked", "true");
  await page.reload();
  await key("Control+,");
  await expect(box).toHaveAttribute("aria-checked", "true");
  await box.click();
  await expect(box).toHaveAttribute("aria-checked", "false");
});

test("messages never cover the page", async () => {
  await key("Control+1");
  await button("Export").click();
  await page.getByRole("menuitem", { name: "This folder as CSV…" }).click();
  const message = page.getByRole("status").getByText(/Exported/);
  await expect(message).toBeVisible();
  const a = await message.boundingBox();
  const b = await page.getByRole("region", { name: "Details" }).boundingBox();
  expect((b?.y ?? 0) + (b?.height ?? 0)).toBeLessThanOrEqual((a?.y ?? 0) + 1);
});

test("exports hold every entry", async () => {
  await key("Control+1");
  for (const [format, ext] of [
    ["CSV", "csv"],
    ["JSON", "json"],
  ] as const) {
    await button("Export").click();
    await page.getByRole("menuitem", { name: `This folder as ${format}…` }).click();
    await expect(page.getByText(new RegExp(`Exported .*\\.${ext}`))).toBeVisible();
  }
  const dir = path.join(BASE, "exports");
  const read = (ext: string) => {
    const f = fs.readdirSync(dir).find((n) => n.startsWith("roomier-survey") && n.endsWith(ext));
    return fs.readFileSync(path.join(dir, f ?? ""), "utf8");
  };
  expect(() => JSON.parse(read(".json"))).not.toThrow();
  expect(read(".json")).toContain("Harbour at night.mkv");
  expect(read(".csv")).toContain('final version (2), checked and signed off by everyone.docx",file,');
});

test("settings and the open survey outlive a reload", async () => {
  await key("Control+,");
  await button("Dark").click();
  await expect(page.locator("html")).toHaveAttribute("data-theme", "dark");
  await page.reload();
  await expect(page.locator("html")).toHaveAttribute("data-theme", "dark");
  await expect(page.getByRole("application")).toBeVisible();
  await key("Control+,");
  await button("Light").click();
  await expect(page.locator("html")).toHaveAttribute("data-theme", "light");
});

test("a survey that cannot run says so and keeps the old one", async () => {
  const away = path.join(BASE, "Moved away");
  fs.renameSync(HOME, away);
  try {
    await key("F5");
    await expect(page.getByRole("status")).toContainText(/\w+/);
    await key("Control+1");
    await expect(page.getByRole("application")).toBeVisible();
  } finally {
    fs.renameSync(away, HOME);
  }
});

test("a folder closed to the account is named, not skipped in silence", async () => {
  const shut = at("Photos/Best of");
  execFileSync("icacls", [shut, "/deny", `${process.env.USERNAME}:(RD)`]);
  try {
    await key("F5");
    await page.getByRole("button", { name: /1 folder could not be opened/ }).click();
    await expect(dialog("Folders that could not be opened")).toContainText("Best of");
    await key("Escape");
  } finally {
    execFileSync("icacls", [shut, "/remove:d", `${process.env.USERNAME}`]);
  }
});
