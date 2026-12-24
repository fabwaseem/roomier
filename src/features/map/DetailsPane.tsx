// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { FolderOpen, Minus, Plus } from "@phosphor-icons/react";
import { Belongs } from "@/components/Belongs";
import { EntryIcon } from "@/components/EntryTable";
import { Explain } from "@/components/Explain";
import { Button, Tip } from "@/components/ui";
import { addToBasket, attempt, showInExplorer, showOnMap, takeFromBasket } from "@/lib/actions";
import { ago, bytes, date, plural, signed } from "@/lib/format";
import { useDetails, useWhatChanged } from "@/lib/queries";
import { useApp } from "@/lib/store";
import { FILES } from "@/lib/system";
import { CATEGORY_NAMES } from "./cells";

/** Everything known about the selected entry, or the open folder. */
export function DetailsPane() {
  const node = useApp((s) => s.node);
  const selected = useApp((s) => s.selected);
  const sample = useApp((s) => s.survey?.mode === "sample");
  const q = useDetails(selected ?? node);
  const changed = useWhatChanged().data;
  const d = q.data;
  if (!d) return <div className="h-60 shrink-0 border-line border-t" />;
  const { row } = d;
  const delta = changed?.deltas.find((x) => x.id === row.id)?.bytes;
  const facts: string[] = [];
  if (row.kind === "folder") facts.push(plural(row.files, "file"));
  else if (row.kind === "file") facts.push(CATEGORY_NAMES[row.category]);
  if (row.size !== row.disk && row.kind !== "link") facts.push(`${bytes(row.size)} file size`);
  return (
    <section aria-label="Details" className="flex h-66 shrink-0 flex-col border-line border-t bg-margin">
      <div className="min-h-0 flex-1 overflow-y-auto px-3 pt-2.5 pb-2">
        <div className="flex items-start gap-2">
          <span className="pt-0.5">
            <EntryIcon row={row} />
          </span>
          <div className="min-w-0 flex-1">
            <h2
              className={
                row.kind === "folder"
                  ? "place truncate font-medium text-lg"
                  : "truncate font-semibold text-base"
              }
            >
              {row.name}
            </h2>
            <p className="selectable break-all text-ink-2 text-xs">{d.path}</p>
          </div>
          <div className="text-right">
            <div className="figure font-semibold text-lg">{bytes(row.disk)}</div>
            <div className="text-ink-2 text-xs">on disk</div>
          </div>
        </div>
        <p className="figure mt-1.5 text-ink-2 text-xs">
          {facts.join(", ")}
          {facts.length > 0 && ". "}
          {row.changed > 0 && `Last changed ${date(row.changed)}, ${ago(row.changed)}.`}
        </p>
        {delta !== undefined && changed && (
          <p className="figure mt-1">
            <span className="font-semibold text-contour">{signed(delta)}</span> since the survey of{" "}
            {date(changed.baseline.taken)}.
          </p>
        )}
        {d.owner && row.kind !== "link" && <Belongs owner={d.owner} className="mt-1 text-pretty" />}
        {row.onlineOnly && <p className="mt-1.5">Stored online only. It takes no space on this PC.</p>}
        {row.shared && (
          <p className="mt-1.5">
            This file has more than one name. Its space is counted once and comes back only when the last name
            is gone.
          </p>
        )}
        {row.denied && <p className="mt-1.5">Your account may not look inside, so its size is not known.</p>}
        {d.rule && (
          <div className="mt-2.5 border-line border-t pt-2.5">
            <Explain rule={d.rule} />
          </div>
        )}
        {!d.rule && d.largest.length > 0 && (
          <div className="mt-2.5 border-line border-t pt-2">
            <h3 className="text-ink-2 text-xs">Largest files inside</h3>
            <ul className="-mx-1.5">
              {d.largest.map((c) => (
                <li key={c.id}>
                  <button
                    type="button"
                    className="flex w-full items-center gap-2 rounded-sm px-1.5 py-0.5 text-left min-h-6 hover:bg-hover"
                    onClick={() => void attempt(() => showOnMap(c.id))}
                    title={c.folder}
                  >
                    <EntryIcon row={c} />
                    <span className="min-w-0 flex-1 truncate">{c.name}</span>
                    <span className="figure text-ink-2">{bytes(c.disk)}</span>
                  </button>
                </li>
              ))}
            </ul>
          </div>
        )}
        {d.blocked && !d.rule && <p className="mt-2 text-pretty">{d.blocked}</p>}
      </div>
      <div className="flex gap-2 px-3 pt-1 pb-2.5">
        {row.inBasket ? (
          <Button onClick={() => void takeFromBasket([row.id])}>
            <Minus size={14} />
            Take out of basket
          </Button>
        ) : (
          <Tip
            text={d.blocked ?? "Collect it for review. Nothing is removed yet."}
            keys={d.blocked ? undefined : "Space"}
            side="top"
          >
            <span>
              <Button disabled={d.blocked !== null} onClick={() => void addToBasket([row.id])}>
                <Plus size={14} />
                Add to basket
              </Button>
            </span>
          </Tip>
        )}
        <Button look="quiet" disabled={sample} onClick={() => void showInExplorer(row.id)}>
          <FolderOpen size={15} />
          Show in {FILES}
        </Button>
      </div>
    </section>
  );
}
