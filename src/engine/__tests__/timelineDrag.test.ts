import { describe, expect, it } from "vitest";
import {
  computeCursorAnchoredZoom,
  computeDragPreview,
  hitTestMarqueeClips,
  isAudioTrack,
} from "../timelineDrag";
import { moveClipsBatch } from "../timelineOps";
import { channelOfTrack } from "../normalizeManifest";
import { DEFAULT_SNAP_SETTINGS } from "../../store/useEditorStore";
import {
  DEFAULT_CLIP_TRANSFORM,
  TRACK_KIND_ORDER,
  type Clip,
  type ProjectManifest,
  type Track,
} from "../../types/project";

function makeClip(overrides: Partial<Clip> = {}): Clip {
  return {
    id: "clip-1",
    trackId: "track-bcut",
    kind: "b_cut",
    name: "Clip 1",
    timelineStart: 0,
    duration: 2,
    sourceIn: 0,
    sourceDuration: 20,
    transform: { ...DEFAULT_CLIP_TRANSFORM },
    volume: 1,
    ...overrides,
  };
}

function makeManifest(
  clips: Clip[] = [],
  opts: {
    trackOverrides?: Partial<Record<string, Partial<Track>>>;
    extraTracks?: Track[];
    markers?: ProjectManifest["markers"];
  } = {}
): ProjectManifest {
  const ids: Record<string, string> = {
    motion_gfx: "track-motion",
    b_cut: "track-bcut",
    a_cut: "track-acut",
    voice: "track-voice",
  };
  const baseTracks: Track[] = TRACK_KIND_ORDER.map((kind, order) => {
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
      ...(opts.trackOverrides?.[id] ?? {}),
    };
  });
  return {
    version: "1.0.0",
    id: "proj-drag-test",
    name: "Drag Test",
    rootDir: "/tmp/drag-test",
    width: 1920,
    height: 1080,
    fps: 30,
    tracks: [...baseTracks, ...(opts.extraTracks ?? [])],
    clips,
    templates: [],
    ...(opts.markers ? { markers: opts.markers } : {}),
    createdAt: "2026-12-27T00:00:00Z",
    updatedAt: "2026-12-27T00:00:00Z",
  };
}

describe("isAudioTrack", () => {
  it("classifies voice tracks as audio and canonical video tracks as visual", () => {
    const manifest = makeManifest();
    const byId = new Map(manifest.tracks.map((t) => [t.id, t]));
    expect(isAudioTrack(byId.get("track-voice")!)).toBe(true);
    expect(isAudioTrack(byId.get("track-motion")!)).toBe(false);
    expect(isAudioTrack(byId.get("track-bcut")!)).toBe(false);
    expect(isAudioTrack(byId.get("track-acut")!)).toBe(false);
  });

  it("classifies channel tracks based on whether they contain only sound strips", () => {
    const channelTrack: Track = {
      id: "track-channel-1",
      kind: "channel",
      name: "Channel 5",
      muted: false,
      hidden: false,
      locked: false,
      order: -1,
      channel: 5,
    };

    expect(isAudioTrack(channelTrack)).toBe(false);
    expect(isAudioTrack(channelTrack, [])).toBe(false);

    const soundClip = makeClip({
      id: "s1",
      trackId: "track-channel-1",
      kind: "channel",
      stripType: "sound",
    });
    const movieClip = makeClip({
      id: "v1",
      trackId: "track-channel-1",
      kind: "channel",
      stripType: "movie",
    });

    expect(isAudioTrack(channelTrack, [soundClip])).toBe(true);
    expect(isAudioTrack(channelTrack, [movieClip])).toBe(false);
    expect(isAudioTrack(channelTrack, [soundClip, movieClip])).toBe(false);
  });
});

