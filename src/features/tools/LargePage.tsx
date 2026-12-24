// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { MagnifyingGlass } from "@phosphor-icons/react";
import { useQuery } from "@tanstack/react-query";
import { useDeferredValue } from "react";
import { create } from "zustand";
import { type Column, EntryTable } from "@/components/EntryTable";
import { LabelledCheck, Notice, Select } from "@/components/ui";
import { CATEGORIES, CATEGORY_NAMES } from "@/features/map/cells";
import { showOnMap } from "@/lib/actions";
import { ago, bytes, count, date } from "@/lib/format";
import { api, type Category, type FindRequest, messageOf } from "@/lib/ipc";
import { useApp } from "@/lib/store";
import { NeedsSurvey, PageHead } from "./PageHead";

const MB = 1024 ** 2;

export const useFilter = create<FindRequest>(() => ({
  text: "",
  minSize: 100 * MB,
  olderThanDays: 0,
  category: null,
  folders: false,
}));

export const FILE_COLUMNS: Column[] = [
  { key: "disk", title: "On disk", width: "76px", right: true, cell: (r) => bytes(r.disk) },
  {
    key: "changed",
    title: "Last changed",
    width: "116px",
    right: true,
    cell: (r) => <span title={date(r.changed)}>{ago(r.changed)}</span>,
  },
  {
    key: "type",
    title: "Type",
    width: "176px",
    from: 700,
    cell: (r) => (r.kind === "folder" ? "Folder" : CATEGORY_NAMES[r.category]),
  },
];

export function LargePage() {
  const { survey, stamp } = useApp();
  const f = useFilter();
  const text = useDeferredValue(f.text);
  const request = { ...f, text };
  const q = useQuery({
    queryKey: ["find", survey?.id, stamp, request],
    enabled: survey !== null,
    placeholderData: (old) => old,
    gcTime: 10_000,
    queryFn: () => api.findEntries(request),
  });
  if (!survey) return <NeedsSurvey what="You can then filter its files by size, age and type." />;
  if (q.isError) return <Notice title="The search did not work">{messageOf(q.error)}</Notice>;
  const rows = q.data?.rows ?? [];
  const more = (q.data?.total ?? 0) - rows.length;
  return (
    <div className="flex h-full min-h-0 flex-col">
      <PageHead
        title="Large and old files"
        tools={
          <>
            <label className="flex h-7 w-52 items-center gap-1.5 rounded-sm border border-line bg-raised px-2 focus-within:border-mark focus-within:shadow-[0_0_0_1px_var(--mark)] hover:border-line-2">
              <MagnifyingGlass size={14} className="shrink-0 text-ink-2" />
              <input
                aria-label="Part of the name"
                placeholder="Part of the name"
                value={f.text}
                onChange={(e) => useFilter.setState({ text: e.target.value })}
                className="min-w-0 flex-1 bg-transparent outline-none placeholder:text-ink-2"
              />
            </label>
            <Select
              label="Smallest size"
              value={f.minSize}
              onChange={(minSize) => useFilter.setState({ minSize })}
              options={[
                { value: 0, label: "Any size" },
                { value: 10 * MB, label: "Over 10 MB" },
                { value: 100 * MB, label: "Over 100 MB" },
                { value: 500 * MB, label: "Over 500 MB" },
                { value: 1024 * MB, label: "Over 1 GB" },
                { value: 5120 * MB, label: "Over 5 GB" },
              ]}
            />
            <Select
              label="Age"
              value={f.olderThanDays}
              onChange={(olderThanDays) => useFilter.setState({ olderThanDays })}
              options={[
                { value: 0, label: "Any age" },
                { value: 30, label: "Unchanged for a month" },
                { value: 182, label: "Unchanged for 6 months" },
                { value: 365, label: "Unchanged for a year" },
                { value: 1095, label: "Unchanged for 3 years" },
              ]}
            />
            <Select
              label="Type"
              value={f.category ?? "any"}
              onChange={(c) => useFilter.setState({ category: c === "any" ? null : (c as Category) })}
              options={[
                { value: "any", label: "Any type" },
                ...CATEGORIES.map((c) => ({ value: c as string, label: CATEGORY_NAMES[c] })),
              ]}
            />
            <LabelledCheck
              text="Folders too"
              checked={f.folders}
              onChange={(folders) => useFilter.setState({ folders })}
            />
          </>
        }
      >
        {q.data
          ? `${count(q.data.total)} found, ${bytes(q.data.bytes)} in files.${more > 0 ? ` The largest ${count(rows.length)} are listed.` : ""} Age counts from the last change, because systems do not reliably record when a file was last opened.`
          : "Searching…"}
      </PageHead>
      <div className="min-h-0 flex-1">
        <EntryTable
          label="Large and old files"
          total={rows.length}
          rowAt={(i) => rows[i]}
          columns={FILE_COLUMNS}
          showFolder
          onActivate={(r) => void showOnMap(r.id)}
          empty={
            q.isPending ? (
              <p className="p-4 text-ink-2">Searching…</p>
            ) : (
              <Notice title="Nothing matches">Try a smaller size, any age or a shorter name.</Notice>
            )
          }
        />
      </div>
    </div>
  );
}
