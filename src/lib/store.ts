// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { create } from "zustand";
import { persist } from "zustand/middleware";
import type { Category, RemoveResult, SortBy, SurveyInfo, SurveyProgress } from "./bindings";

export type Page =
  "map" | "programs" | "caches" | "duplicates" | "large" | "installers" | "changes" | "log" | "settings";

export interface Toast {
  id: number;
  text: string;
  tone: "plain" | "problem";
  action?: { label: string; run: () => void };
}

interface App {
  page: Page;
  survey: SurveyInfo | null;
  progress: SurveyProgress | null;
  /** Folder shown on the map. */
  node: number;
  selected: number | null;
  back: number[];
  /** Raised after anything changes the tree or basket, to refetch. */
  stamp: number;
  dim: Category | null;
  palette: boolean;
  shortcuts: boolean;
  review: boolean;
  unread: boolean;
  result: RemoveResult | null;
  toasts: Toast[];
  go: (page: Page) => void;
  open: (node: number) => void;
  goBack: () => void;
  select: (id: number | null) => void;
  setSurvey: (s: SurveyInfo | null) => void;
  touch: () => void;
  toast: (text: string, tone?: Toast["tone"], action?: Toast["action"]) => void;
  dismiss: (id: number) => void;
}

let nextToast = 1;

export const useApp = create<App>((set, get) => ({
  page: "map",
  survey: null,
  progress: null,
  node: 0,
  selected: null,
  back: [],
  stamp: 0,
  dim: null,
  palette: false,
  shortcuts: false,
  review: false,
  unread: false,
  result: null,
  toasts: [],
  go: (page) => set({ page }),
  open: (node) =>
    set((s) =>
      s.node === node
        ? { page: "map" }
        : { page: "map", node, selected: null, back: [...s.back.slice(-50), s.node] },
    ),
  goBack: () =>
    set((s) => {
      const node = s.back.at(-1);
      return node === undefined ? {} : { node, back: s.back.slice(0, -1), selected: s.node };
    }),
  select: (selected) => set({ selected }),
  setSurvey: (survey) =>
    set((s) => ({
      survey,
      stamp: s.stamp + 1,
      ...(survey?.id === s.survey?.id ? {} : { node: 0, selected: null, back: [], dim: null }),
    })),
  touch: () => set((s) => ({ stamp: s.stamp + 1 })),
  toast: (text, tone = "plain", action) => {
    const id = nextToast++;
    set((s) => ({
      toasts: [...s.toasts.filter((t) => t.text !== text).slice(-1), { id, text, tone, action }],
    }));
    setTimeout(() => get().dismiss(id), action || tone === "problem" ? 9000 : 4500);
  },
  dismiss: (id) => set((s) => ({ toasts: s.toasts.filter((t) => t.id !== id) })),
}));

/** Where the pointer is on the map, kept apart because it changes constantly. */
export const useHover = create<{
  id: number | null;
  ref: string;
  set: (id: number | null, ref?: string) => void;
}>((set) => ({ id: null, ref: "", set: (id, ref = "") => set({ id, ref }) }));

/** Sheet references of the entries directly on the map. */
export const useRefs = create<{ refs: Map<number, string> }>(() => ({ refs: new Map() }));

interface View {
  kind: "map" | "rings";
  onDisk: boolean;
  panel: number;
  sort: SortBy;
  descending: boolean;
  set: (v: Partial<Omit<View, "set">>) => void;
}

export const useView = create<View>()(
  persist(
    (set) => ({
      kind: "map",
      onDisk: true,
      panel: 380,
      sort: "disk",
      descending: true,
      set: (v) => set(v),
    }),
    { name: "roomier-view" },
  ),
);
