import { describe, expect, it } from "vitest";
import {
  SINGLE_INPUT_EFFECT_TYPES,
  TWO_INPUT_EFFECT_TYPES,
  canvasFilterFor,
  effectProgress,
  evaluateFrame,
  isAudioStrip,
  isSingleInputEffect,
  isStripActive,
  isTwoInputEffect,
  isVisualStrip,
  markersAt,
  orderedChannels,
  requiredEffectInputs,
  resolveActiveClips,
  resolveEffectInputs,
  resolveEffectSourceTime,
  stripTypeOf,
  type ChannelClips,
} from "../sequencer";
import {
  DEFAULT_CLIP_TRANSFORM,
  EFFECT_STRIP_TYPES,
  type Clip,
  type ProjectManifest,
  type Track,
} from "../../types/project";

function makeTrack(
  id: string,
  kind: Track["kind"],
  order: number,
  overrides: Partial<Track> = {}
): Track {
  return {
    id,
    kind,
    name: id,
    muted: false,
    hidden: false,
    locked: false,
    order,
    ...overrides,
  };
}

function makeClip(
  id: string,
  trackId: string,
  kind: Clip["kind"],
  timelineStart: number,
  duration: number,
  overrides: Partial<Clip> = {}
): Clip {
  return {
    id,
    trackId,
    kind,
    name: id,
    timelineStart,
    duration,
    sourceIn: 0,
    transform: { ...DEFAULT_CLIP_TRANSFORM },
    volume: 1,
    ...overrides,
  };
}

function makeManifest(
  tracks: Track[],
  clips: Clip[],
  overrides: Partial<ProjectManifest> = {}
): ProjectManifest {
  return {
    version: "1.0.0",
    id: "proj-1",
    name: "Test Project",
    rootDir: "/tmp/proj-1",
    width: 1920,
    height: 1080,
    fps: 30,
    tracks,
    clips,
    templates: [],
    createdAt: "2026-01-01T00:00:00.000Z",
    updatedAt: "2026-01-01T00:00:00.000Z",
    ...overrides,
  };
}

describe("orderedChannels", () => {
  it("orders legacy tracks bottom-to-top using order-derived channels", () => {
    const manifest = makeManifest(
      [
        makeTrack("motion", "motion_gfx", 0),
        makeTrack("bcut", "b_cut", 1),
        makeTrack("acut", "a_cut", 2),
        makeTrack("voice", "voice", 3),
      ],
      []
    );
    expect(orderedChannels(manifest).map((t) => t.id)).toEqual([
      "voice",
      "acut",
      "bcut",
      "motion",
    ]);
  });

  it("handles mixed explicit and legacy channels", () => {
    const manifest = makeManifest(
      [
        makeTrack("top-explicit", "channel", 9, { channel: 10 }),
        makeTrack("bcut", "b_cut", 1), // derived: 2 (order 0=5, 1=4, 2=3, 3=2? total 4 -> order 1 is index 1 -> 4-1=3)
        makeTrack("bottom-explicit", "channel", 0, { channel: 1 }),
        makeTrack("voice", "voice", 3), // derived: 4-3=1, tie breaks by id
      ],
      []
    );
    const ids = orderedChannels(manifest).map((t) => t.id);
    expect(ids[ids.length - 1]).toBe("top-explicit");
    expect(ids.slice(0, 2)).toEqual(["bottom-explicit", "voice"]);
    expect(ids[2]).toBe("bcut");
  });
});

describe("strip classification", () => {
  it("uses explicit stripType when present and infers legacy defaults otherwise", () => {
    expect(
      stripTypeOf(makeClip("c1", "t1", "b_cut", 0, 1, { stripType: "text" }))
    ).toBe("text");
    expect(stripTypeOf(makeClip("m", "t1", "motion_gfx", 0, 1))).toBe("motion");
    expect(stripTypeOf(makeClip("v", "t1", "voice", 0, 1))).toBe("sound");
    expect(
      stripTypeOf(
        makeClip("img", "t1", "b_cut", 0, 1, { sourcePath: "assets/logo.png" })
      )
    ).toBe("image");
    expect(
      stripTypeOf(
        makeClip("mov", "t1", "a_cut", 0, 1, { sourcePath: "assets/clip.mp4" })
      )
    ).toBe("movie");
  });

  it("classifies visual vs audio strips accurately", () => {
    const visualTypes: NonNullable<Clip["stripType"]>[] = [
      "movie",
      "image",
      "text",
      "color",
      "adjustment",
      "effect",
      "motion",
    ];
    for (const type of visualTypes) {
      expect(
        isVisualStrip(makeClip("v", "t", "channel", 0, 1, { stripType: type }))
      ).toBe(true);
    }
    const soundClip = makeClip("s", "t", "voice", 0, 1, { stripType: "sound" });
    const movieClip = makeClip("m", "t", "a_cut", 0, 1, { stripType: "movie" });
    const textClip = makeClip("tx", "t", "channel", 0, 1, { stripType: "text" });

    expect(isVisualStrip(soundClip)).toBe(false);
    expect(isAudioStrip(soundClip)).toBe(true);
    expect(isAudioStrip(movieClip)).toBe(true);
    expect(isAudioStrip(textClip)).toBe(false);
  });
});

