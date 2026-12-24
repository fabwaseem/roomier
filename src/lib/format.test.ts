// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { describe, expect, it } from "vitest";
import { ago, bytes, duration, percent } from "./format";

describe("format", () => {
  it("writes sizes", () => {
    expect(bytes(0)).toBe("0 B");
    expect(bytes(1023)).toBe("1023 B");
    expect(bytes(1024)).toBe("1.00 KB");
    expect(bytes(1023.9 * 1024)).toBe("1.00 MB");
    expect(bytes(5.5 * 1024 ** 3)).toBe("5.50 GB");
    expect(bytes(128 * 1024 ** 4)).toBe("128 TB");
  });
  it("writes ages", () => {
    const now = 1_800_000_000_000;
    const d = 86_400_000;
    expect(ago(now, now)).toBe("today");
    expect(ago(now - 12 * d, now)).toBe("12 days ago");
    expect(ago(now - 200 * d, now)).toBe("7 months ago");
    expect(ago(now - 800 * d, now)).toBe("2 years ago");
    expect(ago(0, now)).toBe("Unknown");
  });
  it("writes shares and times", () => {
    expect(percent(1, 0)).toBe("0%");
    expect(percent(1, 100_000)).toBe("<0.1%");
    expect(percent(50, 100)).toBe("50%");
    expect(duration(400)).toBe("under a second");
    expect(duration(61_000)).toBe("1 min 1 s");
  });
});
