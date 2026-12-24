// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import type { Category } from "@/lib/bindings";

export const CATEGORIES: Category[] = [
  "video",
  "images",
  "audio",
  "documents",
  "archives",
  "code",
  "programs",
  "data",
  "games",
  "other",
];

export const CATEGORY_NAMES: Record<Category, string> = {
  video: "Video",
  images: "Images",
  audio: "Audio",
  documents: "Documents",
  archives: "Archives and disk images",
  code: "Code and build output",
  programs: "Programs",
  data: "Databases and models",
  games: "Game data",
  other: "Other",
};

export const FILE = 0;
export const FOLDER = 1;
export const REST = 2;
export const MARK_LINK = 1;
export const MARK_ONLINE = 2;
export const MARK_DENIED = 4;
export const MARK_STRIP = 8;

const STRIDE = 24;

/** Decoded view of the bytes made by `core::layout::encode`. */
export class Cells {
  readonly length: number;
  private readonly f: Float32Array;
  private readonly u: Uint32Array;
  private readonly b: Uint8Array;

  constructor(buffer: ArrayBuffer, offset = 0, length = Math.floor((buffer.byteLength - offset) / STRIDE)) {
    this.length = length;
    this.f = new Float32Array(buffer, offset, length * 6);
    this.u = new Uint32Array(buffer, offset, length * 6);
    this.b = new Uint8Array(buffer, offset, length * STRIDE);
  }

  x = (i: number) => this.f[i * 6] ?? 0;
  y = (i: number) => this.f[i * 6 + 1] ?? 0;
  w = (i: number) => this.f[i * 6 + 2] ?? 0;
  h = (i: number) => this.f[i * 6 + 3] ?? 0;
  id = (i: number) => this.u[i * 6 + 4] ?? 0;
  category = (i: number) => this.b[i * STRIDE + 20] ?? 9;
  depth = (i: number) => this.b[i * STRIDE + 21] ?? 0;
  kind = (i: number) => this.b[i * STRIDE + 22] ?? 0;
  marks = (i: number) => this.b[i * STRIDE + 23] ?? 0;

  /** Deepest map cell at a point. Deeper cells always come later. */
  at(px: number, py: number): number {
    for (let i = this.length - 1; i >= 0; i--) {
      const x = this.x(i);
      const y = this.y(i);
      if (px >= x && py >= y && px < x + this.w(i) && py < y + this.h(i)) return i;
    }
    return -1;
  }

  /** Ring cell at a turn (0..1) on a ring. */
  atTurn(turn: number, ring: number): number {
    for (let i = 0; i < this.length; i++) {
      if (this.w(i) === ring && turn >= this.x(i) && turn < this.y(i)) return i;
    }
    return -1;
  }

  indexOf(id: number): number {
    for (let i = 0; i < this.length; i++) if (this.id(i) === id && this.kind(i) !== REST) return i;
    return -1;
  }

  /** Area taken by files, which is what the scale is measured on. */
  fileArea(): number {
    let a = 0;
    for (let i = 0; i < this.length; i++) if (this.kind(i) !== FOLDER) a += this.w(i) * this.h(i);
    return a;
  }
}

export type Label = { name: string; size: number };

/** An answer from `map_cells`: a count, the cells, then names as JSON. */
export function decode(buffer: ArrayBuffer): { cells: Cells; labels: Map<number, Label> } {
  const length = buffer.byteLength >= 8 ? new DataView(buffer).getUint32(0, true) : 0;
  const cells = new Cells(buffer, buffer.byteLength >= 8 ? 8 : 0, length);
  const rest = new Uint8Array(buffer, Math.min(buffer.byteLength, 8 + length * STRIDE));
  const list: [number, string, number][] = rest.length > 0 ? JSON.parse(new TextDecoder().decode(rest)) : [];
  return { cells, labels: new Map(list.map(([id, name, size]) => [id, { name, size }])) };
}

export interface Grid {
  columns: number;
  rows: number;
}

export function gridFor(w: number, h: number): Grid {
  const n = (v: number) => Math.min(20, Math.max(2, Math.round(v / 130)));
  return { columns: n(w), rows: n(h) };
}

/** Sheet reference such as "C4": letter for the column, number for the row. */
export function gridRef(x: number, y: number, w: number, h: number, g: Grid): string {
  const clamp = (v: number, n: number) => Math.min(n - 1, Math.max(0, Math.floor(v * n)));
  return `${String.fromCharCode(65 + clamp(x / w, g.columns))}${clamp(y / h, g.rows) + 1}`;
}

/** The largest round amount whose square still fits the margin. */
export function scaleSquare(bytesPerPixel: number, maxSide: number): { bytes: number; side: number } | null {
  if (!(bytesPerPixel > 0) || !Number.isFinite(bytesPerPixel)) return null;
  const limit = bytesPerPixel * maxSide * maxSide;
  let best = 0;
  for (let unit = 1; unit <= 1024 ** 5; unit *= 1024) {
    for (const n of [1, 2, 5, 10, 20, 50, 100, 200, 500])
      if (n * unit <= limit) best = Math.max(best, n * unit);
  }
  return best > 0 ? { bytes: best, side: Math.sqrt(best / bytesPerPixel) } : null;
}

export type Direction = "left" | "right" | "up" | "down";

/** Nearest cell of the same depth in a direction, for arrow keys. */
export function neighbour(c: Cells, from: number, dir: Direction): number {
  const cx = c.x(from) + c.w(from) / 2;
  const cy = c.y(from) + c.h(from) / 2;
  let best = -1;
  let score = Number.POSITIVE_INFINITY;
  for (let i = 0; i < c.length; i++) {
    if (i === from || c.kind(i) === REST || c.depth(i) !== c.depth(from)) continue;
    const dx = c.x(i) + c.w(i) / 2 - cx;
    const dy = c.y(i) + c.h(i) / 2 - cy;
    const along = dir === "left" ? -dx : dir === "right" ? dx : dir === "up" ? -dy : dy;
    const across = dir === "left" || dir === "right" ? Math.abs(dy) : Math.abs(dx);
    if (along <= 0.5) continue;
    const s = along + across * 2;
    if (s < score) {
      score = s;
      best = i;
    }
  }
  return best;
}
