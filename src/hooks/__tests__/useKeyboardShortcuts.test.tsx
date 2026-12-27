import "@testing-library/jest-dom/vitest";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { useEditorStore } from "../../store/useEditorStore";
import {
  DEFAULT_CLIP_TRANSFORM,
  type ProjectManifest,
} from "../../types/project";
import { useKeyboardShortcuts } from "../useKeyboardShortcuts";

function ShortcutHost() {
  useKeyboardShortcuts();
  return <input aria-label="Text Input" />;
}

function makeManifest(): ProjectManifest {
  return {
    version: "1.0.0",
    id: "proj-shortcuts",
    name: "Shortcuts Test",
    rootDir: "/tmp/shortcuts",
    width: 1920,
    height: 1080,
    fps: 30,
    tracks: [
      {
        id: "track-bcut",
        kind: "b_cut",
        name: "B-Cut",
        muted: false,
        hidden: false,
        locked: false,
        order: 0,
        channel: 1,
      },
    ],
    clips: [
      {
        id: "clip-1",
        trackId: "track-bcut",
        kind: "b_cut",
        name: "Clip 1",
        timelineStart: 0,
        duration: 10,
        sourceIn: 0,
        transform: { ...DEFAULT_CLIP_TRANSFORM },
        volume: 1,
      },
    ],
    templates: [],
    createdAt: "2026-12-20T00:00:00Z",
    updatedAt: "2026-12-20T00:00:00Z",
  };
}

describe("useKeyboardShortcuts", () => {
  beforeEach(() => {
    useEditorStore.getState().reset();
    useEditorStore.getState().loadProject(makeManifest());
  });

  afterEach(() => {
    cleanup();
    useEditorStore.getState().reset();
  });

  it("adds a marker at the current playhead when pressing M", () => {
    render(<ShortcutHost />);
    useEditorStore.getState().setCurrentTime(3.25);

    fireEvent.keyDown(window, { key: "m" });
    const markers = useEditorStore.getState().manifest?.markers ?? [];
    expect(markers).toHaveLength(1);
    expect(markers[0].name).toBe("Marker 1");
    expect(markers[0].time).toBeCloseTo(3.25);
  });

  it("ignores M while focus is inside an editable input and preserves existing shortcuts", () => {
    render(<ShortcutHost />);
    const input = screen.getByLabelText("Text Input");
    input.focus();

    fireEvent.keyDown(input, { key: "m" });
    expect(useEditorStore.getState().manifest?.markers ?? []).toHaveLength(0);

    // Existing shortcuts still work on window
    fireEvent.keyDown(window, { key: "o" });
    expect(useEditorStore.getState().toolMode).toBe("box_select");
    fireEvent.keyDown(window, { key: "c" });
    expect(useEditorStore.getState().toolMode).toBe("split");
    fireEvent.keyDown(window, { key: "v" });
    expect(useEditorStore.getState().toolMode).toBe("select");
    // Pressing O inside input does not switch tool mode
    fireEvent.keyDown(input, { key: "o" });
    expect(useEditorStore.getState().toolMode).toBe("select");
    fireEvent.keyDown(window, { key: "n" });
    expect(useEditorStore.getState().magnetEnabled).toBe(false);
    fireEvent.keyDown(window, { key: " " });
    expect(useEditorStore.getState().isPlaying).toBe(true);
  });
});