describe("active windows", () => {
  it("treats [timelineStart, timelineStart + duration) as half-open", () => {
    const clip = makeClip("c1", "t1", "a_cut", 2, 3); // [2, 5)
    expect(isStripActive(clip, 1.999)).toBe(false);
    expect(isStripActive(clip, 2)).toBe(true);
    expect(isStripActive(clip, 4.999)).toBe(true);
    expect(isStripActive(clip, 5)).toBe(false);
    expect(isStripActive(clip, Number.NaN)).toBe(false);
    expect(isStripActive(makeClip("z", "t1", "a_cut", 0, 0), 0)).toBe(false);
  });

  it("resolveActiveClips matches isStripActive across clips", () => {
    const clips = [
      makeClip("a", "t1", "a_cut", 0, 2),
      makeClip("b", "t1", "a_cut", 2, 2),
      makeClip("bad", "t1", "a_cut", 1, -1),
    ];
    expect(resolveActiveClips(clips, 2).map((c) => c.id)).toEqual(["b"]);
    expect(resolveActiveClips(clips, 4)).toEqual([]);
  });
});

describe("effect classification and helpers", () => {
  it("partitions every EFFECT_STRIP_TYPES entry into single or two input", () => {
    const union = new Set([
      ...SINGLE_INPUT_EFFECT_TYPES,
      ...TWO_INPUT_EFFECT_TYPES,
    ]);
    expect(union.size).toBe(EFFECT_STRIP_TYPES.length);
    for (const type of EFFECT_STRIP_TYPES) {
      expect(union.has(type)).toBe(true);
      expect(isSingleInputEffect(type) !== isTwoInputEffect(type)).toBe(true);
      expect(requiredEffectInputs(type)).toBe(
        isSingleInputEffect(type) ? 1 : 2
      );
    }
  });

  it("computes normalized effectProgress clamped to [0, 1]", () => {
    const clip = makeClip("fx", "t3", "channel", 2, 4, {
      stripType: "effect",
      effect: { type: "crossfade" },
    });
    expect(effectProgress(clip, 1)).toBe(0);
    expect(effectProgress(clip, 2)).toBe(0);
    expect(effectProgress(clip, 3)).toBeCloseTo(0.25, 9);
    expect(effectProgress(clip, 6)).toBe(1);
    expect(effectProgress(clip, 9)).toBe(1);
  });

  it("maps speed effect source time linearly from effect start", () => {
    const fast = makeClip("fx", "t2", "channel", 2, 4, {
      stripType: "effect",
      effect: { type: "speed", speed: 2 },
    });
    const slow = makeClip("fx2", "t2", "channel", 2, 4, {
      stripType: "effect",
      effect: { type: "speed", speed: 0.5 },
    });
    const freeze = makeClip("fx3", "t2", "channel", 2, 4, {
      stripType: "effect",
      effect: { type: "speed", speed: 0 },
    });
    const defaultSpeed = makeClip("fx4", "t2", "channel", 2, 4, {
      stripType: "effect",
      effect: { type: "speed" },
    });

    expect(resolveEffectSourceTime(fast, 3.5)).toBeCloseTo(3, 9);
    expect(resolveEffectSourceTime(slow, 4)).toBeCloseTo(1, 9);
    expect(resolveEffectSourceTime(freeze, 5)).toBe(0);
    expect(resolveEffectSourceTime(defaultSpeed, 4.25)).toBeCloseTo(2.25, 9);
  });
});

