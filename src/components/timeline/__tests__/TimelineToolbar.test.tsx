import "@testing-library/jest-dom/vitest";
import {
  act,
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
} from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { openFileDialog } from "../../../lib/tauriBridge";
import { useEditorStore } from "../../../store/useEditorStore";
import {
  DEFAULT_CLIP_TRANSFORM,
  type Clip,
  type ProjectManifest,
  type TrackKind,
} from "../../../types/project";
import { TimelineToolbar } from "../TimelineToolbar";

vi.mock("../../../lib/tauriBridge", async (importOriginal) => {
  const actual =
    await importOriginal<typeof import("../../../lib/tauriBridge")>();
  return {
    ...actual,
    openFileDialog: vi.fn(),
  };
});

const mockedOpenFileDialog = vi.mocked(openFileDialog);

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

function clickMenu(menuLabel: string, itemName: string) {
  fireEvent.click(screen.getByRole("button", { name: menuLabel }));
  fireEvent.click(screen.getByRole("menuitem", { name: itemName }));
}

function clickSubmenu(menuLabel: string, submenuName: string, itemName: string) {
  fireEvent.click(screen.getByRole("button", { name: menuLabel }));
  fireEvent.mouseEnter(screen.getByRole("menuitem", { name: submenuName }));
  fireEvent.click(screen.getByRole("menuitem", { name: itemName }));
}

function selectedIds(): string[] {
  return [...useEditorStore.getState().selectedClipIds].sort();
}

function clipById(id: string): Clip | undefined {
  return useEditorStore.getState().manifest?.clips.find((clip) => clip.id === id);
}

