import { beforeEach, describe, expect, it } from "vitest";
import {
  DEFAULT_ZOOM,
  MAX_ZOOM,
  MIN_ZOOM,
  SNAP_SETTINGS_STORAGE_KEY,
  useEditorStore,
} from "../useEditorStore";
import { channelOfTrack, normalizeManifest } from "../../engine/normalizeManifest";
import {
  DEFAULT_CLIP_TRANSFORM,
  TRACK_KIND_ORDER,
  type Clip,
  type EasingType,
  type Keyframe,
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
    duration: 4,
    sourceIn: 0,
    sourceDuration: 20,
    transform: { ...DEFAULT_CLIP_TRANSFORM },
    volume: 1,
    ...overrides,
  };
}

function makeManifest(clips: Clip[] = [makeClip()]): ProjectManifest {
  const tracks: Track[] = TRACK_KIND_ORDER.map((kind, index) => ({
    id: `track-${kind === "motion_gfx" ? "motion" : kind === "b_cut" ? "bcut" : kind === "a_cut" ? "acut" : "voice"}`,
    kind,
    name: kind,
    muted: false,
    hidden: false,
    locked: false,
    order: index,
  }));
  return {
    version: "1.0.0",
    id: "proj-test",
    name: "Test Project",
    rootDir: "/tmp/project",
    width: 1920,
    height: 1080,
    fps: 30,
    tracks,
    clips,
    templates: [],
    createdAt: "2026-12-14T00:00:00Z",
    updatedAt: "2026-12-14T00:00:00Z",
  };
}

function kf(
  id: string,
  time: number,
  value: number,
  easing: EasingType = "linear"
): Keyframe {
  return { id, time, value, easing };
}

function load(clips: Clip[] = [makeClip()]): ProjectManifest {
  const manifest = makeManifest(clips);
  useEditorStore.getState().loadProject(manifest);
  return manifest;
}

beforeEach(() => {
  useEditorStore.getState().reset();
});

describe("project lifecycle", () => {
  it("loadProject / initialize populate state and reset transient state", () => {
    const manifest = makeManifest([
      makeClip({ id: "a", timelineStart: 0, duration: 3 }),
      makeClip({ id: "b", timelineStart: 4, duration: 2 }),
    ]);
    useEditorStore.getState().initialize(manifest);
    const state = useEditorStore.getState();
    expect(state.manifest?.id).toBe("proj-test");
    expect(state.projectRoot).toBe("/tmp/project");
    expect(state.duration).toBe(6);
    expect(state.currentTime).toBe(0);
    expect(state.isPlaying).toBe(false);
    expect(state.selectedClipIds).toEqual([]);
    expect(state.selectedKeyframe).toBeNull();
    expect(state.canUndo()).toBe(false);
    expect(state.canRedo()).toBe(false);
  });

  it("clones manifest input so external mutation does not affect store", () => {
    const manifest = makeManifest();
    useEditorStore.getState().loadProject(manifest);
    manifest.clips[0].name = "Mutated";
    expect(useEditorStore.getState().manifest?.clips[0].name).toBe("Clip 1");
  });
});

describe("playback, transport and UI state", () => {
  it("clamps currentTime to duration and supports seek", () => {
    load([makeClip({ duration: 5 })]);
    const store = useEditorStore.getState();
    store.setCurrentTime(2.5);
    expect(useEditorStore.getState().currentTime).toBe(2.5);
    useEditorStore.getState().setCurrentTime(99);
    expect(useEditorStore.getState().currentTime).toBe(5);
    useEditorStore.getState().setCurrentTime(-10);
    expect(useEditorStore.getState().currentTime).toBe(0);
    useEditorStore.getState().seek(3);
    expect(useEditorStore.getState().currentTime).toBe(3);
  });

  it("play/pause/togglePlayback/stop", () => {
    load();
    useEditorStore.getState().play();
    expect(useEditorStore.getState().isPlaying).toBe(true);
    useEditorStore.getState().pause();
    expect(useEditorStore.getState().isPlaying).toBe(false);
    useEditorStore.getState().togglePlayback();
    expect(useEditorStore.getState().isPlaying).toBe(true);
    useEditorStore.getState().setCurrentTime(2);
    useEditorStore.getState().stop();
    expect(useEditorStore.getState().isPlaying).toBe(false);
    expect(useEditorStore.getState().currentTime).toBe(0);
  });

  it("loop, volume, mute, and tool mode setters", () => {
    load();
    useEditorStore.getState().toggleLoop();
    expect(useEditorStore.getState().loop).toBe(true);
    useEditorStore.getState().setLoop(false);
    expect(useEditorStore.getState().loop).toBe(false);

    useEditorStore.getState().setVolume(1.5);
    expect(useEditorStore.getState().volume).toBe(1);
    useEditorStore.getState().setVolume(-0.5);
    expect(useEditorStore.getState().volume).toBe(0);
    useEditorStore.getState().setVolume(0.4);
    expect(useEditorStore.getState().volume).toBe(0.4);
    useEditorStore.getState().toggleMute();
    expect(useEditorStore.getState().muted).toBe(true);
    useEditorStore.getState().setMuted(false);
    expect(useEditorStore.getState().muted).toBe(false);

    useEditorStore.getState().setToolMode("split");
    expect(useEditorStore.getState().toolMode).toBe("split");
  });

  it("magnet, keyframes toggles and zoom controls", () => {
    load([makeClip({ duration: 10 })]);
    const initialMagnet = useEditorStore.getState().magnetEnabled;
    useEditorStore.getState().toggleMagnet();
    expect(useEditorStore.getState().magnetEnabled).toBe(!initialMagnet);
    useEditorStore.getState().toggleMagnet(true);
    expect(useEditorStore.getState().magnetEnabled).toBe(true);

    const initialKf = useEditorStore.getState().showKeyframes;
    useEditorStore.getState().toggleKeyframes();
    expect(useEditorStore.getState().showKeyframes).toBe(!initialKf);
    useEditorStore.getState().toggleKeyframes(true);
    expect(useEditorStore.getState().showKeyframes).toBe(true);

    expect(useEditorStore.getState().zoom).toBe(DEFAULT_ZOOM);
    useEditorStore.getState().zoomIn();
    expect(useEditorStore.getState().zoom).toBeGreaterThan(DEFAULT_ZOOM);
    useEditorStore.getState().zoomOut();
    expect(useEditorStore.getState().zoom).toBeCloseTo(DEFAULT_ZOOM, 9);
    useEditorStore.getState().setZoom(99999);
    expect(useEditorStore.getState().zoom).toBe(MAX_ZOOM);
    useEditorStore.getState().setZoom(0);
    expect(useEditorStore.getState().zoom).toBe(MIN_ZOOM);

    useEditorStore.getState().zoomFit(1000);
    const fitZoom = useEditorStore.getState().zoom;
    expect(fitZoom).toBeGreaterThanOrEqual(MIN_ZOOM);
    expect(fitZoom).toBeLessThanOrEqual(MAX_ZOOM);
    expect(fitZoom).toBeCloseTo((1000 - 24) / 10, 6);
  });
});

describe("selection", () => {
  function loadTwo(): void {
    load([
      makeClip({ id: "a", timelineStart: 0, duration: 3 }),
      makeClip({ id: "b", timelineStart: 4, duration: 3 }),
      makeClip({ id: "c", timelineStart: 8, duration: 2 }),
    ]);
  }

  it("selectClip replaces, additive adds, filters unknown ids, and does not record history", () => {
    loadTwo();
    useEditorStore.getState().selectClip("a");
    expect(useEditorStore.getState().selectedClipIds).toEqual(["a"]);
    useEditorStore.getState().selectClip("b", true);
    expect(useEditorStore.getState().selectedClipIds).toEqual(["a", "b"]);
    useEditorStore.getState().selectClip(["b", "c", "ghost"]);
    expect(useEditorStore.getState().selectedClipIds).toEqual(["b", "c"]);
    expect(useEditorStore.getState().canUndo()).toBe(false);
    useEditorStore.getState().clearSelection();
    expect(useEditorStore.getState().selectedClipIds).toEqual([]);
    expect(useEditorStore.getState().selectedKeyframe).toBeNull();
  });

  it("selectKeyframe supports positional, object, and null arguments", () => {
    load([
      makeClip({
        keyframes: { x: [kf("k1", 0, 0), kf("k2", 1, 10)] },
      }),
    ]);
    useEditorStore.getState().selectKeyframe("clip-1", "x", "k2");
    expect(useEditorStore.getState().selectedKeyframe).toEqual({
      clipId: "clip-1",
      property: "x",
      keyframeId: "k2",
    });
    useEditorStore.getState().selectKeyframe({
      clipId: "clip-1",
      property: "x",
      keyframeId: "k1",
    });
    expect(useEditorStore.getState().selectedKeyframe?.keyframeId).toBe("k1");
    useEditorStore.getState().selectKeyframe(null);
    expect(useEditorStore.getState().selectedKeyframe).toBeNull();
  });

  it("clears selectedKeyframe if its clip is no longer selected", () => {
    loadTwo();
    useEditorStore.getState().selectClip("a");
    useEditorStore.getState().selectKeyframe("a", "x", "kf");
    useEditorStore.getState().selectClip("b");
    expect(useEditorStore.getState().selectedKeyframe).toBeNull();
  });
});