describe("resolveEffectInputs", () => {
  const ch1 = makeTrack("t1", "channel", 0, { channel: 1 });
  const ch2 = makeTrack("t2", "channel", 1, { channel: 2 });
  const ch3 = makeTrack("t3", "channel", 2, { channel: 3 });
  const ch4 = makeTrack("t4", "channel", 3, { channel: 4 });

  it("auto-selects nearest lower active visual strips for two-input effects", () => {
    const c1 = makeClip("c1", "t1", "channel", 0, 5, { stripType: "movie" });
    const c2 = makeClip("c2", "t2", "channel", 0, 5, { stripType: "movie" });
    const c3 = makeClip("c3", "t3", "channel", 0, 5, { stripType: "image" });
    const fx = makeClip("fx", "t4", "channel", 1, 2, {
      stripType: "effect",
      effect: { type: "crossfade" },
    });
    const channels: ChannelClips[] = [
      { track: ch1, channel: 1, clips: [c1] },
      { track: ch2, channel: 2, clips: [c2] },
      { track: ch3, channel: 3, clips: [c3] },
      { track: ch4, channel: 4, clips: [fx] },
    ];

    const resolved = resolveEffectInputs(fx, channels, 2);
    expect(resolved.satisfied).toBe(true);
    expect(resolved.required).toBe(2);
    expect(resolved.input1?.id).toBe("c3");
    expect(resolved.input2?.id).toBe("c2");
    expect(resolved.diagnostics).toEqual([]);
  });

  it("skips inactive lower strips during auto-pick", () => {
    const c1 = makeClip("c1", "t1", "channel", 0, 5, { stripType: "movie" });
    const c2 = makeClip("c2", "t2", "channel", 4, 2, { stripType: "movie" });
    const c3 = makeClip("c3", "t3", "channel", 0, 5, { stripType: "movie" });
    const fx = makeClip("fx", "t4", "channel", 0, 5, {
      stripType: "effect",
      effect: { type: "wipe", transition: "iris" },
    });
    const channels: ChannelClips[] = [
      { track: ch1, channel: 1, clips: [c1] },
      { track: ch2, channel: 2, clips: [c2] },
      { track: ch3, channel: 3, clips: [c3] },
      { track: ch4, channel: 4, clips: [fx] },
    ];

    const resolved = resolveEffectInputs(fx, channels, 2);
    expect(resolved.satisfied).toBe(true);
    expect(resolved.input1?.id).toBe("c3");
    expect(resolved.input2?.id).toBe("c1");
  });

  it("honors explicit input1/input2 IDs on lower channels", () => {
    const c1 = makeClip("c1", "t1", "channel", 0, 5, { stripType: "movie" });
    const c2 = makeClip("c2", "t2", "channel", 0, 5, { stripType: "movie" });
    const c3 = makeClip("c3", "t3", "channel", 0, 5, { stripType: "movie" });
    const fx = makeClip("fx", "t4", "channel", 0, 5, {
      stripType: "effect",
      effect: { type: "add", input1: "c1", input2: "c3" },
    });
    const channels: ChannelClips[] = [
      { track: ch1, channel: 1, clips: [c1] },
      { track: ch2, channel: 2, clips: [c2] },
      { track: ch3, channel: 3, clips: [c3] },
      { track: ch4, channel: 4, clips: [fx] },
    ];

    const resolved = resolveEffectInputs(fx, channels, 1);
    expect(resolved.satisfied).toBe(true);
    expect(resolved.input1?.id).toBe("c1");
    expect(resolved.input2?.id).toBe("c3");
  });

  it("records a diagnostic when inputs are missing or explicit ID is on higher/invalid channel", () => {
    const c1 = makeClip("c1", "t1", "channel", 0, 5, { stripType: "movie" });
    const above = makeClip("above", "t4", "channel", 0, 5, {
      stripType: "movie",
    });
    const fxMissing = makeClip("fx-missing", "t3", "channel", 0, 5, {
      stripType: "effect",
      effect: { type: "crossfade" },
    });
    const fxBadExplicit = makeClip("fx-bad", "t3", "channel", 0, 5, {
      stripType: "effect",
      effect: { type: "glow", input1: "above" },
    });

    const channels: ChannelClips[] = [
      { track: ch1, channel: 1, clips: [c1] },
      { track: ch3, channel: 3, clips: [fxMissing, fxBadExplicit] },
      { track: ch4, channel: 4, clips: [above] },
    ];

    const missing = resolveEffectInputs(fxMissing, channels, 1);
    expect(missing.satisfied).toBe(false);
    expect(missing.input1?.id).toBe("c1");
    expect(missing.input2).toBeUndefined();
    expect(missing.diagnostics.length).toBeGreaterThan(0);

    const bad = resolveEffectInputs(fxBadExplicit, channels, 1);
    expect(bad.satisfied).toBe(false);
    expect(bad.input1).toBeUndefined();
    expect(bad.diagnostics[0].message).toContain("above");
  });

  it("picks sound strips for sound crossfades on voice or audio-only channels", () => {
    const s1 = makeClip("s1", "t1", "voice", 0, 5, { stripType: "sound" });
    const s2 = makeClip("s2", "t2", "voice", 0, 5, { stripType: "sound" });
    const visual = makeClip("v1", "t3", "channel", 0, 5, {
      stripType: "movie",
    });
    const voiceFx = makeClip("vfx", "t4", "voice", 1, 2, {
      stripType: "effect",
      effect: { type: "crossfade" },
    });
    const voiceTrack = makeTrack("t4", "voice", 3, { channel: 4 });
    const channels: ChannelClips[] = [
      { track: ch1, channel: 1, clips: [s1] },
      { track: ch2, channel: 2, clips: [s2] },
      { track: ch3, channel: 3, clips: [visual] },
      { track: voiceTrack, channel: 4, clips: [voiceFx] },
    ];

    const resolved = resolveEffectInputs(voiceFx, channels, 2);
    expect(resolved.satisfied).toBe(true);
    expect(resolved.input1?.id).toBe("s2");
    expect(resolved.input2?.id).toBe("s1");

    // Generic channel with no visual strips below also falls back to sound strips.
    const genericFx = makeClip("gfx", "t3", "channel", 1, 2, {
      stripType: "effect",
      effect: { type: "gamma_cross" },
    });
    const audioOnlyChannels: ChannelClips[] = [
      { track: ch1, channel: 1, clips: [s1] },
      { track: ch2, channel: 2, clips: [s2] },
      { track: ch3, channel: 3, clips: [genericFx] },
    ];
    const resolvedGeneric = resolveEffectInputs(genericFx, audioOnlyChannels, 2);
    expect(resolvedGeneric.satisfied).toBe(true);
    expect(resolvedGeneric.input1?.id).toBe("s2");
    expect(resolvedGeneric.input2?.id).toBe("s1");
  });
});

