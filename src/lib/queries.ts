// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { useQuery } from "@tanstack/react-query";
import { api } from "./ipc";
import { useApp } from "./store";

export function useBasket() {
  const id = useApp((s) => s.survey?.id);
  const stamp = useApp((s) => s.stamp);
  return useQuery({
    queryKey: ["basket", id, stamp],
    enabled: id !== undefined,
    placeholderData: (old) => old,
    queryFn: () => api.basketGet(),
  });
}

export function useDetails(node: number | null) {
  const id = useApp((s) => s.survey?.id);
  const stamp = useApp((s) => s.stamp);
  return useQuery({
    queryKey: ["details", id, node, stamp],
    enabled: node !== null && id !== undefined,
    placeholderData: (old) => old,
    queryFn: () => api.nodeDetails(node ?? 0),
  });
}

/** The open survey against an earlier one; null lets Roomier pick which. */
export function useWhatChanged(baseline: number | null = null) {
  const id = useApp((s) => s.survey?.id);
  const stamp = useApp((s) => s.stamp);
  return useQuery({
    queryKey: ["changed", id, baseline, stamp],
    enabled: id !== undefined,
    // Entry numbers belong to one survey, so never carry them into the next.
    placeholderData: (old, q) => (q?.queryKey[1] === id ? old : undefined),
    queryFn: () => api.whatChanged(baseline),
  });
}

export function useAppInfo() {
  return useQuery({ queryKey: ["app"], queryFn: () => api.appInfo() });
}
