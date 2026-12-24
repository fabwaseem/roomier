// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { useQuery } from "@tanstack/react-query";
import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { cx } from "@/components/ui";
import { addToBasket, goUp, openHolder, takeFromBasket } from "@/lib/actions";
import { bytes as formatSize } from "@/lib/format";
import { api, type Row } from "@/lib/ipc";
import { useBasket, useWhatChanged } from "@/lib/queries";
import { useApp, useHover, useRefs, useView } from "@/lib/store";
import { CATEGORIES, type Direction, decode, FOLDER, gridFor, gridRef, neighbour, REST } from "./cells";
import {
  drawFrame,
  drawMap,
  drawRings,
  FRAME,
  hatching,
  readInk,
  ringEdge,
  ringPath,
  ringShape,
} from "./draw";
import { EntryMenu } from "./EntryMenu";
import { HoverCard } from "./HoverCard";

interface Box {
  w: number;
  h: number;
}

function useSize(ref: React.RefObject<HTMLElement | null>): Box {
  const [box, setBox] = useState<Box>({ w: 0, h: 0 });
  useLayoutEffect(() => {
    const el = ref.current;
    if (!el) return;
    const read = () => setBox({ w: Math.floor(el.clientWidth), h: Math.floor(el.clientHeight) });
    read();
    const o = new ResizeObserver(read);
    o.observe(el);
    return () => o.disconnect();
  }, [ref]);
  return box;
}

function prepare(canvas: HTMLCanvasElement, w: number, h: number): CanvasRenderingContext2D | null {
  const d = window.devicePixelRatio || 1;
  canvas.width = Math.round(w * d);
  canvas.height = Math.round(h * d);
  canvas.style.width = `${w}px`;
  canvas.style.height = `${h}px`;
  const ctx = canvas.getContext("2d");
  ctx?.setTransform(d, 0, 0, d, 0, 0);
  return ctx;
}

const still = () => window.matchMedia("(prefers-reduced-motion: reduce)").matches;

type Rect = [number, number, number, number];