describe("split, delete, trim, move, update with undo/redo", () => {
  it("splitClip updates manifest, clamps/prunes compile and supports undo/redo", () => {
    load([
      makeClip({
        id: "clip-1",
        timelineStart: 0,
        duration: 4,
        sourceIn: 0,
        keyframes: { x: [kf("k1", 0, 0), kf("k2", 3, 30)] },
      }),
    ]);
    useEditorStore.getState().selectClip("clip-1");
    useEditorStore.getState().selectKeyframe("clip-1", "x", "k2");
    useEditorStore.getState().splitClip("clip-1", 1);

    let state = useEditorStore.getState();
    expect(state.manifest?.clips).toHaveLength(2);
    expect(state.manifest?.clips[0].duration).toBe(1);
    expect(state.manifest?.clips[1].timelineStart).toBe(1);
    expect(state.manifest?.clips[1].sourceIn).toBe(1);
    expect(state.duration).toBe(4);
    expect(state.canUndo()).toBe(true);
    // k2 moved to right clip; selection keyed to left clip is stale and pruned
    expect(state.selectedKeyframe).toBeNull();
    expect(state.selectedClipIds).toEqual(["clip-1"]);

    state.undo();
    state = useEditorStore.getState();
    expect(state.manifest?.clips).toHaveLength(1);
    expect(state.canRedo()).toBe(true);
    state.redo();
    expect(useEditorStore.getState().manifest?.clips).toHaveLength(2);
  });

  it("split no-op near boundaries does not create history", () => {
    load([makeClip({ id: "clip-1", timelineStart: 2, duration: 4 })]);
    useEditorStore.getState().splitClip("clip-1", 2.01);
    const state = useEditorStore.getState();
    expect(state.manifest?.clips).toHaveLength(1);
    expect(state.canUndo()).toBe(false);
  });

  it("splitAtPlayhead splits selected clips when selection exists, otherwise all clips under playhead", () => {
    load([
      makeClip({ id: "a", timelineStart: 0, duration: 4 }),
      makeClip({ id: "b", timelineStart: 0, duration: 4 }),
    ]);
    useEditorStore.getState().setCurrentTime(2);
    // No selection: both clips split
    useEditorStore.getState().splitAtPlayhead();
    expect(useEditorStore.getState().manifest?.clips).toHaveLength(4);
    expect(useEditorStore.getState().duration).toBe(4);
    useEditorStore.getState().undo();
    expect(useEditorStore.getState().manifest?.clips).toHaveLength(2);

    // With selection: only selected clip split
    useEditorStore.getState().selectClip("a");
    useEditorStore.getState().splitAtPlayhead();
    const ids = useEditorStore.getState().manifest?.clips.map((c) => c.id);
    expect(ids).toHaveLength(3);
    expect(ids?.filter((id) => id === "b")).toHaveLength(1);
  });

  it("deleteSelected deletes clips, prunes selection/keyframe, and is undoable", () => {
    load([
      makeClip({
        id: "a",
        timelineStart: 0,
        duration: 4,
        keyframes: { x: [kf("k1", 0, 5)] },
      }),
      makeClip({ id: "b", timelineStart: 5, duration: 2 }),
    ]);
    useEditorStore.getState().selectClip("a");
    useEditorStore.getState().selectKeyframe("a", "x", "k1");
    useEditorStore.getState().deleteSelected();

    let state = useEditorStore.getState();
    expect(state.manifest?.clips.map((c) => c.id)).toEqual(["b"]);
    expect(state.selectedClipIds).toEqual([]);
    expect(state.selectedKeyframe).toBeNull();
    expect(state.duration).toBe(7); // b at 5 + 2
    expect(state.canUndo()).toBe(true);

    state.undo();
    state = useEditorStore.getState();
    expect(state.manifest?.clips).toHaveLength(2);
    expect(state.manifest?.clips[0].keyframes?.x?.[0].id).toBe("k1");
    state.redo();
    expect(useEditorStore.getState().manifest?.clips).toHaveLength(1);
  });

  it("deleteSelected removes selected keyframe when no clips are selected", () => {
    load([
      makeClip({
        id: "a",
        keyframes: { opacity: [kf("o1", 0, 0), kf("o2", 2, 1)] },
      }),
    ]);
    useEditorStore.getState().selectKeyframe("a", "opacity", "o1");
    useEditorStore.getState().deleteSelected();
    expect(
      useEditorStore.getState().manifest?.clips[0].keyframes?.opacity
    ).toHaveLength(1);
    expect(useEditorStore.getState().selectedKeyframe).toBeNull();
    useEditorStore.getState().undo();
    expect(
      useEditorStore.getState().manifest?.clips[0].keyframes?.opacity
    ).toHaveLength(2);
  });

  it("moveClip clamps to >= 0 and supports undo/redo", () => {
    load([makeClip({ id: "a", timelineStart: 2, duration: 3 })]);
    useEditorStore.getState().moveClip("a", 4.5);
    expect(useEditorStore.getState().manifest?.clips[0].timelineStart).toBe(4.5);
    expect(useEditorStore.getState().duration).toBe(7.5);
    useEditorStore.getState().moveClip("a", -3);
    expect(useEditorStore.getState().manifest?.clips[0].timelineStart).toBe(0);
    useEditorStore.getState().undo();
    expect(useEditorStore.getState().manifest?.clips[0].timelineStart).toBe(4.5);
    useEditorStore.getState().undo();
    expect(useEditorStore.getState().manifest?.clips[0].timelineStart).toBe(2);
  });

  it("trimClip clamps to MIN_CLIP_DURATION/sourceDuration and is undoable", () => {
    load([
      makeClip({
        id: "a",
        timelineStart: 2,
        duration: 3,
        sourceIn: 1,
        sourceDuration: 5,
        keyframes: { x: [kf("k1", 0, 0), kf("k2", 2, 10)] },
      }),
    ]);
    useEditorStore.getState().trimClip("a", "start", 3);
    let clip = useEditorStore.getState().manifest!.clips[0];
    expect(clip.timelineStart).toBe(3);
    expect(clip.duration).toBe(2);
    expect(clip.sourceIn).toBe(2);
    expect(clip.keyframes?.x?.map((k) => k.time)).toEqual([0, 1]);

    useEditorStore.getState().trimClip("a", "end", 100);
    clip = useEditorStore.getState().manifest!.clips[0];
    expect(clip.duration).toBe(3); // sourceDuration 5 - sourceIn 2

    useEditorStore.getState().trimClip("a", "end", 3);
    clip = useEditorStore.getState().manifest!.clips[0];
    expect(clip.duration).toBeCloseTo(0.05, 9);

    useEditorStore.getState().undo();
    expect(useEditorStore.getState().manifest!.clips[0].duration).toBe(3);
  });

  it("updateClipTransform and updateClipProp are undoable and no-op updates are ignored", () => {
    load([makeClip({ id: "a" })]);
    useEditorStore.getState().updateClipTransform("a", { x: 12, opacity: 0.5 });
    expect(useEditorStore.getState().manifest!.clips[0].transform).toMatchObject({
      x: 12,
      opacity: 0.5,
      y: 0,
    });
    useEditorStore.getState().updateClipTransform("a", { x: 12 });
    // Only one history entry so far (second update had no change)
    expect(useEditorStore.getState().history.past).toHaveLength(1);

    useEditorStore.getState().updateClipProp("a", "headline", "Hello");
    expect(useEditorStore.getState().manifest!.clips[0].props).toEqual({
      headline: "Hello",
    });
    useEditorStore.getState().undo();
    expect(useEditorStore.getState().manifest!.clips[0].props).toBeUndefined();
    useEditorStore.getState().undo();
    expect(useEditorStore.getState().manifest!.clips[0].transform.x).toBe(0);
  });

  it("updateClip supports patch and updater function", () => {
    load([makeClip({ id: "a", name: "Old" })]);
    useEditorStore.getState().updateClip("a", { name: "New", duration: 5 });
    expect(useEditorStore.getState().manifest!.clips[0]).toMatchObject({
      name: "New",
      duration: 5,
    });
    useEditorStore.getState().updateClip("a", (clip) => ({
      ...clip,
      volume: 0.5,
    }));
    expect(useEditorStore.getState().manifest!.clips[0].volume).toBe(0.5);
    expect(useEditorStore.getState().duration).toBe(5);
  });

  it("commit / withHistory can apply custom manifest updates", () => {
    load([makeClip({ id: "a" })]);
    useEditorStore.getState().withHistory((manifest) => ({
      ...manifest,
      name: "Renamed",
    }));
    expect(useEditorStore.getState().manifest?.name).toBe("Renamed");
    expect(useEditorStore.getState().canUndo()).toBe(true);
    useEditorStore.getState().undo();
    expect(useEditorStore.getState().manifest?.name).toBe("Test Project");
  });
});

