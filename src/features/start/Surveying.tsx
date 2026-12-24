// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { useEffect, useState } from "react";
import { Button } from "@/components/ui";
import { attempt } from "@/lib/actions";
import { bytes, count } from "@/lib/format";
import { api, type SurveyProgress } from "@/lib/ipc";
import { squarify } from "./squarify";

/** The sheet filling in while a survey runs. */
export function Surveying({ progress: p }: { progress: SurveyProgress }) {
  const [stopping, setStopping] = useState(false);
  const [seconds, setSeconds] = useState(0);
  useEffect(() => {
    const t = setInterval(() => setSeconds((s) => s + 1), 1000);
    return () => clearInterval(t);
  }, []);
  // Sheets are drawn wide; stretch the unit square to match.
  const tiles = squarify(
    p.top.map((t) => ({ item: t, value: t.bytes })),
    160,
    100,
  );
  const now = p.finishing ? "Drawing the map" : stopping ? "Stopping" : "Surveying";
  return (
    <div className="flex h-full min-h-0 flex-col bg-paper p-5">
      <div className="flex shrink-0 items-end gap-10 pb-4" aria-live="off">
        <div className="min-w-0 flex-1">
          <h1 className="font-semibold text-xl" aria-live="polite">
            {now}
          </h1>
          <p className="truncate text-ink-2" title={p.current}>
            {p.finishing ? "Sorting folders and adding up sizes" : p.current}
          </p>
        </div>
        <Figure label="Found" value={bytes(p.bytes)} />
        <Figure label="Files" value={count(p.files)} />
        <Figure label="Folders" value={count(p.folders)} />
        <Figure label="Time" value={`${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, "0")}`} />
        <Button
          className="h-8"
          disabled={stopping || p.finishing}
          onClick={() => {
            setStopping(true);
            void attempt(() => api.stopSurvey());
          }}
        >
          Stop
        </Button>
      </div>
      <div className="relative min-h-0 flex-1 border-4 border-ink border-double">
        {tiles.map((t) => (
          <div
            key={t.item.name}
            className={`absolute overflow-hidden rounded-sm border border-contour transition-[left,top,width,height] duration-150 ${t.item.finished ? "bg-hover" : "hatch"}`}
            style={{ left: `${t.x / 1.6}%`, top: `${t.y}%`, width: `${t.w / 1.6}%`, height: `${t.h}%` }}
          >
            {t.w > 14 && t.h > 8 && (
              <div className="p-2">
                <div className="place truncate bg-paper/70 text-base">{t.item.name}</div>
                <div className="figure w-fit bg-paper/70 text-ink-2">{bytes(t.item.bytes)}</div>
              </div>
            )}
          </div>
        ))}
      </div>
      <p className="shrink-0 pt-3 text-ink-2">
        Hatched folders are still being read.
        {p.unreadable > 0 && ` ${count(p.unreadable)} could not be opened so far.`}
      </p>
    </div>
  );
}

function Figure({ label, value }: { label: string; value: string }) {
  return (
    <div className="shrink-0 text-right">
      <div className="text-ink-2 text-xs">{label}</div>
      <div className="figure font-semibold text-lg">{value}</div>
    </div>
  );
}
