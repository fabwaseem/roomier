// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { PAGES } from "@/features/shell/Rail";
import {
  attempt,
  chooseAndSurvey,
  client,
  closeSurvey,
  exportSurvey,
  goUp,
  survey,
  surveyAgain,
  undoLast,
} from "@/lib/actions";
import { api, type Theme } from "@/lib/ipc";
import { useApp, useView } from "@/lib/store";
import { isWindows } from "@/lib/system";

export interface Command {
  id: string;
  label: string;
  keys?: string;
  /** Other words people type for it. */
  also?: string;
  run: () => void;
}

export async function setTheme(theme: Theme): Promise<void> {
  const info = await attempt(() => api.appInfo());
  if (!info) return;
  await attempt(() => api.saveSettings({ ...info.settings, theme }));
  await client.invalidateQueries({ queryKey: ["app"] });
}

/** Everything that can be done right now. */
export function commands(): Command[] {
  const { survey: s, node, back, progress } = useApp.getState();
  const { kind, onDisk } = useView.getState();
  if (progress)
    return [
      { id: "stop", label: "Stop the survey", keys: "Esc", run: () => void attempt(() => api.stopSurvey()) },
    ];
  const out: Command[] = [];
  if (s) {
    out.push({
      id: "review",
      label: "Review the basket",
      keys: "Ctrl+Enter",
      also: "delete remove",
      run: () => useApp.setState({ review: true }),
    });
    if (node !== 0)
      out.push({ id: "up", label: "Up one folder", keys: "Backspace", run: () => void attempt(goUp) });
    if (back.length > 0)
      out.push({ id: "back", label: "Back", keys: "Alt+Left", run: () => useApp.getState().goBack() });
    out.push(
      {
        id: "kind",
        label: kind === "map" ? "Draw as rings" : "Draw as a map",
        keys: "Ctrl+R",
        also: "sunburst treemap",
        run: () => useView.getState().set({ kind: kind === "map" ? "rings" : "map" }),
      },
      {
        id: "measure",
        label: onDisk ? "Measure by file size" : "Measure by space on disk",
        run: () => useView.getState().set({ onDisk: !onDisk }),
      },
      { id: "again", label: "Survey again", keys: "F5", also: "refresh rescan", run: surveyAgain },
      { id: "csv", label: "Export this folder as CSV…", run: () => void exportSurvey("csv") },
      { id: "json", label: "Export this folder as JSON…", run: () => void exportSurvey("json") },
      {
        id: "close",
        label: "Close this survey",
        keys: "Ctrl+W",
        also: "drives start",
        run: () => void closeSurvey(),
      },
    );
  }
  out.push({
    id: "choose",
    label: "Choose a folder to survey…",
    keys: "Ctrl+O",
    also: "open scan",
    run: () => void chooseAndSurvey(),
  });
  PAGES.forEach((p, i) => {
    out.push({
      id: p.page,
      label: `Go to ${p.label}`,
      keys: `Ctrl+${i + 1}`,
      run: () => useApp.getState().go(p.page),
    });
  });
  out.push(
    {
      id: "undo",
      label: "Undo the last removal",
      keys: "Ctrl+Z",
      also: "restore put back",
      run: () => void undoLast(),
    },
    {
      id: "settings",
      label: "Go to Settings",
      keys: "Ctrl+,",
      also: "preferences options",
      run: () => useApp.getState().go("settings"),
    },
    { id: "light", label: "Use the light theme", also: "day appearance", run: () => void setTheme("light") },
    { id: "dark", label: "Use the dark theme", also: "night appearance", run: () => void setTheme("dark") },
    {
      id: "system",
      label: isWindows ? "Follow the Windows theme" : "Follow the system theme",
      also: "appearance",
      run: () => void setTheme("system"),
    },
    { id: "sample", label: "Open the sample survey", also: "demo", run: () => void survey("S:\\", "sample") },
    {
      id: "keys",
      label: "Keyboard shortcuts",
      keys: "?",
      also: "help",
      run: () => useApp.setState({ shortcuts: true }),
    },
  );
  return out;
}

export function matches(c: Command, text: string): boolean {
  const hay = `${c.label} ${c.also ?? ""}`.toLowerCase();
  return text
    .toLowerCase()
    .split(/\s+/)
    .every((w) => hay.includes(w));
}