describe("computeDragPreview", () => {
  it("snaps group leading/trailing and anchor edges to neighbors, playhead, markers, and 0.0s", () => {
    const manifest = makeManifest(
      [
        makeClip({ id: "a", trackId: "track-bcut", timelineStart: 1, duration: 2 }),
        makeClip({ id: "b", trackId: "track-acut", kind: "a_cut", timelineStart: 4, duration: 2 }),
        makeClip({ id: "target", trackId: "track-bcut", timelineStart: 10, duration: 3 }),
      ],
      {
        markers: [{ id: "m1", name: "Beat", time: 8 }],
      }
    );

    // Trailing edge of group is at 6; rawDelta 3.92 puts group end at 9.92 -> snaps to target start 10 (delta = 4.0)
    const snapNeighbor = computeDragPreview({
      manifest,
      draggedClipIds: ["a", "b"],
      anchorClipId: "a",
      rawDeltaSeconds: 3.92,
      channelDelta: 0,
      overlapMode: "shuffle",
      magnetEnabled: true,
      playheadTime: 20,
      snapThresholdSeconds: 0.2,
      snapSettings: { ...DEFAULT_SNAP_SETTINGS },
    });
    expect(snapNeighbor.effectiveDeltaSeconds).toBeCloseTo(4, 6);
    expect(snapNeighbor.snapGuideTime).toBeCloseTo(10, 6);
    expect(snapNeighbor.hasConflict).toBe(false);

    // Snap anchor leading edge (1 + 6.95 = 7.95) to marker at 8.0 (delta = 7.0)
    const snapMarker = computeDragPreview({
      manifest,
      draggedClipIds: ["a"],
      anchorClipId: "a",
      rawDeltaSeconds: 6.95,
      channelDelta: 0,
      overlapMode: "shuffle",
      magnetEnabled: true,
      playheadTime: 20,
      snapThresholdSeconds: 0.2,
      snapSettings: { ...DEFAULT_SNAP_SETTINGS, snapToMarkers: true },
    });
    expect(snapMarker.effectiveDeltaSeconds).toBeCloseTo(7, 6);
    expect(snapMarker.snapGuideTime).toBeCloseTo(8, 6);

    // Magnet disabled -> no snapping
    const noMagnet = computeDragPreview({
      manifest,
      draggedClipIds: ["a"],
      anchorClipId: "a",
      rawDeltaSeconds: 6.95,
      channelDelta: 0,
      overlapMode: "shuffle",
      magnetEnabled: false,
      playheadTime: 20,
      snapThresholdSeconds: 0.2,
      snapSettings: { ...DEFAULT_SNAP_SETTINGS },
    });
    expect(noMagnet.effectiveDeltaSeconds).toBeCloseTo(6.95, 6);
    expect(noMagnet.snapGuideTime).toBeNull();

    // Snap to playhead at 5.0
    const snapPlayhead = computeDragPreview({
      manifest,
      draggedClipIds: ["a"],
      anchorClipId: "a",
      rawDeltaSeconds: 3.95,
      channelDelta: 0,
      overlapMode: "shuffle",
      magnetEnabled: true,
      playheadTime: 5,
      snapThresholdSeconds: 0.2,
      snapSettings: { ...DEFAULT_SNAP_SETTINGS },
    });
    expect(snapPlayhead.effectiveDeltaSeconds).toBeCloseTo(4, 6);
    expect(snapPlayhead.snapGuideTime).toBeCloseTo(5, 6);
  });

  it("previews live neighbor push displacement in shuffle mode matching moveClipsBatch exactly", () => {
    const manifest = makeManifest([
      makeClip({ id: "drag", trackId: "track-bcut", timelineStart: 0, duration: 2 }),
      makeClip({ id: "neighbor", trackId: "track-bcut", timelineStart: 3, duration: 2 }),
      makeClip({ id: "cascade", trackId: "track-bcut", timelineStart: 5, duration: 2 }),
    ]);

    const preview = computeDragPreview({
      manifest,
      draggedClipIds: ["drag"],
      anchorClipId: "drag",
      rawDeltaSeconds: 2.5,
      channelDelta: 0,
      overlapMode: "shuffle",
      magnetEnabled: false,
      playheadTime: 0,
      snapThresholdSeconds: 0.2,
      snapSettings: { ...DEFAULT_SNAP_SETTINGS },
    });

    expect(preview.hasConflict).toBe(true);
    expect(preview.blockedByLock).toBe(false);
    expect(preview.overwrittenIds).toEqual([]);
    expect(preview.placements["drag"]).toMatchObject({
      clipId: "drag",
      start: 2.5,
      duration: 2,
      channel: 3,
      trackId: "track-bcut",
      kind: "dragged",
    });
    expect(preview.placements["neighbor"]).toMatchObject({
      clipId: "neighbor",
      start: 4.5,
      duration: 2,
      channel: 3,
      trackId: "track-bcut",
      kind: "displaced",
    });
    expect(preview.placements["cascade"]).toMatchObject({
      clipId: "cascade",
      start: 6.5,
      duration: 2,
      channel: 3,
      trackId: "track-bcut",
      kind: "displaced",
    });

    // Matches actual commit 1-to-1
    const committed = moveClipsBatch(manifest, {
      clipIds: ["drag"],
      deltaSeconds: preview.effectiveDeltaSeconds,
      channelDelta: preview.effectiveChannelDelta,
      overlapMode: "shuffle",
    });
    for (const placement of Object.values(preview.placements)) {
      const clip = committed.clips.find((c) => c.id === placement.clipId)!;
      expect(clip.timelineStart).toBeCloseTo(placement.start, 6);
      expect(clip.duration).toBeCloseTo(placement.duration, 6);
      expect(clip.trackId).toBe(placement.trackId);
    }
  });

  it("previews expand channel relocation and overwrite trim/remove placements", () => {
    const manifest = makeManifest([
      makeClip({ id: "drag", trackId: "track-bcut", timelineStart: 0, duration: 2 }),
      makeClip({ id: "bg", trackId: "track-bcut", timelineStart: 4, duration: 6 }),
      makeClip({ id: "small", trackId: "track-bcut", timelineStart: 12, duration: 1 }),
    ]);

    // Expand onto bg at [5, 7] -> moves drag to channel 4 (track-motion)
    const expandPreview = computeDragPreview({
      manifest,
      draggedClipIds: ["drag"],
      anchorClipId: "drag",
      rawDeltaSeconds: 5,
      channelDelta: 0,
      overlapMode: "expand",
      magnetEnabled: false,
      playheadTime: 0,
      snapThresholdSeconds: 0.2,
      snapSettings: { ...DEFAULT_SNAP_SETTINGS },
    });
    expect(expandPreview.hasConflict).toBe(true);
    expect(expandPreview.placements["drag"]).toMatchObject({
      start: 5,
      channel: 4,
      trackId: "track-motion",
      kind: "dragged",
    });

    // Overwrite covering "small" completely at [11.5, 13.5]
    const overwriteCover = computeDragPreview({
      manifest,
      draggedClipIds: ["drag"],
      anchorClipId: "drag",
      rawDeltaSeconds: 11.5,
      channelDelta: 0,
      overlapMode: "overwrite",
      magnetEnabled: false,
      playheadTime: 0,
      snapThresholdSeconds: 0.2,
      snapSettings: { ...DEFAULT_SNAP_SETTINGS },
    });
    expect(overwriteCover.hasConflict).toBe(true);
    expect(overwriteCover.overwrittenIds).toEqual(["small"]);

    // Overwrite splitting "bg" at [5, 7]
    const overwriteSplit = computeDragPreview({
      manifest,
      draggedClipIds: ["drag"],
      anchorClipId: "drag",
      rawDeltaSeconds: 5,
      channelDelta: 0,
      overlapMode: "overwrite",
      magnetEnabled: false,
      playheadTime: 0,
      snapThresholdSeconds: 0.2,
      snapSettings: { ...DEFAULT_SNAP_SETTINGS },
    });
    expect(overwriteSplit.hasConflict).toBe(true);
    expect(overwriteSplit.placements["bg"]).toMatchObject({
      start: 4,
      duration: 1,
      kind: "trimmed",
    });
    const trimmedPlacements = Object.values(overwriteSplit.placements).filter(
      (p) => p.kind === "trimmed"
    );
    expect(trimmedPlacements).toHaveLength(2);
  });

  it("handles mixed locked + unlocked group drag and locked destination tracks safely", () => {
    const manifest = makeManifest(
      [
        makeClip({ id: "locked", trackId: "track-acut", kind: "a_cut", timelineStart: 1, duration: 2, locked: true }),
        makeClip({ id: "open", trackId: "track-acut", kind: "a_cut", timelineStart: 4, duration: 2 }),
      ],
      {
        trackOverrides: { "track-bcut": { locked: true } }, // ch 3 is locked
      }
    );

    const preview = computeDragPreview({
      manifest,
      draggedClipIds: ["locked", "open"],
      anchorClipId: "open",
      rawDeltaSeconds: 2,
      channelDelta: 1, // tries to move ch 2 -> locked ch 3
      overlapMode: "shuffle",
      magnetEnabled: false,
      playheadTime: 0,
      snapThresholdSeconds: 0.2,
      snapSettings: { ...DEFAULT_SNAP_SETTINGS },
    });

    expect(preview.blockedByLock).toBe(true);
    expect(preview.effectiveDeltaSeconds).toBeCloseTo(2, 6);
    expect(preview.effectiveChannelDelta).toBe(0);
    expect(preview.placements["locked"]).toBeUndefined();
    expect(preview.placements["open"]).toMatchObject({
      start: 6,
      channel: 2,
      trackId: "track-acut",
      kind: "dragged",
    });

    // All locked -> no movement, blockedByLock true
    const allLocked = computeDragPreview({
      manifest,
      draggedClipIds: ["locked"],
      anchorClipId: "locked",
      rawDeltaSeconds: 5,
      channelDelta: 0,
      overlapMode: "shuffle",
      magnetEnabled: false,
      playheadTime: 0,
      snapThresholdSeconds: 0.2,
      snapSettings: { ...DEFAULT_SNAP_SETTINGS },
    });
    expect(allLocked.blockedByLock).toBe(true);
    expect(allLocked.effectiveDeltaSeconds).toBe(0);
    expect(allLocked.effectiveChannelDelta).toBe(0);
    expect(allLocked.placements).toEqual({});
  });
});

