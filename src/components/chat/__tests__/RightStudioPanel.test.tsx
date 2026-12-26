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

  it("renders only the selected category's section and switches panels per icon", () => {
    useEditorStore.getState().loadProject(createManifest());
    useEditorStore.getState().selectClip("clip-movie");
    const { container } = render(<RightStudioPanel />);

    const rail = within(
      screen.getByRole("toolbar", { name: "Property categories" })
    );
    const sections = () =>
      Array.from(container.querySelectorAll("[data-section]")).map((node) =>
        node.getAttribute("data-section")
      );

    // Transform is the default tab, so only its section renders.
    expect(sections()).toEqual(["Transform"]);
    expect(rail.getByRole("button", { name: "Transform" })).toHaveAttribute(
      "aria-pressed",
      "true"
    );

    fireEvent.click(rail.getByRole("button", { name: "Compositing" }));
    expect(sections()).toEqual(["Compositing"]);
    expect(rail.getByRole("button", { name: "Compositing" })).toHaveAttribute(
      "aria-pressed",
      "true"
    );
    expect(rail.getByRole("button", { name: "Transform" })).toHaveAttribute(
      "aria-pressed",
      "false"
    );

    fireEvent.click(rail.getByRole("button", { name: "Timing" }));
    expect(sections()).toEqual(["Time"]);

    fireEvent.click(rail.getByRole("button", { name: "Video" }));
    expect(sections()).toEqual(["Video"]);
  });

  it("re-expands and re-scrolls the active section when its icon is clicked again", () => {
    const scrollSpy = vi.fn();
    Element.prototype.scrollIntoView = scrollSpy;

    useEditorStore.getState().loadProject(createManifest());
    useEditorStore.getState().selectClip("clip-movie");
    const { container } = render(<RightStudioPanel />);

    const rail = within(
      screen.getByRole("toolbar", { name: "Property categories" })
    );
    const transformHeader = () =>
      container.querySelector(
        '[data-section="Transform"] button'
      ) as HTMLButtonElement;

    expect(transformHeader()).toHaveAttribute("aria-expanded", "true");

    // Collapse it, then click the rail icon again: it must re-open and scroll.
    fireEvent.click(transformHeader());
    expect(transformHeader()).toHaveAttribute("aria-expanded", "false");

    scrollSpy.mockClear();
    fireEvent.click(rail.getByRole("button", { name: "Transform" }));
    expect(transformHeader()).toHaveAttribute("aria-expanded", "true");
    expect(scrollSpy).toHaveBeenCalled();
  });

  it("disables categories that do not apply to the strip and follows the selection", () => {
    useEditorStore.getState().loadProject(createManifest());
    useEditorStore.getState().selectClip("clip-movie");
    render(<RightStudioPanel />);

    const rail = within(
      screen.getByRole("toolbar", { name: "Property categories" })
    );

    const textButton = rail.getByRole("button", { name: "Text" });
    expect(textButton).toBeDisabled();
    expect(textButton).toHaveAttribute("aria-disabled", "true");
    expect(textButton).toHaveAttribute("data-applicable", "false");

    // Clicking a disabled icon must not steal the active state.
    fireEvent.click(textButton);
    expect(textButton).toHaveAttribute("aria-pressed", "false");
    expect(rail.getByRole("button", { name: "Transform" })).toHaveAttribute(
      "aria-pressed",
      "true"
    );

    // Selecting a sound strip moves the active category to the first that applies.
    act(() => {
      useEditorStore.getState().selectClip("clip-sound");
    });
    expect(rail.getByRole("button", { name: "Transform" })).toBeDisabled();
    expect(rail.getByRole("button", { name: "Timing" })).toHaveAttribute(
      "aria-pressed",
      "true"
    );
    expect(rail.getByRole("button", { name: "Timing" })).toBeEnabled();
  });

  it("shows VSE global categories, keeps them applicable without a clip or for sound clips, and switches their panels", () => {
    useEditorStore.getState().loadProject(createManifest());
    render(<RightStudioPanel />);

    const rail = within(
      screen.getByRole("toolbar", { name: "Property categories" })
    );

    const globalLabels = ["Scene / Output", "View", "Tool", "Proxy / Cache"];
    for (const label of globalLabels) {
      const button = rail.getByRole("button", { name: label });
      expect(button).toBeInTheDocument();
      expect(button).toHaveAttribute("data-applicable", "true");
    }
    expect(
      rail.getByTestId("property-categories-global-divider")
    ).toBeInTheDocument();

    // No clip selected: Scene / Output, View, Tool, and Proxy / Cache still work
    fireEvent.click(rail.getByRole("button", { name: "Scene / Output" }));
    expect(screen.getByTestId("sequencer-summary")).toBeInTheDocument();
    expect(screen.getByLabelText("Resolution X")).toBeInTheDocument();

    fireEvent.click(rail.getByRole("button", { name: "View" }));
    expect(screen.getByTestId("view-tab")).toBeInTheDocument();

    fireEvent.click(rail.getByRole("button", { name: "Tool" }));
    expect(screen.getByTestId("tool-tab")).toBeInTheDocument();

    fireEvent.click(rail.getByRole("button", { name: "Proxy / Cache" }));
    expect(screen.getByTestId("proxy-cache-tab")).toBeInTheDocument();

    // Sound clip still allows the global categories
    act(() => {
      useEditorStore.getState().selectClip("clip-sound");
    });
    for (const label of globalLabels) {
      expect(
        rail.getByRole("button", { name: label })
      ).toHaveAttribute("data-applicable", "true");
    }
    fireEvent.click(rail.getByRole("button", { name: "Scene / Output" }));
    expect(screen.getByTestId("sequencer-summary")).toBeInTheDocument();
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
    expect(rail.getByRole("button", { name: "Text" })).toHaveClass("opacity-35");
    expect(rail.getByRole("button", { name: "Text" })).toBeDisabled();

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
      "opacity-35"
    );
    expect(rail.getByRole("button", { name: "Compositing" })).toBeDisabled();
  });
});
