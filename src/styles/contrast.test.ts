// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import fs from "node:fs";
import { expect, test } from "vitest";

const css = fs.readFileSync("src/styles/tokens.css", "utf8");
const dark = css.indexOf(":root[data");
const colours = (part: string) =>
  Object.fromEntries([...part.matchAll(/--([\w-]+): (#[0-9a-f]{6})/gi)].map((m) => [m[1], m[2]])) as Record<
    string,
    string
  >;
const light = (hex: string) => {
  const [r = 0, g = 0, b = 0] = [1, 3, 5].map((i) => {
    const v = Number.parseInt(hex.slice(i, i + 2), 16) / 255;
    return v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
};
const contrast = (a: string, b: string) => {
  const [hi = 0, lo = 0] = [light(a), light(b)].sort((x, y) => y - x);
  return (hi + 0.05) / (lo + 0.05);
};

test.each([
  ["light", colours(css.slice(css.indexOf(":root {"), dark))],
  ["dark", colours(css.slice(dark, css.indexOf("@layer base")))],
])("text and control edges in the %s theme meet WCAG AA", (_, t) => {
  const grounds = ["paper", "margin", "raised", "hover", "mark-wash"];
  const pairs: [string, string, number][] = [
    ...["ink", "ink-2", "contour", "mark"].flatMap((f) =>
      grounds.map((g): [string, string, number] => [f, g, 4.5]),
    ),
    ["on-mark", "mark", 4.5],
    ...Object.keys(t)
      .filter((k) => k.startsWith("t-"))
      .map((k): [string, string, number] => ["ink", k, 4.5]),
    ...["paper", "margin", "raised"].map((g): [string, string, number] => ["line-2", g, 3]),
  ];
  const low = pairs.filter(([f, g, least]) => !(contrast(t[f] ?? "", t[g] ?? "") >= least));
  expect(low).toEqual([]);
});

type Rgb = [number, number, number];
const linear = (hex: string): Rgb =>
  [1, 3, 5].map((i) => {
    const v = Number.parseInt(hex.slice(i, i + 2), 16) / 255;
    return v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4;
  }) as Rgb;
const times = (m: Rgb[], [r, g, b]: Rgb): Rgb => m.map(([x, y, z]) => x * r + y * g + z * b) as Rgb;
const oklab = (c: Rgb): Rgb =>
  times(
    [
      [0.2104542553, 0.793617785, -0.0040720468],
      [1.9779984951, -2.428592205, 0.4505937099],
      [0.0259040371, 0.7827717662, -0.808675766],
    ],
    times(
      [
        [0.4122214708, 0.5363325363, 0.0514459929],
        [0.2119034982, 0.6806995451, 0.1073969566],
        [0.0883024619, 0.2817188376, 0.6299787005],
      ],
      c.map((v) => Math.max(0, v)) as Rgb,
    ).map(Math.cbrt) as Rgb,
  );
// Full colour blindness of each kind, after Machado, Oliveira and Fernandes (2009).
const SIGHT: Record<string, Rgb[]> = {
  usual: [
    [1, 0, 0],
    [0, 1, 0],
    [0, 0, 1],
  ],
  protanopia: [
    [0.152286, 1.052583, -0.204868],
    [0.114503, 0.786281, 0.099216],
    [-0.003882, -0.048116, 1.051998],
  ],
  deuteranopia: [
    [0.367322, 0.860646, -0.227968],
    [0.280085, 0.672501, 0.047413],
    [-0.01182, 0.04294, 0.968881],
  ],
  tritanopia: [
    [1.255528, -0.076749, -0.178779],
    [-0.078411, 0.930809, 0.147602],
    [0.004733, 0.691367, 0.3039],
  ],
};

test.each(
  Object.entries(SIGHT).flatMap(([sight, m]) => [
    [sight, "light", m, colours(css.slice(css.indexOf(":root {"), dark))] as const,
    [sight, "dark", m, colours(css.slice(dark, css.indexOf("@layer base")))] as const,
  ]),
)("file types stay apart with %s sight in the %s theme", (_, __, m, t) => {
  const tints = Object.entries(t)
    .filter(([k]) => k.startsWith("t-"))
    .map(([k, hex]) => [k, oklab(times(m, linear(hex)))] as const);
  expect(tints).toHaveLength(10);
  // About 0.02 is just visible between neighbouring areas.
  const close = tints.flatMap(([a, x], i) =>
    tints
      .slice(i + 1)
      .flatMap(([b, y]) => (Math.hypot(x[0] - y[0], x[1] - y[1], x[2] - y[2]) < 0.05 ? [`${a} ${b}`] : [])),
  );
  expect(close).toEqual([]);
});
