// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { QueryClient } from "@tanstack/react-query";
import { api, channel, messageOf, type SurveyMode } from "./ipc";
import { type Page, useApp } from "./store";

export const client = new QueryClient({
  defaultOptions: {
    queries: { retry: false, refetchOnWindowFocus: false, staleTime: Number.POSITIVE_INFINITY },
  },
});

const app = () => useApp.getState();

/** Show a failure as a message. Returns undefined so callers can stop. */
export async function attempt<T>(run: () => Promise<T>): Promise<T | undefined> {
  try {
    return await run();
  } catch (e) {
    app().toast(messageOf(e), "problem");
    return undefined;
  }
}

export async function refreshSurvey(): Promise<void> {
  const s = await attempt(() => api.currentSurvey());
  if (s !== undefined) app().setSurvey(s);
}

export async function survey(path: string, mode: SurveyMode, then: Page = "map"): Promise<void> {
  if (app().progress) return;
  useApp.setState({
    page: "map",
    progress: { files: 0, folders: 0, bytes: 0, unreadable: 0, current: path, top: [], finishing: false },
  });
  try {
    const info = await api.startSurvey(
      path,
      mode,
      channel((progress) => {
        if (app().progress) useApp.setState({ progress });
      }),
    );
    client.removeQueries({ queryKey: ["dupes"] });
    app().setSurvey(info);
    if (app().page === "map") app().go(then);
    void client.invalidateQueries({ queryKey: ["snapshots"] });
    void client.invalidateQueries({ queryKey: ["app"] });
  } catch (e) {
    const m = messageOf(e);
    app().toast(m, m.includes("was stopped") ? "plain" : "problem");
  } finally {
    useApp.setState({ progress: null });
  }
}

/** Go where a message from the daily look points. */
export async function showAsked(): Promise<void> {
  const root = await attempt(() => api.takeAsked());
  if (root) await survey(root, "folders", "changes");
}

export async function chooseAndSurvey(): Promise<void> {
  const path = await attempt(() => api.chooseFolder());
  if (path) await survey(path, "folders");
}

export function surveyAgain(): void {
  const s = app().survey;
  if (s) void survey(s.root, s.mode);
}

export async function closeSurvey(): Promise<void> {
  await attempt(() => api.closeSurvey());
  app().setSurvey(null);
  app().go("map");
}

export async function addToBasket(ids: number[]): Promise<void> {
  if (ids.length === 0) return;
  const b = await attempt(() => api.basketAdd(ids));
  if (!b) return;
  const first = b.refused[0];
  if (first) {
    const more = b.refused.length > 1 ? ` ${b.refused.length - 1} more could not be added either.` : "";
    app().toast(`${first.name} stays. ${first.reason}${more}`, "problem");
  }
  app().touch();
}

export async function takeFromBasket(ids: number[]): Promise<void> {
  if (ids.length === 0) return;
  if (await attempt(() => api.basketRemove(ids))) app().touch();
}

export async function undo(ids: number[]): Promise<void> {
  const r = await attempt(() => api.undoRemovals(ids));
  if (!r) return;
  const failed = r.failed[0];
  if (failed) app().toast(`${failed.name} was not put back. ${failed.reason}`, "problem");
  if (r.restored > 0)
    app().toast(
      r.restored === 1 ? "1 item is back in its place." : `${r.restored} items are back in their places.`,
    );
  await refreshSurvey();
  void client.invalidateQueries({ queryKey: ["log"] });
}

/** Undo the newest removal that can still be undone. */
export async function undoLast(): Promise<void> {
  const log = await attempt(() => api.removalLog());
  const last = log?.find((r) => r.state === "recycled");
  if (!log || !last) {
    if (log) app().toast("There is nothing to undo.");
    return;
  }
  await undo(log.filter((r) => r.batch === last.batch && r.state === "recycled").map((r) => r.id));
}

export async function exportSurvey(format: "csv" | "json", node = app().node): Promise<void> {
  const r = await attempt(() => api.exportSurvey(node, format));
  if (r) app().toast(`Exported ${r.rows.toLocaleString("en-GB")} entries to ${r.path}`);
}

export async function showInExplorer(id: number): Promise<void> {
  await attempt(() => api.showInExplorer(id));
}

export async function copyPath(id: number): Promise<void> {
  const d = await attempt(() => api.nodeDetails(id));
  if (!d) return;
  await navigator.clipboard.writeText(d.path).then(
    () => app().toast("Path copied."),
    () => app().toast("The path could not be copied. Click the window, then try again.", "problem"),
  );
}

/** Open the folder an entry sits in and select the entry there. */
export async function showOnMap(id: number): Promise<void> {
  const up = (await api.nodeDetails(id)).trail.at(-1);
  if (up) app().open(up.id);
  app().select(id);
}

/** Look something up, then act only if the person is still where they were:
 *  a late answer must not pull them back. */
async function ifStillHere<T>(ask: Promise<T>, act: (answer: T) => void): Promise<void> {
  const { node, page, survey } = app();
  const answer = await ask;
  const now = app();
  if (now.node === node && now.page === page && now.survey?.id === survey?.id) act(answer);
}

export async function goUp(): Promise<void> {
  const { node } = app();
  if (node === 0) return;
  await ifStillHere(api.nodeDetails(node), ({ trail }) => {
    const up = trail.at(-1);
    if (!up) return;
    app().open(up.id);
    app().select(node);
  });
}

/** Open the folder that holds a file and mark the file. */
export async function openHolder(id: number): Promise<void> {
  const { node } = app();
  await ifStillHere(api.nodeDetails(id), ({ trail }) => {
    const up = trail.at(-1);
    if (up && up.id !== node) app().open(up.id);
    app().select(id);
  });
}
