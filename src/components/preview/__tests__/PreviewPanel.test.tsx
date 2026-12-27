import "@testing-library/jest-dom/vitest";
import { Profiler } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  act,
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from "@testing-library/react";
import { PreviewPanel } from "../PreviewPanel";
import {
  VideoStage,
  drawMotionFrame,
  findActiveClipsAtTime,
  resolveActiveClips,
  resolveMotionSource,
} from "../VideoStage";
import { TransportBar, formatTimecode } from "../TransportBar";
import {
  ExportModal,
  buildDefaultOutputPath,
  generateMotionOverlayFrames,
} from "../ExportModal";
import { useEditorStore } from "../../../store/useEditorStore";
import {
  DEFAULT_CLIP_TRANSFORM,
  TRACK_KIND_ORDER,
  type Clip,
  type ExportProgress,
  type ExportRequest,
  type ProjectManifest,
  type Track,
} from "../../../types/project";
import {
  cleanupExportOverlayDir,
  createExportOverlayDir,
  exportVideo,
  onExportProgress,
  saveFileDialog,
  writeOverlayFrameFile,
} from "../../../lib/tauriBridge";
import { BUILTIN_TEMPLATES } from "../../../templates/builtinTemplates";

vi.mock("../../../lib/tauriBridge", async (importOriginal) => {
  const actual =
    await importOriginal<typeof import("../../../lib/tauriBridge")>();
  return {
    ...actual,
    saveFileDialog: vi.fn(),
    exportVideo: vi.fn(),
    onExportProgress: vi.fn(),
    createExportOverlayDir: vi.fn(
      async (root: string, runId?: string) =>
        `${root.replace(/[\\/]+$/, "")}/.ai-editor/export_overlays/${runId ?? "run_test"}`
    ),
    writeOverlayFrameFile: vi.fn(async () => {}),
    cleanupExportOverlayDir: vi.fn(async () => {}),
  };
});

const mockSaveDialog = vi.mocked(saveFileDialog);
const mockExportVideo = vi.mocked(exportVideo);
const mockOnExportProgress = vi.mocked(onExportProgress);
const mockCreateOverlayDir = vi.mocked(createExportOverlayDir);
const mockWriteOverlayFrameFile = vi.mocked(writeOverlayFrameFile);
const mockCleanupOverlayDir = vi.mocked(cleanupExportOverlayDir);

function makeClip(overrides: Partial<Clip> = {}): Clip {
  return {
    id: "clip-1",
    trackId: "track-bcut",
    kind: "b_cut",
    name: "Clip 1",
    timelineStart: 0,
    duration: 4,
    sourceIn: 0,
    sourceDuration: 20,
    transform: { ...DEFAULT_CLIP_TRANSFORM },
    volume: 1,
    ...overrides,
  };
}

function makeManifest(
  clips: Clip[] = [makeClip({ duration: 4 })],
  overrides: Partial<ProjectManifest> = {}
): ProjectManifest {
  const tracks: Track[] = TRACK_KIND_ORDER.map((kind, index) => ({
    id:
      kind === "motion_gfx"
        ? "track-motion"
        : kind === "b_cut"
          ? "track-bcut"
          : kind === "a_cut"
            ? "track-acut"
            : "track-voice",
    kind,
    name: kind,
    muted: false,
    hidden: false,
    locked: false,
    order: index,
  }));
  return {
    version: "1.0.0",
    id: "proj-export-test",
    name: "Test Project",
    rootDir: "/tmp/project",
    width: 1920,
    height: 1080,
    fps: 30,
    tracks,
    clips,
    templates: [],
    createdAt: "2026-12-14T00:00:00Z",
    updatedAt: "2026-12-14T00:00:00Z",
    ...overrides,
  };
}

function loadProject(
  clips: Clip[] = [makeClip({ duration: 5 })],
  overrides: Partial<ProjectManifest> = {}
): ProjectManifest {
  const manifest = makeManifest(clips, overrides);
  useEditorStore.getState().loadProject(manifest);
  return manifest;
}

let getContextSpy: { mockRestore: () => void };

beforeEach(() => {
  vi.clearAllMocks();
  useEditorStore.getState().reset();
  getContextSpy = vi
    .spyOn(HTMLCanvasElement.prototype, "getContext")
    .mockImplementation(() => null as unknown as RenderingContext);
  mockSaveDialog.mockResolvedValue(null);
  mockExportVideo.mockResolvedValue("/tmp/project/exports/Test_Project.mp4");
  mockOnExportProgress.mockImplementation(async () => () => {});
});

afterEach(() => {
  cleanup();
  getContextSpy.mockRestore();
});

describe("formatTimecode", () => {
  it("handles zero and negative times", () => {
    expect(formatTimecode(0, 30)).toBe("00:00:00:00");
    expect(formatTimecode(-5, 30)).toBe("00:00:00:00");
    expect(formatTimecode(Number.NaN, 30)).toBe("00:00:00:00");
  });

  it("formats sub-second frames and floors fractional frames", () => {
    expect(formatTimecode(0.5, 30)).toBe("00:00:00:15");
    expect(formatTimecode(1 / 30, 30)).toBe("00:00:00:01");
    expect(formatTimecode(1.5, 30)).toBe("00:00:01:15");
    expect(formatTimecode(1.999999999, 30)).toBe("00:00:01:29");
  });

  it("formats minutes and hours", () => {
    expect(formatTimecode(61.25, 30)).toBe("00:01:01:07");
    expect(formatTimecode(3600, 30)).toBe("01:00:00:00");
    expect(formatTimecode(3661.5, 30)).toBe("01:01:01:15");
  });

  it("handles fractional and invalid fps", () => {
    expect(formatTimecode(1, 29.97)).toBe("00:00:00:29");
    expect(formatTimecode(1, 23.976)).toBe("00:00:00:23");
    expect(formatTimecode(2, 0)).toBe("00:00:02:00");
    expect(formatTimecode(1, Number.NaN)).toBe("00:00:01:00");
  });
});

describe("active clip resolution", () => {
  const clips = [
    makeClip({ id: "a", timelineStart: 0, duration: 2 }),
    makeClip({ id: "b", timelineStart: 1, duration: 3 }),
    makeClip({ id: "c", timelineStart: 5, duration: 1 }),
  ];

  it("returns an empty array for no clips or invalid time", () => {
    expect(resolveActiveClips([], 1)).toEqual([]);
    expect(resolveActiveClips(clips, Number.NaN)).toEqual([]);
    expect(resolveActiveClips(clips, Number.POSITIVE_INFINITY)).toEqual([]);
  });

  it("returns clips spanning the time in manifest order", () => {
    expect(resolveActiveClips(clips, 0.5).map((clip) => clip.id)).toEqual([
      "a",
    ]);
    expect(resolveActiveClips(clips, 1.5).map((clip) => clip.id)).toEqual([
      "a",
      "b",
    ]);
    expect(resolveActiveClips(clips, 3.5).map((clip) => clip.id)).toEqual([
      "b",
    ]);
    expect(findActiveClipsAtTime(clips, 5).map((clip) => clip.id)).toEqual([
      "c",
    ]);
  });

  it("treats clip intervals as half-open [start, end)", () => {
    // Start boundary is inclusive.
    expect(resolveActiveClips(clips, 1).map((clip) => clip.id)).toEqual([
      "a",
      "b",
    ]);
    // End boundary is exclusive.
    expect(resolveActiveClips(clips, 2).map((clip) => clip.id)).toEqual([
      "b",
    ]);
    expect(resolveActiveClips(clips, 4)).toEqual([]);
    expect(resolveActiveClips(clips, 6)).toEqual([]);
  });

  it("ignores zero/negative duration clips", () => {
    const invalid = [
      makeClip({ id: "zero", duration: 0 }),
      makeClip({ id: "negative", duration: -1 }),
    ];
    expect(resolveActiveClips(invalid, 0)).toEqual([]);
  });
});

describe("resolveMotionSource", () => {
  it("prefers motionSources, then manifest templates, then built-ins", () => {
    const builtin = BUILTIN_TEMPLATES[0];
    const clip = makeClip({
      id: "m1",
      kind: "motion_gfx",
      trackId: "track-motion",
      motionModule: builtin.modulePath,
    });
    expect(resolveMotionSource(clip, { [builtin.modulePath]: "OVERRIDE" })).toBe(
      "OVERRIDE"
    );
    expect(resolveMotionSource(clip, undefined, makeManifest())).toBe(
      builtin.source
    );
    expect(
      resolveMotionSource(clip, undefined, {
        ...makeManifest(),
        templates: [
          {
            id: builtin.id,
            name: "Custom",
            description: "",
            defaultDuration: 4,
            modulePath: builtin.modulePath,
            source: "MANIFEST_SOURCE",
            propSchema: [],
          },
        ],
      })
    ).toBe("MANIFEST_SOURCE");
    expect(
      resolveMotionSource(
        makeClip({ kind: "motion_gfx", motionModule: "motion/missing.ts" }),
        undefined,
        makeManifest()
      )
    ).toBeNull();
  });
});

