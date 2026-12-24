// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { bytes, signed } from "@/lib/format";
import {
  CATEGORIES,
  type Cells,
  FILE,
  FOLDER,
  type Grid,
  MARK_DENIED,
  MARK_ONLINE,
  MARK_STRIP,
  REST,
} from "./cells";
import { fitText, stack } from "./label";

export interface Ink {
  paper: string;
  margin: string;
  ink: string;
  ink2: string;
  contour: string;
  mark: string;
  line: string;
  tints: string[];
  dark: boolean;
}

export function readInk(): Ink {
  const s = getComputedStyle(document.documentElement);
  const v = (n: string) => s.getPropertyValue(n).trim();
  return {
    paper: v("--paper"),
    margin: v("--margin"),
    ink: v("--ink"),
    ink2: v("--ink-2"),
    contour: v("--contour"),
    mark: v("--mark"),
    line: v("--line-2"),
    tints: CATEGORIES.map((c) => v(`--t-${c}`)),
    dark: document.documentElement.dataset.theme === "dark",
  };
}

export const FRAME = 20;
/** Line height of file names on the map. */
const LINE = 13;
export type Names = (id: number) => { name: string; size: number } | undefined;

type Ctx = CanvasRenderingContext2D;

const PLACE = '"Source Serif 4 Variable", Georgia, serif';
const SANS = '"Overpass Variable", "Segoe UI", sans-serif';

function stipple(ctx: Ctx, ink: Ink): CanvasPattern | null {
  const c = document.createElement("canvas");
  c.width = 6;
  c.height = 6;
  const p = c.getContext("2d");
  if (!p) return null;
  p.fillStyle = ink.contour;
  p.globalAlpha = ink.dark ? 0.55 : 0.5;
  p.fillRect(1, 1, 1, 1);
  p.fillRect(4, 4, 1, 1);
  return ctx.createPattern(c, "repeat");
}

export function hatching(ctx: Ctx, colour: string, gap = 7, width = 1): CanvasPattern | null {
  const c = document.createElement("canvas");
  c.width = gap;
  c.height = gap;
  const p = c.getContext("2d");
  if (!p) return null;
  p.strokeStyle = colour;
  p.lineWidth = width;
  p.beginPath();
  for (const o of [-gap, 0, gap]) {
    p.moveTo(o, gap);
    p.lineTo(o + gap, 0);
  }
  p.stroke();
  return ctx.createPattern(c, "repeat");
}

