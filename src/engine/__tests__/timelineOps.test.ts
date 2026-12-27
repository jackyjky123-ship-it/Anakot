import { describe, expect, it } from "vitest";
import {
  MIN_CLIP_DURATION,
  deleteClips,
  getTimelineDuration,
  moveClip,
  moveClipsBatch,
  removeKeyframe,
  retimeKeyframe,
  splitClipAtTime,
  trimClipEdge,
  upsertKeyframe,
} from "../timelineOps";
import { evaluateKeyframes, resolveClipStateAtTime } from "../keyframes";
import { channelOfTrack } from "../normalizeManifest";
import {
  DEFAULT_CLIP_TRANSFORM,
  TRACK_KIND_ORDER,
  type Clip,
  type EasingType,
  type Keyframe,
  type ProjectManifest,
  type Track,
} from "../../types/project";

function kf(
  id: string,
  time: number,
  value: number,
  easing: EasingType = "linear"
): Keyframe {
  return { id, time, value, easing };
}

function makeClip(overrides: Partial<Clip> = {}): Clip {
  return {
    id: "clip-1",
    trackId: "track-bcut",
    kind: "b_cut",
    name: "Clip 1",
    timelineStart: 2,
    duration: 4,
    sourceIn: 1,
    sourceDuration: 10,
    transform: { ...DEFAULT_CLIP_TRANSFORM },
    volume: 1,
    ...overrides,
  };
}

describe("MIN_CLIP_DURATION", () => {
  it("is 0.05 seconds", () => {
    expect(MIN_CLIP_DURATION).toBe(0.05);
  });
});

