// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { expect, test } from "vitest";
import { PAGES } from "@/features/shell/Rail";

test("the programs page is offered on Windows only", () => {
  expect(PAGES.some((p) => p.page === "programs")).toBe(false);
  expect(PAGES[0]?.page).toBe("map");
});