describe("keyframe actions", () => {
  it("add/retime/remove keyframes update state, selection and history", () => {
    load([makeClip({ id: "a", duration: 5 })]);
    const created = useEditorStore
      .getState()
      .addKeyframeForProperty("a", "x", { time: 2, value: 100 });
    expect(created).not.toBeNull();
    expect(created!.id).toBeTruthy();
    expect(created!.easing).toBe("linear");

    useEditorStore.getState().addKeyframeForProperty("a", "x", {
      time: 0,
      value: 0,
      easing: "easeIn",
    });
    let frames = useEditorStore.getState().manifest!.clips[0].keyframes!.x!;
    expect(frames.map((f) => f.time)).toEqual([0, 2]);

    useEditorStore.getState().selectKeyframe("a", "x", created!.id);
    useEditorStore.getState().retimeKeyframe("a", "x", created!.id, -1);
    frames = useEditorStore.getState().manifest!.clips[0].keyframes!.x!;
    expect(frames.map((f) => f.time)).toEqual([-1, 0]);
    expect(useEditorStore.getState().selectedKeyframe?.keyframeId).toBe(
      created!.id
    );

    useEditorStore.getState().removeSelectedKeyframe();
    frames = useEditorStore.getState().manifest!.clips[0].keyframes!.x!;
    expect(frames).toHaveLength(1);
    expect(frames[0].time).toBe(0);
    expect(useEditorStore.getState().selectedKeyframe).toBeNull();

    useEditorStore.getState().undo();
    expect(
      useEditorStore.getState().manifest!.clips[0].keyframes!.x
    ).toHaveLength(2);
  });

  it("removes empty keyframe property maps", () => {
    load([
      makeClip({
        id: "a",
        keyframes: { x: [kf("k1", 0, 5)] },
      }),
    ]);
    useEditorStore.getState().removeKeyframe("a", "x", "k1");
    expect(useEditorStore.getState().manifest!.clips[0].keyframes).toBeUndefined();
  });
});

describe("clipboard cut/paste", () => {
  function loadForClipboard(): void {
    load([
      makeClip({
        id: "a",
        trackId: "track-bcut",
        timelineStart: 1,
        duration: 2,
        sourceIn: 1,
        keyframes: { x: [kf("ka", 0, 0), kf("kb", 1, 10)] },
      }),
      makeClip({
        id: "b",
        trackId: "track-bcut",
        timelineStart: 4,
        duration: 2,
        sourceIn: 0,
      }),
      makeClip({
        id: "long",
        trackId: "track-motion",
        kind: "motion_gfx",
        timelineStart: 0,
        duration: 10,
      }),
    ]);
  }

  it("cutSelected removes clips undoably, fills clipboard, and prunes selection", () => {
    loadForClipboard();
    useEditorStore.getState().selectClip(["a", "b"]);
    useEditorStore.getState().selectKeyframe("a", "x", "ka");
    useEditorStore.getState().cutSelected();

    let state = useEditorStore.getState();
    expect(state.manifest?.clips.map((c) => c.id)).toEqual(["long"]);
    expect(state.clipboard.map((c) => c.id)).toEqual(["a", "b"]);
    expect(state.selectedClipIds).toEqual([]);
    expect(state.selectedKeyframe).toBeNull();
    expect(state.canUndo()).toBe(true);

    state.undo();
    state = useEditorStore.getState();
    expect(state.manifest?.clips.map((c) => c.id)).toEqual(["a", "b", "long"]);
    // Clipboard remains available after undo
    expect(state.clipboard).toHaveLength(2);
  });

  it("pasteClipboard pastes at playhead preserving offsets, new ids, and selects pasted clips", () => {
    loadForClipboard();
    useEditorStore.getState().selectClip(["a", "b"]);
    useEditorStore.getState().cutSelected();
    useEditorStore.getState().setCurrentTime(2.5);
    useEditorStore.getState().pasteClipboard();

    let state = useEditorStore.getState();
    const pasted = state.manifest!.clips.filter(
      (c) => c.id !== "long"
    );
    expect(pasted).toHaveLength(2);
    // Original relative offsets 1 and 4 (diff 3) now anchored at 2.5
    expect(pasted[0].timelineStart).toBeCloseTo(2.5, 9);
    expect(pasted[1].timelineStart).toBeCloseTo(5.5, 9);
    expect(pasted[0].id).not.toBe("a");
    expect(pasted[1].id).not.toBe("b");
    expect(state.selectedClipIds).toEqual(pasted.map((c) => c.id));
    expect(state.selectedKeyframe).toBeNull();
    expect(pasted[0].keyframes?.x?.map((k) => k.id)).not.toContain("ka");
    expect(state.clipboard).toHaveLength(2);
  });

  it("paste can happen multiple times and clipboard survives pastes", () => {
    loadForClipboard();
    useEditorStore.getState().selectClip("a");
    useEditorStore.getState().cutSelected();
    useEditorStore.getState().setCurrentTime(2);
    useEditorStore.getState().pasteClipboard();
    useEditorStore.getState().setCurrentTime(6);
    useEditorStore.getState().pasteClipboard();

    const state = useEditorStore.getState();
    const ids = state.manifest!.clips.map((c) => c.id);
    expect(ids).toHaveLength(4); // long + b + 2 pasted copies of a
    expect(new Set(ids).size).toBe(ids.length);
    expect(state.clipboard).toHaveLength(1);
  });

  it("paste routes to a matching track by kind when track id is missing", () => {
    loadForClipboard();
    const stray = makeClip({
      id: "stray",
      trackId: "deleted-track",
      kind: "voice",
      timelineStart: 1,
      duration: 2,
    });
    useEditorStore.setState({
      clipboard: [stray],
      currentTime: 3,
    });
    useEditorStore.getState().pasteClipboard();
    const pasted = useEditorStore
      .getState()
      .manifest!.clips.find((c) => c.id !== "stray" && c.kind === "voice");
    expect(pasted).toBeDefined();
    expect(pasted!.trackId).toBe("track-voice");
    expect(pasted!.timelineStart).toBe(3);
  });

  it("copySelected copies without deleting and paste is undoable", () => {
    loadForClipboard();
    useEditorStore.getState().selectClip("b");
    useEditorStore.getState().copySelected();
    expect(useEditorStore.getState().manifest?.clips).toHaveLength(3);
    expect(useEditorStore.getState().canUndo()).toBe(false);
    useEditorStore.getState().setCurrentTime(7);
    useEditorStore.getState().pasteClipboard();
    expect(useEditorStore.getState().manifest?.clips).toHaveLength(4);
    useEditorStore.getState().undo();
    expect(useEditorStore.getState().manifest?.clips).toHaveLength(3);
  });
});

describe("applyExternalManifest reconciliation", () => {
  it("preserves selection of still-existing clips, prunes missing ones and clamps currentTime", () => {
    load([
      makeClip({ id: "a", timelineStart: 0, duration: 4 }),
      makeClip({ id: "b", timelineStart: 5, duration: 3 }),
    ]);
    useEditorStore.getState().setCurrentTime(7.5);
    useEditorStore.getState().selectClip(["a", "b"]);
    useEditorStore.getState().selectKeyframe("a", "x", "kf");

    const external = makeManifest([
      makeClip({ id: "a", timelineStart: 0, duration: 2 }),
      makeClip({ id: "c", timelineStart: 2, duration: 2 }),
    ]);
    external.updatedAt = "2026-12-15T00:00:00Z";
    useEditorStore.getState().applyExternalManifest(external);

    let state = useEditorStore.getState();
    expect(state.manifest?.clips.map((c) => c.id)).toEqual(["a", "c"]);
    expect(state.selectedClipIds).toEqual(["a"]);
    expect(state.selectedKeyframe).toBeNull(); // keyframe no longer exists on a
    expect(state.currentTime).toBe(4); // clamped to new duration (a ends 2, c ends 4)
    expect(state.duration).toBe(4);
    expect(state.canUndo()).toBe(true);

    state.undo();
    state = useEditorStore.getState();
    expect(state.manifest?.clips.map((c) => c.id)).toEqual(["a", "b"]);
    expect(state.currentTime).toBe(4); // clamped to restored duration 8? current was 7.5 before undo? state current clamped to 4 remains 4
    expect(state.canRedo()).toBe(true);
    state.redo();
    expect(useEditorStore.getState().manifest?.clips.map((c) => c.id)).toEqual([
      "a",
      "c",
    ]);
  });

  it("ignores identical content including updatedAt-only differences (no feedback loop)", () => {
    const manifest = load([makeClip({ id: "a", duration: 4 })]);
    const updatedAtOnly = {
      ...JSON.parse(JSON.stringify(manifest)),
      updatedAt: "2030-01-01T00:00:00Z",
    } as ProjectManifest;
    useEditorStore.getState().applyExternalManifest(updatedAtOnly);
    expect(useEditorStore.getState().canUndo()).toBe(false);
  });

  it("initializes when store has no manifest and does not push history", () => {
    useEditorStore.getState().applyExternalManifest(
      makeManifest([makeClip({ id: "a", duration: 3 })])
    );
    const state = useEditorStore.getState();
    expect(state.manifest?.clips).toHaveLength(1);
    expect(state.duration).toBe(3);
    expect(state.canUndo()).toBe(false);
  });

  it("retains a still-valid selectedKeyframe and clamps playhead on equal-length updates", () => {
    load([
      makeClip({
        id: "a",
        duration: 4,
        keyframes: { opacity: [kf("o1", 0, 0), kf("o2", 2, 1)] },
      }),
    ]);
    useEditorStore.getState().selectClip("a");
    useEditorStore.getState().selectKeyframe("a", "opacity", "o2");
    useEditorStore.getState().setCurrentTime(1);

    const external = makeManifest([
      makeClip({
        id: "a",
        duration: 4,
        name: "AI renamed",
        keyframes: { opacity: [kf("o1", 0, 0), kf("o2", 2, 1)] },
      }),
    ]);
    useEditorStore.getState().applyExternalManifest(external);
    const state = useEditorStore.getState();
    expect(state.manifest?.clips[0].name).toBe("AI renamed");
    expect(state.selectedClipIds).toEqual(["a"]);
    expect(state.selectedKeyframe).toEqual({
      clipId: "a",
      property: "opacity",
      keyframeId: "o2",
    });
    expect(state.currentTime).toBe(1);
  });
});