describe("splitClipAtTime", () => {
  it("splits at a valid timeline time with correct positions, sourceIn and new id", () => {
    const clip = makeClip({ timelineStart: 2, duration: 4, sourceIn: 1 });
    const clips = [clip];
    const snapshot = JSON.stringify(clips);
    const result = splitClipAtTime(clips, clip.id, 3.5);

    expect(result.leftId).toBe("clip-1");
    expect(result.rightId).toBeTruthy();
    expect(result.rightId).not.toBe("clip-1");
    expect(result.clips).toHaveLength(2);

    const [left, right] = result.clips;
    expect(left.id).toBe("clip-1");
    expect(left.timelineStart).toBe(2);
    expect(left.duration).toBe(1.5);
    expect(left.sourceIn).toBe(1);

    expect(right.id).toBe(result.rightId);
    expect(right.timelineStart).toBe(3.5);
    expect(right.duration).toBe(2.5);
    expect(right.sourceIn).toBe(2.5);

    // Input not mutated
    expect(JSON.stringify(clips)).toBe(snapshot);
  });

  it("keeps motion_gfx sourceIn unchanged on split", () => {
    const clip = makeClip({ kind: "motion_gfx", trackId: "track-motion", sourceIn: 0 });
    const result = splitClipAtTime([clip], clip.id, 4);
    expect(result.rightId).toBeTruthy();
    expect(result.clips[1].sourceIn).toBe(0);
  });

  it("is a safe no-op within MIN_CLIP_DURATION of start/end or outside", () => {
    const clip = makeClip({ timelineStart: 2, duration: 4 });
    const clips = [clip];
    for (const atTime of [
      2,
      2.02,
      1,
      6,
      5.99,
      5.98,
      Number.NaN,
    ]) {
      const result = splitClipAtTime(clips, clip.id, atTime);
      expect(result.clips).toBe(clips);
      expect(result.leftId).toBeUndefined();
      expect(result.rightId).toBeUndefined();
    }
  });

  it("is a no-op for unknown clip ids", () => {
    const clips = [makeClip()];
    const result = splitClipAtTime(clips, "missing", 3);
    expect(result.clips).toBe(clips);
    expect(result.rightId).toBeUndefined();
  });

  it("partitions keyframes with boundary keyframes preserving animation continuity", () => {
    const clip = makeClip({
      timelineStart: 0,
      duration: 4,
      sourceIn: 0,
      keyframes: {
        opacity: [
          kf("k0", 0, 0, "linear"),
          kf("k1", 4, 1, "linear"),
        ],
        x: [
          kf("x0", 0, 0),
          kf("x1", 1, 100),
          kf("x2", 3, 300),
        ],
      },
    });
    const result = splitClipAtTime([clip], clip.id, 2);
    expect(result.rightId).toBeTruthy();
    const [left, right] = result.clips;

    // Left keeps original keyframes before split + boundary at 2
    const leftOpacity = left.keyframes?.opacity ?? [];
    expect(leftOpacity.map((k) => k.time)).toEqual([0, 2]);
    expect(leftOpacity[1].value).toBeCloseTo(0.5, 6);

    // Right shifts future keyframes and starts with boundary keyframe at 0
    const rightOpacity = right.keyframes?.opacity ?? [];
    expect(rightOpacity.map((k) => k.time)).toEqual([0, 2]);
    expect(rightOpacity[0].value).toBeCloseTo(0.5, 6);
    expect(rightOpacity[1].id).toBe("k1");
    expect(rightOpacity[1].value).toBe(1);

    // Same animated value at split boundary in both halves
    const leftEnd = resolveClipStateAtTime(left, left.duration);
    const rightStart = resolveClipStateAtTime(right, 0);
    expect(leftEnd.transform.opacity).toBeCloseTo(rightStart.transform.opacity, 6);
    expect(leftEnd.transform.x).toBeCloseTo(rightStart.transform.x, 6);
    expect(rightStart.transform.opacity).toBeCloseTo(0.5, 6);
    expect(rightStart.transform.x).toBeCloseTo(200, 6);

    // x keyframes: left keeps x0 + x1 plus boundary at 2; right starts with
    // a boundary at 0 (value 200) and retains x2 shifted to time 1.
    expect(left.keyframes?.x?.map((k) => k.time)).toEqual([0, 1, 2]);
    expect(left.keyframes?.x?.some((k) => k.id === "x1" && k.time === 1)).toBe(
      true
    );
    expect(right.keyframes?.x?.map((k) => k.time)).toEqual([0, 1]);
    expect(right.keyframes?.x?.some((k) => k.id === "x2" && k.time === 1)).toBe(
      true
    );
    expect(right.keyframes?.x?.[0].value).toBeCloseTo(200, 6);
  });

  it("handles a keyframe exactly at the split point without duplicating ids", () => {
    const clip = makeClip({
      timelineStart: 0,
      duration: 4,
      keyframes: {
        scale: [
          kf("s0", 0, 1),
          kf("sSplit", 2, 2),
          kf("sEnd", 4, 3),
        ],
      },
    });
    const result = splitClipAtTime([clip], clip.id, 2);
    const [left, right] = result.clips;
    expect(left.keyframes?.scale?.map((k) => [k.id, k.time])).toEqual([
      ["s0", 0],
      ["sSplit", 2],
    ]);
    const rightScale = right.keyframes?.scale ?? [];
    expect(rightScale.map((k) => k.time)).toEqual([0, 2]);
    expect(rightScale[0].value).toBe(2);
    expect(rightScale[0].id).not.toBe("sSplit");
    expect(rightScale[1].id).toBe("sEnd");
  });

  it("respects multi-clip ordering and generates unique right ids", () => {
    const a = makeClip({ id: "a", timelineStart: 0, duration: 3, sourceIn: 0 });
    const b = makeClip({ id: "b", timelineStart: 4, duration: 2, sourceIn: 0 });
    const result = splitClipAtTime([a, b], "a", 1);
    expect(result.clips.map((c) => c.id)).toEqual(["a", result.rightId, "b"]);
    expect(result.rightId).not.toBe("b");
  });
});

describe("deleteClips", () => {
  it("removes matching clips and leaves others untouched", () => {
    const a = makeClip({ id: "a" });
    const b = makeClip({ id: "b" });
    const c = makeClip({ id: "c" });
    const result = deleteClips([a, b, c], ["a", "c", "missing"]);
    expect(result).toEqual([b]);
  });

  it("returns the original array when no ids supplied", () => {
    const clips = [makeClip()];
    expect(deleteClips(clips, [])).toBe(clips);
  });
});

