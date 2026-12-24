// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { CaretDown, CaretUp, Cloud, File, Folder, LinkSimple, Lock } from "@phosphor-icons/react";
import { useVirtualizer } from "@tanstack/react-virtual";
import { type ReactNode, useEffect, useId, useRef, useState } from "react";
import { CheckBox, cx } from "@/components/ui";
import { EntryMenu } from "@/features/map/EntryMenu";
import { addToBasket, takeFromBasket } from "@/lib/actions";
import type { Row } from "@/lib/ipc";
import { useApp } from "@/lib/store";

export interface Column {
  key: string;
  title: string;
  width: string;
  right?: boolean;
  /** Hide when the table is narrower than this many pixels. */
  from?: number;
  sortable?: boolean;
  cell: (row: Row, index: number) => ReactNode;
}

interface Props {
  label: string;
  total: number;
  /** Undefined while that part is still loading. */
  rowAt: (i: number) => Row | undefined;
  columns: Column[];
  sort?: { key: string; descending: boolean };
  onSort?: (key: string) => void;
  onRange?: (from: number, to: number) => void;
  onActivate?: (row: Row) => void;
  onHover?: (id: number | null) => void;
  /** Whole-table tick box; only for tables whose rows are all loaded. */
  tickAll?: boolean;
  /** Rows that can never go in the basket. */
  locked?: (row: Row) => boolean;
  showFolder?: boolean;
  empty?: ReactNode;
}

const ROW = 27;

export function EntryIcon({ row }: { row: Row }) {
  const props = { size: 16, className: "shrink-0 text-ink-2" };
  if (row.kind === "link") return <LinkSimple {...props} aria-label="Link" />;
  if (row.denied) return <Lock {...props} aria-label="Closed to your account" />;
  if (row.onlineOnly) return <Cloud {...props} aria-label="Stored online only" />;
  if (row.kind === "folder")
    return (
      <Folder
        size={16}
        weight="fill"
        className="shrink-0"
        style={{ color: `var(--t-${row.category})`, stroke: "var(--contour)", strokeWidth: 14 }}
      />
    );
  return (
    <File
      size={16}
      weight="fill"
      className="shrink-0"
      style={{ color: `var(--t-${row.category})`, stroke: "var(--line-2)", strokeWidth: 14 }}
    />
  );
}

