// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { Copy, FolderOpen, MapTrifold, Trash } from "@phosphor-icons/react";
import { useQuery } from "@tanstack/react-query";
import { useEffect, useMemo, useRef, useState } from "react";
import { Belongs } from "@/components/Belongs";
import { EntryIcon } from "@/components/EntryTable";
import { Explain } from "@/components/Explain";
import { Button, CheckBox, cx, Dialog, IconButton, Notice, Select } from "@/components/ui";
import { WatchCheck } from "@/features/settings/WatchCheck";
import { PageHead } from "@/features/tools/PageHead";
import { addToBasket, attempt, client, showInExplorer, showOnMap, takeFromBasket } from "@/lib/actions";
import { ago, bytes, date, dateTime, plural, signed } from "@/lib/format";
import { api, type Change, type LiveChange, messageOf, type Snapshot, type WhatChanged } from "@/lib/ipc";
import { useDetails, useWhatChanged } from "@/lib/queries";
import { moveInRows } from "@/lib/rows";
import { useApp } from "@/lib/store";
import { isWindows, SEP } from "@/lib/system";

/** A path cut at the front if it is too long for a sentence. */
function short(path: string): string {
  if (!path) return "loose files";
  const parts = path.split(SEP);
  while (parts.length > 2 && parts.join(SEP).length > 44) parts.shift();
  const end = parts.join(SEP);
  return end === path ? end : `…${SEP}${end}`;
}

/** Growth added up per program; folders without one stand for themselves. */
function growers(d: WhatChanged): [string, number][] {
  const sums = new Map<string, number>();
  for (const { change: c, row, owner } of d.changes) {
    const who = owner?.name ?? row?.ruleTitle ?? short(c.path);
    sums.set(who, (sums.get(who) ?? 0) + c.after - c.before);
  }
  return [...sums].filter(([, n]) => n > 0).sort((a, b) => b[1] - a[1]);
}

/** One plain sentence that answers the question in the title. */
function answer(name: string, d: WhatChanged): string {
  const more = d.now - d.baseline.bytes;
  const then = `on ${date(d.baseline.taken)}, ${ago(d.baseline.taken)}`;
  const where = growers(d)
    .slice(0, 2)
    .map(([who, n]) => `${who} (${signed(n)})`);
  const first =
    Math.abs(more) < 1024 ** 2
      ? `${name} holds about as much as ${then}.`
      : `${name} holds ${bytes(Math.abs(more))} ${more > 0 ? "more" : "less"} than ${then}.`;
  return where.length > 0 ? `${first} Grew most: ${where.join(" and ")}.` : first;
}

/** The answer as plain text, to paste into a message or a ticket. */
function report(name: string, d: WhatChanged): string {
  const folders = d.changes
    .slice(0, 15)
    .map(
      ({ change: c, owner }) =>
        `  ${signed(c.after - c.before)}  ${c.path || "Loose files"}${owner ? ` (${owner.name})` : ""}`,
    );
  const who = growers(d)
    .slice(0, 8)
    .map(([w, n]) => `  ${signed(n)}  ${w}`);
  return [
    answer(name, d),
    "",
    "Growth by program or folder:",
    ...who,
    "",
    "Largest changes:",
    ...folders,
  ].join("\n");
}

