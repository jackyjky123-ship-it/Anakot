import { describe, expect, it } from "vitest";
import {
  DEFAULT_EFFECT_PARAMS,
  DEFAULT_STRIP_DURATION,
  addChannelToManifest,
  addEffectStripToManifest,
  addFadeToClip,
  addMarker,
  applyOverlapMode,
  copyModifiersToSelected,
  createAdjustmentStrip,
  createColorStrip,
  createImageStrip,
  createMovieStrip,
  createSoundStrip,
  createStrip,
  createTextStrip,
  deleteClips,
  deleteMarker,
  duplicateClips,
  findFreeChannelForRange,
  insertGapAtTime,
  makeMetaStrip,
  moveClipToChannel,
  nextMarker,
  normalizeClipDuration,
  prevMarker,
  removeChannelFromManifest,
  removeGapAtTime,
  reorderClipModifier,
  rippleDeleteClips,
  slipClip,
  swapEffectInputs,
  unmetaStrip,
  updateMarker,
} from "../sequencerOps";
import { channelOfTrack, normalizeManifest } from "../normalizeManifest";
import {
  DEFAULT_CLIP_TRANSFORM,
  type Clip,
  type MediaMetadata,
  type ProjectManifest,
  type Track,
} from "../../types/project";

function makeTracks(): Track[] {
  return [
    {
      id: "track-motion",
      kind: "motion_gfx",
      name: "Motion GFX",
      muted: false,
      hidden: false,
      locked: false,
      order: 0,
      channel: 4,
    },
    {
      id: "track-bcut",
      kind: "b_cut",
      name: "B-Cut",
      muted: false,
      hidden: false,
      locked: false,
      order: 1,
      channel: 3,
    },
    {
      id: "track-acut",
      kind: "a_cut",
      name: "A-Cut",
      muted: false,
      hidden: false,
      locked: false,
      order: 2,
      channel: 2,
    },
    {
      id: "track-voice",
      kind: "voice",
      name: "Voice",
      muted: false,
      hidden: false,
      locked: false,
      order: 3,
      channel: 1,
    },
  ];
}

function makeClip(overrides: Partial<Clip> = {}): Clip {
  return {
    id: "clip-a",
    trackId: "track-bcut",
    kind: "b_cut",
    name: "Clip A",
    timelineStart: 0,
    duration: 4,
    sourceIn: 0,
    stripType: "movie",
    transform: { ...DEFAULT_CLIP_TRANSFORM },
    volume: 1,
    ...overrides,
  };
}

function makeManifest(overrides: Partial<ProjectManifest> = {}): ProjectManifest {
  return {
    version: "1.0.0",
    id: "proj-test",
    name: "Test",
    rootDir: "/tmp/test",
    width: 1920,
    height: 1080,
    fps: 30,
    tracks: makeTracks(),
    clips: [],
    templates: [],
    createdAt: "2026-12-19T00:00:00Z",
    updatedAt: "2026-12-19T00:00:00Z",
    ...overrides,
  };
}

function metadata(overrides: Partial<MediaMetadata> = {}): MediaMetadata {
  return {
    assetPath: "/tmp/assets/movie.mp4",
    relativePath: "assets/b_cut/movie.mp4",
    fileName: "movie.mp4",
    kind: "b_cut",
    duration: 5,
    hasAudio: true,
    hasVideo: true,
    ...overrides,
  };
}