export function EntryTable(p: Props) {
  const scroller = useRef<HTMLDivElement>(null);
  const [width, setWidth] = useState(0);
  const selected = useApp((s) => s.selected);
  const [focus, setFocus] = useState(0);
  const [menuRow, setMenuRow] = useState<Row | null>(null);
  const uid = useId();

  useEffect(() => {
    const el = scroller.current;
    if (!el) return;
    const o = new ResizeObserver(() => setWidth(el.clientWidth));
    o.observe(el);
    return () => o.disconnect();
  }, []);

  const v = useVirtualizer({
    count: p.total,
    getScrollElement: () => scroller.current,
    estimateSize: () => ROW,
    overscan: 12,
  });
  const items = v.getVirtualItems();
  const first = items[0]?.index ?? 0;
  const lastIndex = items.at(-1)?.index ?? 0;
  const { onRange } = p;
  useEffect(() => onRange?.(first, lastIndex), [first, lastIndex, onRange]);

  // Follow a selection made on the map, if that row is loaded.
  const { rowAt, total } = p;
  // biome-ignore lint/correctness/useExhaustiveDependencies: only a new selection should scroll the list
  useEffect(() => {
    if (selected === null) return;
    for (let i = 0; i < Math.min(total, 5000); i++) {
      if (rowAt(i)?.id === selected) {
        setFocus(i);
        v.scrollToIndex(i, { align: "auto" });
        return;
      }
    }
  }, [selected]);

  const columns = p.columns.filter((c) => !c.from || width === 0 || width >= c.from);
  const template = `16px minmax(120px, 1fr) ${columns.map((c) => c.width).join(" ")}`;
  const move = (to: number) => {
    const i = Math.max(0, Math.min(p.total - 1, to));
    setFocus(i);
    v.scrollToIndex(i, { align: "auto" });
    const r = p.rowAt(i);
    if (r) useApp.getState().select(r.id);
  };
  const toggle = (r: Row) =>
    !p.locked?.(r) && void (r.inBasket ? takeFromBasket([r.id]) : addToBasket([r.id]));

  const onKeyDown = (e: React.KeyboardEvent) => {
    // Buttons in the heading keep their own keys.
    if (e.target !== e.currentTarget || e.ctrlKey || e.altKey || e.metaKey) return;
    const page = Math.max(1, Math.floor((scroller.current?.clientHeight ?? 300) / ROW) - 1);
    const steps: Record<string, number> = {
      ArrowDown: focus + 1,
      ArrowUp: focus - 1,
      PageDown: focus + page,
      PageUp: focus - page,
      Home: 0,
      End: p.total - 1,
    };
    const to = steps[e.key];
    const row = p.rowAt(focus);
    if (to !== undefined) move(to);
    else if (e.key === "Enter" && row) p.onActivate?.(row);
    else if ((e.key === " " || e.key === "Delete") && row) toggle(row);
    else return;
    e.preventDefault();
  };

  const loaded = p.tickAll
    ? Array.from({ length: p.total }, (_, i) => p.rowAt(i)).filter(
        (r): r is Row => r !== undefined && !p.locked?.(r),
      )
    : [];
  const ticked = loaded.filter((r) => r.inBasket).length;

  const head = (key: string, title: string, right?: boolean, sortable?: boolean) => {
    const on = p.sort?.key === key;
    const arrow =
      on &&
      (p.sort?.descending ? <CaretDown size={10} weight="bold" /> : <CaretUp size={10} weight="bold" />);
    return (
      <div
        key={key}
        role="columnheader"
        tabIndex={-1}
        aria-sort={on ? (p.sort?.descending ? "descending" : "ascending") : undefined}
        className={cx("flex min-w-0 items-center", right && "justify-end")}
      >
        {sortable && p.onSort ? (
          <button
            type="button"
            onClick={() => p.onSort?.(key)}
            className={cx(
              "flex h-6 items-center gap-1 rounded-sm px-1 -mx-1 hover:bg-hover hover:text-ink",
              on && "text-ink",
            )}
          >
            {right && arrow}
            {title}
            {!right && arrow}
          </button>
        ) : (
          <span className="truncate">{title}</span>
        )}
      </div>
    );
  };

  return (
    <div
      role="grid"
      aria-label={p.label}
      aria-rowcount={p.total + 1}
      aria-activedescendant={p.rowAt(focus) ? `${uid}-${focus}` : undefined}
      tabIndex={0}
      onKeyDown={onKeyDown}
      className="group/table flex h-full min-h-0 flex-col bg-paper outline-none!"
    >
      <div
        role="row"
        aria-rowindex={1}
        tabIndex={-1}
        className="grid shrink-0 items-center gap-x-4 border-line border-b bg-margin pr-6 pl-3 text-ink-2 text-xs"
        style={{ gridTemplateColumns: template, height: 28 }}
      >
        <div role="columnheader" tabIndex={-1}>
          <span className="sr-only">In the basket</span>
          {p.tickAll && p.total > 0 && (
            <CheckBox
              label="Put everything in this list in the basket"
              checked={ticked === loaded.length && ticked > 0}
              indeterminate={ticked > 0 && ticked < loaded.length}
              onChange={(on) => {
                const ids = loaded.filter((r) => r.inBasket !== on).map((r) => r.id);
                void (on ? addToBasket(ids) : takeFromBasket(ids));
              }}
            />
          )}
        </div>
        {head(
          "name",
          "Name",
          false,
          p.columns.some((c) => c.sortable),
        )}
        {columns.map((c) => head(c.key, c.title, c.right, c.sortable))}
      </div>
      <EntryMenu row={menuRow}>
        <div
          ref={scroller}
          role={p.total > 0 ? "rowgroup" : "presentation"}
          onPointerLeave={() => p.onHover?.(null)}
          className="min-h-0 flex-1 overflow-x-hidden overflow-y-scroll"
        >
          {p.total === 0 ? (
            p.empty
          ) : (
            <div role="presentation" className="relative" style={{ height: v.getTotalSize() }}>
              {items.map((it) => {
                const r = p.rowAt(it.index);
                return (
                  // biome-ignore lint/a11y/useKeyWithClickEvents: keys are handled by the grid that holds the rows
                  // biome-ignore lint/a11y/useFocusableInteractive: focus stays on the grid, which names the active row
                  <div
                    key={it.key}
                    id={`${uid}-${it.index}`}
                    role="row"
                    aria-rowindex={it.index + 2}
                    aria-selected={r?.id === selected}
                    className={cx(
                      "absolute inset-x-0 top-0 grid items-center gap-x-4 pr-3 pl-3",
                      r && r.id === selected ? "bg-mark-wash" : "hover:bg-hover",
                      it.index === focus && "group-focus-visible/table:shadow-[inset_0_0_0_2px_var(--mark)]",
                    )}
                    style={{
                      height: ROW,
                      transform: `translateY(${it.start}px)`,
                      gridTemplateColumns: template,
                    }}
                    onClick={() => {
                      if (!r) return;
                      setFocus(it.index);
                      useApp.getState().select(r.id);
                    }}
                    onDoubleClick={() => r && p.onActivate?.(r)}
                    onPointerEnter={() => p.onHover?.(r?.id ?? null)}
                    onContextMenuCapture={() => {
                      setMenuRow(r ?? null);
                      if (r) useApp.getState().select(r.id);
                    }}
                  >
                    {r ? (
                      <>
                        {/* biome-ignore lint/a11y/useKeyWithClickEvents: only keeps a tick from also selecting the row */}
                        <span
                          role="gridcell"
                          tabIndex={-1}
                          onClick={(e) => e.stopPropagation()}
                          onDoubleClick={(e) => e.stopPropagation()}
                        >
                          <CheckBox
                            disabled={p.locked?.(r)}
                            tabIndex={-1}
                            label={`Put ${r.name} in the basket`}
                            checked={r.inBasket}
                            onChange={() => toggle(r)}
                          />
                        </span>
                        <span role="gridcell" tabIndex={-1} className="flex min-w-0 items-center gap-2">
                          <EntryIcon row={r} />
                          <span
                            className={cx(
                              "truncate",
                              r.kind === "folder" && "place text-base",
                              r.hidden && "text-ink-2",
                            )}
                            title={r.name}
                          >
                            {r.name}
                          </span>
                          {p.showFolder && r.folder && (
                            <span className="min-w-0 flex-1 truncate text-ink-2 text-xs" title={r.folder}>
                              {r.folder}
                            </span>
                          )}
                        </span>
                        {columns.map((c) => (
                          <span
                            key={c.key}
                            role="gridcell"
                            tabIndex={-1}
                            className={cx("figure min-w-0 truncate", c.right && "text-right")}
                          >
                            {c.cell(r, it.index)}
                          </span>
                        ))}
                      </>
                    ) : (
                      <span
                        role="gridcell"
                        tabIndex={-1}
                        aria-label="Loading"
                        className="col-span-2 h-2 w-2/3 bg-line/60"
                      />
                    )}
                  </div>
                );
              })}
            </div>
          )}
        </div>
      </EntryMenu>
    </div>
  );
}
