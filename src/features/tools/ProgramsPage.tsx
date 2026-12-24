// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { CaretDown, CaretUp, MapTrifold, Package } from "@phosphor-icons/react";
import { useQuery } from "@tanstack/react-query";
import { useMemo, useState } from "react";
import { EVIDENCE } from "@/components/Belongs";
import { type Column, EntryTable } from "@/components/EntryTable";
import { Button, cx, Notice, Segmented } from "@/components/ui";
import { attempt, showOnMap } from "@/lib/actions";
import { ago, bytes, date, plural, signed } from "@/lib/format";
import { api, messageOf, type ProgramRow, type Programs } from "@/lib/ipc";
import { moveInRows } from "@/lib/rows";
import { useApp } from "@/lib/store";
import { NeedsSurvey, PageHead } from "./PageHead";

type Sort = "name" | "bytes" | "change" | "listed";

function summary(name: string, p: Programs): string {
  const first = `Programs and Windows hold ${bytes(p.matched)} of the ${bytes(p.total)} in ${name}. The rest is your own files, or not known.`;
  const top = [...p.list].sort((a, b) => (b.change ?? 0) - (a.change ?? 0))[0];
  return top?.change && top.change > 1024 ** 2 && p.baseline
    ? `${first} ${top.name} grew most since ${date(p.baseline.taken)} (${signed(top.change)}).`
    : first;
}

export function ProgramsPage() {
  const { survey, stamp } = useApp();
  const q = useQuery({
    queryKey: ["programs", survey?.id, stamp],
    enabled: survey !== null,
    placeholderData: (old, last) => (last?.queryKey[1] === survey?.id ? old : undefined),
    queryFn: () => api.programs(),
  });
  const [view, setView] = useState<"programs" | "unmatched">("programs");
  const [sort, setSort] = useState<{ by: Sort; down: boolean }>({ by: "bytes", down: true });
  const [picked, setPicked] = useState<string | null>(null);
  const list = useMemo(() => {
    const value = (p: ProgramRow) => (sort.by === "name" ? 0 : (p[sort.by] ?? 0));
    return [...(q.data?.list ?? [])].sort(
      (a, b) =>
        (sort.down ? -1 : 1) *
        (value(a) - value(b) || (sort.by === "name" ? a.name.localeCompare(b.name) : 0)),
    );
  }, [q.data, sort]);
  if (!survey)
    return (
      <NeedsSurvey what="Roomier then adds up what each program really takes, in all the folders it uses." />
    );
  if (q.isError) return <Notice title="The programs could not be listed">{messageOf(q.error)}</Notice>;
  const on = list.find((p) => p.name === picked) ?? list[0];
  const lone = q.data?.unmatched ?? [];
  return (
    <div className="flex h-full min-h-0 flex-col">
      <PageHead
        title="Programs"
        tools={
          <Segmented
            label="Show"
            value={view}
            onChange={setView}
            options={[
              { value: "programs", label: "Programs" },
              { value: "unmatched", label: `No program found (${lone.length})` },
            ]}
          />
        }
      >
        {q.data
          ? view === "programs"
            ? summary(survey.name, q.data)
            : "These folders sit where programs keep their data, but nothing Windows lists fits them. Some are left over, others belong to portable programs still in use. Look before you remove one."
          : "Adding up what each program takes…"}
      </PageHead>
      {view === "unmatched" ? (
        <Unmatched rows={lone} />
      ) : q.data && list.length === 0 ? (
        <Notice title="No program folders in this survey">
          Programs keep their files in Program Files, ProgramData and your user folder. Survey the whole drive
          C to see them.
        </Notice>
      ) : (
        <div className="flex min-h-0 flex-1 bg-paper">
          <div className="@container min-w-0 flex-1 overflow-y-auto">
            <Table
              list={list}
              since={q.data?.baseline?.taken ?? null}
              on={on}
              sort={sort}
              onSort={(by) => setSort({ by, down: sort.by === by ? !sort.down : by !== "name" })}
              onPick={setPicked}
            />
          </div>
          {on && <Places p={on} sample={survey.mode === "sample"} />}
        </div>
      )}
    </div>
  );
}

