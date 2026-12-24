// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import type { Evidence, Owner } from "@/lib/ipc";

/** How sure Roomier is, and why. */
export const EVIDENCE: Record<Evidence, { short: string; long: string }> = {
  installFolder: { short: "Installed here", long: "Windows lists this as its install folder." },
  iconFolder: { short: "Its icon is here", long: "Windows takes the program's icon from this folder." },
  storeData: { short: "Store app data", long: "Windows set this folder aside for the app." },
  knownFolder: { short: "Known folder", long: "This program is known to keep files here." },
  projectOutput: { short: "Made by a project", long: "It is build output or packages of a project." },
  programName: { short: "Likely, by its name", long: "Likely, because the folder has the program's name." },
  publisherName: {
    short: "Likely, by publisher",
    long: "Likely, because the folder has the publisher's name.",
  },
};

/** One line that names the program and the reason for naming it. */
export function Belongs({ owner, className }: { owner: Owner; className?: string }) {
  return (
    <p className={className}>
      Belongs to <span className="font-semibold">{owner.name}</span>.{" "}
      <span className="text-ink-2">{EVIDENCE[owner.evidence].long}</span>
    </p>
  );
}
