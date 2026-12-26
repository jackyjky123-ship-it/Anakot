import { describe, expect, it } from "vitest";
import {
  channelOfTrack,
  inferStripType,
  normalizeManifest,
} from "../normalizeManifest";
import {
  DEFAULT_CLIP_TRANSFORM,
  type BlendMode,
  type Clip,
  type EffectStripType,
  type ProjectManifest,
  type StripColorTag,
  type StripFilter,
  type StripModifierType,
  type StripType,
  type Track,
} from "../../types/project";

function makeLegacyTracks(): Track[] {
  return [
    {
      id: "track-motion",
      kind: "motion_gfx",
      name: "Motion GFX",
      muted: false,
      hidden: false,
      locked: false,
      order: 0,
    },
    {
      id: "track-bcut",
      kind: "b_cut",
      name: "B-Cut",
      muted: false,
      hidden: false,
      locked: false,
      order: 1,
    },
    {
      id: "track-acut",
      kind: "a_cut",
      name: "A-Cut",
      muted: false,
      hidden: false,
      locked: false,
      order: 2,
    },
    {
      id: "track-voice",
      kind: "voice",
      name: "Voice",
      muted: false,
      hidden: false,
      locked: false,
      order: 3,
    },
  ];
}

function makeClip(overrides: Partial<Clip> & Pick<Clip, "id" | "trackId" | "kind">): Clip {
  return {
    name: overrides.id,
    timelineStart: 0,
    duration: 2,
    sourceIn: 0,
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
    tracks: makeLegacyTracks(),
    clips: [],
    templates: [],
    createdAt: "2026-12-19T00:00:00Z",
    updatedAt: "2026-12-19T00:00:00Z",
    ...overrides,
  };
}

describe("channelOfTrack", () => {
  it("derives bottom-up channels from legacy order (voice=1, a_cut=2, b_cut=3, motion_gfx=4)", () => {
    const tracks = makeLegacyTracks();
    expect(channelOfTrack(tracks[0], tracks)).toBe(4);
    expect(channelOfTrack(tracks[1], tracks)).toBe(3);
    expect(channelOfTrack(tracks[2], tracks)).toBe(2);
    expect(channelOfTrack(tracks[3], tracks)).toBe(1);
  });

  it("prefers explicit positive integer channel over order derivation", () => {
    const tracks = makeLegacyTracks();
    tracks[2] = { ...tracks[2], channel: 9 };
    expect(channelOfTrack(tracks[2], tracks)).toBe(9);
  });

  it("falls back to derivation when explicit channel is invalid", () => {
    const tracks = makeLegacyTracks();
    tracks[3] = { ...tracks[3], channel: 0 };
    expect(channelOfTrack(tracks[3], tracks)).toBe(1);
  });
});

describe("inferStripType", () => {
  it("maps legacy kinds and image extensions to strip types", () => {
    expect(inferStripType({ kind: "motion_gfx" })).toBe("motion");
    expect(inferStripType({ kind: "voice" })).toBe("sound");
    expect(
      inferStripType({ kind: "b_cut", sourcePath: "assets/b-cut/still.PNG" })
    ).toBe("image");
    expect(
      inferStripType({ kind: "a_cut", sourcePath: "assets/a-cut/video.mp4" })
    ).toBe("movie");
    expect(inferStripType({ kind: "channel" })).toBe("movie");
  });
});

