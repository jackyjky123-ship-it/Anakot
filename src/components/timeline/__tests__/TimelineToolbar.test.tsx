import "@testing-library/jest-dom/vitest";
import { Profiler } from "react";
import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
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
        id: "track-bcut",
        kind: "b_cut",
        name: "B-Cut",
        muted: false,
        hidden: false,
        locked: false,
        order: 0,
        channel: 2,
      },
      {
        id: "track-voice",
        kind: "voice",
        name: "Voice",
        muted: false,
        hidden: false,
        locked: false,
        order: 1,
        channel: 1,
      },
    ],
    clips,
    templates: [],
    createdAt: "2026-12-20T00:00:00Z",
    updatedAt: "2026-12-20T00:00:00Z",
  };
}

describe("TimelineToolbar (Modern NLE Toolbar)", () => {
  beforeEach(() => {
    useEditorStore.getState().reset();
  });

  afterEach(() => {
    cleanup();
    useEditorStore.getState().reset();
  });

  it("switches between Select and Razor tools and splits at the playhead", () => {
    useEditorStore.getState().loadProject(
      makeManifest([
        makeClip({
          id: "c1",
          trackId: "track-bcut",
          kind: "b_cut",
          timelineStart: 0,
          duration: 6,
        }),
      ])
    );
    useEditorStore.getState().setCurrentTime(2.5);

    render(<TimelineToolbar />);

    fireEvent.click(screen.getByRole("button", { name: "Razor tool" }));
    expect(useEditorStore.getState().toolMode).toBe("split");
    fireEvent.click(screen.getByRole("button", { name: "Select Object tool" }));
    expect(useEditorStore.getState().toolMode).toBe("box_select");
    expect(
      screen.getByRole("button", { name: "Select Object tool" })
    ).toHaveAttribute("aria-pressed", "true");
    fireEvent.click(screen.getByRole("button", { name: "Select tool" }));
    expect(useEditorStore.getState().toolMode).toBe("select");

    fireEvent.click(screen.getByRole("button", { name: "Split at Playhead" }));
    expect(useEditorStore.getState().manifest?.clips).toHaveLength(2);
  });

  it("duplicates, deletes, and ripple-deletes selected clips", () => {
    useEditorStore.getState().loadProject(
      makeManifest([
        makeClip({
          id: "c1",
          trackId: "track-bcut",
          kind: "b_cut",
          timelineStart: 0,
          duration: 3,
        }),
        makeClip({
          id: "c2",
          trackId: "track-bcut",
          kind: "b_cut",
          timelineStart: 3,
          duration: 3,
        }),
      ])
    );

    render(<TimelineToolbar />);

    // Disabled when nothing selected
    expect(screen.getByRole("button", { name: "Duplicate" })).toBeDisabled();
    expect(screen.getByRole("button", { name: "Ripple Delete" })).toBeDisabled();

    act(() => {
      useEditorStore.getState().selectClip("c1");
    });

    fireEvent.click(screen.getByRole("button", { name: "Duplicate" }));
    expect(useEditorStore.getState().manifest?.clips).toHaveLength(3);

    // Ripple delete c1 and verify c2 shifts left to close the gap
    act(() => {
      useEditorStore.getState().undo();
      useEditorStore.getState().selectClip("c1");
    });
    fireEvent.click(screen.getByRole("button", { name: "Ripple Delete" }));
    const remaining = useEditorStore.getState().manifest?.clips ?? [];
    expect(remaining).toHaveLength(1);
    expect(remaining[0].id).toBe("c2");
    expect(remaining[0].timelineStart).toBeCloseTo(0);
  });

  it("toggles magnet snap, adds markers, and adjusts zoom via slider & buttons", () => {
    useEditorStore.getState().loadProject(
      makeManifest([
        makeClip({
          id: "c1",
          trackId: "track-bcut",
          kind: "b_cut",
          timelineStart: 0,
          duration: 10,
        }),
      ])
    );
    useEditorStore.getState().setCurrentTime(4);
    render(<TimelineToolbar viewportWidth={800} />);

    fireEvent.click(screen.getByRole("button", { name: "Magnet snap" }));
    expect(useEditorStore.getState().magnetEnabled).toBe(false);

    fireEvent.click(screen.getByRole("button", { name: "Add Marker" }));
    expect(useEditorStore.getState().manifest?.markers).toHaveLength(1);

    const slider = screen.getByLabelText("Timeline zoom");
    fireEvent.change(slider, { target: { value: "120" } });
    expect(useEditorStore.getState().zoom).toBe(120);

    fireEvent.click(screen.getByRole("button", { name: "Fit timeline" }));
    expect(useEditorStore.getState().zoom).toBeGreaterThan(0);
  });

  it("renders Push/Auto/Overwrite overlap mode toggle defaulting to Push and avoids re-rendering on currentTime ticks", () => {
    useEditorStore.getState().loadProject(
      makeManifest([
        makeClip({
          id: "c1",
          trackId: "track-bcut",
          kind: "b_cut",
          timelineStart: 0,
          duration: 10,
        }),
      ])
    );

    let toolbarRenders = 0;
    render(
      <Profiler
        id="timeline-toolbar"
        onRender={() => {
          toolbarRenders += 1;
        }}
      >
        <TimelineToolbar />
      </Profiler>
    );

    const pushBtn = screen.getByTestId("overlap-mode-shuffle");
    const autoBtn = screen.getByTestId("overlap-mode-expand");
    const overwriteBtn = screen.getByTestId("overlap-mode-overwrite");

    expect(pushBtn).toHaveAttribute("aria-pressed", "true");
    expect(autoBtn).toHaveAttribute("aria-pressed", "false");

    fireEvent.click(autoBtn);
    expect(useEditorStore.getState().overlapMode).toBe("expand");
    expect(autoBtn).toHaveAttribute("aria-pressed", "true");

    fireEvent.click(overwriteBtn);
    expect(useEditorStore.getState().overlapMode).toBe("overwrite");
    expect(overwriteBtn).toHaveAttribute("aria-pressed", "true");

    fireEvent.click(pushBtn);
    expect(useEditorStore.getState().overlapMode).toBe("shuffle");

    // 0 React re-renders during playback ticks while timecode updates live via DOM ref
    toolbarRenders = 0;
    act(() => {
      useEditorStore.getState().setCurrentTime(2.5);
      useEditorStore.getState().setCurrentTime(3.0);
    });
    expect(toolbarRenders).toBe(0);
    expect(screen.getByTestId("timeline-timecode")).toHaveTextContent(
      "00:00:03:00"
    );
  });
});