describe("channel helpers", () => {
  it("addChannelToManifest appends a generic channel at max+1 / minOrder-1", () => {
    const manifest = makeManifest();
    const result = addChannelToManifest(manifest, "Titles");
    expect(result.track).toMatchObject({
      kind: "channel",
      name: "Titles",
      channel: 5,
      order: -1,
      muted: false,
      hidden: false,
      locked: false,
    });
    expect(result.track.id).toMatch(/^track-channel-/);
    expect(result.manifest.tracks).toHaveLength(5);
    expect(manifest.tracks).toHaveLength(4);
    expect(channelOfTrack(result.track, result.manifest.tracks)).toBe(5);
  });

  it("addChannelToManifest generates unique ids and default names", () => {
    const first = addChannelToManifest(makeManifest());
    const second = addChannelToManifest(first.manifest);
    expect(first.track.name).toBe("Channel 5");
    expect(second.track.name).toBe("Channel 6");
    expect(second.track.order).toBe(-2);
    expect(second.track.id).not.toBe(first.track.id);
  });

  it("removeChannelFromManifest refuses non-empty channels without strategy", () => {
    const manifest = makeManifest({
      clips: [makeClip({ id: "a", trackId: "track-bcut" })],
    });
    expect(removeChannelFromManifest(manifest, "track-bcut")).toBe(manifest);
    expect(removeChannelFromManifest(manifest, "track-voice").tracks).toHaveLength(3);
  });

  it("removeChannelFromManifest moves or deletes strips when requested", () => {
    const manifest = makeManifest({
      clips: [
        makeClip({
          id: "a",
          trackId: "track-bcut",
          effect: { type: "glow", input1: "a" },
        }),
      ],
    });
    const moved = removeChannelFromManifest(manifest, "track-bcut", {
      moveToTrackId: "track-motion",
    });
    expect(moved.tracks.some((t) => t.id === "track-bcut")).toBe(false);
    expect(moved.clips[0].trackId).toBe("track-motion");

    const deleted = removeChannelFromManifest(manifest, "track-bcut", {
      deleteStrips: true,
    });
    expect(deleted.clips).toHaveLength(0);
    expect(deleted.tracks.some((t) => t.id === "track-bcut")).toBe(false);
  });

  it("removeChannelFromManifest refuses locked tracks", () => {
    const manifest = makeManifest();
    manifest.tracks[0].locked = true;
    expect(removeChannelFromManifest(manifest, "track-motion")).toBe(manifest);
  });

  it("findFreeChannelForRange picks lowest free channel and reuses at boundaries", () => {
    const manifest = makeManifest({
      clips: [makeClip({ id: "a", trackId: "track-voice", timelineStart: 0, duration: 3 })],
    });
    // channel 1 collides at [0,3), channel 2 is free
    const found = findFreeChannelForRange(manifest, 0, 3);
    expect(found.channel).toBe(2);
    expect(found.track.id).toBe("track-acut");
    expect(found.created).toBe(false);
    // Half-open boundary [3,6) does not collide with [0,3)
    expect(findFreeChannelForRange(manifest, 3, 3).channel).toBe(1);
  });

  it("findFreeChannelForRange creates a higher channel when all existing collide", () => {
    const clips: Clip[] = ["track-voice", "track-acut", "track-bcut", "track-motion"].map(
      (trackId, index) =>
        makeClip({
          id: `c${index}`,
          trackId,
          timelineStart: 0,
          duration: 4,
        })
    );
    const manifest = makeManifest({ clips });
    const found = findFreeChannelForRange(manifest, 0, 2);
    expect(found.created).toBe(true);
    expect(found.channel).toBe(5);
    expect(found.track.kind).toBe("channel");
    expect(found.track.order).toBe(-1);
    expect(normalizeManifest(found.manifest)).toEqual(found.manifest);
  });

  it("findFreeChannelForRange counts muted/hidden channels for collision", () => {
    const manifest = makeManifest();
    manifest.tracks[3].muted = true;
    manifest.tracks[3].hidden = true;
    manifest.clips = [makeClip({ id: "a", trackId: "track-voice" })];
    expect(findFreeChannelForRange(manifest, 0, 2).channel).toBe(2);
  });

  it("findFreeChannelForRange can restrict reuse to channel tracks", () => {
    const manifest = makeManifest();
    const found = findFreeChannelForRange(manifest, 0, 3, {
      trackKind: "channel",
    });
    expect(found.created).toBe(true);
    expect(found.channel).toBe(5);
    expect(found.track.kind).toBe("channel");
  });
});

