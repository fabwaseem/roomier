// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { useQuery } from "@tanstack/react-query";
import { useEffect, useMemo } from "react";
import { type Column, EntryTable } from "@/components/EntryTable";
import { Explain, SAFETY } from "@/components/Explain";
import { Button, Notice } from "@/components/ui";
import { addToBasket } from "@/lib/actions";
import { ago, bytes, dateTime } from "@/lib/format";
import { api, type DevCacheRow, messageOf } from "@/lib/ipc";
import { useApp } from "@/lib/store";
import { NeedsSurvey, PageHead } from "./PageHead";

const HALF_YEAR = 182 * 86_400_000;
const lastUse = (c: DevCacheRow) => Math.max(c.written, c.projectChanged);

export function CachesPage() {
  const { survey, stamp, selected } = useApp();
  const q = useQuery({
    queryKey: ["caches", survey?.id, stamp],
    enabled: survey !== null,
    placeholderData: (old) => old,
    queryFn: () => api.devCaches(),
  });
  const list = useMemo(() => q.data ?? [], [q.data]);
  const byId = useMemo(() => new Map(list.map((c) => [c.row.id, c])), [list]);
  // The pane beside the list explains the row that is marked.
  const first = list[0]?.row.id;
  useEffect(() => {
    const s = useApp.getState();
    if (first !== undefined && (s.selected === null || !byId.has(s.selected))) s.select(first);
  }, [first, byId]);
  if (!survey)
    return <NeedsSurvey what="Roomier then lists the build output and package caches it finds there." />;
  if (q.isError) return <Notice title="The list could not be made">{messageOf(q.error)}</Notice>;

  const total = list.reduce((s, c) => s + c.row.disk, 0);
  const idle = list.filter(
    (c) => c.rule.safety === "rebuilds" && !c.row.inBasket && Date.now() - lastUse(c) > HALF_YEAR,
  );
  const picked = (selected !== null && byId.get(selected)) || list[0];

  const columns: Column[] = [
    { key: "tool", title: "Tool", width: "76px", cell: (r) => byId.get(r.id)?.tool },
    { key: "disk", title: "On disk", width: "76px", right: true, cell: (r) => bytes(r.disk) },
    {
      key: "use",
      title: "Last use",
      width: "116px",
      right: true,
      cell: (r) => {
        const c = byId.get(r.id);
        return c ? <span title={`Written ${dateTime(c.written)}`}>{ago(lastUse(c))}</span> : "";
      },
    },
    {
      key: "safety",
      title: "If removed",
      width: "148px",
      from: 640,
      cell: (r) => {
        const s = byId.get(r.id)?.rule.safety;
        return s ? SAFETY[s] : "";
      },
    },
  ];

  return (
    <div className="flex h-full min-h-0 flex-col">
      <PageHead
        title="Developer caches"
        tools={
          <Button disabled={idle.length === 0} onClick={() => void addToBasket(idle.map((c) => c.row.id))}>
            Add those unused for 6 months
            {idle.length > 0 && (
              <span className="figure text-ink-2">{bytes(idle.reduce((s, c) => s + c.row.disk, 0))}</span>
            )}
          </Button>
        }
      >
        {list.length > 0
          ? `${bytes(total)} in ${list.length} ${list.length === 1 ? "place" : "places"}. Last use is the newest change in the cache or in the project beside it.`
          : "Build output and package caches in this survey."}
      </PageHead>
      <div className="flex min-h-0 flex-1">
        <div className="min-w-0 flex-1">
          <EntryTable
            label="Developer caches"
            total={list.length}
            rowAt={(i) => list[i]?.row}
            columns={columns}
            tickAll
            locked={(r) => byId.get(r.id)?.rule.safety === "keep"}
            showFolder
            onActivate={(r) => useApp.getState().open(r.id)}
            empty={
              q.isPending ? (
                <p className="p-4 text-ink-2">Looking through the survey…</p>
              ) : (
                <Notice title="No developer caches here">
                  {survey.name} holds none of the folders Roomier knows. Caches shared by all projects are
                  usually in your user folder on drive C.
                </Notice>
              )
            }
          />
        </div>
        {picked && (
          <aside className="w-[clamp(240px,28%,320px)] shrink-0 overflow-y-auto border-line border-l p-4">
            <p className="mb-3 break-all">
              <span className="place text-base">{picked.row.name}</span>
              <span className="block text-ink-2 text-xs">{picked.row.folder}</span>
            </p>
            <Explain rule={picked.rule} as="h2" />
            <dl className="figure mt-3 grid grid-cols-[auto_1fr] gap-x-4 gap-y-0.5 border-line border-t pt-3">
              <dt className="text-ink-2">Cache last written</dt>
              <dd className="text-right">{ago(picked.written)}</dd>
              {picked.projectChanged > 0 && (
                <>
                  <dt className="text-ink-2">Project last changed</dt>
                  <dd className="text-right">{ago(picked.projectChanged)}</dd>
                </>
              )}
            </dl>
          </aside>
        )}
      </div>
    </div>
  );
}
