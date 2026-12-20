import "@testing-library/jest-dom/vitest";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  act,
  cleanup,
  fireEvent,
  render,
  screen,
  within,
} from "@testing-library/react";
import type { ProjectManifest } from "../../../types/project";
import { useEditorStore } from "../../../store/useEditorStore";
import { RightStudioPanel } from "../RightStudioPanel";

const NOW = "2026-01-01T00:00:00.000Z";

function createManifest(): ProjectManifest {
  return {
    version: "1.0.0",
    id: "proj-rail",
    name: "Rail Test",
    rootDir: "/tmp/rail",
    width: 1920,
    height: 1080,
    fps: 30,
    tracks: [
      {
        id: "t1",
        kind: "channel",
        name: "Channel 1",
        muted: false,
        hidden: false,
        locked: false,
        order: 0,
        channel: 1,
      },
    ],
    clips: [
      {
        id: "clip-movie",
        trackId: "t1",
        kind: "channel",
        stripType: "movie",
        name: "Demo Video",
        timelineStart: 0,
        duration: 4,
        sourceIn: 0,
        sourcePath: "/tmp/demo.mp4",
        transform: { x: 0, y: 0, scale: 1, rotation: 0, opacity: 1 },
        volume: 1,
      },
      {
        id: "clip-sound",
        trackId: "t1",
        kind: "voice",
        stripType: "sound",
        name: "Voiceover",
        timelineStart: 0,
        duration: 4,
        sourceIn: 0,
        sourcePath: "/tmp/vo.wav",
        transform: { x: 0, y: 0, scale: 1, rotation: 0, opacity: 1 },
        volume: 1,
      },
    ],
    templates: [],
    createdAt: NOW,
    updatedAt: NOW,
  };
}

beforeEach(() => {
  useEditorStore.getState().reset();
});

afterEach(() => {
  cleanup();
});

describe("RightStudioPanel category rail", () => {
  it("renders the original four categories plus Blender VSE categories", () => {
    useEditorStore.getState().loadProject(createManifest());
    useEditorStore.getState().selectClip("clip-movie");
    render(<RightStudioPanel />);

    const rail = within(
      screen.getByRole("toolbar", { name: "Property categories" })
    );

    // Original four preserved
    expect(rail.getByRole("button", { name: "Transform" })).toBeInTheDocument();
    expect(rail.getByRole("button", { name: "Timing" })).toBeInTheDocument();
    expect(rail.getByRole("button", { name: "Template" })).toBeInTheDocument();
    expect(rail.getByRole("button", { name: "Audio" })).toBeInTheDocument();

    // New VSE categories
    expect(
      rail.getByRole("button", { name: "Compositing" })
    ).toBeInTheDocument();
    expect(
      rail.getByRole("button", { name: "Effect Strip" })
    ).toBeInTheDocument();
    expect(rail.getByRole("button", { name: "Text" })).toBeInTheDocument();
    expect(rail.getByRole("button", { name: "Color" })).toBeInTheDocument();
    expect(rail.getByRole("button", { name: "Video" })).toBeInTheDocument();
    expect(rail.getByRole("button", { name: "Modifiers" })).toBeInTheDocument();
  });

  it("scrolls to visible sections and gracefully no-ops when a category section is hidden", () => {
    const scrollSpy = vi.fn();
    Element.prototype.scrollIntoView = scrollSpy;

    useEditorStore.getState().loadProject(createManifest());
    useEditorStore.getState().selectClip("clip-movie");
    render(<RightStudioPanel />);

    const rail = within(
      screen.getByRole("toolbar", { name: "Property categories" })
    );

    // Compositing is visible for a movie clip -> scrolls into view
    scrollSpy.mockClear();
    fireEvent.click(rail.getByRole("button", { name: "Compositing" }));
    expect(scrollSpy).toHaveBeenCalled();

    // Text is hidden for a movie clip -> clicking Text should not throw or scroll
    scrollSpy.mockClear();
    fireEvent.click(rail.getByRole("button", { name: "Text" }));
    expect(scrollSpy).not.toHaveBeenCalled();

    // Switch to sound clip -> Transform is hidden, Audio is visible
    act(() => {
      useEditorStore.getState().selectClip("clip-sound");
    });
    scrollSpy.mockClear();
    fireEvent.click(rail.getByRole("button", { name: "Transform" }));
    expect(scrollSpy).not.toHaveBeenCalled();

    fireEvent.click(rail.getByRole("button", { name: "Audio" }));
    expect(scrollSpy).toHaveBeenCalled();
  });

  it("dims inapplicable categories contextually and renders a divider between core and strip-type groups", () => {
    useEditorStore.getState().loadProject(createManifest());
    useEditorStore.getState().selectClip("clip-movie");
    render(<RightStudioPanel />);

    const rail = within(
      screen.getByRole("toolbar", { name: "Property categories" })
    );
    expect(
      rail.getByTestId("property-categories-divider")
    ).toBeInTheDocument();

    // Movie clip: Transform/Compositing/Video/Audio applicable; Text/Effect Strip dimmed
    expect(rail.getByRole("button", { name: "Transform" })).toHaveAttribute(
      "data-applicable",
      "true"
    );
    expect(rail.getByRole("button", { name: "Video" })).toHaveAttribute(
      "data-applicable",
      "true"
    );
    expect(rail.getByRole("button", { name: "Text" })).toHaveAttribute(
      "data-applicable",
      "false"
    );
    expect(rail.getByRole("button", { name: "Text" })).toHaveClass("opacity-40");

    // Sound clip: Timing/Audio applicable; Compositing/Video dimmed
    act(() => {
      useEditorStore.getState().selectClip("clip-sound");
    });
    expect(rail.getByRole("button", { name: "Audio" })).toHaveAttribute(
      "data-applicable",
      "true"
    );
    expect(rail.getByRole("button", { name: "Compositing" })).toHaveAttribute(
      "data-applicable",
      "false"
    );
    expect(rail.getByRole("button", { name: "Compositing" })).toHaveClass(
      "opacity-40"
    );
  });
});