describe("canvasFilterFor", () => {
  it("composes enabled modifiers in order plus saturation", () => {
    const clip = makeClip("c1", "t1", "channel", 0, 4, {
      saturation: 1.2,
      modifiers: [
        {
          id: "m1",
          type: "brightness_contrast",
          enabled: true,
          brightness: 0.1,
          contrast: -10,
        },
        { id: "m2", type: "blur", enabled: false, blur: 12 },
        { id: "m3", type: "blur", enabled: true, blur: 4 },
      ],
    });
    expect(canvasFilterFor(clip)).toBe(
      "brightness(1.1) contrast(0.9) blur(4px) saturate(1.2)"
    );
  });

  it("returns 'none' when no non-identity filters apply", () => {
    const plain = makeClip("c1", "t1", "channel", 0, 4);
    const identity = makeClip("c2", "t1", "channel", 0, 4, {
      saturation: 1,
      modifiers: [
        {
          id: "m1",
          type: "brightness_contrast",
          enabled: true,
          brightness: 0,
          contrast: 0,
        },
        { id: "m2", type: "blur", enabled: true, blur: 0 },
      ],
    });
    expect(canvasFilterFor(plain)).toBe("none");
    expect(canvasFilterFor(identity)).toBe("none");
  });
});

describe("markersAt", () => {
  it("returns markers sorted by time with active flag within half a frame", () => {
    const markers = [
      { id: "m2", name: "Second", time: 2, color: "#ff0000" },
      { id: "m1", name: "First", time: 1 },
    ];
    const manifest = makeManifest([], [], { fps: 20, markers }); // half-frame = 0.025s
    const evaluated = markersAt(manifest, 1.02);
    expect(evaluated.map((m) => m.id)).toEqual(["m1", "m2"]);
    expect(evaluated[0].active).toBe(true);
    expect(evaluated[1].active).toBe(false);
    expect(evaluated[1].color).toBe("#ff0000");

    // Half-frame boundary exceeded.
    expect(markersAt(manifest, 1.03)[0].active).toBe(false);
    // Input array is never mutated.
    expect(markers.map((m) => m.id)).toEqual(["m2", "m1"]);
  });
});

