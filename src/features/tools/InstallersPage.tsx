// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { useQuery } from "@tanstack/react-query";
import { EntryTable } from "@/components/EntryTable";
import { Notice } from "@/components/ui";
import { showOnMap } from "@/lib/actions";
import { bytes, plural } from "@/lib/format";
import { api, messageOf } from "@/lib/ipc";
import { useApp } from "@/lib/store";
import { FILE_COLUMNS } from "./LargePage";
import { NeedsSurvey, PageHead } from "./PageHead";

export function InstallersPage() {
  const { survey, stamp } = useApp();
  const q = useQuery({
    queryKey: ["installers", survey?.id, stamp],
    enabled: survey !== null,
    placeholderData: (old) => old,
    queryFn: () => api.installers(),
  });
  if (!survey)
    return <NeedsSurvey what="Roomier then lists setup files and disk images left in Downloads." />;
  if (q.isError) return <Notice title="The list could not be made">{messageOf(q.error)}</Notice>;
  const rows = q.data ?? [];
  return (
    <div className="flex h-full min-h-0 flex-col">
      <PageHead title="Installers in Downloads">
        {rows.length > 0
          ? `${plural(rows.length, "file")}, ${bytes(rows.reduce((s, r) => s + r.disk, 0))}. A program keeps working without its installer. Keep any you cannot download again.`
          : "Setup files and disk images left in Downloads folders."}
      </PageHead>
      <div className="min-h-0 flex-1">
        <EntryTable
          label="Installers in Downloads"
          total={rows.length}
          rowAt={(i) => rows[i]}
          columns={FILE_COLUMNS}
          tickAll
          showFolder
          onActivate={(r) => void showOnMap(r.id)}
          empty={
            q.isPending ? (
              <p className="p-4 text-ink-2">Looking in Downloads…</p>
            ) : (
              <Notice title="No installers found">
                This survey holds no Downloads folder with setup files or disk images in it.
              </Notice>
            )
          }
        />
      </div>
    </div>
  );
}
