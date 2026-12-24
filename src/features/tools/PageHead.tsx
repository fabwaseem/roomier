// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import type { ReactNode } from "react";
import { Button, Notice } from "@/components/ui";
import { chooseAndSurvey, closeSurvey } from "@/lib/actions";

export function PageHead({
  title,
  children,
  tools,
}: {
  title: string;
  children?: ReactNode;
  tools?: ReactNode;
}) {
  return (
    <header className="flex shrink-0 flex-wrap items-end gap-x-6 gap-y-3 border-line border-b bg-paper px-5 pt-4 pb-3.5">
      <div className="min-w-0 flex-1 basis-80">
        <h1 className="font-semibold text-xl">{title}</h1>
        {children && <p className="mt-0.5 max-w-170 text-ink-2 text-pretty">{children}</p>}
      </div>
      {tools && <div className="flex flex-wrap items-center gap-2">{tools}</div>}
    </header>
  );
}

export function NeedsSurvey({ what, title = "Survey a place first" }: { what: string; title?: string }) {
  return (
    <Notice
      title={title}
      actions={
        <>
          <Button look="primary" onClick={() => void closeSurvey()}>
            Choose a drive
          </Button>
          <Button className="h-8" onClick={() => void chooseAndSurvey()}>
            Choose a folder…
          </Button>
        </>
      }
    >
      {what}
    </Notice>
  );
}
