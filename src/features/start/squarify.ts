// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

export interface Tile<T> {
  item: T;
  x: number;
  y: number;
  w: number;
  h: number;
}

/** Small squarified layout, in percent, for the live view of a survey. */
export function squarify<T>(items: { item: T; value: number }[], w = 100, h = 100): Tile<T>[] {
  const list = items.filter((i) => i.value > 0).sort((a, b) => b.value - a.value);
  const total = list.reduce((s, i) => s + i.value, 0);
  const out: Tile<T>[] = [];
  if (total <= 0) return out;
  let [x, y, fw, fh] = [0, 0, w, h];
  const area = (v: number) => (v / total) * w * h;
  let i = 0;
  while (i < list.length) {
    const side = Math.min(fw, fh);
    if (side <= 0) break;
    const row: { item: T; a: number }[] = [];
    let sum = 0;
    let best = Number.POSITIVE_INFINITY;
    while (i < list.length) {
      const next = list[i];
      if (!next) break;
      const a = area(next.value);
      const s = sum + a;
      const big = row[0]?.a ?? a;
      const worst = Math.max((side * side * big) / (s * s), (s * s) / (side * side * a));
      if (worst > best) break;
      best = worst;
      sum = s;
      row.push({ item: next.item, a });
      i++;
    }
    const thick = sum / side;
    let at = 0;
    for (const r of row) {
      const len = r.a / thick;
      out.push(
        fw >= fh
          ? { item: r.item, x, y: y + at, w: thick, h: len }
          : { item: r.item, x: x + at, y, w: len, h: thick },
      );
      at += len;
    }
    if (fw >= fh) {
      x += thick;
      fw -= thick;
    } else {
      y += thick;
      fh -= thick;
    }
  }
  return out;
}
