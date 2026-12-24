// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { Menu } from "@base-ui/react/menu";
import {
  ArrowLeft,
  ArrowUp,
  CaretRight,
  ChartDonut,
  DownloadSimple,
  SquaresFour,
} from "@phosphor-icons/react";
import { useCallback, useRef, useState } from "react";
import { Button, Dialog, IconButton, Segmented } from "@/components/ui";
import { exportSurvey, goUp } from "@/lib/actions";
import { bytes, count } from "@/lib/format";
import type { SurveyInfo } from "@/lib/ipc";
import { useDetails } from "@/lib/queries";
import { useApp, useView } from "@/lib/store";
import { DetailsPane } from "./DetailsPane";
import { FolderList } from "./FolderList";
import { Margin } from "./Margin";
import { Sheet } from "./Sheet";

export function MapPage({ survey, theme }: { survey: SurveyInfo; theme: string }) {
  const { kind, onDisk, panel, set } = useView();
  const node = useApp((s) => s.node);
  const canGoBack = useApp((s) => s.back.length > 0);
  const details = useDetails(node).data;
  const [area, setArea] = useState(0);
  const onScale = useCallback((a: number) => setArea(a), []);
  const holder = useRef<HTMLDivElement>(null);
  const trail = details ? [...details.trail, { id: details.row.id, name: details.row.name }] : [];
  // Keep both ends of a long trail and fold the middle.
  const shown = trail.length > 6 ? [...trail.slice(0, 1), null, ...trail.slice(-4)] : trail;

  const resize = (x: number) => {
    const r = holder.current?.getBoundingClientRect();
    if (r) set({ panel: Math.round(Math.min(r.width - 420, Math.max(300, r.right - x))) });
  };

  return (
    <div className="flex h-full min-h-0 flex-col">
      <div className="flex h-11 shrink-0 items-center gap-2 border-line border-b px-3">
        <div className="flex">
          <IconButton
            label="Back"
            keys="Alt+Left"
            disabled={!canGoBack}
            onClick={() => useApp.getState().goBack()}
          >
            <ArrowLeft size={16} />
          </IconButton>
          <IconButton
            label="Up one folder"
            keys="Backspace"
            disabled={node === 0}
            onClick={() => void goUp()}
          >
            <ArrowUp size={16} />
          </IconButton>
        </div>
        <h1 className="sr-only">Map of {survey.name}</h1>
        <nav aria-label="Folder" className="flex min-w-0 flex-1 items-center overflow-hidden">
          {shown.map((c, i) =>
            c === null ? (
              <span key="gap" className="px-1 text-ink-2">
                …
              </span>
            ) : (
              <span
                key={c.id}
                className="flex min-w-0 items-center"
                style={{ flexShrink: i === shown.length - 1 ? 0.2 : 1 }}
              >
                {i > 0 && <CaretRight size={11} className="shrink-0 text-ink-2" />}
                <button
                  type="button"
                  aria-current={c.id === node ? "location" : undefined}
                  onClick={() => useApp.getState().open(c.id)}
                  className={`place min-w-0 truncate rounded-sm px-1.5 py-0.5 text-base hover:bg-hover ${c.id === node ? "font-semibold" : "text-ink-2"}`}
                >
                  {c.name}
                </button>
              </span>
            ),
          )}
          {details && (
            <span className="figure shrink-0 pl-2 text-ink-2">
              {bytes(onDisk ? details.row.disk : details.row.size)}
            </span>
          )}
        </nav>
        <Segmented
          label="Drawing"
          value={kind}
          onChange={(k) => set({ kind: k })}
          options={[
            { value: "map", label: "Map", icon: <SquaresFour size={15} /> },
            { value: "rings", label: "Rings", icon: <ChartDonut size={15} /> },
          ]}
        />
        <Segmented
          label="Measure"
          value={onDisk ? "disk" : "size"}
          onChange={(v) => set({ onDisk: v === "disk", sort: v === "disk" ? "disk" : "size" })}
          options={[
            { value: "disk", label: "On disk" },
            { value: "size", label: "File size" },
          ]}
        />
        <Menu.Root>
          <Menu.Trigger render={<Button />}>
            <DownloadSimple size={15} />
            Export
          </Menu.Trigger>
          <Menu.Portal>
            <Menu.Positioner sideOffset={4} align="end" className="z-50">
              <Menu.Popup className="float menu">
                <Menu.Item className="menu-item" onClick={() => void exportSurvey("csv")}>
                  This folder as CSV…
                </Menu.Item>
                <Menu.Item className="menu-item" onClick={() => void exportSurvey("json")}>
                  This folder as JSON…
                </Menu.Item>
              </Menu.Popup>
            </Menu.Positioner>
          </Menu.Portal>
        </Menu.Root>
      </div>
      <div ref={holder} className="flex min-h-0 flex-1">
        <div className="flex min-w-0 flex-1 flex-col">
          <Sheet theme={theme} onScale={onScale} />
          <Margin survey={survey} area={area} />
        </div>
        {/* biome-ignore lint/a11y/useSemanticElements: an <hr> cannot be dragged */}
        <div
          role="separator"
          tabIndex={0}
          aria-orientation="vertical"
          aria-label="Width of the list"
          aria-valuenow={panel}
          aria-valuemin={300}
          aria-valuemax={1200}
          className="relative w-px shrink-0 cursor-col-resize bg-line after:absolute after:inset-y-0 after:-left-1 after:w-2.5 hover:bg-line-2"
          onPointerDown={(e) => e.currentTarget.setPointerCapture(e.pointerId)}
          onPointerMove={(e) => e.currentTarget.hasPointerCapture(e.pointerId) && resize(e.clientX)}
          onKeyDown={(e) => {
            const step = e.key === "ArrowLeft" ? 24 : e.key === "ArrowRight" ? -24 : 0;
            if (step) set({ panel: Math.min(1200, Math.max(300, panel + step)) });
          }}
        />
        <div
          className="flex min-h-0 shrink-0 flex-col"
          style={{ width: panel, maxWidth: "max(300px, min(calc(100% - 420px), 58%))", minWidth: 300 }}
        >
          <div className="min-h-0 flex-1">
            <FolderList />
          </div>
          <DetailsPane />
        </div>
      </div>
      <Unread survey={survey} />
    </div>
  );
}

function Unread({ survey }: { survey: SurveyInfo }) {
  const open = useApp((s) => s.unread);
  return (
    <Dialog
      open={open}
      onClose={() => useApp.setState({ unread: false })}
      title="Folders that could not be opened"
      description="They are missing from the map, so the totals are lower than the real ones. Roomier never removes a folder it could not look into."
    >
      <ul className="selectable divide-y divide-line">
        {survey.unreadable.map((u) => (
          <li key={u.path} className="py-1.5">
            <div className="break-all">{u.path}</div>
            <div className="text-ink-2 text-xs first-letter:uppercase">{u.reason}.</div>
          </li>
        ))}
      </ul>
      {survey.unreadableTotal > survey.unreadable.length && (
        <p className="pt-2 text-ink-2">
          And {count(survey.unreadableTotal - survey.unreadable.length)} more.
        </p>
      )}
    </Dialog>
  );
}