function expectNormalized(): void {
  const manifest = useEditorStore.getState().manifest;
  expect(manifest).not.toBeNull();
  expect(normalizeManifest(manifest!)).toEqual(manifest);
}

describe("Task 03 — snap settings", () => {
  it("updates snap settings and persists them best-effort", () => {
    const previous = Object.getOwnPropertyDescriptor(window, "localStorage");
    const data = new Map<string, string>();
    const fakeStorage = {
      getItem: (key: string) => data.get(key) ?? null,
      setItem: (key: string, value: string) => {
        data.set(key, String(value));
      },
      removeItem: (key: string) => {
        data.delete(key);
      },
      clear: () => data.clear(),
      key: (index: number) => Array.from(data.keys())[index] ?? null,
      get length() {
        return data.size;
      },
    } as Storage;
    Object.defineProperty(window, "localStorage", {
      configurable: true,
      value: fakeStorage,
    });
    try {
      load();
      expect(useEditorStore.getState().snapSettings).toEqual({
        snapToMarkers: true,
        snapToCurrentFrame: false,
        ignoreMuted: false,
        snapToFrameRange: false,
        allChannels: true,
        ignoreSound: false,
      });
      useEditorStore.getState().setSnapSetting("ignoreMuted", true);
      expect(useEditorStore.getState().snapSettings.ignoreMuted).toBe(true);
      expect(
        JSON.parse(data.get(SNAP_SETTINGS_STORAGE_KEY)!)
      ).toEqual({
        snapToMarkers: true,
        snapToCurrentFrame: false,
        ignoreMuted: true,
        snapToFrameRange: false,
        allChannels: true,
        ignoreSound: false,
      });
      // Does not touch manifest or history.
      expect(useEditorStore.getState().canUndo()).toBe(false);
    } finally {
      if (previous) {
        Object.defineProperty(window, "localStorage", previous);
      } else {
        delete (window as unknown as { localStorage?: Storage }).localStorage;
      }
    }
  });
});

describe("Task 03 — channels", () => {
  it("addChannel appends the next channel/order at the top and is undoable", () => {
    load([]);
    const track = useEditorStore.getState().addChannel();
    expect(track).not.toBeNull();
    expect(track).toMatchObject({
      kind: "channel",
      name: "Channel 5",
      order: -1,
      muted: false,
      hidden: false,
      locked: false,
      channel: 5,
    });
    expect(track!.id).toMatch(/^track-channel-\d+$/);
    expect(useEditorStore.getState().manifest?.tracks).toHaveLength(5);
    expectNormalized();

    useEditorStore.getState().undo();
    expect(useEditorStore.getState().manifest?.tracks).toHaveLength(4);
    useEditorStore.getState().redo();
    expect(
      useEditorStore.getState().manifest?.tracks.some((t) => t.id === track!.id)
    ).toBe(true);
    const second = useEditorStore.getState().addChannel();
    expect(second).toMatchObject({ channel: 6, order: -2 });
    expect(second!.id).not.toBe(track!.id);
  });

  it("removeChannel removes empty channels and is a no-op for non-empty channels", () => {
    load([]);
    const track = useEditorStore.getState().addChannel()!;
    useEditorStore.getState().removeChannel(track.id);
    expect(
      useEditorStore.getState().manifest?.tracks.some((t) => t.id === track.id)
    ).toBe(false);
    useEditorStore.getState().undo();
    expect(
      useEditorStore.getState().manifest?.tracks.some((t) => t.id === track.id)
    ).toBe(true);

    load([makeClip({ id: "a", trackId: "track-bcut" })]);
    const pastBefore = useEditorStore.getState().history.past.length;
    useEditorStore.getState().removeChannel("track-bcut");
    expect(
      useEditorStore.getState().manifest?.tracks.some(
        (t) => t.id === "track-bcut"
      )
    ).toBe(true);
    expect(useEditorStore.getState().history.past.length).toBe(pastBefore);
  });

  it("moveClipToChannel / setClipChannel move strips to the channel owner", () => {
    load([
      makeClip({ id: "a", trackId: "track-voice", kind: "voice", duration: 3 }),
      makeClip({ id: "b", duration: 3 }),
    ]);
    useEditorStore.getState().moveClipToChannel("a", 3);
    let moved = useEditorStore.getState().manifest!.clips.find((c) => c.id === "a")!;
    expect(moved.trackId).toBe("track-bcut");
    expect(moved.kind).toBe("b_cut");
    expectNormalized();
    useEditorStore.getState().undo();
    moved = useEditorStore.getState().manifest!.clips.find((c) => c.id === "a")!;
    expect(moved.trackId).toBe("track-voice");

    useEditorStore.getState().setClipChannel("a", 99);
    expect(useEditorStore.getState().manifest!.clips.find((c) => c.id === "a")!.trackId).toBe(
      "track-voice"
    );
    useEditorStore.getState().setClipChannel("a", 2);
    expect(useEditorStore.getState().manifest!.clips.find((c) => c.id === "a")!.trackId).toBe(
      "track-acut"
    );
  });
});

