// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import type { KeyboardEvent } from "react";

/** Arrow keys, Home and End for a table whose rows hold one `data-row` button
 *  each. Only one of them is in the tab order; Space calls `toggle`. */
export function moveInRows(e: KeyboardEvent<HTMLElement>, toggle?: (index: number) => void): void {
  if (e.ctrlKey || e.altKey || e.metaKey) return;
  const rows = [...e.currentTarget.querySelectorAll<HTMLElement>("[data-row]")];
  const at = rows.indexOf(document.activeElement as HTMLElement);
  if (at < 0) return;
  const to = { ArrowDown: at + 1, ArrowUp: at - 1, Home: 0, End: rows.length - 1 }[e.key];
  if (to !== undefined) {
    const next = rows[Math.max(0, Math.min(rows.length - 1, to))];
    next?.focus();
    next?.click();
  } else if ((e.key === " " || e.key === "Delete") && toggle) toggle(at);
  else return;
  e.preventDefault();
}
