import { memo, useEffect, useRef, useState } from "react";
import type { KeyboardEvent as ReactKeyboardEvent } from "react";
import {
  ChevronLeft,
  ChevronRight,
  Diamond,
  Pause,
  Play,
  Repeat,
  SkipBack,
  SkipForward,
  Volume2,
  VolumeX,
} from "lucide-react";
import { resolvePreviewRange } from "../../engine/previewRange";
import { getCurrentTime, subscribeCurrentTime } from "../../lib/playbackClock";
import { useEditorStore } from "../../store/useEditorStore";

export type ZoomMode = "fit" | "50" | "100";

export interface TransportBarProps {
  /** Overrides the manifest fps (falls back to 30). */
  fps?: number;
  /** Controlled monitor zoom mode. Omit to manage locally. */
  zoom?: ZoomMode;
  onZoomChange?: (zoom: ZoomMode) => void;
  /** "compact" is the clean centered bar under the Preview stage; "sequencer" keeps frame readouts. */
  variant?: "compact" | "sequencer";
  className?: string;
}

function pad2(value: number): string {
  const safe = Math.max(0, Math.floor(value));
  return String(safe).padStart(2, "0");
}

/**
 * Format a time in seconds as a tabular `HH:MM:SS:FF` timecode.
 */
export function formatTimecode(timeSec: number, fps: number): string {
  const safeFps = Number.isFinite(fps) && fps > 0 ? fps : 30;
  const nominalFps = Math.max(1, Math.round(safeFps));
  const safeTime = Number.isFinite(timeSec) && timeSec > 0 ? timeSec : 0;

  const totalFrames = Math.floor(safeTime * safeFps + 1e-9);
  const frames = totalFrames % nominalFps;
  const totalSeconds = Math.floor(totalFrames / nominalFps);
  const seconds = totalSeconds % 60;
  const totalMinutes = Math.floor(totalSeconds / 60);
  const minutes = totalMinutes % 60;
  const hours = Math.floor(totalMinutes / 60);

  return `${pad2(hours)}:${pad2(minutes)}:${pad2(seconds)}:${pad2(frames)}`;
}

interface TransportTimecodeProps {
  fps: number;
  duration: number;
  showRateBadge: boolean;
  playbackReverse: boolean;
  playbackRate: number;
}

/**
 * Isolated leaf timecode display updated transiently via `playbackClock`
 * so 60fps playback triggers 0 React re-renders on TransportBar.
 */
const TransportTimecode = memo(function TransportTimecode({
  fps,
  duration,
  showRateBadge,
  playbackReverse,
  playbackRate,
}: TransportTimecodeProps) {
  const currentRef = useRef<HTMLSpanElement | null>(null);
  const initialTime = getCurrentTime();

  useEffect(() => {
    const sync = (time: number) => {
      if (currentRef.current) {
        currentRef.current.textContent = formatTimecode(time, fps);
      }
    };
    sync(getCurrentTime());
    return subscribeCurrentTime(sync);
  }, [fps]);

  return (
    <div
      className="flex shrink-0 items-center gap-1.5 rounded-[var(--radius-sm)] border px-2 py-0.5 font-mono text-[11.5px] font-semibold tabular-nums"
      style={{
        backgroundColor: "var(--bg-sunken)",
        borderColor: "var(--border-subtle)",
      }}
    >
      <span
        ref={currentRef}
        data-testid="transport-current-time"
        style={{ color: "var(--text-primary)" }}
      >
        {formatTimecode(initialTime, fps)}
      </span>
      <span style={{ color: "var(--text-muted)" }}>/</span>
      <span
        data-testid="transport-total-time"
        style={{ color: "var(--text-muted)" }}
      >
        {formatTimecode(duration, fps)}
      </span>
      {showRateBadge ? (
        <span
          className="ml-1 rounded-[2px] px-1 py-0.5 text-[10px] font-bold leading-none text-white"
          style={{ backgroundColor: "var(--accent-crimson)" }}
        >
          {playbackReverse ? "-" : ""}
          {playbackRate}×
        </span>
      ) : null}
    </div>
  );
});

