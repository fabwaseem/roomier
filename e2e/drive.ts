// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

// Shared helpers: connect to the running app and take pictures.
import { type Browser, chromium, type Page } from "@playwright/test";

export const PORT = 9340;

export async function connect(): Promise<{ browser: Browser; page: Page }> {
  const browser = await chromium.connectOverCDP(`http://127.0.0.1:${PORT}`);
  const page = browser
    .contexts()[0]
    ?.pages()
    .find((p) => /localhost/.test(p.url()));
  if (!page) throw new Error("Roomier is not running with debugging on port 9340");
  return { browser, page };
}

/** Pretend the window has this size and scaling. */
export async function size(page: Page, width: number, height: number, scale = 1): Promise<void> {
  const cdp = await page.context().newCDPSession(page);
  await cdp.send("Emulation.setDeviceMetricsOverride", {
    width,
    height,
    deviceScaleFactor: scale,
    mobile: false,
  });
  await page.waitForTimeout(250);
}

type Internals = { __TAURI_INTERNALS__: { invoke: (c: string, a?: unknown) => Promise<unknown> } };

export function invoke<T>(page: Page, command: string, args: Record<string, unknown> = {}): Promise<T> {
  return page.evaluate(([c, a]) => (window as unknown as Internals).__TAURI_INTERNALS__.invoke(c, a), [
    command,
    args,
  ] as const) as Promise<T>;
}

export async function theme(page: Page, t: "light" | "dark"): Promise<void> {
  await page.keyboard.press("Control+k");
  await page.keyboard.type(`Use the ${t} theme`);
  await page.keyboard.press("Enter");
  await page.waitForFunction((x) => document.documentElement.dataset.theme === x, t);
  await page.waitForTimeout(250);
}
