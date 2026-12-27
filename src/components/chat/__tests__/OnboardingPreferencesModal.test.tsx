import "@testing-library/jest-dom/vitest";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  importMedia,
  readProjectPreferences,
  writeProjectPreferences,
} from "../../../lib/tauriBridge";
import { useEditorStore } from "../../../store/useEditorStore";
import type { ProjectManifest } from "../../../types/project";
import { MediaBinTab } from "../../media/MediaBinTab";
import { OnboardingPreferencesModal } from "../OnboardingPreferencesModal";

vi.mock("../../../lib/tauriBridge", async (importOriginal) => {
  const actual =
    await importOriginal<typeof import("../../../lib/tauriBridge")>();
  return {
    ...actual,
    importMedia: vi.fn(),
    readProjectPreferences: vi.fn(),
    writeProjectPreferences: vi.fn(),
  };
});

const mockedImportMedia = vi.mocked(importMedia);
const mockedReadProjectPreferences = vi.mocked(readProjectPreferences);
const mockedWriteProjectPreferences = vi.mocked(writeProjectPreferences);

function makeRealManifest(): ProjectManifest {
  return {
    version: "1.0.0",
    id: "proj-onboard-1",
    name: "Fresh Project",
    rootDir: "/tmp/fresh-project",
    width: 1280,
    height: 720,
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
      },
    ],
    clips: [],
    templates: [],
    createdAt: "2026-12-27T00:00:00Z",
    updatedAt: "2026-12-27T00:00:00Z",
  };
}

function OnboardingHost() {
  const open = useEditorStore((s) => s.onboardingModalOpen);
  const prefs = useEditorStore((s) => s.projectPreferences);
  const source = useEditorStore((s) => s.onboardingTriggerSource);
  const saveProjectPreferences = useEditorStore((s) => s.saveProjectPreferences);
  const closeOnboardingModal = useEditorStore((s) => s.closeOnboardingModal);

  return (
    <>
      <MediaBinTab />
      <OnboardingPreferencesModal
        open={open}
        initialVideoFormat={prefs?.videoFormat}
        initialVoiceoverMode={prefs?.voiceoverMode}
        triggerSource={source}
        onSave={async (next) => {
          await saveProjectPreferences(next);
        }}
        onDismiss={closeOnboardingModal}
      />
    </>
  );
}

describe("OnboardingPreferencesModal & first footage import trigger (Task 2F)", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    useEditorStore.getState().reset();
    useEditorStore.getState().loadProject(makeRealManifest());

    mockedImportMedia.mockResolvedValue({
      assetPath: "/tmp/fresh-project/assets/b_cut/clip.mp4",
      relativePath: "assets/b_cut/clip.mp4",
      fileName: "clip.mp4",
      kind: "b_cut",
      duration: 6,
      width: 1920,
      height: 1080,
      fps: 30,
      hasAudio: true,
      hasVideo: true,
    });
    mockedReadProjectPreferences.mockResolvedValue({
      videoFormat: null,
      voiceoverMode: null,
      onboardingCompleted: false,
    });
    mockedWriteProjectPreferences.mockImplementation(async (_root, prefs) => ({
      ...prefs,
      updatedAt: "2026-12-27T00:00:00Z",
    }));
  });

  afterEach(() => {
    cleanup();
    useEditorStore.getState().reset();
  });

  it("triggers onboarding after first footage drop, defaults to 16:9 + TTS, applies 1920x1080 preset on Save, and does not re-trigger", async () => {
    render(<OnboardingHost />);

    const bin = screen.getByTestId("media-bin-tab");
    const file = new File(["mp4"], "clip.mp4", { type: "video/mp4" });
    Object.defineProperty(file, "path", { value: "/videos/clip.mp4" });

    fireEvent.drop(bin, {
      dataTransfer: {
        files: [file],
        types: ["Files"],
      },
    });

    await waitFor(() => {
      expect(mockedImportMedia).toHaveBeenCalledTimes(1);
    });
    expect(
      await screen.findByTestId("onboarding-preferences-modal")
    ).toBeInTheDocument();

    // Default selections are 16:9 and generated TTS, exposed via accessible radiogroups,
    // and opening moves keyboard focus inside the dialog.
    expect(
      screen.getByRole("radiogroup", { name: /1\. Video format/i })
    ).toBeInTheDocument();
    expect(
      screen.getByRole("radiogroup", { name: /2\. Voiceover mode/i })
    ).toBeInTheDocument();
    expect(screen.getByTestId("onboarding-format-16-9")).toHaveAttribute(
      "aria-checked",
      "true"
    );
    expect(screen.getByTestId("onboarding-format-16-9")).toHaveFocus();
    expect(screen.getByTestId("onboarding-voice-tts")).toHaveAttribute(
      "aria-checked",
      "true"
    );

    // Save applies 1920x1080 preset & marks complete
    fireEvent.click(screen.getByTestId("onboarding-save-btn"));
    await waitFor(() => {
      expect(mockedWriteProjectPreferences).toHaveBeenCalledWith(
        "/tmp/fresh-project",
        expect.objectContaining({
          videoFormat: "16:9",
          voiceoverMode: "tts",
          onboardingCompleted: true,
        })
      );
    });
    expect(useEditorStore.getState().manifest?.width).toBe(1920);
    expect(useEditorStore.getState().manifest?.height).toBe(1080);
    expect(
      screen.queryByTestId("onboarding-preferences-modal")
    ).not.toBeInTheDocument();

    // Dropping a second clip must NOT reopen onboarding
    const file2 = new File(["mp4"], "clip2.mp4", { type: "video/mp4" });
    Object.defineProperty(file2, "path", { value: "/videos/clip2.mp4" });
    fireEvent.drop(bin, {
      dataTransfer: {
        files: [file2],
        types: ["Files"],
      },
    });
    await waitFor(() => {
      expect(mockedImportMedia).toHaveBeenCalledTimes(2);
    });
    expect(
      screen.queryByTestId("onboarding-preferences-modal")
    ).not.toBeInTheDocument();
  });
});
