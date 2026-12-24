// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { MagnifyingGlass } from "@phosphor-icons/react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { type ReactNode, useEffect, useState } from "react";
import { cx } from "@/components/ui";
import { useApp } from "@/lib/store";
import { isMac, shown } from "@/lib/system";

const win = getCurrentWindow();

export function TitleBar() {
  const survey = useApp((s) => s.survey);
  const [full, setFull] = useState(false);
  const [hover, setHover] = useState(false);
  const [active, setActive] = useState(true);
  useEffect(() => {
    const read = () => void win.isMaximized().then(setFull);
    read();
    const stops = [
      win.onResized(read),
      // The snap layout helper sits over the button and reports the pointer.
      win.listen<boolean>("maximise-hover", (e) => setHover(e.payload)),
      win.onFocusChanged((e) => setActive(e.payload)),
    ];
    return () => {
      for (const s of stops) void s.then((stop) => stop());
    };
  }, []);

  return (
    <header
      data-tauri-drag-region
      className={cx(
        "flex h-9 shrink-0 items-center border-line border-b bg-margin",
        // macOS draws its own three buttons here.
        isMac ? "pl-20" : "pl-3",
        !active && "text-ink-2",
      )}
    >
      <svg viewBox="0 0 16 16" className="pointer-events-none size-4" aria-hidden="true">
        <path d="M1 1h14v14H1z" fill="var(--paper)" stroke="var(--ink)" strokeWidth="1.4" />
        <path d="M1 9h8V1M9 6h6" fill="none" stroke="var(--contour)" strokeWidth="1.2" />
        <path d="M2 10h6v4H2z" fill="var(--mark)" />
      </svg>
      <span className="pointer-events-none pl-2 font-semibold">Roomier</span>
      <div data-tauri-drag-region className="flex h-full min-w-4 flex-1 items-center justify-center">
        <button
          type="button"
          onClick={() => useApp.setState({ palette: true })}
          className="flex h-6 w-80 max-w-full items-center gap-2 rounded-sm border border-line bg-paper px-2 text-ink-2 transition-colors duration-100 hover:border-line-2 hover:text-ink"
        >
          <MagnifyingGlass size={13} />
          <span className="truncate">
            {survey ? `Find in ${survey.name} or run a command` : "Run a command"}
          </span>
          <span className="figure ml-auto shrink-0">{shown("Ctrl+K")}</span>
        </button>
      </div>
      {!isMac && (
        <>
          <WindowButton label="Minimise" onClick={() => void win.minimize()}>
            <path d="M0 5.5h10" />
          </WindowButton>
          <WindowButton
            label={full ? "Restore" : "Maximise"}
            hover={hover}
            onClick={() => void win.toggleMaximize()}
          >
            {full ? <path d="M.5 2.5h7v7h-7zM2.5 2.5v-2h7v7h-2" /> : <path d="M.5.5h9v9h-9z" />}
          </WindowButton>
          <WindowButton label="Close" close onClick={() => void win.close()}>
            <path d="m.5.5 9 9m0-9-9 9" />
          </WindowButton>
        </>
      )}
    </header>
  );
}

function WindowButton({
  label,
  hover,
  close,
  onClick,
  children,
}: {
  label: string;
  hover?: boolean;
  close?: boolean;
  onClick: () => void;
  children: ReactNode;
}) {
  return (
    <button
      type="button"
      aria-label={label}
      tabIndex={-1}
      onClick={onClick}
      className={cx(
        "grid h-full w-11 shrink-0 place-items-center transition-colors duration-100",
        close ? "hover:bg-[#c42b1c] hover:text-[#fff]" : "hover:bg-hover active:bg-line",
        hover && "bg-hover",
      )}
    >
      <svg width="10" height="10" viewBox="0 0 10 10" fill="none" stroke="currentColor" aria-hidden="true">
        {children}
      </svg>
    </button>
  );
}
