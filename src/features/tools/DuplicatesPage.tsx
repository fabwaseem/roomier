// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { useQuery, useQueryClient } from "@tanstack/react-query";
import { useVirtualizer } from "@tanstack/react-virtual";
import { useMemo, useRef, useState } from "react";
import { EntryIcon } from "@/components/EntryTable";
import { Button, CheckBox, Meter, Notice, Select } from "@/components/ui";
import { EntryMenu } from "@/features/map/EntryMenu";
import { addToBasket, showOnMap, takeFromBasket } from "@/lib/actions";
import { bytes, count, date, percent, plural } from "@/lib/format";
import {
  api,
  channel,
  type DupeGroup,
  type DupeProgress,
  type DupeReport,
  messageOf,
  type Row,
} from "@/lib/ipc";
import { useApp } from "@/lib/store";

import { NeedsSurvey, PageHead } from "./PageHead";

const MB = 1024 ** 2;
const STAGES = [
  "Preparing",
  "Comparing sizes",
  "Comparing the start and end of files",
  "Comparing full contents",
];

type Line =
  | { kind: "group"; group: DupeGroup }
  | { kind: "copy"; row: Row; names: number; group: DupeGroup; oldest: boolean };

export function DuplicatesPage() {
  const { survey, stamp } = useApp();
  const client = useQueryClient();
  const [min, setMin] = useState(MB);
  const [progress, setProgress] = useState<DupeProgress | null>(null);
  const [failed, setFailed] = useState<string | null>(null);
  const report = useQuery<DupeReport | null>({
    queryKey: ["dupes", survey?.id],
    queryFn: () => null,
    enabled: false,
    gcTime: Number.POSITIVE_INFINITY,
  }).data;

  // Baskets and removals change after the search, so look the rows up again.
  const ids = useMemo(() => report?.groups.flatMap((g) => g.copies.flat().map((r) => r.id)) ?? [], [report]);
  const fresh = useQuery({
    queryKey: ["dupe-rows", survey?.id, stamp, ids.length, report?.extra],
    enabled: ids.length > 0,
    placeholderData: (old) => old,
    queryFn: async () => new Map((await api.rows(ids)).map((r) => [r.id, r])),
  }).data;

  const lines = useMemo(() => {
    const out: Line[] = [];
    for (const group of report?.groups ?? []) {
      const copies = group.copies
        .map((names) => names.map((n) => (fresh ? fresh.get(n.id) : n)).filter((r) => r !== undefined))
        .filter((names) => names.length > 0);
      if (copies.length < 2) continue;
      out.push({ kind: "group", group: { ...group, copies } });
      copies.forEach((names, i) => {
        for (const row of names) out.push({ kind: "copy", row, names: names.length, group, oldest: i === 0 });
      });
    }
    return out;
  }, [report, fresh]);

  const scroller = useRef<HTMLDivElement>(null);
  const [menuRow, setMenuRow] = useState<Row | null>(null);
  const v = useVirtualizer({
    count: lines.length,
    getScrollElement: () => scroller.current,
    estimateSize: (i) => (lines[i]?.kind === "group" ? 38 : 27),
    overscan: 15,
  });

  if (!survey)
    return <NeedsSurvey what="Roomier can then compare its files and show the ones stored more than once." />;

  if (survey.mode === "sample")
    return (
      <NeedsSurvey
        title="The sample has no real files to compare"
        what="Survey a drive or folder of your own, and Roomier shows the files stored there more than once."
      />
    );

  const run = async () => {
    setFailed(null);
    setProgress({ stage: 0, done: 0, total: 0 });
    try {
      const r = await api.findDuplicates(min, channel(setProgress));
      if (r) client.setQueryData(["dupes", survey.id], r);
      else useApp.getState().toast("The search was stopped.");
    } catch (e) {
      setFailed(messageOf(e));
    } finally {
      setProgress(null);
    }
  };

  /** Everything but the oldest copy of each group. */
  const spare = () => {
    const pick: number[] = [];
    for (const l of lines)
      if (l.kind === "group")
        for (const c of l.group.copies.slice(1)) for (const r of c) if (!r.inBasket) pick.push(r.id);
    void addToBasket(pick);
  };

  const notes: string[] = [];
  if (report?.unread)
    notes.push(
      `${plural(report.unread, "file")} could not be read and ${report.unread === 1 ? "was" : "were"} left out.`,
    );
  if (report?.onlineOnly)
    notes.push(
      `${plural(report.onlineOnly, "file")} stored online only ${report.onlineOnly === 1 ? "was" : "were"} not downloaded or compared.`,
    );
  if (report && report.totalGroups > report.groups.length)
    notes.push(`The ${count(report.groups.length)} largest groups are listed.`);

  return (
    <div className="flex h-full min-h-0 flex-col">
      <PageHead
        title="Duplicates"
        tools={
          progress ? undefined : (
            <>
              <Select
                label="Smallest size"
                value={min}
                onChange={setMin}
                options={[
                  { value: 1, label: "Files of any size" },
                  { value: MB, label: "Files over 1 MB" },
                  { value: 10 * MB, label: "Files over 10 MB" },
                  { value: 100 * MB, label: "Files over 100 MB" },
                ]}
              />
              <Button
                look={report ? "plain" : "primary"}
                className={report ? "" : "h-7"}
                onClick={() => void run()}
              >
                {report ? "Search again" : "Find duplicates"}
              </Button>
              {lines.length > 0 && <Button onClick={spare}>Add all but the oldest copy</Button>}
            </>
          )
        }
      >
        {report
          ? `${plural(report.totalGroups, "group")} with the same content. The extra copies take ${bytes(report.extra)}. ${notes.join(" ")}`
          : "Finds files with exactly the same content, whatever they are called. One copy of each always stays."}
      </PageHead>
      {progress ? (
        <div className="grid flex-1 place-items-center">
          <div className="w-100">
            <div className="flex justify-between pb-1.5">
              <span aria-live="polite">{STAGES[progress.stage] ?? STAGES[0]}</span>
              <span className="figure text-ink-2">
                {progress.total > 0
                  ? `${bytes(progress.done)} of ${bytes(progress.total)}, ${percent(progress.done, progress.total)}`
                  : ""}
              </span>
            </div>
            <Meter
              label="Search for duplicates"
              value={progress.total > 0 ? progress.done / progress.total : 0}
            />
            <Button className="mt-4" onClick={() => void api.stopDuplicates()}>
              Stop
            </Button>
          </div>
        </div>
      ) : failed ? (
        <Notice title="The search did not run">{failed}</Notice>
      ) : !report ? (
        <Notice title="Not searched yet">
          Roomier compares sizes first, then parts, then whole files. Files stored online only are never
          downloaded, and several names for one file are not counted as copies.
        </Notice>
      ) : lines.length === 0 ? (
        <Notice title="No duplicates">Every file of this size in the survey is different.</Notice>
      ) : (
        <EntryMenu row={menuRow}>
          <div ref={scroller} className="min-h-0 flex-1 overflow-y-scroll bg-paper">
            <div className="relative" style={{ height: v.getTotalSize() }}>
              {v.getVirtualItems().map((it) => {
                const l = lines[it.index];
                if (!l) return null;
                const place = { height: it.size, transform: `translateY(${it.start}px)` };
                if (l.kind === "group")
                  return (
                    <div
                      key={it.key}
                      className="figure absolute inset-x-0 top-0 flex items-end gap-3 border-line border-b px-3 pb-1.5"
                      style={place}
                    >
                      <span className="font-semibold">
                        {plural(l.group.copies.length, "copy", "copies")} of {bytes(l.group.size)}
                      </span>
                      <span className="text-ink-2">
                        {bytes(l.group.size * (l.group.copies.length - 1))} extra
                      </span>
                    </div>
                  );
                const { row } = l;
                return (
                  // biome-ignore lint/a11y/noStaticElementInteractions: the tick box and menu carry the actions; double click is a shortcut
                  <div
                    key={it.key}
                    className="absolute inset-x-0 top-0 flex items-center gap-3 px-3 hover:bg-hover"
                    style={place}
                    onDoubleClick={() => void showOnMap(row.id)}
                    onContextMenuCapture={() => setMenuRow(row)}
                  >
                    <CheckBox
                      label={`Put ${row.name} in ${row.folder} in the basket`}
                      checked={row.inBasket}
                      onChange={() => void (row.inBasket ? takeFromBasket([row.id]) : addToBasket([row.id]))}
                    />
                    <EntryIcon row={row} />
                    <span className="max-w-[45%] shrink-0 truncate">{row.name}</span>
                    <span className="min-w-0 flex-1 truncate text-ink-2 text-xs">{row.folder}</span>
                    {l.names > 1 && (
                      <span className="shrink-0 text-ink-2 text-xs">Same file, {l.names} names</span>
                    )}
                    {l.oldest && <span className="shrink-0 text-ink-2 text-xs">Oldest</span>}
                    <span className="figure w-24 shrink-0 text-right">{date(row.changed)}</span>
                  </div>
                );
              })}
            </div>
          </div>
        </EntryMenu>
      )}
    </div>
  );
}
