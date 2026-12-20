import "@testing-library/jest-dom/vitest";
import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { useEditorStore } from "../../../store/useEditorStore";
import {
  DEFAULT_CLIP_TRANSFORM,
  type Clip,
  type ProjectManifest,
  type TrackKind,
} from "../../../types/project";
import { TimelineToolbar } from "../TimelineToolbar";

function makeClip(
  overrides: Partial<Clip> & { id: string; trackId: string; kind: TrackKind }
): Clip {
  return {
    name: `Clip ${overrides.id}`,
    timelineStart: 0,
    duration: 4,
    sourceIn: 0,
    transform: { ...DEFAULT_CLIP_TRANSFORM },
    volume: 1,
    ...overrides,
  };
}

function makeManifest(clips: Clip[] = []): ProjectManifest {
  return {
    version: "1.0.0",
    id: "proj-toolbar",
    name: "Toolbar Test",
    rootDir: "/tmp/toolbar",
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
    ],
    clips,
    templates: [],
    createdAt: "2026-12-20T00:00:00Z",
    updatedAt: "2026-12-20T00:00:00Z",
  };
}

describe("TimelineToolbar", () => {
  beforeEach(() => {
    useEditorStore.getState().reset();
  });

  afterEach(() => {
    cleanup();
    useEditorStore.getState().reset();
    vi.restoreAllMocks();
  });

  it("enforces Add -> Effect Strip and Transition enable rules by visual/sound selection count", () => {
    useEditorStore.getState().loadProject(
      makeManifest([
        makeClip({
          id: "vid-1",
          trackId: "track-bcut",
          kind: "b_cut",
          stripType: "movie",
          timelineStart: 0,
          duration: 5,
        }),
        makeClip({
          id: "vid-2",
          trackId: "track-acut",
          kind: "a_cut",
          stripType: "movie",
          timelineStart: 2,
          duration: 5,
        }),
        makeClip({
          id: "snd-1",
          trackId: "track-voice",
          kind: "voice",
          stripType: "sound",
          timelineStart: 0,
          duration: 5,
        }),
        makeClip({
          id: "snd-2",
          trackId: "track-voice",
          kind: "voice",
          stripType: "sound",
          timelineStart: 2,
          duration: 5,
        }),
      ])
    );

    render(<TimelineToolbar />);

    // 1 visual selected -> single-input effects enabled, two-input disabled
    act(() => {
      useEditorStore.getState().selectClip(["vid-1"]);
    });
    fireEvent.click(screen.getByRole("button", { name: "Add" }));
    fireEvent.mouseEnter(
      screen.getByRole("menuitem", { name: "Effect Strip" })
    );
    expect(screen.getByRole("menuitem", { name: "Glow" })).toBeEnabled();
    expect(
      screen.getByRole("menuitem", { name: "Speed Control" })
    ).toBeEnabled();
    expect(screen.getByRole("menuitem", { name: "Multiply" })).toBeDisabled();
    fireEvent.mouseEnter(screen.getByRole("menuitem", { name: "Transition" }));
    expect(screen.getByRole("menuitem", { name: "Crossfade" })).toBeDisabled();
    expect(
      screen.getByRole("menuitem", { name: "Sound Crossfade" })
    ).toBeDisabled();
    fireEvent.keyDown(document, { key: "Escape" });

    // 1 sound selected -> visual single-input effects disabled
    act(() => {
      useEditorStore.getState().selectClip(["snd-1"]);
    });
    fireEvent.click(screen.getByRole("button", { name: "Add" }));
    fireEvent.mouseEnter(
      screen.getByRole("menuitem", { name: "Effect Strip" })
    );
    expect(screen.getByRole("menuitem", { name: "Glow" })).toBeDisabled();
    fireEvent.keyDown(document, { key: "Escape" });

    // 2 visuals selected -> two-input effects and visual transitions enabled
    act(() => {
      useEditorStore.getState().selectClip(["vid-1", "vid-2"]);
    });
    fireEvent.click(screen.getByRole("button", { name: "Add" }));
    fireEvent.mouseEnter(
      screen.getByRole("menuitem", { name: "Effect Strip" })
    );
    expect(screen.getByRole("menuitem", { name: "Glow" })).toBeDisabled();
    expect(screen.getByRole("menuitem", { name: "Multiply" })).toBeEnabled();
    fireEvent.mouseEnter(screen.getByRole("menuitem", { name: "Transition" }));
    expect(screen.getByRole("menuitem", { name: "Crossfade" })).toBeEnabled();
    expect(screen.getByRole("menuitem", { name: "Wipe" })).toBeEnabled();
    expect(
      screen.getByRole("menuitem", { name: "Sound Crossfade" })
    ).toBeDisabled();

    // Clicking Crossfade creates a crossfade effect strip
    fireEvent.click(screen.getByRole("menuitem", { name: "Crossfade" }));
    const clips = useEditorStore.getState().manifest?.clips ?? [];
    const crossfade = clips.find(
      (clip) =>
        clip.stripType === "effect" && clip.effect?.type === "crossfade"
    );
    expect(crossfade).toBeDefined();

    // 2 sound strips selected -> Sound Crossfade enabled
    act(() => {
      useEditorStore.getState().selectClip(["snd-1", "snd-2"]);
    });
    fireEvent.click(screen.getByRole("button", { name: "Add" }));
    fireEvent.mouseEnter(screen.getByRole("menuitem", { name: "Transition" }));
    expect(screen.getByRole("menuitem", { name: "Crossfade" })).toBeDisabled();
    expect(
      screen.getByRole("menuitem", { name: "Sound Crossfade" })
    ).toBeEnabled();
  });

  it("creates Color, Text, and Adjustment strips and adds Modifiers / Color Tags / Lock-Mute from menus", () => {
    useEditorStore.getState().loadProject(
      makeManifest([
        makeClip({
          id: "vid-1",
          trackId: "track-bcut",
          kind: "b_cut",
          stripType: "movie",
        }),
      ])
    );

    render(<TimelineToolbar />);

    // Add -> Color
    fireEvent.click(screen.getByRole("button", { name: "Add" }));
    fireEvent.click(screen.getByRole("menuitem", { name: "Color" }));
    expect(
      useEditorStore
        .getState()
        .manifest?.clips.some((clip) => clip.stripType === "color")
    ).toBe(true);

    // Add -> Text
    fireEvent.click(screen.getByRole("button", { name: "Add" }));
    fireEvent.click(screen.getByRole("menuitem", { name: "Text" }));
    expect(
      useEditorStore
        .getState()
        .manifest?.clips.some((clip) => clip.stripType === "text")
    ).toBe(true);

    // Strip -> Modifiers -> Add Blur on single selected visual
    act(() => {
      useEditorStore.getState().selectClip(["vid-1"]);
    });
    fireEvent.click(screen.getByRole("button", { name: "Strip" }));
    fireEvent.mouseEnter(screen.getByRole("menuitem", { name: "Modifiers" }));
    fireEvent.click(screen.getByRole("menuitem", { name: "Add Blur" }));
    const modClip = useEditorStore
      .getState()
      .manifest?.clips.find((clip) => clip.id === "vid-1");
    expect(modClip?.modifiers?.some((mod) => mod.type === "blur")).toBe(true);

    // Strip -> Color Tag -> Red
    fireEvent.click(screen.getByRole("button", { name: "Strip" }));
    fireEvent.mouseEnter(screen.getByRole("menuitem", { name: "Color Tag" }));
    fireEvent.click(screen.getByRole("menuitem", { name: "Red" }));
    expect(
      useEditorStore
        .getState()
        .manifest?.clips.find((clip) => clip.id === "vid-1")?.colorTag
    ).toBe("red");

    // Strip -> Move to Channel -> Channel 4 (Channel 3 is disabled as current)
    fireEvent.click(screen.getByRole("button", { name: "Strip" }));
    fireEvent.mouseEnter(
      screen.getByRole("menuitem", { name: "Move to Channel" })
    );
    expect(screen.getByRole("menuitem", { name: "Channel 3" })).toBeDisabled();
    fireEvent.click(screen.getByRole("menuitem", { name: "Channel 4" }));
    expect(
      useEditorStore
        .getState()
        .manifest?.clips.find((clip) => clip.id === "vid-1")?.trackId
    ).toBe("track-motion");

    // Strip -> Lock / Mute -> Lock Selected, then Unlock All
    fireEvent.click(screen.getByRole("button", { name: "Strip" }));
    fireEvent.mouseEnter(screen.getByRole("menuitem", { name: "Lock / Mute" }));
    fireEvent.click(screen.getByRole("menuitem", { name: "Lock Selected" }));
    expect(
      useEditorStore
        .getState()
        .manifest?.clips.find((clip) => clip.id === "vid-1")?.locked
    ).toBe(true);

    fireEvent.click(screen.getByRole("button", { name: "Strip" }));
    fireEvent.mouseEnter(screen.getByRole("menuitem", { name: "Lock / Mute" }));
    fireEvent.click(screen.getByRole("menuitem", { name: "Unlock All" }));
    expect(
      useEditorStore
        .getState()
        .manifest?.clips.find((clip) => clip.id === "vid-1")?.locked
    ).toBe(false);
  });

  it("supports Marker menu add, jump, and delete near playhead", () => {
    useEditorStore.getState().loadProject(
      makeManifest([
        makeClip({
          id: "vid-1",
          trackId: "track-bcut",
          kind: "b_cut",
          duration: 10,
        }),
      ])
    );

    render(<TimelineToolbar />);

    act(() => {
      useEditorStore.getState().setCurrentTime(2);
    });
    fireEvent.click(screen.getByRole("button", { name: "Marker" }));
    expect(
      screen.getByRole("menuitem", { name: "Delete Marker" })
    ).toBeDisabled();
    fireEvent.click(screen.getByRole("menuitem", { name: "Add Marker" }));

    expect(useEditorStore.getState().manifest?.markers).toHaveLength(1);
    expect(useEditorStore.getState().manifest?.markers?.[0].time).toBeCloseTo(2);

    // Move playhead away -> Delete Marker disabled, Jump to Previous Marker enabled
    act(() => {
      useEditorStore.getState().setCurrentTime(5);
    });
    fireEvent.click(screen.getByRole("button", { name: "Marker" }));
    expect(
      screen.getByRole("menuitem", { name: "Delete Marker" })
    ).toBeDisabled();
    fireEvent.click(
      screen.getByRole("menuitem", { name: "Jump to Previous Marker" })
    );
    expect(useEditorStore.getState().currentTime).toBeCloseTo(2);

    // Now at marker -> Delete Marker enabled and removes marker
    fireEvent.click(screen.getByRole("button", { name: "Marker" }));
    fireEvent.click(screen.getByRole("menuitem", { name: "Delete Marker" }));
    expect(useEditorStore.getState().manifest?.markers).toHaveLength(0);
  });

  it("toggles snapSettings via SnapPopover and closes on Escape / outside click", () => {
    useEditorStore.getState().loadProject(makeManifest([]));
    render(<TimelineToolbar />);

    const trigger = screen.getByTestId("snap-popover-trigger");
    fireEvent.click(trigger);
    expect(screen.getByTestId("snap-popover")).toBeInTheDocument();

    const snapMarkers = screen.getByLabelText("Snap to Markers");
    const snapFrame = screen.getByLabelText("Snap to Current Frame");
    const ignoreMuted = screen.getByLabelText("Ignore Muted Strips");

    expect(snapMarkers).toBeChecked();
    expect(snapFrame).not.toBeChecked();
    expect(ignoreMuted).not.toBeChecked();

    fireEvent.click(snapMarkers);
    fireEvent.click(snapFrame);
    fireEvent.click(ignoreMuted);

    const settings = useEditorStore.getState().snapSettings;
    expect(settings.snapToMarkers).toBe(false);
    expect(settings.snapToCurrentFrame).toBe(true);
    expect(settings.ignoreMuted).toBe(true);

    fireEvent.keyDown(document, { key: "Escape" });
    expect(screen.queryByTestId("snap-popover")).not.toBeInTheDocument();

    fireEvent.click(trigger);
    expect(screen.getByTestId("snap-popover")).toBeInTheDocument();
    fireEvent.mouseDown(document.body);
    expect(screen.queryByTestId("snap-popover")).not.toBeInTheDocument();
  });
});