describe("strip builders", () => {
  it("creates color strips with design-token default color", () => {
    const result = createColorStrip(makeManifest(), { atTime: 2 })!;
    expect(result.clip).toMatchObject({
      stripType: "color",
      color: "#38BDF8",
      timelineStart: 2,
      duration: DEFAULT_STRIP_DURATION,
      sourceIn: 0,
    });
    expect(result.clip.color).toBeTruthy();
    expect(result.manifest.clips).toContain(result.clip);
  });

  it("creates text strips with defaults (Text, 5% height, white)", () => {
    const result = createTextStrip(makeManifest(), { atTime: 1 })!;
    expect(result.clip.stripType).toBe("text");
    expect(result.clip.text).toMatchObject({
      text: "Text",
      size: 54,
      color: "#FFFFFF",
    });
    expect(result.clip.text?.align).toBe("left");
  });

  it("creates adjustment strips with 3s default duration", () => {
    const result = createAdjustmentStrip(makeManifest(), { atTime: 4 })!;
    expect(result.clip).toMatchObject({
      stripType: "adjustment",
      timelineStart: 4,
      duration: 3,
    });
  });

  it("creators stack overlapping strips and reuse non-overlapping channels", () => {
    const manifest = makeManifest();
    const first = createColorStrip(manifest, { atTime: 0, duration: 3 })!;
    const second = createColorStrip(first.manifest, {
      atTime: 0,
      duration: 3,
    })!;
    const third = createColorStrip(second.manifest, {
      atTime: 3,
      duration: 3,
    })!;
    const channelOf = (m: ProjectManifest, clip: Clip) => {
      const track = m.tracks.find((t) => t.id === clip.trackId)!;
      return channelOfTrack(track, m.tracks);
    };
    expect(channelOf(second.manifest, second.clip)).toBeGreaterThan(
      channelOf(first.manifest, first.clip)
    );
    expect(channelOf(third.manifest, third.clip)).toBe(
      channelOf(first.manifest, first.clip)
    );
  });

  it("media builders use metadata for source fields, waveform and image duration fallback", () => {
    const movie = createMovieStrip(makeManifest(), {
      atTime: 1,
      metadata: metadata(),
    })!;
    expect(movie.clip).toMatchObject({
      stripType: "movie",
      sourcePath: "/tmp/assets/movie.mp4",
      sourceDuration: 5,
      duration: 5,
      sourceIn: 0,
      name: "movie.mp4",
    });

    const sound = createSoundStrip(makeManifest(), {
      metadata: metadata({
        assetPath: "/tmp/assets/voice.wav",
        fileName: "voice.wav",
        duration: 3,
        hasVideo: false,
        waveformPeaks: [0, 0.5, 1],
      }),
    })!;
    expect(sound.clip.stripType).toBe("sound");
    expect(sound.clip.waveformPeaks).toEqual([0, 0.5, 1]);

    const image = createImageStrip(makeManifest(), {
      metadata: metadata({
        assetPath: "/tmp/assets/pic.png",
        fileName: "pic.png",
        duration: 0,
        hasVideo: false,
        hasAudio: false,
      }),
    })!;
    expect(image.clip.stripType).toBe("image");
    expect(image.clip.duration).toBe(4);
  });

  it("generic createStrip dispatches by stripType", () => {
    const manifest = makeManifest();
    const color = createStrip(manifest, { stripType: "color" })!;
    expect(color.clip.stripType).toBe("color");
    expect(createStrip(manifest, { stripType: "motion" })).toBeNull();
  });
});

