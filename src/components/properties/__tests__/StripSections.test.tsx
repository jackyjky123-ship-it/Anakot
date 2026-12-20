import "@testing-library/jest-dom/vitest";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import type { Clip, ProjectManifest } from "../../../types/project";
import { useEditorStore } from "../../../store/useEditorStore";
import { PropertiesInspector } from "../PropertiesInspector";

const NOW = "2026-01-01T00:00:00.000Z";

function makeBaseManifest(clips: Clip[] = []): ProjectManifest {
  return {
    version: "1.0.0",
    id: "proj-vse",
    name: "VSE Project",
    rootDir: "/tmp/vse-project",
    width: 1920,
    height: 1080,
    fps: 30,
    tracks: [
      {
        id: "track-ch1",
        kind: "channel",
        name: "Channel 1",
        muted: false,
        hidden: false,
        locked: false,
        order: 2,
        channel: 1,
      },
      {
        id: "track-ch2",
        kind: "channel",
        name: "Channel 2",
        muted: false,
        hidden: false,
        locked: false,
        order: 1,
        channel: 2,
      },
      {
        id: "track-ch3",
        kind: "channel",
        name: "Channel 3",
        muted: false,
        hidden: false,
        locked: false,
        order: 0,
        channel: 3,
      },
    ],
    clips,
    templates: [],
    markers: [
      { id: "m1", name: "Intro", time: 1.0 },
      { id: "m2", name: "Beat", time: 4.0 },
    ],
    createdAt: NOW,
    updatedAt: NOW,
  };
}

function getClip(id: string): Clip {
  const found = useEditorStore
    .getState()
    .manifest?.clips.find((candidate) => candidate.id === id);
  if (!found) throw new Error(`Clip "${id}" not found`);
  return found;
}

beforeEach(() => {
  useEditorStore.getState().reset();
});

afterEach(() => {
  cleanup();
});