export function ChangesPage() {
  const survey = useApp((s) => s.survey);
  const q = useQuery({ queryKey: ["snapshots", survey?.id], queryFn: () => api.snapshots() });
  const roots = useMemo(
    () => [...new Set([...(survey ? [survey.root] : []), ...(q.data ?? []).map((s) => s.root)])],
    [q.data, survey],
  );
  const [wanted, setWanted] = useState<string | null>(null);
  const root = wanted && roots.includes(wanted) ? wanted : roots[0];
  const here = survey !== null && root === survey.root;
  const shots = useMemo(() => {
    const kept = (q.data ?? []).filter((s) => s.root === root);
    // The open survey counts even if no snapshot of it was kept.
    if (here && survey && !kept.some((s) => s.taken === survey.at))
      kept.push({
        id: 0,
        root: survey.root,
        taken: survey.at,
        bytes: survey.disk,
        files: survey.files,
        free: null,
      });
    return kept.sort((a, b) => a.taken - b.taken);
  }, [q.data, root, here, survey]);
  const [pick, setPick] = useState<{ a: number | null; b: number | null }>({ a: null, b: null });
  const [doomed, setDoomed] = useState<Snapshot | null>(null);
  const after = shots.find((s) => s.id === pick.b) ?? shots.at(-1);
  const live = here && after !== undefined && after.taken === survey.at;
  const now = useWhatChanged(live ? pick.a : null);
  const earlier = shots.filter((s) => after && s.taken < after.taken);
  const before =
    earlier.find((s) => s.id === pick.a) ??
    (live ? earlier.find((s) => s.id === now.data?.baseline.id) : undefined) ??
    earlier.at(-1);
  const old = useQuery({
    queryKey: ["compare", before?.id, after?.id],
    enabled: !live && before !== undefined && after !== undefined,
    queryFn: () => api.snapshotCompare(before?.id ?? 0, after?.id ?? 0),
  });
  const again = useClearedAgain();

  const save = async () => {
    const id = await attempt(() => api.snapshotSave());
    if (id === undefined) return;
    useApp.getState().toast("Snapshot saved.");
    await client.invalidateQueries({ queryKey: ["snapshots"] });
  };

  const copy = () =>
    void (
      now.data &&
      survey &&
      navigator.clipboard.writeText(report(survey.name, now.data)).then(
        () => useApp.getState().toast("Summary copied. It contains folder names from this PC."),
        () =>
          useApp
            .getState()
            .toast("The summary could not be copied. Click the window, then try again.", "problem"),
      )
    );

  if (q.isError) return <Notice title="The snapshots could not be read">{messageOf(q.error)}</Notice>;
  const list: LiveChange[] | undefined = live
    ? now.data?.changes
    : old.data?.map((change) => ({ change, row: null, owner: null }));
  const fault = live ? now.error : old.error;
  return (
    <div className="flex h-full min-h-0 flex-col">
      <PageHead
        title="What changed"
        tools={
          <>
            {roots.length > 1 && root && (
              <Select
                label="Place"
                value={root}
                onChange={(r) => {
                  setWanted(r);
                  setPick({ a: null, b: null });
                }}
                options={roots.map((r) => ({ value: r, label: r }))}
              />
            )}
            {live && now.data && (
              <Button onClick={copy}>
                <Copy size={15} />
                Copy summary
              </Button>
            )}
            {after?.id === 0 && survey?.mode !== "sample" && (
              <Button onClick={() => void save()}>Save a snapshot now</Button>
            )}
          </>
        }
      >
        {live && now.data
          ? answer(survey.name, now.data)
          : "Each survey remembers how large the folders were, so the next one can show what grew."}
      </PageHead>
      {shots.length < 2 ? (
        <Notice
          title={shots.length === 0 ? "Nothing to compare yet" : "This is the first survey of this place"}
        >
          {q.isPending ? (
            "Reading…"
          ) : (
            <>
              <p>
                Survey the same drive or folder again in a few days. Roomier then shows here which folders
                grew, what they are and which files are new.
              </p>
              {isWindows && (
                <div className="mt-4 text-ink">
                  <WatchCheck />
                </div>
              )}
            </>
          )}
        </Notice>
      ) : (
        <div className="flex min-h-0 flex-1 flex-col bg-paper">
          <Chart
            shots={shots}
            before={before}
            after={after}
            onPick={(s) => setPick({ a: s === after ? null : s.id, b: after?.id ?? null })}
          />
          <div className="flex shrink-0 flex-wrap items-center gap-2 border-line border-y bg-margin px-5 py-2">
            {before && after && (
              <>
                <span>From</span>
                <Select
                  label="Earlier snapshot"
                  value={before.id}
                  onChange={(a) => setPick({ a, b: after.id })}
                  options={earlier.map((s) => ({ value: s.id, label: dateTime(s.taken) })).reverse()}
                />
                <span>to</span>
                <Select
                  label="Later snapshot"
                  value={after.id}
                  onChange={(b) => setPick({ a: null, b })}
                  options={shots
                    .slice(1)
                    .map((s) => ({
                      value: s.id,
                      label: here && s.taken === survey.at ? "This survey" : dateTime(s.taken),
                    }))
                    .reverse()}
                />
                <span className="figure pl-2 font-semibold">
                  {signed((live && now.data ? now.data.now : after.bytes) - before.bytes)}
                </span>
              </>
            )}
            <span className="flex-1" />
            {before && before.id > 0 && (
              <IconButton
                label={`Delete the snapshot of ${dateTime(before.taken)}`}
                onClick={() => setDoomed(before)}
              >
                <Trash size={15} />
              </IconButton>
            )}
          </div>
          <div className="flex min-h-0 flex-1">
            <div className="@container min-w-0 flex-1 overflow-y-auto">
              {live && again.length > 0 && <Regrown list={again} />}
              {list && <Changes list={list} />}
              {fault && <p className="p-5">{messageOf(fault)}</p>}
            </div>
            {live && before && list && (
              <Why
                ids={[...again, ...list].flatMap((x) => x.row?.id ?? [])}
                first={list.find((c) => c.row)?.row?.id ?? null}
                since={before.taken}
              />
            )}
          </div>
        </div>
      )}
      <Dialog
        open={doomed !== null}
        onClose={() => setDoomed(null)}
        title="Delete this snapshot?"
        width="w-110"
        footer={
          <>
            <span className="flex-1" />
            <Button className="h-8" onClick={() => setDoomed(null)}>
              Cancel
            </Button>
            <Button
              look="primary"
              onClick={async () => {
                if (doomed) await attempt(() => api.snapshotDelete(doomed.id));
                setDoomed(null);
                setPick({ a: null, b: null });
                await client.invalidateQueries({ queryKey: ["snapshots"] });
              }}
            >
              Delete snapshot
            </Button>
          </>
        }
      >
        The record of {root} from {dateTime(doomed?.taken ?? 0)} goes for good. Your files are not touched.
      </Dialog>
    </div>
  );
}

