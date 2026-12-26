import "@testing-library/jest-dom/vitest";
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { layoutText } from "../../../engine/compositor";
import {
  importMedia,
  openFileDialog,
  ttsGetApiKeyStatus,
} from "../../../lib/tauriBridge";
import {
  useEditorStore,
  type TextPresetKind,
} from "../../../store/useEditorStore";
import { createDemoManifest } from "../../../templates/demoProject";
import { LeftAssetsRail } from "../LeftAssetsRail";
import {
  AI_VOICEOVER_STARTER_PROMPT,
  TTS_KEY_UPDATED_EVENT,
} from "../VoiceTab";

vi.mock("../../../lib/tauriBridge", async (importOriginal) => {
  const actual =
    await importOriginal<typeof import("../../../lib/tauriBridge")>();
  return {
    ...actual,
    openFileDialog: vi.fn(),
    importMedia: vi.fn(actual.importMedia),
    ttsGetApiKeyStatus: vi.fn(async () => ({
      configured: false,
      source: "none" as const,
    })),
  };
});

const mockedOpenFileDialog = vi.mocked(openFileDialog);
const mockedImportMedia = vi.mocked(importMedia);
const mockedTtsGetApiKeyStatus = vi.mocked(ttsGetApiKeyStatus);

describe("LeftAssetsRail (Media Bin, Text, Templates, Voice)", () => {
  beforeEach(() => {
    useEditorStore.getState().reset();
    useEditorStore.getState().loadProject(createDemoManifest());
    mockedOpenFileDialog.mockReset();
    mockedImportMedia.mockReset();
    mockedTtsGetApiKeyStatus.mockReset();
    mockedTtsGetApiKeyStatus.mockResolvedValue({
      configured: false,
      source: "none",
    });
    mockedImportMedia.mockImplementation(async (_root, sourcePath, targetKind) => ({
      assetPath: sourcePath,
      relativePath: `assets/${targetKind}/${sourcePath.split(/[\\/]/).pop() || "media.mp4"}`,
      fileName: sourcePath.split(/[\\/]/).pop() || "media.mp4",
      kind: targetKind,
      duration: 5.0,
      width: targetKind === "voice" ? undefined : 1920,
      height: targetKind === "voice" ? undefined : 1080,
      fps: targetKind === "voice" ? undefined : 30,
      hasAudio: true,
      hasVideo: targetKind !== "voice",
    }));
  });

  afterEach(() => {
    cleanup();
    useEditorStore.getState().reset();
    vi.restoreAllMocks();
  });

  it("imports media into the Media Bin, routes audio to Voice track, and inserts video at playhead", async () => {
    const onNotify = vi.fn();
    mockedOpenFileDialog.mockResolvedValueOnce([
      "/tmp/intro-clip.mp4",
      "/tmp/narration.wav",
    ]);
    render(<LeftAssetsRail onOpenSpeech={vi.fn()} onNotify={onNotify} />);

    fireEvent.click(screen.getByRole("button", { name: /Import Media/i }));

    await waitFor(() => {
      expect(screen.getByText("intro-clip.mp4")).toBeInTheDocument();
      expect(screen.getByText("narration.wav")).toBeInTheDocument();
    });

    const beforeCount = useEditorStore.getState().manifest?.clips.length ?? 0;
    useEditorStore.getState().setCurrentTime(2.5);

    fireEvent.click(
      screen.getByRole("button", {
        name: "Insert intro-clip.mp4 at playhead",
      })
    );
    let clips = useEditorStore.getState().manifest?.clips ?? [];
    expect(clips.length).toBe(beforeCount + 1);
    expect(clips[clips.length - 1].timelineStart).toBeCloseTo(2.5);

    // Sound assets route to an unlocked voice track
    fireEvent.click(
      screen.getByRole("button", {
        name: "Insert narration.wav at playhead",
      })
    );
    clips = useEditorStore.getState().manifest?.clips ?? [];
    const soundClip = clips[clips.length - 1];
    const soundTrack = useEditorStore
      .getState()
      .manifest?.tracks.find((t) => t.id === soundClip.trackId);
    expect(soundTrack?.kind).toBe("voice");
  });

  it("surfaces media import failures with a clear alert instead of silently failing", async () => {
    const onNotify = vi.fn();
    mockedOpenFileDialog.mockResolvedValueOnce("/tmp/corrupt.mp4");
    mockedImportMedia.mockRejectedValueOnce(new Error("Unsupported codec"));

    render(<LeftAssetsRail onOpenSpeech={vi.fn()} onNotify={onNotify} />);
    fireEvent.click(screen.getByRole("button", { name: /Import Media/i }));

    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Unsupported codec"
    );
    expect(onNotify).toHaveBeenCalledWith("Unsupported codec", true);
  });

  it("keeps ALL 4 Text presets visibly inside [0, frameHeight] title-safe bounds", () => {
    const onNotify = vi.fn();
    render(<LeftAssetsRail onOpenSpeech={vi.fn()} onNotify={onNotify} />);

    fireEvent.click(screen.getByRole("tab", { name: "Text" }));
    expect(screen.getByTestId("text-presets-tab")).toBeInTheDocument();

    const frameHeight = 1080;
    const frameWidth = 1920;
    const presets: TextPresetKind[] = [
      "heading",
      "caption",
      "lower_third",
      "callout",
    ];

    for (const preset of presets) {
      const clip = useEditorStore.getState().addTextPreset(preset);
      expect(clip).not.toBeNull();
      const layout = layoutText({
        frameWidth,
        frameHeight,
        text: clip!.text,
      });
      const firstLineY = layout.lines[0].y + clip!.transform.y;
      const lastLineBottom =
        layout.lines[layout.lines.length - 1].y +
        layout.lineHeight +
        clip!.transform.y;
      expect(firstLineY).toBeGreaterThanOrEqual(0);
      expect(lastLineBottom).toBeLessThanOrEqual(frameHeight);
    }

    fireEvent.click(screen.getByRole("button", { name: "Add Heading" }));
    expect(useEditorStore.getState().rightPanelTab).toBe("inspector");
    expect(useEditorStore.getState().rightPanelOpenNonce).toBeGreaterThan(0);
  });

  it("inserts templates onto unlocked track with valid hex color when Motion GFX is locked, and sends Ask AI prompts", () => {
    // Lock the existing motion_gfx track first
    useEditorStore.getState().commit((draft) => ({
      ...draft,
      tracks: draft.tracks.map((t) =>
        t.kind === "motion_gfx" ? { ...t, locked: true } : t
      ),
    }));

    const onNotify = vi.fn();
    render(<LeftAssetsRail onOpenSpeech={vi.fn()} onNotify={onNotify} />);

    fireEvent.click(screen.getByRole("tab", { name: "Templates" }));
    expect(screen.getByTestId("templates-tab")).toBeInTheDocument();

    const before = useEditorStore.getState().manifest?.clips.length ?? 0;
    fireEvent.click(
      screen.getByRole("button", {
        name: "Add Kinetic Lower Third to timeline",
      })
    );

    const manifest = useEditorStore.getState().manifest!;
    expect(manifest.clips.length).toBe(before + 1);
    const added = manifest.clips[manifest.clips.length - 1];
    const targetTrack = manifest.tracks.find((t) => t.id === added.trackId);
    expect(targetTrack).toBeDefined();
    expect(targetTrack?.locked).toBe(false);
    expect(added.color).toMatch(/^#[0-9a-fA-F]{6}$/);
    expect(added.color).not.toContain("var(");
    // Channels stay unique and normalized
    const channels = manifest.tracks.map((t) => t.channel);
    expect(new Set(channels).size).toBe(channels.length);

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

  it("opens the Gemini TTS Speech modal from the Voice tab and shows unconfigured key prompt", async () => {
    const onOpenSpeech = vi.fn();
    mockedTtsGetApiKeyStatus.mockResolvedValueOnce({
      configured: false,
      source: "none",
    });
    render(<LeftAssetsRail onOpenSpeech={onOpenSpeech} />);

    fireEvent.click(screen.getByRole("tab", { name: "Voice" }));
    expect(screen.getByTestId("voice-tab")).toBeInTheDocument();

    expect(
      await screen.findByText(
        /Add your Gemini API key in Speech Settings to enable manual & AI voiceovers\./i
      )
    ).toBeInTheDocument();

    fireEvent.click(
      screen.getByRole("button", { name: /Generate Speech \(TTS\)/i })
    );
    expect(onOpenSpeech).toHaveBeenCalledTimes(1);
  });

  it("shows Gemini TTS Ready badge when configured, never leaks raw or masked API keys, and refreshes on update event", async () => {
    mockedTtsGetApiKeyStatus
      .mockResolvedValueOnce({
        configured: false,
        source: "none",
      })
      .mockResolvedValueOnce({
        configured: true,
        source: "secrets_file",
        maskedKey: "AIzaSySuperSecret9999",
      });

    render(<LeftAssetsRail onOpenSpeech={vi.fn()} />);
    fireEvent.click(screen.getByRole("tab", { name: "Voice" }));

    expect(
      await screen.findByText(/Add your Gemini API key in Speech Settings/i)
    ).toBeInTheDocument();

    // Simulate SpeechModal saving the API key
    act(() => {
      window.dispatchEvent(new CustomEvent(TTS_KEY_UPDATED_EVENT));
    });

    expect(
      await screen.findByText("Gemini TTS Ready — shared with AI Assistant")
    ).toBeInTheDocument();
    expect(
      screen.getByText(
        "Your API key stays encrypted/local and is never exposed to AI prompts."
      )
    ).toBeInTheDocument();

    // Zero raw/masked API key leak in DOM
    const voiceTabText = screen.getByTestId("voice-tab").textContent ?? "";
    expect(voiceTabText).not.toContain("AIza");
    expect(voiceTabText).not.toContain("SuperSecret");
  });

  it("triggers requestAiPrompt when clicking Ask AI to Generate Voiceover without exposing any key", async () => {
    mockedTtsGetApiKeyStatus.mockResolvedValueOnce({
      configured: true,
      source: "env",
      maskedKey: "AIza...1234",
    });

    render(<LeftAssetsRail onOpenSpeech={vi.fn()} />);
    fireEvent.click(screen.getByRole("tab", { name: "Voice" }));

    await screen.findByText("Gemini TTS Ready — shared with AI Assistant");

    const beforeNonce = useEditorStore.getState().rightPanelOpenNonce;
    fireEvent.click(
      screen.getByRole("button", { name: /Ask AI to Generate Voiceover/i })
    );

    const state = useEditorStore.getState();
    expect(state.rightPanelTab).toBe("chat");
    expect(state.rightPanelOpenNonce).toBe(beforeNonce + 1);
    expect(state.pendingAiPrompt?.text).toBe(AI_VOICEOVER_STARTER_PROMPT);
    expect(state.pendingAiPrompt?.text).not.toContain("AIza");
  });
});