describe("TransportBar", () => {
  it("play/pause toggles store isPlaying", () => {
    loadProject();
    render(<TransportBar />);

    fireEvent.click(screen.getByRole("button", { name: "Play" }));
    expect(useEditorStore.getState().isPlaying).toBe(true);
    expect(screen.getByRole("button", { name: "Pause" })).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "Pause" }));
    expect(useEditorStore.getState().isPlaying).toBe(false);
  });

  it("steps one frame backward/forward and clamps to bounds", () => {
    loadProject([makeClip({ duration: 5 })], { fps: 30 });
    render(<TransportBar />);

    fireEvent.click(screen.getByRole("button", { name: "Step forward 1 frame" }));
    expect(useEditorStore.getState().currentTime).toBeCloseTo(1 / 30, 6);

    fireEvent.click(screen.getByRole("button", { name: "Step back 1 frame" }));
    expect(useEditorStore.getState().currentTime).toBeCloseTo(0, 6);

    fireEvent.click(screen.getByRole("button", { name: "Step back 1 frame" }));
    expect(useEditorStore.getState().currentTime).toBe(0);

    act(() => useEditorStore.getState().setCurrentTime(1));
    fireEvent.click(screen.getByRole("button", { name: "Step back 1 frame" }));
    expect(useEditorStore.getState().currentTime).toBeCloseTo(1 - 1 / 30, 6);
  });

  it("Start and End seek to zero and duration", () => {
    loadProject([makeClip({ duration: 5 })]);
    render(<TransportBar />);

    act(() => useEditorStore.getState().setCurrentTime(2.5));
    fireEvent.click(screen.getByRole("button", { name: "Start" }));
    expect(useEditorStore.getState().currentTime).toBe(0);

    fireEvent.click(screen.getByRole("button", { name: "End" }));
    expect(useEditorStore.getState().currentTime).toBe(5);
  });

  it("Start and End honor an enabled preview range", () => {
    loadProject([makeClip({ duration: 5 })], {
      fps: 30,
      previewRange: { enabled: true, start: 30, end: 120 },
    });
    render(<TransportBar />);
    act(() => useEditorStore.getState().setCurrentTime(3));
    fireEvent.click(screen.getByRole("button", { name: "Start" }));
    expect(useEditorStore.getState().currentTime).toBeCloseTo(1, 5);

    fireEvent.click(screen.getByRole("button", { name: "End" }));
    expect(useEditorStore.getState().currentTime).toBeCloseTo(4, 5);
  });

  it("toggles loop, zoom modes, volume and mute", () => {
    loadProject([makeClip({ duration: 5 })]);
    render(<TransportBar />);

    const loopButton = screen.getByRole("button", { name: "Loop playback" });
    expect(loopButton).toHaveAttribute("aria-pressed", "false");
    fireEvent.click(loopButton);
    expect(useEditorStore.getState().loop).toBe(true);
    expect(loopButton).toHaveAttribute("aria-pressed", "true");
    fireEvent.click(loopButton);
    expect(useEditorStore.getState().loop).toBe(false);

    const fitButton = screen.getByRole("button", { name: "Fit" });
    const halfButton = screen.getByRole("button", { name: "50%" });
    const fullButton = screen.getByRole("button", { name: "100%" });
    expect(fitButton).toHaveAttribute("aria-pressed", "true");
    fireEvent.click(halfButton);
    expect(halfButton).toHaveAttribute("aria-pressed", "true");
    expect(fitButton).toHaveAttribute("aria-pressed", "false");
    fireEvent.click(fullButton);
    expect(fullButton).toHaveAttribute("aria-pressed", "true");

    fireEvent.change(screen.getByLabelText("Volume"), {
      target: { value: "0.4" },
    });
    expect(useEditorStore.getState().volume).toBeCloseTo(0.4, 5);

    fireEvent.click(screen.getByRole("button", { name: "Mute" }));
    expect(useEditorStore.getState().muted).toBe(true);
    fireEvent.click(screen.getByRole("button", { name: "Unmute" }));
    expect(useEditorStore.getState().muted).toBe(false);
  });

  it("shows current and total timecode and avoids TransportBar re-renders on currentTime ticks", () => {
    loadProject([makeClip({ duration: 5 })], { fps: 30 });
    act(() => useEditorStore.getState().setCurrentTime(1.5));

    let transportRenders = 0;
    render(
      <Profiler
        id="transport-bar"
        onRender={() => {
          transportRenders += 1;
        }}
      >
        <TransportBar />
      </Profiler>
    );

    expect(screen.getByTestId("transport-current-time")).toHaveTextContent(
      "00:00:01:15"
    );
    expect(screen.getByTestId("transport-total-time")).toHaveTextContent(
      "00:00:05:00"
    );

    transportRenders = 0;
    act(() => {
      useEditorStore.getState().setCurrentTime(2.0);
      useEditorStore.getState().setCurrentTime(2.5);
    });
    expect(transportRenders).toBe(0);
    expect(screen.getByTestId("transport-current-time")).toHaveTextContent(
      "00:00:02:15"
    );
  });

  it("handles sequencer variant Current frame input valid, invalid, clamped, and Escape edits without uncontrolled/controlled warnings or playback re-renders", () => {
    loadProject([makeClip({ duration: 10 })], { fps: 30 });
    act(() => useEditorStore.getState().setCurrentTime(0));

    const consoleErrorSpy = vi
      .spyOn(console, "error")
      .mockImplementation(() => {});

    let transportRenders = 0;
    try {
      render(
        <Profiler
          id="transport-bar-sequencer"
          onRender={() => {
            transportRenders += 1;
          }}
        >
          <TransportBar variant="sequencer" fps={30} />
        </Profiler>
      );

      const frameInput = screen.getByLabelText(
        "Current frame"
      ) as HTMLInputElement;
      expect(frameInput.value).toBe("0");

      // Invalid text when already at frame 0 must reset displayed value to "0"
      fireEvent.focus(frameInput);
      fireEvent.change(frameInput, { target: { value: "abc" } });
      fireEvent.blur(frameInput);
      expect(frameInput.value).toBe("0");
      expect(useEditorStore.getState().currentTime).toBe(0);

      // Valid frame commit seeks accurately
      fireEvent.focus(frameInput);
      fireEvent.change(frameInput, { target: { value: "45" } });
      fireEvent.keyDown(frameInput, { key: "Enter" });
      expect(useEditorStore.getState().currentTime).toBeCloseTo(1.5, 5);
      expect(frameInput.value).toBe("45");

      // Out-of-range commit clamps to endFrame (300) and resets display even when already at endFrame
      act(() => useEditorStore.getState().setCurrentTime(10));
      expect(frameInput.value).toBe("300");
      fireEvent.focus(frameInput);
      fireEvent.change(frameInput, { target: { value: "99999" } });
      fireEvent.blur(frameInput);
      expect(frameInput.value).toBe("300");
      expect(useEditorStore.getState().currentTime).toBeCloseTo(10, 5);

      // Escape restores live frame without mutating currentTime
      fireEvent.focus(frameInput);
      fireEvent.change(frameInput, { target: { value: "12" } });
      fireEvent.keyDown(frameInput, { key: "Escape" });
      expect(frameInput.value).toBe("300");
      expect(useEditorStore.getState().currentTime).toBeCloseTo(10, 5);

      // 0 React re-renders during currentTime ticks while input value stays synced
      transportRenders = 0;
      act(() => {
        useEditorStore.getState().setCurrentTime(2);
        useEditorStore.getState().setCurrentTime(3);
      });
      expect(transportRenders).toBe(0);
      expect(frameInput.value).toBe("90");

      // Zero React uncontrolled <-> controlled warnings
      const warningText = consoleErrorSpy.mock.calls
        .map((call) => call.map(String).join(" "))
        .join("\n");
      expect(warningText).not.toMatch(/uncontrolled|controlled/i);
    } finally {
      consoleErrorSpy.mockRestore();
    }
  });
});