/** Total size over time, as an elevation profile. */
function Chart({
  shots,
  before,
  after,
  onPick,
}: {
  shots: Snapshot[];
  before: Snapshot | undefined;
  after: Snapshot | undefined;
  onPick: (s: Snapshot) => void;
}) {
  const box = useRef<HTMLDivElement>(null);
  const [wide, setWide] = useState(600);
  useEffect(() => {
    const el = box.current;
    if (!el) return;
    const o = new ResizeObserver(() => setWide(el.clientWidth));
    o.observe(el);
    return () => o.disconnect();
  }, []);
  const [w, h] = [1000, 100];
  const t0 = shots[0]?.taken ?? 0;
  const t1 = shots.at(-1)?.taken ?? 1;
  const top = Math.max(...shots.map((s) => s.bytes)) * 1.1 || 1;
  const x = (s: Snapshot) => ((s.taken - t0) / Math.max(1, t1 - t0)) * w;
  const y = (s: Snapshot) => h - (s.bytes / top) * h;
  // Points closer than a finger or pointer can tell apart share one button.
  // The lists below reach every one of them.
  const room: Snapshot[] = [];
  for (const s of [after, before, ...shots])
    if (s && room.every((r) => Math.abs(x(r) - x(s)) * (wide / w) >= 26)) room.push(s);
  const line = shots.map((s, i) => `${i ? "L" : "M"}${x(s)} ${y(s)}`).join("");
  return (
    <figure className="shrink-0 px-7 pt-5 pb-3">
      <div ref={box} className="relative h-32">
        <svg
          viewBox={`0 0 ${w} ${h}`}
          preserveAspectRatio="none"
          className="absolute inset-0 size-full overflow-visible"
          aria-hidden="true"
        >
          {[0, 0.5, 1].map((g) => (
            <path
              key={g}
              d={`M0 ${g * h}H${w}`}
              stroke={g === 1 ? "var(--ink)" : "var(--line)"}
              vectorEffect="non-scaling-stroke"
            />
          ))}
          <path d={`${line}L${w} ${h}L0 ${h}Z`} fill="var(--contour)" opacity="0.14" />
          <path
            d={line}
            fill="none"
            stroke="var(--contour)"
            strokeWidth="2"
            vectorEffect="non-scaling-stroke"
          />
        </svg>
        {shots.map((s) => {
          const on = s === before || s === after;
          const style = { left: `${(x(s) / w) * 100}%`, top: `${(y(s) / h) * 100}%` };
          const dot = (
            <span
              className={cx(
                "rounded-full border-2",
                on ? "size-3 border-mark bg-mark" : "size-2.5 border-contour bg-paper",
              )}
            />
          );
          const place =
            "absolute grid size-6 -translate-x-1/2 -translate-y-1/2 place-items-center rounded-full";
          if (!room.includes(s))
            return (
              <span key={s.id} aria-hidden="true" className={cx(place, "pointer-events-none")} style={style}>
                {dot}
              </span>
            );
          return (
            <button
              key={s.id}
              type="button"
              aria-label={`Compare with ${dateTime(s.taken)}, ${bytes(s.bytes)}`}
              title={`${dateTime(s.taken)}\n${bytes(s.bytes)}, ${plural(s.files, "file")}`}
              onClick={() => onPick(s)}
              className={place}
              style={style}
            >
              {dot}
            </button>
          );
        })}
        <span className="figure absolute top-0 right-0 -translate-y-full text-ink-2 text-xs">
          {bytes(top)}
        </span>
      </div>
      <figcaption className="figure flex justify-between pt-2 text-ink-2 text-xs">
        <span>{date(t0)}</span>
        <span>{date(t1)}</span>
      </figcaption>
    </figure>
  );
}