export function drawMap(
  ctx: Ctx,
  c: Cells,
  ink: Ink,
  names: Names,
  dim: number | null,
  grown: ReadonlyMap<number, number>,
): void {
  const dots = stipple(ctx, ink);
  const online = hatching(ctx, ink.line, 6);
  const measure = (t: string) => ctx.measureText(t).width;
  ctx.textBaseline = "middle";
  for (let i = 0; i < c.length; i++) {
    const x = c.x(i);
    const y = c.y(i);
    const w = c.w(i);
    const h = c.h(i);
    const kind = c.kind(i);
    const cat = c.category(i);
    const tint = ink.tints[cat] ?? ink.paper;
    const faded = dim !== null && cat !== dim;
    if (kind === FOLDER) {
      ctx.fillStyle = ink.paper;
      ctx.fillRect(x, y, w, h);
      // A light wash of the main type keeps small folders readable from afar.
      ctx.globalAlpha = faded ? 0.08 : 0.3;
      ctx.fillStyle = tint;
      ctx.fillRect(x, y, w, h);
      const depth = c.depth(i);
      ctx.globalAlpha = depth === 0 ? 1 : Math.max(0.28, 0.75 - depth * 0.12);
      ctx.strokeStyle = ink.contour;
      ctx.lineWidth = depth === 0 ? 1.5 : 1;
      const o = ctx.lineWidth / 2;
      if (w > 3 && h > 3) {
        ctx.beginPath();
        ctx.roundRect(x + o, y + o, w - 2 * o, h - 2 * o, Math.min(5, w / 5, h / 5));
        ctx.stroke();
      }
      ctx.globalAlpha = 1;
      if (c.marks(i) & MARK_STRIP) {
        const n = names(c.id(i));
        if (n) {
          ctx.font = `italic ${depth === 0 ? 600 : 500} ${depth === 0 ? 13.5 : 12}px ${PLACE}`;
          ctx.fillStyle = ink.ink;
          const text = fitText(measure, n.name, w - 14);
          ctx.fillText(text, x + 7, y + 9.5);
          const used = ctx.measureText(text).width;
          ctx.font = `500 11px ${SANS}`;
          const size = c.marks(i) & MARK_DENIED ? "closed to your account" : bytes(n.size);
          if (w - used - 24 > ctx.measureText(size).width) {
            ctx.fillStyle = ink.ink2;
            ctx.fillText(size, x + used + 14, y + 9.5);
            // How much it grew since the earlier survey, like a spot height.
            const delta = grown.get(c.id(i));
            const at = used + 22 + ctx.measureText(size).width;
            if (delta) {
              ctx.font = `700 11px ${SANS}`;
              const text = signed(delta);
              if (w - at - 8 > ctx.measureText(text).width) {
                ctx.fillStyle = ink.contour;
                ctx.fillText(text, x + at, y + 9.5);
              }
            }
          }
        }
      }
      continue;
    }
    ctx.globalAlpha = faded ? 0.16 : 1;
    if (kind === REST) {
      ctx.fillStyle = ink.paper;
      ctx.fillRect(x, y, w, h);
      ctx.globalAlpha = faded ? 0.12 : 0.55;
      ctx.fillStyle = tint;
      ctx.fillRect(x, y, w, h);
      if (dots && w > 5 && h > 5) {
        ctx.fillStyle = dots;
        ctx.fillRect(x, y, w, h);
      }
      ctx.globalAlpha = 1;
      continue;
    }
    ctx.fillStyle = tint;
    ctx.fillRect(x, y, w, h);
    if (c.marks(i) & MARK_ONLINE && online) {
      ctx.fillStyle = online;
      ctx.fillRect(x, y, w, h);
    }
    if (w > 3 && h > 3) {
      ctx.strokeStyle = ink.paper;
      ctx.lineWidth = 1;
      ctx.strokeRect(x + 0.5, y + 0.5, w - 1, h - 1);
    }
    if (w > 52 && h > 17) {
      const n = names(c.id(i));
      if (n) {
        ctx.fillStyle = ink.ink;
        ctx.font = `500 11px ${SANS}`;
        // Long names are stacked, as on printed maps. The name goes before the
        // size, which the area shows anyway.
        const rows = Math.floor((h - 6) / LINE);
        const lines = rows < 2 ? [fitText(measure, n.name, w - 10)] : stack(measure, n.name, w - 10);
        const top = rows < 2 ? h / 2 + 0.5 : 11;
        for (const [k, line] of lines.entries()) ctx.fillText(line, x + 5, y + top + k * LINE);
        if (rows > lines.length) {
          ctx.globalAlpha = faded ? 0.16 : 0.8;
          ctx.fillText(bytes(n.size), x + 5, y + top + lines.length * LINE);
        }
      }
    }
    ctx.globalAlpha = 1;
  }
}

export interface RingShape {
  cx: number;
  cy: number;
  hub: number;
  step: number;
}

export const RING_COUNT = 6;

export function ringShape(w: number, h: number): RingShape {
  const r = Math.max(40, Math.min(w, h) / 2 - 8);
  const hub = r * 0.24;
  return { cx: w / 2, cy: h / 2, hub, step: (r - hub) / RING_COUNT };
}

/** Outer rings are thinner, as on a tree cut across. */
export function ringEdge(s: RingShape, ring: number): number {
  const total = s.step * RING_COUNT;
  const weight = (n: number) => 1.35 * n - (0.35 * n * n) / RING_COUNT;
  return s.hub + (total * weight(ring)) / weight(RING_COUNT);
}

export function ringPath(ctx: Ctx, s: RingShape, a: number, b: number, ring: number): void {
  const from = a * Math.PI * 2 - Math.PI / 2;
  const to = b * Math.PI * 2 - Math.PI / 2;
  ctx.beginPath();
  ctx.arc(s.cx, s.cy, ringEdge(s, ring + 1), from, to);
  ctx.arc(s.cx, s.cy, ringEdge(s, ring), to, from, true);
  ctx.closePath();
}