describe("effect strip helpers", () => {
  function manifestWithInputs(): ProjectManifest {
    return makeManifest({
      clips: [
        makeClip({
          id: "a",
          trackId: "track-acut",
          timelineStart: 0,
          duration: 4,
        }),
        makeClip({
          id: "b",
          trackId: "track-bcut",
          timelineStart: 2,
          duration: 4,
        }),
      ],
    });
  }

  it("composes a two-input effect over input overlap above the highest input channel", () => {
    const manifest = manifestWithInputs();
    const result = addEffectStripToManifest(manifest, "crossfade", [
      "b",
      "a",
    ])!;
    expect(result.clip).toMatchObject({
      stripType: "effect",
      timelineStart: 2,
      duration: 2,
      sourceIn: 0,
      effect: {
        type: "crossfade",
        input1: "a",
        input2: "b",
      },
    });
    const track = result.manifest.tracks.find(
      (candidate) => candidate.id === result.clip.trackId
    )!;
    expect(channelOfTrack(track, result.manifest.tracks)).toBe(4);
    expect(result.clip.kind).toBe(track.kind);
    expect(result.clip.sourcePath).toBeUndefined();
    expect(normalizeManifest(result.manifest)).toEqual(result.manifest);
  });

  it("uses type defaults and validates missing/invalid/non-overlapping inputs", () => {
    const manifest = manifestWithInputs();
    const wipe = addEffectStripToManifest(manifest, "wipe", ["a", "b"])!;
    expect(wipe.clip.effect).toMatchObject({
      type: "wipe",
      ...DEFAULT_EFFECT_PARAMS.wipe,
      input1: "a",
      input2: "b",
    });
    expect(addEffectStripToManifest(manifest, "crossfade", ["a"])).toBeNull();
    expect(
      addEffectStripToManifest(manifest, "crossfade", ["a", "missing"])
    ).toBeNull();
    expect(
      addEffectStripToManifest(manifest, "glow", [])
    ).toBeNull();

    const noOverlap = makeManifest({
      clips: [
        makeClip({ id: "a", timelineStart: 0, duration: 2 }),
        makeClip({ id: "b", trackId: "track-motion", timelineStart: 5, duration: 2 }),
      ],
    });
    expect(
      addEffectStripToManifest(noOverlap, "crossfade", ["a", "b"])
    ).toBeNull();
  });

  it("single-input effects inherit range; speed normalizes duration at creation", () => {
    const manifest = makeManifest({
      clips: [makeClip({ id: "a", trackId: "track-acut", duration: 4 })],
    });
    const glow = addEffectStripToManifest(manifest, "glow", ["a"])!;
    expect(glow.clip).toMatchObject({
      timelineStart: 0,
      duration: 4,
      effect: {
        type: "glow",
        power: 1.5,
        blur: 8,
        input1: "a",
      },
    });
    expect(channelOfTrack(
      glow.manifest.tracks.find((t) => t.id === glow.clip.trackId)!,
      glow.manifest.tracks
    )).toBe(3);
    expect(glow.clip.effect?.input2).toBeUndefined();

    const speed = addEffectStripToManifest(manifest, "speed", ["a"])!;
    const speedValue = speed.clip.effect?.speed ?? 1;
    expect(speed.clip.duration).toBeCloseTo(4 / speedValue, 9);
    expect(normalizeClipDuration(4, "speed", 2)).toBe(2);
    expect(normalizeClipDuration(4, "glow", 2)).toBe(4);
    expect(normalizeClipDuration(4, 2)).toBe(2);
  });
});