describe("VideoStage & PreviewPanel", () => {
  it("renders safely when canvas.getContext returns null", async () => {
    loadProject([
      makeClip({
        id: "motion-1",
        kind: "motion_gfx",
        trackId: "track-motion",
        motionModule: "motion/kinetic-lower-third.ts",
        duration: 5,
      }),
    ]);
    render(<PreviewPanel />);

    expect(screen.getByTestId("preview-panel")).toBeInTheDocument();
    expect(screen.getByText("Test Project")).toBeInTheDocument();
    expect(screen.getByLabelText("Preview compositor canvas")).toBeInTheDocument();
    expect(
      screen.getByRole("button", { name: /export/i })
    ).toBeInTheDocument();
    await waitFor(() => {
      expect(screen.getByTestId("preview-diagnostics")).toHaveTextContent(
        "Canvas N/A"
      );
    });
  });

  it("renders header zoom controls, canvas HUD, and direct click-to-select with scale handles", () => {
    loadProject([makeClip({ id: "clip-1", duration: 5 })], {
      width: 1920,
      height: 1080,
      fps: 30,
    });
    render(<PreviewPanel />);

    const zoomGroup = screen.getByRole("group", { name: "Preview zoom" });
    expect(within(zoomGroup).getByRole("button", { name: "Fit" })).toBeInTheDocument();
    expect(within(zoomGroup).getByRole("button", { name: "50%" })).toBeInTheDocument();
    expect(within(zoomGroup).getByRole("button", { name: "100%" })).toBeInTheDocument();

    const hud = screen.getByTestId("preview-diagnostics");
    expect(hud).toHaveTextContent("1920×1080");
    expect(hud).toHaveTextContent("30 fps");
    expect(hud).toHaveTextContent("1 active");

    // Advancing playhead past clip end updates active count leaf transiently
    act(() => {
      useEditorStore.getState().setCurrentTime(5);
    });
    expect(hud).toHaveTextContent("0 active");
    act(() => {
      useEditorStore.getState().setCurrentTime(1);
    });
    expect(hud).toHaveTextContent("1 active");

    // Clicking on the preview canvas directly selects the active visual clip and shows scale handles.
    const canvas = screen.getByTestId("preview-canvas");
    fireEvent.mouseDown(canvas, { clientX: 100, clientY: 100 });
    fireEvent.mouseUp(window);
    expect(useEditorStore.getState().selectedClipIds).toContain("clip-1");
    expect(screen.getByTestId("preview-transform-handles")).toBeInTheDocument();
    expect(screen.getByTestId("scale-handle-se")).toBeInTheDocument();
  });

  it("toggles overlays, zoom, and safe zones directly from the clean Preview header", () => {
    loadProject([makeClip({ duration: 5 })], { width: 1920, height: 1080, fps: 30 });
    render(<PreviewPanel />);

    const frame = screen.getByTestId("video-stage-frame");
    const overlaysBtn = screen.getByRole("button", { name: "Toggle overlays" });
    expect(overlaysBtn).toHaveAttribute("aria-pressed", "true");
    expect(frame).toHaveAttribute("data-overlays", "true");

    fireEvent.click(overlaysBtn);
    expect(overlaysBtn).toHaveAttribute("aria-pressed", "false");
    expect(frame).toHaveAttribute("data-overlays", "false");

    const zoomGroup = screen.getByRole("group", { name: "Preview zoom" });
    fireEvent.click(within(zoomGroup).getByRole("button", { name: "50%" }));
    expect(frame).toHaveAttribute("data-zoom", "50");

    fireEvent.click(screen.getByRole("button", { name: /Safe zones/i }));
    expect(frame).toHaveAttribute("data-safe-zones", "true");

    fireEvent.click(overlaysBtn);
    expect(frame).toHaveAttribute("data-overlays", "true");
    expect(overlaysBtn).toHaveAttribute("aria-pressed", "true");
  });

  it("omits the transport bar when hideTransport is set while keeping header zoom", () => {
    loadProject();
    render(<PreviewPanel hideTransport />);
    expect(screen.queryByTestId("transport-bar")).not.toBeInTheDocument();
    expect(screen.getByRole("group", { name: "Preview zoom" })).toBeInTheDocument();
  });

  it("toggles safe zones and locks aspect ratios", () => {
    loadProject([makeClip({ duration: 5 })], { width: 1920, height: 1080 });
    render(<PreviewPanel />);

    const frame = screen.getByTestId("video-stage-frame");
    expect(frame).toHaveAttribute("data-aspect-ratio", "16:9");

    const safeButton = screen.getByRole("button", { name: /safe zones/i });
    expect(safeButton).toHaveAttribute("aria-pressed", "false");
    expect(frame).toHaveAttribute("data-safe-zones", "false");
    fireEvent.click(safeButton);
    expect(safeButton).toHaveAttribute("aria-pressed", "true");
    expect(frame).toHaveAttribute("data-safe-zones", "true");

    fireEvent.click(screen.getByRole("button", { name: "9:16" }));
    expect(frame).toHaveAttribute("data-aspect-ratio", "9:16");
    fireEvent.click(screen.getByRole("button", { name: "1:1" }));
    expect(frame).toHaveAttribute("data-aspect-ratio", "1:1");
    fireEvent.click(screen.getByRole("button", { name: "Auto" }));
    expect(frame).toHaveAttribute("data-aspect-ratio", "16:9");
  });

  it("opens and closes the export modal from the header", () => {
    loadProject();
    render(<PreviewPanel />);

    fireEvent.click(screen.getByRole("button", { name: "Export" }));
    expect(
      screen.getByRole("dialog", { name: "Export MP4 Video" })
    ).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "Close modal" }));
    expect(
      screen.queryByRole("dialog", { name: "Export MP4 Video" })
    ).not.toBeInTheDocument();
  });

  it("maximizes preview to fullscreen with scrubber and exits via button, Escape, or F shortcut", () => {
    loadProject([makeClip({ duration: 8 })], { width: 1920, height: 1080, fps: 30 });
    render(<PreviewPanel />);

    const panel = screen.getByTestId("preview-panel");
    expect(panel).toHaveAttribute("data-maximized", "false");
    expect(
      screen.queryByTestId("preview-fullscreen-scrubber")
    ).not.toBeInTheDocument();

    const maxBtn = screen.getByRole("button", { name: "Maximize preview" });
    fireEvent.click(maxBtn);

    expect(panel).toHaveAttribute("data-maximized", "true");
    expect(
      screen.getByRole("button", { name: "Exit fullscreen preview" })
    ).toBeInTheDocument();

    const scrubber = screen.getByLabelText("Fullscreen timeline scrubber");
    fireEvent.change(scrubber, { target: { value: "3.5" } });
    expect(useEditorStore.getState().currentTime).toBeCloseTo(3.5, 4);

    // Escape exits fullscreen preview
    fireEvent.keyDown(window, { key: "Escape" });
    expect(panel).toHaveAttribute("data-maximized", "false");

    // F key toggles fullscreen preview on and off
    fireEvent.keyDown(window, { key: "f" });
    expect(panel).toHaveAttribute("data-maximized", "true");
    fireEvent.keyDown(window, { key: "f" });
    expect(panel).toHaveAttribute("data-maximized", "false");
  });

  it("renders video/audio layers for active media clips and placeholders for missing sources", () => {
    loadProject([
      makeClip({
        id: "b1",
        kind: "b_cut",
        trackId: "track-bcut",
        sourcePath: "/media/clip.mp4",
        duration: 4,
      }),
      makeClip({
        id: "v1",
        kind: "voice",
        trackId: "track-voice",
        sourcePath: "/media/voice.wav",
        duration: 4,
      }),
      makeClip({
        id: "b2",
        kind: "b_cut",
        trackId: "track-bcut",
        name: "Missing media",
        duration: 4,
      }),
    ]);
    render(<VideoStage />);

    const videoLayer = screen.getByTestId("video-layer-b1");
    expect(videoLayer).toBeInTheDocument();
    expect(videoLayer).toHaveAttribute("src", "/media/clip.mp4");
    expect(screen.getByTestId("audio-layer-v1")).toHaveAttribute(
      "src",
      "/media/voice.wav"
    );
    expect(screen.getByTestId("video-placeholder-b2")).toBeInTheDocument();
  });

  it("advances the store clock with requestAnimationFrame and pauses at duration", async () => {
    loadProject([makeClip({ duration: 2 })], { fps: 30 });
    const callbacks: FrameRequestCallback[] = [];
    const rafSpy = vi
      .spyOn(window, "requestAnimationFrame")
      .mockImplementation((callback) => {
        callbacks.push(callback);
        return callbacks.length;
      });
    const cancelSpy = vi
      .spyOn(window, "cancelAnimationFrame")
      .mockImplementation(() => {});

    const { unmount } = render(<VideoStage />);
    act(() => {
      useEditorStore.getState().play();
    });
    await waitFor(() => expect(callbacks.length).toBeGreaterThan(0));

    let clock = 1000;
    const advance = (ms: number) => {
      clock += ms;
      act(() => {
        const cb = callbacks.shift();
        cb?.(clock);
      });
    };

    // First frame establishes the clock baseline (delta 0).
    advance(0);
    expect(useEditorStore.getState().currentTime).toBe(0);

    advance(250);
    expect(useEditorStore.getState().currentTime).toBeCloseTo(0.25, 5);

    advance(250);
    expect(useEditorStore.getState().currentTime).toBeCloseTo(0.5, 5);

    for (let step = 0; step < 6; step += 1) {
      advance(250);
    }
    expect(useEditorStore.getState().currentTime).toBe(2);
    expect(useEditorStore.getState().isPlaying).toBe(false);

    unmount();
    rafSpy.mockRestore();
    cancelSpy.mockRestore();
  });

  it("wraps playback when loop is enabled", async () => {
    loadProject([makeClip({ duration: 1 })], { fps: 30 });
    useEditorStore.getState().setLoop(true);
    const callbacks: FrameRequestCallback[] = [];
    const rafSpy = vi
      .spyOn(window, "requestAnimationFrame")
      .mockImplementation((callback) => {
        callbacks.push(callback);
        return callbacks.length;
      });
    const cancelSpy = vi
      .spyOn(window, "cancelAnimationFrame")
      .mockImplementation(() => {});

    const { unmount } = render(<VideoStage />);
    act(() => {
      useEditorStore.getState().setCurrentTime(0.6);
      useEditorStore.getState().play();
    });
    await waitFor(() => expect(callbacks.length).toBeGreaterThan(0));

    let clock = 1000;
    const advance = (ms: number) => {
      clock += ms;
      act(() => {
        const cb = callbacks.shift();
        cb?.(clock);
      });
    };

    advance(0); // baseline, still 0.6
    advance(250);
    expect(useEditorStore.getState().currentTime).toBeCloseTo(0.85, 5);
    advance(250); // 1.1 -> wraps to 0.1
    expect(useEditorStore.getState().isPlaying).toBe(true);
    expect(useEditorStore.getState().currentTime).toBeCloseTo(0.1, 5);

    unmount();
    rafSpy.mockRestore();
    cancelSpy.mockRestore();
  });

  it("plays only inside an enabled preview range and loops within it", async () => {
    loadProject([makeClip({ duration: 5 })], {
      fps: 30,
      previewRange: { enabled: true, start: 30, end: 60 },
    });
    useEditorStore.getState().setLoop(true);
    const callbacks: FrameRequestCallback[] = [];
    const rafSpy = vi
      .spyOn(window, "requestAnimationFrame")
      .mockImplementation((callback) => {
        callbacks.push(callback);
        return callbacks.length;
      });
    const cancelSpy = vi
      .spyOn(window, "cancelAnimationFrame")
      .mockImplementation(() => {});

    const { unmount } = render(<VideoStage />);
    act(() => {
      useEditorStore.getState().play();
    });
    await waitFor(() => expect(callbacks.length).toBeGreaterThan(0));

    let clock = 1000;
    const advance = (ms: number) => {
      clock += ms;
      act(() => {
        const cb = callbacks.shift();
        cb?.(clock);
      });
    };

    // Starting at 0 enters the range at its start (frame 30 = 1s).
    advance(0);
    expect(useEditorStore.getState().currentTime).toBeCloseTo(1, 5);

    advance(250);
    expect(useEditorStore.getState().currentTime).toBeCloseTo(1.25, 5);
    advance(250);
    expect(useEditorStore.getState().currentTime).toBeCloseTo(1.5, 5);
    advance(250);
    expect(useEditorStore.getState().currentTime).toBeCloseTo(1.75, 5);
    // 1.75 + 0.15 = 1.9; then + 0.15 wraps within [1, 2] to 1.05.
    advance(150);
    expect(useEditorStore.getState().currentTime).toBeCloseTo(1.9, 5);
    advance(150);
    expect(useEditorStore.getState().isPlaying).toBe(true);
    expect(useEditorStore.getState().currentTime).toBeCloseTo(1.05, 5);

    unmount();
    rafSpy.mockRestore();
    cancelSpy.mockRestore();
  });

  it("pauses at the preview range end when loop is disabled", async () => {
    loadProject([makeClip({ duration: 5 })], {
      fps: 30,
      previewRange: { enabled: true, start: 30, end: 60 },
    });
    const callbacks: FrameRequestCallback[] = [];
    const rafSpy = vi
      .spyOn(window, "requestAnimationFrame")
      .mockImplementation((callback) => {
        callbacks.push(callback);
        return callbacks.length;
      });
    const cancelSpy = vi
      .spyOn(window, "cancelAnimationFrame")
      .mockImplementation(() => {});

    const { unmount } = render(<VideoStage />);
    act(() => {
      useEditorStore.getState().setCurrentTime(1.8);
      useEditorStore.getState().play();
    });
    await waitFor(() => expect(callbacks.length).toBeGreaterThan(0));

    let clock = 1000;
    const advance = (ms: number) => {
      clock += ms;
      act(() => {
        const cb = callbacks.shift();
        cb?.(clock);
      });
    };

    advance(0);
    advance(250);
    expect(useEditorStore.getState().currentTime).toBe(2);
    expect(useEditorStore.getState().isPlaying).toBe(false);

    unmount();
    rafSpy.mockRestore();
    cancelSpy.mockRestore();
  });

  it("plays backward when playback reverse is enabled", async () => {
    loadProject([makeClip({ duration: 2 })], { fps: 30 });
    const callbacks: FrameRequestCallback[] = [];
    const rafSpy = vi
      .spyOn(window, "requestAnimationFrame")
      .mockImplementation((callback) => {
        callbacks.push(callback);
        return callbacks.length;
      });
    const cancelSpy = vi
      .spyOn(window, "cancelAnimationFrame")
      .mockImplementation(() => {});

    const { unmount } = render(<VideoStage />);
    act(() => {
      useEditorStore.getState().setCurrentTime(1);
      useEditorStore.getState().setPlaybackReverse(true);
      useEditorStore.getState().play();
    });
    await waitFor(() => expect(callbacks.length).toBeGreaterThan(0));

    let clock = 1000;
    const advance = (ms: number) => {
      clock += ms;
      act(() => {
        const cb = callbacks.shift();
        cb?.(clock);
      });
    };

    advance(0);
    advance(250);
    expect(useEditorStore.getState().currentTime).toBeCloseTo(0.75, 5);
    advance(250);
    expect(useEditorStore.getState().currentTime).toBeCloseTo(0.5, 5);
    advance(250);
    expect(useEditorStore.getState().currentTime).toBeCloseTo(0.25, 5);

    unmount();
    rafSpy.mockRestore();
    cancelSpy.mockRestore();
  });

  it("guards missing requestAnimationFrame", () => {
    loadProject([makeClip({ duration: 2 })]);
    const originalRaf = window.requestAnimationFrame;
    const originalCancel = window.cancelAnimationFrame;
    // @ts-expect-error deliberately simulate an environment without rAF
    window.requestAnimationFrame = undefined;
    // @ts-expect-error deliberately simulate an environment without rAF
    window.cancelAnimationFrame = undefined;
    useEditorStore.getState().play();

    const { unmount } = render(<PreviewPanel />);
    expect(screen.getByTestId("preview-panel")).toBeInTheDocument();
    unmount();

    window.requestAnimationFrame = originalRaf;
    window.cancelAnimationFrame = originalCancel;
  });

  it("drags the selected active clip on the canvas to update x/y", () => {
    loadProject([
      makeClip({
        id: "motion-drag",
        kind: "motion_gfx",
        trackId: "track-motion",
        motionModule: "motion/kinetic-lower-third.ts",
        duration: 5,
      }),
    ]);
    useEditorStore.getState().selectClip("motion-drag");
    render(<VideoStage />);

    const canvas = screen.getByLabelText("Preview compositor canvas");
    // jsdom doesn't implement PointerEvent, so dispatch pointer-named
    // MouseEvents which carry clientX/clientY.
    fireEvent(
      canvas,
      new MouseEvent("pointerdown", {
        bubbles: true,
        clientX: 100,
        clientY: 100,
      })
    );
    fireEvent(
      canvas,
      new MouseEvent("pointermove", {
        bubbles: true,
        clientX: 140,
        clientY: 80,
      })
    );
    fireEvent(canvas, new MouseEvent("pointerup", { bubbles: true }));

    const clip = useEditorStore
      .getState()
      .manifest?.clips.find((entry) => entry.id === "motion-drag");
    expect(clip?.transform.x).toBeCloseTo(40, 5);
    expect(clip?.transform.y).toBeCloseTo(-20, 5);
  });
});

