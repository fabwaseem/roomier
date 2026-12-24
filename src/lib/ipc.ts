// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { Channel } from "@tauri-apps/api/core";
import { commands } from "./bindings";

export type * from "./bindings";
export { commands as api };

/** Commands reject with `{ message }`; anything else is a fault of our own. */
export function messageOf(e: unknown): string {
  if (typeof e === "object" && e !== null && "message" in e && typeof e.message === "string")
    return e.message;
  if (typeof e === "string") return e;
  return "Something went wrong. Try again.";
}

export function channel<T>(onMessage: (m: T) => void): Channel<T> {
  const c = new Channel<T>();
  c.onmessage = onMessage;
  return c;
}