export function drawRings(
  ctx: Ctx,
  c: Cells,
  ink: Ink,
  names: Names,
  dim: number | null,
  w: number,
  h: number,
): void {
  const s = ringShape(w, h);
  const dots = stipple(ctx, ink);
  ctx.textBaseline = "middle";
  ctx.textAlign = "center";
  const measure = (t: string) => ctx.measureText(t).width;
  for (let i = 0; i < c.length; i++) {
    const cat = c.category(i);
    const faded = dim !== null && cat !== dim;
    const kind = c.kind(i);
    ringPath(ctx, s, c.x(i), c.y(i), c.w(i));
    ctx.fillStyle = ink.paper;
    ctx.fill();
    ctx.globalAlpha = faded ? 0.14 : kind === FILE ? 1 : 0.62;
    ctx.fillStyle = ink.tints[cat] ?? ink.paper;
    ctx.fill();
    if (kind === REST && dots) {
      ctx.fillStyle = dots;
      ctx.fill();
    }
    ctx.globalAlpha = 1;
    ctx.strokeStyle = kind === FOLDER ? ink.contour : ink.paper;
    ctx.lineWidth = kind === FOLDER && c.w(i) === 0 ? 1.25 : 0.75;
    ctx.stroke();
    // Names follow the radius where the slice is tall enough for a line.
    const inner = ringEdge(s, c.w(i));
    const outer = ringEdge(s, c.w(i) + 1);
    const mid = (inner + outer) / 2;
    if ((c.y(i) - c.x(i)) * Math.PI * 2 * mid > 15 && kind !== REST) {
      const n = names(c.id(i));
      if (!n) continue;
      const turn = ((c.x(i) + c.y(i)) / 2) * Math.PI * 2 - Math.PI / 2;
      ctx.save();
      ctx.translate(s.cx + Math.cos(turn) * mid, s.cy + Math.sin(turn) * mid);
      ctx.rotate(Math.cos(turn) < 0 ? turn + Math.PI : turn);
      ctx.fillStyle = ink.ink;
      ctx.font = kind === FOLDER ? `italic 500 12px ${PLACE}` : `500 11px ${SANS}`;
      ctx.fillText(fitText(measure, n.name, outer - inner - 8), 0, 0.5);
      ctx.restore();
    }
  }
  ctx.textAlign = "start";
}

/** The neatline: a double border with alternating bars and grid letters. */
export function drawFrame(ctx: Ctx, w: number, h: number, g: Grid, ink: Ink): void {
  const f = FRAME;
  const iw = w - 2 * f;
  const ih = h - 2 * f;
  ctx.strokeStyle = ink.ink;
  ctx.lineWidth = 1;
  ctx.strokeRect(f - 0.5, f - 0.5, iw + 1, ih + 1);
  ctx.strokeRect(f - 4.5, f - 4.5, iw + 9, ih + 9);
  ctx.fillStyle = ink.ink;
  for (let i = 0; i < g.columns * 2; i += 2) {
    const x = f + (iw * i) / (g.columns * 2);
    ctx.fillRect(x, f - 4, iw / (g.columns * 2), 3);
    ctx.fillRect(x, h - f + 1, iw / (g.columns * 2), 3);
  }
  for (let i = 0; i < g.rows * 2; i += 2) {
    const y = f + (ih * i) / (g.rows * 2);
    ctx.fillRect(f - 4, y, 3, ih / (g.rows * 2));
    ctx.fillRect(w - f + 1, y, 3, ih / (g.rows * 2));
  }
  ctx.font = `700 10.5px ${SANS}`;
  ctx.textAlign = "center";
  ctx.textBaseline = "middle";
  for (let i = 0; i < g.columns; i++) {
    const x = f + (iw * (i + 0.5)) / g.columns;
    const t = String.fromCharCode(65 + i);
    ctx.fillText(t, x, 7.5);
    ctx.fillText(t, x, h - 7);
  }
  for (let i = 0; i < g.rows; i++) {
    const y = f + (ih * (i + 0.5)) / g.rows;
    ctx.fillText(String(i + 1), 7, y);
    ctx.fillText(String(i + 1), w - 7, y);
  }
  ctx.textAlign = "start";
}
