// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { useQuery } from "@tanstack/react-query";
import { useEffect, useState } from "react";
import { bytes, date, plural } from "@/lib/format";
import { api } from "@/lib/ipc";
import { useApp, useHover } from "@/lib/store";
import { CATEGORY_NAMES } from "./cells";

/** Facts about the entry under the pointer. */
export function HoverCard({ id, x, y }: { id: number; x: number; y: number }) {
  const ref = useHover((s) => s.ref);
  const stamp = useApp((s) => s.stamp);
  const survey = useApp((s) => s.survey?.id);
  // Wait a moment so that sweeping across the map asks for nothing.
  const [asked, setAsked] = useState(id);
  useEffect(() => {
    const t = setTimeout(() => setAsked(id), 40);
    return () => clearTimeout(t);
  }, [id]);
  const q = useQuery({
    queryKey: ["row", survey, asked, stamp],
    queryFn: async () => (await api.rows([asked]))[0] ?? null,
    placeholderData: (old) => old,
    gcTime: 10_000,
  });
  const r = q.data;
  if (!r) return null;
  const right = x > window.innerWidth - 330;
  const low = y > window.innerHeight - 130;
  return (
    <div
      className="pointer-events-none fixed z-30 max-w-78 rounded-sm border border-line bg-raised px-2.5 py-1.5 shadow-float"
      style={{
        left: right ? undefined : x + 14,
        right: right ? window.innerWidth - x + 14 : undefined,
        top: low ? undefined : y + 14,
        bottom: low ? window.innerHeight - y + 14 : undefined,
      }}
    >
      <div className="flex items-baseline gap-3">
        <span
          className={
            r.kind === "folder" ? "place min-w-0 truncate text-base" : "min-w-0 truncate font-medium"
          }
        >
          {r.name}
        </span>
        <span className="figure ml-auto shrink-0 text-ink-2 text-xs">{ref}</span>
      </div>
      <div className="figure text-ink-2">
        <span className="font-semibold text-ink">{bytes(r.disk)}</span>
        {r.onlineOnly ? `, ${bytes(r.size)} stored online only` : ` on disk`}
        {r.kind === "folder"
          ? `, ${plural(r.files, "file")}`
          : `, ${CATEGORY_NAMES[r.category].toLowerCase()}`}
      </div>
      <div className="figure text-ink-2 text-xs">Last changed {date(r.changed)}</div>
      {r.ruleTitle && <div className="mt-0.5 text-xs">{r.ruleTitle}</div>}
    </div>
  );
}
