// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { getCurrentWindow } from "@tauri-apps/api/window";
import { useEffect, useState } from "react";
import type { Theme } from "@/lib/ipc";

const dark = window.matchMedia("(prefers-color-scheme: dark)");

/** The theme in force, also set on the page and the window. */
export function useTheme(wanted: Theme | undefined): "light" | "dark" {
  const [system, setSystem] = useState(dark.matches);
  useEffect(() => {
    const on = () => setSystem(dark.matches);
    dark.addEventListener("change", on);
    return () => dark.removeEventListener("change", on);
  }, []);
  const now = wanted === "light" || wanted === "dark" ? wanted : system ? "dark" : "light";
  document.documentElement.dataset.theme = now;
  useEffect(() => {
    if (wanted) void getCurrentWindow().setTheme(wanted === "system" ? null : wanted);
  }, [wanted]);
  return now;
}