describe("ExportModal", () => {
  const manifest = () => makeManifest();

  it("renders nothing when closed and builds a default output path", () => {
    const { container } = render(
      <ExportModal open={false} onClose={vi.fn()} manifest={manifest()} />
    );
    expect(container).toBeEmptyDOMElement();
    expect(buildDefaultOutputPath(manifest())).toBe(
      "/tmp/project/exports/Test_Project.mp4"
    );
  });

  it("selects an output path via saveFileDialog and guards null results", async () => {
    render(<ExportModal open onClose={vi.fn()} manifest={manifest()} />);
    const input = screen.getByLabelText("Output path") as HTMLInputElement;
    expect(input.value).toBe("/tmp/project/exports/Test_Project.mp4");

    // Null dialog result leaves the path unchanged.
    mockSaveDialog.mockResolvedValueOnce(null);
    fireEvent.click(screen.getByRole("button", { name: "Browse" }));
    await waitFor(() => expect(mockSaveDialog).toHaveBeenCalledTimes(1));
    expect(input.value).toBe("/tmp/project/exports/Test_Project.mp4");

    mockSaveDialog.mockResolvedValueOnce("/tmp/custom-export.mp4");
    fireEvent.click(screen.getByRole("button", { name: "Browse" }));
    await waitFor(() => expect(input.value).toBe("/tmp/custom-export.mp4"));
    expect(mockSaveDialog).toHaveBeenLastCalledWith(
      expect.objectContaining({
        filters: [{ name: "MP4 Video", extensions: ["mp4"] }],
      })
    );
  });

  it("subscribes to progress, updates the bar, filters stale events and shows success", async () => {
    let progressHandler: ((payload: ExportProgress) => void) | null = null;
    const unlisten = vi.fn<() => void>();
    mockOnExportProgress.mockImplementation(async (handler) => {
      progressHandler = handler;
      return unlisten;
    });
    // Keep the export pending so we can drive progress events manually.
    mockExportVideo.mockImplementation(() => new Promise<string>(() => {}));

    render(<ExportModal open onClose={vi.fn()} manifest={manifest()} />);
    await waitFor(() => expect(progressHandler).not.toBeNull());

    // Events before an export starts are ignored.
    act(() => {
      progressHandler?.({
        percent: 10,
        currentTimeSec: 0.4,
        totalDurationSec: 4,
        status: "encoding",
        message: "Stale event",
      });
    });
    expect(screen.getByTestId("export-percent")).toHaveTextContent("0%");
    expect(screen.queryByText("Stale event")).not.toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "Start Export" }));
    await waitFor(() => expect(mockExportVideo).toHaveBeenCalledTimes(1));

    const request = mockExportVideo.mock.calls[0][0] as ExportRequest;
    expect(request.projectRoot).toBe("/tmp/project");
    expect(request.outputPath).toBe("/tmp/project/exports/Test_Project.mp4");
    expect(request.manifest.id).toBe("proj-export-test");
    expect(request.includeMotionOverlays).toBe(false);
    expect(request.crf).toBe(20);
    expect(request.overlayDir).toBeUndefined();

    act(() => {
      progressHandler?.({
        percent: 42,
        currentTimeSec: 1.68,
        totalDurationSec: 4,
        status: "encoding",
        message: "Encoding frame 42",
      });
    });
    expect(screen.getByTestId("export-percent")).toHaveTextContent("42%");
    expect(
      screen.getByRole("progressbar", { name: "Export progress" })
    ).toHaveAttribute("aria-valuenow", "42");
    expect(screen.getByTestId("export-status")).toHaveTextContent("Encoding");
    expect(screen.getByText("Encoding frame 42")).toBeInTheDocument();

    act(() => {
      progressHandler?.({
        percent: 100,
        currentTimeSec: 4,
        totalDurationSec: 4,
        status: "completed",
        message: "Finished",
        outputPath: "/tmp/project/exports/Test_Project.mp4",
      });
    });
    expect(screen.getByTestId("export-status")).toHaveTextContent("Completed");
    expect(screen.getByTestId("export-percent")).toHaveTextContent("100%");
    expect(screen.getByTestId("export-success-path")).toHaveTextContent(
      "/tmp/project/exports/Test_Project.mp4"
    );

    // Late events after completion are filtered out.
    act(() => {
      progressHandler?.({
        percent: 15,
        currentTimeSec: 0.6,
        totalDurationSec: 4,
        status: "encoding",
        message: "Late event",
      });
    });
    expect(screen.getByTestId("export-percent")).toHaveTextContent("100%");
    expect(screen.getByTestId("export-status")).toHaveTextContent("Completed");
  });

  it("shows an error alert when exportVideo rejects", async () => {
    mockExportVideo.mockRejectedValueOnce(new Error("FFmpeg not found on PATH"));

    render(<ExportModal open onClose={vi.fn()} manifest={manifest()} />);
    fireEvent.click(screen.getByRole("button", { name: "Start Export" }));

    await waitFor(() => {
      expect(screen.getByRole("alert")).toHaveTextContent(
        "FFmpeg not found on PATH"
      );
    });
    expect(screen.getByTestId("export-status")).toHaveTextContent("Failed");
    expect(mockExportVideo).toHaveBeenCalledTimes(1);
  });

  it("shows failed progress events as errors", async () => {
    let progressHandler: ((payload: ExportProgress) => void) | null = null;
    mockOnExportProgress.mockImplementation(async (handler) => {
      progressHandler = handler;
      return vi.fn<() => void>();
    });
    mockExportVideo.mockImplementation(() => new Promise<string>(() => {}));

    render(<ExportModal open onClose={vi.fn()} manifest={manifest()} />);
    await waitFor(() => expect(progressHandler).not.toBeNull());
    fireEvent.click(screen.getByRole("button", { name: "Start Export" }));
    await waitFor(() => expect(mockExportVideo).toHaveBeenCalledTimes(1));

    act(() => {
      progressHandler?.({
        percent: 12,
        currentTimeSec: 0.5,
        totalDurationSec: 4,
        status: "failed",
        message: "Disk full",
      });
    });
    expect(screen.getByRole("alert")).toHaveTextContent("Disk full");
    expect(screen.getByTestId("export-status")).toHaveTextContent("Failed");
    expect(screen.getByTestId("export-percent")).toHaveTextContent("12%");
  });

  it("blocks export with visible error and Retry when motion overlay pass fails, and cleans up temp overlay dir", async () => {
    const motionManifest = makeManifest([
      makeClip({
        id: "m1",
        kind: "motion_gfx",
        trackId: "track-motion",
        motionModule: "motion/kinetic-lower-third.ts",
        duration: 4,
      }),
    ]);

    render(
      <ExportModal
        open
        onClose={vi.fn()}
        manifest={motionManifest}
        motionSources={{
          "motion/kinetic-lower-third.ts":
            "export function render(ctx) { ctx.fillRect(0, 0, 10, 10); }",
        }}
      />
    );
    fireEvent.click(screen.getByRole("button", { name: "Start Export" }));

    // Canvas 2D is mocked null -> overlay render fails visibly and blocks FFmpeg export.
    await waitFor(() => {
      expect(screen.getByRole("alert")).toHaveTextContent(
        /Canvas 2D context is unavailable/i
      );
    });
    expect(mockExportVideo).not.toHaveBeenCalled();
    expect(screen.getByTestId("export-status")).toHaveTextContent("Failed");
    expect(screen.getByRole("button", { name: "Retry" })).toBeInTheDocument();
    expect(mockCreateOverlayDir).toHaveBeenCalledTimes(1);
    expect(mockCleanupOverlayDir).toHaveBeenCalledWith(
      expect.stringContaining("/tmp/project/.ai-editor/export_overlays/")
    );
  });

  it("surfaces missing motion-module errors visibly instead of exporting black", async () => {
    const motionManifest = makeManifest([
      makeClip({
        id: "m-missing",
        kind: "motion_gfx",
        trackId: "track-motion",
        motionModule: "motion/does-not-exist.ts",
        duration: 2,
      }),
    ]);

    render(<ExportModal open onClose={vi.fn()} manifest={motionManifest} />);
    fireEvent.click(screen.getByRole("button", { name: "Start Export" }));

    await waitFor(() => {
      expect(screen.getByRole("alert")).toHaveTextContent(
        /Missing motion module source.*does-not-exist\.ts/i
      );
    });
    expect(mockExportVideo).not.toHaveBeenCalled();
    expect(mockCleanupOverlayDir).toHaveBeenCalledTimes(1);
  });

  it("renders overlays asynchronously via canvas.toBlob, passes overlayDir, cleans up in finally, and never truncates at 3600 frames", async () => {
    const toDataUrlSpy = vi.spyOn(HTMLCanvasElement.prototype, "toDataURL");
    const pngBlob = new Blob([new Uint8Array([137, 80, 78, 71, 1, 2, 3, 4])], {
      type: "image/png",
    });
    const toBlobSpy = vi
      .spyOn(HTMLCanvasElement.prototype, "toBlob")
      .mockImplementation((callback) => {
        callback(pngBlob);
      });
    getContextSpy.mockRestore();
    const fakeCtx = {
      clearRect: vi.fn(),
      save: vi.fn(),
      restore: vi.fn(),
      translate: vi.fn(),
      rotate: vi.fn(),
      scale: vi.fn(),
      fillRect: vi.fn(),
      fillText: vi.fn(),
    } as unknown as CanvasRenderingContext2D;
    getContextSpy = vi
      .spyOn(HTMLCanvasElement.prototype, "getContext")
      .mockReturnValue(fakeCtx);

    const motionSources = {
      "motion/simple.ts":
        "export function render(ctx) { ctx.fillRect(0, 0, 10, 10); }",
    };

    try {
      const shortMotionManifest = makeManifest(
        [
          makeClip({
            id: "m-ok",
            kind: "motion_gfx",
            trackId: "track-motion",
            motionModule: "motion/simple.ts",
            duration: 0.2,
          }),
        ],
        { fps: 10 }
      );
      mockExportVideo.mockResolvedValueOnce("/tmp/project/exports/out.mp4");

      render(
        <ExportModal
          open
          onClose={vi.fn()}
          manifest={shortMotionManifest}
          motionSources={motionSources}
        />
      );
      fireEvent.click(screen.getByRole("button", { name: "Start Export" }));

      await waitFor(() => expect(mockExportVideo).toHaveBeenCalledTimes(1));
      expect(toDataUrlSpy).not.toHaveBeenCalled();
      expect(toBlobSpy).toHaveBeenCalled();
      expect(mockWriteOverlayFrameFile).toHaveBeenCalledTimes(2);
      const writtenArg = mockWriteOverlayFrameFile.mock.calls[0]?.[1];
      expect(writtenArg).toBeInstanceOf(Uint8Array);

      const request = mockExportVideo.mock.calls[0][0] as ExportRequest;
      expect(request.includeMotionOverlays).toBe(true);
      expect(request.overlayDir).toMatch(
        /^\/tmp\/project\/\.ai-editor\/export_overlays\//
      );
      await waitFor(() => {
        expect(mockCleanupOverlayDir).toHaveBeenCalledWith(request.overlayDir);
      });

      // Verify >3600 frames is NOT silently truncated when maxFrames is omitted,
      // and cancellation exits cleanly after the first frame.
      const longManifest = makeManifest(
        [
          makeClip({
            id: "m-long",
            kind: "motion_gfx",
            trackId: "track-motion",
            motionModule: "motion/simple.ts",
            duration: 121,
          }),
        ],
        { fps: 30 }
      );
      let reportedTotal = 0;
      let calls = 0;
      const cancelled = await generateMotionOverlayFrames({
        manifest: longManifest,
        motionSources,
        shouldCancel: () => calls >= 1,
        onFrameProgress: (_done, total) => {
          reportedTotal = total;
          calls += 1;
        },
      });
      expect(reportedTotal).toBe(3630);
      expect(cancelled.skipped).toBe(true);
      expect(cancelled.reason).toBe("Export cancelled");
      expect(cancelled.frames).toHaveLength(1);
    } finally {
      toDataUrlSpy.mockRestore();
      toBlobSpy.mockRestore();
    }
  });

  it("cleans up the progress listener on unmount and close", async () => {
    const unlistenOne = vi.fn<() => void>();
    mockOnExportProgress.mockImplementation(async () => unlistenOne);

    const first = render(
      <ExportModal open onClose={vi.fn()} manifest={manifest()} />
    );
    await waitFor(() => expect(mockOnExportProgress).toHaveBeenCalledTimes(1));
    first.unmount();
    expect(unlistenOne).toHaveBeenCalledTimes(1);

    const unlistenTwo = vi.fn<() => void>();
    mockOnExportProgress.mockImplementation(async () => unlistenTwo);
    const onClose = vi.fn();
    const second = render(
      <ExportModal open onClose={onClose} manifest={manifest()} />
    );
    await waitFor(() => expect(mockOnExportProgress).toHaveBeenCalledTimes(2));

    fireEvent.click(screen.getByRole("button", { name: "Close modal" }));
    expect(onClose).toHaveBeenCalledTimes(1);
    expect(unlistenTwo).toHaveBeenCalledTimes(1);

    second.rerender(
      <ExportModal open={false} onClose={onClose} manifest={manifest()} />
    );
    expect(unlistenTwo).toHaveBeenCalledTimes(1);
  });

  it("validates empty output path and CRF range", async () => {
    render(<ExportModal open onClose={vi.fn()} manifest={manifest()} />);

    const pathInput = screen.getByLabelText("Output path");
    fireEvent.change(pathInput, { target: { value: "   " } });
    fireEvent.click(screen.getByRole("button", { name: "Start Export" }));
    await waitFor(() => {
      expect(screen.getByRole("alert")).toHaveTextContent(
        /output file path/i
      );
    });
    expect(mockExportVideo).not.toHaveBeenCalled();

    fireEvent.change(pathInput, {
      target: { value: "/tmp/project/out.mp4" },
    });
    const crfInput = screen.getByLabelText("CRF");
    fireEvent.change(crfInput, { target: { value: "99" } });
    fireEvent.click(screen.getByRole("button", { name: "Start Export" }));
    await waitFor(() => {
      expect(screen.getByRole("alert")).toHaveTextContent(/CRF/i);
    });
    expect(mockExportVideo).not.toHaveBeenCalled();
  });

  it("cleans up the temp overlay directory when the user cancels mid-overlay render", async () => {
    const pngBlob = new Blob([new Uint8Array([137, 80, 78, 71, 9, 9])], {
      type: "image/png",
    });
    const toBlobSpy = vi
      .spyOn(HTMLCanvasElement.prototype, "toBlob")
      .mockImplementation((callback) => {
        callback(pngBlob);
      });
    getContextSpy.mockRestore();
    const fakeCtx = {
      clearRect: vi.fn(),
      save: vi.fn(),
      restore: vi.fn(),
      translate: vi.fn(),
      rotate: vi.fn(),
      scale: vi.fn(),
      fillRect: vi.fn(),
      fillText: vi.fn(),
    } as unknown as CanvasRenderingContext2D;
    getContextSpy = vi
      .spyOn(HTMLCanvasElement.prototype, "getContext")
      .mockReturnValue(fakeCtx);

    let resolveWrite!: () => void;
    mockWriteOverlayFrameFile.mockImplementationOnce(
      () =>
        new Promise<void>((resolve) => {
          resolveWrite = resolve;
        })
    );

    const onClose = vi.fn();
    try {
      const motionManifest = makeManifest(
        [
          makeClip({
            id: "m-cancel",
            kind: "motion_gfx",
            trackId: "track-motion",
            motionModule: "motion/simple.ts",
            duration: 1,
          }),
        ],
        { fps: 10 }
      );
      render(
        <ExportModal
          open
          onClose={onClose}
          manifest={motionManifest}
          motionSources={{
            "motion/simple.ts":
              "export function render(ctx) { ctx.fillRect(0, 0, 10, 10); }",
          }}
        />
      );
      fireEvent.click(screen.getByRole("button", { name: "Start Export" }));
      await waitFor(() =>
        expect(mockWriteOverlayFrameFile).toHaveBeenCalledTimes(1)
      );

      // Cancel mid-export and resolve pending write
      fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
      expect(onClose).toHaveBeenCalledTimes(1);
      resolveWrite();

      await waitFor(() => {
        expect(mockCleanupOverlayDir).toHaveBeenCalledWith(
          expect.stringContaining("/tmp/project/.ai-editor/export_overlays/")
        );
      });
      expect(mockExportVideo).not.toHaveBeenCalled();
    } finally {
      toBlobSpy.mockRestore();
    }
  });

  it("renders channel-track stripType:'motion' and metaClips motion children in drawMotionFrame and forwards createOverlayDir/cleanupOverlayDir through PreviewPanel", async () => {
    const channelTrack: Track = {
      id: "track-ch-5",
      kind: "channel",
      name: "Channel 5",
      muted: false,
      hidden: false,
      locked: false,
      order: 0,
      channel: 5,
    };
    const metaTrack: Track = {
      id: "track-ch-6",
      kind: "channel",
      name: "Channel 6",
      muted: false,
      hidden: false,
      locked: false,
      order: 1,
      channel: 6,
    };
    const hiddenTrack: Track = {
      id: "track-hidden",
      kind: "channel",
      name: "Hidden",
      muted: false,
      hidden: true,
      locked: false,
      order: 2,
      channel: 7,
    };

    const drawOrder: string[] = [];
    const motionManifest: ProjectManifest = {
      ...makeManifest([]),
      tracks: [channelTrack, metaTrack, hiddenTrack],
      clips: [
        makeClip({
          id: "ch-motion",
          trackId: "track-ch-5",
          kind: "channel",
          stripType: "motion",
          name: "Channel Title",
          motionModule: "motion/channel-title.ts",
          timelineStart: 0,
          duration: 4,
        }),
        makeClip({
          id: "meta-wrap",
          trackId: "track-ch-6",
          kind: "channel",
          stripType: "meta",
          name: "Meta Container",
          timelineStart: 1,
          duration: 3,
          metaClips: [
            makeClip({
              id: "meta-motion-child",
              trackId: "track-ch-5",
              kind: "channel",
              stripType: "motion",
              name: "Nested Badge",
              motionModule: "motion/meta-badge.ts",
              timelineStart: 0.5,
              duration: 2,
            }),
          ],
        }),
        makeClip({
          id: "hidden-motion",
          trackId: "track-hidden",
          kind: "channel",
          stripType: "motion",
          name: "Hidden Motion",
          motionModule: "motion/hidden.ts",
          timelineStart: 0,
          duration: 4,
        }),
      ],
    };

    const fillRectCalls: Array<[number, number, number, number]> = [];
    const fakeCtx = {
      clearRect: vi.fn(),
      save: vi.fn(),
      restore: vi.fn(),
      translate: vi.fn(),
      rotate: vi.fn(),
      scale: vi.fn(),
      fillRect: vi.fn((x: number, y: number, w: number, h: number) => {
        fillRectCalls.push([x, y, w, h]);
        drawOrder.push(`${x},${y}`);
      }),
      globalAlpha: 1,
    } as unknown as CanvasRenderingContext2D;

    const motionSources = {
      "motion/channel-title.ts":
        "export function render(ctx) { ctx.fillRect(10, 20, 100, 40); }",
      "motion/meta-badge.ts":
        "export function render(ctx) { ctx.fillRect(30, 40, 80, 30); }",
      "motion/hidden.ts":
        "export function render(ctx) { ctx.fillRect(999, 999, 50, 50); }",
    };

    // At t = 2.0s: ch-motion is active (ch 5), meta-wrap localTime=1.0s so meta-motion-child [0.5..2.5) is active (ch 6), hidden-motion is excluded.
    const diags = drawMotionFrame({
      ctx: fakeCtx,
      manifest: motionManifest,
      time: 2.0,
      motionSources,
      drawPlaceholders: false,
    });
    expect(diags.map((d) => d.clipId)).toEqual([
      "ch-motion",
      "meta-motion-child",
    ]);
    expect(diags.every((d) => d.ok)).toBe(true);
    expect(fillRectCalls).toEqual([
      [10, 20, 100, 40],
      [30, 40, 80, 30],
    ]);
    expect(drawOrder).toEqual(["10,20", "30,40"]);

    // Verify PreviewPanel forwards custom createOverlayDir / cleanupOverlayDir to ExportModal
    const customCreate = vi.fn(
      async (root: string, runId?: string) =>
        `${root}/.ai-editor/export_overlays/custom_${runId ?? "1"}`
    );
    const customCleanup = vi.fn(async () => {});
    const customWrite = vi.fn(async () => {});
    const pngBlob = new Blob([new Uint8Array([137, 80, 78, 71, 7, 8])], {
      type: "image/png",
    });
    const toBlobSpy = vi
      .spyOn(HTMLCanvasElement.prototype, "toBlob")
      .mockImplementation((cb) => cb(pngBlob));
    getContextSpy.mockRestore();
    getContextSpy = vi
      .spyOn(HTMLCanvasElement.prototype, "getContext")
      .mockReturnValue(fakeCtx);
    mockExportVideo.mockResolvedValueOnce("/tmp/project/exports/ch.mp4");

    try {
      const shortChannelManifest: ProjectManifest = {
        ...motionManifest,
        fps: 5,
        clips: [
          makeClip({
            id: "ch-short",
            trackId: "track-ch-5",
            kind: "channel",
            stripType: "motion",
            name: "Channel Title",
            motionModule: "motion/channel-title.ts",
            timelineStart: 0,
            duration: 0.4,
          }),
        ],
      };
      render(
        <PreviewPanel
          manifest={shortChannelManifest}
          motionSources={motionSources}
          createOverlayDir={customCreate}
          writeOverlayFrame={customWrite}
          cleanupOverlayDir={customCleanup}
        />
      );
      fireEvent.click(screen.getByRole("button", { name: "Export" }));
      fireEvent.click(screen.getByRole("button", { name: "Start Export" }));
      await waitFor(() => expect(mockExportVideo).toHaveBeenCalledTimes(1));
      expect(customCreate).toHaveBeenCalledTimes(1);
      expect(customWrite).toHaveBeenCalledTimes(2);
      await waitFor(() => expect(customCleanup).toHaveBeenCalledTimes(1));
    } finally {
      toBlobSpy.mockRestore();
    }
  });
});

