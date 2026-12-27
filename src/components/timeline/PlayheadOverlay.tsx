import { memo, useEffect, useRef } from "react";
import type {
  KeyboardEvent as ReactKeyboardEvent,
  MouseEvent as ReactMouseEvent,
  PointerEvent as ReactPointerEvent,
} from "react";
import { getCurrentTime, subscribeCurrentTime } from "../../lib/playbackClock";

/** Format a time as MM:SS+FF for the playhead timecode pill. */
export function formatPlayheadPill(time: number, fps = 30): string {
  const safeFps = Number.isFinite(fps) && fps > 0 ? fps : 30;
  const safeTime = Number.isFinite(time) && time > 0 ? time : 0;
  const totalFrames = Math.floor(safeTime * safeFps + 1e-6);
  const framesPerSecond = Math.max(1, Math.round(safeFps));
  const totalSeconds = Math.floor(totalFrames / framesPerSecond);
  const frames = totalFrames % framesPerSecond;
  const minutes = Math.floor(totalSeconds / 60);
  const seconds = totalSeconds % 60;
  return `${String(minutes).padStart(2, "0")}:${String(seconds).padStart(
    2,
    "0"
  )}+${String(frames).padStart(2, "0")}`;
}

export function formatPlayheadFrame(time: number, fps = 30): string {
  const safeFps = Number.isFinite(fps) && fps > 0 ? fps : 30;
  const safeTime = Number.isFinite(time) && time > 0 ? time : 0;
  const totalFrames = Math.floor(safeTime * safeFps + 1e-6);
  return `${totalFrames}f`;
}

export interface PlayheadOverlayProps {
  /**
   * "ruler" renders the ruler playhead handle + 1px ruler indicator inside TimeRuler.
   * "line" renders the full-height 1px track playhead line inside TimelinePanel.
   * "both" renders both in a single container.
   */
  mode?: "ruler" | "line" | "both";
  /** Pixels per second. */
  zoom: number;
  /** Left gutter offset in pixels (used for "line" and "both" modes). */
  headerWidth?: number;
  /** Project FPS for timecode & frame pill formatting. */
  fps?: number;
  /** Total duration in seconds for slider aria-valuemax. */
  duration?: number;
  /** Step size in seconds when scrubbing via keyboard arrows. */
  stepSeconds?: number;
  /**
   * Optional externally controlled time (used only by isolated unit tests
   * that render TimeRuler standalone). When omitted, updates transiently via
   * `subscribeCurrentTime` with zero React re-renders.
   */
  controlledTime?: number;
  onSeek?: (time: number) => void;
  onScrubPointerDown?: (e: ReactPointerEvent<HTMLDivElement>) => void;
  onScrubMouseDown?: (e: ReactMouseEvent<HTMLDivElement>) => void;
}

const PILL_MIN_CENTER_PX = 42;

/**
 * Zero-re-render playhead renderer. Subscribes directly to `playbackClock`
 * and mutates DOM `transform: translate3d(...)` and `textContent` on every
 * frame so 60fps playback triggers 0 React re-renders on timeline components.
 */
