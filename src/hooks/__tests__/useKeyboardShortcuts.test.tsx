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
  return (
    <div>
      <input aria-label="Text Input" />
      <textarea aria-label="Chat Composer" />
      <div aria-label="Code Editor" contentEditable="true" suppressContentEditableWarning />
    </div>
  );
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
      {
        id: "clip-2",
        trackId: "track-bcut",
        kind: "b_cut",
        name: "Clip 2",
        timelineStart: 12,
        duration: 5,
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

  it("selects all clips on Ctrl+A and Cmd+A outside editable targets", () => {
    render(<ShortcutHost />);

    const ctrlEvent = new KeyboardEvent("keydown", {
      key: "a",
      ctrlKey: true,
      cancelable: true,
    });
    window.dispatchEvent(ctrlEvent);
    expect(ctrlEvent.defaultPrevented).toBe(true);
    expect(useEditorStore.getState().selectedClipIds).toEqual([
      "clip-1",
      "clip-2",
    ]);

    useEditorStore.getState().clearSelection();

    const metaEvent = new KeyboardEvent("keydown", {
      key: "a",
      metaKey: true,
      cancelable: true,
    });
    window.dispatchEvent(metaEvent);
    expect(metaEvent.defaultPrevented).toBe(true);
    expect(useEditorStore.getState().selectedClipIds).toEqual([
      "clip-1",
      "clip-2",
    ]);
  });

  it("does not block Ctrl/Cmd+A or Escape inside inputs, textareas, or contenteditable editors", () => {
    render(<ShortcutHost />);
    const input = screen.getByLabelText("Text Input");
    const textarea = screen.getByLabelText("Chat Composer");
    const editor = screen.getByLabelText("Code Editor");

    for (const target of [input, textarea, editor]) {
      useEditorStore.getState().clearSelection();
      const selectAllEv = new KeyboardEvent("keydown", {
        key: "a",
        ctrlKey: true,
        bubbles: true,
        cancelable: true,
      });
      target.dispatchEvent(selectAllEv);
      expect(selectAllEv.defaultPrevented).toBe(false);
      expect(useEditorStore.getState().selectedClipIds).toEqual([]);

      useEditorStore.getState().selectClip("clip-1");
      const escEv = new KeyboardEvent("keydown", {
        key: "Escape",
        bubbles: true,
        cancelable: true,
      });
      target.dispatchEvent(escEv);
      expect(escEv.defaultPrevented).toBe(false);
      expect(useEditorStore.getState().selectedClipIds).toEqual(["clip-1"]);
    }
  });

  it("clears selection on Escape only when clips are selected and event is not already defaultPrevented", () => {
    // Capture listener simulating an active drag or modal handling Escape first
    let interceptEscape = true;
    const captureHandler = (ev: KeyboardEvent) => {
      if (interceptEscape && ev.key === "Escape") {
        ev.preventDefault();
      }
    };
    window.addEventListener("keydown", captureHandler, true);

    try {
      render(<ShortcutHost />);
      useEditorStore.getState().selectClip(["clip-1", "clip-2"]);

      // Active drag/modal prevents default -> selection stays intact
      const intercepted = new KeyboardEvent("keydown", {
        key: "Escape",
        cancelable: true,
      });
      window.dispatchEvent(intercepted);
      expect(intercepted.defaultPrevented).toBe(true);
      expect(useEditorStore.getState().selectedClipIds).toEqual([
        "clip-1",
        "clip-2",
      ]);

      // Without prior preventDefault -> clears selection and consumes Escape
      interceptEscape = false;
      const clearEv = new KeyboardEvent("keydown", {
        key: "Escape",
        cancelable: true,
      });
      window.dispatchEvent(clearEv);
      expect(clearEv.defaultPrevented).toBe(true);
      expect(useEditorStore.getState().selectedClipIds).toEqual([]);

      // When nothing is selected -> Escape is NOT consumed
      const noopEv = new KeyboardEvent("keydown", {
        key: "Escape",
        cancelable: true,
      });
      window.dispatchEvent(noopEv);
      expect(noopEv.defaultPrevented).toBe(false);
    } finally {
      window.removeEventListener("keydown", captureHandler, true);
    }
  });
});
