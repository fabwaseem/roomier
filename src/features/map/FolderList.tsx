// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { useQueries } from "@tanstack/react-query";
import { useCallback, useState } from "react";
import { type Column, EntryTable } from "@/components/EntryTable";
import { bytes, count, date, percent } from "@/lib/format";
import { api, type Row, type SortBy } from "@/lib/ipc";
import { useDetails } from "@/lib/queries";
import { useApp, useHover, useRefs, useView } from "@/lib/store";

const PAGE = 200;

/** Contents of the folder on the map. Pages are loaded as they come into view. */
export function FolderList() {
  const { node, stamp, survey } = useApp();
  const { sort, descending, onDisk, kind, set } = useView();
  const refs = useRefs((s) => s.refs);
  const [range, setRange] = useState<[number, number]>([0, 0]);
  const pages: number[] = [];
  for (let p = Math.floor(range[0] / PAGE); p <= Math.floor(range[1] / PAGE); p++) pages.push(p);
  if (!pages.includes(0)) pages.unshift(0);

  const results = useQueries({
    queries: pages.map((p) => ({
      queryKey: ["children", survey?.id, node, sort, descending, stamp, p],
      queryFn: () => api.listChildren(node, sort, descending, p * PAGE, PAGE),
      gcTime: 30_000,
    })),
  });
  const total = results[0]?.data?.total ?? 0;
  const byPage = new Map(pages.map((p, i) => [p, results[i]?.data?.rows]));
  const rowAt = (i: number): Row | undefined => byPage.get(Math.floor(i / PAGE))?.[i % PAGE];
  const onRange = useCallback(
    (a: number, b: number) => setRange((r) => (r[0] === a && r[1] === b ? r : [a, b])),
    [],
  );
  const parentSize = useParentSize();

  const columns: Column[] = [
    ...(kind === "map"
      ? [
          {
            key: "ref",
            title: "Map",
            width: "30px",
            cell: (r: Row) => <span className="text-contour">{refs.get(r.id) ?? ""}</span>,
          },
        ]
      : []),
    {
      key: "share",
      title: "Share",
      width: "50px",
      right: true,
      from: 380,
      cell: (r) => <span className="text-ink-2">{percent(onDisk ? r.disk : r.size, parentSize)}</span>,
    },
    onDisk
      ? {
          key: "disk",
          title: "On disk",
          width: "72px",
          right: true,
          sortable: true,
          cell: (r) => bytes(r.disk),
        }
      : {
          key: "size",
          title: "File size",
          width: "72px",
          right: true,
          sortable: true,
          cell: (r) => bytes(r.size),
        },
    {
      key: "files",
      title: "Files",
      width: "66px",
      right: true,
      from: 470,
      sortable: true,
      cell: (r) => (r.kind === "folder" ? count(r.files) : ""),
    },
    {
      key: "changed",
      title: "Changed",
      width: "92px",
      right: true,
      from: 560,
      sortable: true,
      cell: (r) => date(r.changed),
    },
  ];

  const failed = results.find((r) => r.isError);
  return (
    <EntryTable
      key={`${survey?.id}-${node}`}
      label="Contents of this folder"
      total={total}
      rowAt={rowAt}
      columns={columns}
      sort={{ key: sort, descending }}
      onSort={(k) =>
        set(k === sort ? { descending: !descending } : { sort: k as SortBy, descending: k !== "name" })
      }
      onRange={onRange}
      onHover={(id) => useHover.getState().set(id, id === null ? "" : (refs.get(id) ?? ""))}
      onActivate={(r) => (r.kind === "folder" ? useApp.getState().open(r.id) : undefined)}
      empty={
        <p className="p-4 text-ink-2">
          {failed
            ? "This list could not be loaded. Open another folder, or survey again."
            : results[0]?.isPending
              ? "Loading…"
              : "This folder is empty."}
        </p>
      }
    />
  );
}

function useParentSize(): number {
  const node = useApp((s) => s.node);
  const onDisk = useView((s) => s.onDisk);
  const d = useDetails(node).data;
  return d ? (onDisk ? d.row.disk : d.row.size) : 0;
}