interface TransportFrameInputProps {
  fps: number;
  endFrame: number;
  onCommitTime: (time: number) => void;
}

/**
 * Isolated frame-number input for the sequencer transport bar. Purely
 * uncontrolled input that updates its DOM value directly via `playbackClock`
 * when not actively being edited, and always resets to the clamped numeric
 * frame on commit or Escape (0 React re-renders during playback).
 */
const TransportFrameInput = memo(function TransportFrameInput({
  fps,
  endFrame,
  onCommitTime,
}: TransportFrameInputProps) {
  const inputRef = useRef<HTMLInputElement | null>(null);
  const editingRef = useRef(false);

  const computeFrame = (time: number) =>
    Math.min(
      endFrame,
      Math.max(0, Math.round((Number.isFinite(time) ? time : 0) * fps))
    );

  const initialFrame = computeFrame(getCurrentTime());

  useEffect(() => {
    const sync = (time: number) => {
      if (editingRef.current) return;
      if (inputRef.current) {
        inputRef.current.value = String(computeFrame(time));
      }
    };
    sync(getCurrentTime());
    return subscribeCurrentTime(sync);
  }, [fps, endFrame]);

  const commitFrame = () => {
    if (!editingRef.current) return;
    editingRef.current = false;
    const raw = inputRef.current?.value ?? "";
    const trimmed = raw.trim();
    const parsed = Number(trimmed);
    const clamped =
      trimmed !== "" && Number.isFinite(parsed)
        ? Math.min(endFrame, Math.max(0, Math.round(parsed)))
        : 0;
    if (inputRef.current) {
      inputRef.current.value = String(clamped);
    }
    onCommitTime(clamped / fps);
  };

  const handleFrameKeyDown = (event: ReactKeyboardEvent<HTMLInputElement>) => {
    if (event.key === "Enter") {
      event.preventDefault();
      commitFrame();
      inputRef.current?.blur();
    } else if (event.key === "Escape") {
      event.preventDefault();
      editingRef.current = false;
      if (inputRef.current) {
        inputRef.current.value = String(computeFrame(getCurrentTime()));
      }
      inputRef.current?.blur();
    }
  };

  return (
    <label className="flex items-center gap-1 text-[11px] font-medium text-[var(--text-muted)]">
      Frame
      <input
        ref={inputRef}
        type="text"
        inputMode="numeric"
        aria-label="Current frame"
        defaultValue={String(initialFrame)}
        onFocus={(event) => {
          editingRef.current = true;
          event.currentTarget.select();
        }}
        onBlur={commitFrame}
        onKeyDown={handleFrameKeyDown}
        className="h-6 w-12 rounded-[var(--radius-sm)] border border-[var(--border-subtle)] bg-[var(--bg-sunken)] px-1 text-right text-[11px] tabular-nums text-[var(--text-primary)] outline-none focus:border-[var(--accent-crimson)]"
      />
    </label>
  );
});

const iconButtonClass =
  "inline-flex h-6 w-6 items-center justify-center rounded-[var(--radius-sm)] border border-transparent text-[var(--text-secondary)] transition-colors hover:border-[var(--border-subtle)] hover:bg-[var(--bg-surface)] hover:text-[var(--text-primary)] disabled:cursor-not-allowed disabled:opacity-35";