describe("evaluateFrame", () => {
  it("skips hidden channels, keeps visual layers on muted tracks, and preserves clip.muted", () => {
    const hiddenTrack = makeTrack("hidden", "channel", 0, {
      channel: 1,
      hidden: true,
    });
    const mutedTrack = makeTrack("muted", "channel", 1, {
      channel: 2,
      muted: true,
    });
    const topTrack = makeTrack("top", "channel", 2, { channel: 3 });

    const manifest = makeManifest(
      [topTrack, hiddenTrack, mutedTrack],
      [
        makeClip("h1", "hidden", "channel", 0, 5, { stripType: "color" }),
        makeClip("m1", "muted", "channel", 0, 5, { stripType: "movie" }),
        makeClip("t1", "top", "channel", 0, 5, {
          stripType: "text",
          muted: true,
          text: { text: "Hello", size: 48, color: "#fff", align: "center" },
        }),
      ]
    );

    const frame = evaluateFrame(manifest, 1);
    expect(frame.channels.map((c) => c.channel)).toEqual([2, 3]);
    expect(frame.channels[0].track.muted).toBe(true);
    expect(frame.channels[0].layers[0].muted).toBe(false);
    expect(frame.channels[1].layers[0].muted).toBe(true);
    expect(frame.channels[1].layers[0].text?.text).toBe("Hello");
  });

  it("evaluates crossfade, speed remap, adjustment layers, and missing-input pass-through", () => {
    const ch1 = makeTrack("t1", "channel", 0, { channel: 1 });
    const ch2 = makeTrack("t2", "channel", 1, { channel: 2 });
    const ch3 = makeTrack("t3", "channel", 2, { channel: 3 });
    const ch4 = makeTrack("t4", "channel", 3, { channel: 4 });

    const a = makeClip("a", "t1", "channel", 0, 6, {
      stripType: "movie",
      sourcePath: "a.mp4",
    });
    const b = makeClip("b", "t2", "channel", 0, 6, {
      stripType: "color",
      color: "#112233",
    });
    const xfade = makeClip("xfade", "t3", "channel", 2, 4, {
      stripType: "effect",
      effect: { type: "crossfade" },
    });
    const adj = makeClip("adj", "t4", "channel", 1, 4, {
      stripType: "adjustment",
      blendMode: "overlay",
      modifiers: [
        { id: "br", type: "brightness_contrast", enabled: true, brightness: 0.2 },
      ],
    });
    const speedFx = makeClip("spd", "t2", "channel", 8, 4, {
      stripType: "effect",
      effect: { type: "speed", speed: 2 },
    });
    const slowBase = makeClip("base", "t1", "channel", 8, 8, {
      stripType: "movie",
      keyframes: {
        opacity: [
          { id: "k1", time: 0, value: 0, easing: "linear" },
          { id: "k2", time: 4, value: 1, easing: "linear" },
        ],
      },
    });
    const brokenFx = makeClip("broken", "t1", "channel", 20, 2, {
      stripType: "effect",
      effect: { type: "wipe" },
    });

    const manifest = makeManifest(
      [ch4, ch2, ch1, ch3],
      [a, b, xfade, adj, slowBase, speedFx, brokenFx]
    );

    const frame = evaluateFrame(manifest, 3);
    expect(frame.diagnostics).toEqual([]);
    const ch3Layer = frame.channels.find((c) => c.channel === 3)?.layers[0];
    expect(ch3Layer?.kind).toBe("effect");
    expect(ch3Layer?.effect?.type).toBe("crossfade");
    expect(ch3Layer?.effect?.progress).toBeCloseTo(0.25, 9);
    expect(ch3Layer?.sources?.input1?.stripId).toBe("b");
    expect(ch3Layer?.sources?.input2?.stripId).toBe("a");

    const ch4Layer = frame.channels.find((c) => c.channel === 4)?.layers[0];
    expect(ch4Layer?.kind).toBe("adjustment");
    expect(ch4Layer?.blendMode).toBe("overlay");
    expect(ch4Layer?.canvasFilter).toBe("brightness(1.2)");

    // Speed effect at t=9 (local 1 * speed 2 = sourceLocalTime 2 -> opacity 0.5).
    const speedFrame = evaluateFrame(manifest, 9);
    const spdLayer = speedFrame.channels.find((c) => c.channel === 2)?.layers[0];
    expect(spdLayer?.effect?.type).toBe("speed");
    expect(spdLayer?.sources?.input1?.localTime).toBeCloseTo(2, 9);
    expect(spdLayer?.sources?.input1?.opacity).toBeCloseTo(0.5, 9);

    // Missing inputs yield pass-through (layer skipped) + diagnostic, no throw.
    const brokenFrame = evaluateFrame(manifest, 20.5);
    expect(brokenFrame.channels.find((c) => c.channel === 1)?.layers).toEqual(
      []
    );
    expect(brokenFrame.diagnostics.length).toBeGreaterThan(0);
  });

  it("is deterministic and never throws on malformed optional fields", () => {
    const manifest = makeManifest(
      [makeTrack("t1", "channel", 0, { channel: 1 })],
      [
        {
          ...makeClip("bad", "t1", "channel", 0, 5),
          transform: undefined as unknown as Clip["transform"],
          crop: { left: Number.NaN, right: 2, top: -1, bottom: 0.25 },
          blendMode: "bogus" as Clip["blendMode"],
          filter: "bogus" as Clip["filter"],
          saturation: -2,
          multiply: Number.NaN,
          modifiers: [null as unknown as NonNullable<Clip["modifiers"]>[number]],
        },
      ]
    );

    const first = evaluateFrame(manifest, 1);
    const second = evaluateFrame(manifest, 1);
    expect(first).toEqual(second);

    const layer = first.channels[0].layers[0];
    expect(layer.blendMode).toBe("normal");
    expect(layer.filter).toBe("bilinear");
    expect(layer.crop).toEqual({ left: 0, right: 1, top: 0, bottom: 0.25 });
    expect(layer.colorMatrix).toEqual({ saturation: 0, multiply: 1 });
    expect(layer.canvasFilter).toBe("saturate(0)");

    expect(() =>
      evaluateFrame({} as unknown as ProjectManifest, Number.NaN)
    ).not.toThrow();
  });

  it("evaluates meta strips by flattening active nested metaClips offset by meta start", () => {
    const manifest: ProjectManifest = {
      version: "1.0.0",
      id: "proj-meta",
      name: "Meta",
      rootDir: "/tmp/meta",
      width: 1920,
      height: 1080,
      fps: 30,
      tracks: [
        {
          id: "t-1",
          kind: "channel",
          name: "Ch 1",
          muted: false,
          hidden: false,
          locked: false,
          order: 1,
          channel: 1,
        },
        {
          id: "t-2",
          kind: "channel",
          name: "Ch 2",
          muted: false,
          hidden: false,
          locked: false,
          order: 0,
          channel: 2,
        },
      ],
      clips: [
        {
          id: "meta-1",
          trackId: "t-1",
          kind: "channel",
          name: "Intro Meta",
          timelineStart: 5,
          duration: 6,
          sourceIn: 0,
          transform: { ...DEFAULT_CLIP_TRANSFORM, opacity: 0.5 },
          volume: 1,
          stripType: "meta",
          metaClips: [
            {
              id: "nested-bg",
              trackId: "t-1",
              kind: "channel",
              name: "BG",
              timelineStart: 0,
              duration: 4,
              sourceIn: 0,
              transform: { ...DEFAULT_CLIP_TRANSFORM, opacity: 0.8 },
              volume: 1,
              stripType: "color",
              color: "#111111",
            },
            {
              id: "nested-title",
              trackId: "t-2",
              kind: "channel",
              name: "Title",
              timelineStart: 1,
              duration: 3,
              sourceIn: 0,
              transform: { ...DEFAULT_CLIP_TRANSFORM },
              volume: 1,
              stripType: "text",
              text: { text: "Hello", size: 48, color: "#FFF", align: "center" },
            },
          ],
        },
      ],
      templates: [],
      createdAt: "2026-12-20T00:00:00Z",
      updatedAt: "2026-12-20T00:00:00Z",
    };

    const atStart = evaluateFrame(manifest, 5.5);
    const layersAtStart = atStart.channels.flatMap((c) => c.layers);
    expect(layersAtStart.map((l) => l.stripId)).toEqual(["nested-bg"]);
    expect(layersAtStart[0].localTime).toBeCloseTo(0.5, 6);
    expect(layersAtStart[0].opacity).toBeCloseTo(0.4, 6);

    const atOverlap = evaluateFrame(manifest, 7);
    const layersAtOverlap = atOverlap.channels.flatMap((c) => c.layers);
    expect(layersAtOverlap.map((l) => l.stripId)).toEqual([
      "nested-bg",
      "nested-title",
    ]);
    expect(layersAtOverlap[1].localTime).toBeCloseTo(1, 6);
  });

  it("reverses local media time when reverseFrames is enabled", () => {
    const manifest: ProjectManifest = {
      version: "1.0.0",
      id: "proj-rev",
      name: "Reverse",
      rootDir: "/tmp/rev",
      width: 1920,
      height: 1080,
      fps: 30,
      tracks: [
        {
          id: "t-1",
          kind: "channel",
          name: "Ch 1",
          muted: false,
          hidden: false,
          locked: false,
          order: 0,
          channel: 1,
        },
      ],
      clips: [
        {
          id: "clip-rev",
          trackId: "t-1",
          kind: "channel",
          name: "Rev",
          timelineStart: 2,
          duration: 4,
          sourceIn: 0,
          transform: { ...DEFAULT_CLIP_TRANSFORM },
          volume: 1,
          stripType: "movie",
          sourcePath: "assets/clip.mp4",
          reverseFrames: true,
        },
      ],
      templates: [],
      createdAt: "2026-12-20T00:00:00Z",
      updatedAt: "2026-12-20T00:00:00Z",
    };

    const frame = evaluateFrame(manifest, 3);
    const layer = frame.channels[0].layers[0];
    expect(layer.reverseFrames).toBe(true);
    expect(layer.localTime).toBeCloseTo(3, 6);
  });
});