describe("trimClipEdge", () => {
  it("trims start: updates timelineStart, duration, sourceIn and shifts keyframes", () => {
    const clip = makeClip({
      timelineStart: 2,
      duration: 4,
      sourceIn: 1,
      keyframes: {
        opacity: [kf("k0", 0, 0), kf("k1", 1, 1), kf("k2", 3, 0.5)],
      },
    });
    const snapshot = JSON.stringify(clip);
    const trimmed = trimClipEdge(clip, "start", 2.5);
    expect(trimmed.timelineStart).toBe(2.5);
    expect(trimmed.duration).toBe(3.5);
    expect(trimmed.sourceIn).toBe(1.5);
    // old keyframes 0, 1, 3 shift by -0.5 to -0.5, 0.5, 2.5; first clamps to 0
    expect(trimmed.keyframes?.opacity?.map((k) => k.time)).toEqual([
      0, 0.5, 2.5,
    ]);
    expect(trimmed.keyframes?.opacity?.map((k) => k.id)).toEqual([
      "k0",
      "k1",
      "k2",
    ]);
    expect(JSON.stringify(clip)).toBe(snapshot);
  });

  it("trim start clamps to min duration, non-negative sourceIn and timelineStart >= 0", () => {
    const clip = makeClip({ timelineStart: 1, duration: 3, sourceIn: 0.5 });
    // Requested near clip end -> min duration
    const nearEnd = trimClipEdge(clip, "start", 100);
    expect(nearEnd.duration).toBeCloseTo(MIN_CLIP_DURATION, 9);
    // Requested before timeline zero / sourceIn limit
    const tooEarly = trimClipEdge(clip, "start", -5);
    // oldStart - sourceIn = 0.5, so sourceIn cannot go below 0
    expect(tooEarly.timelineStart).toBe(0.5);
    expect(tooEarly.sourceIn).toBe(0);
    expect(tooEarly.duration).toBe(3.5);
  });

  it("trim start respects sourceIn zero floor when timelineStart allows earlier extension", () => {
    const clip = makeClip({ timelineStart: 5, duration: 2, sourceIn: 1, sourceDuration: 5 });
    const trimmed = trimClipEdge(clip, "start", 0);
    // lower bound = oldStart - sourceIn = 4
    expect(trimmed.timelineStart).toBe(4);
    expect(trimmed.sourceIn).toBe(0);
    expect(trimmed.duration).toBe(3);
  });

  it("trim end clamps to min duration and sourceDuration upper bound", () => {
    const clip = makeClip({
      timelineStart: 2,
      duration: 3,
      sourceIn: 1,
      sourceDuration: 5,
    });
    // sourceDuration - sourceIn = 4, clip currently 3 -> can extend up to 4
    const extended = trimClipEdge(clip, "end", 10);
    expect(extended.duration).toBe(4);
    expect(extended.timelineStart).toBe(2);
    expect(extended.sourceIn).toBe(1);

    const shrunk = trimClipEdge(clip, "end", 2.01);
    expect(shrunk.duration).toBeCloseTo(MIN_CLIP_DURATION, 9);

    // Clamps keyframes to new duration
    const withKf = makeClip({
      timelineStart: 0,
      duration: 4,
      keyframes: { x: [kf("x1", 1, 5), kf("x2", 3, 9)] },
    });
    const shorter = trimClipEdge(withKf, "end", 2);
    expect(shorter.duration).toBe(2);
    expect(shorter.keyframes?.x?.map((k) => k.time)).toEqual([1, 2]);
  });

  it("does not mutate input clip", () => {
    const clip = makeClip();
    const snapshot = JSON.stringify(clip);
    trimClipEdge(clip, "end", 1);
    trimClipEdge(clip, "start", 3);
    expect(JSON.stringify(clip)).toBe(snapshot);
  });
});

describe("moveClip", () => {
  it("moves to a non-negative timeline start without mutating input", () => {
    const clip = makeClip({ timelineStart: 2 });
    const snapshot = JSON.stringify(clip);
    expect(moveClip(clip, 5).timelineStart).toBe(5);
    expect(moveClip(clip, -3).timelineStart).toBe(0);
    expect(JSON.stringify(clip)).toBe(snapshot);
  });
});

