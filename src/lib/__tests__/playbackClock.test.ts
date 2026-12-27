import { beforeEach, describe, expect, it, vi } from "vitest";
import { getCurrentTime, subscribeCurrentTime } from "../playbackClock";
import { useEditorStore } from "../../store/useEditorStore";
import {
  DEFAULT_CLIP_TRANSFORM,
  TRACK_KIND_ORDER,
  type ProjectManifest,
} from "../../types/project";

function makeManifest(duration = 10): ProjectManifest {
  return {
    version: "1.0.0",
    id: "proj-clock-test",
    name: "Clock Test",
    rootDir: "/tmp/clock-test",
    width: 1920,
    height: 1080,
    fps: 30,
    tracks: TRACK_KIND_ORDER.map((kind, order) => ({
      id: `track-${kind}`,
      kind,
      name: kind,
      muted: false,
      hidden: false,
      locked: false,
      order,
    })),
    clips: [
      {
        id: "clip-1",
        trackId: "track-b_cut",
        kind: "b_cut",
        name: "Clip 1",
        timelineStart: 0,
        duration,
        sourceIn: 0,
        transform: { ...DEFAULT_CLIP_TRANSFORM },
        volume: 1,
      },
    ],
    templates: [],
    createdAt: "2026-12-27T00:00:00Z",
    updatedAt: "2026-12-27T00:00:00Z",
  };
}

beforeEach(() => {
  useEditorStore.getState().reset();
  useEditorStore.getState().loadProject(makeManifest(10));
});

describe("playbackClock", () => {
  it("getCurrentTime reflects current store currentTime", () => {
    expect(getCurrentTime()).toBe(0);
    useEditorStore.getState().setCurrentTime(3.75);
    expect(getCurrentTime()).toBe(3.75);
  });

  it("subscribeCurrentTime fires only when currentTime changes with (time, prevTime)", () => {
    const listener = vi.fn();
    const unsubscribe = subscribeCurrentTime(listener);

    useEditorStore.getState().setCurrentTime(1.25);
    expect(listener).toHaveBeenCalledTimes(1);
    expect(listener).toHaveBeenLastCalledWith(1.25, 0);

    // Setting same value does not re-fire
    useEditorStore.getState().setCurrentTime(1.25);
    expect(listener).toHaveBeenCalledTimes(1);

    // Unrelated store updates do not fire listener
    useEditorStore.getState().setZoom(120);
    useEditorStore.getState().selectClip("clip-1");
    useEditorStore.getState().play();
    useEditorStore.getState().toggleMagnet();
    expect(listener).toHaveBeenCalledTimes(1);

    // Subsequent time tick reports accurate prevTime
    useEditorStore.getState().seek(4.5);
    expect(listener).toHaveBeenCalledTimes(2);
    expect(listener).toHaveBeenLastCalledWith(4.5, 1.25);

    // Stop resets currentTime to 0 and notifies
    useEditorStore.getState().stop();
    expect(listener).toHaveBeenCalledTimes(3);
    expect(listener).toHaveBeenLastCalledWith(0, 4.5);

    // Unsubscribe stops notifications and is idempotent
    unsubscribe();
    unsubscribe();
    useEditorStore.getState().setCurrentTime(2);
    expect(listener).toHaveBeenCalledTimes(3);
  });

  it("supports multiple independent subscribers", () => {
    const first = vi.fn();
    const second = vi.fn();
    const unsubFirst = subscribeCurrentTime(first);
    const unsubSecond = subscribeCurrentTime(second);

    useEditorStore.getState().setCurrentTime(2);
    expect(first).toHaveBeenCalledWith(2, 0);
    expect(second).toHaveBeenCalledWith(2, 0);

    unsubFirst();
    useEditorStore.getState().setCurrentTime(5);
    expect(first).toHaveBeenCalledTimes(1);
    expect(second).toHaveBeenCalledTimes(2);
    expect(second).toHaveBeenLastCalledWith(5, 2);

    unsubSecond();
  });
});
