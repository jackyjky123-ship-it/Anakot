import { describe, expect, it } from "vitest";
import {
  DEFAULT_CLIP_TRANSFORM,
  TRACK_KIND_ORDER,
  type Clip,
  type ProjectManifest,
  type Track,
} from "../../../types/project";
import {
  clientPointToCanvasPoint,
  computeFittedCanvasRect,
  getClipTransformedCorners,
  hitTestSelectObject,
  isPointSelectionGesture,
  isSelectableVisualClip,
  rectIntersectsPolygon,
  sortSelectableVisualClipsTopDown,
} from "../selectObjectGeometry";

function makeManifest(clips: Clip[], trackOverrides?: Partial<Track>[]): ProjectManifest {
  const tracks: Track[] = TRACK_KIND_ORDER.map((kind, index) => ({
    id:
      kind === "motion_gfx"
        ? "track-motion"
        : kind === "b_cut"
          ? "track-bcut"
          : kind === "a_cut"
            ? "track-acut"
            : "track-voice",
    kind,
    name: kind,
    muted: false,
    hidden: false,
    locked: false,
    order: index,
    channel: TRACK_KIND_ORDER.length - index,
    ...(trackOverrides?.[index] ?? {}),
  }));
  return {
    version: "1.0.0",
    id: "proj-geom",
    name: "Geometry Test",
    rootDir: "/tmp/geom",
    width: 1920,
    height: 1080,
    fps: 30,
    tracks,
    clips,
    templates: [],
    createdAt: "2026-12-27T00:00:00Z",
    updatedAt: "2026-12-27T00:00:00Z",
  };
}

function makeClip(overrides: Partial<Clip> & { id: string }): Clip {
  return {
    trackId: "track-bcut",
    kind: "b_cut",
    name: `Clip ${overrides.id}`,
    timelineStart: 0,
    duration: 5,
    sourceIn: 0,
    transform: { ...DEFAULT_CLIP_TRANSFORM },
    volume: 1,
    ...overrides,
  };
}

