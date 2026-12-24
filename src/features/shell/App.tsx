// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { listen } from "@tauri-apps/api/event";
import { Component, type ErrorInfo, type ReactNode, useEffect } from "react";
import { Button, Notice } from "@/components/ui";
import { ChangesPage } from "@/features/history/ChangesPage";
import { LogPage } from "@/features/history/LogPage";
import { MapPage } from "@/features/map/MapPage";
import { commands } from "@/features/palette/commands";
import { Palette } from "@/features/palette/Palette";
import { Shortcuts } from "@/features/palette/Shortcuts";
import { ResultDialog, ReviewDialog } from "@/features/review/ReviewDialog";
import { SettingsPage } from "@/features/settings/SettingsPage";
import { StartPage } from "@/features/start/StartPage";
import { Surveying } from "@/features/start/Surveying";
import { CachesPage } from "@/features/tools/CachesPage";
import { DuplicatesPage } from "@/features/tools/DuplicatesPage";
import { InstallersPage } from "@/features/tools/InstallersPage";
import { LargePage } from "@/features/tools/LargePage";
import { ProgramsPage } from "@/features/tools/ProgramsPage";
import { attempt, goUp, refreshSurvey, showAsked } from "@/lib/actions";
import { useAppInfo } from "@/lib/queries";
import { type Page, useApp } from "@/lib/store";
import { main } from "@/lib/system";
import { BasketBar } from "./BasketBar";
import { PAGES, Rail } from "./Rail";
import { TitleBar } from "./TitleBar";
import { Toasts } from "./Toasts";
import { useTheme } from "./theme";

const KEYS: Record<string, string> = {
  "ctrl+o": "choose",
  "ctrl+w": "close",
  "ctrl+r": "kind",
  "ctrl+enter": "review",
  "ctrl+z": "undo",
  "ctrl+,": "settings",
  f5: "again",
  "alt+arrowleft": "back",
  "?": "keys",
};

function onKey(e: KeyboardEvent): void {
  const s = useApp.getState();
  const typing = e.target instanceof HTMLInputElement && e.target.type !== "checkbox";
  const open =
    s.palette ||
    s.shortcuts ||
    s.review ||
    s.result !== null ||
    s.unread ||
    document.querySelector('[role="dialog"]') !== null;
  const key = `${main(e) ? "ctrl+" : ""}${e.altKey ? "alt+" : ""}${e.key.toLowerCase()}`;
  if (key === "ctrl+k" && !(open && !s.palette)) {
    e.preventDefault();
    useApp.setState({ palette: !s.palette });
    return;
  }
  // Stop the web view from reloading or printing on its own keys.
  const own = ["f5", "ctrl+r", "ctrl+f5", "ctrl+p", "ctrl+f", "f3", "ctrl+g", "f7"].includes(key);
  if (own) e.preventDefault();
  if (open) return;
  if (typing && (key === "ctrl+z" || key === "?" || key === "backspace" || key === "alt+arrowleft")) return;
  if (key === "escape" && s.progress) {
    void attempt(async () => (await import("@/lib/ipc")).api.stopSurvey());
    return;
  }
  if (key === "backspace" && s.page === "map" && s.survey && !s.progress) {
    e.preventDefault();
    void attempt(goUp);
    return;
  }
  const page = /^ctrl\+([1-8])$/.exec(key)?.[1];
  const id = page ? PAGES[Number(page) - 1]?.page : KEYS[key];
  const c = id && commands().find((x) => x.id === id);
  if (c) {
    e.preventDefault();
    c.run();
  }
}

export function App() {
  const info = useAppInfo();
  const theme = useTheme(info.isError ? "system" : info.data?.settings.theme);
  const { page, survey, progress } = useApp();
  useEffect(() => {
    window.addEventListener("keydown", onKey);
    // A reload of the page must find the survey that is still open.
    void refreshSurvey().then(showAsked);
    // A message from the daily look was pressed while the window was open.
    const asked = listen("asked", () => void showAsked());
    return () => {
      window.removeEventListener("keydown", onKey);
      void asked.then((stop) => stop());
    };
  }, []);
  const pages: Record<Page, () => ReactNode> = {
    map: () =>
      progress ? (
        <Surveying progress={progress} />
      ) : survey ? (
        <MapPage survey={survey} theme={theme} />
      ) : (
        <StartPage />
      ),
    programs: () => <ProgramsPage />,
    caches: () => <CachesPage />,
    duplicates: () => <DuplicatesPage />,
    large: () => <LargePage />,
    installers: () => <InstallersPage />,
    changes: () => <ChangesPage />,
    log: () => <LogPage />,
    settings: () => <SettingsPage />,
  };
  return (
    <div className="flex h-full flex-col">
      <TitleBar />
      <div className="flex min-h-0 flex-1">
        <Rail />
        <main className="flex min-w-0 flex-1 flex-col">
          <div className="min-h-0 flex-1">
            <Guard key={page}>{pages[page]()}</Guard>
          </div>
          <Toasts />
          <BasketBar />
        </main>
      </div>
      <Palette />
      <Shortcuts />
      <ReviewDialog />
      <ResultDialog />
    </div>
  );
}

/** A fault on one page leaves the rest usable. */
class Guard extends Component<{ children: ReactNode }, { failed: boolean }> {
  override state = { failed: false };
  static getDerivedStateFromError() {
    return { failed: true };
  }
  override componentDidCatch(e: Error, info: ErrorInfo) {
    console.error(e, info.componentStack);
  }
  override render() {
    if (!this.state.failed) return this.props.children;
    return (
      <Notice
        title="This page stopped working"
        actions={<Button onClick={() => this.setState({ failed: false })}>Show it again</Button>}
      >
        Your files and the basket are not affected.
      </Notice>
    );
  }
}
