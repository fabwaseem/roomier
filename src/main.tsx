// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import "@fontsource-variable/source-serif-4/wght-italic.css";
import "./styles/overpass.css";
import "./styles/tokens.css";
import { QueryClientProvider } from "@tanstack/react-query";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { MotionConfig } from "motion/react";
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { TipProvider } from "@/components/ui";
import { App } from "@/features/shell/App";
import { client } from "@/lib/actions";

const root = document.getElementById("root");
if (root)
  createRoot(root).render(
    <StrictMode>
      <QueryClientProvider client={client}>
        <MotionConfig reducedMotion="user">
          <TipProvider delay={450}>
            <App />
          </TipProvider>
        </MotionConfig>
      </QueryClientProvider>
    </StrictMode>,
  );

// The window starts hidden so that no unpainted frame is seen. The fonts are
// local, so this waits a moment at most.
void Promise.race([document.fonts.ready, new Promise((r) => setTimeout(r, 400))]).then(() =>
  requestAnimationFrame(() => void getCurrentWindow().show()),
);
