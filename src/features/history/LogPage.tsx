// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { useQuery } from "@tanstack/react-query";
import { useVirtualizer } from "@tanstack/react-virtual";
import { useMemo, useRef, useState } from "react";
import { Button, Notice } from "@/components/ui";
import { PageHead } from "@/features/tools/PageHead";
import { undo } from "@/lib/actions";
import { bytes, dateTime, plural } from "@/lib/format";
import { api, messageOf, type Removal, type RemovalState } from "@/lib/ipc";
import { BIN } from "@/lib/system";

const STATES: Record<RemovalState, string> = {
  started: "Interrupted",
  recycled: `In the ${BIN}`,
  deleted: "Deleted for good",
  partly: "Partly removed",
  kept: "Left in place",
  restored: "Put back",
};

type Line = { batch: Removal[] } | { item: Removal };

export function LogPage() {
  const q = useQuery({ queryKey: ["log"], queryFn: () => api.removalLog(), staleTime: 0 });
  const [busy, setBusy] = useState<number | null>(null);
  const scroller = useRef<HTMLDivElement>(null);
  const lines = useMemo(() => {
    const out: Line[] = [];
    const groups = new Map<number, Removal[]>();
    for (const r of q.data ?? []) groups.set(r.batch, [...(groups.get(r.batch) ?? []), r]);
    for (const batch of groups.values()) {
      out.push({ batch });
      for (const item of batch) out.push({ item });
    }
    return out;
  }, [q.data]);
  const v = useVirtualizer({
    count: lines.length,
    getScrollElement: () => scroller.current,
    estimateSize: (i) => {
      const l = lines[i];
      return l && "batch" in l ? 48 : l && "item" in l && l.item.note ? 46 : 30;
    },
    overscan: 10,
  });
  if (q.isError) return <Notice title="The log could not be read">{messageOf(q.error)}</Notice>;
  const run = async (ids: number[], batch: number) => {
    setBusy(batch);
    await undo(ids);
    setBusy(null);
  };
  return (
    <div className="flex h-full min-h-0 flex-col">
      <PageHead title="Removal log">
        Everything Roomier removed or left in place, newest first. Undo works while an item is still in the
        {BIN}.
      </PageHead>
      {q.data?.length === 0 ? (
        <Notice title="Nothing removed yet">
          Each removal is written here before it starts, so you can always see what happened.
        </Notice>
      ) : (
        <section
          ref={scroller}
          aria-label="Removed items"
          // biome-ignore lint/a11y/noNoninteractiveTabindex: the arrow keys must be able to scroll it
          tabIndex={0}
          className="min-h-0 flex-1 overflow-y-scroll bg-paper"
        >
          <div className="relative" style={{ height: v.getTotalSize() }}>
            {v.getVirtualItems().map((it) => {
              const l = lines[it.index];
              if (!l) return null;
              const place = { height: it.size, transform: `translateY(${it.start}px)` };
              if ("batch" in l) {
                const can = l.batch.filter((r) => r.state === "recycled");
                const first = l.batch[0];
                return (
                  <div
                    key={it.key}
                    className="absolute inset-x-0 top-0 flex items-end gap-3 border-line border-b px-5 pb-1.5"
                    style={place}
                  >
                    <h2 className="font-semibold">{dateTime(first?.at ?? 0)}</h2>
                    <span className="figure flex-1 text-ink-2">
                      {plural(l.batch.length, "item")}, {bytes(l.batch.reduce((s, r) => s + r.bytes, 0))}
                    </span>
                    {can.length > 1 && (
                      <Button
                        className="h-6.5"
                        busy={busy === first?.batch}
                        onClick={() =>
                          void run(
                            can.map((r) => r.id),
                            first?.batch ?? 0,
                          )
                        }
                      >
                        Undo all {can.length}
                      </Button>
                    )}
                  </div>
                );
              }
              const r = l.item;
              return (
                <div
                  key={it.key}
                  className="absolute inset-x-0 top-0 flex items-center gap-4 px-5 hover:bg-hover"
                  style={place}
                >
                  <div className="min-w-0 flex-1">
                    <div className="selectable truncate" title={r.original}>
                      {r.original}
                    </div>
                    {r.note && (
                      <div className="truncate text-ink-2 text-xs" title={r.note}>
                        {r.note}
                      </div>
                    )}
                  </div>
                  <span className="figure w-20 shrink-0 text-right">{bytes(r.bytes)}</span>
                  <span className="w-32 shrink-0 text-ink-2">{STATES[r.state]}</span>
                  <span className="w-14 shrink-0 text-right">
                    {r.state === "recycled" && (
                      <Button
                        look="quiet"
                        className="h-6.5"
                        busy={busy === r.batch}
                        onClick={() => void run([r.id], r.batch)}
                      >
                        Undo
                      </Button>
                    )}
                  </span>
                </div>
              );
            })}
          </div>
        </section>
      )}
    </div>
  );
}