function useClearedAgain() {
  const { survey, stamp } = useApp();
  const q = useQuery({
    queryKey: ["again", survey?.id, stamp],
    enabled: survey !== null,
    placeholderData: (old, last) => (last?.queryKey[1] === survey?.id ? old : undefined),
    queryFn: () => api.clearedAgain(),
  });
  return q.data ?? [];
}

type Again = ReturnType<typeof useClearedAgain>[number];

/** Caches this person cleared before that have been made again. */
function Regrown({ list }: { list: Again[] }) {
  const selected = useApp((s) => s.selected);
  const open = list.filter((a) => !a.row.inBasket);
  return (
    <section aria-labelledby="regrown" className="border-line border-b pt-3 pb-3">
      <div className="flex items-center gap-4 px-5 pb-1.5">
        <h2 id="regrown" className="min-w-0 flex-1 font-semibold text-base">
          You cleared these before, and they grew back
        </h2>
        <Button disabled={open.length === 0} onClick={() => void addToBasket(open.map((a) => a.row.id))}>
          Add to the basket again
          {open.length > 0 && (
            <span className="figure text-ink-2">{bytes(open.reduce((n, a) => n + a.row.disk, 0))}</span>
          )}
        </Button>
      </div>
      <ul className="max-h-36 overflow-y-auto">
        {list.map(({ row, times, last }) => (
          <li
            key={row.id}
            className={cx(
              "flex min-h-7 items-center gap-3 pr-5 pl-5",
              row.id === selected ? "bg-mark-wash" : "hover:bg-hover",
            )}
          >
            <CheckBox
              label={`Put ${row.name} from ${row.folder} in the basket`}
              checked={row.inBasket}
              onChange={() => void (row.inBasket ? takeFromBasket([row.id]) : addToBasket([row.id]))}
            />
            <button
              type="button"
              className="flex min-w-0 flex-1 items-center gap-2 text-left"
              onClick={() => useApp.getState().select(row.id)}
            >
              <EntryIcon row={row} />
              <span className="place shrink-0 text-base">{row.name}</span>
              <span className="truncate text-ink-2 text-xs">{row.folder}</span>
            </button>
            <span className="shrink-0 text-ink-2 text-xs">
              Cleared {times === 1 ? "once" : times === 2 ? "twice" : `${times} times`}, last {ago(last)}
            </span>
            <span className="figure w-18 shrink-0 text-right font-semibold">{bytes(row.disk)}</span>
          </li>
        ))}
      </ul>
    </section>
  );
}

