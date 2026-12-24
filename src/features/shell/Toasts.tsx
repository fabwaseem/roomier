// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { X } from "@phosphor-icons/react";
import { motion } from "motion/react";
import { useApp } from "@/lib/store";

/** Messages have a strip of their own, so they never cover what is on the page. */
export function Toasts() {
  const { toasts, dismiss } = useApp();
  return (
    <div role="status" aria-live="polite" className="flex shrink-0 flex-col divide-y divide-line-2">
      {toasts.map((t) => (
        <motion.div
          key={t.id}
          initial={{ opacity: 0 }}
          animate={{ opacity: 1 }}
          transition={{ duration: 0.14, ease: "easeOut" }}
          className="flex items-start gap-3 bg-ink py-2 pr-3 pl-5 text-paper"
        >
          <p className="selectable max-h-24 min-w-0 flex-1 overflow-y-auto [overflow-wrap:anywhere]">
            {t.text}
          </p>
          {t.action && (
            <button
              type="button"
              className="shrink-0 rounded-sm px-1.5 font-semibold underline underline-offset-2 hover:opacity-80"
              onClick={() => {
                t.action?.run();
                dismiss(t.id);
              }}
            >
              {t.action.label}
            </button>
          )}
          <button
            type="button"
            aria-label="Close message"
            className="shrink-0 rounded-sm p-0.5 hover:opacity-70"
            onClick={() => dismiss(t.id)}
          >
            <X size={14} />
          </button>
        </motion.div>
      ))}
    </div>
  );
}