describe("TimelineToolbar", () => {
  beforeEach(() => {
    useEditorStore.getState().reset();
    mockedOpenFileDialog.mockReset();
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

  it("exposes every modifier type, copies modifiers between selected clips, and removes the last modifier", () => {
    useEditorStore.getState().loadProject(
      makeManifest([
        makeClip({
          id: "vid-1",
          trackId: "track-bcut",
          kind: "b_cut",
          stripType: "movie",
          duration: 5,
        }),
        makeClip({
          id: "vid-2",
          trackId: "track-acut",
          kind: "a_cut",
          stripType: "movie",
          duration: 5,
        }),
        makeClip({
          id: "snd-1",
          trackId: "track-voice",
          kind: "voice",
          stripType: "sound",
          duration: 5,
        }),
      ])
    );
    render(<TimelineToolbar />);

    const visualModifierLabels = [
      "Add Bright/Contrast",
      "Add Blur",
      "Add Color Balance",
      "Add Curves",
      "Add Hue Correct",
      "Add White Balance",
      "Add Tone Map",
    ];

    act(() => {
      useEditorStore.getState().selectClip(["vid-1"]);
    });
    for (const label of visualModifierLabels) {
      clickSubmenu("Strip", "Modifiers", label);
    }
    expect(clipById("vid-1")?.modifiers?.map((mod) => mod.type)).toEqual([
      "brightness_contrast",
      "blur",
      "color_balance",
      "curves",
      "hue_correct",
      "white_balance",
      "tone_map",
    ]);

    act(() => {
      useEditorStore.getState().selectClip(["snd-1"]);
    });
    fireEvent.click(screen.getByRole("button", { name: "Strip" }));
    fireEvent.mouseEnter(screen.getByRole("menuitem", { name: "Modifiers" }));
    expect(screen.getByRole("menuitem", { name: "Add Blur" })).toBeDisabled();
    expect(
      screen.getByRole("menuitem", { name: "Add Sound Equalizer" })
    ).toBeEnabled();
    fireEvent.click(screen.getByRole("menuitem", { name: "Add Sound Equalizer" }));
    expect(clipById("snd-1")?.modifiers?.map((mod) => mod.type)).toEqual([
      "sound_eq",
    ]);

    act(() => {
      useEditorStore.getState().selectClip(["vid-1"]);
    });
    fireEvent.click(screen.getByRole("button", { name: "Strip" }));
    fireEvent.mouseEnter(screen.getByRole("menuitem", { name: "Modifiers" }));
    expect(
      screen.getByRole("menuitem", { name: "Copy Modifiers to Selected" })
    ).toBeDisabled();
    fireEvent.keyDown(document, { key: "Escape" });

    act(() => {
      useEditorStore.getState().selectClip(["vid-1", "vid-2"]);
      useEditorStore.getState().setActiveClipId("vid-1");
    });
    clickSubmenu("Strip", "Modifiers", "Copy Modifiers to Selected");
    expect(clipById("vid-2")?.modifiers?.map((mod) => mod.type)).toEqual([
      "brightness_contrast",
      "blur",
      "color_balance",
      "curves",
      "hue_correct",
      "white_balance",
      "tone_map",
    ]);

    act(() => {
      useEditorStore.getState().selectClip(["vid-1"]);
    });
    clickSubmenu("Strip", "Modifiers", "Remove Last Modifier");
    expect(clipById("vid-1")?.modifiers).toHaveLength(6);
    expect(clipById("vid-2")?.modifiers).toHaveLength(7);
  });

  it("ripple deletes selections and inserts/removes gaps at the playhead", () => {
    useEditorStore.getState().loadProject(
      makeManifest([
        makeClip({
          id: "a",
          trackId: "track-bcut",
          kind: "b_cut",
          stripType: "movie",
          timelineStart: 0,
          duration: 2,
        }),
        makeClip({
          id: "b",
          trackId: "track-bcut",
          kind: "b_cut",
          stripType: "movie",
          timelineStart: 2,
          duration: 2,
        }),
        makeClip({
          id: "c",
          trackId: "track-bcut",
          kind: "b_cut",
          stripType: "movie",
          timelineStart: 5,
          duration: 2,
        }),
        makeClip({
          id: "d",
          trackId: "track-acut",
          kind: "a_cut",
          stripType: "movie",
          timelineStart: 6,
          duration: 2,
        }),
      ])
    );
    render(<TimelineToolbar />);

    fireEvent.click(screen.getByRole("button", { name: "Strip" }));
    expect(screen.getByRole("menuitem", { name: "Ripple Delete" })).toBeDisabled();
    fireEvent.keyDown(document, { key: "Escape" });

    act(() => {
      useEditorStore.getState().setCurrentTime(3);
    });
    clickMenu("Strip", "Insert Gap at Playhead");
    expect(clipById("c")?.timelineStart).toBeCloseTo(6);
    expect(clipById("d")?.timelineStart).toBeCloseTo(7);

    act(() => {
      useEditorStore.getState().setCurrentTime(5);
    });
    clickMenu("Strip", "Remove Gap at Playhead");
    expect(clipById("c")?.timelineStart).toBeCloseTo(4);
    expect(clipById("d")?.timelineStart).toBeCloseTo(5);

    act(() => {
      useEditorStore.getState().selectClip(["b"]);
    });
    clickMenu("Strip", "Ripple Delete");
    expect(useEditorStore.getState().manifest?.clips.map((clip) => clip.id)).toEqual(
      ["a", "c", "d"]
    );
    expect(clipById("c")?.timelineStart).toBeCloseTo(2);
    expect(clipById("d")?.timelineStart).toBeCloseTo(5);
  });

  it("applies and clears fades on visual and sound strips", () => {
    useEditorStore.getState().loadProject(
      makeManifest([
        makeClip({
          id: "v",
          trackId: "track-bcut",
          kind: "b_cut",
          stripType: "movie",
          duration: 4,
        }),
        makeClip({
          id: "s",
          trackId: "track-voice",
          kind: "voice",
          stripType: "sound",
          duration: 4,
        }),
      ])
    );
    render(<TimelineToolbar />);

    act(() => {
      useEditorStore.getState().selectClip(["v"]);
    });
    clickSubmenu("Strip", "Fade", "Fade In");
    expect(clipById("v")?.fadeIn).toBeCloseTo(1);
    expect(clipById("v")?.keyframes?.opacity).toHaveLength(2);

    clickSubmenu("Strip", "Fade", "Fade Out");
    expect(clipById("v")?.fadeOut).toBeCloseTo(1);

    clickSubmenu("Strip", "Fade", "Clear Fade");
    expect(clipById("v")?.fadeIn).toBeUndefined();
    expect(clipById("v")?.fadeOut).toBeUndefined();
    expect(clipById("v")?.keyframes?.opacity).toBeUndefined();

    act(() => {
      useEditorStore.getState().setCurrentTime(2);
    });
    clickSubmenu("Strip", "Fade", "Fade from Playhead");
    expect(clipById("v")?.fadeOut).toBeCloseTo(2);

    clickSubmenu("Strip", "Fade", "Fade to Playhead");
    expect(clipById("v")?.fadeIn).toBeCloseTo(2);

    clickSubmenu("Strip", "Fade", "Fade In and Out");
    expect(clipById("v")?.fadeIn).toBeCloseTo(1);
    expect(clipById("v")?.fadeOut).toBeCloseTo(1);

    act(() => {
      useEditorStore.getState().selectClip(["s"]);
    });
    clickSubmenu("Strip", "Fade", "Fade In");
    expect(clipById("s")?.fadeIn).toBeCloseTo(1);
    expect(clipById("s")?.keyframes?.volume).toHaveLength(2);
  });

  it("swaps effect inputs for a selected effect strip", () => {
    useEditorStore.getState().loadProject(
      makeManifest([
        makeClip({
          id: "v1",
          trackId: "track-bcut",
          kind: "b_cut",
          stripType: "movie",
          timelineStart: 0,
          duration: 2,
        }),
        makeClip({
          id: "v2",
          trackId: "track-acut",
          kind: "a_cut",
          stripType: "movie",
          timelineStart: 0,
          duration: 2,
        }),
      ])
    );
    render(<TimelineToolbar />);

    let effectId = "";
    act(() => {
      useEditorStore.getState().selectClip(["v1", "v2"]);
      const effect = useEditorStore.getState().addEffectStrip("crossfade");
      effectId = effect?.id ?? "";
    });
    expect(effectId).not.toBe("");

    const before = clipById(effectId);
    const input1 = before?.effect?.input1;
    const input2 = before?.effect?.input2;
    expect(input1).toBeTruthy();
    expect(input2).toBeTruthy();
    expect(input1).not.toBe(input2);

    act(() => {
      useEditorStore.getState().selectClip(["v1"]);
    });
    fireEvent.click(screen.getByRole("button", { name: "Strip" }));
    expect(
      screen.getByRole("menuitem", { name: "Swap Effect Inputs" })
    ).toBeDisabled();
    fireEvent.keyDown(document, { key: "Escape" });

    act(() => {
      useEditorStore.getState().selectClip([effectId]);
    });
    clickMenu("Strip", "Swap Effect Inputs");
    const after = clipById(effectId);
    expect(after?.effect?.input1).toBe(input2);
    expect(after?.effect?.input2).toBe(input1);
  });

  it("makes, toggles edit mode for, and expands a meta strip", () => {
    useEditorStore.getState().loadProject(
      makeManifest([
        makeClip({
          id: "v1",
          trackId: "track-bcut",
          kind: "b_cut",
          stripType: "movie",
          timelineStart: 0,
          duration: 2,
        }),
        makeClip({
          id: "v2",
          trackId: "track-acut",
          kind: "a_cut",
          stripType: "movie",
          timelineStart: 1,
          duration: 2,
        }),
      ])
    );
    render(<TimelineToolbar />);

    act(() => {
      useEditorStore.getState().selectClip(["v1", "v2"]);
    });
    clickSubmenu("Strip", "Meta", "Make Meta Strip");
    const metaClips = useEditorStore.getState().manifest?.clips ?? [];
    expect(metaClips).toHaveLength(1);
    const meta = metaClips[0];
    expect(meta.stripType).toBe("meta");
    expect(meta.metaClips).toHaveLength(2);

    clickSubmenu("Strip", "Meta", "Toggle Meta Edit");
    expect(useEditorStore.getState().activeMetaClipId).toBe(meta.id);
    clickSubmenu("Strip", "Meta", "Toggle Meta Edit");
    expect(useEditorStore.getState().activeMetaClipId).toBeNull();

    clickSubmenu("Strip", "Meta", "Unmeta Strip");
    const expanded = useEditorStore.getState().manifest?.clips ?? [];
    expect(expanded).toHaveLength(2);
    expect(expanded.some((clip) => clip.stripType === "meta")).toBe(false);
    expect(useEditorStore.getState().activeMetaClipId).toBeNull();
    expect(useEditorStore.getState().selectedClipIds).toHaveLength(2);
  });

  it("connects and disconnects selected clips with manifest/selection guards", () => {
    useEditorStore.getState().loadProject(
      makeManifest([
        makeClip({
          id: "v1",
          trackId: "track-bcut",
          kind: "b_cut",
          stripType: "movie",
        }),
        makeClip({
          id: "v2",
          trackId: "track-acut",
          kind: "a_cut",
          stripType: "movie",
        }),
      ])
    );
    render(<TimelineToolbar />);

    act(() => {
      useEditorStore.getState().selectClip(["v1", "v2"]);
    });
    clickMenu("Strip", "Connect Selected Clips");
    const groupId = clipById("v1")?.connectedGroupId;
    expect(groupId).toBeTruthy();
    expect(clipById("v2")?.connectedGroupId).toBe(groupId);

    clickMenu("Strip", "Disconnect Selected Clips");
    expect(clipById("v1")?.connectedGroupId).toBeUndefined();
    expect(clipById("v2")?.connectedGroupId).toBeUndefined();

    act(() => {
      useEditorStore.getState().selectClip(["v1"]);
    });
    fireEvent.click(screen.getByRole("button", { name: "Strip" }));
    expect(
      screen.getByRole("menuitem", { name: "Connect Selected Clips" })
    ).toBeDisabled();
    expect(
      screen.getByRole("menuitem", { name: "Disconnect Selected Clips" })
    ).toBeDisabled();
  });

  it("jumps to strip edges and keyframes", () => {
    useEditorStore.getState().loadProject(
      makeManifest([
        makeClip({
          id: "a",
          trackId: "track-bcut",
          kind: "b_cut",
          stripType: "movie",
          timelineStart: 0,
          duration: 2,
        }),
        makeClip({
          id: "b",
          trackId: "track-bcut",
          kind: "b_cut",
          stripType: "movie",
          timelineStart: 5,
          duration: 2,
          keyframes: {
            opacity: [
              { id: "kf-1", time: 0.5, value: 0.2, easing: "linear" },
              { id: "kf-2", time: 1.5, value: 1, easing: "linear" },
            ],
          },
        }),
      ])
    );
    render(<TimelineToolbar />);

    clickMenu("Strip", "Jump to Next Strip Edge");
    expect(useEditorStore.getState().currentTime).toBeCloseTo(2);
    clickMenu("Strip", "Jump to Next Strip Edge");
    expect(useEditorStore.getState().currentTime).toBeCloseTo(5);
    clickMenu("Strip", "Jump to Previous Strip Edge");
    expect(useEditorStore.getState().currentTime).toBeCloseTo(2);

    act(() => {
      useEditorStore.getState().setCurrentTime(5.2);
    });
    clickMenu("Strip", "Jump to Next Keyframe");
    expect(useEditorStore.getState().currentTime).toBeCloseTo(5.5);
    clickMenu("Strip", "Jump to Next Keyframe");
    expect(useEditorStore.getState().currentTime).toBeCloseTo(6.5);
    clickMenu("Strip", "Jump to Previous Keyframe");
    expect(useEditorStore.getState().currentTime).toBeCloseTo(5.5);

    act(() => {
      useEditorStore.getState().selectClip(["a"]);
    });
    fireEvent.click(screen.getByRole("button", { name: "Strip" }));
    expect(
      screen.getByRole("menuitem", { name: "Jump to Next Keyframe" })
    ).toBeDisabled();
  });

  it("supports selection modes: invert, box tool, side of playhead, channel, and grouped criteria", () => {
    useEditorStore.getState().loadProject(
      makeManifest([
        makeClip({
          id: "e1",
          trackId: "track-motion",
          kind: "motion_gfx",
          stripType: "effect",
          effect: { type: "glow" },
          timelineStart: 0,
          duration: 1,
        }),
        makeClip({
          id: "v1",
          trackId: "track-bcut",
          kind: "b_cut",
          stripType: "movie",
          timelineStart: 1,
          duration: 2,
          colorTag: "red",
          connectedGroupId: "g1",
        }),
        makeClip({
          id: "v2",
          trackId: "track-bcut",
          kind: "b_cut",
          stripType: "movie",
          timelineStart: 4,
          duration: 2,
          colorTag: "blue",
        }),
        makeClip({
          id: "v3",
          trackId: "track-acut",
          kind: "a_cut",
          stripType: "movie",
          timelineStart: 2,
          duration: 4,
          colorTag: "red",
          connectedGroupId: "g1",
        }),
        makeClip({
          id: "e2",
          trackId: "track-motion",
          kind: "motion_gfx",
          stripType: "effect",
          effect: { type: "glow" },
          timelineStart: 7,
          duration: 1,
        }),
      ])
    );
    render(<TimelineToolbar />);

    clickMenu("Select", "Select All");
    expect(selectedIds()).toEqual(["e1", "e2", "v1", "v2", "v3"]);

    act(() => {
      useEditorStore.getState().selectClip(["v1"]);
    });
    clickMenu("Select", "Invert Selection");
    expect(selectedIds()).toEqual(["e1", "e2", "v2", "v3"]);

    clickMenu("Select", "Clear Selection");
    expect(selectedIds()).toEqual([]);

    clickMenu("Select", "Box Select Tool");
    expect(useEditorStore.getState().toolMode).toBe("box_select");

    act(() => {
      useEditorStore.getState().setCurrentTime(3.5);
    });
    clickSubmenu("Select", "Select Side of Playhead", "Before Playhead");
    expect(selectedIds()).toEqual(["e1", "v1", "v3"]);
    clickSubmenu("Select", "Select Side of Playhead", "After Playhead");
    expect(selectedIds()).toEqual(["e2", "v2", "v3"]);
    clickSubmenu("Select", "Select Side of Playhead", "At Playhead");
    expect(selectedIds()).toEqual(["v3"]);

    clickSubmenu("Select", "Select Channel", "Channel 3");
    expect(selectedIds()).toEqual(["v1", "v2"]);

    act(() => {
      useEditorStore.getState().selectClip(["v1"]);
    });
    clickSubmenu("Select", "Select Grouped", "Type");
    expect(selectedIds()).toEqual(["v1", "v2", "v3"]);

    act(() => {
      useEditorStore.getState().selectClip(["v1"]);
    });
    clickSubmenu("Select", "Select Grouped", "Color Tag");
    expect(selectedIds()).toEqual(["v1", "v3"]);

    act(() => {
      useEditorStore.getState().selectClip(["v1"]);
    });
    clickSubmenu("Select", "Select Grouped", "Channel");
    expect(selectedIds()).toEqual(["v1", "v2"]);

    act(() => {
      useEditorStore.getState().selectClip(["v1"]);
    });
    clickSubmenu("Select", "Select Grouped", "Connected");
    expect(selectedIds()).toEqual(["v1", "v3"]);

    act(() => {
      useEditorStore.getState().selectClip(["e1"]);
    });
    clickSubmenu("Select", "Select Grouped", "Effect");
    expect(selectedIds()).toEqual(["e1", "e2"]);

    act(() => {
      useEditorStore.getState().selectClip(["v1"]);
    });
    clickSubmenu("Select", "Select Grouped", "Overlap");
    expect(selectedIds()).toEqual(["v1", "v3"]);
  });

  it("toggles VSE view/playback preferences and exposes undo/redo", () => {
    useEditorStore.getState().loadProject(makeManifest([]));
    render(<TimelineToolbar />);

    fireEvent.click(screen.getByRole("button", { name: "View" }));
    expect(screen.getByRole("menuitem", { name: "Undo" })).toBeDisabled();
    expect(screen.getByRole("menuitem", { name: "Redo" })).toBeDisabled();
    fireEvent.keyDown(document, { key: "Escape" });

    clickMenu("View", "Show Gizmos");
    expect(useEditorStore.getState().showGizmos).toBe(false);

    clickMenu("View", "Playback Reverse");
    expect(useEditorStore.getState().playbackReverse).toBe(true);
    clickMenu("View", "Loop Playback");
    expect(useEditorStore.getState().loop).toBe(true);
    clickMenu("View", "Audio Scrubbing");
    expect(useEditorStore.getState().audioScrubbing).toBe(false);
    clickMenu("View", "Follow Playhead");
    expect(useEditorStore.getState().followPlayhead).toBe(true);
    clickMenu("View", "Auto Keying");
    expect(useEditorStore.getState().autoKeying).toBe(true);

    clickSubmenu("View", "Sequencer Overlays", "Show Grid");
    expect(useEditorStore.getState().sequencerOverlays.showGrid).toBe(false);
    clickSubmenu("View", "Sequencer Overlays", "Show Waveforms");
    expect(useEditorStore.getState().sequencerOverlays.showWaveforms).toBe("off");
    clickSubmenu("View", "Sequencer Overlays", "Show Strip Names");
    expect(useEditorStore.getState().sequencerOverlays.showStripName).toBe(false);
    clickSubmenu("View", "Preview Overlays", "Safe Areas");
    expect(useEditorStore.getState().previewOverlays.safeAreas).toBe(true);
    clickSubmenu("View", "Preview Overlays", "Show Overlays");
    expect(useEditorStore.getState().previewOverlays.enabled).toBe(false);
    clickSubmenu("View", "Playback Sync", "Drop Frames");
    expect(useEditorStore.getState().playbackSync).toBe("drop_frames");
    clickSubmenu("View", "Preview Display", "Vectorscope");
    expect(useEditorStore.getState().previewDisplayMode).toBe("vectorscope");

    act(() => {
      useEditorStore.getState().addColorStrip();
    });
    expect(useEditorStore.getState().manifest?.clips).toHaveLength(1);
    clickMenu("View", "Undo");
    expect(useEditorStore.getState().manifest?.clips).toHaveLength(0);
    clickMenu("View", "Redo");
    expect(useEditorStore.getState().manifest?.clips).toHaveLength(1);
  });

  it("imports each picked media file exactly once via the Add menu", async () => {
    useEditorStore.getState().loadProject(makeManifest([]));
    render(<TimelineToolbar />);

    mockedOpenFileDialog.mockResolvedValueOnce("/tmp/first.mp4");
    clickMenu("Add", "Movie");
    await waitFor(() => {
      expect(useEditorStore.getState().manifest?.clips).toHaveLength(1);
    });
    expect(useEditorStore.getState().manifest?.clips[0]?.name).toBe("first.mp4");
    expect(useEditorStore.getState().manifest?.clips[0]?.stripType).toBe("movie");

    mockedOpenFileDialog.mockResolvedValueOnce([
      "/tmp/second.mp4",
      "/tmp/second.mp4",
    ]);
    clickMenu("Add", "Movie");
    await waitFor(() => {
      expect(useEditorStore.getState().manifest?.clips).toHaveLength(2);
    });
    const secondMatches = useEditorStore
      .getState()
      .manifest?.clips.filter((clip) => clip.name === "second.mp4");
    expect(secondMatches).toHaveLength(1);
    expect(mockedOpenFileDialog).toHaveBeenCalledTimes(2);
  });
});
