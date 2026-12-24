// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { FolderOpen, HardDrive } from "@phosphor-icons/react";
import { useQuery } from "@tanstack/react-query";
import { useState } from "react";
import { Button, LabelledCheck, Notice } from "@/components/ui";
import { WatchCheck } from "@/features/settings/WatchCheck";
import { chooseAndSurvey, survey } from "@/lib/actions";
import { ago, bytes, percent } from "@/lib/format";
import { api, messageOf, type VolumeInfo } from "@/lib/ipc";
import { useAppInfo } from "@/lib/queries";
import { isWindows } from "@/lib/system";

const GB = 1024 ** 3;

/** The index sheet: which drive or folder to survey. */
export function StartPage() {
  const drives = useQuery({ queryKey: ["volumes"], queryFn: () => api.listVolumes(), staleTime: 0 });
  const info = useAppInfo().data;
  const [direct, setDirect] = useState(false);

  if (drives.isError)
    return (
      <Notice
        title="Your drives could not be listed"
        actions={
          <>
            <Button look="primary" onClick={() => void drives.refetch()}>
              Try again
            </Button>
            <Button className="h-8" onClick={() => void chooseAndSurvey()}>
              Choose a folder
            </Button>
          </>
        }
      >
        {messageOf(drives.error)}
      </Notice>
    );

  const start = (v: VolumeInfo, then: "map" | "changes") =>
    void survey(v.root, direct && v.fileSystem === "NTFS" ? "fileTable" : "folders", then);
  return (
    <div className="h-full overflow-y-auto bg-paper">
      <div className="mx-auto max-w-190 px-8 pt-[7vh] pb-12">
        <h1 className="font-semibold text-xl">Which place should Roomier map?</h1>
        <p className="mt-1 max-w-130 text-ink-2 text-pretty">
          A survey only reads names and sizes. Nothing is changed, and nothing is removed until you have
          reviewed a list yourself.
        </p>

        <ul
          className="mt-6 divide-y divide-line border-ink border-y-2"
          aria-label="Drives"
          aria-busy={drives.isPending}
        >
          {drives.isPending && <li className="py-6 text-ink-2">Looking for drives…</li>}
          {drives.data?.map((v) => (
            <Drive key={v.root} v={v} onStart={(then) => start(v, then)} />
          ))}
        </ul>

        <div className="mt-4 flex items-start justify-between gap-6">
          {isWindows ? (
            <LabelledCheck
              text="Read the file table directly on NTFS drives"
              hint="Can be faster on very full drives. Windows asks for administrator permission each time."
              checked={direct}
              onChange={setDirect}
            />
          ) : (
            <p className="text-ink-2 text-pretty">
              A survey stays on one drive. Other drives mounted inside it are shown but not counted.
            </p>
          )}
          <Button className="h-8" onClick={() => void chooseAndSurvey()}>
            <FolderOpen size={16} />
            Choose a folder…
          </Button>
        </div>

        {isWindows && (
          <div className="mt-4 border-line border-t pt-4">
            <WatchCheck />
          </div>
        )}

        <div className="mt-8 grid grid-cols-2 gap-10">
          <section>
            <h2 className="font-semibold text-base">Surveyed before</h2>
            {info && info.recent.length > 0 ? (
              <ul className="mt-1.5 -ml-2">
                {info.recent.map((p) => (
                  <li key={p}>
                    <Button
                      look="quiet"
                      className="max-w-full justify-start"
                      onClick={() => void survey(p, "folders")}
                      title={p}
                    >
                      <span className="truncate [direction:rtl]">
                        <bdi>{p}</bdi>
                      </span>
                    </Button>
                  </li>
                ))}
              </ul>
            ) : (
              <p className="mt-1.5 text-ink-2">Places you survey are listed here.</p>
            )}
          </section>
          <section>
            <h2 className="font-semibold text-base">Just looking?</h2>
            <p className="mt-1.5 text-ink-2 text-pretty">
              Open an invented drive with games, films, photos and code. None of it exists on your computer.
            </p>
            <Button className="mt-2.5" onClick={() => void survey("S:\\", "sample")}>
              Open the sample survey
            </Button>
          </section>
        </div>
      </div>
    </div>
  );
}

function Drive({ v, onStart }: { v: VolumeInfo; onStart: (then: "map" | "changes") => void }) {
  const used = v.total - v.free;
  const lost = v.freeThen ? v.freeThen - v.free : null;
  const what = v.network ? "Network drive" : v.removable ? "Removable drive" : v.label || "Local disk";
  return (
    <li className="grid grid-cols-[minmax(150px,1fr)_minmax(180px,2fr)_132px] items-center gap-6 py-3.5">
      <div className="flex min-w-0 items-center gap-3">
        <HardDrive size={22} className="shrink-0 text-contour" />
        <div className="min-w-0">
          <div className="place truncate font-semibold text-lg">
            {isWindows ? `${v.root.slice(0, 2)} ${v.label}` : v.label}
          </div>
          <div className="text-ink-2 text-xs">
            {isWindows ? "" : `${v.root}, `}
            {what === v.label ? "" : `${what}, `}
            {v.fileSystem}
          </div>
        </div>
      </div>
      <div>
        <div
          role="img"
          aria-label={`${percent(used, v.total)} used`}
          className="relative h-3 border border-ink bg-paper"
          style={{
            backgroundImage:
              "repeating-linear-gradient(to right, transparent 0 calc(10% - 1px), var(--line-2) calc(10% - 1px) 10%)",
          }}
        >
          <div
            className="hatch absolute inset-y-0 left-0 border-ink border-r bg-hover"
            style={{ width: `${(used / Math.max(1, v.total)) * 100}%` }}
          />
        </div>
        <div className="figure mt-1 flex justify-between text-ink-2">
          <span>{bytes(used)} used</span>
          <span>
            <span className="font-semibold text-ink">{bytes(v.free)} free</span> of {bytes(v.total)}
          </span>
        </div>
        {v.surveyed && (
          <p className="figure mt-0.5">
            {lost === null || Math.abs(lost) < GB / 10 ? (
              <span className="text-ink-2">Last surveyed {ago(v.surveyed)}</span>
            ) : (
              <>
                <span className="font-semibold text-contour">
                  {bytes(Math.abs(lost))} {lost > 0 ? "less" : "more"} free
                </span>{" "}
                than {ago(v.surveyed) === "today" ? "earlier today" : ago(v.surveyed)}
              </>
            )}
          </p>
        )}
      </div>
      {v.surveyed ? (
        <div className="grid justify-items-stretch gap-1">
          <Button
            look="primary"
            onClick={() => onStart("changes")}
            aria-label={`See what changed on ${v.root}`}
          >
            See what changed
          </Button>
          <Button look="quiet" onClick={() => onStart("map")} aria-label={`Open the map of ${v.root}`}>
            Open the map
          </Button>
        </div>
      ) : (
        <Button look="primary" onClick={() => onStart("map")} aria-label={`Survey ${v.root}`}>
          Survey
        </Button>
      )}
    </li>
  );
}