function Table({
  list,
  since,
  on,
  sort,
  onSort,
  onPick,
}: {
  list: ProgramRow[];
  since: number | null;
  on: ProgramRow | undefined;
  sort: { by: Sort; down: boolean };
  onSort: (by: Sort) => void;
  onPick: (name: string) => void;
}) {
  const most = Math.max(1, ...list.map((p) => Math.max(p.bytes, p.listed ?? 0)));
  const head = (by: Sort, title: string, className: string) => (
    <th
      className={cx("font-normal", className)}
      aria-sort={sort.by === by ? (sort.down ? "descending" : "ascending") : undefined}
    >
      <button
        type="button"
        onClick={() => onSort(by)}
        className={cx(
          "-mx-1 inline-flex h-6 items-center gap-1 rounded-sm px-1 hover:bg-hover hover:text-ink",
          sort.by === by && "text-ink",
        )}
      >
        {title}
        {sort.by === by &&
          (sort.down ? <CaretDown size={10} weight="bold" /> : <CaretUp size={10} weight="bold" />)}
      </button>
    </th>
  );
  return (
    <table className="w-full table-fixed border-collapse">
      <thead className="sticky top-0 z-10 bg-margin text-left text-ink-2 text-xs">
        <tr className="h-7 border-line border-b">
          {head("name", "Program", "pl-5")}
          <th className="@max-2xl:hidden w-[24%] pl-4 font-normal">Solid: the part Windows shows</th>
          {head("listed", "Windows shows", "w-28 text-right")}
          {head("bytes", "Really on disk", "w-28 text-right")}
          {since !== null && head("change", `Since ${date(since)}`, "w-34 pr-5 text-right")}
        </tr>
      </thead>
      <tbody onKeyDown={(e) => moveInRows(e)}>
        {list.map((p) => (
          <tr key={p.name} className={cx("h-8", p === on ? "bg-mark-wash" : "hover:bg-hover")}>
            <td className="pl-5">
              <button
                type="button"
                data-row
                tabIndex={p === on ? 0 : -1}
                aria-pressed={p === on}
                onClick={() => onPick(p.name)}
                className="flex w-full min-w-0 items-baseline gap-2 rounded-sm text-left"
              >
                <span className="truncate font-semibold">{p.name}</span>
                <span className="min-w-0 flex-1 truncate text-ink-2 text-xs">{p.publisher}</span>
              </button>
            </td>
            <td className="@max-2xl:hidden pl-4">
              <div
                className="hatch relative h-2.5 border border-contour"
                style={{ width: `${(p.bytes / most) * 100}%`, minWidth: 3 }}
              >
                <div
                  className="absolute inset-y-0 left-0 bg-contour"
                  style={{ width: `${Math.min(1, (p.listed ?? 0) / Math.max(1, p.bytes)) * 100}%` }}
                />
              </div>
            </td>
            <td className="figure text-right text-ink-2">
              {p.listed ? bytes(p.listed) : p.installed ? "No size" : "Not listed"}
            </td>
            <td className="figure text-right font-semibold">{bytes(p.bytes)}</td>
            {since !== null && (
              <td className={cx("figure pr-5 text-right", (p.change ?? 0) > 0 && "text-contour")}>
                {signed(p.change ?? 0)}
              </td>
            )}
          </tr>
        ))}
      </tbody>
    </table>
  );
}

/** Every folder that was put down to one program, each with its reason. */
function Places({ p, sample }: { p: ProgramRow; sample: boolean }) {
  const hidden = p.listed && p.bytes > p.listed * 1.25 ? p.bytes - p.listed : 0;
  return (
    <aside
      aria-label={`Folders of ${p.name}`}
      className="flex w-[clamp(250px,32%,380px)] shrink-0 flex-col border-line border-l"
    >
      <div className="min-h-0 flex-1 overflow-y-auto p-4">
        <h2 className="font-semibold text-lg">{p.name}</h2>
        <p className="figure text-pretty text-ink-2">
          {bytes(p.bytes)} in {plural(p.places.length, "folder")}.
          {hidden > 0 && (
            <>
              {" "}
              <span className="font-semibold text-ink">{bytes(hidden)} more</span> than Windows shows.
            </>
          )}
        </p>
        <ul className="mt-3 border-line border-t">
          {p.places.map(({ row, evidence, bytes: held, change }) => (
            <li key={row.id} className="border-line border-b">
              <button
                type="button"
                className="block w-full rounded-sm py-2 text-left hover:bg-hover"
                title={`Show ${row.folder}\\${row.name} on the map`}
                onClick={() => void attempt(() => showOnMap(row.id))}
              >
                <span className="flex items-baseline gap-3">
                  <span className="place min-w-0 flex-1 truncate text-base">{row.name}</span>
                  <span className="figure font-semibold">{bytes(held)}</span>
                </span>
                <span className="break-all block text-ink-2 text-xs">{row.folder}</span>
                <span className="figure flex justify-between gap-3 text-ink-2 text-xs">
                  <span title={EVIDENCE[evidence].long}>{EVIDENCE[evidence].short}</span>
                  {change != null && change !== 0 && <span className="text-contour">{signed(change)}</span>}
                </span>
              </button>
            </li>
          ))}
        </ul>
        {p.places.some((x) => x.evidence === "programName" || x.evidence === "publisherName") && (
          <p className="mt-2 text-pretty text-ink-2 text-xs">
            Windows does not record which program made a folder. Those marked likely are matched by name only.
          </p>
        )}
      </div>
      <div className="flex flex-wrap gap-2 px-4 pt-1 pb-3">
        <Button
          disabled={!p.places[0]}
          onClick={() => {
            const first = p.places[0];
            if (first) void attempt(() => showOnMap(first.row.id));
          }}
        >
          <MapTrifold size={15} />
          Show the largest
        </Button>
        {p.installed && (
          <Button look="quiet" disabled={sample} onClick={() => void attempt(() => api.openInstalledApps())}>
            <Package size={15} />
            Uninstall in Windows…
          </Button>
        )}
      </div>
    </aside>
  );
}

function Unmatched({ rows }: { rows: Programs["unmatched"] }) {
  const columns: Column[] = [
    { key: "disk", title: "On disk", width: "76px", right: true, cell: (r) => bytes(r.disk) },
    { key: "changed", title: "Last change", width: "116px", right: true, cell: (r) => ago(r.changed) },
  ];
  return (
    <div className="min-h-0 flex-1">
      <EntryTable
        label="Folders that fit no program"
        total={rows.length}
        rowAt={(i) => rows[i]}
        columns={columns}
        showFolder
        onActivate={(r) => void attempt(() => showOnMap(r.id))}
        empty={<Notice title="Every program folder has an owner">Nothing here is unexplained.</Notice>}
      />
    </div>
  );
}