describe("hitTestMarqueeClips", () => {
  it("selects clips intersecting time and channel bounds, supports inverted rects, and ignores hidden tracks", () => {
    const manifest = makeManifest(
      [
        makeClip({ id: "v4", trackId: "track-motion", kind: "motion_gfx", timelineStart: 2, duration: 3 }), // ch 4 (hidden)
        makeClip({ id: "v3", trackId: "track-bcut", kind: "b_cut", timelineStart: 1, duration: 3 }), // ch 3: [1, 4]
        makeClip({ id: "v2", trackId: "track-acut", kind: "a_cut", timelineStart: 4, duration: 2 }), // ch 2: [4, 6]
        makeClip({ id: "v1", trackId: "track-voice", kind: "voice", timelineStart: 2, duration: 2 }), // ch 1: [2, 4]
        makeClip({ id: "adj", trackId: "track-bcut", kind: "b_cut", timelineStart: 6, duration: 2 }), // ch 3: [6, 8]
      ],
      {
        trackOverrides: { "track-motion": { hidden: true } },
      }
    );

    // Inverted time [6, 2] and inverted channels [4, 2] -> time [2, 6], channels [2, 4]
    // Should match v3 ([1,4] overlaps [2,6] on ch 3) and v2 ([4,6] overlaps [2,6] on ch 2),
    // ignore v4 (hidden ch 4), ignore v1 (ch 1 out of range), ignore adj ([6,8] only touches at 6).
    const hits = hitTestMarqueeClips(manifest, {
      startTime: 6,
      endTime: 2,
      channelMin: 4,
      channelMax: 2,
    });
    expect(hits).toEqual(["v3", "v2"]);

    // Verify channels are resolved via channelOfTrack even when explicit channel is omitted
    const noChannelManifest = makeManifest([
      makeClip({ id: "c", trackId: "track-bcut", timelineStart: 2, duration: 2 }),
    ]);
    noChannelManifest.tracks.forEach((t) => delete t.channel);
    const ch = channelOfTrack(
      noChannelManifest.tracks.find((t) => t.id === "track-bcut")!,
      noChannelManifest.tracks
    );
    expect(
      hitTestMarqueeClips(noChannelManifest, {
        startTime: 2.5,
        endTime: 3.5,
        channelMin: ch,
        channelMax: ch,
      })
    ).toEqual(["c"]);
  });
});