export function Sheet({ theme, onScale }: { theme: string; onScale: (area: number) => void }) {
  const holder = useRef<HTMLDivElement>(null);
  const base = useRef<HTMLCanvasElement>(null);
  const over = useRef<HTMLCanvasElement>(null);
  const frame = useRef<HTMLCanvasElement>(null);
  const box = useSize(holder);
  const w = Math.max(0, box.w - 2 * FRAME);
  const h = Math.max(0, box.h - 2 * FRAME);

  const { node, selected, dim, stamp, survey } = useApp();
  const { kind, onDisk } = useView();
  const hover = useHover((s) => s.id);
  const changed = useWhatChanged().data;
  const grown = useMemo(() => new Map(changed?.deltas.map((d) => [d.id, d.bytes])), [changed]);
  const basket = useBasket();
  const [fonts, setFonts] = useState(false);
  const [menuRow, setMenuRow] = useState<Row | null>(null);
  const [pointer, setPointer] = useState<{ x: number; y: number } | null>(null);
  const wheelAt = useRef(0);

  useEffect(() => {
    void Promise.all([
      document.fonts.load('italic 600 13px "Source Serif 4 Variable"'),
      document.fonts.load('600 11px "Overpass Variable"'),
    ]).finally(() => setFonts(true));
  }, []);

  const query = useQuery({
    queryKey: ["cells", survey?.id, node, kind, w, h, onDisk, stamp],
    enabled: w > 20 && h > 20 && survey !== null,
    placeholderData: (old) => old,
    gcTime: 5000,
    queryFn: async () => {
      const buf = (await api.mapCells(node, kind, w, h, onDisk)) as unknown as ArrayBuffer;
      return { ...decode(buf), node, kind, w, h };
    },
  });
  const data = query.data;
  const cells = data?.cells;
  const grid = useMemo(() => gridFor(Math.max(w, 1), Math.max(h, 1)), [w, h]);

  // Where the folder being entered was drawn, for the growing transition.
  const last = useRef<{ node: number; cells: NonNullable<typeof cells>; kind: string } | null>(null);

  useEffect(() => {
    const canvas = base.current;
    if (!canvas || !data || !cells || !fonts || data.w !== w || data.h !== h) return;
    void theme;
    const ink = readInk();
    const before = last.current;
    let old: HTMLCanvasElement | null = null;
    let from: Rect | null = null;
    let inward = true;
    if (
      before &&
      before.node !== data.node &&
      before.kind === "map" &&
      kind === "map" &&
      !still() &&
      canvas.width > 0
    ) {
      const into = before.cells.indexOf(data.node);
      const outOf = cells.indexOf(before.node);
      const i = into >= 0 ? into : outOf;
      const c = into >= 0 ? before.cells : cells;
      if (i >= 0) {
        inward = into >= 0;
        from = [c.x(i), c.y(i), c.w(i), c.h(i)];
        old = document.createElement("canvas");
        old.width = canvas.width;
        old.height = canvas.height;
        old.getContext("2d")?.drawImage(canvas, 0, 0);
      }
    }
    last.current = { node: data.node, cells, kind: data.kind };

    const ctx = prepare(canvas, w, h);
    if (!ctx) return;
    const names = (id: number) => data.labels.get(id);
    const d = dim === null ? null : CATEGORIES.indexOf(dim);
    ctx.fillStyle = ink.paper;
    ctx.fillRect(0, 0, w, h);
    if (data.kind === "map") {
      drawMap(ctx, cells, ink, names, d, grown);
      onScale(cells.fileArea());
      const refs = new Map<number, string>();
      for (let i = 0; i < cells.length; i++) {
        if (cells.depth(i) > 0) break;
        if (cells.kind(i) !== REST)
          refs.set(
            cells.id(i),
            gridRef(cells.x(i) + cells.w(i) / 2, cells.y(i) + cells.h(i) / 2, w, h, grid),
          );
      }
      useRefs.setState({ refs });
    } else {
      drawRings(ctx, cells, ink, names, d, w, h);
      useRefs.setState({ refs: new Map() });
    }

    if (!old || !from) return;
    const next = document.createElement("canvas");
    next.width = canvas.width;
    next.height = canvas.height;
    next.getContext("2d")?.drawImage(canvas, 0, 0);
    const [fx, fy, fw, fh] = from;
    const start = performance.now();
    let raf = 0;
    const step = (now: number) => {
      const t = Math.min(1, (now - start) / 180);
      const e = 1 - (1 - t) ** 3;
      const p = inward ? e : 1 - e;
      // Rectangle of the inner sheet at this moment.
      const x = fx * (1 - p);
      const y = fy * (1 - p);
      const iw = fw + (w - fw) * p;
      const ih = fh + (h - fh) * p;
      const outer = inward ? old : next;
      const inner = inward ? next : old;
      ctx.clearRect(0, 0, w, h);
      const sx = iw / fw;
      const sy = ih / fh;
      ctx.drawImage(outer, x - fx * sx, y - fy * sy, w * sx, h * sy);
      ctx.globalAlpha = Math.min(1, p * 1.6);
      ctx.drawImage(inner, x, y, iw, ih);
      ctx.globalAlpha = 1;
      if (t < 1) raf = requestAnimationFrame(step);
      else {
        ctx.clearRect(0, 0, w, h);
        ctx.drawImage(next, 0, 0, w, h);
      }
    };
    raf = requestAnimationFrame(step);
    return () => cancelAnimationFrame(raf);
  }, [data, cells, fonts, theme, dim, w, h, grid, kind, onScale, grown]);

  useEffect(() => {
    if (!frame.current || !fonts || box.w === 0) return;
    void theme;
    const ctx = prepare(frame.current, box.w, box.h);
    if (!ctx) return;
    if (kind === "map") drawFrame(ctx, box.w, box.h, grid, readInk());
  }, [box, grid, theme, fonts, kind]);

  // Selection, pointer and basket marks sit on their own layer.
  useEffect(() => {
    if (!over.current || !cells || !data) return;
    void theme;
    const ctx = prepare(over.current, w, h);
    if (!ctx) return;
    const ink = readInk();
    const shape = ringShape(w, h);
    const trace = (i: number, grow: number) => {
      if (data.kind === "rings") return ringPath(ctx, shape, cells.x(i), cells.y(i), cells.w(i));
      ctx.beginPath();
      ctx.rect(
        cells.x(i) + grow,
        cells.y(i) + grow,
        Math.max(1, cells.w(i) - 2 * grow),
        Math.max(1, cells.h(i) - 2 * grow),
      );
    };
    const marked = new Set(basket.data?.items.map((r) => r.id));
    if (marked.size > 0) {
      const lines = hatching(ctx, ink.mark, 9, 1.2);
      for (let i = 0; i < cells.length; i++) {
        if (!marked.has(cells.id(i)) || cells.kind(i) === REST) continue;
        trace(i, 1);
        if (lines) {
          ctx.globalAlpha = 0.6;
          ctx.fillStyle = lines;
          ctx.fill();
          ctx.globalAlpha = 1;
        }
        ctx.strokeStyle = ink.mark;
        ctx.lineWidth = 1.5;
        ctx.stroke();
      }
    }
    const outline = (id: number | null, colour: string, width: number) => {
      const i = id === null ? -1 : cells.indexOf(id);
      if (i < 0) return;
      trace(i, width / 2);
      ctx.strokeStyle = ink.paper;
      ctx.lineWidth = width + 2;
      ctx.stroke();
      ctx.strokeStyle = colour;
      ctx.lineWidth = width;
      ctx.stroke();
    };
    if (hover !== selected) outline(hover, ink.ink, 1.5);
    outline(selected, ink.mark, 2.5);
  }, [cells, data, hover, selected, basket.data, theme, w, h]);

  const hit = useCallback(
    (clientX: number, clientY: number): number => {
      const r = over.current?.getBoundingClientRect();
      if (!r || !cells || !data) return -1;
      const x = clientX - r.left;
      const y = clientY - r.top;
      if (data.kind === "map") return cells.at(x, y);
      const s = ringShape(w, h);
      const dist = Math.hypot(x - s.cx, y - s.cy);
      if (dist < s.hub) return -2;
      let turn = (Math.atan2(y - s.cy, x - s.cx) + Math.PI / 2) / (Math.PI * 2);
      if (turn < 0) turn += 1;
      for (let ring = 0; ring < 6; ring++) if (dist < ringEdge(s, ring + 1)) return cells.atTurn(turn, ring);
      return -1;
    },
    [cells, data, w, h],
  );

  const enter = useCallback(
    async (i: number) => {
      if (!cells || i < 0) return;
      const id = cells.id(i);
      if (cells.kind(i) === FOLDER || cells.kind(i) === REST) {
        if (id !== node) useApp.getState().open(id);
        return;
      }
      // A file: go to the folder that holds it.
      await openHolder(id);
    },
    [cells, node],
  );

  const onWheel = useCallback(
    (e: WheelEvent) => {
      e.preventDefault();
      if (!cells || Math.abs(e.deltaY) < 4 || performance.now() - wheelAt.current < 320) return;
      wheelAt.current = performance.now();
      if (e.deltaY > 0) return void goUp();
      const deep = hit(e.clientX, e.clientY);
      if (deep < 0) return;
      // One level at a time: the outermost folder under the pointer.
      const r = over.current?.getBoundingClientRect();
      if (!r || data?.kind !== "map") return void enter(deep);
      const x = e.clientX - r.left;
      const y = e.clientY - r.top;
      for (let i = 0; i < cells.length && cells.depth(i) === 0; i++) {
        const inside =
          x >= cells.x(i) && y >= cells.y(i) && x < cells.x(i) + cells.w(i) && y < cells.y(i) + cells.h(i);
        if (inside && cells.kind(i) === FOLDER) return void enter(i);
      }
    },
    [cells, data, hit, enter],
  );
  useEffect(() => {
    const el = holder.current;
    el?.addEventListener("wheel", onWheel, { passive: false });
    return () => el?.removeEventListener("wheel", onWheel);
  }, [onWheel]);

  const onKeyDown = (e: React.KeyboardEvent) => {
    if (!cells || e.ctrlKey || e.altKey || e.metaKey) return;
    const arrows: Record<string, Direction> = {
      ArrowLeft: "left",
      ArrowRight: "right",
      ArrowUp: "up",
      ArrowDown: "down",
    };
    const at = selected === null ? -1 : cells.indexOf(selected);
    const dir = arrows[e.key];
    if (dir) {
      e.preventDefault();
      const next = at < 0 ? 0 : neighbour(cells, at, dir);
      if (next >= 0 && next < cells.length) useApp.getState().select(cells.id(next));
    } else if (e.key === "Enter" && at >= 0) {
      e.preventDefault();
      void enter(at);
    } else if ((e.key === " " || e.key === "Delete") && selected !== null) {
      e.preventDefault();
      const inside = basket.data?.items.some((r) => r.id === selected);
      void (inside ? takeFromBasket([selected]) : addToBasket([selected]));
    }
  };

  const hovered = hover === null ? undefined : hover;
  return (
    <div ref={holder} className="relative min-h-0 min-w-0 flex-1 overflow-hidden bg-paper">
      <canvas ref={frame} className="absolute inset-0" />
      <EntryMenu row={menuRow}>
        <div
          role="application"
          tabIndex={0}
          aria-label="Map of this folder. Use the arrow keys to move, Enter to open a folder, Space to add to the basket. The list beside it shows the same entries."
          className="absolute"
          style={{ left: FRAME, top: FRAME, width: w, height: h }}
          onKeyDown={onKeyDown}
          onPointerMove={(e) => {
            const i = hit(e.clientX, e.clientY);
            const r = e.currentTarget.getBoundingClientRect();
            const id = i >= 0 && cells ? cells.id(i) : null;
            const x = e.clientX - r.left;
            const y = e.clientY - r.top;
            useHover.getState().set(id, data?.kind === "map" ? gridRef(x, y, w, h, grid) : "");
            setPointer({ x: e.clientX, y: e.clientY });
          }}
          onPointerLeave={() => {
            useHover.getState().set(null);
            setPointer(null);
          }}
          onClick={(e) => {
            const i = hit(e.clientX, e.clientY);
            if (i === -2) void goUp();
            else if (i >= 0 && cells) useApp.getState().select(cells.id(i));
          }}
          onDoubleClick={(e) => void enter(hit(e.clientX, e.clientY))}
          onContextMenuCapture={(e) => {
            const i = hit(e.clientX, e.clientY);
            if (i < 0 || !cells) return setMenuRow(null);
            const id = cells.id(i);
            useApp.getState().select(id);
            void api.rows([id]).then((r) => setMenuRow(r[0] ?? null));
          }}
        >
          <canvas ref={base} className="absolute inset-0" />
          <canvas ref={over} className="absolute inset-0" />
          {data?.kind === "rings" && <Hub w={w} h={h} />}
          {cells?.length === 0 && (
            <p className="absolute inset-0 grid place-items-center text-ink-2">
              Nothing in this folder uses any space.
            </p>
          )}
        </div>
      </EntryMenu>
      {query.isError && (
        <p className="absolute inset-0 grid place-items-center bg-paper text-ink-2">
          The map could not be drawn. Open another folder or survey again.
        </p>
      )}
      {pointer && hovered !== undefined && <HoverCard id={hovered} x={pointer.x} y={pointer.y} />}
    </div>
  );
}

function Hub({ w, h }: Box) {
  const s = ringShape(w, h);
  const node = useApp((a) => a.node);
  const stamp = useApp((a) => a.stamp);
  const onDisk = useView((v) => v.onDisk);
  const q = useQuery({ queryKey: ["details", node, stamp], queryFn: () => api.nodeDetails(node) });
  if (!q.data) return null;
  const { row } = q.data;
  return (
    <div
      className="pointer-events-none absolute grid place-items-center text-center"
      style={{ left: s.cx - s.hub, top: s.cy - s.hub, width: 2 * s.hub, height: 2 * s.hub }}
    >
      <div className="max-w-[80%]">
        <div className="place truncate text-base">{row.name}</div>
        <div className={cx("figure whitespace-nowrap font-semibold", s.hub < 40 ? "text-xs" : "text-lg")}>
          {formatSize(onDisk ? row.disk : row.size)}
        </div>
        {node !== 0 && <div className="text-ink-2 text-xs">Go up</div>}
      </div>
    </div>
  );
}