export const TransportBar = memo(function TransportBar({
  fps,
  zoom,
  onZoomChange,
  variant = "compact",
  className,
}: TransportBarProps) {
  // Intentionally do NOT subscribe to `currentTime` here so 60fps playback
  // ticks cause 0 React re-renders on TransportBar.
  const duration = useEditorStore((state) => state.duration);
  const isPlaying = useEditorStore((state) => state.isPlaying);
  const playbackRate = useEditorStore((state) => state.playbackRate);
  const playbackReverse = useEditorStore((state) => state.playbackReverse);
  const loop = useEditorStore((state) => state.loop);
  const volume = useEditorStore((state) => state.volume);
  const muted = useEditorStore((state) => state.muted);
  const manifestFps = useEditorStore((state) => state.manifest?.fps);
  const previewRange = useEditorStore((state) => state.manifest?.previewRange);
  const showKeyframes = useEditorStore((state) => state.showKeyframes);
  const setCurrentTime = useEditorStore((state) => state.setCurrentTime);
  const togglePlayback = useEditorStore((state) => state.togglePlayback);
  const toggleLoop = useEditorStore((state) => state.toggleLoop);
  const setVolume = useEditorStore((state) => state.setVolume);
  const toggleMute = useEditorStore((state) => state.toggleMute);
  const toggleKeyframes = useEditorStore((state) => state.toggleKeyframes);

  const [localZoom, setLocalZoom] = useState<ZoomMode>("fit");
  const [playbackOpen, setPlaybackOpen] = useState(false);
  const activeZoom = zoom ?? localZoom;

  const propFps = Number.isFinite(fps) && (fps ?? 0) > 0 ? (fps as number) : null;
  const storeFps =
    Number.isFinite(manifestFps) && (manifestFps ?? 0) > 0
      ? (manifestFps as number)
      : null;
  const effectiveFps = propFps ?? storeFps ?? 30;
  const effectiveDuration =
    Number.isFinite(duration) && duration > 0 ? duration : 0;
  const endFrame = Math.max(0, Math.round(effectiveDuration * effectiveFps));

  const stepFrame = (direction: 1 | -1) => {
    const state = useEditorStore.getState();
    state.setCurrentTime(state.currentTime + direction / effectiveFps);
  };

  const resolvedPreviewRange = resolvePreviewRange(
    { fps: effectiveFps, previewRange },
    effectiveDuration
  );
  const rangeStart = resolvedPreviewRange?.start ?? 0;
  const rangeEnd = resolvedPreviewRange?.end ?? effectiveDuration;
  const handleStart = () => setCurrentTime(rangeStart);
  const handleEnd = () => setCurrentTime(rangeEnd);

  const handleZoom = (next: ZoomMode) => {
    if (onZoomChange) onZoomChange(next);
    if (zoom === undefined) setLocalZoom(next);
  };

  const showRateBadge = isPlaying && (playbackReverse || playbackRate !== 1);

  const transportControls = (
    <div className="flex shrink-0 items-center gap-1">
      <button
        type="button"
        className={iconButtonClass}
        onClick={handleStart}
        aria-label="Start"
        title="Go to start (Home)"
      >
        <SkipBack className="h-3.5 w-3.5" aria-hidden="true" />
      </button>
      <button
        type="button"
        className={iconButtonClass}
        onClick={() => stepFrame(-1)}
        aria-label="Step back 1 frame"
        title="Step back 1 frame (←)"
      >
        <ChevronLeft className="h-4 w-4" aria-hidden="true" />
      </button>
      <button
        type="button"
        className="glass-cta inline-flex h-6 w-8 items-center justify-center rounded-[var(--radius-sm)]"
        onClick={togglePlayback}
        aria-label={isPlaying ? "Pause" : "Play"}
        title={isPlaying ? "Pause (Space)" : "Play (Space)"}
        aria-pressed={isPlaying}
      >
        {isPlaying ? (
          <Pause className="h-3.5 w-3.5" aria-hidden="true" />
        ) : (
          <Play className="h-3.5 w-3.5" aria-hidden="true" />
        )}
      </button>
      <button
        type="button"
        className={iconButtonClass}
        onClick={() => stepFrame(1)}
        aria-label="Step forward 1 frame"
        title="Step forward 1 frame (→)"
      >
        <ChevronRight className="h-4 w-4" aria-hidden="true" />
      </button>
      <button
        type="button"
        className={iconButtonClass}
        onClick={handleEnd}
        aria-label="End"
        title="Go to end (End)"
      >
        <SkipForward className="h-3.5 w-3.5" aria-hidden="true" />
      </button>
      <button
        type="button"
        className={[
          "inline-flex h-6 w-6 items-center justify-center rounded-[var(--radius-sm)] border transition-colors",
          loop
            ? "glass-pill-active"
            : "border-transparent text-[var(--text-secondary)] hover:border-[var(--border-subtle)] hover:bg-[var(--bg-surface)] hover:text-[var(--text-primary)]",
        ].join(" ")}
        onClick={toggleLoop}
        aria-label="Loop playback"
        title="Toggle loop playback"
        aria-pressed={loop}
      >
        <Repeat className="h-3.5 w-3.5" aria-hidden="true" />
      </button>
    </div>
  );

  const timecode = (
    <TransportTimecode
      fps={effectiveFps}
      duration={effectiveDuration}
      showRateBadge={showRateBadge}
      playbackReverse={playbackReverse}
      playbackRate={playbackRate}
    />
  );

  if (variant === "sequencer") {
    return (
      <div
        className={`glass-header studio-no-select flex shrink-0 flex-nowrap items-center justify-between gap-2 overflow-visible border-t px-2.5 py-1.5 ${
          className ?? ""
        }`}
        data-testid="transport-bar"
      >
        <div className="flex shrink-0 items-center gap-1.5">
          <div className="relative">
            <button
              type="button"
              aria-label="Playback"
              aria-expanded={playbackOpen}
              title="Playback volume"
              onClick={() => setPlaybackOpen((open) => !open)}
              className="glass-pill inline-flex h-6 items-center gap-1.5 rounded-[var(--radius-sm)] px-2 text-[11px] font-medium text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
            >
              {muted ? (
                <VolumeX className="h-3 w-3" aria-hidden="true" />
              ) : (
                <Volume2 className="h-3 w-3" aria-hidden="true" />
              )}
              Audio
            </button>

            {playbackOpen ? (
              <div
                role="group"
                aria-label="Playback volume"
                className="glass-popover absolute bottom-full left-0 z-40 mb-1.5 flex items-center gap-2 rounded-[var(--radius-md)] p-2"
              >
                <button
                  type="button"
                  onClick={toggleMute}
                  aria-label={muted ? "Unmute" : "Mute"}
                  title={muted ? "Unmute" : "Mute"}
                  aria-pressed={muted}
                  className="flex h-6 w-6 items-center justify-center rounded-[var(--radius-sm)] hover:bg-[var(--bg-surface)]"
                  style={{
                    color: muted
                      ? "var(--accent-crimson-soft)"
                      : "var(--text-secondary)",
                  }}
                >
                  {muted ? (
                    <VolumeX className="h-3.5 w-3.5" aria-hidden="true" />
                  ) : (
                    <Volume2 className="h-3.5 w-3.5" aria-hidden="true" />
                  )}
                </button>
                <input
                  type="range"
                  min={0}
                  max={1}
                  step={0.01}
                  value={volume}
                  onChange={(event) => setVolume(Number(event.target.value))}
                  aria-label="Volume"
                  title="Volume"
                  className="h-1 w-24 cursor-pointer"
                  style={{ accentColor: "var(--accent-crimson)" }}
                />
                <span
                  className="w-8 text-right text-[11px] tabular-nums"
                  style={{ color: "var(--text-secondary)" }}
                >
                  {Math.round((muted ? 0 : volume) * 100)}%
                </span>
              </div>
            ) : null}
          </div>

          <button
            type="button"
            aria-label="Keyframes"
            aria-pressed={showKeyframes}
            title="Toggle keyframes (Shift+K)"
            onClick={() => toggleKeyframes()}
            className={[
              "inline-flex h-6 items-center gap-1 rounded-[var(--radius-sm)] px-2 text-[11px] font-medium transition-all",
              showKeyframes
                ? "glass-pill-active"
                : "glass-pill text-[var(--text-secondary)]",
            ].join(" ")}
          >
            <Diamond
              className="h-3 w-3"
              aria-hidden="true"
              fill={showKeyframes ? "currentColor" : "none"}
            />
            Keying
          </button>
        </div>

        <div className="flex min-w-0 flex-1 items-center justify-center gap-2 overflow-hidden">
          {transportControls}
          {timecode}
        </div>

        <div className="flex shrink-0 items-center gap-2">
          <TransportFrameInput
            fps={effectiveFps}
            endFrame={endFrame}
            onCommitTime={setCurrentTime}
          />
          <label className="hidden items-center gap-1 text-[11px] font-medium text-[var(--text-muted)] sm:flex">
            Start
            <input
              type="text"
              readOnly
              aria-label="Start frame"
              value={0}
              tabIndex={-1}
              className="h-6 w-8 rounded-[var(--radius-sm)] border border-[var(--border-subtle)] bg-[var(--bg-sunken)] px-1 text-right text-[11px] tabular-nums text-[var(--text-secondary)] outline-none"
            />
          </label>
          <label className="hidden items-center gap-1 text-[11px] font-medium text-[var(--text-muted)] sm:flex">
            End
            <input
              type="text"
              readOnly
              aria-label="End frame"
              value={endFrame}
              tabIndex={-1}
              className="h-6 w-10 rounded-[var(--radius-sm)] border border-[var(--border-subtle)] bg-[var(--bg-sunken)] px-1 text-right text-[11px] tabular-nums text-[var(--text-secondary)] outline-none"
            />
          </label>
        </div>
      </div>
    );
  }

  return (
    <div
      className={`studio-no-select flex shrink-0 flex-nowrap items-center justify-between gap-2 overflow-hidden border-t px-2.5 py-1 ${
        className ?? ""
      }`}
      style={{
        backgroundColor: "var(--bg-header)",
        borderColor: "var(--border-subtle)",
      }}
      data-testid="transport-bar"
    >
      {/* Left: Timecode */}
      <div className="flex shrink-0 items-center">{timecode}</div>

      {/* Center: Transport controls */}
      <div className="flex shrink-0 items-center justify-center">
        {transportControls}
      </div>

      {/* Right: Volume + Zoom */}
      <div className="flex shrink-0 items-center gap-2">
        <div
          className="hidden items-center gap-0.5 rounded-[var(--radius-sm)] border p-0.5 xl:flex"
          style={{
            borderColor: "var(--border-subtle)",
            backgroundColor: "var(--bg-sunken)",
          }}
          role="group"
          aria-label="Transport zoom"
        >
          {(
            [
              ["fit", "Fit"],
              ["50", "50%"],
              ["100", "100%"],
            ] as const
          ).map(([mode, label]) => {
            const active = activeZoom === mode;
            return (
              <button
                key={mode}
                type="button"
                className={`h-[18px] rounded-[2px] px-1.5 font-mono text-[10px] font-medium transition-colors ${
                  active
                    ? "bg-[var(--bg-surface1)] text-[var(--text-primary)]"
                    : "text-[var(--text-muted)] hover:text-[var(--text-primary)]"
                }`}
                onClick={() => handleZoom(mode)}
                aria-pressed={active}
                title={
                  mode === "fit"
                    ? "Fit monitor to window"
                    : `Zoom preview to ${label}`
                }
              >
                {label}
              </button>
            );
          })}
        </div>

        <div className="flex items-center gap-1.5">
          <button
            type="button"
            className={[
              "inline-flex h-6 w-6 items-center justify-center rounded-[var(--radius-sm)] border transition-colors",
              muted
                ? "glass-pill-active"
                : "border-transparent text-[var(--text-secondary)] hover:border-[var(--border-subtle)] hover:bg-[var(--bg-surface)] hover:text-[var(--text-primary)]",
            ].join(" ")}
            onClick={toggleMute}
            aria-label={muted ? "Unmute" : "Mute"}
            title={muted ? "Unmute" : "Mute"}
            aria-pressed={muted}
          >
            {muted ? (
              <VolumeX className="h-3.5 w-3.5" aria-hidden="true" />
            ) : (
              <Volume2 className="h-3.5 w-3.5" aria-hidden="true" />
            )}
          </button>
          <input
            type="range"
            min={0}
            max={1}
            step={0.01}
            value={volume}
            onChange={(event) => setVolume(Number(event.target.value))}
            aria-label="Volume"
            title="Volume"
            className="studio-slider hidden w-16 sm:block"
          />
          <span
            className="hidden w-8 text-right font-mono text-[10.5px] tabular-nums md:inline"
            style={{ color: "var(--text-muted)" }}
          >
            {Math.round((muted ? 0 : volume) * 100)}%
          </span>
        </div>
      </div>
    </div>
  );
});

export default TransportBar;