describe("VideoStage Select Object marquee tool (Task 2D)", () => {
  it("shows crosshair cursor, draws marquee, selects topmost visual clip, clears on miss, and cancels on Escape", () => {
    loadProject(
      [
        makeClip({
          id: "bg-clip",
          trackId: "track-acut",
          kind: "a_cut",
          name: "Interview",
          timelineStart: 0,
          duration: 5,
          transform: { x: 0, y: 0, scale: 0.4, rotation: 0, opacity: 1 },
        }),
        makeClip({
          id: "motion-title",
          trackId: "track-motion",
          kind: "motion_gfx",
          stripType: "motion",
          name: "Kinetic Title",
          motionModule: "motion/title.ts",
          timelineStart: 0,
          duration: 5,
          transform: { x: 0, y: 0, scale: 0.3, rotation: 0, opacity: 1 },
        }),
      ],
      { width: 1920, height: 1080 }
    );
    useEditorStore.getState().setToolMode("box_select");
    render(<VideoStage />);

    const canvas = screen.getByTestId("preview-canvas");
    expect(canvas.style.cursor).toBe("crosshair");
    canvas.getBoundingClientRect = () =>
      ({
        left: 0,
        top: 0,
        right: 960,
        bottom: 540,
        width: 960,
        height: 540,
        x: 0,
        y: 0,
        toJSON: () => ({}),
      }) as DOMRect;

    // Start marquee drag across center -> renders marquee box & selects topmost motion clip
    fireEvent.mouseDown(canvas, { clientX: 400, clientY: 200 });
    fireEvent.mouseMove(window, { clientX: 520, clientY: 320 });
    expect(screen.getByTestId("preview-marquee-box")).toBeInTheDocument();
    fireEvent.mouseUp(window, { clientX: 520, clientY: 320 });

    expect(screen.queryByTestId("preview-marquee-box")).not.toBeInTheDocument();
    expect(useEditorStore.getState().selectedClipIds).toEqual(["motion-title"]);
    expect(useEditorStore.getState().selectedObject).toMatchObject({
      clipId: "motion-title",
      name: "Kinetic Title",
      stripType: "motion",
      trackId: "track-motion",
      motionModule: "motion/title.ts",
    });
    // Tool stays active until switched
    expect(useEditorStore.getState().toolMode).toBe("box_select");

    // Pressing Escape mid-marquee cancels without clearing selection
    fireEvent.mouseDown(canvas, { clientX: 10, clientY: 10 });
    fireEvent.mouseMove(window, { clientX: 40, clientY: 40 });
    expect(screen.getByTestId("preview-marquee-box")).toBeInTheDocument();
    fireEvent.keyDown(window, { key: "Escape" });
    expect(screen.queryByTestId("preview-marquee-box")).not.toBeInTheDocument();
    expect(useEditorStore.getState().selectedObject?.clipId).toBe(
      "motion-title"
    );

    // Dragging on empty corner misses all scaled clips -> clears both selection & selectedObject
    fireEvent.mouseDown(canvas, { clientX: 5, clientY: 5 });
    fireEvent.mouseMove(window, { clientX: 25, clientY: 25 });
    fireEvent.mouseUp(window, { clientX: 25, clientY: 25 });
    expect(useEditorStore.getState().selectedClipIds).toEqual([]);
    expect(useEditorStore.getState().selectedObject).toBeNull();
  });

  it("ignores right-click / middle-click in Select Object mode and releases pointer capture on Escape cancel", () => {
    loadProject(
      [
        makeClip({
          id: "motion-target",
          trackId: "track-motion",
          kind: "motion_gfx",
          stripType: "motion",
          name: "Target",
          timelineStart: 0,
          duration: 5,
        }),
      ],
      { width: 1920, height: 1080 }
    );
    useEditorStore.getState().setToolMode("box_select");
    render(<VideoStage />);

    const canvas = screen.getByTestId("preview-canvas") as HTMLCanvasElement;
    canvas.getBoundingClientRect = () =>
      ({
        left: 0,
        top: 0,
        right: 960,
        bottom: 540,
        width: 960,
        height: 540,
        x: 0,
        y: 0,
        toJSON: () => ({}),
      }) as DOMRect;

    const setCaptureSpy = vi.fn();
    const releaseCaptureSpy = vi.fn();
    const hasCaptureSpy = vi.fn(() => true);
    canvas.setPointerCapture = setCaptureSpy;
    canvas.releasePointerCapture = releaseCaptureSpy;
    canvas.hasPointerCapture = hasCaptureSpy;

    // Right-click and middle-click must NOT start a marquee
    fireEvent.mouseDown(canvas, { button: 2, clientX: 200, clientY: 200 });
    fireEvent.mouseMove(window, { clientX: 400, clientY: 300 });
    expect(screen.queryByTestId("preview-marquee-box")).not.toBeInTheDocument();

    fireEvent.mouseDown(canvas, { button: 1, clientX: 200, clientY: 200 });
    fireEvent.mouseMove(window, { clientX: 400, clientY: 300 });
    expect(screen.queryByTestId("preview-marquee-box")).not.toBeInTheDocument();

    // Primary-button pointerdown captures pointer; Escape cancels and releases capture
    const ptrDown = new MouseEvent("pointerdown", {
      bubbles: true,
      button: 0,
      clientX: 100,
      clientY: 100,
    });
    Object.defineProperty(ptrDown, "pointerId", { value: 7 });
    fireEvent(canvas, ptrDown);
    expect(setCaptureSpy).toHaveBeenCalledWith(7);
    expect(screen.getByTestId("preview-marquee-box")).toBeInTheDocument();

    fireEvent.keyDown(window, { key: "Escape" });
    expect(screen.queryByTestId("preview-marquee-box")).not.toBeInTheDocument();
    expect(releaseCaptureSpy).toHaveBeenCalledWith(7);
  });
});

