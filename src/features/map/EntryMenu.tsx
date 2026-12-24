// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { ContextMenu } from "@base-ui/react/context-menu";
import type { ReactElement } from "react";
import { addToBasket, copyPath, exportSurvey, showInExplorer, takeFromBasket } from "@/lib/actions";
import type { Row } from "@/lib/ipc";
import { useApp } from "@/lib/store";
import { FILES } from "@/lib/system";

/** The right-click menu for an entry, the same everywhere. */
export function EntryMenu({ row, children }: { row: Row | null; children: ReactElement }) {
  const sample = useApp((s) => s.survey?.mode === "sample");
  const item = (label: string, run: () => void, keys?: string, disabled?: boolean) => (
    <ContextMenu.Item className="menu-item" onClick={run} disabled={disabled}>
      {label}
      {keys && <span className="figure ml-auto pl-6 text-ink-2">{keys}</span>}
    </ContextMenu.Item>
  );
  return (
    <ContextMenu.Root>
      <ContextMenu.Trigger render={children} />
      {row && (
        <ContextMenu.Portal>
          <ContextMenu.Positioner className="z-50">
            <ContextMenu.Popup className="float menu">
              {row.kind === "folder" &&
                item("Open on the map", () => useApp.getState().open(row.id), "Enter")}
              {row.inBasket
                ? item("Take out of the basket", () => void takeFromBasket([row.id]), "Space")
                : item("Add to basket", () => void addToBasket([row.id]), "Space")}
              <ContextMenu.Separator className="menu-line" />
              {item(`Show in ${FILES}`, () => void showInExplorer(row.id), undefined, sample)}
              {item("Copy path", () => void copyPath(row.id))}
              {row.kind === "folder" && (
                <>
                  <ContextMenu.Separator className="menu-line" />
                  {item("Export as CSV…", () => void exportSurvey("csv", row.id))}
                  {item("Export as JSON…", () => void exportSurvey("json", row.id))}
                </>
              )}
            </ContextMenu.Popup>
          </ContextMenu.Positioner>
        </ContextMenu.Portal>
      )}
    </ContextMenu.Root>
  );
}