describe("Task 03 — strips", () => {
  it("addColorStrip places a 3s color strip at the playhead and selects it", () => {
    load([makeClip({ id: "base", duration: 6 })]);
    useEditorStore.getState().setCurrentTime(1.5);
    useEditorStore.getState().selectKeyframe("a", "x", "kf");
    const clip = useEditorStore.getState().addColorStrip();
    expect(clip).not.toBeNull();
    expect(clip).toMatchObject({
      stripType: "color",
      color: "#38BDF8",
      timelineStart: 1.5,
      duration: 3,
    });
    expect(useEditorStore.getState().selectedClipIds).toEqual([clip!.id]);
    expect(useEditorStore.getState().selectedKeyframe).toBeNull();
    expectNormalized();

    useEditorStore.getState().undo();
    expect(useEditorStore.getState().manifest?.clips).toHaveLength(1);
    useEditorStore.getState().redo();
    expect(useEditorStore.getState().manifest?.clips).toHaveLength(2);
  });

  it("stacking picks the lowest free channel and reuses it after the range ends", () => {
    load([]);
    const first = useEditorStore.getState().addColorStrip({
      atTime: 0,
      duration: 3,
    })!;
    const second = useEditorStore.getState().addColorStrip({
      atTime: 1,
      duration: 3,
    })!;
    const third = useEditorStore.getState().addColorStrip({
      atTime: 3,
      duration: 3,
    })!;
    const manifest = useEditorStore.getState().manifest!;
    const channelOf = (clip: Clip) => {
      const track = manifest.tracks.find((t) => t.id === clip.trackId)!;
      return channelOfTrack(track, manifest.tracks);
    };
    expect(channelOf(second)).toBeGreaterThan(channelOf(first));
    expect(channelOf(third)).toBe(channelOf(first));
    expect(third.trackId).toBe(first.trackId);
    expectNormalized();
  });

  it("addTextStrip and addAdjustmentStrip use defaults and place at playhead", () => {
    load([makeClip({ id: "base", duration: 6 })]);
    useEditorStore.getState().setCurrentTime(2);
    const text = useEditorStore.getState().addTextStrip()!;
    expect(text).toMatchObject({
      stripType: "text",
      timelineStart: 2,
      duration: 3,
      text: {
        text: "Text",
        size: 54,
        color: "#FFFFFF",
        align: "left",
      },
    });
    expect(useEditorStore.getState().selectedClipIds).toEqual([text.id]);

    const adjustment = useEditorStore.getState().addAdjustmentStrip()!;
    expect(adjustment).toMatchObject({
      stripType: "adjustment",
      timelineStart: 2,
      duration: 3,
    });
    expect(useEditorStore.getState().selectedClipIds).toEqual([adjustment.id]);
    expectNormalized();
  });

  it("addStripFromMedia imports metadata onto a channel track", async () => {
    load([makeClip({ id: "base", duration: 6 })]);
    useEditorStore.getState().setCurrentTime(1);
    const movie = await useEditorStore
      .getState()
      .addStripFromMedia("/tmp/clip.mp4", "video");
    expect(movie).not.toBeNull();
    expect(movie).toMatchObject({
      stripType: "movie",
      kind: "channel",
      sourcePath: "/tmp/clip.mp4",
      sourceIn: 0,
      sourceDuration: 5,
      duration: 5,
      timelineStart: 1,
    });
    expect(useEditorStore.getState().selectedClipIds).toEqual([movie!.id]);
    const manifest = useEditorStore.getState().manifest!;
    const movieTrack = manifest.tracks.find((t) => t.id === movie!.trackId)!;
    expect(movieTrack.kind).toBe("channel");
    expect(movie!.waveformPeaks).toBeUndefined();
    expectNormalized();

    const sound = await useEditorStore
      .getState()
      .addStripFromMedia("/tmp/voice.wav", "sound", { atTime: 10 });
    expect(sound).not.toBeNull();
    expect(sound).toMatchObject({
      stripType: "sound",
      waveformPeaks: expect.any(Array),
      sourcePath: "/tmp/voice.wav",
      duration: 5,
      timelineStart: 10,
    });
    expect(sound!.waveformPeaks!.length).toBeGreaterThan(0);
    expectNormalized();

    const image = await useEditorStore
      .getState()
      .addStripFromMedia("/tmp/pic.png", "image", { atTime: 20 });
    expect(image).not.toBeNull();
    expect(image).toMatchObject({ stripType: "image", timelineStart: 20 });
    expectNormalized();
  });

  it("addEffectStrip composes two inputs over their overlap, records input order, and is undoable", () => {
    load([
      makeClip({ id: "a", trackId: "track-acut", timelineStart: 0, duration: 4 }),
      makeClip({ id: "b", trackId: "track-bcut", timelineStart: 2, duration: 4 }),
    ]);
    const fx = useEditorStore.getState().addEffectStrip("crossfade", ["b", "a"]);
    expect(fx).not.toBeNull();
    expect(fx).toMatchObject({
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
    expect(fx!.sourcePath).toBeUndefined();
    const manifest = useEditorStore.getState().manifest!;
    const fxTrack = manifest.tracks.find((t) => t.id === fx!.trackId)!;
    expect(channelOfTrack(fxTrack, manifest.tracks)).toBe(4);
    expect(fx!.kind).toBe(fxTrack.kind);
    expect(useEditorStore.getState().selectedClipIds).toEqual([fx!.id]);
    expectNormalized();

    useEditorStore.getState().undo();
    expect(useEditorStore.getState().manifest?.clips).toHaveLength(2);
    expect(useEditorStore.getState().canRedo()).toBe(true);
    useEditorStore.getState().redo();
    expect(useEditorStore.getState().manifest?.clips).toHaveLength(3);
  });

  it("addEffectStrip handles single-input glow/speed and rejects invalid inputs", () => {
    load([
      makeClip({ id: "a", trackId: "track-acut", timelineStart: 0, duration: 4 }),
    ]);
    const glow = useEditorStore.getState().addEffectStrip("glow", ["a"])!;
    expect(glow).toMatchObject({
      stripType: "effect",
      timelineStart: 0,
      duration: 4,
      effect: {
        type: "glow",
        power: 1.5,
        blur: 8,
        input1: "a",
      },
    });
    expect(glow.effect?.input2).toBeUndefined();
    let manifest = useEditorStore.getState().manifest!;
    let track = manifest.tracks.find((t) => t.id === glow.trackId)!;
    expect(channelOfTrack(track, manifest.tracks)).toBe(3);

    const speed = useEditorStore.getState().addEffectStrip("speed", ["a"])!;
    expect(speed.effect?.speed).toBe(2);
    expect(speed.duration).toBe(2);
    useEditorStore.getState().updateClipEffect(speed.id, { speed: 4 });
    manifest = useEditorStore.getState().manifest!;
    const updated = manifest.clips.find((c) => c.id === speed.id)!;
    expect(updated.effect?.speed).toBe(4);
    expect(updated.duration).toBe(2); // updated speed does not auto-resize
    expectNormalized();

    expect(useEditorStore.getState().addEffectStrip("crossfade", ["a"])).toBeNull();
    expect(
      useEditorStore.getState().addEffectStrip("crossfade", ["a", "ghost"])
    ).toBeNull();
    expect(useEditorStore.getState().addEffectStrip("glow", [])).toBeNull();
  });
});

describe("Task 03 — blending, modifiers, duplication", () => {
  it("setClipBlend clamps opacity and updates only the target clip", () => {
    load([
      makeClip({
        id: "a",
        timelineStart: 0,
        duration: 3,
        transform: { ...DEFAULT_CLIP_TRANSFORM, opacity: 0.5 },
      }),
      makeClip({
        id: "b",
        timelineStart: 4,
        duration: 3,
        transform: { ...DEFAULT_CLIP_TRANSFORM, opacity: 0.8 },
      }),
    ]);
    useEditorStore.getState().setClipBlend("a", { opacity: 1.5, blendMode: "screen" });
    let manifest = useEditorStore.getState().manifest!;
    expect(manifest.clips.find((c) => c.id === "a")).toMatchObject({
      blendMode: "screen",
      transform: { opacity: 1 },
    });
    expect(manifest.clips.find((c) => c.id === "b")!.transform.opacity).toBe(0.8);

    useEditorStore.getState().setClipBlend("a", { opacity: -2 });
    manifest = useEditorStore.getState().manifest!;
    expect(manifest.clips.find((c) => c.id === "a")!.transform.opacity).toBe(0);
    expect(manifest.clips.find((c) => c.id === "b")!.transform.opacity).toBe(0.8);
    useEditorStore.getState().setClipBlend("a", { opacity: 0.35 });
    manifest = useEditorStore.getState().manifest!;
    expect(manifest.clips.find((c) => c.id === "a")!.transform.opacity).toBe(0.35);
    expectNormalized();
    useEditorStore.getState().undo();
    expect(
      useEditorStore.getState().manifest!.clips.find((c) => c.id === "a")!.transform
        .opacity
    ).toBe(0);
  });

  it("addClipModifier / update / remove assign ids and preserve other modifiers", () => {
    load([makeClip({ id: "a" })]);
    const first = useEditorStore.getState().addClipModifier("a", "brightness_contrast");
    expect(first).not.toBeNull();
    expect(first).toMatchObject({
      type: "brightness_contrast",
      enabled: true,
      brightness: 0,
      contrast: 0,
    });
    expect(first!.id).toBeTruthy();
    const second = useEditorStore.getState().addClipModifier("a", "blur")!;
    expect(second).toMatchObject({ type: "blur", enabled: true, blur: 5 });
    expect(second.id).not.toBe(first!.id);

    useEditorStore.getState().updateClipModifier("a", first!.id, {
      brightness: 1.8,
      enabled: false,
    });
    let modifiers = useEditorStore.getState().manifest!.clips[0].modifiers!;
    expect(modifiers).toHaveLength(2);
    expect(modifiers.find((m) => m.id === first!.id)).toMatchObject({
      id: first!.id,
      brightness: 1,
      enabled: false,
    });
    expect(modifiers.find((m) => m.id === second.id)).toMatchObject({
      id: second.id,
      blur: 5,
      enabled: true,
    });
    expectNormalized();

    useEditorStore.getState().removeClipModifier("a", first!.id);
    modifiers = useEditorStore.getState().manifest!.clips[0].modifiers!;
    expect(modifiers.map((m) => m.id)).toEqual([second.id]);
    useEditorStore.getState().removeClipModifier("a", second.id);
    expect(useEditorStore.getState().manifest!.clips[0].modifiers).toBeUndefined();
    expectNormalized();
  });

  it("duplicateSelected shifts by selection span, remaps effect inputs, and selects copies", () => {
    load([
      makeClip({ id: "a", trackId: "track-acut", timelineStart: 0, duration: 2 }),
      makeClip({ id: "b", trackId: "track-bcut", timelineStart: 2, duration: 2 }),
      makeClip({
        id: "fx",
        trackId: "track-motion",
        kind: "motion_gfx",
        timelineStart: 2,
        duration: 2,
        stripType: "effect",
        effect: { type: "crossfade", input1: "a", input2: "b" },
      }),
      makeClip({ id: "unselected", timelineStart: 10, duration: 1 }),
    ]);
    useEditorStore.getState().selectClip(["a", "b", "fx"]);
    useEditorStore.getState().duplicateSelected();
    const manifest = useEditorStore.getState().manifest!;
    expect(manifest.clips).toHaveLength(7);
    const selected = useEditorStore.getState().selectedClipIds;
    expect(selected).toHaveLength(3);
    const copies = manifest.clips.filter((clip) => selected.includes(clip.id));
    expect(copies.map((clip) => clip.timelineStart)).toEqual([4, 6, 6]);
    const originalFx = manifest.clips.find((clip) => clip.id === "fx")!;
    const copyFx = copies.find((clip) => clip.stripType === "effect")!;
    expect(originalFx.effect?.input1).toBe("a");
    expect(originalFx.effect?.input2).toBe("b");
    expect(copyFx.effect?.input1).not.toBe("a");
    expect(copyFx.effect?.input2).not.toBe("b");
    expect(copyFx.effect?.input1).not.toBe(copyFx.effect?.input2);
    expect(selected).not.toContain("a");
    expectNormalized();

    useEditorStore.getState().undo();
    expect(useEditorStore.getState().manifest?.clips).toHaveLength(4);
    useEditorStore.getState().redo();
    expect(useEditorStore.getState().manifest?.clips).toHaveLength(7);
  });
});

describe("Task 03 — markers, locks, normalized invariant", () => {
  it("marker actions add at playhead, rename, move, sort, delete, and undo/redo", () => {
    load([makeClip({ id: "base", duration: 6 })]);
    useEditorStore.getState().setCurrentTime(2.5);
    const marker = useEditorStore.getState().addMarker()!;
    expect(marker).toMatchObject({ name: "Marker 1", time: 2.5 });
    const intro = useEditorStore.getState().addMarker(1, "Intro")!;
    expect(useEditorStore.getState().manifest?.markers?.map((m) => m.time)).toEqual([
      1, 2.5,
    ]);
    expectNormalized();

    useEditorStore.getState().updateMarker(marker.id, {
      name: "Middle",
      time: 4,
      color: "amber",
    });
    let markers = useEditorStore.getState().manifest!.markers!;
    expect(markers.map((m) => m.time)).toEqual([1, 4]);
    expect(markers.find((m) => m.id === marker.id)).toMatchObject({
      name: "Middle",
      time: 4,
      color: "amber",
    });
    useEditorStore.getState().updateMarker(intro.id, { time: 0.5, name: "Start" });
    markers = useEditorStore.getState().manifest!.markers!;
    expect(markers.map((m) => m.name)).toEqual(["Start", "Middle"]);
    expectNormalized();

    useEditorStore.getState().deleteMarker(marker.id);
    expect(useEditorStore.getState().manifest?.markers?.map((m) => m.id)).toEqual([
      intro.id,
    ]);
    useEditorStore.getState().undo();
    expect(useEditorStore.getState().manifest?.markers).toHaveLength(2);
    useEditorStore.getState().redo();
    expect(useEditorStore.getState().manifest?.markers).toHaveLength(1);
    expectNormalized();
  });

  it("locked clips reject edits/moves/deletes/keyframes, while unlocking restores editing", () => {
    load([makeClip({ id: "a", timelineStart: 0, duration: 4 })]);
    useEditorStore.getState().setClipLocked("a", true);
    const lockedManifest = useEditorStore.getState().manifest!;
    const pastBefore = useEditorStore.getState().history.past.length;
    useEditorStore.getState().selectClip("a");

    useEditorStore.getState().moveClip("a", 2);
    useEditorStore.getState().trimClip("a", "start", 1);
    useEditorStore.getState().deleteClip("a");
    useEditorStore.getState().deleteSelected();
    useEditorStore.getState().splitClip("a", 2);
    useEditorStore.getState().updateClip("a", { name: "Renamed" });
    useEditorStore.getState().updateClipTransform("a", { x: 10 });
    useEditorStore.getState().updateClipProp("a", "foo", 123);
    useEditorStore.getState().addKeyframeForProperty("a", "opacity", {
      time: 1,
      value: 0.5,
    });
    useEditorStore.getState().setClipBlend("a", { opacity: 0.5 });
    useEditorStore.getState().setClipColorTag("a", "red");
    useEditorStore.getState().addClipModifier("a", "blur");
    useEditorStore.getState().moveClipToChannel("a", 2);

    expect(useEditorStore.getState().manifest).toBe(lockedManifest);
    expect(useEditorStore.getState().history.past.length).toBe(pastBefore);

    useEditorStore.getState().setClipLocked("a", false);
    useEditorStore.getState().moveClip("a", 2);
    expect(useEditorStore.getState().manifest?.clips[0].timelineStart).toBe(2);
  });

  it("locked track channels reject trim/move/delete/edit and channel removal", () => {
    const manifest = makeManifest([makeClip({ id: "a", trackId: "track-bcut" })]);
    manifest.tracks.find((t) => t.id === "track-bcut")!.locked = true;
    useEditorStore.getState().loadProject(manifest);
    const before = useEditorStore.getState().manifest!;
    const pastBefore = useEditorStore.getState().history.past.length;
    useEditorStore.getState().selectClip("a");

    useEditorStore.getState().moveClip("a", 2);
    useEditorStore.getState().trimClip("a", "start", 1);
    useEditorStore.getState().deleteClip("a");
    useEditorStore.getState().deleteSelected();
    useEditorStore.getState().splitClip("a", 2);
    useEditorStore.getState().updateClip("a", { name: "X" });
    useEditorStore.getState().updateClipProp("a", "foo", 1);
    useEditorStore.getState().addKeyframeForProperty("a", "opacity", {
      time: 1,
      value: 0.2,
    });
    useEditorStore.getState().removeChannel("track-bcut");

    expect(useEditorStore.getState().manifest).toBe(before);
    expect(useEditorStore.getState().history.past.length).toBe(pastBefore);
  });

  it("moveClipToChannel rejects locked target channels", () => {
    load([
      makeClip({ id: "a", trackId: "track-voice", kind: "voice", duration: 3 }),
    ]);
    useEditorStore.getState().commit((manifest) => ({
      ...manifest,
      tracks: manifest.tracks.map((track) =>
        track.id === "track-bcut" ? { ...track, locked: true } : track
      ),
    }));
    const before = useEditorStore.getState().manifest!;
    const pastBefore = useEditorStore.getState().history.past.length;
    useEditorStore.getState().moveClipToChannel("a", 3);
    expect(useEditorStore.getState().manifest).toBe(before);
    expect(useEditorStore.getState().history.past.length).toBe(pastBefore);
  });

  it("all new actions no-op when there is no manifest", async () => {
    useEditorStore.getState().reset();
    const state = useEditorStore.getState();
    expect(state.addChannel()).toBeNull();
    expect(state.addColorStrip()).toBeNull();
    expect(state.addTextStrip()).toBeNull();
    expect(state.addAdjustmentStrip()).toBeNull();
    expect(state.addEffectStrip("glow", ["a"])).toBeNull();
    expect(state.addMarker()).toBeNull();
    expect(await state.addStripFromMedia("/tmp/x.mp4", "video")).toBeNull();
    state.removeChannel("track-bcut");
    state.moveClipToChannel("a", 1);
    state.setClipChannel("a", 1);
    state.duplicateSelected();
    state.updateClipEffect("a", { type: "glow" });
    state.updateClipText("a", { text: "x" });
    state.setClipBlend("a", { opacity: 0.5 });
    expect(state.addClipModifier("a", "blur")).toBeNull();
    state.updateClipModifier("a", "m", { enabled: false });
    state.removeClipModifier("a", "m");
    state.setClipColorTag("a", "red");
    state.setClipLocked("a", true);
    state.updateMarker("m", { name: "x" });
    state.deleteMarker("m");
    state.renameTrack("track-bcut", "Renamed");
    expect(useEditorStore.getState().manifest).toBeNull();
  });

  it("renameTrack renames a track with undo/redo and ignores empty or no-op names", () => {
    load([]);
    const pastBefore = useEditorStore.getState().history.past.length;

    useEditorStore.getState().renameTrack("track-bcut", "   ");
    expect(useEditorStore.getState().history.past.length).toBe(pastBefore);

    useEditorStore.getState().renameTrack("track-bcut", "  Overlay Footage  ");
    expect(
      useEditorStore
        .getState()
        .manifest?.tracks.find((track) => track.id === "track-bcut")?.name
    ).toBe("Overlay Footage");
    expect(useEditorStore.getState().history.past.length).toBe(pastBefore + 1);

    // Repeating same name is a no-op
    useEditorStore.getState().renameTrack("track-bcut", "Overlay Footage");
    expect(useEditorStore.getState().history.past.length).toBe(pastBefore + 1);

    // Undo restores previous name
    useEditorStore.getState().undo();
    expect(
      useEditorStore
        .getState()
        .manifest?.tracks.find((track) => track.id === "track-bcut")?.name
    ).toBe("b_cut");
  });
});

describe("Wave A — Blender VSE state, selection, operators & auto-keying", () => {
  it("tracks activeClipId across multi-select, selectedHandle, and VSE UI preferences", () => {
    load([
      makeClip({ id: "a", timelineStart: 0, duration: 2 }),
      makeClip({ id: "b", timelineStart: 3, duration: 2 }),
    ]);

    const store = useEditorStore.getState();
    store.selectClip("a");
    expect(useEditorStore.getState().activeClipId).toBe("a");

    store.selectClip("b", true);
    expect(useEditorStore.getState().selectedClipIds).toEqual(["a", "b"]);
    expect(useEditorStore.getState().activeClipId).toBe("b");

    store.selectHandle({ clipId: "a", side: "right" });
    expect(useEditorStore.getState().selectedHandle).toEqual({
      clipId: "a",
      side: "right",
    });

    store.setOverlapMode("overwrite");
    store.setSequencerOverlay("showSeconds", false);
    store.setPreviewDisplayMode("luma_waveform");
    store.setPreviewChannelView("alpha");
    store.setPreviewSoloChannel(2);
    store.setPreviewOverlay("safeAreas", true);
    store.setShowGizmos(false);
    store.setCursor2D({ x: 120, y: -40 });
    store.setPlaybackReverse(true);
    store.setPlaybackSync("drop_frames");
    store.setAudioScrubbing(false);
    store.setFollowPlayhead(true);
    store.setActiveWorkspace("rendering");
    store.setToolMode("blade");

    const next = useEditorStore.getState();
    expect(next.overlapMode).toBe("overwrite");
    expect(next.sequencerOverlays.showSeconds).toBe(false);
    expect(next.previewDisplayMode).toBe("luma_waveform");
    expect(next.previewChannelView).toBe("alpha");
    expect(next.previewSoloChannel).toBe(2);
    expect(next.previewOverlays.safeAreas).toBe(true);
    expect(next.showGizmos).toBe(false);
    expect(next.cursor2D).toEqual({ x: 120, y: -40 });
    expect(next.playbackReverse).toBe(true);
    expect(next.playbackSync).toBe("drop_frames");
    expect(next.audioScrubbing).toBe(false);
    expect(next.followPlayhead).toBe(true);
    expect(next.activeWorkspace).toBe("rendering");
    expect(next.toolMode).toBe("blade");
  });

  it("supports selection operators, navigation jumps, mute/lock, and scene/previewRange settings", () => {
    load([
      makeClip({
        id: "a",
        trackId: "track-bcut",
        timelineStart: 0,
        duration: 2,
        colorTag: "red",
        keyframes: { opacity: [{ id: "k1", time: 1, value: 0.5, easing: "linear" }] },
      }),
      makeClip({
        id: "b",
        trackId: "track-acut",
        timelineStart: 4,
        duration: 2,
        colorTag: "red",
      }),
      makeClip({
        id: "c",
        trackId: "track-bcut",
        timelineStart: 8,
        duration: 2,
        colorTag: "blue",
      }),
    ]);

    const s = useEditorStore.getState();
    s.selectAllClips();
    expect(useEditorStore.getState().selectedClipIds).toEqual(["a", "b", "c"]);

    s.selectClip("a");
    s.invertSelection();
    expect(useEditorStore.getState().selectedClipIds).toEqual(["b", "c"]);

    s.setCurrentTime(3);
    s.selectSideOfPlayhead("left");
    expect(useEditorStore.getState().selectedClipIds).toEqual(["a"]);
    s.selectSideOfPlayhead("right");
    expect(useEditorStore.getState().selectedClipIds).toEqual(["b", "c"]);

    s.selectChannelClips("track-bcut");
    expect(useEditorStore.getState().selectedClipIds).toEqual(["a", "c"]);

    s.selectClip("a");
    s.selectGroupedClips("color_tag");
    expect(useEditorStore.getState().selectedClipIds).toEqual(["a", "b"]);

    s.boxSelectClips({ startTime: 3.5, endTime: 6.5 });
    expect(useEditorStore.getState().selectedClipIds).toEqual(["b"]);

    // Jump strip edge & keyframe
    s.setCurrentTime(0);
    s.jumpStripEdge("next");
    expect(useEditorStore.getState().currentTime).toBe(2);
    s.jumpStripEdge("prev");
    expect(useEditorStore.getState().currentTime).toBe(0);

    s.selectAllClips();
    s.jumpKeyframe("next");
    expect(useEditorStore.getState().currentTime).toBe(1);

    // Mute / lock
    s.selectClip("a");
    s.muteSelectedClips();
    expect(useEditorStore.getState().manifest?.clips[0].muted).toBe(true);
    s.unmuteSelectedClips();
    expect(useEditorStore.getState().manifest?.clips[0].muted).toBe(false);
    s.muteUnselectedClips();
    expect(useEditorStore.getState().manifest?.clips[1].muted).toBe(true);
    expect(useEditorStore.getState().manifest?.clips[0].muted).toBe(false);

    s.lockSelectedClips();
    expect(useEditorStore.getState().manifest?.clips[0].locked).toBe(true);
    s.unlockSelectedClips();
    expect(useEditorStore.getState().manifest?.clips[0].locked).toBe(false);

    // Scene settings & preview range (undoable)
    s.updateSceneSettings({
      width: 3840,
      height: 2160,
      fps: 24,
      startFrame: 1,
      endFrame: 250,
      colorManagement: { viewTransform: "agx", exposure: 0.5, gamma: 1.1 },
    });
    expect(useEditorStore.getState().manifest?.width).toBe(3840);
    expect(useEditorStore.getState().manifest?.startFrame).toBe(1);
    expect(useEditorStore.getState().manifest?.colorManagement?.viewTransform).toBe("agx");

    s.setPreviewRange(1, 5, true);
    expect(useEditorStore.getState().manifest?.previewRange).toEqual({
      enabled: true,
      start: 1,
      end: 5,
    });
    s.clearPreviewRange();
    expect(useEditorStore.getState().manifest?.previewRange).toBeUndefined();
    s.undo();
    expect(useEditorStore.getState().manifest?.previewRange?.end).toBe(5);
  });

  it("wires undoable ripple/gap/slip/fade/meta/modifier/connect actions and auto-keying", () => {
    load([
      makeClip({ id: "a", trackId: "track-bcut", timelineStart: 0, duration: 2, sourceDuration: 10 }),
      makeClip({ id: "b", trackId: "track-bcut", timelineStart: 2, duration: 2 }),
      makeClip({ id: "c", trackId: "track-bcut", timelineStart: 4, duration: 2 }),
    ]);

    const s = useEditorStore.getState();

    // Connect / disconnect
    s.selectClip(["a", "b"]);
    s.connectSelectedClips();
    const gid = useEditorStore.getState().manifest?.clips[0].connectedGroupId;
    expect(gid).toBeTruthy();
    expect(useEditorStore.getState().manifest?.clips[1].connectedGroupId).toBe(gid);
    s.disconnectSelectedClips();
    expect(useEditorStore.getState().manifest?.clips[0].connectedGroupId).toBeUndefined();

    // Slip & fade
    s.slipClip("a", 1.5);
    expect(useEditorStore.getState().manifest?.clips[0].sourceIn).toBeCloseTo(1.5, 6);
    s.selectClip("a");
    s.addFadeToSelected("in", { duration: 0.5 });
    expect(useEditorStore.getState().manifest?.clips[0].fadeIn).toBe(0.5);

    // Auto-keying on transform & volume
    s.setAutoKeying(true);
    s.setCurrentTime(1);
    s.updateClipTransform("a", { x: 42 });
    s.updateClip("a", { volume: 0.6 });
    const autoClip = useEditorStore.getState().manifest?.clips[0]!;
    expect(autoClip.keyframes?.x?.some((k) => k.time === 1 && k.value === 42)).toBe(true);
    expect(autoClip.keyframes?.volume?.some((k) => k.time === 1 && k.value === 0.6)).toBe(true);
    s.setAutoKeying(false);

    // Modifiers reorder & copy
    const m1 = s.addClipModifier("a", "color_balance")!;
    const m2 = s.addClipModifier("a", "blur")!;
    s.reorderClipModifier("a", 0, 1);
    expect(
      useEditorStore.getState().manifest?.clips[0].modifiers?.map((m) => m.id)
    ).toEqual([m2.id, m1.id]);
    s.copyModifiersToSelected("a", ["a", "b"]);
    expect(useEditorStore.getState().manifest?.clips[1].modifiers).toHaveLength(2);

    // Meta strip make / toggle / unmeta
    s.selectClip(["a", "b"]);
    const meta = s.makeMetaStrip();
    expect(meta?.stripType).toBe("meta");
    s.toggleMetaEdit(meta!.id);
    expect(useEditorStore.getState().activeMetaClipId).toBe(meta!.id);
    s.toggleMetaEdit();
    expect(useEditorStore.getState().activeMetaClipId).toBeNull();
    s.unmetaStrip(meta!.id);
    expect(useEditorStore.getState().manifest?.clips.some((c) => c.id === "a")).toBe(true);

    // Snap to playhead, ripple delete, insert/remove gap
    s.selectClip("b");
    s.rippleDeleteSelected();
    expect(
      useEditorStore.getState().manifest?.clips.find((c) => c.id === "c")?.timelineStart
    ).toBeCloseTo(2, 6);

    s.setCurrentTime(2);
    s.insertGapAtPlayhead(3);
    expect(
      useEditorStore.getState().manifest?.clips.find((c) => c.id === "c")?.timelineStart
    ).toBeCloseTo(5, 6);

    s.setCurrentTime(3);
    s.removeGapAtPlayhead();
    expect(
      useEditorStore.getState().manifest?.clips.find((c) => c.id === "c")?.timelineStart
    ).toBeCloseTo(2, 6);

    s.selectClip("c");
    s.snapSelectedToPlayhead(1);
    expect(
      useEditorStore.getState().manifest?.clips.find((c) => c.id === "c")?.timelineStart
    ).toBeCloseTo(1, 6);
  });
});

describe("Phase 3 — studio timeline defaults, Video-up/Audio-down tracks, toggleClipSelection, overlap & batch moves", () => {
  it("defaults overlapMode to shuffle (Push) on fresh store and loadProject", () => {
    expect(useEditorStore.getState().overlapMode).toBe("shuffle");
    load();
    expect(useEditorStore.getState().overlapMode).toBe("shuffle");
  });

  it("maintains Video-up / Audio-down ordering with contiguous order and consistent channels in addVideoTrack and addAudioTrack", () => {
    load([]);

    const audio2 = useEditorStore.getState().addAudioTrack("Music")!;
    expect(audio2.kind).toBe("voice");
    expect(audio2.name).toBe("Music");

    const video4 = useEditorStore.getState().addVideoTrack("Overlay")!;
    expect(video4.name).toBe("Overlay");

    const audio3 = useEditorStore.getState().addAudioTrack()!;
    expect(audio3.kind).toBe("voice");

    const tracks = useEditorStore.getState().manifest!.tracks;
    const sorted = [...tracks].sort((a, b) => a.order - b.order);

    // Order is strictly contiguous 0..N-1
    expect(sorted.map((t) => t.order)).toEqual([0, 1, 2, 3, 4, 5, 6]);
    // Channels are strictly descending N..1 matching top-to-bottom order
    expect(sorted.map((t) => channelOfTrack(t, tracks))).toEqual([7, 6, 5, 4, 3, 2, 1]);

    // All video/visual tracks strictly precede all audio tracks
    const audioStartIdx = sorted.findIndex((t) => t.kind === "voice");
    expect(audioStartIdx).toBe(4);
    expect(sorted.slice(0, audioStartIdx).every((t) => t.kind !== "voice")).toBe(true);
    expect(sorted.slice(audioStartIdx).every((t) => t.kind === "voice")).toBe(true);

    // New video track is in the upper visual group; new audio tracks are appended at the bottom
    expect(sorted[0].id).toBe(video4.id);
    expect(sorted[sorted.length - 2].id).toBe(audio2.id);
    expect(sorted[sorted.length - 1].id).toBe(audio3.id);
    expectNormalized();

    // Undo cleanly restores prior state
    useEditorStore.getState().undo();
    expect(useEditorStore.getState().manifest!.tracks).toHaveLength(6);
  });

  it("toggleClipSelection toggles clips in/out, updates activeClipId, prunes stale keyframe, and creates no history", () => {
    load([
      makeClip({
        id: "a",
        timelineStart: 0,
        duration: 2,
        keyframes: { opacity: [kf("k1", 0, 1)] },
      }),
      makeClip({ id: "b", timelineStart: 3, duration: 2 }),
      makeClip({ id: "c", timelineStart: 6, duration: 2 }),
    ]);

    const store = useEditorStore.getState();
    store.toggleClipSelection("a");
    expect(useEditorStore.getState().selectedClipIds).toEqual(["a"]);
    expect(useEditorStore.getState().activeClipId).toBe("a");

    store.selectKeyframe("a", "opacity", "k1");
    store.toggleClipSelection("b");
    expect(useEditorStore.getState().selectedClipIds).toEqual(["a", "b"]);
    expect(useEditorStore.getState().activeClipId).toBe("b");

    // Toggle off "b" -> active falls back to "a"
    store.toggleClipSelection("b");
    expect(useEditorStore.getState().selectedClipIds).toEqual(["a"]);
    expect(useEditorStore.getState().activeClipId).toBe("a");
    expect(useEditorStore.getState().selectedKeyframe?.clipId).toBe("a");

    // Toggle off "a" -> selection empty, active null, stale keyframe pruned
    store.toggleClipSelection("a");
    expect(useEditorStore.getState().selectedClipIds).toEqual([]);
    expect(useEditorStore.getState().activeClipId).toBeNull();
    expect(useEditorStore.getState().selectedKeyframe).toBeNull();

    // Unknown id is a safe no-op
    store.toggleClipSelection("non-existent");
    expect(useEditorStore.getState().selectedClipIds).toEqual([]);
    expect(useEditorStore.getState().canUndo()).toBe(false);
  });

  it("moveClip and moveClipAndChannel support applyOverlap and explicit overlapMode in one Undo step", () => {
    load([
      makeClip({ id: "a", trackId: "track-bcut", timelineStart: 0, duration: 2 }),
      makeClip({ id: "b", trackId: "track-bcut", timelineStart: 4, duration: 2 }),
      makeClip({ id: "c", trackId: "track-acut", kind: "a_cut", timelineStart: 4, duration: 2 }),
    ]);

    // Default overlapMode is shuffle: moving "a" onto "b" pushes "b" right
    useEditorStore.getState().moveClip("a", 3, { applyOverlap: true });
    let clips = useEditorStore.getState().manifest!.clips;
    expect(clips.find((c) => c.id === "a")?.timelineStart).toBeCloseTo(3, 6);
    expect(clips.find((c) => c.id === "b")?.timelineStart).toBeCloseTo(5, 6);
    expect(useEditorStore.getState().history.past).toHaveLength(1);

    // Single undo reverts both moved clip and pushed neighbor
    useEditorStore.getState().undo();
    clips = useEditorStore.getState().manifest!.clips;
    expect(clips.find((c) => c.id === "a")?.timelineStart).toBeCloseTo(0, 6);
    expect(clips.find((c) => c.id === "b")?.timelineStart).toBeCloseTo(4, 6);

    // moveClipAndChannel onto track-acut (ch 2) overlapping "c" with explicit overwrite mode
    useEditorStore.getState().moveClipAndChannel("a", 5, 2, {
      applyOverlap: true,
      overlapMode: "overwrite",
    });
    clips = useEditorStore.getState().manifest!.clips;
    expect(clips.find((c) => c.id === "a")?.trackId).toBe("track-acut");
    expect(clips.find((c) => c.id === "c")?.duration).toBeCloseTo(1, 6);
    expect(useEditorStore.getState().history.past).toHaveLength(1);

    // Single undo reverts both channel move and overwrite trim
    useEditorStore.getState().undo();
    clips = useEditorStore.getState().manifest!.clips;
    expect(clips.find((c) => c.id === "a")?.trackId).toBe("track-bcut");
    expect(clips.find((c) => c.id === "c")?.duration).toBeCloseTo(2, 6);
  });

  it("moveClipsBatch moves mixed groups with Push non-override and reverts in a single Undo entry", () => {
    load([
      makeClip({ id: "locked", trackId: "track-acut", kind: "a_cut", timelineStart: 0.5, duration: 1, locked: true }),
      makeClip({ id: "m1", trackId: "track-bcut", timelineStart: 0, duration: 2 }),
      makeClip({ id: "m2", trackId: "track-acut", kind: "a_cut", timelineStart: 2, duration: 2 }),
      makeClip({ id: "neighbor", trackId: "track-bcut", timelineStart: 4, duration: 2 }),
    ]);

    useEditorStore
      .getState()
      .moveClipsBatch(["locked", "m1", "m2"], 3, 0, { applyOverlap: true });

    let clips = useEditorStore.getState().manifest!.clips;
    expect(clips.find((c) => c.id === "locked")?.timelineStart).toBeCloseTo(0.5, 6);
    expect(clips.find((c) => c.id === "m1")?.timelineStart).toBeCloseTo(3, 6);
    expect(clips.find((c) => c.id === "m2")?.timelineStart).toBeCloseTo(5, 6);
    expect(clips.find((c) => c.id === "neighbor")?.timelineStart).toBeCloseTo(5, 6);
    expect(useEditorStore.getState().history.past).toHaveLength(1);
    expectNormalized();

    // Single Ctrl/Cmd+Z reverts moved clips AND pushed neighbor together
    useEditorStore.getState().undo();
    clips = useEditorStore.getState().manifest!.clips;
    expect(clips.find((c) => c.id === "m1")?.timelineStart).toBeCloseTo(0, 6);
    expect(clips.find((c) => c.id === "m2")?.timelineStart).toBeCloseTo(2, 6);
    expect(clips.find((c) => c.id === "neighbor")?.timelineStart).toBeCloseTo(4, 6);
    expect(useEditorStore.getState().history.past).toHaveLength(0);
  });
});
