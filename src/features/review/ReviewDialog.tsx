// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { useQuery } from "@tanstack/react-query";
import { useEffect, useState } from "react";
import { Button, cx, Dialog, LabelledCheck, Meter } from "@/components/ui";
import { attempt, client, refreshSurvey, takeFromBasket, undo } from "@/lib/actions";
import { bytes, count, plural } from "@/lib/format";
import {
  api,
  channel,
  messageOf,
  type RemoveHow,
  type RemoveProgress,
  type RemoveResult,
  type Review,
  type ReviewItem,
} from "@/lib/ipc";
import { useAppInfo } from "@/lib/queries";
import { useApp } from "@/lib/store";
import { BIN } from "@/lib/system";

/** Every removal passes through here: the full list, its total, then the choice. */
export function ReviewDialog() {
  const open = useApp((s) => s.review);
  const survey = useApp((s) => s.survey);
  if (!survey) return null;
  return <Body key={`${survey.id}-${open}`} open={open} id={survey.id} />;
}

function Body({ open, id }: { open: boolean; id: number }) {
  const stamp = useApp((s) => s.stamp);
  const offer = useAppInfo().data?.settings.offerPermanent ?? false;
  const [how, setHow] = useState<RemoveHow>("recycleBin");
  const [sure, setSure] = useState(false);
  const [progress, setProgress] = useState<RemoveProgress | null>(null);
  const [stopping, setStopping] = useState(false);
  const q = useQuery({
    queryKey: ["review", id, stamp],
    enabled: open && progress === null,
    gcTime: 0,
    queryFn: () => api.basketReview(),
  });
  const r = q.data;
  const noBin = r !== undefined && !r.sample && r.binRoom === null;
  useEffect(() => {
    if (noBin) setHow("permanent");
  }, [noBin]);

  const close = () => useApp.setState({ review: false });
  const permanent = how === "permanent";
  const tooBig = r !== undefined && !permanent && r.binCapacity !== null && r.freed > r.binCapacity;

  const run = async (review: Review) => {
    setProgress({ done: 0, total: review.items.length, current: "" });
    const out = await attempt(() => api.basketEmpty(review.token, how, channel(setProgress)));
    await refreshSurvey();
    void client.invalidateQueries({ queryKey: ["log"] });
    void client.invalidateQueries({ queryKey: ["volumes"] });
    setProgress(null);
    if (out) useApp.setState({ review: false, result: out });
  };

  if (progress)
    return (
      <Dialog
        open={open}
        onClose={close}
        locked
        title={permanent ? "Deleting" : `Moving to the ${BIN}`}
        width="w-130"
      >
        <Meter label="Removal" value={progress.total ? progress.done / progress.total : 0} />
        <p className="figure mt-2">
          {count(progress.done)} of {plural(progress.total, "item")}
        </p>
        <p className="truncate text-ink-2" title={progress.current}>
          {progress.current || "Checking each item once more"}
        </p>
        <Button
          className="mt-3"
          disabled={stopping}
          onClick={() => {
            setStopping(true);
            void attempt(() => api.stopRemoval());
          }}
        >
          {stopping ? "Stopping…" : "Stop"}
        </Button>
      </Dialog>
    );

  const empty = r?.items.length === 0;
  const left = r ? r.items.length - r.ready : 0;
  return (
    <Dialog
      open={open}
      onClose={close}
      width="w-190"
      title="Review before removing"
      description={
        r && !empty
          ? `${plural(r.ready, "item")}, ${plural(r.files, "file")}, ${bytes(r.freed)}.${left > 0 ? ` ${plural(left, "item")} will be left alone.` : ""}`
          : undefined
      }
      footer={
        r &&
        !empty && (
          <>
            <p className="min-w-0 flex-1 text-ink-2 text-pretty">
              {r.sample
                ? "This is the sample survey, so nothing here can be removed."
                : permanent
                  ? "Deleted files cannot be brought back by Roomier."
                  : `You can undo this. The space comes free when you empty the ${BIN}.`}
            </p>
            <Button className="h-8" onClick={close}>
              Cancel
            </Button>
            <Button
              look="mark"
              disabled={r.sample || r.ready === 0 || tooBig || (permanent && !sure)}
              onClick={() => void run(r)}
            >
              {permanent
                ? `Delete ${plural(r.ready, "item")} for good`
                : `Move ${plural(r.ready, "item")} to the ${BIN}`}
            </Button>
          </>
        )
      }
    >
      {q.isPending || (q.isFetching && !r) ? (
        <p className="py-6 text-ink-2" aria-live="polite">
          Comparing every file with the survey…
        </p>
      ) : q.isError ? (
        <div className="py-2">
          <p>{messageOf(q.error)}</p>
          <Button className="mt-3" onClick={() => void q.refetch()}>
            Try again
          </Button>
        </div>
      ) : empty ? (
        <p className="py-2 text-ink-2">
          The basket is empty. Tick files or folders in any list, or press Space on the map.
        </p>
      ) : (
        r && (
          <>
            <ul className="divide-y divide-line border-line border-y" aria-label="Items in the basket">
              {r.items.map((i) => (
                <Item key={i.id} i={i} />
              ))}
            </ul>
            {!r.sample && (
              <div className="mt-4 grid gap-3">
                {tooBig && (
                  <p>
                    These items are larger than your {BIN}, which holds {bytes(r.binCapacity ?? 0)}. Take some
                    out, or make the bin larger in its Windows properties.
                  </p>
                )}
                {!tooBig && !permanent && r.binRoom !== null && r.freed > r.binRoom && (
                  <p>
                    The {BIN} has {bytes(r.binRoom)} of room left. Windows will drop the oldest things in it
                    to make space for these.
                  </p>
                )}
                {noBin ? (
                  <p>This drive has no {BIN}, or it is turned off. The items can only be deleted for good.</p>
                ) : (
                  offer && (
                    <LabelledCheck
                      text={`Delete for good instead of using the ${BIN}`}
                      hint="Frees the space at once, with no undo."
                      checked={permanent}
                      onChange={(v) => {
                        setHow(v ? "permanent" : "recycleBin");
                        setSure(false);
                      }}
                    />
                  )
                )}
                {permanent && (
                  <LabelledCheck
                    text={`I understand that ${plural(r.files, "file")}, ${bytes(r.freed)}, will be gone for good`}
                    checked={sure}
                    onChange={setSure}
                  />
                )}
              </div>
            )}
          </>
        )
      )}
    </Dialog>
  );
}

