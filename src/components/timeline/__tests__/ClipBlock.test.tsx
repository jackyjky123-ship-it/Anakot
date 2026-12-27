import "@testing-library/jest-dom/vitest";
import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { useEditorStore } from "../../../store/useEditorStore";
import {
  DEFAULT_CLIP_TRANSFORM,
  type Clip,
  type ProjectManifest,
} from "../../../types/project";
import { ClipBlock } from "../ClipBlock";

function makeClip(overrides: Partial<Clip> & { id: string }): Clip {
  return {
    trackId: "track-bcut",
    kind: "b_cut",
    name: `Clip ${overrides.id}`,
    timelineStart: 0,
    duration: 4,
    sourceIn: 0,
    transform: { ...DEFAULT_CLIP_TRANSFORM },
    volume: 1,
    ...overrides,
  };
}

function makeManifest(clips: Clip[]): ProjectManifest {
  return {
    version: "1.0.0",
    id: "proj-clipblock",
    name: "ClipBlock Test",
    rootDir: "/tmp/clipblock",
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
    clips,
    templates: [],
    createdAt: "2026-12-20T00:00:00Z",
    updatedAt: "2026-12-20T00:00:00Z",
  };
}

describe("ClipBlock visuals & interactions", () => {
  beforeEach(() => {
    useEditorStore.getState().reset();
  });

  afterEach(() => {
    cleanup();
    useEditorStore.getState().reset();
  });

  it("renders effect label and linked input chip for effect strips", () => {
    const inputA = makeClip({ id: "a", name: "Intro Shot", stripType: "movie" });
    const inputB = makeClip({ id: "b", name: "Outro Shot", stripType: "movie" });
    const effect = makeClip({
      id: "fx-1",
      name: "Crossfade",
      stripType: "effect",
      effect: { type: "crossfade", input1: "a", input2: "b" },
    });
    const allClips = [inputA, inputB, effect];
    useEditorStore.getState().loadProject(makeManifest(allClips));

    render(
      <ClipBlock
        clip={effect}
        zoom={60}
        allClips={allClips}
        selected={false}
        toolMode="select"
        magnetEnabled={true}
        currentTime={0}
        keyframeLaneExpanded={false}
        onToggleKeyframeLane={vi.fn()}
      />
    );

    expect(screen.getByTestId("effect-label-fx-1")).toHaveTextContent(
      "Crossfade"
    );
    expect(screen.getByTestId("effect-inputs-fx-1")).toHaveTextContent(
      "Intro Shot → Outro Shot"
    );
  });

  it("shows blendMode badge only when not normal and includes opacity when below 1", () => {
    const normalClip = makeClip({
      id: "norm",
      blendMode: "normal",
    });
    const multClip = makeClip({
      id: "mult",
      blendMode: "multiply",
      transform: { ...DEFAULT_CLIP_TRANSFORM, opacity: 0.6 },
    });
    useEditorStore.getState().loadProject(makeManifest([normalClip, multClip]));

    const { rerender } = render(
      <ClipBlock
        clip={normalClip}
        zoom={60}
        allClips={[normalClip, multClip]}
        selected={false}
        toolMode="select"
        magnetEnabled={true}
        currentTime={0}
        keyframeLaneExpanded={false}
        onToggleKeyframeLane={vi.fn()}
      />
    );

    expect(screen.queryByTestId("blend-badge-norm")).not.toBeInTheDocument();

    rerender(
      <ClipBlock
        clip={multClip}
        zoom={60}
        allClips={[normalClip, multClip]}
        selected={false}
        toolMode="select"
        magnetEnabled={true}
        currentTime={0}
        keyframeLaneExpanded={false}
        onToggleKeyframeLane={vi.fn()}
      />
    );

    expect(screen.getByTestId("blend-badge-mult")).toHaveTextContent(
      "× Multiply · 60%"
    );
  });

  it("honors per-strip and global waveform visibility settings", () => {
    const hidden = makeClip({
      id: "wave-hidden",
      stripType: "sound",
      showWaveform: false,
    });
    const shown = makeClip({
      id: "wave-shown",
      stripType: "sound",
      showWaveform: true,
    });
    useEditorStore.getState().loadProject(makeManifest([hidden, shown]));

    const { unmount } = render(
      <>
        <ClipBlock
          clip={hidden}
          zoom={60}
          allClips={[hidden, shown]}
          selected={false}
          toolMode="select"
          magnetEnabled={true}
          currentTime={0}
          keyframeLaneExpanded={false}
          onToggleKeyframeLane={vi.fn()}
        />
        <ClipBlock
          clip={shown}
          zoom={60}
          allClips={[hidden, shown]}
          selected={false}
          toolMode="select"
          magnetEnabled={true}
          currentTime={0}
          keyframeLaneExpanded={false}
          onToggleKeyframeLane={vi.fn()}
        />
      </>
    );

    expect(screen.queryByTestId("waveform-wave-hidden")).not.toBeInTheDocument();
    expect(screen.getByTestId("waveform-wave-shown")).toBeInTheDocument();
    unmount();

    act(() => {
      useEditorStore.getState().setSequencerOverlay("showWaveforms", "off");
    });
    render(
      <ClipBlock
        clip={shown}
        zoom={60}
        allClips={[hidden, shown]}
        selected={false}
        toolMode="select"
        magnetEnabled={true}
        currentTime={0}
        keyframeLaneExpanded={false}
        onToggleKeyframeLane={vi.fn()}
      />
    );
    expect(screen.queryByTestId("waveform-wave-shown")).not.toBeInTheDocument();
  });

  it("shows lock and mute indicators and commits inline rename on double-click", () => {
    const lockedMuted = makeClip({
      id: "lm",
      name: "Locked Clip",
      locked: true,
      muted: true,
    });
    const editable = makeClip({
      id: "ed",
      name: "Original Name",
    });
    useEditorStore.getState().loadProject(makeManifest([lockedMuted, editable]));

    const { rerender } = render(
      <ClipBlock
        clip={lockedMuted}
        zoom={60}
        allClips={[lockedMuted, editable]}
        selected={false}
        toolMode="select"
        magnetEnabled={true}
        currentTime={0}
        keyframeLaneExpanded={false}
        onToggleKeyframeLane={vi.fn()}
      />
    );

    expect(screen.getByTestId("lock-cue-lm")).toBeInTheDocument();
    expect(screen.getByTestId("mute-cue-lm")).toBeInTheDocument();
    expect(screen.getByTestId("clip-lm")).toHaveAttribute(
      "data-locked",
      "true"
    );

    // Double-click locked clip name does not open rename input
    fireEvent.doubleClick(screen.getByTestId("clip-name-lm"));
    expect(
      screen.queryByTestId("clip-rename-input-lm")
    ).not.toBeInTheDocument();

    // Unlocked clip commits rename via Enter
    rerender(
      <ClipBlock
        clip={editable}
        zoom={60}
        allClips={[lockedMuted, editable]}
        selected={false}
        toolMode="select"
        magnetEnabled={true}
        currentTime={0}
        keyframeLaneExpanded={false}
        onToggleKeyframeLane={vi.fn()}
      />
    );

    fireEvent.doubleClick(screen.getByTestId("clip-name-ed"));
    const input = screen.getByTestId("clip-rename-input-ed");
    fireEvent.change(input, { target: { value: "Renamed Clip" } });
    fireEvent.keyDown(input, { key: "Enter" });
    expect(
      useEditorStore
        .getState()
        .manifest?.clips.find((clip) => clip.id === "ed")?.name
    ).toBe("Renamed Clip");
  });

  it("displays Remotion frame span badges, single-path emerald waveforms, movie audio strip, and disables native ghost drag", () => {
    const movieClip = makeClip({
      id: "mv-1",
      kind: "a_cut",
      stripType: "movie",
      timelineStart: 1,
      duration: 3,
    });
    const audioClip = makeClip({
      id: "au-1",
      kind: "voice",
      stripType: "sound",
      timelineStart: 0,
      duration: 2,
      waveformPeaks: [0.2, 0.8, 0.5, 0.9],
    });
    useEditorStore.getState().loadProject(makeManifest([movieClip, audioClip]));

    render(
      <>
        <ClipBlock
          clip={movieClip}
          zoom={60}
          fps={30}
          allClips={[movieClip, audioClip]}
          selected={false}
          toolMode="select"
          magnetEnabled={true}
          keyframeLaneExpanded={false}
          onToggleKeyframeLane={vi.fn()}
        />
        <ClipBlock
          clip={audioClip}
          zoom={60}
          fps={30}
          allClips={[movieClip, audioClip]}
          selected={false}
          toolMode="select"
          magnetEnabled={true}
          keyframeLaneExpanded={false}
          onToggleKeyframeLane={vi.fn()}
        />
      </>
    );

    expect(screen.getByTestId("clip-frames-mv-1")).toHaveTextContent("30–120f");
    expect(screen.getByTestId("movie-audio-strip-mv-1")).toBeInTheDocument();
    expect(screen.getByTestId("clip-mv-1")).toHaveAttribute("draggable", "false");

    const wave = screen.getByTestId("waveform-au-1");
    expect(wave.querySelectorAll("path")).toHaveLength(1);
    expect(wave.querySelectorAll("rect")).toHaveLength(0);
    expect(screen.getByTestId("clip-frames-au-1")).toHaveTextContent("0–60f");
  });
});
