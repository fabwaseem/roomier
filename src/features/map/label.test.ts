// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { expect, test } from "vitest";
import { fitText, stack } from "./label";

const measure = (t: string) => t.length * 6;

test("short names stay on one line", () => {
  expect(stack(measure, "notes.txt", 60)).toEqual(["notes.txt"]);
});

test("long names break between words", () => {
  expect(stack(measure, "Harbour at night.mkv", 72)).toEqual(["Harbour at", "night.mkv"]);
  expect(stack(measure, "linux-desktop.iso", 72)).toEqual(["linux-", "desktop.iso"]);
});

test("an extension is not left alone on the second line", () => {
  expect(stack(measure, "A001_C0047.mov", 66)).toEqual(["A001_", "C0047.mov"]);
});

test("a shortened name does not end in punctuation", () => {
  expect(fitText(measure, "C0002.mov", 42)).toBe("C0002…");
});

test("one long word is split only if all of it then fits", () => {
  expect(stack(measure, "abcdefghijklmnop", 60)).toEqual(["abcdefghij", "klmnop"]);
  expect(stack(measure, "abcdefghijklmnopqrstuvwxyz", 60)).toEqual(["abcdefghi…"]);
});

test("no line is wider than its cell", () => {
  for (let width = 0; width < 200; width += 7)
    for (const name of ["Annual report, final (2).docx", "docker_data.vhdx", "船 ⛴ Fähre.txt", ""])
      for (const line of [...stack(measure, name, width), fitText(measure, name, width)])
        expect(measure(line)).toBeLessThanOrEqual(width);
});
