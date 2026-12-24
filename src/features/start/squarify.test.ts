// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { expect, it } from "vitest";
import { squarify } from "./squarify";

it("fills the area in proportion", () => {
  const t = squarify([6, 3, 1, 0].map((v) => ({ item: v, value: v })));
  expect(t).toHaveLength(3);
  for (const c of t) expect((c.w * c.h) / 1000).toBeCloseTo(c.item, 5);
  expect(squarify([])).toEqual([]);
});
