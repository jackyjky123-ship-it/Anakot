import "@testing-library/jest-dom/vitest";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { openFileDialog } from "../../../lib/tauriBridge";
import { useEditorStore } from "../../../store/useEditorStore";
import { createDemoManifest } from "../../../templates/demoProject";
import { LeftAssetsRail } from "../LeftAssetsRail";

vi.mock("../../../lib/tauriBridge", async (importOriginal) => {
  const actual =
    await importOriginal<typeof import("../../../lib/tauriBridge")>();
  return {
    ...actual,
    openFileDialog: vi.fn(),
  };
});

const mockedOpenFileDialog = vi.mocked(openFileDialog);

describe("LeftAssetsRail (Media Bin, Text, Templates, Voice)", () => {
  beforeEach(() => {
    useEditorStore.getState().reset();
    useEditorStore.getState().loadProject(createDemoManifest());
    mockedOpenFileDialog.mockReset();
  });

  afterEach(() => {
    cleanup();
    useEditorStore.getState().reset();
    vi.restoreAllMocks();
  });

  it("imports media into the Media Bin and inserts it at the playhead", async () => {
    const onNotify = vi.fn();
    mockedOpenFileDialog.mockResolvedValueOnce("/tmp/intro-clip.mp4");
    render(<LeftAssetsRail onOpenSpeech={vi.fn()} onNotify={onNotify} />);

    fireEvent.click(screen.getByRole("button", { name: /Import Media/i }));

    await waitFor(() => {
      expect(screen.getByText("intro-clip.mp4")).toBeInTheDocument();
    });

    const beforeCount = useEditorStore.getState().manifest?.clips.length ?? 0;
    useEditorStore.getState().setCurrentTime(2.5);

    fireEvent.click(
      screen.getByRole("button", {
        name: "Insert intro-clip.mp4 at playhead",
      })
    );

    const clips = useEditorStore.getState().manifest?.clips ?? [];
    expect(clips.length).toBe(beforeCount + 1);
    const added = clips[clips.length - 1];
    expect(added.timelineStart).toBeCloseTo(2.5);
  });

  it("adds styled Text presets at playhead and focuses the Inspector tab", () => {
    const onNotify = vi.fn();
    render(<LeftAssetsRail onOpenSpeech={vi.fn()} onNotify={onNotify} />);

    fireEvent.click(screen.getByRole("tab", { name: "Text" }));
    expect(screen.getByTestId("text-presets-tab")).toBeInTheDocument();

    const before = useEditorStore.getState().manifest?.clips.length ?? 0;
    fireEvent.click(screen.getByRole("button", { name: "Add Heading" }));

    const state = useEditorStore.getState();
    expect(state.manifest?.clips.length).toBe(before + 1);
    expect(state.rightPanelTab).toBe("inspector");
    const added = state.manifest?.clips[state.manifest.clips.length - 1];
    expect(added?.stripType).toBe("text");
    expect(added?.name).toBe("Heading");
  });

  it("inserts templates onto Motion GFX and sends Ask AI prompts to AI Chat", () => {
    render(<LeftAssetsRail onOpenSpeech={vi.fn()} />);

    fireEvent.click(screen.getByRole("tab", { name: "Templates" }));
    expect(screen.getByTestId("templates-tab")).toBeInTheDocument();

    const before = useEditorStore.getState().manifest?.clips.length ?? 0;
    fireEvent.click(
      screen.getByRole("button", {
        name: "Add Kinetic Lower Third to timeline",
      })
    );
    expect(useEditorStore.getState().manifest?.clips.length).toBe(before + 1);

    fireEvent.click(
      screen.getByRole("button", {
        name: "Ask AI to customize Kinetic Lower Third",
      })
    );
    expect(useEditorStore.getState().rightPanelTab).toBe("chat");
    expect(useEditorStore.getState().pendingAiPrompt?.text).toContain(
      "Kinetic Lower Third"
    );
  });

  it("opens the Gemini TTS Speech modal from the Voice tab", () => {
    const onOpenSpeech = vi.fn();
    render(<LeftAssetsRail onOpenSpeech={onOpenSpeech} />);

    fireEvent.click(screen.getByRole("tab", { name: "Voice" }));
    expect(screen.getByTestId("voice-tab")).toBeInTheDocument();

    fireEvent.click(
      screen.getByRole("button", { name: /Generate Speech \(TTS\)/i })
    );
    expect(onOpenSpeech).toHaveBeenCalledTimes(1);
  });
});