describe("normalizeManifest", () => {
  it("assigns unique positive channels and bumps duplicates", () => {
    const manifest = makeManifest({
      tracks: [
        { ...makeLegacyTracks()[0], id: "t-1", channel: 2 },
        { ...makeLegacyTracks()[1], id: "t-2", channel: 2 },
        { ...makeLegacyTracks()[2], id: "t-3", channel: 0 },
      ],
    });

    const normalized = normalizeManifest(manifest);
    expect(normalized.tracks.map((t) => t.channel)).toEqual([2, 3, 1]);
  });

  it("infers stripType for legacy clips while leaving unset optional fields absent", () => {
    const manifest = makeManifest({
      clips: [
        makeClip({ id: "m", trackId: "track-motion", kind: "motion_gfx" }),
        makeClip({
          id: "i",
          trackId: "track-bcut",
          kind: "b_cut",
          sourcePath: "assets/b-cut/cover.webp",
        }),
        makeClip({
          id: "v",
          trackId: "track-acut",
          kind: "a_cut",
          sourcePath: "assets/a-cut/main.mov",
        }),
        makeClip({ id: "a", trackId: "track-voice", kind: "voice" }),
      ],
    });

    const originalSnapshot = structuredClone(manifest);
    const normalized = normalizeManifest(manifest);

    // Does not mutate input
    expect(manifest).toEqual(originalSnapshot);

    expect(normalized.tracks.map((t) => t.channel)).toEqual([4, 3, 2, 1]);
    expect(normalized.clips.map((c) => c.stripType)).toEqual([
      "motion",
      "image",
      "movie",
      "sound",
    ]);
    expect(normalized.clips[0].blendMode).toBeUndefined();
    expect(normalized.clips[0].modifiers).toBeUndefined();
    expect(normalized.markers).toBeUndefined();
  });

  it("drops unknown enum values back to defaults instead of throwing", () => {
    const manifest = makeManifest({
      clips: [
        makeClip({
          id: "bad-enums",
          trackId: "track-acut",
          kind: "a_cut",
          stripType: "multicam" as StripType,
          blendMode: "linear_burn" as BlendMode,
          filter: "lanczos" as StripFilter,
          colorTag: "magenta" as StripColorTag,
          effect: { type: "unknown_fx" as EffectStripType, blur: 50 },
          modifiers: [
            {
              id: "bad-mod",
              type: "equalizer" as StripModifierType,
              enabled: true,
            },
            {
              id: "ok-mod",
              type: "blur",
              enabled: true,
              blur: 4,
            },
          ],
          text: {
            text: "Hi",
            size: 40,
            color: "#FFFFFF",
            align: "justify" as "left",
            valign: "baseline" as "top",
          },
        }),
      ],
    });

    const normalized = normalizeManifest(manifest);
    const clip = normalized.clips[0];
    expect(clip.stripType).toBe("movie");
    expect(clip.blendMode).toBeUndefined();
    expect(clip.filter).toBeUndefined();
    expect(clip.colorTag).toBeUndefined();
    expect(clip.effect).toBeUndefined();
    expect(clip.modifiers).toEqual([
      { id: "ok-mod", type: "blur", enabled: true, blur: 4 },
    ]);
    expect(clip.text?.align).toBe("left");
    expect(clip.text?.valign).toBeUndefined();
  });

  it("clamps numeric fields and stably sorts markers with time >= 0", () => {
    const manifest = makeManifest({
      clips: [
        makeClip({
          id: "clamped",
          trackId: "track-acut",
          kind: "a_cut",
          duration: -3,
          transform: { x: 10, y: 20, scale: -2, rotation: 15, opacity: 1.8 },
          saturation: -0.5,
          multiply: -2,
          effect: { type: "gaussian_blur", blur: 150 },
          modifiers: [
            {
              id: "bc",
              type: "brightness_contrast",
              enabled: true,
              brightness: -5,
              contrast: 250,
            },
            {
              id: "bl",
              type: "blur",
              enabled: true,
              blur: -10,
            },
          ],
        }),
      ],
      markers: [
        { id: "m-3", name: "Late", time: 5 },
        { id: "m-1", name: "Neg A", time: -3 },
        { id: "m-2", name: "Neg B", time: 0 },
        { id: "m-4", name: "Mid", time: 2 },
      ],
    });

    const normalized = normalizeManifest(manifest);
    const clip = normalized.clips[0];
    expect(clip.duration).toBeGreaterThan(0);
    expect(clip.transform.scale).toBeGreaterThan(0);
    expect(clip.transform.opacity).toBe(1);
    expect(clip.saturation).toBe(0);
    expect(clip.multiply).toBe(0);
    expect(clip.effect?.blur).toBe(100);
    expect(clip.modifiers?.[0].brightness).toBe(-1);
    expect(clip.modifiers?.[0].contrast).toBe(100);
    expect(clip.modifiers?.[1].blur).toBe(0);
    expect(normalized.markers?.map((m) => [m.id, m.time])).toEqual([
      ["m-1", 0],
      ["m-2", 0],
      ["m-4", 2],
      ["m-3", 5],
    ]);
  });

  it("is idempotent and preserves clip ordering", () => {
    const manifest = makeManifest({
      clips: [
        makeClip({ id: "c-2", trackId: "track-bcut", kind: "b_cut", timelineStart: 5 }),
        makeClip({ id: "c-1", trackId: "track-acut", kind: "a_cut", timelineStart: 0 }),
      ],
      markers: [
        { id: "mk-b", name: "B", time: 4 },
        { id: "mk-a", name: "A", time: 1 },
      ],
    });

    const once = normalizeManifest(manifest);
    const twice = normalizeManifest(once);
    expect(twice).toEqual(once);
    expect(once.clips.map((c) => c.id)).toEqual(["c-2", "c-1"]);
  });

  it("normalizes Wave A Blender VSE fields (metaClips, transform scaleX/Y, color tags, modifiers, previewRange, colorManagement)", () => {
    const manifest = makeManifest({
      startFrame: -5.4,
      endFrame: 250.9,
      previewRange: { enabled: true, start: -2, end: -1 },
      colorManagement: { viewTransform: "agx", exposure: 25, gamma: 0.01 },
      clips: [
        makeClip({
          id: "meta-1",
          trackId: "track-bcut",
          kind: "b_cut",
          stripType: "meta",
          colorTag: "teal",
          pan: -5,
          strobe: 0,
          holdStart: -3,
          holdEnd: -2,
          transform: {
            ...DEFAULT_CLIP_TRANSFORM,
            scaleX: 0,
            scaleY: -2,
            originX: 0.5,
            originY: 0.5,
          },
          modifiers: [
            {
              id: "cb-1",
              type: "color_balance",
              enabled: true,
              maskInfluence: 2.5,
              lift: [1, 1, 1],
              gamma: [1, 1, 1],
              gain: [1, 1, 1],
            },
            {
              id: "eq-1",
              type: "sound_eq",
              enabled: true,
              eqBands: [0, 3, -2],
            },
          ],
          metaClips: [
            makeClip({
              id: "nested-1",
              trackId: "track-acut",
              kind: "a_cut",
              duration: -1,
              colorTag: "pink",
            }),
          ],
        }),
      ],
    });

    const normalized = normalizeManifest(manifest);
    expect(normalized.startFrame).toBe(0);
    expect(normalized.endFrame).toBe(250);
    expect(normalized.previewRange).toEqual({ enabled: true, start: 0, end: 0 });
    expect(normalized.colorManagement).toEqual({
      viewTransform: "agx",
      exposure: 10,
      gamma: 0.1,
    });

    const meta = normalized.clips[0];
    expect(meta.stripType).toBe("meta");
    expect(meta.colorTag).toBe("teal");
    expect(meta.pan).toBe(-2);
    expect(meta.strobe).toBe(1);
    expect(meta.holdStart).toBe(0);
    expect(meta.holdEnd).toBe(0);
    expect(meta.transform.scaleX).toBeGreaterThan(0);
    expect(meta.transform.scaleY).toBeGreaterThan(0);
    expect(meta.modifiers).toHaveLength(2);
    expect(meta.modifiers?.[0].maskInfluence).toBe(1);
    expect(meta.metaClips?.[0].duration).toBeGreaterThan(0);
    expect(meta.metaClips?.[0].colorTag).toBe("pink");
    expect(meta.metaClips?.[0].stripType).toBe("movie");
  });

  it("normalizes extended clip fields and recursively covers metaClips idempotently", () => {
    const manifest = makeManifest({
      clips: [
        makeClip({
          id: "ext",
          trackId: "track-acut",
          kind: "a_cut",
          connectedGroupId: "  grp-1  ",
          reverseFrames: true,
          showWaveform: true,
          soundOffset: 42,
          multiplyAlpha: true,
          pan: 3,
          strobe: 2,
          holdStart: 1.5,
          holdEnd: 2.5,
          colorWidth: 320,
          colorHeight: 240,
          metaClips: [
            makeClip({
              id: "inner",
              trackId: "track-acut",
              kind: "a_cut",
              connectedGroupId: " inner ",
              reverseFrames: true,
              showWaveform: false,
              soundOffset: -30,
              multiplyAlpha: false,
              pan: -4,
              holdStart: -2,
              holdEnd: 3,
              colorWidth: -5,
              colorHeight: 0,
              metaClips: [
                makeClip({
                  id: "deep",
                  trackId: "track-bcut",
                  kind: "b_cut",
                  connectedGroupId: "   ",
                  reverseFrames: true,
                }),
              ],
            }),
          ],
        }),
        makeClip({
          id: "bad",
          trackId: "track-bcut",
          kind: "b_cut",
          connectedGroupId: "   ",
          reverseFrames: "yes" as unknown as boolean,
          showWaveform: 1 as unknown as boolean,
          soundOffset: Number.NaN,
          multiplyAlpha: "no" as unknown as boolean,
          pan: Number.POSITIVE_INFINITY,
          strobe: Number.NaN,
          holdStart: Number.NEGATIVE_INFINITY,
          holdEnd: "x" as unknown as number,
          colorWidth: Number.NaN,
          colorHeight: Number.NaN,
          metaClips: null as unknown as Clip[],
        }),
      ],
    });

    const once = normalizeManifest(manifest);
    const twice = normalizeManifest(once);
    expect(twice).toEqual(once);

    const ext = once.clips[0];
    expect(ext.connectedGroupId).toBe("grp-1");
    expect(ext.reverseFrames).toBe(true);
    expect(ext.showWaveform).toBe(true);
    expect(ext.soundOffset).toBe(10);
    expect(ext.multiplyAlpha).toBe(true);
    expect(ext.pan).toBe(2);
    expect(ext.strobe).toBe(2);
    expect(ext.holdStart).toBe(1.5);
    expect(ext.holdEnd).toBe(2.5);
    expect(ext.colorWidth).toBe(320);
    expect(ext.colorHeight).toBe(240);

    const inner = ext.metaClips?.[0];
    expect(inner?.connectedGroupId).toBe("inner");
    expect(inner?.soundOffset).toBe(-10);
    expect(inner?.pan).toBe(-2);
    expect(inner?.holdStart).toBe(0);
    expect(inner?.holdEnd).toBe(3);
    expect(inner?.colorWidth).toBe(1);
    expect(inner?.colorHeight).toBe(1);
    expect(inner?.showWaveform).toBe(false);
    expect(inner?.multiplyAlpha).toBe(false);
    expect(inner?.metaClips?.[0].connectedGroupId).toBeUndefined();
    expect(inner?.metaClips?.[0].reverseFrames).toBe(true);

    const bad = once.clips[1];
    expect(bad.connectedGroupId).toBeUndefined();
    expect(bad.reverseFrames).toBeUndefined();
    expect(bad.showWaveform).toBeUndefined();
    expect(bad.soundOffset).toBeUndefined();
    expect(bad.multiplyAlpha).toBeUndefined();
    expect(bad.pan).toBeUndefined();
    expect(bad.strobe).toBeUndefined();
    expect(bad.holdStart).toBeUndefined();
    expect(bad.holdEnd).toBeUndefined();
    expect(bad.colorWidth).toBeUndefined();
    expect(bad.colorHeight).toBeUndefined();
    expect(bad.metaClips).toBeUndefined();
  });

  it("normalizes all modifier types' fields with clamps, defaults and padding", () => {
    const manifest = makeManifest({
      clips: [
        makeClip({
          id: "mods",
          trackId: "track-acut",
          kind: "a_cut",
          modifiers: [
            {
              id: "  bc  ",
              type: "brightness_contrast",
              enabled: true,
              name: "  Bright  ",
              brightness: 5,
              contrast: -200,
              maskInfluence: -1,
            },
            {
              id: "cb",
              type: "color_balance",
              enabled: false,
              lift: [2.5, -1, 0.5],
              gamma: [1, 1] as unknown as [number, number, number],
              gain: [Number.NaN, 1, 3],
            },
            {
              id: "curve",
              type: "curves",
              enabled: true,
              lift: [0, 0, 0],
              gamma: [2, 2, 2],
              gain: [2, 2, 2],
            },
            {
              id: "hue",
              type: "hue_correct",
              enabled: true,
              hueShift: 400,
              satShift: -5,
              valShift: 5,
            },
            {
              id: "wb",
              type: "white_balance",
              enabled: true,
              whiteColor: "not-a-color",
            },
            {
              id: "wb2",
              type: "white_balance",
              enabled: true,
              whiteColor: "#0f0",
            },
            {
              id: "tone",
              type: "tone_map",
              enabled: true,
              toneKey: 5,
            },
            {
              id: "eq",
              type: "sound_eq",
              enabled: true,
              eqBands: [20, -30, "x" as unknown as number],
            },
            {
              id: "eq-short",
              type: "sound_eq",
              enabled: true,
              eqBands: [1],
            },
            {
              id: "   ",
              type: "blur",
              enabled: true,
              blur: 2,
            },
            {
              id: "bad-id",
              type: "blur",
              enabled: true,
              name: 5 as unknown as string,
              blur: -4,
            },
          ],
        }),
      ],
    });

    const once = normalizeManifest(manifest);
    const twice = normalizeManifest(once);
    expect(twice).toEqual(once);

    const mods = once.clips[0].modifiers ?? [];
    expect(mods.map((mod) => mod.id)).toEqual([
      "bc",
      "cb",
      "curve",
      "hue",
      "wb",
      "wb2",
      "tone",
      "eq",
      "eq-short",
      "bad-id",
    ]);

    expect(mods[0]).toMatchObject({
      id: "bc",
      name: "Bright",
      enabled: true,
      brightness: 1,
      contrast: -100,
      maskInfluence: 0,
    });
    expect(mods[1].lift).toEqual([2, 0, 0.5]);
    expect(mods[1].gamma).toEqual([1, 1, 1]);
    expect(mods[1].gain).toEqual([1, 1, 2]);
    expect(mods[2].lift).toEqual([0, 0, 0]);
    expect(mods[2].gamma).toEqual([2, 2, 2]);
    expect(mods[2].gain).toEqual([2, 2, 2]);
    expect(mods[3].hueShift).toBe(180);
    expect(mods[3].satShift).toBe(-1);
    expect(mods[3].valShift).toBe(2);
    expect(mods[4].whiteColor).toBe("#FFFFFF");
    expect(mods[5].whiteColor).toBe("#0f0");
    expect(mods[6].toneKey).toBe(1);
    expect(mods[7].eqBands).toEqual([12, -12, 0]);
    expect(mods[8].eqBands).toEqual([1, 0, 0]);
    expect(mods[9].name).toBeUndefined();
    expect(mods[9].enabled).toBe(true);
    expect(mods[9].blur).toBe(0);
  });

  it("drops invalid previewRange/colorManagement containers instead of keeping them", () => {
    const manifest = makeManifest({
      previewRange: "bad" as unknown as ProjectManifest["previewRange"],
      colorManagement: 12 as unknown as ProjectManifest["colorManagement"],
    });
    const normalized = normalizeManifest(manifest);
    expect(normalized.previewRange).toBeUndefined();
    expect(normalized.colorManagement).toBeUndefined();
  });
});