describe("keyframe operations", () => {
  const base = makeClip({
    duration: 5,
    keyframes: {
      opacity: [kf("o2", 2, 1), kf("o1", 0, 0)],
    },
  });

  it("upsertKeyframe inserts sorted and replaces by id immutably", () => {
    const snapshot = JSON.stringify(base);
    const inserted = upsertKeyframe(base, "opacity", kf("oMid", 1, 0.5));
    expect(inserted.keyframes?.opacity?.map((k) => k.id)).toEqual([
      "o1",
      "oMid",
      "o2",
    ]);
    expect(inserted).not.toBe(base);

    const replaced = upsertKeyframe(
      inserted,
      "opacity",
      kf("oMid", 1.5, 0.75, "spring")
    );
    expect(replaced.keyframes?.opacity?.find((k) => k.id === "oMid")).toEqual(
      kf("oMid", 1.5, 0.75, "spring")
    );
    expect(replaced.keyframes?.opacity?.map((k) => k.time)).toEqual([
      0, 1.5, 2,
    ]);
    expect(JSON.stringify(base)).toBe(snapshot);
  });

  it("upsertKeyframe supports prop.* properties", () => {
    const next = upsertKeyframe(base, "prop.accentWidth", kf("p1", 0, 4));
    expect(next.keyframes?.["prop.accentWidth"]).toEqual([kf("p1", 0, 4)]);
  });

  it("removeKeyframe removes by id, deletes empty track, and does not mutate", () => {
    const snapshot = JSON.stringify(base);
    const removed = removeKeyframe(base, "opacity", "o1");
    expect(removed.keyframes?.opacity?.map((k) => k.id)).toEqual(["o2"]);

    const allRemoved = removeKeyframe(removed, "opacity", "o2");
    expect(allRemoved.keyframes).toBeUndefined();
    expect(JSON.stringify(base)).toBe(snapshot);
  });

  it("retimeKeyframe updates time and keeps array sorted immutably", () => {
    const snapshot = JSON.stringify(base);
    const retimed = retimeKeyframe(base, "opacity", "o1", 3);
    expect(retimed.keyframes?.opacity?.map((k) => [k.id, k.time])).toEqual([
      ["o2", 2],
      ["o1", 3],
    ]);
    expect(JSON.stringify(base)).toBe(snapshot);
  });
});

describe("getTimelineDuration", () => {
  it("returns 0 for empty clips", () => {
    expect(getTimelineDuration([])).toBe(0);
  });

  it("returns max timelineStart + duration", () => {
    const clips = [
      makeClip({ id: "a", timelineStart: 0, duration: 3 }),
      makeClip({ id: "b", timelineStart: 4, duration: 2.5 }),
      makeClip({ id: "c", timelineStart: 1, duration: 1 }),
    ];
    expect(getTimelineDuration(clips)).toBe(6.5);
  });
});

describe("cross-module split continuity", () => {
  it("evaluateKeyframes agrees across split boundary with easing", () => {
    const clip = makeClip({
      timelineStart: 0,
      duration: 4,
      keyframes: {
        x: [kf("a", 0, 0, "easeInOut"), kf("b", 4, 100, "linear")],
      },
    });
    const split = splitClipAtTime([clip], clip.id, 1.5);
    const [left, right] = split.clips;
    const leftValue = evaluateKeyframes(
      left.keyframes?.x ?? [],
      left.duration,
      0
    );
    const rightValue = evaluateKeyframes(
      right.keyframes?.x ?? [],
      0,
      0
    );
    expect(leftValue).toBeCloseTo(rightValue, 6);
  });
});

