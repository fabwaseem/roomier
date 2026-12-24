// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { Dialog as BaseDialog } from "@base-ui/react/dialog";
import { useQuery } from "@tanstack/react-query";
import { useDeferredValue, useEffect, useMemo, useRef, useState } from "react";
import { EntryIcon } from "@/components/EntryTable";
import { cx } from "@/components/ui";

import { attempt, showOnMap } from "@/lib/actions";
import { bytes } from "@/lib/format";
import { api, type Row } from "@/lib/ipc";
import { useApp } from "@/lib/store";
import { shown } from "@/lib/system";
import { type Command, commands, matches } from "./commands";

type Item = { kind: "command"; c: Command } | { kind: "entry"; r: Row };

export function Palette() {
  const open = useApp((s) => s.palette);
  return (
    <BaseDialog.Root open={open} onOpenChange={(palette) => useApp.setState({ palette })}>
      <BaseDialog.Portal>
        <BaseDialog.Backdrop className="veil fixed inset-0 z-40" />
        <BaseDialog.Popup className="float fixed inset-x-0 top-[9vh] z-40 mx-auto flex max-h-[70vh] w-150 max-w-[calc(100vw-48px)] flex-col overflow-hidden rounded-md border border-line bg-raised shadow-float">
          <BaseDialog.Title className="sr-only">Find or run a command</BaseDialog.Title>
          <Body />
        </BaseDialog.Popup>
      </BaseDialog.Portal>
    </BaseDialog.Root>
  );
}

function Body() {
  const survey = useApp((s) => s.survey);
  const stamp = useApp((s) => s.stamp);
  const [text, setText] = useState("");
  const [at, setAt] = useState(0);
  const list = useRef<HTMLDivElement>(null);
  const asked = useDeferredValue(text.trim());
  const found = useQuery({
    queryKey: ["palette", survey?.id, stamp, asked],
    enabled: survey !== null && asked.length > 1,
    placeholderData: (old) => old,
    gcTime: 5000,
    queryFn: () =>
      api.findEntries({ text: asked, minSize: 0, olderThanDays: 0, category: null, folders: true }),
  });
  const items = useMemo<Item[]>(() => {
    const c = commands()
      .filter((x) => text.trim() === "" || matches(x, text.trim()))
      .map((c): Item => ({ kind: "command", c }));
    const rows = asked.length > 1 ? (found.data?.rows.slice(0, 40) ?? []) : [];
    return [...(text.trim() ? c.slice(0, 5) : c), ...rows.map((r): Item => ({ kind: "entry", r }))];
  }, [text, asked, found.data]);
  const current = Math.min(at, items.length - 1);

  useEffect(() => {
    list.current?.querySelector(`[data-i="${current}"]`)?.scrollIntoView({ block: "nearest" });
  }, [current]);

  const run = (i: Item | undefined) => {
    if (!i) return;
    useApp.setState({ palette: false });
    if (i.kind === "command") i.c.run();
    else
      void attempt(() =>
        i.r.kind === "folder" ? Promise.resolve(useApp.getState().open(i.r.id)) : showOnMap(i.r.id),
      );
  };

  return (
    <>
      <input
        // biome-ignore lint/a11y/noAutofocus: the palette opens to be typed in
        autoFocus
        role="combobox"
        aria-expanded="true"
        aria-controls="palette-list"
        aria-activedescendant={items.length > 0 ? `palette-${current}` : undefined}
        aria-label={survey ? "Command, file or folder" : "Command"}
        placeholder={survey ? "Command, file or folder" : "Command"}
        value={text}
        onChange={(e) => {
          setText(e.target.value);
          setAt(0);
        }}
        onKeyDown={(e) => {
          if (e.key === "ArrowDown") setAt((current + 1) % Math.max(1, items.length));
          else if (e.key === "ArrowUp") setAt((current - 1 + items.length) % Math.max(1, items.length));
          else if (e.key === "Enter") run(items[current]);
          else return;
          e.preventDefault();
        }}
        className="h-12 shrink-0 border-line border-b bg-transparent px-4 text-lg outline-none placeholder:text-ink-2"
      />
      <div
        ref={list}
        id="palette-list"
        role="listbox"
        aria-label="Results"
        className="min-h-0 overflow-y-auto p-1.5"
      >
        {items.map((i, n) => (
          // biome-ignore lint/a11y/useKeyWithClickEvents: the text field above takes the keyboard
          <div
            key={i.kind === "command" ? i.c.id : `e${i.r.id}`}
            id={`palette-${n}`}
            data-i={n}
            role="option"
            tabIndex={-1}
            aria-selected={n === current}
            onPointerMove={() => n !== current && setAt(n)}
            onClick={() => run(i)}
            className={cx("flex h-8 items-center gap-2.5 rounded-sm px-2.5", n === current && "bg-hover")}
          >
            {i.kind === "command" ? (
              <>
                <span>{i.c.label}</span>
                {i.c.keys && <span className="figure ml-auto text-ink-2">{shown(i.c.keys)}</span>}
              </>
            ) : (
              <>
                <EntryIcon row={i.r} />
                <span
                  className={cx("max-w-[50%] shrink-0 truncate", i.r.kind === "folder" && "place text-base")}
                >
                  {i.r.name}
                </span>
                <span className="min-w-0 flex-1 truncate text-ink-2 text-xs">{i.r.folder}</span>
                <span className="figure shrink-0 text-ink-2">{bytes(i.r.disk)}</span>
              </>
            )}
          </div>
        ))}
        {items.length === 0 && (
          <p className="px-2.5 py-3 text-ink-2">
            {found.isFetching ? "Searching…" : "Nothing matches. Try part of a name or fewer words."}
          </p>
        )}
      </div>
    </>
  );
}
