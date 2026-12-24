// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

const UNITS = ["B", "KB", "MB", "GB", "TB", "PB"] as const;

/** Sizes the way Windows Explorer counts them: 1 KB is 1024 bytes. */
export function bytes(n: number): string {
  if (n < 1024) return `${Math.max(0, Math.round(n))} B`;
  let u = 0;
  let v = n;
  while (v >= 999.5 && u < UNITS.length - 1) {
    v /= 1024;
    u++;
  }
  const digits = v >= 100 ? 0 : v >= 10 ? 1 : 2;
  return `${v.toFixed(digits)} ${UNITS[u]}`;
}

/** A change in size, with its sign. */
export const signed = (n: number) => (n === 0 ? "No change" : `${n > 0 ? "+" : "−"}${bytes(Math.abs(n))}`);

const whole = new Intl.NumberFormat("en-GB");
export const count = (n: number) => whole.format(n);

export function plural(n: number, one: string, many = `${one}s`): string {
  return `${count(n)} ${n === 1 ? one : many}`;
}

const day = new Intl.DateTimeFormat("en-GB", { day: "numeric", month: "short", year: "numeric" });
const dayTime = new Intl.DateTimeFormat("en-GB", {
  day: "numeric",
  month: "short",
  year: "numeric",
  hour: "2-digit",
  minute: "2-digit",
});
export const date = (ms: number) => (ms > 0 ? day.format(ms) : "Unknown");
export const dateTime = (ms: number) => (ms > 0 ? dayTime.format(ms) : "Unknown");

/** Rough age: "today", "12 days ago", "3 years ago". */
export function ago(ms: number, now = Date.now()): string {
  if (ms <= 0) return "Unknown";
  const days = Math.floor((now - ms) / 86_400_000);
  if (days < 1) return "today";
  if (days < 2) return "yesterday";
  if (days < 60) return `${days} days ago`;
  if (days < 730) return `${Math.round(days / 30.4)} months ago`;
  return `${Math.floor(days / 365.25)} years ago`;
}

export function percent(part: number, total: number): string {
  if (total <= 0) return "0%";
  const p = (part / total) * 100;
  return p > 0 && p < 0.1 ? "<0.1%" : `${p.toFixed(p < 10 ? 1 : 0)}%`;
}

export function duration(ms: number): string {
  if (ms < 1000) return "under a second";
  const s = Math.round(ms / 1000);
  return s < 60 ? plural(s, "second") : `${Math.floor(s / 60)} min ${s % 60} s`;
}