describe("moveClipToChannel and duplicateClips", () => {
  it("moves clips to existing unlocked targets and rejects locked ones", () => {
    const manifest = makeManifest({
      clips: [makeClip({ id: "a", trackId: "track-voice" })],
    });
    const moved = moveClipToChannel(manifest, "a", 3);
    expect(moved.clips[0].trackId).toBe("track-bcut");
    expect(moveClipToChannel(manifest, "a", 99)).toBe(manifest);

    const lockedClip = makeManifest({
      clips: [makeClip({ id: "a", locked: true })],
    });
    expect(moveClipToChannel(lockedClip, "a", 1)).toBe(lockedClip);

    const lockedTrack = makeManifest({
      clips: [makeClip({ id: "a", trackId: "track-voice" })],
    });
    lockedTrack.tracks.find((t) => t.id === "track-acut")!.locked = true;
    expect(moveClipToChannel(lockedTrack, "a", 2)).toBe(lockedTrack);
  });

  it("duplicates selected clips by span and remaps effect inputs when selected together", () => {
    const manifest = makeManifest({
      clips: [
        makeClip({ id: "a", trackId: "track-acut", timelineStart: 0, duration: 2 }),
        makeClip({ id: "b", trackId: "track-bcut", timelineStart: 2, duration: 2 }),
        makeClip({
          id: "fx",
          trackId: "track-motion",
          timelineStart: 2,
          duration: 2,
          stripType: "effect",
          effect: { type: "crossfade", input1: "a", input2: "b" },
        }),
        makeClip({ id: "unselected", timelineStart: 10, duration: 1 }),
      ],
    });
    const result = duplicateClips(manifest, ["a", "b", "fx"])!;
    expect(result.clipIds).toHaveLength(3);
    const copies = result.manifest.clips.filter((clip) =>
      result.clipIds.includes(clip.id)
    );
    const copyA = copies.find((clip) => clip.name === "Clip A" && clip.id !== "a")!;
    const copyB = copies.find((clip) => clip.name === "Clip A" && clip.id !== "b" && clip.id !== copyA.id && clip.id !== "a")!;
    // Span = maxEnd(4) - minStart(0) = 4
    expect(copies.map((clip) => clip.timelineStart)).toEqual([4, 6, 6]);
    const copyFx = copies.find((clip) => clip.effect)!;
    expect(copyFx.effect?.input1).toBe(copyA.id);
    expect(copyFx.effect?.input2).toBe(copyB.id);
    expect(copyFx.effect?.input1).not.toBe("a");
    expect(result.manifest.clips).toHaveLength(7);
  });

  it("duplicateClips refuses locked selections", () => {
    const manifest = makeManifest({
      clips: [makeClip({ id: "a", locked: true })],
    });
    expect(duplicateClips(manifest, ["a"])).toBeNull();
  });
});