describe("VideoStage direct manipulation (Round 1 regressions)", () => {
  it("commits exactly ONE undo entry for multi-move drag & scale, guards locked clips, and positions handles on transformed bounds", () => {
    loadProject(
      [
        makeClip({
          id: "c-bottom",
          trackId: "track-acut",
          kind: "a_cut",
          timelineStart: 0,
          duration: 5,
          transform: { x: 0, y: 0, scale: 0.5, rotation: 0, opacity: 1 },
        }),
        makeClip({
          id: "c-top",
          trackId: "track-bcut",
          kind: "b_cut",
          timelineStart: 0,
          duration: 5,
          transform: { x: 0, y: 0, scale: 0.5, rotation: 0, opacity: 1 },
        }),
      ],
      { width: 1920, height: 1080 }
    );
    useEditorStore.getState().selectClip("c-bottom");
    render(<VideoStage showOverlays />);

    // Scale handles are positioned around the 50%-scaled clip bounds (25%..75%), not outer corners!
    const nw = screen.getByTestId("scale-handle-nw");
    const se = screen.getByTestId("scale-handle-se");
    expect(nw.style.left).toBe("25%");
    expect(nw.style.top).toBe("25%");
    expect(se.style.left).toBe("75%");
    expect(se.style.top).toBe("75%");

    // Multi-step drag on canvas hits topmost channel (c-top) and commits ONE undo entry
    const canvas = screen.getByTestId("preview-canvas");
    canvas.getBoundingClientRect = () =>
      ({
        left: 0,
        top: 0,
        right: 960,
        bottom: 540,
        width: 960,
        height: 540,
        x: 0,
        y: 0,
        toJSON: () => ({}),
      }) as DOMRect;

    const historyBefore = useEditorStore.getState().history.past.length;
    fireEvent.mouseDown(canvas, { clientX: 480, clientY: 270 });
    expect(useEditorStore.getState().selectedClipIds).toEqual(["c-top"]);
    fireEvent.mouseMove(window, { clientX: 490, clientY: 275 });
    fireEvent.mouseMove(window, { clientX: 500, clientY: 280 });
    fireEvent.mouseMove(window, { clientX: 520, clientY: 290 });
    // Nothing committed to Undo history yet during drag
    expect(useEditorStore.getState().history.past.length).toBe(historyBefore);
    fireEvent.mouseUp(window);
    expect(useEditorStore.getState().history.past.length).toBe(
      historyBefore + 1
    );
    const movedTop = useEditorStore
      .getState()
      .manifest?.clips.find((c) => c.id === "c-top");
    expect(movedTop?.transform.x).toBe(80);
    expect(movedTop?.transform.y).toBe(40);

    // Multi-step scale handle commits ONE undo entry on pointerup
    const historyBeforeScale = useEditorStore.getState().history.past.length;
    const seHandle = screen.getByTestId("scale-handle-se");
    fireEvent.pointerDown(seHandle, { clientX: 500, clientY: 300 });
    fireEvent.pointerMove(window, { clientX: 520, clientY: 320 });
    fireEvent.pointerMove(window, { clientX: 565, clientY: 365 });
    expect(useEditorStore.getState().history.past.length).toBe(
      historyBeforeScale
    );
    fireEvent.pointerUp(window);
    expect(useEditorStore.getState().history.past.length).toBe(
      historyBeforeScale + 1
    );

    // Locking the clip hides scale handles and prevents dragging
    act(() => {
      useEditorStore.getState().setClipLocked("c-top", true);
    });
    expect(
      screen.queryByTestId("preview-transform-handles")
    ).not.toBeInTheDocument();
    const xBeforeLockedDrag = useEditorStore
      .getState()
      .manifest?.clips.find((c) => c.id === "c-top")?.transform.x;
    fireEvent.mouseDown(canvas, { clientX: 480, clientY: 270 });
    fireEvent.mouseMove(window, { clientX: 600, clientY: 350 });
    fireEvent.mouseUp(window);
    const xAfterLockedDrag = useEditorStore
      .getState()
      .manifest?.clips.find((c) => c.id === "c-top")?.transform.x;
    expect(xAfterLockedDrag).toBe(xBeforeLockedDrag);
  });
});

