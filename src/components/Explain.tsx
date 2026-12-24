// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { ArrowSquareOut, Copy } from "@phosphor-icons/react";
import { Button, IconButton } from "@/components/ui";
import { attempt } from "@/lib/actions";
import { api, type Rule, type Safety } from "@/lib/ipc";
import { useApp } from "@/lib/store";

export const SAFETY: Record<Safety, string> = {
  rebuilds: "Can be made again",
  check: "Look inside first",
  tool: "Use its own tool",
  keep: "Keep",
};

export async function copyText(text: string, done: string): Promise<void> {
  await navigator.clipboard.writeText(text).then(
    () => useApp.getState().toast(done),
    () => useApp.getState().toast("It could not be copied. Click the window, then try again.", "problem"),
  );
}

export function Command({ text }: { text: string }) {
  return (
    <div className="flex items-center gap-1 rounded-sm border border-line bg-margin py-0.5 pr-0.5 pl-2">
      <code className="selectable min-w-0 flex-1 truncate font-mono text-xs">{text}</code>
      <IconButton
        label="Copy command"
        className="size-6"
        onClick={() => void copyText(text, "Command copied.")}
      >
        <Copy size={14} />
      </IconButton>
    </div>
  );
}

/** What a known folder is, what removing it means and where that is written. */
export function Explain({ rule, as: Title = "h3" }: { rule: Rule; as?: "h2" | "h3" }) {
  return (
    <div className="grid grid-cols-[minmax(0,1fr)] gap-2">
      <div className="flex items-baseline gap-2">
        <Title className="font-semibold">{rule.title}</Title>
        <span className="text-ink-2 text-xs">{SAFETY[rule.safety]}</span>
      </div>
      <p className="text-pretty">{rule.what}</p>
      <p className="text-pretty text-ink-2">{rule.cost}</p>
      {rule.how && <Command text={rule.how} />}
      <Button
        look="quiet"
        className="-ml-2 max-w-full justify-self-start text-ink-2 text-xs"
        onClick={() => void attempt(() => api.openSource(rule.id))}
      >
        <span className="truncate">Source: {rule.source.name}</span>
        <ArrowSquareOut size={13} />
      </Button>
    </div>
  );
}
