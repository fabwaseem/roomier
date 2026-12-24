// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

type Measure = (text: string) => number;

/** The most characters from the start that fit together with `end`. */
function room(measure: Measure, text: string, width: number, end: string): number {
  let lo = 0;
  let hi = text.length;
  while (lo < hi) {
    const mid = (lo + hi + 1) >> 1;
    if (measure(text.slice(0, mid) + end) <= width) lo = mid;
    else hi = mid - 1;
  }
  return lo;
}

/** Shorten to fit, keeping the start. Empty if hardly anything would be left. */
export function fitText(measure: Measure, text: string, width: number): string {
  if (measure(text) <= width) return text;
  const n = room(measure, text, width, "…");
  return n < 2 ? "" : `${text.slice(0, n).replace(/[\s._-]+$/, "")}…`;
}

/** Set a name on one line, or two if it needs them, breaking between words. */
export function stack(measure: Measure, text: string, width: number): string[] {
  if (measure(text) <= width) return [text];
  const n = room(measure, text, width, "");
  if (n < 3) return [fitText(measure, text, width)];
  // A break in the first third would waste the line, so then the word is split.
  let at = 0;
  const extension = text.search(/\.[^.\s]{1,5}$/) + 1;
  for (let i = n; i > n / 3; i--) {
    if (i === extension) continue;
    if (/[\s\-_.,)]/.test(text[i - 1] ?? "") || text[i] === " " || text[i] === "(") {
      at = i;
      break;
    }
  }
  const rest = fitText(measure, text.slice(at || n).trimStart(), width);
  // Splitting a word is worth it only if the whole name then fits.
  if (at === 0 && rest.endsWith("…")) return [fitText(measure, text, width)];
  at ||= n;
  return rest ? [text.slice(0, at).trimEnd(), rest] : [fitText(measure, text, width)];
}
