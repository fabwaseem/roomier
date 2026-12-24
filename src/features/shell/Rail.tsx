// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import {
  ArrowsClockwise,
  ChartLineUp,
  ClockCounterClockwise,
  CopySimple,
  Files,
  GearSix,
  type Icon,
  MapTrifold,
  Package,
  SquaresFour,
  TerminalWindow,
  X,
} from "@phosphor-icons/react";
import { cx, IconButton } from "@/components/ui";
import { closeSurvey, surveyAgain } from "@/lib/actions";
import { type Page, useApp } from "@/lib/store";
import { isMac, isWindows } from "@/lib/system";

const ALL: { page: Page; label: string; icon: Icon }[] = [
  { page: "map", label: "Map", icon: MapTrifold },
  { page: "changes", label: "What changed", icon: ChartLineUp },
  { page: "programs", label: "Programs", icon: SquaresFour },
  { page: "caches", label: "Developer caches", icon: TerminalWindow },
  { page: "duplicates", label: "Duplicates", icon: CopySimple },
  { page: "large", label: "Large and old files", icon: Files },
  { page: "installers", label: "Installers", icon: Package },
  { page: "log", label: "Removal log", icon: ClockCounterClockwise },
];
/** Which program a folder belongs to can be told on Windows only so far. */
export const PAGES = ALL.filter((p) => isWindows || p.page !== "programs");

export function Rail() {
  const { page, survey, progress } = useApp();
  const item = (p: Page, label: string, I: Icon, key: string) => (
    <button
      key={p}
      type="button"
      aria-current={page === p ? "page" : undefined}
      aria-keyshortcuts={key}
      onClick={() => useApp.getState().go(p)}
      className={cx(
        "flex h-8 w-full items-center gap-2.5 rounded-sm px-2.5 text-left transition-colors duration-100",
        page === p
          ? "bg-raised font-semibold shadow-[inset_0_0_0_1px_var(--line)]"
          : "text-ink-2 hover:bg-hover hover:text-ink",
      )}
    >
      <I size={17} weight={page === p ? "fill" : "regular"} className="shrink-0" />
      <span className="truncate">{label}</span>
    </button>
  );
  return (
    <nav aria-label="Main" className="flex w-44 shrink-0 flex-col gap-0.5 border-line border-r p-2">
      {survey && (
        <div className="mb-1.5 flex items-center border-line border-b pb-1.5 pl-2.5">
          <span className="place min-w-0 flex-1 truncate font-semibold text-base" title={survey.root}>
            {survey.name}
          </span>
          <IconButton label="Survey again" keys="F5" disabled={progress !== null} onClick={surveyAgain}>
            <ArrowsClockwise size={15} />
          </IconButton>
          <IconButton
            label="Close this survey"
            keys="Ctrl+W"
            disabled={progress !== null}
            onClick={() => void closeSurvey()}
          >
            <X size={15} />
          </IconButton>
        </div>
      )}
      {PAGES.map((p, i) => item(p.page, p.label, p.icon, `${isMac ? "Meta" : "Control"}+${i + 1}`))}
      <div className="flex-1" />
      {item("settings", "Settings", GearSix, isMac ? "Meta+," : "Control+,")}
    </nav>
  );
}