function Item({ i }: { i: ReviewItem }) {
  const bad = i.problems.length > 0;
  return (
    <li className="flex items-start gap-3 py-2">
      <div className="min-w-0 flex-1">
        <div className={cx("truncate", i.isFolder && "place text-base", bad && "text-ink-2")}>{i.name}</div>
        <div className="selectable break-all text-ink-2 text-xs">{i.path}</div>
        {bad && (
          <div className="mt-1 border-contour border-l-2 pl-2.5">
            <p className="font-semibold">Will be left alone</p>
            {i.problems.slice(0, 3).map((p) => (
              <p key={p.path + p.what} className="text-ink-2">
                <span className="first-letter:uppercase inline-block">{p.what}.</span>{" "}
                {p.path !== i.path && <span className="break-all text-xs">{p.path}</span>}
              </p>
            ))}
            {i.problems.length > 3 && <p className="text-ink-2">And {count(i.problems.length - 3)} more.</p>}
          </div>
        )}
        {!bad &&
          i.notes.map((n) => (
            <p key={n} className="mt-0.5 text-contour text-pretty">
              {n}
            </p>
          ))}
      </div>
      <div className="figure shrink-0 pt-0.5 text-right">
        <div className="font-semibold">{bytes(i.disk)}</div>
        {i.isFolder && <div className="text-ink-2 text-xs">{plural(i.files, "file")}</div>}
      </div>
      <Button look="quiet" onClick={() => void takeFromBasket([i.id])} aria-label={`Take out ${i.name}`}>
        Take out
      </Button>
    </li>
  );
}

export function ResultDialog() {
  const r = useApp((s) => s.result);
  const [undoing, setUndoing] = useState(false);
  // Keep the text while the dialog fades out.
  const [last, setLast] = useState<RemoveResult | null>(null);
  if (r && r !== last) setLast(r);
  const shown = r ?? last;
  if (!shown) return null;
  const close = () => useApp.setState({ result: null });
  const title =
    shown.removed === 0
      ? "Nothing was removed"
      : shown.permanent
        ? `${plural(shown.removed, "item")} deleted`
        : `${plural(shown.removed, "item")} moved to the ${BIN}`;
  return (
    <Dialog
      open={r !== null}
      onClose={close}
      title={title}
      width="w-130"
      footer={
        <>
          <span className="flex-1" />
          {!shown.permanent && shown.removed > 0 && (
            <Button
              className="h-8"
              busy={undoing}
              onClick={async () => {
                setUndoing(true);
                const log = await attempt(() => api.removalLog());
                if (log)
                  await undo(
                    log.filter((l) => l.batch === shown.batch && l.state === "recycled").map((l) => l.id),
                  );
                setUndoing(false);
                close();
              }}
            >
              {undoing ? "Putting back…" : "Undo"}
            </Button>
          )}
          <Button look="primary" onClick={close}>
            Done
          </Button>
        </>
      }
    >
      {shown.removed > 0 && (
        <p className="text-pretty">
          {shown.permanent
            ? `${bytes(shown.freed)} is free now.`
            : `${bytes(shown.freed)} comes free when you empty the ${BIN}. Until then you can undo this here or in the removal log.`}
        </p>
      )}
      {shown.kept.length > 0 && (
        <div className="mt-3">
          <h3 className="font-semibold">{plural(shown.kept.length, "item")} left in place</h3>
          <ul className="mt-1 divide-y divide-line border-line border-y">
            {shown.kept.map((k) => (
              <li key={k.path} className="py-2">
                <div className="selectable break-all">{k.path}</div>
                <div className="text-ink-2 text-xs">
                  {k.partly && "Partly removed. "}
                  <span className="inline-block first-letter:uppercase">
                    {k.problems[0]?.what ?? "It could not be removed"}.
                  </span>
                </div>
              </li>
            ))}
          </ul>
        </div>
      )}
    </Dialog>
  );
}