function makeBatchManifest(
  clips: Clip[],
  trackOverrides: Partial<Record<string, Partial<Track>>> = {}
): ProjectManifest {
  const ids: Record<string, string> = {
    motion_gfx: "track-motion",
    b_cut: "track-bcut",
    a_cut: "track-acut",
    voice: "track-voice",
  };
  const tracks: Track[] = TRACK_KIND_ORDER.map((kind, order) => {
    const id = ids[kind];
    return {
      id,
      kind,
      name: kind,
      muted: false,
      hidden: false,
      locked: false,
      order,
      channel: TRACK_KIND_ORDER.length - order,
      ...(trackOverrides[id] ?? {}),
    };
  });
  return {
    version: "1.0.0",
    id: "proj-batch",
    name: "Batch Move Test",
    rootDir: "/tmp/batch",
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

describe("moveClipsBatch", () => {
  it("moves a group preserving relative offsets when earliest clip clamps at 0", () => {
    const manifest = makeBatchManifest([
      makeClip({ id: "a", trackId: "track-bcut", timelineStart: 2, duration: 2 }),
      makeClip({ id: "b", trackId: "track-acut", kind: "a_cut", timelineStart: 5, duration: 2 }),
      makeClip({ id: "c", trackId: "track-motion", kind: "motion_gfx", timelineStart: 10, duration: 2 }),
    ]);
    const snapshot = JSON.stringify(manifest);

    const moved = moveClipsBatch(manifest, {
      clipIds: ["a", "b"],
      deltaSeconds: -4,
      overlapMode: "shuffle",
    });

    expect(moved.clips.find((c) => c.id === "a")?.timelineStart).toBeCloseTo(0, 6);
    expect(moved.clips.find((c) => c.id === "b")?.timelineStart).toBeCloseTo(3, 6);
    expect(moved.clips.find((c) => c.id === "c")?.timelineStart).toBeCloseTo(10, 6);
    expect(JSON.stringify(manifest)).toBe(snapshot);
  });

  it("keeps locked clips stationary in a mixed selection without corrupting unlocked offsets", () => {
    const manifest = makeBatchManifest([
      makeClip({ id: "locked", trackId: "track-acut", kind: "a_cut", timelineStart: 0.5, duration: 1, locked: true }),
      makeClip({ id: "u1", trackId: "track-bcut", timelineStart: 4, duration: 2 }),
      makeClip({ id: "u2", trackId: "track-motion", kind: "motion_gfx", timelineStart: 7, duration: 2 }),
    ]);

    const moved = moveClipsBatch(manifest, {
      clipIds: ["locked", "u1", "u2"],
      deltaSeconds: -5,
      overlapMode: "shuffle",
    });

    // Locked clip stays stationary at 0.5; unlocked group clamps using its own minStart (4 -> 0, 7 -> 3)
    expect(moved.clips.find((c) => c.id === "locked")?.timelineStart).toBeCloseTo(0.5, 6);
    expect(moved.clips.find((c) => c.id === "u1")?.timelineStart).toBeCloseTo(0, 6);
    expect(moved.clips.find((c) => c.id === "u2")?.timelineStart).toBeCloseTo(3, 6);
  });

  it("shifts channels clamped >= 1 and does not create tracks outside expand mode", () => {
    const manifest = makeBatchManifest([
      makeClip({ id: "a", trackId: "track-acut", kind: "a_cut", timelineStart: 0, duration: 2 }), // ch 2
      makeClip({ id: "b", trackId: "track-bcut", kind: "b_cut", timelineStart: 3, duration: 2 }), // ch 3
    ]);

    // Shift down by -5 -> clamps group delta to -1 (ch 1 and ch 2)
    const down = moveClipsBatch(manifest, {
      clipIds: ["a", "b"],
      deltaSeconds: 0,
      channelDelta: -5,
      overlapMode: "shuffle",
    });
    expect(down.tracks).toHaveLength(4);
    expect(down.clips.find((c) => c.id === "a")?.trackId).toBe("track-voice");
    expect(down.clips.find((c) => c.id === "b")?.trackId).toBe("track-acut");

    // Shift up by +5 -> clamps group delta to +1 (ch 3 and ch 4), no track created
    const up = moveClipsBatch(manifest, {
      clipIds: ["a", "b"],
      deltaSeconds: 0,
      channelDelta: 5,
      overlapMode: "shuffle",
    });
    expect(up.tracks).toHaveLength(4);
    expect(up.clips.find((c) => c.id === "a")?.trackId).toBe("track-bcut");
    expect(up.clips.find((c) => c.id === "b")?.trackId).toBe("track-motion");
  });

  it("falls back cleanly when destination track is locked while preserving horizontal movement", () => {
    const manifest = makeBatchManifest(
      [
        makeClip({ id: "a", trackId: "track-voice", kind: "voice", timelineStart: 0, duration: 2 }), // ch 1
        makeClip({ id: "b", trackId: "track-acut", kind: "a_cut", timelineStart: 3, duration: 2 }), // ch 2
      ],
      { "track-bcut": { locked: true } } // ch 3 is locked
    );

    const moved = moveClipsBatch(manifest, {
      clipIds: ["a", "b"],
      deltaSeconds: 2,
      channelDelta: 1, // would put b on locked ch 3
      overlapMode: "shuffle",
    });

    // Vertical shift falls back so relative channels stay intact and locked ch 3 is untouched
    expect(moved.clips.find((c) => c.id === "a")?.trackId).toBe("track-voice");
    expect(moved.clips.find((c) => c.id === "b")?.trackId).toBe("track-acut");
    // Horizontal movement still succeeds
    expect(moved.clips.find((c) => c.id === "a")?.timelineStart).toBeCloseTo(2, 6);
    expect(moved.clips.find((c) => c.id === "b")?.timelineStart).toBeCloseTo(5, 6);
    expect(moved.tracks).toHaveLength(4);
  });

  it("resolves shuffle collisions by pushing neighbors right and cascading without overlap", () => {
    const manifest = makeBatchManifest([
      makeClip({ id: "m1", trackId: "track-bcut", timelineStart: 0, duration: 2 }),
      makeClip({ id: "m2", trackId: "track-bcut", timelineStart: 3, duration: 2 }),
      makeClip({ id: "s1", trackId: "track-bcut", timelineStart: 5, duration: 3 }),
      makeClip({ id: "s2", trackId: "track-bcut", timelineStart: 8, duration: 2 }),
    ]);

    // Move [m1, m2] by +2 -> m1=[2,4], m2=[5,7]; s1=[5,8] collides with m2 -> pushed to [7,10], s2 cascades to [10,12]
    const moved = moveClipsBatch(manifest, {
      clipIds: ["m1", "m2"],
      deltaSeconds: 2,
      overlapMode: "shuffle",
    });

    expect(moved.clips.find((c) => c.id === "m1")?.timelineStart).toBeCloseTo(2, 6);
    expect(moved.clips.find((c) => c.id === "m2")?.timelineStart).toBeCloseTo(5, 6);
    expect(moved.clips.find((c) => c.id === "s1")?.timelineStart).toBeCloseTo(7, 6);
    expect(moved.clips.find((c) => c.id === "s2")?.timelineStart).toBeCloseTo(10, 6);
  });

  it("pushes a wide stationary clip past all moved clips when it cannot fit in the gap between them", () => {
    const manifest = makeBatchManifest([
      makeClip({ id: "m1", trackId: "track-bcut", timelineStart: 0, duration: 2 }),
      makeClip({ id: "m2", trackId: "track-bcut", timelineStart: 3, duration: 2 }),
      makeClip({ id: "wide", trackId: "track-bcut", timelineStart: 3, duration: 3 }),
    ]);

    // Move [m1, m2] by +2 -> m1=[2,4], m2=[5,7] (1s gap); wide=[3,6] (dur 3) overlaps m1 -> tries 4 ([4,7]) -> overlaps m2 -> jumps to [7,10]
    const moved = moveClipsBatch(manifest, {
      clipIds: ["m1", "m2"],
      deltaSeconds: 2,
      overlapMode: "shuffle",
    });

    expect(moved.clips.find((c) => c.id === "m1")?.timelineStart).toBeCloseTo(2, 6);
    expect(moved.clips.find((c) => c.id === "m2")?.timelineStart).toBeCloseTo(5, 6);
    expect(moved.clips.find((c) => c.id === "wide")?.timelineStart).toBeCloseTo(7, 6);
  });

  it("keeps locked stationary clips in place and routes pushed unlocked clips past them in shuffle mode", () => {
    const manifest = makeBatchManifest([
      makeClip({ id: "m", trackId: "track-bcut", timelineStart: 0, duration: 2 }),
      makeClip({ id: "s", trackId: "track-bcut", timelineStart: 4, duration: 2 }),
      makeClip({ id: "l", trackId: "track-bcut", timelineStart: 6, duration: 2, locked: true }),
    ]);

    // m moves to [3, 5], colliding with s=[4,6]. s pushes to 5 ([5,7]), which hits locked l=[6,8] -> skips to [8,10].
    const moved = moveClipsBatch(manifest, {
      clipIds: ["m"],
      deltaSeconds: 3,
      overlapMode: "shuffle",
    });

    expect(moved.clips.find((c) => c.id === "m")?.timelineStart).toBeCloseTo(3, 6);
    expect(moved.clips.find((c) => c.id === "l")?.timelineStart).toBeCloseTo(6, 6);
    expect(moved.clips.find((c) => c.id === "s")?.timelineStart).toBeCloseTo(8, 6);
  });

  it("resolves expand mode by moving colliding clips to nearest free channel and creates tracks only when needed", () => {
    const manifest = makeBatchManifest([
      makeClip({ id: "m", trackId: "track-motion", kind: "motion_gfx", timelineStart: 0, duration: 2 }), // ch 4 (topmost)
      makeClip({ id: "s", trackId: "track-motion", kind: "motion_gfx", timelineStart: 3, duration: 3 }), // ch 4
    ]);

    const moved = moveClipsBatch(manifest, {
      clipIds: ["m"],
      deltaSeconds: 3.5, // lands at [3.5, 5.5] colliding with s=[3,6] on ch 4
      overlapMode: "expand",
    });

    expect(moved.tracks.length).toBe(5);
    const relocated = moved.clips.find((c) => c.id === "m")!;
    const relocatedTrack = moved.tracks.find((t) => t.id === relocated.trackId)!;
    expect(channelOfTrack(relocatedTrack, moved.tracks)).toBe(5);
    expect(moved.clips.find((c) => c.id === "s")?.trackId).toBe("track-motion");
  });

  it("resolves overwrite mode by trimming, splitting, or dropping overlapped unlocked clips", () => {
    const manifest = makeBatchManifest([
      makeClip({ id: "m1", trackId: "track-bcut", timelineStart: 0, duration: 2 }),
      makeClip({ id: "m2", trackId: "track-bcut", timelineStart: 4, duration: 2 }),
      makeClip({ id: "bg", trackId: "track-bcut", timelineStart: 10, duration: 10 }),
      makeClip({ id: "covered", trackId: "track-acut", kind: "a_cut", timelineStart: 12, duration: 2 }),
      makeClip({ id: "m3", trackId: "track-acut", kind: "a_cut", timelineStart: 0, duration: 3 }),
    ]);

    // Move [m1, m2, m3] by +12 -> m1=[12,14], m2=[16,18] carve two holes in bg=[10,20]; m3=[12,15] covers "covered"=[12,14]
    const moved = moveClipsBatch(manifest, {
      clipIds: ["m1", "m2", "m3"],
      deltaSeconds: 12,
      overlapMode: "overwrite",
    });

    expect(moved.clips.find((c) => c.id === "covered")).toBeUndefined();
    const bgPieces = moved.clips
      .filter((c) => c.trackId === "track-bcut" && c.id !== "m1" && c.id !== "m2")
      .sort((a, b) => a.timelineStart - b.timelineStart);
    expect(bgPieces.map((c) => [c.timelineStart, c.duration])).toEqual([
      [10, 2],
      [14, 2],
      [18, 2],
    ]);
  });

  it("returns input manifest unchanged when no unlocked clips can move or nothing changes", () => {
    const manifest = makeBatchManifest([
      makeClip({ id: "l", trackId: "track-bcut", timelineStart: 2, duration: 2, locked: true }),
    ]);
    expect(
      moveClipsBatch(manifest, { clipIds: ["l"], deltaSeconds: 5 })
    ).toBe(manifest);
    expect(
      moveClipsBatch(manifest, { clipIds: [], deltaSeconds: 5 })
    ).toBe(manifest);
  });
});