describe("selectObjectGeometry", () => {
  it("converts client CSS coordinates to canvas coordinates accounting for scale and letterboxing", () => {
    const direct = clientPointToCanvasPoint(
      580,
      320,
      { left: 100, top: 50, width: 960, height: 540 },
      1920,
      1080
    );
    expect(direct.x).toBeCloseTo(960);
    expect(direct.y).toBeCloseTo(540);

    // Letterboxed 16:9 inside a square 1000x1000 container (height = 562.5, top offset = 218.75)
    const fitted = computeFittedCanvasRect(
      { left: 0, top: 0, width: 1000, height: 1000 },
      1920,
      1080
    );
    expect(fitted.width).toBeCloseTo(1000);
    expect(fitted.height).toBeCloseTo(562.5);
    expect(fitted.top).toBeCloseTo(218.75);

    const center = clientPointToCanvasPoint(
      500,
      500,
      { left: 0, top: 0, width: 1000, height: 1000 },
      1920,
      1080,
      { letterboxed: true }
    );
    expect(center.x).toBeCloseTo(960);
    expect(center.y).toBeCloseTo(540);
  });

  it("distinguishes tiny drag point clicks from marquee drags", () => {
    expect(isPointSelectionGesture({ x: 100, y: 100 }, { x: 102, y: 101 })).toBe(true);
    expect(isPointSelectionGesture({ x: 100, y: 100 }, { x: 120, y: 115 })).toBe(false);
  });

  it("excludes hidden, sound, adjustment, effect, and meta strips while keeping motion/visual strips", () => {
    const motion = makeClip({
      id: "m1",
      trackId: "track-motion",
      kind: "motion_gfx",
      stripType: "motion",
      motionModule: "motion/title.ts",
    });
    const voice = makeClip({
      id: "v1",
      trackId: "track-voice",
      kind: "voice",
      stripType: "sound",
    });
    const adj = makeClip({
      id: "a1",
      trackId: "track-bcut",
      kind: "b_cut",
      stripType: "adjustment",
    });
    const eff = makeClip({
      id: "e1",
      trackId: "track-bcut",
      kind: "b_cut",
      stripType: "effect",
    });
    const meta = makeClip({
      id: "meta1",
      trackId: "track-bcut",
      kind: "b_cut",
      stripType: "meta",
    });
    const hiddenClip = makeClip({
      id: "hidden1",
      trackId: "track-acut",
      kind: "a_cut",
      stripType: "movie",
    });
    const manifest = makeManifest(
      [motion, voice, adj, eff, meta, hiddenClip],
      [{}, {}, { hidden: true }, {}]
    );

    expect(isSelectableVisualClip(motion, manifest)).toBe(true);
    expect(isSelectableVisualClip(voice, manifest)).toBe(false);
    expect(isSelectableVisualClip(adj, manifest)).toBe(false);
    expect(isSelectableVisualClip(eff, manifest)).toBe(false);
    expect(isSelectableVisualClip(meta, manifest)).toBe(false);
    expect(isSelectableVisualClip(hiddenClip, manifest)).toBe(false);
  });

  it("intersects transformed (translated, scaled, rotated) clips and picks topmost by channel then order", () => {
    const lowerClip = makeClip({
      id: "lower",
      trackId: "track-acut",
      kind: "a_cut",
      name: "Background",
      transform: { x: 0, y: 0, scale: 0.4, rotation: 0, opacity: 1 },
    });
    const upperMotion = makeClip({
      id: "upper",
      trackId: "track-motion",
      kind: "motion_gfx",
      stripType: "motion",
      name: "Hero Title",
      motionModule: "motion/hero.ts",
      transform: { x: 300, y: 0, scale: 0.25, rotation: 45, opacity: 1 },
    });
    const manifest = makeManifest([lowerClip, upperMotion]);

    const sorted = sortSelectableVisualClipsTopDown(manifest, 1);
    expect(sorted.map((c) => c.id)).toEqual(["upper", "lower"]);

    // Verify rotated corners intersect a marquee touching the upper motion clip.
    const corners = getClipTransformedCorners(upperMotion, 1, 1920, 1080);
    expect(
      rectIntersectsPolygon({ x: 1200, y: 500, width: 120, height: 120 }, corners)
    ).toBe(true);
    expect(
      rectIntersectsPolygon({ x: 0, y: 0, width: 50, height: 50 }, corners)
    ).toBe(false);

    // Marquee overlapping both picks upperMotion (higher channel).
    const hitBoth = hitTestSelectObject(manifest, 1, 1920, 1080, {
      start: { x: 800, y: 400 },
      end: { x: 1300, y: 650 },
      isPoint: false,
    });
    expect(hitBoth).toEqual({
      clipId: "upper",
      name: "Hero Title",
      stripType: "motion",
      trackId: "track-motion",
      trackName: "motion_gfx",
      motionModule: "motion/hero.ts",
    });

    // Point hit on left side of lowerClip (outside upperMotion) picks lowerClip.
    const hitLower = hitTestSelectObject(manifest, 1, 1920, 1080, {
      start: { x: 700, y: 540 },
      end: { x: 700, y: 540 },
      isPoint: true,
    });
    expect(hitLower?.clipId).toBe("lower");

    // Marquee in empty top-left corner misses all scaled clips.
    const miss = hitTestSelectObject(manifest, 1, 1920, 1080, {
      start: { x: 10, y: 10 },
      end: { x: 60, y: 60 },
      isPoint: false,
    });
    expect(miss).toBeNull();
  });

  it("accounts for clip crop (left/right/top/bottom) in bounding corners, point hits, and marquee hits", () => {
    const croppedClip = makeClip({
      id: "cropped-right",
      trackId: "track-bcut",
      kind: "b_cut",
      name: "Right Half Only",
      // Crops away the left 50% and top 50% -> only bottom-right quadrant [960..1920] x [540..1080] is visible
      crop: { left: 0.5, right: 0, top: 0.5, bottom: 0 },
    });
    const fullyCropped = makeClip({
      id: "cropped-empty",
      trackId: "track-motion",
      kind: "motion_gfx",
      stripType: "motion",
      name: "Fully Cropped",
      crop: { left: 0.6, right: 0.5, top: 0, bottom: 0 },
    });
    const manifest = makeManifest([croppedClip, fullyCropped]);

    expect(getClipTransformedCorners(fullyCropped, 1, 1920, 1080)).toEqual([]);

    const corners = getClipTransformedCorners(croppedClip, 1, 1920, 1080);
    expect(corners).toEqual([
      { x: 960, y: 540 },
      { x: 1920, y: 540 },
      { x: 1920, y: 1080 },
      { x: 960, y: 1080 },
    ]);

    // Click in cropped-away top-left quadrant misses
    expect(
      hitTestSelectObject(manifest, 1, 1920, 1080, {
        start: { x: 300, y: 200 },
        end: { x: 300, y: 200 },
        isPoint: true,
      })
    ).toBeNull();

    // Marquee in cropped-away left half misses
    expect(
      hitTestSelectObject(manifest, 1, 1920, 1080, {
        start: { x: 100, y: 600 },
        end: { x: 800, y: 900 },
        isPoint: false,
      })
    ).toBeNull();

    // Click inside visible bottom-right quadrant hits croppedClip
    expect(
      hitTestSelectObject(manifest, 1, 1920, 1080, {
        start: { x: 1400, y: 800 },
        end: { x: 1400, y: 800 },
        isPoint: true,
      })?.clipId
    ).toBe("cropped-right");
  });
});
