// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { describe, expect, it } from "vitest";
import { Cells, FILE, FOLDER, gridFor, gridRef, neighbour, scaleSquare } from "./cells";

function make(rows: [number, number, number, number, number, number, number][]): Cells {
  const buf = new ArrayBuffer(rows.length * 24);
  const v = new DataView(buf);
  rows.forEach(([x, y, w, h, id, depth, kind], i) => {
    [x, y, w, h].forEach((n, k) => {
      v.setFloat32(i * 24 + k * 4, n, true);
    });
    v.setUint32(i * 24 + 16, id, true);
    v.setUint8(i * 24 + 21, depth);
    v.setUint8(i * 24 + 22, kind);
  });
  return new Cells(buf);
}

describe("map cells", () => {
  const c = make([
    [0, 0, 100, 100, 7, 0, FOLDER],
    [100, 0, 50, 100, 8, 0, FILE],
    [2, 17, 50, 80, 9, 1, FILE],
  ]);
  it("finds the deepest cell", () => {
    expect(c.id(c.at(10, 50))).toBe(9);
    expect(c.id(c.at(10, 5))).toBe(7);
    expect(c.id(c.at(120, 5))).toBe(8);
    expect(c.at(500, 5)).toBe(-1);
  });
  it("moves with arrow keys", () => {
    expect(neighbour(c, 0, "right")).toBe(1);
    expect(neighbour(c, 1, "left")).toBe(0);
    expect(neighbour(c, 0, "up")).toBe(-1);
  });
  it("names grid squares", () => {
    const g = gridFor(1040, 650);
    expect(g).toEqual({ columns: 8, rows: 5 });
    expect(gridRef(0, 0, 1040, 650, g)).toBe("A1");
    expect(gridRef(1040, 650, 1040, 650, g)).toBe("H5");
  });
  it("picks a round scale", () => {
    const s = scaleSquare(1024 ** 3 / 900, 36);
    expect(s).toEqual({ bytes: 1024 ** 3, side: 30 });
    expect(scaleSquare(0, 36)).toBeNull();
    expect(scaleSquare(Number.NaN, 36)).toBeNull();
  });
});
