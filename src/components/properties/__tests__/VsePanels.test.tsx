import "@testing-library/jest-dom/vitest";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import type { ProjectManifest } from "../../../types/project";
import { useEditorStore } from "../../../store/useEditorStore";
import { PropertiesInspector } from "../PropertiesInspector";

const NOW = "2026-01-01T00:00:00.000Z";

function makeManifest(): ProjectManifest {
  return {
    version: "1.0.0",
    id: "proj-vse-panels",
    name: "Project Settings Test",
    rootDir: "/tmp/project-settings",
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
        order: 0,
        channel: 1,
      },
    ],
    clips: [
      {
        id: "clip-movie",
        trackId: "track-ch1",
        kind: "channel",
        stripType: "movie",
        name: "Demo",
        timelineStart: 0,
        duration: 4,
        sourceIn: 0,
        sourcePath: "/tmp/demo.mp4",
        transform: { x: 0, y: 0, scale: 1, rotation: 0, opacity: 1 },
        volume: 1,
      },
    ],
    markers: [{ id: "m1", name: "Start", time: 0 }],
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

describe("Scene / Output Project Settings", () => {
  it("edits resolution, frame rate, frame range, preview range, and color management without a selected clip", () => {
    useEditorStore.getState().loadProject(makeManifest());
    const { container } = render(
      <PropertiesInspector activeCategory="scene" />
    );

    expect(screen.getByText(/no clip selected/i)).toBeInTheDocument();
    expect(screen.getAllByTestId("sequencer-summary")).toHaveLength(1);
    expect(screen.getByText("Scene / Output")).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "3840×2160" }));
    expect(useEditorStore.getState().manifest).toMatchObject({
      width: 3840,
      height: 2160,
    });

    fireEvent.change(screen.getByLabelText("Resolution X"), {
      target: { value: "1280" },
    });
    fireEvent.change(screen.getByLabelText("Resolution Y"), {
      target: { value: "720" },
    });
    expect(useEditorStore.getState().manifest).toMatchObject({
      width: 1280,
      height: 720,
    });

    fireEvent.click(screen.getByRole("button", { name: "24 fps" }));
    expect(useEditorStore.getState().manifest?.fps).toBe(24);

    fireEvent.change(screen.getByLabelText("Start Frame"), {
      target: { value: "10" },
    });
    fireEvent.change(screen.getByLabelText("End Frame"), {
      target: { value: "240" },
    });
    expect(useEditorStore.getState().manifest).toMatchObject({
      startFrame: 10,
      endFrame: 240,
    });

    const previewToggle = screen.getByLabelText("Preview Range");
    expect(previewToggle).not.toBeChecked();
    fireEvent.click(previewToggle);
    expect(useEditorStore.getState().manifest?.previewRange).toEqual({
      enabled: true,
      start: 10,
      end: 240,
    });

    fireEvent.click(screen.getByLabelText("Preview Range"));
    expect(useEditorStore.getState().manifest?.previewRange).toBeUndefined();

    fireEvent.change(screen.getByLabelText("View Transform"), {
      target: { value: "agx" },
    });
    expect(useEditorStore.getState().manifest?.colorManagement).toEqual({
      viewTransform: "agx",
      exposure: 0,
      gamma: 1,
    });

    expect(
      container.querySelectorAll('[data-testid="sequencer-summary"]')
    ).toHaveLength(1);
  });

  it("shows Scene / Output when scene category is active even with a selected clip", () => {
    useEditorStore.getState().loadProject(makeManifest());
    useEditorStore.getState().selectClip("clip-movie");
    render(<PropertiesInspector activeCategory="scene" />);

    expect(screen.getAllByTestId("sequencer-summary")).toHaveLength(1);
    expect(
      screen.queryByRole("button", { name: "Transform" })
    ).not.toBeInTheDocument();
    expect(screen.getByLabelText("Resolution X")).toBeInTheDocument();
  });
});