describe("computeCursorAnchoredZoom", () => {
  it("keeps the timeline timestamp under the cursor pinned when zooming in and out", () => {
    const zoomedIn = computeCursorAnchoredZoom({
      currentZoom: 60,
      nextZoom: 120,
      scrollLeft: 120,
      cursorOffsetPx: 180,
    });
    // Anchor time was (120 + 180) / 60 = 5.0s -> at 120 px/s, scrollLeft = 5 * 120 - 180 = 420
    expect(zoomedIn.zoom).toBe(120);
    expect(zoomedIn.scrollLeft).toBeCloseTo(420, 6);
    expect((zoomedIn.scrollLeft + 180) / zoomedIn.zoom).toBeCloseTo(5, 6);

    const zoomedOut = computeCursorAnchoredZoom({
      currentZoom: 120,
      nextZoom: 20,
      scrollLeft: 420,
      cursorOffsetPx: 180,
    });
    // 5 * 20 - 180 = -80 -> clamped to 0
    expect(zoomedOut.zoom).toBe(20);
    expect(zoomedOut.scrollLeft).toBe(0);
  });

  it("clamps zoom to [MIN_ZOOM, MAX_ZOOM] before computing scrollLeft", () => {
    const maxed = computeCursorAnchoredZoom({
      currentZoom: 60,
      nextZoom: 9999,
      scrollLeft: 60,
      cursorOffsetPx: 60,
    });
    // Anchor time = (60 + 60) / 60 = 2.0s; clamped zoom = 400; scrollLeft = 2 * 400 - 60 = 740
    expect(maxed.zoom).toBe(400);
    expect(maxed.scrollLeft).toBeCloseTo(740, 6);

    const mined = computeCursorAnchoredZoom({
      currentZoom: 60,
      nextZoom: 1,
      scrollLeft: 600,
      cursorOffsetPx: 60,
    });
    // Anchor time = (600 + 60) / 60 = 11.0s; clamped zoom = 10; scrollLeft = 11 * 10 - 60 = 50
    expect(mined.zoom).toBe(10);
    expect(mined.scrollLeft).toBeCloseTo(50, 6);
  });
});