describe("canvasFilterFor extended modifiers", () => {
  it("supports all 8 modifier types in stack order scaled by maskInfluence", () => {
    const clip = makeClip("c1", "t1", "channel", 0, 4, {
      saturation: 1.5,
      modifiers: [
        {
          id: "bc",
          type: "brightness_contrast",
          enabled: true,
          brightness: 0.2,
          contrast: 20,
          maskInfluence: 0.5,
        },
        {
          id: "blur",
          type: "blur",
          enabled: true,
          blur: 8,
          maskInfluence: 0.5,
        },
        {
          id: "hue",
          type: "hue_correct",
          enabled: true,
          hueShift: 90,
          satShift: 0.4,
          valShift: -0.2,
          maskInfluence: 0.5,
        },
        {
          id: "cb",
          type: "color_balance",
          enabled: true,
          lift: [1.2, 1, 1],
          gamma: [1, 1, 1],
          gain: [1, 1, 1.2],
          maskInfluence: 1,
        },
        {
          id: "curves",
          type: "curves",
          enabled: true,
          lift: [0, 0, 0],
          gamma: [1, 1, 1],
          gain: [2, 2, 2],
          maskInfluence: 1,
        },
        {
          id: "wb",
          type: "white_balance",
          enabled: true,
          whiteColor: "#FF0000",
          maskInfluence: 0.5,
        },
        {
          id: "tone",
          type: "tone_map",
          enabled: true,
          toneKey: 0.28,
          maskInfluence: 1,
        },
        {
          id: "eq",
          type: "sound_eq",
          enabled: true,
          eqBands: [6, -6, 3],
        },
      ],
    });

    const filter = canvasFilterFor(clip);
    expect(filter).toBe(
      [
        "brightness(1.1)",
        "contrast(1.1)",
        "blur(4px)",
        "hue-rotate(45deg)",
        "saturate(1.2)",
        "brightness(0.9)",
        "brightness(1.0444)",
        "contrast(2)",
        "brightness(0.6667)",
        "saturate(1.5)",
        "sepia(0.5)",
        "brightness(1.2)",
        "contrast(1.1)",
        "saturate(1.5)",
      ].join(" ")
    );
    // sound_eq is audio-only and never adds a visual term.
    expect(filter).not.toContain("eq");
  });

  it("returns none for identity modifier defaults and maskInfluence 0", () => {
    const defaults = makeClip("c1", "t1", "channel", 0, 4, {
      modifiers: [
        { id: "cb", type: "color_balance", enabled: true },
        { id: "cv", type: "curves", enabled: true },
        {
          id: "wb",
          type: "white_balance",
          enabled: true,
          whiteColor: "#FFFFFF",
        },
        { id: "tm", type: "tone_map", enabled: true, toneKey: 0.18 },
        { id: "eq", type: "sound_eq", enabled: true, eqBands: [1, 2, 3] },
      ],
    });
    expect(canvasFilterFor(defaults)).toBe("none");

    const maskedOut = makeClip("c2", "t1", "channel", 0, 4, {
      modifiers: [
        {
          id: "bc",
          type: "brightness_contrast",
          enabled: true,
          brightness: 0.5,
          contrast: 50,
          maskInfluence: 0,
        },
        { id: "bl", type: "blur", enabled: true, blur: 10, maskInfluence: 0 },
        {
          id: "hc",
          type: "hue_correct",
          enabled: true,
          hueShift: 90,
          satShift: 1,
          valShift: 1,
          maskInfluence: 0,
        },
        {
          id: "cb",
          type: "color_balance",
          enabled: true,
          lift: [2, 2, 2],
          maskInfluence: 0,
        },
        {
          id: "cv",
          type: "curves",
          enabled: true,
          gain: [2, 2, 2],
          maskInfluence: 0,
        },
        {
          id: "wb",
          type: "white_balance",
          enabled: true,
          whiteColor: "#FF0000",
          maskInfluence: 0,
        },
        { id: "tm", type: "tone_map", enabled: true, toneKey: 1, maskInfluence: 0 },
      ],
    });
    expect(canvasFilterFor(maskedOut)).toBe("none");
  });
});

