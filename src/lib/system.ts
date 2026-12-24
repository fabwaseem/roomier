// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

// The words, keys and paths of the system Roomier runs on.

const agent = globalThis.navigator?.userAgent ?? "";

export const SYSTEM: "windows" | "macos" | "linux" = /Windows/.test(agent)
  ? "windows"
  : /Mac/.test(agent)
    ? "macos"
    : "linux";
export const isWindows = SYSTEM === "windows";
export const isMac = SYSTEM === "macos";

/** Where removed things go. */
export const BIN = isWindows ? "Recycle Bin" : "Trash";
export const FILES = isWindows ? "File Explorer" : isMac ? "Finder" : "the file manager";
export const SEP = isWindows ? "\\" : "/";

/** Shortcuts are written the Windows way in the code. */
export const shown = (keys: string) =>
  isMac ? keys.replace("Ctrl+", "⌘").replace("Alt+", "⌥").replace("Backspace", "Delete") : keys;

/** The key that starts most shortcuts: Command on a Mac, Ctrl elsewhere. */
export const main = (e: { ctrlKey: boolean; metaKey: boolean }) => (isMac ? e.metaKey : e.ctrlKey);