function Changes({ list }: { list: LiveChange[] }) {
  const selected = useApp((s) => s.selected);
  if (list.length === 0)
    return <p className="p-5 text-ink-2">No large folder changed size between these two.</p>;
  const live = list.filter((c) => c.row);
  const marked = live.some((c) => c.row?.id === selected);
  const most = Math.max(...list.map(({ change: c }) => Math.abs(c.after - c.before)));
  return (
    <table className="w-full table-fixed border-collapse">
      <thead className="sticky top-0 z-10 bg-paper text-left text-ink-2 text-xs">
        <tr className="h-7 border-line border-b">
          <th className="w-12">
            <span className="sr-only">In the basket</span>
          </th>
          <th className="font-normal">Folder</th>
          <th className="@max-2xl:hidden w-[22%] pl-2 font-normal">Program</th>
          <th className="w-[20%] font-normal">Shrank or grew</th>
          <th className="w-21 text-right font-normal">Change</th>
          <th className="w-21 text-right font-normal">Before</th>
          <th className="w-24 pr-5 text-right font-normal">After</th>
        </tr>
      </thead>
      <tbody
        onKeyDown={(e) =>
          moveInRows(e, (i) => {
            const r = live[i]?.row;
            if (r && r.safety !== "keep") void (r.inBasket ? takeFromBasket([r.id]) : addToBasket([r.id]));
          })
        }
      >
        {list.map(({ change: c, row, owner }) => (
          <ChangeRow
            key={c.path + c.loose}
            c={c}
            row={row}
            owner={owner?.name ?? ""}
            tab={row != null && (row.id === selected || (!marked && row.id === live[0]?.row?.id))}
            most={most}
            on={row != null && row.id === selected}
          />
        ))}
      </tbody>
    </table>
  );
}

function ChangeRow({
  c,
  row,
  owner,
  most,
  on,
  tab,
}: {
  c: Change;
  row: LiveChange["row"];
  owner: string;
  most: number;
  on: boolean;
  tab: boolean;
}) {
  const d = c.after - c.before;
  const name = c.path.split(SEP).at(-1) || "Everything";
  const folder = c.path.slice(0, -name.length - 1);
  const label = (
    <>
      <span className="place shrink-0 text-base">{name}</span>
      {owner && <span className="@2xl:hidden truncate text-ink-2 text-xs">{owner}</span>}
      <span className={cx("truncate text-ink-2 text-xs", owner && "@max-2xl:hidden")}>
        {c.loose ? `Loose files and small folders${folder ? ` in ${folder}` : ""}` : folder}
      </span>
    </>
  );
  return (
    <tr className={cx("h-7", on ? "bg-mark-wash" : "hover:bg-hover")} title={c.path}>
      <td className="pl-5">
        {row && (
          <CheckBox
            label={`Put ${name} in the basket`}
            tabIndex={-1}
            checked={row.inBasket}
            disabled={row.safety === "keep"}
            onChange={() => void (row.inBasket ? takeFromBasket([row.id]) : addToBasket([row.id]))}
          />
        )}
      </td>
      <td className="pl-1">
        {row ? (
          <button
            type="button"
            data-row
            tabIndex={tab ? 0 : -1}
            aria-pressed={on}
            className="flex w-full min-w-0 items-baseline gap-2 rounded-sm text-left"
            onClick={() => useApp.getState().select(row.id)}
            onDoubleClick={() => useApp.getState().open(row.id)}
          >
            {label}
          </button>
        ) : (
          <span className="flex min-w-0 items-baseline gap-2">{label}</span>
        )}
      </td>
      <td className="@max-2xl:hidden truncate pl-2 text-ink-2" title={owner}>
        {owner}
      </td>
      <td>
        <div className="relative mx-2 h-3.5">
          <div className="absolute inset-y-0 left-1/2 w-px bg-line-2" />
          <div
            className={cx(
              "absolute inset-y-0.5",
              d > 0 ? "left-1/2 bg-contour" : "right-1/2 border border-contour",
            )}
            style={{ width: `${(Math.abs(d) / most) * 50}%`, minWidth: 2 }}
          />
        </div>
      </td>
      <td className="figure text-right font-semibold">{signed(d)}</td>
      <td className="figure text-right">{c.isNew ? "None" : bytes(c.before)}</td>
      <td className="figure pr-5 text-right">{c.isGone ? "None" : bytes(c.after)}</td>
    </tr>
  );
}

