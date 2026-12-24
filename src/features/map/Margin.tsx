// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { useQuery } from "@tanstack/react-query";
import { cx, Tip } from "@/components/ui";
import { bytes, date, dateTime, duration, plural, signed } from "@/lib/format";
import { api, type SurveyInfo } from "@/lib/ipc";
import { useDetails, useWhatChanged } from "@/lib/queries";
import { useApp, useView } from "@/lib/store";
import { CATEGORY_NAMES, scaleSquare } from "./cells";

/** The margin of the sheet: legend, scale and survey line. */
export function Margin({ survey, area }: { survey: SurveyInfo; area: number }) {
  const { node, stamp, dim } = useApp();
  const { onDisk, kind } = useView();
  const legend = useQuery({
    queryKey: ["legend", survey.id, node, onDisk, stamp],
    queryFn: () => api.legend(node, onDisk),
    placeholderData: (old) => old,
  });
  const changed = useWhatChanged().data;
  const more = changed ? changed.now - changed.baseline.bytes : 0;
  const here = useDetails(node).data?.row;
  const total = here ? (onDisk ? here.disk : here.size) : 0;
  const scale = scaleSquare(area > 0 ? total / area : 0, 30);
  const how = {
    folders: "folder by folder",
    fileTable: "from the file table",
    sample: "invented for this sample",
  }[survey.mode];

  return (
    <div className="@container shrink-0 border-line border-t bg-paper px-3.5 py-2">
      <section aria-label="Legend">
        <ul className="flex flex-wrap gap-y-0.5">
          {legend.data?.map((e) => (
            <li key={e.category}>
              <button
                type="button"
                aria-pressed={dim === e.category}
                title={bytes(e.bytes)}
                onClick={() => useApp.setState({ dim: dim === e.category ? null : e.category })}
                className={cx(
                  "flex h-6 items-center gap-1.5 rounded-sm px-1.5 text-xs transition-colors duration-100 hover:bg-hover",
                  dim === e.category && "bg-hover shadow-[inset_0_0_0_1px_var(--line-2)]",
                  dim !== null && dim !== e.category && "text-ink-2",
                )}
              >
                <span
                  className="h-3 w-4.5 border border-line-2"
                  style={{ background: `var(--t-${e.category})` }}
                />
                {CATEGORY_NAMES[e.category]}
                <span className="figure @max-2xl:hidden text-ink-2">{bytes(e.bytes)}</span>
              </button>
            </li>
          ))}
          {legend.data?.length === 0 && <li className="text-ink-2">No files here</li>}
        </ul>
      </section>
      <div className="mt-1.5 flex items-center gap-5 px-1.5">
        <Tip
          side="top"
          text={
            kind === "map"
              ? "A file this large covers about this much of the map as it is drawn now."
              : "One full turn stands for the whole folder in the middle."
          }
        >
          <section aria-label="Scale" className="flex min-h-8 shrink-0 items-center gap-2.5 pr-1">
            {kind === "map" && scale ? (
              <>
                <span className="border-2 border-ink" style={{ width: scale.side, height: scale.side }} />
                <span className="figure">
                  <span className="block text-ink-2 text-xs">Scale, about</span>
                  <span className="font-semibold">{bytes(scale.bytes)}</span>
                </span>
              </>
            ) : kind !== "map" && total > 0 ? (
              <>
                <span className="size-7 rounded-full border-2 border-ink" />
                <span className="figure">
                  <span className="block text-ink-2 text-xs">Full circle</span>
                  <span className="font-semibold">{bytes(total)}</span>
                </span>
              </>
            ) : null}
          </section>
        </Tip>
        <section aria-label="Survey" className="figure min-w-0 flex-1 border-line border-l pl-5">
          <div className="truncate font-semibold">
            {survey.mode === "sample" ? "Sample survey, not a real drive" : `Surveyed ${dateTime(survey.at)}`}
          </div>
          <div className="flex gap-1.5 text-ink-2">
            <span className="truncate">
              {plural(survey.files, "file")}
              <span className="@max-2xl:hidden">
                {" "}
                {how}
                {survey.mode !== "sample" && `, ${duration(survey.tookMs)}`}
              </span>
              .
            </span>
            {survey.unreadableTotal > 0 ? (
              <button
                type="button"
                onClick={() => useApp.setState({ unread: true })}
                className="shrink-0 rounded-sm text-contour underline underline-offset-2 hover:text-ink"
              >
                {plural(survey.unreadableTotal, "folder")} could not be opened
              </button>
            ) : (
              <span className={cx("shrink-0", changed ? "@max-2xl:hidden" : "@max-md:hidden")}>
                {survey.mode === "sample" ? "Nothing here exists on your PC." : "Every folder was opened."}
              </span>
            )}
          </div>
        </section>
        {changed && (
          <button
            type="button"
            onClick={() => useApp.getState().go("changes")}
            className="figure min-h-8 shrink-0 rounded-sm border-line border-l px-3 text-left hover:bg-hover"
          >
            <span className="block text-ink-2 text-xs">Since {date(changed.baseline.taken)}</span>
            <span className="font-semibold text-contour underline underline-offset-2">
              {Math.abs(more) < 1024 ** 2 ? "About the same" : signed(more)}
            </span>
          </button>
        )}
      </div>
    </div>
  );
}
