import { describe, expect, it } from "vitest";
import { resolvePreviewRange } from "../previewRange";

describe("resolvePreviewRange", () => {
  it("returns null when disabled, missing, or empty", () => {
    expect(resolvePreviewRange(null, 5)).toBeNull();
    expect(resolvePreviewRange({ fps: 30 }, 5)).toBeNull();
    expect(
      resolvePreviewRange(
        { fps: 30, previewRange: { enabled: false, start: 30, end: 60 } },
        5
      )
    ).toBeNull();
    expect(
      resolvePreviewRange(
        { fps: 30, previewRange: { enabled: true, start: 60, end: 60 } },
        5
      )
    ).toBeNull();
    expect(
      resolvePreviewRange(
        { fps: 30, previewRange: { enabled: true, start: 60, end: 30 } },
        5
      )
    ).toBeNull();
  });

  it("converts frame numbers to seconds using manifest fps", () => {
    expect(
      resolvePreviewRange(
        { fps: 30, previewRange: { enabled: true, start: 30, end: 150 } },
        10
      )
    ).toEqual({ start: 1, end: 5 });
    expect(
      resolvePreviewRange(
        { fps: 24, previewRange: { enabled: true, start: 0, end: 48 } },
        10
      )
    ).toEqual({ start: 0, end: 2 });
  });

  it("clamps to timeline duration and falls back to 30 fps", () => {
    expect(
      resolvePreviewRange(
        {
          fps: Number.NaN,
          previewRange: { enabled: true, start: 30, end: 900 },
        },
        5
      )
    ).toEqual({ start: 1, end: 5 });
    expect(
      resolvePreviewRange(
        { fps: 30, previewRange: { enabled: true, start: 300, end: 600 } },
        5
      )
    ).toBeNull();
  });
});