/** What the marked folder is and which files made it grow. */
function Why({ ids, first, since }: { ids: number[]; first: number | null; since: number }) {
  const { selected, survey, stamp } = useApp();
  // A selection made on the map may be of no interest here.
  const id = selected !== null && ids.includes(selected) ? selected : first;
  const d = useDetails(id).data;
  const files = useQuery({
    queryKey: ["since", survey?.id, id, since, stamp],
    enabled: id !== null,
    queryFn: () => api.writtenSince(id ?? 0, since),
  });
  if (id === null || !d || d.row.id !== id)
    return <aside className="w-[clamp(240px,28%,320px)] shrink-0 border-line border-l" />;
  const { row } = d;
  return (
    <aside
      aria-label="Why it changed"
      className="flex w-[clamp(240px,28%,320px)] shrink-0 flex-col border-line border-l"
    >
      <div className="min-h-0 flex-1 overflow-y-auto p-4">
        <h2 className="break-all">
          <span className="place text-base">{row.name}</span>
          <span className="block text-ink-2 text-xs">{row.folder}</span>
        </h2>
        {d.owner && <Belongs owner={d.owner} className="mt-2 text-pretty" />}
        {row.kind === "folder" && (
          <>
            <h3 className="mt-3 text-ink-2 text-xs">Largest files written since {date(since)}</h3>
            {files.data?.length === 0 && (
              <p className="mt-0.5">None. What came in has older dates, or something was only removed.</p>
            )}
            <ul className="-mx-1.5">
              {files.data?.map((f) => (
                <li key={f.id}>
                  <button
                    type="button"
                    className="flex w-full items-center gap-2 rounded-sm px-1.5 py-0.5 text-left min-h-6 hover:bg-hover"
                    title={`${f.folder}${SEP}${f.name}\nWritten ${dateTime(f.changed)}`}
                    onClick={() => void attempt(() => showOnMap(f.id))}
                  >
                    <EntryIcon row={f} />
                    <span className="min-w-0 flex-1 truncate">{f.name}</span>
                    <span className="figure text-ink-2">{bytes(f.disk)}</span>
                  </button>
                </li>
              ))}
            </ul>
          </>
        )}
        {d.rule ? (
          <div className="mt-3 border-line border-t pt-3">
            <Explain rule={d.rule} />
          </div>
        ) : (
          d.blocked && <p className="mt-3 border-line border-t pt-3 text-pretty">{d.blocked}</p>
        )}
      </div>
      <div className="flex flex-wrap gap-2 px-4 pt-1 pb-3">
        <Button onClick={() => void attempt(() => showOnMap(row.id))}>
          <MapTrifold size={15} />
          Show on the map
        </Button>
        <Button look="quiet" disabled={survey?.mode === "sample"} onClick={() => void showInExplorer(row.id)}>
          <FolderOpen size={15} />
          Open
        </Button>
      </div>
    </aside>
  );
}