describe("Blender VSE Strip Properties (Task 07)", () => {
  it("shows collapsible Scene / Output summary in empty state when manifest is loaded", () => {
    useEditorStore.getState().loadProject(makeBaseManifest());
    render(<PropertiesInspector />);
    expect(screen.getByText(/no clip selected/i)).toBeInTheDocument();
    const summary = screen.getByTestId("sequencer-summary");
    expect(summary).toHaveTextContent("Scene / Output");
    expect(summary).toHaveTextContent("1920×1080 px");
    expect(summary).toHaveTextContent("30 fps");
    expect(summary).toHaveTextContent("3");
    expect(summary).toHaveTextContent("0");
    expect(summary).toHaveTextContent("2");

    // Collapsible Scene / Output section toggles cleanly
    const toggle = screen.getByRole("button", { name: "Scene / Output" });
    expect(toggle).toHaveAttribute("aria-expanded", "true");
    fireEvent.click(toggle);
    expect(toggle).toHaveAttribute("aria-expanded", "false");
  });

  it("supports header card inline rename, color tag, mute toggle, and lock toggle", () => {
    const movie: Clip = {
      id: "clip-movie",
      trackId: "track-ch1",
      kind: "channel",
      stripType: "movie",
      name: "B-Roll.mp4",
      timelineStart: 1,
      duration: 5,
      sourceIn: 0.5,
      sourceDuration: 12,
      sourcePath: "/media/broll.mp4",
      transform: { x: 0, y: 0, scale: 1, rotation: 0, opacity: 1 },
      volume: 1,
    };
    useEditorStore.getState().loadProject(makeBaseManifest([movie]));
    useEditorStore.getState().selectClip("clip-movie");
    render(<PropertiesInspector />);

    // Inline rename
    fireEvent.click(screen.getByRole("button", { name: "B-Roll.mp4" }));
    const nameInput = screen.getByLabelText("Strip name");
    fireEvent.change(nameInput, { target: { value: "Hero Shot" } });
    fireEvent.keyDown(nameInput, { key: "Enter" });
    expect(getClip("clip-movie").name).toBe("Hero Shot");

    // Color tag picker
    fireEvent.click(screen.getByRole("button", { name: "Color tag blue" }));
    expect(getClip("clip-movie").colorTag).toBe("blue");

    // Header mute toggle
    fireEvent.click(screen.getByRole("button", { name: "Toggle strip mute" }));
    expect(getClip("clip-movie").muted).toBe(true);

    // Header lock toggle disables controls and allows unlocking
    fireEvent.click(screen.getByRole("button", { name: "Lock strip" }));
    expect(getClip("clip-movie").locked).toBe(true);
    expect(screen.getByTestId("strip-locked-note")).toBeInTheDocument();
    expect(screen.getByLabelText("Left Handle")).toBeDisabled();
    expect(screen.getByLabelText("Blend")).toBeDisabled();
    expect(screen.getByLabelText("Saturation")).toBeDisabled();

    // Unlock restores editing
    fireEvent.click(screen.getByRole("button", { name: "Unlock strip" }));
    expect(getClip("clip-movie").locked).toBe(false);
    expect(screen.getByLabelText("Left Handle")).toBeEnabled();
  });

  it("renders Time, Video, Transform extras, and Compositing for a movie strip", () => {
    const movie: Clip = {
      id: "clip-movie",
      trackId: "track-ch1",
      kind: "channel",
      stripType: "movie",
      name: "Main Clip",
      timelineStart: 2,
      duration: 4,
      sourceIn: 1,
      sourceDuration: 10,
      sourcePath: "/assets/main.mp4",
      transform: { x: 0, y: 0, scale: 1, rotation: 0, opacity: 1 },
      volume: 1,
    };
    useEditorStore.getState().loadProject(makeBaseManifest([movie]));
    useEditorStore.getState().selectClip("clip-movie");
    useEditorStore.getState().setCurrentTime(3.5);
    render(<PropertiesInspector />);

    // Time section: derived read-only readouts
    expect(screen.getByTestId("time-right-handle")).toHaveTextContent("6.00s");
    expect(screen.getByTestId("time-content-duration")).toHaveTextContent("10.00s");
    expect(screen.getByTestId("time-content-end")).toHaveTextContent("5.00s");
    expect(screen.getByTestId("time-playhead-offset")).toHaveTextContent("+1.50s");

    // Channel select sorted ascending and calls moveClipToChannel
    const channelSelect = screen.getByLabelText("Channel") as HTMLSelectElement;
    expect(Array.from(channelSelect.options).map((o) => o.text)).toEqual([
      "Channel 1 — Channel 1",
      "Channel 2 — Channel 2",
      "Channel 3 — Channel 3",
    ]);
    fireEvent.change(channelSelect, { target: { value: "2" } });
    expect(getClip("clip-movie").trackId).toBe("track-ch2");

    // Edit timelineStart & sourceIn
    fireEvent.change(screen.getByLabelText("Left Handle"), {
      target: { value: "4.0" },
    });
    expect(getClip("clip-movie").timelineStart).toBe(4);
    fireEvent.change(screen.getByLabelText("Content Start"), {
      target: { value: "2.25" },
    });
    expect(getClip("clip-movie").sourceIn).toBe(2.25);

    // Video / Source section
    expect(screen.getByTestId("video-source-path")).toHaveTextContent(
      "/assets/main.mp4"
    );

    // Transform: Filter, Mirror X/Y, Crop
    fireEvent.change(screen.getByLabelText("Filter"), {
      target: { value: "nearest" },
    });
    expect(getClip("clip-movie").filter).toBe("nearest");

    fireEvent.click(screen.getByRole("button", { name: "Mirror X" }));
    fireEvent.click(screen.getByRole("button", { name: "Mirror Y" }));
    expect(getClip("clip-movie").flipX).toBe(true);
    expect(getClip("clip-movie").flipY).toBe(true);

    fireEvent.change(screen.getByLabelText("Crop Left"), {
      target: { value: "0.15" },
    });
    fireEvent.change(screen.getByLabelText("Crop Bottom"), {
      target: { value: "0.2" },
    });
    expect(getClip("clip-movie").crop).toEqual({
      left: 0.15,
      right: 0,
      top: 0,
      bottom: 0.2,
    });

    // Compositing: Blend & Opacity (with keyframe diamond)
    fireEvent.change(screen.getByLabelText("Blend"), {
      target: { value: "screen" },
    });
    expect(getClip("clip-movie").blendMode).toBe("screen");

    fireEvent.change(screen.getByLabelText("Opacity"), {
      target: { value: "0.6" },
    });
    expect(getClip("clip-movie").transform.opacity).toBeCloseTo(0.6);
    expect(screen.getByTestId("keyframe-toggle-opacity")).toBeInTheDocument();

    // Color: Saturation & Multiply (no Fill Color on movie strip)
    expect(screen.queryByLabelText("Fill Color")).not.toBeInTheDocument();
    fireEvent.change(screen.getByLabelText("Saturation"), {
      target: { value: "1.4" },
    });
    fireEvent.change(screen.getByLabelText("Multiply"), {
      target: { value: "0.8" },
    });
    expect(getClip("clip-movie").saturation).toBeCloseTo(1.4);
    expect(getClip("clip-movie").multiply).toBeCloseTo(0.8);
  });

  it("renders Effect Strip fields per type and resolves lower-channel input names", () => {
    const clipA: Clip = {
      id: "clip-a",
      trackId: "track-ch1",
      kind: "channel",
      stripType: "movie",
      name: "Clip Alpha",
      timelineStart: 0,
      duration: 5,
      sourceIn: 0,
      transform: { x: 0, y: 0, scale: 1, rotation: 0, opacity: 1 },
      volume: 1,
    };
    const clipB: Clip = {
      id: "clip-b",
      trackId: "track-ch2",
      kind: "channel",
      stripType: "movie",
      name: "Clip Beta",
      timelineStart: 2,
      duration: 5,
      sourceIn: 0,
      transform: { x: 0, y: 0, scale: 1, rotation: 0, opacity: 1 },
      volume: 1,
    };
    const wipe: Clip = {
      id: "fx-wipe",
      trackId: "track-ch3",
      kind: "channel",
      stripType: "effect",
      name: "Wipe",
      timelineStart: 2,
      duration: 2,
      sourceIn: 0,
      effect: {
        type: "wipe",
        transition: "single",
        angle: 0,
        input1: "clip-a",
        input2: "clip-b",
      },
      transform: { x: 0, y: 0, scale: 1, rotation: 0, opacity: 1 },
      volume: 1,
    };
    const glow: Clip = {
      id: "fx-glow",
      trackId: "track-ch3",
      kind: "channel",
      stripType: "effect",
      name: "Glow",
      timelineStart: 0,
      duration: 2,
      sourceIn: 0,
      effect: { type: "glow", power: 1.5, blur: 8, input1: "clip-a" },
      transform: { x: 0, y: 0, scale: 1, rotation: 0, opacity: 1 },
      volume: 1,
    };
    const speed: Clip = {
      id: "fx-speed",
      trackId: "track-ch3",
      kind: "channel",
      stripType: "effect",
      name: "Speed",
      timelineStart: 4,
      duration: 2,
      sourceIn: 0,
      effect: { type: "speed", speed: 2, input1: "clip-b" },
      transform: { x: 0, y: 0, scale: 1, rotation: 0, opacity: 1 },
      volume: 1,
    };
    const colorMix: Clip = {
      id: "fx-mix",
      trackId: "track-ch3",
      kind: "channel",
      stripType: "effect",
      name: "Color Mix",
      timelineStart: 2,
      duration: 2,
      sourceIn: 0,
      effect: {
        type: "color_mix",
        power: 0.5,
        input1: "clip-a",
        input2: "clip-b",
      },
      transform: { x: 0, y: 0, scale: 1, rotation: 0, opacity: 1 },
      volume: 1,
    };

    useEditorStore
      .getState()
      .loadProject(makeBaseManifest([clipA, clipB, wipe, glow, speed, colorMix]));

    // Wipe effect
    useEditorStore.getState().selectClip("fx-wipe");
    const { rerender } = render(<PropertiesInspector />);
    expect(screen.getByTestId("effect-type-label")).toHaveTextContent("Wipe");
    expect(screen.getByTestId("effect-input-1")).toHaveTextContent("Clip Alpha");
    expect(screen.getByTestId("effect-input-2")).toHaveTextContent("Clip Beta");

    fireEvent.change(screen.getByLabelText("Transition"), {
      target: { value: "iris" },
    });
    fireEvent.change(screen.getByLabelText("Angle"), {
      target: { value: "45" },
    });
    expect(getClip("fx-wipe").effect?.transition).toBe("iris");
    expect(getClip("fx-wipe").effect?.angle).toBe(45);

    // Glow effect (single input)
    act(() => {
      useEditorStore.getState().selectClip("fx-glow");
    });
    rerender(<PropertiesInspector />);
    expect(screen.getByTestId("effect-type-label")).toHaveTextContent("Glow");
    expect(screen.getByTestId("effect-input-1")).toHaveTextContent("Clip Alpha");
    expect(screen.queryByTestId("effect-input-2")).not.toBeInTheDocument();
    fireEvent.change(screen.getByLabelText("Power"), {
      target: { value: "2.5" },
    });
    fireEvent.change(screen.getByLabelText("Blur Radius"), {
      target: { value: "16" },
    });
    expect(getClip("fx-glow").effect?.power).toBeCloseTo(2.5);
    expect(getClip("fx-glow").effect?.blur).toBeCloseTo(16);

    // Speed effect
    act(() => {
      useEditorStore.getState().selectClip("fx-speed");
    });
    rerender(<PropertiesInspector />);
    fireEvent.change(screen.getByLabelText("Speed"), {
      target: { value: "3.5" },
    });
    expect(getClip("fx-speed").effect?.speed).toBeCloseTo(3.5);

    // Color Mix effect (reuses power as Factor)
    act(() => {
      useEditorStore.getState().selectClip("fx-mix");
    });
    rerender(<PropertiesInspector />);
    fireEvent.change(screen.getByLabelText("Factor"), {
      target: { value: "0.75" },
    });
    expect(getClip("fx-mix").effect?.power).toBeCloseTo(0.75);
  });

  it("renders Text section and updates content, style, alignment, outline, and shadow", () => {
    const textClip: Clip = {
      id: "clip-text",
      trackId: "track-ch2",
      kind: "channel",
      stripType: "text",
      name: "Title",
      timelineStart: 0,
      duration: 3,
      sourceIn: 0,
      text: {
        text: "Hello",
        size: 54,
        color: "#FFFFFF",
        align: "left",
        valign: "top",
      },
      transform: { x: 0, y: 0, scale: 1, rotation: 0, opacity: 1 },
      volume: 1,
    };
    useEditorStore.getState().loadProject(makeBaseManifest([textClip]));
    useEditorStore.getState().selectClip("clip-text");
    render(<PropertiesInspector />);

    fireEvent.change(screen.getByLabelText("Text content"), {
      target: { value: "CutCode VSE" },
    });
    fireEvent.change(screen.getByLabelText("Size"), {
      target: { value: "72" },
    });
    fireEvent.change(screen.getByLabelText("Text Color"), {
      target: { value: "#38bdf8" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Align center" }));
    fireEvent.click(
      screen.getByRole("button", { name: "Vertical align middle" })
    );
    fireEvent.change(screen.getByLabelText("Wrap Width"), {
      target: { value: "1200" },
    });
    fireEvent.change(screen.getByLabelText("Outline Width"), {
      target: { value: "3" },
    });
    fireEvent.change(screen.getByLabelText("Outline Color"), {
      target: { value: "#112233" },
    });
    fireEvent.change(screen.getByLabelText("Shadow X"), {
      target: { value: "4" },
    });
    fireEvent.change(screen.getByLabelText("Shadow Y"), {
      target: { value: "6" },
    });
    fireEvent.change(screen.getByLabelText("Shadow Blur"), {
      target: { value: "8" },
    });
    fireEvent.change(screen.getByLabelText("Shadow Color"), {
      target: { value: "#222222" },
    });

    expect(getClip("clip-text").text).toEqual({
      text: "CutCode VSE",
      size: 72,
      color: "#38bdf8",
      align: "center",
      valign: "middle",
      wrapWidth: 1200,
      outline: { width: 3, color: "#112233" },
      shadow: { dx: 4, dy: 6, blur: 8, color: "#222222" },
    });
  });

  it("renders Fill Color picker for color strips and manages modifiers via MenuDropdown", () => {
    const colorClip: Clip = {
      id: "clip-color",
      trackId: "track-ch1",
      kind: "channel",
      stripType: "color",
      name: "Backdrop",
      timelineStart: 0,
      duration: 4,
      sourceIn: 0,
      color: "#38BDF8",
      transform: { x: 0, y: 0, scale: 1, rotation: 0, opacity: 1 },
      volume: 1,
    };
    useEditorStore.getState().loadProject(makeBaseManifest([colorClip]));
    useEditorStore.getState().selectClip("clip-color");
    render(<PropertiesInspector />);

    // Color strip has Fill Color, no Video or Audio section
    fireEvent.change(screen.getByLabelText("Fill Color"), {
      target: { value: "#f59e0b" },
    });
    expect(getClip("clip-color").color).toBe("#f59e0b");
    expect(screen.queryByTestId("video-source-path")).not.toBeInTheDocument();
    expect(screen.queryByLabelText("Volume")).not.toBeInTheDocument();

    // Add Bright/Contrast modifier through MenuDropdown
    fireEvent.click(screen.getByRole("button", { name: "Add Modifier" }));
    fireEvent.click(screen.getByRole("menuitem", { name: "Bright/Contrast" }));
    expect(getClip("clip-color").modifiers).toHaveLength(1);

    fireEvent.change(screen.getByLabelText("Brightness"), {
      target: { value: "0.25" },
    });
    fireEvent.change(screen.getByLabelText("Contrast"), {
      target: { value: "30" },
    });
    expect(getClip("clip-color").modifiers?.[0]).toMatchObject({
      type: "brightness_contrast",
      enabled: true,
      brightness: 0.25,
      contrast: 30,
    });

    // Toggle modifier disabled
    fireEvent.click(screen.getByLabelText("Enable Bright/Contrast"));
    expect(getClip("clip-color").modifiers?.[0].enabled).toBe(false);
    expect(screen.getByLabelText("Brightness")).toBeDisabled();

    // Add Blur modifier and edit radius
    fireEvent.click(screen.getByRole("button", { name: "Add Modifier" }));
    fireEvent.click(screen.getByRole("menuitem", { name: "Blur" }));
    expect(getClip("clip-color").modifiers).toHaveLength(2);

    fireEvent.change(screen.getByLabelText("Radius"), {
      target: { value: "12" },
    });
    expect(getClip("clip-color").modifiers?.[1]).toMatchObject({
      type: "blur",
      enabled: true,
      blur: 12,
    });

    // Remove Bright/Contrast modifier
    fireEvent.click(
      screen.getByRole("button", { name: "Remove Bright/Contrast modifier" })
    );
    expect(getClip("clip-color").modifiers).toHaveLength(1);
    expect(getClip("clip-color").modifiers?.[0].type).toBe("blur");
  });

  it("disables controls when the owning track is locked and supports focusRequest", () => {
    const manifest = makeBaseManifest([
      {
        id: "clip-locked-track",
        trackId: "track-ch1",
        kind: "channel",
        stripType: "movie",
        name: "Locked Channel Clip",
        timelineStart: 0,
        duration: 3,
        sourceIn: 0,
        transform: { x: 10, y: 0, scale: 1, rotation: 0, opacity: 1 },
        volume: 1,
      },
      {
        id: "clip-free",
        trackId: "track-ch2",
        kind: "channel",
        stripType: "movie",
        name: "Editable Clip",
        timelineStart: 0,
        duration: 3,
        sourceIn: 0,
        transform: { x: 25, y: 0, scale: 1, rotation: 0, opacity: 1 },
        volume: 1,
      },
    ]);
    manifest.tracks[0].locked = true;
    useEditorStore.getState().loadProject(manifest);
    useEditorStore.getState().selectClip("clip-locked-track");

    const { rerender } = render(<PropertiesInspector focusRequest={null} />);
    expect(screen.getByTestId("strip-locked-note")).toHaveTextContent(
      /channel locked/i
    );
    expect(screen.getByLabelText("X")).toBeDisabled();
    expect(screen.getByLabelText("Left Handle")).toBeDisabled();

    // Switch to unlocked clip, collapse Transform, and trigger focusRequest
    act(() => {
      useEditorStore.getState().selectClip("clip-free");
    });
    rerender(<PropertiesInspector focusRequest={null} />);

    fireEvent.click(screen.getByRole("button", { name: "Transform" }));
    expect(screen.queryByLabelText("X")).not.toBeInTheDocument();

    rerender(
      <PropertiesInspector focusRequest={{ field: "rotation", nonce: 1 }} />
    );
    const rotationInput = screen.getByLabelText("Rotation");
    expect(rotationInput).toHaveFocus();
  });

  it("orders strip sections to match Blender properties_strip.py and groups Position & Crop", () => {
    const movie: Clip = {
      id: "clip-order",
      trackId: "track-ch1",
      kind: "channel",
      stripType: "movie",
      name: "Order Check",
      timelineStart: 0,
      duration: 4,
      sourceIn: 0,
      sourcePath: "/assets/order.mp4",
      transform: { x: 0, y: 0, scale: 1, rotation: 0, opacity: 1 },
      volume: 1,
    };
    useEditorStore.getState().loadProject(makeBaseManifest([movie]));
    useEditorStore.getState().selectClip("clip-order");
    const { container } = render(<PropertiesInspector />);

    const sections = Array.from(
      container.querySelectorAll<HTMLElement>("section[data-section]")
    ).map((el) => el.getAttribute("data-section"));

    expect(sections).toEqual([
      "Compositing",
      "Transform",
      "Color",
      "Time",
      "Video",
      "Modifiers",
      "Audio",
    ]);
    expect(screen.getByTestId("transform-position-group")).toBeInTheDocument();
    expect(screen.getByTestId("transform-crop-group")).toBeInTheDocument();
  });
});