describe("VideoStage audio & media playback sync", () => {
  function attachControllableMedia(el: HTMLMediaElement) {
    let ct = 0;
    let paused = true;
    let readyState = 4;
    let seeking = false;
    let playbackRate = 1;
    const seekCalls: number[] = [];

    Object.defineProperty(el, "readyState", {
      get: () => readyState,
      set: (v: number) => {
        readyState = v;
      },
      configurable: true,
    });
    Object.defineProperty(el, "paused", {
      get: () => paused,
      set: (v: boolean) => {
        paused = v;
      },
      configurable: true,
    });
    Object.defineProperty(el, "seeking", {
      get: () => seeking,
      set: (v: boolean) => {
        seeking = v;
      },
      configurable: true,
    });
    Object.defineProperty(el, "currentTime", {
      get: () => ct,
      set: (v: number) => {
        seekCalls.push(v);
        ct = v;
      },
      configurable: true,
    });
    Object.defineProperty(el, "playbackRate", {
      get: () => playbackRate,
      set: (v: number) => {
        playbackRate = v;
      },
      configurable: true,
    });

    const playSpy = vi.fn(() => {
      paused = false;
      return Promise.resolve();
    });
    const pauseSpy = vi.fn(() => {
      paused = true;
    });
    el.play = playSpy;
    el.pause = pauseSpy;

    return {
      seekCalls,
      playSpy,
      pauseSpy,
      setCurrentTimeRaw: (v: number) => {
        ct = v;
      },
      setSeeking: (v: boolean) => {
        seeking = v;
      },
      setPaused: (v: boolean) => {
        paused = v;
      },
      getPlaybackRate: () => playbackRate,
    };
  }

  it("does not seek-thrash video/audio during active playback when media clock lags within drift tolerance", () => {
    // Prevent real rAF loop from racing with controlled ticks.
    const rafSpy = vi
      .spyOn(window, "requestAnimationFrame")
      .mockImplementation(() => 1);
    const cancelSpy = vi
      .spyOn(window, "cancelAnimationFrame")
      .mockImplementation(() => {});

    try {
      loadProject([
        makeClip({
          id: "vid-1",
          kind: "a_cut",
          stripType: "movie",
          trackId: "track-acut",
          sourcePath: "/media/interview.mp4",
          duration: 10,
        }),
        makeClip({
          id: "aud-1",
          kind: "voice",
          stripType: "sound",
          trackId: "track-voice",
          sourcePath: "/media/voice.wav",
          duration: 10,
        }),
      ]);

      render(<VideoStage />);
      const video = screen.getByTestId("video-layer-vid-1") as HTMLVideoElement;
      const audio = screen.getByTestId("audio-layer-aud-1") as HTMLAudioElement;
      const vCtrl = attachControllableMedia(video);
      const aCtrl = attachControllableMedia(audio);

      // Start playback at t = 0.
      act(() => {
        useEditorStore.getState().play();
      });
      expect(vCtrl.playSpy).toHaveBeenCalledTimes(1);
      expect(aCtrl.playSpy).toHaveBeenCalledTimes(1);
      expect(vCtrl.seekCalls).toEqual([]);
      expect(aCtrl.seekCalls).toEqual([]);

      // Simulate natural WebKitGTK/GStreamer startup & audio-clock latency (~150ms lag).
      for (const [tl, mediaCt] of [
        [0.06, 0.0],
        [0.12, 0.0],
        [0.18, 0.03],
        [0.24, 0.09],
        [0.30, 0.16],
      ] as const) {
        vCtrl.setCurrentTimeRaw(mediaCt);
        aCtrl.setCurrentTimeRaw(mediaCt);
        act(() => {
          useEditorStore.getState().setCurrentTime(tl);
        });
      }

      // Neither video nor audio should be flushed by repeated seeks!
      expect(vCtrl.seekCalls).toEqual([]);
      expect(aCtrl.seekCalls).toEqual([]);
    } finally {
      rafSpy.mockRestore();
      cancelSpy.mockRestore();
    }
  });

  it("never seeks while element.seeking is already true during playback, and seeks once on explicit large jumps", () => {
    const rafSpy = vi
      .spyOn(window, "requestAnimationFrame")
      .mockImplementation(() => 1);
    const cancelSpy = vi
      .spyOn(window, "cancelAnimationFrame")
      .mockImplementation(() => {});

    try {
      loadProject([
        makeClip({
          id: "vid-seek",
          kind: "a_cut",
          stripType: "movie",
          trackId: "track-acut",
          sourcePath: "/media/interview.mp4",
          duration: 10,
        }),
      ]);
      render(<VideoStage />);
      const video = screen.getByTestId("video-layer-vid-seek") as HTMLVideoElement;
      const vCtrl = attachControllableMedia(video);

      act(() => {
        useEditorStore.getState().play();
      });
      vCtrl.seekCalls.length = 0;

      // While a seek is in flight, advancing the timeline must not abort/re-seek.
      vCtrl.setSeeking(true);
      act(() => {
        useEditorStore.getState().setCurrentTime(2.0);
      });
      expect(vCtrl.seekCalls).toEqual([]);

      // Once not seeking, a discontinuous jump (e.g. clicking ruler to t=5s) seeks cleanly once.
      vCtrl.setSeeking(false);
      act(() => {
        useEditorStore.getState().setCurrentTime(5.0);
      });
      expect(vCtrl.seekCalls).toEqual([5.0]);
    } finally {
      rafSpy.mockRestore();
      cancelSpy.mockRestore();
    }
  });

  it("syncs playbackRate from store and guards overlapping play() calls while pending", () => {
    const rafSpy = vi
      .spyOn(window, "requestAnimationFrame")
      .mockImplementation(() => 1);
    const cancelSpy = vi
      .spyOn(window, "cancelAnimationFrame")
      .mockImplementation(() => {});

    try {
      loadProject([
        makeClip({
          id: "vid-rate",
          kind: "a_cut",
          stripType: "movie",
          trackId: "track-acut",
          sourcePath: "/media/interview.mp4",
          duration: 10,
        }),
        makeClip({
          id: "aud-rate",
          kind: "voice",
          stripType: "sound",
          trackId: "track-voice",
          sourcePath: "/media/voice.wav",
          duration: 10,
        }),
      ]);
      render(<VideoStage />);
      const video = screen.getByTestId("video-layer-vid-rate") as HTMLVideoElement;
      const audio = screen.getByTestId("audio-layer-aud-rate") as HTMLAudioElement;
      const vCtrl = attachControllableMedia(video);
      const aCtrl = attachControllableMedia(audio);

      // Keep play() pending to verify we don't spam overlapping play() calls.
      let resolveVideoPlay: () => void = () => {};
      video.play = vi.fn(
        () =>
          new Promise<void>((resolve) => {
            resolveVideoPlay = resolve;
          })
      );

      act(() => {
        useEditorStore.getState().setPlaybackRate(2);
        useEditorStore.getState().play();
      });

      expect(vCtrl.getPlaybackRate()).toBe(2);
      expect(aCtrl.getPlaybackRate()).toBe(2);
      expect(video.play).toHaveBeenCalledTimes(1);

      // Additional ticks while play() is still pending should not call play() again.
      act(() => {
        useEditorStore.getState().setCurrentTime(0.05);
      });
      act(() => {
        useEditorStore.getState().setCurrentTime(0.1);
      });
      expect(video.play).toHaveBeenCalledTimes(1);

      resolveVideoPlay();
    } finally {
      rafSpy.mockRestore();
      cancelSpy.mockRestore();
    }
  });

  it("resolves relative clip sourcePath against an absolute manifest rootDir", () => {
    loadProject(
      [
        makeClip({
          id: "rel-vid",
          kind: "a_cut",
          stripType: "movie",
          trackId: "track-acut",
          sourcePath: "assets/a-cut/clip.mp4",
          duration: 4,
        }),
        makeClip({
          id: "rel-aud",
          kind: "voice",
          stripType: "sound",
          trackId: "track-voice",
          sourcePath: "assets/voice/narration.wav",
          duration: 4,
        }),
      ],
      { rootDir: "/tmp/my-project" }
    );
    render(<VideoStage />);

    expect(screen.getByTestId("video-layer-rel-vid")).toHaveAttribute(
      "src",
      "/tmp/my-project/assets/a-cut/clip.mp4"
    );
    expect(screen.getByTestId("audio-layer-rel-aud")).toHaveAttribute(
      "src",
      "/tmp/my-project/assets/voice/narration.wav"
    );
  });
});
