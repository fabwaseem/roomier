// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { Dialog } from "@/components/ui";
import { PAGES } from "@/features/shell/Rail";
import { useApp } from "@/lib/store";
import { shown } from "@/lib/system";

const GROUPS: { title: string; keys: [string, string][] }[] = [
  {
    title: "Anywhere",
    keys: [
      ["Ctrl+K", "Find or run a command"],
      ["Ctrl+O", "Choose a folder to survey"],
      ["F5", "Survey again"],
      ["Ctrl+W", "Close the survey"],
      ["Ctrl+Enter", "Review the basket"],
      ["Ctrl+Z", "Undo the last removal"],
      [`Ctrl+1 to ${PAGES.length}`, "Go to a page"],
      ["Ctrl+,", "Settings"],
      ["?", "This list"],
    ],
  },
  {
    title: "Map",
    keys: [
      ["Arrow keys", "Move to a neighbour"],
      ["Enter", "Open the folder"],
      ["Backspace", "Up one folder"],
      ["Alt+Left", "Back"],
      ["Ctrl+R", "Switch between map and rings"],
      ["Space", "Add to or take from the basket"],
    ],
  },
  {
    title: "Lists",
    keys: [
      ["Up, Down", "Move"],
      ["Home, End", "First or last row"],
      ["Enter", "Open or show on the map"],
      ["Space, Delete", "Add to or take from the basket"],
    ],
  },
];

export function Shortcuts() {
  const open = useApp((s) => s.shortcuts);
  return (
    <Dialog
      open={open}
      onClose={() => useApp.setState({ shortcuts: false })}
      title="Keyboard shortcuts"
      width="w-180"
    >
      <div className="grid grid-cols-2 gap-x-10 gap-y-5">
        {GROUPS.map((g, i) => (
          <section key={g.title} className={i === 0 ? "row-span-2" : ""}>
            <h3 className="pb-1 font-semibold">{g.title}</h3>
            <dl>
              {g.keys.map(([k, what]) => (
                <div key={k} className="flex items-center justify-between gap-4 border-line border-t py-1.5">
                  <dt>{what}</dt>
                  <dd className="figure shrink-0 text-ink-2">{shown(k)}</dd>
                </div>
              ))}
            </dl>
          </section>
        ))}
      </div>
    </Dialog>
  );
}
