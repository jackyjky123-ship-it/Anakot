import "@testing-library/jest-dom/vitest";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import type { ProjectManifest } from "../../../types/project";
import { useEditorStore } from "../../../store/useEditorStore";
import { RightStudioPanel } from "../RightStudioPanel";

vi.mock("@xterm/xterm", () => {
  class MockTerminal {
    cols = 80;
    rows = 24;
    open = vi.fn();
    write = vi.fn();
    writeln = vi.fn();
    clear = vi.fn();
    focus = vi.fn();
    dispose = vi.fn();
    loadAddon = vi.fn();
    onData = vi.fn(() => ({ dispose: vi.fn() }));
  }
  return { Terminal: MockTerminal };
});

vi.mock("@xterm/addon-fit", () => {
  class MockFitAddon {
    fit = vi.fn();
  }
  return { FitAddon: MockFitAddon };
});

const NOW = "2026-01-01T00:00:00.000Z";

function createManifest(): ProjectManifest {
  return {
    version: "1.0.0",
    id: "proj-right",
    name: "Right Studio Test",
    rootDir: "/tmp/right",
    width: 1920,
    height: 1080,
    fps: 30,
    tracks: [
      {
        id: "t1",
        kind: "channel",
        name: "Video 1",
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

describe("RightStudioPanel (AI Chat | Inspector | Advanced)", () => {
  it("renders the 3 studio tabs and switches cleanly between AI Chat, Inspector, and Advanced", () => {
    useEditorStore.getState().loadProject(createManifest());
    useEditorStore.getState().selectClip("clip-movie");
    render(<RightStudioPanel />);

    const chatTab = screen.getByRole("tab", { name: "AI Chat" });
    const inspectorTab = screen.getByRole("tab", { name: "Inspector" });
    const advancedTab = screen.getByRole("tab", { name: "Advanced" });

    expect(chatTab).toHaveAttribute("aria-selected", "true");
    expect(screen.getByTestId("studio-tabpanel-chat")).not.toHaveAttribute(
      "hidden"
    );

    fireEvent.click(inspectorTab);
    expect(inspectorTab).toHaveAttribute("aria-selected", "true");
    expect(screen.getByTestId("studio-tabpanel-inspector")).not.toHaveAttribute(
      "hidden"
    );
    expect(screen.getByLabelText("X")).toBeInTheDocument();
    // Retired Blender 14-icon vertical rail & dead Proxy/Cache panel are gone.
    expect(
      screen.queryByRole("toolbar", { name: "Property categories" })
    ).not.toBeInTheDocument();
    expect(screen.queryByTestId("proxy-cache-tab")).not.toBeInTheDocument();

    fireEvent.click(advancedTab);
    expect(advancedTab).toHaveAttribute("aria-selected", "true");
    expect(screen.getByTestId("studio-tabpanel-advanced")).not.toHaveAttribute(
      "hidden"
    );
    expect(screen.getByTestId("left-workbench-panel")).toBeInTheDocument();
  });

  it("shows Project Settings in Inspector when no clip is selected", () => {
    useEditorStore.getState().loadProject(createManifest());
    render(<RightStudioPanel defaultTab="inspector" />);

    expect(screen.getByText(/no clip selected/i)).toBeInTheDocument();
    expect(screen.getByTestId("sequencer-summary")).toBeInTheDocument();
    expect(screen.getByLabelText("Resolution X")).toBeInTheDocument();
  });

  it("shows only audio-relevant sections for a sound clip (no visual Transform)", () => {
    useEditorStore.getState().loadProject(createManifest());
    useEditorStore.getState().selectClip("clip-sound");
    render(<RightStudioPanel defaultTab="inspector" />);

    expect(screen.queryByLabelText("X")).not.toBeInTheDocument();
    expect(screen.getByLabelText("Volume")).toBeInTheDocument();
    expect(screen.getByLabelText("Pan")).toBeInTheDocument();
    expect(screen.getByLabelText("Fade In")).toBeInTheDocument();
  });
});