describe("extended timing, layer fields and meta propagation", () => {
  it("freezes source progression for holdStart/holdEnd without breaking effect progress", () => {
    const track = makeTrack("t1", "channel", 0, { channel: 1 });
    const holdClip = makeClip("hold", "t1", "channel", 5, 10, {
      stripType: "movie",
      holdStart: 2,
      holdEnd: 3,
    });
    const manifest = makeManifest([track], [holdClip]);
    const at = (time: number) =>
      evaluateFrame(manifest, time).channels[0].layers[0].localTime;
    expect(at(5)).toBeCloseTo(0, 9);
    expect(at(6)).toBeCloseTo(0, 9);
    expect(at(7.5)).toBeCloseTo(0.5, 9);
    expect(at(9)).toBeCloseTo(2, 9);
    expect(at(13)).toBeCloseTo(5, 9);
    expect(at(14.5)).toBeCloseTo(5, 9);

    // Effect progress is always computed from real timeline time.
    const t1 = makeTrack("t1", "channel", 0, { channel: 1 });
    const t2 = makeTrack("t2", "channel", 1, { channel: 2 });
    const t3 = makeTrack("t3", "channel", 2, { channel: 3 });
    const effectsManifest = makeManifest(
      [t1, t2, t3],
      [
        makeClip("a", "t1", "channel", 0, 6, { stripType: "color" }),
        makeClip("b", "t2", "channel", 0, 6, { stripType: "color" }),
        makeClip("fx", "t3", "channel", 0, 4, {
          stripType: "effect",
          effect: { type: "crossfade" },
          holdStart: 2,
        }),
      ]
    );
    const fxLayer = evaluateFrame(effectsManifest, 3).channels.find(
      (channel) => channel.channel === 3
    )?.layers[0];
    expect(fxLayer?.localTime).toBeCloseTo(1, 9);
    expect(fxLayer?.effect?.progress).toBeCloseTo(0.75, 9);
  });

  it("quantizes strobe source time while keeping keyframe state smooth and carries extended fields", () => {
    const track = makeTrack("t1", "channel", 0, { channel: 1 });
    const clip = makeClip("strobe", "t1", "channel", 0, 5, {
      stripType: "movie",
      strobe: 3,
      pan: -1.5,
      showWaveform: false,
      soundOffset: 0.25,
      multiplyAlpha: true,
      connectedGroupId: "  grp-a  ",
      colorWidth: 640,
      colorHeight: 360,
      modifiers: [
        { id: "m1", type: "tone_map", enabled: true, toneKey: 0.28 },
      ],
      keyframes: {
        opacity: [
          { id: "k1", time: 0, value: 0, easing: "linear" },
          { id: "k2", time: 1, value: 1, easing: "linear" },
        ],
      },
    });
    const manifest = makeManifest([track], [clip], { fps: 30 });
    const layer = evaluateFrame(manifest, 0.35).channels[0].layers[0];

    // 3 frames at 30fps = 0.1s buckets; 0.35s floors to 0.3s.
    expect(layer.localTime).toBeCloseTo(0.3, 9);
    // Keyframe state stays on real local time (0.35), not strobed time.
    expect(layer.state.transform.opacity).toBeCloseTo(0.35, 9);
    expect(layer.canvasFilter).toBe("brightness(1.2) contrast(1.1)");
    expect(layer.strobe).toBe(3);
    expect(layer.pan).toBe(-1.5);
    expect(layer.showWaveform).toBe(false);
    expect(layer.soundOffset).toBe(0.25);
    expect(layer.multiplyAlpha).toBe(true);
    expect(layer.connectedGroupId).toBe("grp-a");
    expect(layer.colorWidth).toBe(640);
    expect(layer.colorHeight).toBe(360);
    expect(layer.modifiers?.[0]).toMatchObject({
      id: "m1",
      type: "tone_map",
      toneKey: 0.28,
    });
  });

  it("propagates meta modifiers/opacity and extended nested fields", () => {
    const t1 = makeTrack("t1", "channel", 0, { channel: 1 });
    const t2 = makeTrack("t2", "channel", 1, { channel: 2 });
    const meta = makeClip("meta-1", "t1", "channel", 0, 10, {
      stripType: "meta",
      transform: { ...DEFAULT_CLIP_TRANSFORM, opacity: 0.5 },
      modifiers: [
        { id: "meta-tone", type: "tone_map", enabled: true, toneKey: 0.28 },
      ],
      metaClips: [
        makeClip("nested-color", "t2", "channel", 0, 5, {
          stripType: "color",
          color: "#123456",
          transform: { ...DEFAULT_CLIP_TRANSFORM, opacity: 0.8 },
          modifiers: [
            { id: "nested-blur", type: "blur", enabled: true, blur: 2 },
          ],
          connectedGroupId: "grp-nested",
          colorWidth: 400,
          colorHeight: 200,
          pan: 0.5,
          showWaveform: true,
          soundOffset: 0.1,
          multiplyAlpha: true,
        }),
      ],
    });
    const manifest = makeManifest([t1, t2], [meta]);
    const layer = evaluateFrame(manifest, 1).channels.find(
      (channel) => channel.channel === 1
    )?.layers[0];
    expect(layer?.stripId).toBe("nested-color");
    expect(layer?.opacity).toBeCloseTo(0.4, 9);
    expect(layer?.canvasFilter).toBe("blur(2px) brightness(1.2) contrast(1.1)");
    expect(layer?.colorWidth).toBe(400);
    expect(layer?.colorHeight).toBe(200);
    expect(layer?.connectedGroupId).toBe("grp-nested");
    expect(layer?.pan).toBe(0.5);
    expect(layer?.showWaveform).toBe(true);
    expect(layer?.soundOffset).toBe(0.1);
    expect(layer?.multiplyAlpha).toBe(true);
    expect(layer?.metaClipId).toBe("meta-1");
    expect(layer?.metaDepth).toBe(1);
  });

  it("tracks nested meta depth and reports circular meta references", () => {
    const t1 = makeTrack("t1", "channel", 0, { channel: 1 });
    const leaf = makeClip("leaf", "t1", "channel", 0, 5, {
      stripType: "color",
      color: "#ffffff",
    });
    const inner = makeClip("inner-meta", "t1", "channel", 0, 5, {
      stripType: "meta",
      metaClips: [leaf],
    });
    const outer = makeClip("outer-meta", "t1", "channel", 0, 10, {
      stripType: "meta",
      metaClips: [inner],
    });
    const manifest = makeManifest([t1], [outer]);
    const layer = evaluateFrame(manifest, 1).channels[0].layers[0];
    expect(layer?.stripId).toBe("leaf");
    expect(layer?.metaClipId).toBe("outer-meta");
    expect(layer?.metaDepth).toBe(2);

    const loopInner = makeClip("loop-b", "t1", "channel", 0, 10, {
      stripType: "meta",
      metaClips: [
        makeClip("loop-a", "t1", "channel", 0, 10, {
          stripType: "meta",
          metaClips: [],
        }),
      ],
    });
    const loopOuter = makeClip("loop-a", "t1", "channel", 0, 10, {
      stripType: "meta",
      metaClips: [loopInner],
    });
    const loopManifest = makeManifest([t1], [loopOuter]);
    const loopFrame = evaluateFrame(loopManifest, 1);
    expect(loopFrame.channels[0].layers).toEqual([]);
    expect(
      loopFrame.diagnostics.some((diag) =>
        diag.message.includes("Circular meta strip reference")
      )
    ).toBe(true);
  });
});
