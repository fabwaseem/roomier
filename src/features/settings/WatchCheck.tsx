// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { LabelledCheck } from "@/components/ui";
import { attempt, client } from "@/lib/actions";
import { api } from "@/lib/ipc";
import { useAppInfo } from "@/lib/queries";

/** The optional daily look at free space, off until someone wants it. */
export function WatchCheck() {
  const info = useAppInfo().data;
  return (
    <LabelledCheck
      text="Tell me when a drive fills up"
      hint="Once a day Windows starts Roomier for a moment to read the free space, not your files. A message waits by the clock for up to two hours."
      checked={info?.settings.watch ?? false}
      disabled={!info}
      onChange={async (on) => {
        await attempt(() => api.setWatch(on));
        await client.invalidateQueries({ queryKey: ["app"] });
      }}
    />
  );
}