export const PlayheadOverlay = memo(function PlayheadOverlay({
  mode = "both",
  zoom,
  headerWidth = 0,
  fps = 30,
  duration = 0,
  stepSeconds = 0.2,
  controlledTime,
  onSeek,
  onScrubPointerDown,
  onScrubMouseDown,
}: PlayheadOverlayProps) {
  const safeZoom = Number.isFinite(zoom) && zoom > 0 ? zoom : 60;
  const safeFps = Number.isFinite(fps) && fps > 0 ? fps : 30;
  const safeDuration =
    Number.isFinite(duration) && duration > 0 ? duration : 0;

  const trackLineRef = useRef<HTMLDivElement | null>(null);
  const rulerLineRef = useRef<HTMLDivElement | null>(null);
  const handleRef = useRef<HTMLDivElement | null>(null);
  const pillTimeRef = useRef<HTMLSpanElement | null>(null);
  const pillFrameRef = useRef<HTMLSpanElement | null>(null);

  const initialTime =
    typeof controlledTime === "number" && Number.isFinite(controlledTime)
      ? Math.max(0, controlledTime)
      : Math.max(0, getCurrentTime());

  const applyTimeToDom = (time: number) => {
    const safeTime = Number.isFinite(time) && time > 0 ? time : 0;
    const xPx = safeTime * safeZoom;
    const transformLine = `translate3d(${xPx}px, 0, 0)`;

    if (trackLineRef.current) {
      trackLineRef.current.style.transform = transformLine;
    }
    if (rulerLineRef.current) {
      rulerLineRef.current.style.transform = transformLine;
    }
    if (handleRef.current) {
      const pillCenterX = Math.max(PILL_MIN_CENTER_PX, xPx);
      handleRef.current.style.transform = `translate3d(${pillCenterX}px, 0, 0) translateX(-50%)`;
      handleRef.current.setAttribute(
        "aria-valuenow",
        String(Number(safeTime.toFixed(3)))
      );
    }
    if (pillTimeRef.current) {
      pillTimeRef.current.textContent = formatPlayheadPill(safeTime, safeFps);
    }
    if (pillFrameRef.current) {
      pillFrameRef.current.textContent = formatPlayheadFrame(safeTime, safeFps);
    }
  };

  useEffect(() => {
    if (typeof controlledTime === "number" && Number.isFinite(controlledTime)) {
      applyTimeToDom(controlledTime);
      return;
    }
    applyTimeToDom(getCurrentTime());
    return subscribeCurrentTime((nextTime) => {
      applyTimeToDom(nextTime);
    });
  }, [controlledTime, safeZoom, safeFps]);

  const handleKeyDown = (e: ReactKeyboardEvent<HTMLDivElement>) => {
    if (!onSeek) return;
    const baseTime =
      typeof controlledTime === "number" && Number.isFinite(controlledTime)
        ? controlledTime
        : getCurrentTime();
    const step = e.shiftKey ? stepSeconds * 5 : stepSeconds;
    if (e.key === "ArrowLeft") {
      e.preventDefault();
      onSeek(Math.max(0, baseTime - step));
    } else if (e.key === "ArrowRight") {
      e.preventDefault();
      onSeek(baseTime + step);
    }
  };

  const initialX = initialTime * safeZoom;
  const initialPillCenterX = Math.max(PILL_MIN_CENTER_PX, initialX);
  const showLine = mode === "line" || mode === "both";
  const showRuler = mode === "ruler" || mode === "both";

  return (
    <>
      {showLine ? (
        <div
          ref={trackLineRef}
          data-testid="timeline-playhead"
          aria-hidden="true"
          className="pointer-events-none absolute top-0 bottom-0 z-[20]"
          style={{
            left: headerWidth,
            width: 1,
            backgroundColor: "var(--accent-crimson)",
            transform: `translate3d(${initialX}px, 0, 0)`,
            willChange: "transform",
          }}
        />
      ) : null}

      {showRuler ? (
        <>
          <div
            ref={rulerLineRef}
            className="pointer-events-none absolute top-0 bottom-0 left-0 z-10"
            data-testid="ruler-playhead"
            style={{
              width: 1,
              backgroundColor: "var(--accent-crimson)",
              transform: `translate3d(${initialX}px, 0, 0)`,
              willChange: "transform",
            }}
          />

          <div
            ref={handleRef}
            role="slider"
            tabIndex={0}
            aria-label="Playhead"
            aria-valuemin={0}
            aria-valuemax={safeDuration}
            aria-valuenow={Number(initialTime.toFixed(3))}
            title="Drag playhead"
            data-testid="playhead-handle"
            className="absolute left-0 top-0 z-20 flex cursor-ew-resize flex-col items-center focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-[var(--accent-crimson-hover)]"
            style={{
              transform: `translate3d(${initialPillCenterX}px, 0, 0) translateX(-50%)`,
              willChange: "transform",
            }}
            onPointerDown={(e) => {
              e.stopPropagation();
              onScrubPointerDown?.(e);
            }}
            onMouseDown={(e) => {
              e.stopPropagation();
              onScrubMouseDown?.(e);
            }}
            onKeyDown={handleKeyDown}
          >
            <span
              aria-hidden="true"
              className="flex items-center gap-1 whitespace-nowrap rounded-b-[2px] px-1.5 font-mono text-[9.5px] font-semibold leading-[15px] tabular-nums text-white"
              style={{
                backgroundColor: "var(--accent-crimson)",
              }}
            >
              <span ref={pillTimeRef}>
                {formatPlayheadPill(initialTime, safeFps)}
              </span>
              <span
                ref={pillFrameRef}
                className="opacity-80"
                style={{ fontSize: "8.5px" }}
              >
                {formatPlayheadFrame(initialTime, safeFps)}
              </span>
            </span>
            <span
              aria-hidden="true"
              style={{
                width: 0,
                height: 0,
                borderLeft: "4px solid transparent",
                borderRight: "4px solid transparent",
                borderTop: "4px solid var(--accent-crimson)",
              }}
            />
          </div>
        </>
      ) : null}
    </>
  );
});

export default PlayheadOverlay;