describe("markers and effect-ref cleanup", () => {
  it("adds, updates, sorts, navigates and deletes markers", () => {
    let manifest = makeManifest();
    const added = addMarker(manifest, { time: 5, name: "End" });
    manifest = added.manifest;
    expect(added.marker.id).toBeTruthy();
    const second = addMarker(manifest, { time: 2 });
    manifest = second.manifest;
    expect(second.marker.name).toBe("Marker 2");
    expect(manifest.markers?.map((marker) => marker.time)).toEqual([2, 5]);
    expect(normalizeManifest(manifest)).toEqual(manifest);

    manifest = updateMarker(manifest, added.marker.id, {
      name: "Finish",
      time: 1,
      color: "red",
    });
    expect(manifest.markers?.map((marker) => marker.time)).toEqual([1, 2]);
    expect(manifest.markers?.[0]).toMatchObject({
      name: "Finish",
      color: "red",
    });

    expect(nextMarker(manifest, 1)?.time).toBe(2);
    expect(nextMarker(manifest, 2)).toBeNull();
    expect(prevMarker(manifest, 2)?.time).toBe(1);
    expect(prevMarker(manifest, 1)).toBeNull();

    manifest = deleteMarker(manifest, added.marker.id);
    expect(manifest.markers).toHaveLength(1);
    expect(normalizeManifest(manifest)).toEqual(manifest);
  });

  it("deleteClips clears references to removed clips from effect strips", () => {
    const clips = [
      makeClip({ id: "a" }),
      makeClip({
        id: "fx",
        stripType: "effect",
        effect: {
          type: "crossfade",
          input1: "a",
          input2: "b",
        },
      }),
      makeClip({ id: "other" }),
    ];
    const result = deleteClips(clips, ["a"]);
    const fx = result.find((clip) => clip.id === "fx")!;
    expect(fx.effect?.input1).toBeUndefined();
    expect(fx.effect?.input2).toBe("b");
    // inputs are not mutated
    expect(clips[1].effect?.input1).toBe("a");
  });

  describe("Wave A Blender VSE pure operators", () => {
    it("rippleDeleteClips removes clips and closes their time gap downstream", () => {
      const manifest = makeManifest({
        clips: [
          makeClip({ id: "c1", trackId: "track-bcut", timelineStart: 0, duration: 2 }),
          makeClip({ id: "c2", trackId: "track-bcut", timelineStart: 2, duration: 3 }),
          makeClip({ id: "c3", trackId: "track-bcut", timelineStart: 6, duration: 2 }),
          makeClip({ id: "c4", trackId: "track-acut", timelineStart: 6, duration: 2 }),
        ],
      });
      const next = rippleDeleteClips(manifest, ["c2"]);
      expect(next.clips.map((c) => c.id)).toEqual(["c1", "c3", "c4"]);
      expect(next.clips.find((c) => c.id === "c3")?.timelineStart).toBeCloseTo(3, 6);
      expect(next.clips.find((c) => c.id === "c4")?.timelineStart).toBeCloseTo(6, 6);
    });

    it("removeGapAtTime and insertGapAtTime close and open timeline gaps", () => {
      const manifest = makeManifest({
        clips: [
          makeClip({ id: "c1", trackId: "track-bcut", timelineStart: 0, duration: 2 }),
          makeClip({ id: "c2", trackId: "track-bcut", timelineStart: 5, duration: 2 }),
        ],
      });
      const closed = removeGapAtTime(manifest, 3.5);
      expect(closed.clips.find((c) => c.id === "c2")?.timelineStart).toBeCloseTo(2, 6);

      const opened = insertGapAtTime(closed, 2, 1.5);
      expect(opened.clips.find((c) => c.id === "c1")?.timelineStart).toBeCloseTo(0, 6);
      expect(opened.clips.find((c) => c.id === "c2")?.timelineStart).toBeCloseTo(3.5, 6);
    });

    it("slipClip slides sourceIn within bounds without changing timeline placement", () => {
      const clip = makeClip({
        id: "c1",
        timelineStart: 4,
        duration: 3,
        sourceIn: 1,
        sourceDuration: 10,
      });
      const forward = slipClip(clip, 2.5);
      expect(forward.timelineStart).toBe(4);
      expect(forward.duration).toBe(3);
      expect(forward.sourceIn).toBeCloseTo(3.5, 6);

      const clampedMax = slipClip(clip, 50);
      expect(clampedMax.sourceIn).toBeCloseTo(7, 6);

      const clampedMin = slipClip(clip, -20);
      expect(clampedMin.sourceIn).toBe(0);
    });

    it("swapEffectInputs swaps input1 and input2 on unlocked effect strips", () => {
      const manifest = makeManifest({
        clips: [
          makeClip({
            id: "fx",
            stripType: "effect",
            effect: { type: "crossfade", input1: "a", input2: "b" },
          }),
        ],
      });
      const swapped = swapEffectInputs(manifest, "fx");
      expect(swapped.clips[0].effect?.input1).toBe("b");
      expect(swapped.clips[0].effect?.input2).toBe("a");
    });

    it("addFadeToClip handles all 6 fade modes on visual and sound strips", () => {
      const visual = makeClip({ id: "v", timelineStart: 2, duration: 4, stripType: "movie" });
      const inOut = addFadeToClip(visual, "in_out", { duration: 1 });
      expect(inOut.fadeIn).toBe(1);
      expect(inOut.fadeOut).toBe(1);
      expect(inOut.keyframes?.opacity?.map((k) => [k.time, k.value])).toEqual([
        [0, 0],
        [1, 1],
        [3, 1],
        [4, 0],
      ]);

      const fromPlayhead = addFadeToClip(visual, "from_playhead", { playheadTime: 4.5 });
      expect(fromPlayhead.fadeOut).toBeCloseTo(1.5, 6);
      expect(fromPlayhead.keyframes?.opacity?.map((k) => [k.time, k.value])).toEqual([
        [2.5, 1],
        [4, 0],
      ]);

      const toPlayhead = addFadeToClip(visual, "to_playhead", { playheadTime: 3.5 });
      expect(toPlayhead.fadeIn).toBeCloseTo(1.5, 6);
      expect(toPlayhead.keyframes?.opacity?.map((k) => [k.time, k.value])).toEqual([
        [0, 0],
        [1.5, 1],
      ]);

      const cleared = addFadeToClip(inOut, "clear");
      expect(cleared.fadeIn).toBeUndefined();
      expect(cleared.fadeOut).toBeUndefined();
      expect(cleared.keyframes).toBeUndefined();

      const sound = makeClip({
        id: "s",
        trackId: "track-voice",
        kind: "voice",
        stripType: "sound",
        duration: 4,
        volume: 0.8,
      });
      const soundFadeIn = addFadeToClip(sound, "in", { duration: 0.5 });
      expect(soundFadeIn.keyframes?.volume?.map((k) => [k.time, k.value])).toEqual([
        [0, 0],
        [0.5, 0.8],
      ]);
    });

    it("makeMetaStrip and unmetaStrip round-trip strips with relative offsets", () => {
      const manifest = makeManifest({
        clips: [
          makeClip({ id: "a", trackId: "track-acut", timelineStart: 2, duration: 3 }),
          makeClip({ id: "b", trackId: "track-bcut", timelineStart: 4, duration: 4 }),
        ],
      });
      const made = makeMetaStrip(manifest, ["a", "b"], "Scene 1");
      expect(made).not.toBeNull();
      expect(made!.clip.stripType).toBe("meta");
      expect(made!.clip.timelineStart).toBe(2);
      expect(made!.clip.duration).toBe(6);
      expect(made!.clip.metaClips?.map((c) => [c.id, c.timelineStart])).toEqual([
        ["a", 0],
        ["b", 2],
      ]);

      const movedMeta: ProjectManifest = {
        ...made!.manifest,
        clips: made!.manifest.clips.map((c) =>
          c.id === made!.clip.id ? { ...c, timelineStart: 10 } : c
        ),
      };
      const restored = unmetaStrip(movedMeta, made!.clip.id);
      expect(restored).not.toBeNull();
      expect(restored!.manifest.clips.map((c) => [c.id, c.timelineStart])).toEqual([
        ["a", 10],
        ["b", 12],
      ]);
    });

    it("applyOverlapMode supports expand, shuffle, and overwrite", () => {
      const base = makeManifest({
        clips: [
          makeClip({ id: "base", trackId: "track-bcut", timelineStart: 0, duration: 6 }),
          makeClip({ id: "moved", trackId: "track-bcut", timelineStart: 2, duration: 2 }),
        ],
      });

      const expanded = applyOverlapMode(base, "moved", "expand");
      expect(expanded.clips.find((c) => c.id === "moved")?.trackId).not.toBe("track-bcut");

      const shuffled = applyOverlapMode(base, "moved", "shuffle");
      expect(shuffled.clips.find((c) => c.id === "base")?.timelineStart).toBeCloseTo(4, 6);

      const overwritten = applyOverlapMode(base, "moved", "overwrite");
      const pieces = overwritten.clips
        .filter((c) => c.id !== "moved")
        .sort((a, b) => a.timelineStart - b.timelineStart);
      expect(pieces).toHaveLength(2);
      expect(pieces[0].timelineStart).toBeCloseTo(0, 6);
      expect(pieces[0].duration).toBeCloseTo(2, 6);
      expect(pieces[1].timelineStart).toBeCloseTo(4, 6);
      expect(pieces[1].duration).toBeCloseTo(2, 6);
    });

    it("reorderClipModifier and copyModifiersToSelected preserve immutability and fresh IDs", () => {
      const source = makeClip({
        id: "src",
        modifiers: [
          { id: "m1", type: "brightness_contrast", enabled: true, brightness: 0.2 },
          { id: "m2", type: "blur", enabled: true, blur: 6 },
        ],
      });
      const reordered = reorderClipModifier(source, 0, 1);
      expect(reordered.modifiers?.map((m) => m.id)).toEqual(["m2", "m1"]);

      const manifest = makeManifest({
        clips: [
          reordered,
          makeClip({ id: "dst", timelineStart: 5 }),
        ],
      });
      const copied = copyModifiersToSelected(manifest, "src", ["src", "dst"]);
      const dst = copied.clips.find((c) => c.id === "dst")!;
      expect(dst.modifiers).toHaveLength(2);
      expect(dst.modifiers?.map((m) => m.type)).toEqual(["blur", "brightness_contrast"]);
      expect(dst.modifiers?.[0].id).not.toBe("m2");
    });
  });
});
