import "@testing-library/jest-dom/vitest";
import { Profiler } from "react";
import { act, fireEvent, render, screen, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import {
  DEFAULT_CLIP_TRANSFORM,
  type Clip,
  type ProjectManifest,
  type TrackKind,
} from "../../../types/project";
import { useEditorStore } from "../../../store/useEditorStore";
import { ClipBlock } from "../ClipBlock";
import { TimelinePanel } from "../TimelinePanel";
import { TimeRuler, computeTickInterval } from "../TimeRuler";
import { TrackRow } from "../TrackRow";

function makeManifest(clips: Clip[] = []): ProjectManifest {
  return {
    version: "1.0.0",
    id: "proj-timeline-test",
    name: "Timeline Test",
    rootDir: "/tmp/timeline-test",
    width: 1920,
    height: 1080,
    fps: 30,
    tracks: [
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
    ],
    clips,
    templates: [],
    createdAt: "2026-12-17T00:00:00Z",
    updatedAt: "2026-12-17T00:00:00Z",
  };
}

function makeClip(
  overrides: Partial<Clip> & { id: string; trackId: string; kind: TrackKind }
): Clip {
  return {
    name: `Clip ${overrides.id}`,
    timelineStart: 0,
    duration: 2,
    sourceIn: 0,
    transform: { ...DEFAULT_CLIP_TRANSFORM },
    volume: 1,
    ...overrides,
  };
}

function loadProject(clips: Clip[] = []): ProjectManifest {
  const manifest = makeManifest(clips);
  useEditorStore.getState().loadProject(manifest);
  return manifest;
}

function clickClipInSelectMode(
  clipEl: HTMLElement,
  init: MouseEventInit = {}
) {
  const clientX = init.clientX ?? 0;
  fireEvent.mouseDown(clipEl, { button: 0, clientX, ...init });
  fireEvent.mouseUp(window, { clientX });
  fireEvent.click(clipEl, { clientX });
}

function currentClips(): Clip[] {
  return useEditorStore.getState().manifest?.clips ?? [];
}

beforeEach(() => {
  useEditorStore.getState().reset();
});

describe("TimelinePanel", () => {
  it("renders the toolbar, ruler, and four canonical tracks with fallback tracks when no project is loaded", () => {
    render(<TimelinePanel />);
    expect(screen.getByTestId("time-ruler")).toBeInTheDocument();
    expect(screen.getByTestId("track-row-motion_gfx")).toBeInTheDocument();
    expect(screen.getByTestId("track-row-b_cut")).toBeInTheDocument();
    expect(screen.getByTestId("track-row-a_cut")).toBeInTheDocument();
    expect(screen.getByTestId("track-row-voice")).toBeInTheDocument();
    expect(screen.getByText("Motion GFX")).toBeInTheDocument();
    expect(screen.getByText("B-Cut")).toBeInTheDocument();
    expect(screen.getByText("A-Cut")).toBeInTheDocument();
    expect(screen.getByText("Voice")).toBeInTheDocument();
  });

  it("renders modern NLE toolbar controls, crimson playhead pill, Add Video/Audio Track buttons, and numbered track headers", () => {
    loadProject([
      makeClip({
        id: "clip-1",
        trackId: "track-bcut",
        kind: "b_cut",
        duration: 4,
      }),
    ]);
    render(<TimelinePanel />);

    expect(screen.getByRole("button", { name: "Select tool" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Razor tool" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Split at Playhead" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Ripple Delete" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Magnet snap" })).toHaveTextContent("Snap");
    expect(screen.getByRole("button", { name: "+ Add Video Track" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "+ Add Audio Track" })).toBeInTheDocument();

    const handle = screen.getByTestId("playhead-handle");
    expect(handle).toHaveTextContent("00:00+00");
    act(() => {
      useEditorStore.getState().setCurrentTime(1.5);
    });
    expect(handle).toHaveTextContent("00:01+15");

    expect(screen.getByTestId("track-channel-motion_gfx")).toHaveTextContent("4");
    expect(screen.getByTestId("track-channel-b_cut")).toHaveTextContent("3");
    expect(screen.getByTestId("track-channel-a_cut")).toHaveTextContent("2");
    expect(screen.getByTestId("track-channel-voice")).toHaveTextContent("1");

    const bCutRow = screen.getByTestId("track-row-b_cut");
    expect(
      within(bCutRow).getByRole("button", { name: "Hide B-Cut" })
    ).toBeInTheDocument();
    expect(
      within(bCutRow).getByRole("button", { name: "Lock B-Cut" })
    ).toBeInTheDocument();
    expect(
      within(bCutRow).getByRole("button", { name: "Mute B-Cut" })
    ).toBeInTheDocument();
  });

  it("activates Select/Razor tools, toggles magnet snap, and controls zoom via toolbar", () => {
    loadProject([
      makeClip({
        id: "clip-1",
        trackId: "track-bcut",
        kind: "b_cut",
        name: "Interview A",
        duration: 6,
      }),
    ]);
    render(<TimelinePanel />);

    fireEvent.click(screen.getByRole("button", { name: "Razor tool" }));
    expect(useEditorStore.getState().toolMode).toBe("split");

    fireEvent.click(screen.getByRole("button", { name: "Select tool" }));
    expect(useEditorStore.getState().toolMode).toBe("select");

    const magnetBtn = screen.getByRole("button", { name: "Magnet snap" });
    expect(magnetBtn).toHaveAttribute("aria-pressed", "true");
    fireEvent.click(magnetBtn);
    expect(useEditorStore.getState().magnetEnabled).toBe(false);
    expect(magnetBtn).toHaveAttribute("aria-pressed", "false");
    fireEvent.click(magnetBtn);
    expect(useEditorStore.getState().magnetEnabled).toBe(true);

    const initialZoom = useEditorStore.getState().zoom;
    fireEvent.click(screen.getByRole("button", { name: "Zoom in" }));
    expect(useEditorStore.getState().zoom).toBeCloseTo(initialZoom * 1.25);
    fireEvent.click(screen.getByRole("button", { name: "Zoom out" }));
    expect(useEditorStore.getState().zoom).toBeCloseTo(initialZoom);

    act(() => {
      useEditorStore.getState().setZoom(120);
    });
    expect(useEditorStore.getState().zoom).toBe(120);
    fireEvent.click(screen.getByRole("button", { name: "Fit timeline" }));
    expect(useEditorStore.getState().zoom).not.toBeCloseTo(120);
  });

  it("computes adaptive tick intervals based on zoom", () => {
    expect(computeTickInterval(400)).toBeLessThan(computeTickInterval(10));
    expect(computeTickInterval(60)).toBe(1);
    expect(computeTickInterval(10)).toBe(5);
  });

  it("seeks the playhead by clicking and dragging on the time ruler", () => {
    loadProject([
      makeClip({
        id: "clip-1",
        trackId: "track-bcut",
        kind: "b_cut",
        duration: 8,
      }),
    ]);
    render(<TimelinePanel />);
    const ruler = screen.getByTestId("time-ruler");

    fireEvent.mouseDown(ruler, { button: 0, clientX: 180 });
    expect(useEditorStore.getState().currentTime).toBeCloseTo(3);
    fireEvent.mouseMove(window, { clientX: 240 });
    expect(useEditorStore.getState().currentTime).toBeCloseTo(4);
    fireEvent.mouseUp(window);

    fireEvent.mouseDown(ruler, { button: 0, clientX: 60 });
    fireEvent.mouseUp(window);
    expect(useEditorStore.getState().currentTime).toBeCloseTo(1);
  });

  it("razor-splits a clip at the clicked position when the Razor tool is active", () => {
    loadProject([
      makeClip({
        id: "clip-1",
        trackId: "track-bcut",
        kind: "b_cut",
        name: "Interview A",
        timelineStart: 0,
        duration: 6,
      }),
    ]);
    render(<TimelinePanel />);

    fireEvent.click(screen.getByRole("button", { name: "Razor tool" }));
    expect(useEditorStore.getState().toolMode).toBe("split");

    const clipEl = screen.getByTestId("clip-clip-1");
    fireEvent.click(clipEl, { button: 0, clientX: 180 });

    const clips = currentClips();
    expect(clips).toHaveLength(2);
    expect(clips.map((clip) => clip.timelineStart).sort((a, b) => a - b)).toEqual([
      0, 3,
    ]);
    expect(clips.map((clip) => clip.duration).sort((a, b) => a - b)).toEqual([
      3, 3,
    ]);
    expect(clips.find((clip) => clip.id === "clip-1")?.duration).toBeCloseTo(3);
  });

  it("deletes the selected clip via the Delete toolbar button and prunes selection", () => {
    loadProject([
      makeClip({
        id: "clip-1",
        trackId: "track-bcut",
        kind: "b_cut",
        name: "Interview A",
        duration: 4,
      }),
    ]);
    render(<TimelinePanel />);

    const clipEl = screen.getByTestId("clip-clip-1");
    clickClipInSelectMode(clipEl);
    expect(useEditorStore.getState().selectedClipIds).toEqual(["clip-1"]);

    fireEvent.click(screen.getByRole("button", { name: "Delete" }));
    expect(currentClips()).toHaveLength(0);
    expect(useEditorStore.getState().selectedClipIds).toEqual([]);
    expect(screen.queryByTestId("clip-clip-1")).not.toBeInTheDocument();
  });

  it("supports right-click clip context menu (Split, Duplicate, Mute, Ripple Delete)", () => {
    loadProject([
      makeClip({
        id: "clip-1",
        trackId: "track-bcut",
        kind: "b_cut",
        name: "Interview A",
        timelineStart: 0,
        duration: 4,
      }),
      makeClip({
        id: "clip-2",
        trackId: "track-bcut",
        kind: "b_cut",
        name: "Interview B",
        timelineStart: 4,
        duration: 4,
      }),
    ]);
    render(<TimelinePanel />);

    const clipEl = screen.getByTestId("clip-clip-1");
    fireEvent.contextMenu(clipEl, { clientX: 100, clientY: 100 });
    const menu = screen.getByTestId("clip-context-menu-clip-1");
    expect(menu).toBeInTheDocument();

    fireEvent.click(within(menu).getByRole("menuitem", { name: /Mute/i }));
    expect(currentClips().find((c) => c.id === "clip-1")?.muted).toBe(true);

    fireEvent.contextMenu(clipEl, { clientX: 100, clientY: 100 });
    const menu2 = screen.getByTestId("clip-context-menu-clip-1");
    fireEvent.click(
      within(menu2).getByRole("menuitem", { name: /Ripple Delete/i })
    );
    expect(currentClips()).toHaveLength(1);
    expect(currentClips()[0].id).toBe("clip-2");
    expect(currentClips()[0].timelineStart).toBeCloseTo(0);
  });

  it("toggles track mute, hide, and lock flags in the manifest", () => {
    loadProject([]);
    render(<TimelinePanel />);

    const muteBtn = screen.getByRole("button", { name: "Mute B-Cut" });
    fireEvent.click(muteBtn);
    expect(
      useEditorStore.getState().manifest?.tracks.find((t) => t.kind === "b_cut")
        ?.muted
    ).toBe(true);
    expect(muteBtn).toHaveAttribute("aria-pressed", "true");

    const hideBtn = screen.getByRole("button", { name: "Hide Voice" });
    fireEvent.click(hideBtn);
    expect(
      useEditorStore.getState().manifest?.tracks.find((t) => t.kind === "voice")
        ?.hidden
    ).toBe(true);
    expect(hideBtn).toHaveAttribute("aria-pressed", "true");

    const lockBtn = screen.getByRole("button", { name: "Lock Motion GFX" });
    fireEvent.click(lockBtn);
    expect(
      useEditorStore
        .getState()
        .manifest?.tracks.find((t) => t.kind === "motion_gfx")?.locked
    ).toBe(true);
    expect(lockBtn).toHaveAttribute("aria-pressed", "true");

    fireEvent.click(muteBtn);
    expect(
      useEditorStore.getState().manifest?.tracks.find((t) => t.kind === "b_cut")
        ?.muted
    ).toBe(false);
  });

  it("renders a single-path SVG waveform from waveform peaks on Voice clips, with fallback and mute cue", () => {
    const peaks = Array.from({ length: 200 }, (_, index) =>
      Number((0.2 + 0.6 * Math.abs(Math.sin(index * 0.2))).toFixed(3))
    );
    loadProject([
      makeClip({
        id: "voice-1",
        trackId: "track-voice",
        kind: "voice",
        name: "Narration",
        duration: 5,
        sourcePath: "assets/voice/narration.wav",
        waveformPeaks: peaks,
        muted: true,
      }),
      makeClip({
        id: "voice-2",
        trackId: "track-voice",
        kind: "voice",
        name: "Narration Fallback",
        timelineStart: 6,
        duration: 2,
      }),
    ]);
    render(<TimelinePanel />);

    const waveform = screen.getByTestId("waveform-voice-1");
    expect(waveform.querySelectorAll("rect")).toHaveLength(0);
    expect(waveform.querySelectorAll("path")).toHaveLength(1);
    expect(waveform).toHaveAttribute("data-peaks-count", "200");
    expect(waveform.querySelector("path")?.getAttribute("d")).toBeTruthy();
    expect(screen.getByTestId("mute-cue-voice-1")).toBeInTheDocument();
    expect(screen.getByText("narration.wav")).toBeInTheDocument();

    const fallbackWaveform = screen.getByTestId("waveform-voice-2");
    expect(fallbackWaveform.querySelectorAll("rect")).toHaveLength(0);
    expect(fallbackWaveform.querySelectorAll("path")).toHaveLength(1);
  });

  it("drags a clip with magnetic snap guides and commits the snapped position", () => {
    loadProject([
      makeClip({
        id: "clip-a",
        trackId: "track-bcut",
        kind: "b_cut",
        name: "Clip A",
        timelineStart: 0,
        duration: 2,
      }),
      makeClip({
        id: "clip-b",
        trackId: "track-acut",
        kind: "a_cut",
        name: "Clip B",
        timelineStart: 5,
        duration: 2,
      }),
    ]);
    render(<TimelinePanel />);

    const clipEl = screen.getByTestId("clip-clip-a");
    fireEvent.mouseDown(clipEl, { button: 0, clientX: 0 });
    fireEvent.mouseMove(window, { clientX: 180 });
    const guide = screen.getByTestId("timeline-snap-guide");
    expect(guide).toHaveAttribute("data-snap-guide", "5");

    fireEvent.mouseUp(window);
    expect(screen.queryByTestId("timeline-snap-guide")).not.toBeInTheDocument();
    expect(
      currentClips().find((clip) => clip.id === "clip-a")?.timelineStart
    ).toBeCloseTo(3);
  });

  it("trims a clip from its edge handle", () => {
    loadProject([
      makeClip({
        id: "clip-1",
        trackId: "track-bcut",
        kind: "b_cut",
        name: "Interview A",
        timelineStart: 1,
        duration: 4,
      }),
    ]);
    render(<TimelinePanel />);

    const endHandle = screen.getByTestId("trim-end-clip-1");
    fireEvent.mouseDown(endHandle, { button: 0, clientX: 0 });
    fireEvent.mouseMove(window, { clientX: 60 });
    fireEvent.mouseUp(window);

    const trimmed = currentClips().find((clip) => clip.id === "clip-1");
    expect(trimmed?.timelineStart).toBeCloseTo(1);
    expect(trimmed?.duration).toBeCloseTo(5);
  });

  it("selects keyframe diamonds, retimes by dragging, adds by double-click, and removes with Del/button", () => {
    loadProject([
      makeClip({
        id: "clip-kf",
        trackId: "track-bcut",
        kind: "b_cut",
        name: "Keyframed Clip",
        timelineStart: 0,
        duration: 4,
        keyframes: {
          opacity: [
            { id: "kf-1", time: 0, value: 0, easing: "linear" },
            { id: "kf-2", time: 1, value: 1, easing: "easeOut" },
          ],
        },
      }),
    ]);
    useEditorStore.getState().selectClip("clip-kf");
    render(<TimelinePanel />);

    const lane = screen.getByTestId("keyframe-lane-clip-kf-opacity");
    expect(within(lane).getAllByRole("button")).toHaveLength(2);

    // Click selects a keyframe.
    const kf1 = screen.getByTestId("keyframe-clip-kf-kf-1");
    fireEvent.mouseDown(kf1, { button: 0, clientX: 0 });
    fireEvent.mouseUp(window);
    expect(useEditorStore.getState().selectedKeyframe).toEqual({
      clipId: "clip-kf",
      property: "opacity",
      keyframeId: "kf-1",
    });
    expect(kf1).toHaveAttribute("aria-pressed", "true");

    // Drag diamond kf-2 from 1.0s to 2.5s (90px at 60px/s).
    const kf2 = screen.getByTestId("keyframe-clip-kf-kf-2");
    fireEvent.mouseDown(kf2, { button: 0, clientX: 60 });
    fireEvent.mouseMove(window, { clientX: 150 });
    fireEvent.mouseUp(window);
    let frames =
      currentClips().find((clip) => clip.id === "clip-kf")?.keyframes
        ?.opacity ?? [];
    expect(frames.find((frame) => frame.id === "kf-2")?.time).toBeCloseTo(2.5);

    // Double-click empty lane adds a keyframe at 3.0s with evaluated value.
    fireEvent.doubleClick(lane, { clientX: 180 });
    frames =
      useEditorStore.getState().manifest?.clips.find(
        (clip) => clip.id === "clip-kf"
      )?.keyframes?.opacity ?? [];
    expect(frames).toHaveLength(3);
    const added = frames.find((frame) => Math.abs(frame.time - 3) < 1e-6);
    expect(added).toBeDefined();
    expect(added?.easing).toBe("linear");
    expect(added?.value).toBeCloseTo(1);
    expect(useEditorStore.getState().selectedKeyframe?.keyframeId).toBe(
      added?.id
    );

    // Del removes the selected keyframe.
    fireEvent.keyDown(lane, { key: "Delete" });
    frames =
      useEditorStore.getState().manifest?.clips.find(
        (clip) => clip.id === "clip-kf"
      )?.keyframes?.opacity ?? [];
    expect(frames).toHaveLength(2);
    expect(useEditorStore.getState().selectedKeyframe).toBeNull();

    // Selecting another diamond exposes the delete button.
    const kf1Again = screen.getByTestId("keyframe-clip-kf-kf-1");
    fireEvent.click(kf1Again);
    expect(useEditorStore.getState().selectedKeyframe?.keyframeId).toBe("kf-1");
    const deleteBtn = screen.getByRole("button", {
      name: "Delete selected keyframe opacity",
    });
    fireEvent.click(deleteBtn);
    frames =
      useEditorStore.getState().manifest?.clips.find(
        (clip) => clip.id === "clip-kf"
      )?.keyframes?.opacity ?? [];
    expect(frames.map((frame) => frame.id)).toEqual(["kf-2"]);
  });

  it("collapses the keyframe lane when global Keyframes visibility is off", () => {
    loadProject([
      makeClip({
        id: "clip-kf",
        trackId: "track-bcut",
        kind: "b_cut",
        name: "Keyframed Clip",
        duration: 4,
        keyframes: {
          scale: [{ id: "kf-1", time: 0.5, value: 1.2, easing: "linear" }],
        },
      }),
    ]);
    useEditorStore.getState().selectClip("clip-kf");
    render(<TimelinePanel />);
    expect(
      screen.getByTestId("keyframe-lane-clip-kf-scale")
    ).toBeInTheDocument();

    act(() => {
      useEditorStore.getState().toggleKeyframes(false);
    });
    expect(
      screen.queryByTestId("keyframe-lane-clip-kf-scale")
    ).not.toBeInTheDocument();
  });

  it("adds a new channel via Add Channel button with channelOfTrack numbering and supports inline track rename", () => {
    loadProject([]);
    render(<TimelinePanel />);

    expect(screen.getByRole("button", { name: "Add Marker" })).toBeInTheDocument();

    fireEvent.click(screen.getByTestId("add-channel-btn"));
    const addedTrack = useEditorStore
      .getState()
      .manifest?.tracks.find((track) => track.kind === "channel");
    expect(addedTrack).toBeDefined();
    expect(addedTrack?.channel).toBe(5);
    expect(
      screen.getByTestId(`track-channel-${addedTrack!.id}`)
    ).toHaveTextContent("5");

    // Inline rename of track header
    const nameEl = screen.getByTestId(`track-name-${addedTrack!.id}`);
    fireEvent.doubleClick(nameEl);
    const input = screen.getByTestId(`track-rename-input-${addedTrack!.id}`);
    fireEvent.change(input, { target: { value: "Effects Top" } });
    fireEvent.keyDown(input, { key: "Enter" });
    expect(
      useEditorStore
        .getState()
        .manifest?.tracks.find((track) => track.id === addedTrack!.id)?.name
    ).toBe("Effects Top");
  });

  it("moves a clip to another channel when dragged vertically onto its lane", () => {
    loadProject([
      makeClip({
        id: "clip-drag-ch",
        trackId: "track-acut",
        kind: "a_cut",
        name: "Drag Me",
        timelineStart: 1,
        duration: 3,
      }),
    ]);
    render(<TimelinePanel />);

    const motionLane = screen.getByTestId("track-lane-motion_gfx");
    const bcutLane = screen.getByTestId("track-lane-b_cut");
    const acutLane = screen.getByTestId("track-lane-a_cut");
    const voiceLane = screen.getByTestId("track-lane-voice");

    const mockRect = (top: number, height = 60): DOMRect =>
      ({
        x: 0,
        y: top,
        top,
        bottom: top + height,
        left: 0,
        right: 800,
        width: 800,
        height,
        toJSON: () => ({}),
      }) as DOMRect;

    motionLane.getBoundingClientRect = () => mockRect(0);
    bcutLane.getBoundingClientRect = () => mockRect(60);
    acutLane.getBoundingClientRect = () => mockRect(120);
    voiceLane.getBoundingClientRect = () => mockRect(180);

    const clipEl = screen.getByTestId("clip-clip-drag-ch");
    fireEvent.mouseDown(clipEl, { button: 0, clientX: 60, clientY: 140 });
    fireEvent.mouseMove(window, { clientX: 60, clientY: 80 });
    expect(bcutLane).toHaveAttribute("data-drop-target", "true");
    fireEvent.mouseUp(window, { clientX: 60, clientY: 80 });

    expect(bcutLane).toHaveAttribute("data-drop-target", "false");
    expect(
      currentClips().find((clip) => clip.id === "clip-drag-ch")?.trackId
    ).toBe("track-bcut");
  });

  it("solos a track and restores prior visibility/mute flags on unsolo", () => {
    loadProject([]);
    render(<TimelinePanel />);

    const soloBtn = screen.getByRole("button", { name: "Solo B-Cut" });
    fireEvent.click(soloBtn);
    expect(soloBtn).toHaveAttribute("aria-pressed", "true");

    const tracksSoloed = useEditorStore.getState().manifest?.tracks ?? [];
    expect(tracksSoloed.find((t) => t.kind === "b_cut")?.hidden).toBe(false);
    expect(tracksSoloed.find((t) => t.kind === "a_cut")?.hidden).toBe(true);
    expect(tracksSoloed.find((t) => t.kind === "a_cut")?.muted).toBe(true);

    fireEvent.click(soloBtn);
    expect(soloBtn).toHaveAttribute("aria-pressed", "false");
    const tracksRestored = useEditorStore.getState().manifest?.tracks ?? [];
    expect(tracksRestored.find((t) => t.kind === "a_cut")?.hidden).toBe(false);
    expect(tracksRestored.find((t) => t.kind === "a_cut")?.muted).toBe(false);
  });

  it("filters tracks by track/clip name and toggles inline Modes column with blend mode control", () => {
    loadProject([
      makeClip({
        id: "clip-mode-1",
        trackId: "track-bcut",
        kind: "b_cut",
        name: "Field Sunrise",
        duration: 4,
      }),
    ]);
    render(<TimelinePanel />);

    const filterInput = screen.getByLabelText("Filter tracks");
    fireEvent.change(filterInput, { target: { value: "Sunrise" } });
    expect(screen.getByTestId("track-row-b_cut")).toBeInTheDocument();
    expect(screen.queryByTestId("track-row-voice")).not.toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "Clear track filter" }));
    expect(screen.getByTestId("track-row-voice")).toBeInTheDocument();

    // Toggle Modes column and update blend mode inline
    const modesBtn = screen.getByRole("button", {
      name: "Toggle track modes column",
    });
    fireEvent.click(modesBtn);
    expect(modesBtn).toHaveAttribute("aria-pressed", "true");

    const blendSelect = screen.getByLabelText("Blend mode for B-Cut");
    fireEvent.change(blendSelect, { target: { value: "screen" } });
    expect(
      currentClips().find((c) => c.id === "clip-mode-1")?.blendMode
    ).toBe("screen");
  });

  it("renders synchronized left-header keyframe rows when a clip keyframe lane is expanded", () => {
    loadProject([
      makeClip({
        id: "clip-kf-sync",
        trackId: "track-motion",
        kind: "motion_gfx",
        name: "Animated Title",
        duration: 4,
        keyframes: {
          opacity: [{ id: "kf-a", time: 0, value: 0, easing: "linear" }],
        },
      }),
    ]);
    useEditorStore.getState().selectClip("clip-kf-sync");
    render(<TimelinePanel />);

    const headerRows = screen.getByTestId("track-keyframe-header-track-motion");
    expect(headerRows).toBeInTheDocument();
    expect(headerRows).toHaveTextContent("opacity");
  });

  it("partitions Video tracks UP and Audio tracks DOWN separated by a crisp AV divider", () => {
    loadProject([
      makeClip({
        id: "v-1",
        trackId: "track-acut",
        kind: "a_cut",
        name: "Main Video",
        duration: 4,
      }),
      makeClip({
        id: "a-1",
        trackId: "track-voice",
        kind: "voice",
        name: "Voiceover",
        duration: 4,
      }),
    ]);
    render(<TimelinePanel />);

    const videoGroup = screen.getByTestId("timeline-video-group");
    const divider = screen.getByTestId("timeline-av-divider");
    const audioGroup = screen.getByTestId("timeline-audio-group");

    expect(within(videoGroup).getByTestId("track-row-motion_gfx")).toBeInTheDocument();
    expect(within(videoGroup).getByTestId("track-row-b_cut")).toBeInTheDocument();
    expect(within(videoGroup).getByTestId("track-row-a_cut")).toBeInTheDocument();
    expect(within(audioGroup).getByTestId("track-row-voice")).toBeInTheDocument();

    // Verify DOM order: video group before divider, divider before audio group
    expect(
      videoGroup.compareDocumentPosition(divider) &
        Node.DOCUMENT_POSITION_FOLLOWING
    ).toBeTruthy();
    expect(
      divider.compareDocumentPosition(audioGroup) &
        Node.DOCUMENT_POSITION_FOLLOWING
    ).toBeTruthy();
  });

  it("triggers 0 React re-renders of TimelinePanel, TrackRow, and ClipBlock during rapid 60fps currentTime ticks", () => {
    const manifest = loadProject([
      makeClip({
        id: "clip-perf-1",
        trackId: "track-acut",
        kind: "a_cut",
        name: "Hero Shot",
        timelineStart: 0,
        duration: 10,
      }),
      makeClip({
        id: "clip-perf-2",
        trackId: "track-voice",
        kind: "voice",
        name: "Narration",
        timelineStart: 0,
        duration: 10,
      }),
    ]);

    let timelineRenders = 0;
    let trackRowRenders = 0;
    let clipBlockRenders = 0;
    const noop = vi.fn();

    render(
      <>
        <Profiler
          id="timeline-panel"
          onRender={() => {
            timelineRenders += 1;
          }}
        >
          <TimelinePanel />
        </Profiler>
        <Profiler
          id="isolated-track-row"
          onRender={() => {
            trackRowRenders += 1;
          }}
        >
          <TrackRow
            track={manifest.tracks[2]}
            channelNumber={2}
            clips={[manifest.clips[0]]}
            allClips={manifest.clips}
            zoom={60}
            timelineWidth={800}
            selectedClipIds={[]}
            toolMode="select"
            magnetEnabled={true}
            onToggleKeyframeLane={noop}
          />
        </Profiler>
        <Profiler
          id="isolated-clip-block"
          onRender={() => {
            clipBlockRenders += 1;
          }}
        >
          <ClipBlock
            clip={manifest.clips[0]}
            zoom={60}
            allClips={manifest.clips}
            selected={false}
            toolMode="select"
            magnetEnabled={true}
            keyframeLaneExpanded={false}
            onToggleKeyframeLane={noop}
          />
        </Profiler>
      </>
    );

    // Reset counts after initial mount/effect stabilization
    timelineRenders = 0;
    trackRowRenders = 0;
    clipBlockRenders = 0;

    act(() => {
      for (let frame = 1; frame <= 30; frame += 1) {
        useEditorStore.getState().setCurrentTime(frame / 30);
      }
    });

    expect(timelineRenders).toBe(0);
    expect(trackRowRenders).toBe(0);
    expect(clipBlockRenders).toBe(0);

    // Playhead DOM elements and live timecode stayed accurately synced at t = 1.0s (30f)
    expect(screen.getByTestId("playhead-handle")).toHaveTextContent("00:01+00");
    expect(screen.getByTestId("timeline-playhead")).toHaveStyle({
      transform: "translate3d(60px, 0, 0)",
    });
    expect(screen.getByTestId("timeline-timecode")).toHaveTextContent(
      "00:00:01:00"
    );
  });

  it("supports Ctrl/Cmd toggle selection, group-preserving multi-clip drag, and single-click collapse", () => {
    loadProject([
      makeClip({
        id: "c1",
        trackId: "track-bcut",
        kind: "b_cut",
        timelineStart: 0,
        duration: 2,
      }),
      makeClip({
        id: "c2",
        trackId: "track-acut",
        kind: "a_cut",
        timelineStart: 2,
        duration: 2,
      }),
    ]);
    render(<TimelinePanel />);

    const clip1 = screen.getByTestId("clip-c1");
    const clip2 = screen.getByTestId("clip-c2");

    // Select c1, then Ctrl+Click c2 to toggle into multi-selection
    clickClipInSelectMode(clip1);
    expect(useEditorStore.getState().selectedClipIds).toEqual(["c1"]);

    fireEvent.mouseDown(clip2, { button: 0, ctrlKey: true, clientX: 120 });
    fireEvent.mouseUp(window, { clientX: 120 });
    expect(useEditorStore.getState().selectedClipIds).toEqual(["c1", "c2"]);

    // Dragging c1 while both are selected moves BOTH clips together
    fireEvent.mouseDown(clip1, { button: 0, clientX: 0 });
    fireEvent.mouseMove(window, { clientX: 60 }); // +1s
    fireEvent.mouseUp(window, { clientX: 60 });

    const movedClips = currentClips();
    expect(movedClips.find((c) => c.id === "c1")?.timelineStart).toBeCloseTo(1);
    expect(movedClips.find((c) => c.id === "c2")?.timelineStart).toBeCloseTo(3);

    // Plain click without dragging on already-selected c1 collapses selection to c1
    clickClipInSelectMode(clip1, { clientX: 60 });
    expect(useEditorStore.getState().selectedClipIds).toEqual(["c1"]);
  });

  it("previews neighbor push in default Push (shuffle) mode, never overrides on drop, and reverts both in one Undo", () => {
    loadProject([
      makeClip({
        id: "c1",
        trackId: "track-bcut",
        kind: "b_cut",
        timelineStart: 0,
        duration: 2,
      }),
      makeClip({
        id: "c2",
        trackId: "track-bcut",
        kind: "b_cut",
        timelineStart: 2,
        duration: 2,
      }),
    ]);
    useEditorStore.getState().toggleMagnet(false);
    render(<TimelinePanel />);

    const clip1 = screen.getByTestId("clip-c1");
    const clip2 = screen.getByTestId("clip-c2");
    const historyBefore = useEditorStore.getState().history.past.length;

    // Drag c1 right by +1s (60px) so it collides with c2 at 2..4
    fireEvent.mouseDown(clip1, { button: 0, clientX: 0 });
    fireEvent.mouseMove(window, { clientX: 60 });

    // Live displacement preview BEFORE drop: c1 dragged, c2 pushed right by +1s (60px)
    expect(clip1).toHaveAttribute("data-drag-state", "dragged");
    expect(clip2).toHaveAttribute("data-drag-state", "displaced");
    expect(clip2).toHaveStyle({ transform: "translate3d(60px, 0px, 0)" });

    fireEvent.mouseUp(window, { clientX: 60 });

    const afterDrop = currentClips();
    expect(afterDrop.find((c) => c.id === "c1")?.timelineStart).toBeCloseTo(1);
    expect(afterDrop.find((c) => c.id === "c2")?.timelineStart).toBeCloseTo(3);
    expect(useEditorStore.getState().history.past.length).toBe(
      historyBefore + 1
    );

    // Single Undo restores both c1 and c2 atomically
    act(() => {
      useEditorStore.getState().undo();
    });
    const afterUndo = currentClips();
    expect(afterUndo.find((c) => c.id === "c1")?.timelineStart).toBeCloseTo(0);
    expect(afterUndo.find((c) => c.id === "c2")?.timelineStart).toBeCloseTo(2);
  });

  it("aborts clip drag cleanly on Escape with zero store mutation and zero undo entry", () => {
    loadProject([
      makeClip({
        id: "c1",
        trackId: "track-bcut",
        kind: "b_cut",
        timelineStart: 1,
        duration: 2,
      }),
    ]);
    useEditorStore.getState().toggleMagnet(false);
    render(<TimelinePanel />);

    const clip1 = screen.getByTestId("clip-c1");
    const historyBefore = useEditorStore.getState().history.past.length;

    fireEvent.mouseDown(clip1, { button: 0, clientX: 60 });
    fireEvent.mouseMove(window, { clientX: 180 });
    expect(clip1).toHaveAttribute("data-drag-state", "dragged");

    // Press Escape to cancel mid-drag
    fireEvent.keyDown(window, { key: "Escape" });
    expect(clip1).toHaveAttribute("data-drag-state", "idle");

    // Subsequent mouseUp commits nothing
    fireEvent.mouseUp(window, { clientX: 180 });
    expect(currentClips().find((c) => c.id === "c1")?.timelineStart).toBeCloseTo(1);
    expect(useEditorStore.getState().history.past.length).toBe(historyBefore);
  });

  it("keeps locked clips stationary during mixed locked + unlocked group drag", () => {
    loadProject([
      makeClip({
        id: "unlocked-1",
        trackId: "track-bcut",
        kind: "b_cut",
        timelineStart: 0,
        duration: 2,
        locked: false,
      }),
      makeClip({
        id: "locked-1",
        trackId: "track-acut",
        kind: "a_cut",
        timelineStart: 2,
        duration: 2,
        locked: true,
      }),
    ]);
    useEditorStore.getState().toggleMagnet(false);
    useEditorStore.getState().selectClip(["unlocked-1", "locked-1"]);
    render(<TimelinePanel />);

    const unlockedEl = screen.getByTestId("clip-unlocked-1");
    fireEvent.mouseDown(unlockedEl, { button: 0, clientX: 0 });
    fireEvent.mouseMove(window, { clientX: 120 }); // +2s
    fireEvent.mouseUp(window, { clientX: 120 });

    const clipsAfter = currentClips();
    expect(
      clipsAfter.find((c) => c.id === "unlocked-1")?.timelineStart
    ).toBeCloseTo(2);
    expect(
      clipsAfter.find((c) => c.id === "locked-1")?.timelineStart
    ).toBeCloseTo(2);
  });

  it("supports rubber-band marquee box-select on empty lane space and cancels cleanly on Escape", () => {
    loadProject([
      makeClip({
        id: "m1",
        trackId: "track-bcut",
        kind: "b_cut",
        timelineStart: 1,
        duration: 2,
      }),
      makeClip({
        id: "m2",
        trackId: "track-bcut",
        kind: "b_cut",
        timelineStart: 4,
        duration: 2,
      }),
    ]);
    render(<TimelinePanel />);

    const bcutLane = screen.getByTestId("track-lane-b_cut");
    const mockLaneRect = {
      x: 228,
      y: 76,
      top: 76,
      bottom: 120,
      left: 228,
      right: 1228,
      width: 1000,
      height: 44,
      toJSON: () => ({}),
    } as DOMRect;
    bcutLane.getBoundingClientRect = () => mockLaneRect;

    // Drag marquee from x=240 (0.2s) to x=540 (5.2s) across track-bcut
    fireEvent.mouseDown(bcutLane, { button: 0, clientX: 240, clientY: 90 });
    fireEvent.mouseMove(window, { clientX: 540, clientY: 110 });

    expect(screen.getByTestId("timeline-marquee")).toBeInTheDocument();
    expect(useEditorStore.getState().selectedClipIds).toEqual(["m1", "m2"]);

    fireEvent.mouseUp(window, { clientX: 540, clientY: 110 });
    expect(screen.queryByTestId("timeline-marquee")).not.toBeInTheDocument();
    expect(useEditorStore.getState().selectedClipIds).toEqual(["m1", "m2"]);

    // Escape cancels an in-progress marquee and restores prior selection
    fireEvent.mouseDown(bcutLane, { button: 0, clientX: 230, clientY: 90 });
    fireEvent.mouseMove(window, { clientX: 250, clientY: 100 });
    fireEvent.keyDown(window, { key: "Escape" });
    expect(screen.queryByTestId("timeline-marquee")).not.toBeInTheDocument();
    expect(useEditorStore.getState().selectedClipIds).toEqual(["m1", "m2"]);
  });

  it("snaps trim handles magnetically and aborts trim on Escape", () => {
    loadProject([
      makeClip({
        id: "trim-a",
        trackId: "track-bcut",
        kind: "b_cut",
        timelineStart: 0,
        duration: 2,
      }),
      makeClip({
        id: "trim-b",
        trackId: "track-acut",
        kind: "a_cut",
        timelineStart: 3,
        duration: 2,
      }),
    ]);
    render(<TimelinePanel />);

    const endHandle = screen.getByTestId("trim-end-trim-a");
    // Drag end handle from 2s to ~2.95s (+57px -> within 8px snap threshold of 3.0s)
    fireEvent.mouseDown(endHandle, { button: 0, clientX: 0 });
    fireEvent.mouseMove(window, { clientX: 57 });
    expect(screen.getByTestId("timeline-snap-guide")).toHaveAttribute(
      "data-snap-guide",
      "3"
    );
    fireEvent.mouseUp(window);
    expect(currentClips().find((c) => c.id === "trim-a")?.duration).toBeCloseTo(3);

    // Abort trim with Escape -> duration stays 3
    fireEvent.mouseDown(endHandle, { button: 0, clientX: 0 });
    fireEvent.mouseMove(window, { clientX: 120 });
    fireEvent.keyDown(window, { key: "Escape" });
    fireEvent.mouseUp(window);
    expect(currentClips().find((c) => c.id === "trim-a")?.duration).toBeCloseTo(3);
  });

  it("zooms anchored to cursor on Ctrl+Wheel and scrolls horizontally on Shift+Wheel", () => {
    loadProject([
      makeClip({
        id: "zoom-1",
        trackId: "track-acut",
        kind: "a_cut",
        timelineStart: 0,
        duration: 20,
      }),
    ]);
    render(<TimelinePanel />);

    const scrollEl = screen.getByTestId("timeline-scroll");
    const zoomBefore = useEditorStore.getState().zoom;
    fireEvent.wheel(scrollEl, { ctrlKey: true, deltaY: -100, clientX: 428 });
    expect(useEditorStore.getState().zoom).toBeGreaterThan(zoomBefore);

    scrollEl.scrollLeft = 20;
    fireEvent.wheel(scrollEl, { shiftKey: true, deltaY: 80 });
    expect(scrollEl.scrollLeft).toBe(100);
  });

  it("computes live vertical drag dyPx from post-expansion lane rects when dragging a newly selected keyframed clip", () => {
    loadProject([
      makeClip({
        id: "kf-drag-1",
        trackId: "track-motion",
        kind: "motion_gfx",
        name: "Lower Third",
        timelineStart: 0.5,
        duration: 3,
        keyframes: {
          opacity: [{ id: "k1", time: 0, value: 0, easing: "linear" }],
          x: [{ id: "k2", time: 0.5, value: 100, easing: "easeOut" }],
        },
      }),
    ]);
    render(<TimelinePanel />);

    const motionLane = screen.getByTestId("track-lane-motion_gfx");
    const bcutLane = screen.getByTestId("track-lane-b_cut");
    const acutLane = screen.getByTestId("track-lane-a_cut");
    const voiceLane = screen.getByTestId("track-lane-voice");

    const makeRect = (top: number, height: number): DOMRect =>
      ({
        x: 228,
        y: top,
        top,
        bottom: top + height,
        left: 228,
        right: 1028,
        width: 800,
        height,
        toJSON: () => ({}),
      }) as DOMRect;

    // Simulate dynamic layout shift: once kf-drag-1 is selected, its 2 keyframe lanes expand
    // motionLane from 44px -> 99px (+55px), pushing bcutLane.top from 44 -> 99.
    const isExpanded = () =>
      useEditorStore.getState().selectedClipIds.includes("kf-drag-1");

    motionLane.getBoundingClientRect = () =>
      makeRect(0, isExpanded() ? 99 : 44);
    bcutLane.getBoundingClientRect = () =>
      makeRect(isExpanded() ? 99 : 44, 44);
    acutLane.getBoundingClientRect = () =>
      makeRect(isExpanded() ? 143 : 88, 44);
    voiceLane.getBoundingClientRect = () =>
      makeRect(isExpanded() ? 205 : 150, 44);

    // Clip is initially unselected, so pre-drag bcutLane.top is 44.
    const clipEl = screen.getByTestId("clip-kf-drag-1");
    fireEvent.mouseDown(clipEl, { button: 0, clientX: 260, clientY: 20 });

    // Selection expanded keyframe lanes -> bcutLane is now at y=99..143.
    expect(screen.getByTestId("keyframe-lanes-kf-drag-1")).toBeInTheDocument();

    // Drag straight down onto B-Cut at clientY=115.
    fireEvent.mouseMove(window, { clientX: 260, clientY: 115 });

    // Live measurement must yield dyPx = 99px (exact 1:1 with post-expansion B-Cut top), NOT stale 44px.
    expect(clipEl).toHaveAttribute("data-drag-state", "dragged");
    expect(clipEl).toHaveStyle({ transform: "translate3d(0px, 99px, 0)" });
    expect(bcutLane).toHaveAttribute("data-drop-target", "true");

    fireEvent.mouseUp(window, { clientX: 260, clientY: 115 });
    expect(
      currentClips().find((c) => c.id === "kf-drag-1")?.trackId
    ).toBe("track-bcut");
  });

  it("auto-scrolls horizontally during marquee selection near edges and stops rAF at scroll boundaries", () => {
    loadProject([
      makeClip({
        id: "far-clip",
        trackId: "track-bcut",
        kind: "b_cut",
        timelineStart: 8,
        duration: 2,
      }),
    ]);

    const rafCallbacks: FrameRequestCallback[] = [];
    const rafSpy = vi
      .spyOn(window, "requestAnimationFrame")
      .mockImplementation((cb) => {
        rafCallbacks.push(cb);
        return rafCallbacks.length;
      });
    const cancelSpy = vi
      .spyOn(window, "cancelAnimationFrame")
      .mockImplementation(() => {});

    try {
      render(<TimelinePanel />);
      const scrollEl = screen.getByTestId("timeline-scroll");
      const bcutLane = screen.getByTestId("track-lane-b_cut");

      scrollEl.getBoundingClientRect = () =>
        ({
          x: 0,
          y: 0,
          top: 0,
          bottom: 300,
          left: 0,
          right: 600,
          width: 600,
          height: 300,
          toJSON: () => ({}),
        }) as DOMRect;
      bcutLane.getBoundingClientRect = () =>
        ({
          x: 228,
          y: 76,
          top: 76,
          bottom: 120,
          left: 228,
          right: 1228,
          width: 1000,
          height: 44,
          toJSON: () => ({}),
        }) as DOMRect;

      // Start marquee and drag near the right viewport edge (clientX=590 > 600-36)
      fireEvent.mouseDown(bcutLane, { button: 0, clientX: 300, clientY: 90 });
      fireEvent.mouseMove(window, { clientX: 590, clientY: 100 });
      expect(screen.getByTestId("timeline-marquee")).toBeInTheDocument();

      // Run scheduled edge-scroll ticks -> scrollLeft advances
      act(() => {
        const pending = rafCallbacks.splice(0, rafCallbacks.length);
        for (const cb of pending) cb(16);
      });
      expect(scrollEl.scrollLeft).toBeGreaterThan(0);

      // Drag back to left edge at scrollLeft=0 -> once clamped at 0, edge scroll stops rescheduling
      scrollEl.scrollLeft = 0;
      fireEvent.mouseMove(window, { clientX: 235, clientY: 100 });
      rafCallbacks.length = 0;
      // Trigger one flush + boundary check
      fireEvent.mouseMove(window, { clientX: 234, clientY: 100 });
      act(() => {
        const pending = rafCallbacks.splice(0, rafCallbacks.length);
        for (const cb of pending) cb(32);
      });
      // No further edge-scroll loop should spin once scrollLeft remained 0
      expect(scrollEl.scrollLeft).toBe(0);

      fireEvent.mouseUp(window, { clientX: 234, clientY: 100 });
      expect(screen.queryByTestId("timeline-marquee")).not.toBeInTheDocument();
    } finally {
      rafSpy.mockRestore();
      cancelSpy.mockRestore();
    }
  });
});

// Keep TimeRuler referenced cleanly if needed by TypeScript unused checks
void TimeRuler;
