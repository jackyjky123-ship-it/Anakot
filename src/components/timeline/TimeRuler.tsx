import { useRef } from "react";
import type {
  KeyboardEvent as ReactKeyboardEvent,
  MouseEvent as ReactMouseEvent,
} from "react";
import type { Marker, PreviewRange } from "../../types/project";
import { MarkerFlag } from "./MarkerFlag";

export const TIME_RULER_HEIGHT = 32;
const WORK_AREA_HEIGHT = 8;
const MARKER_ACTIVE_WINDOW = 0.5;

const TICK_STEPS = [
  0.1, 0.25, 0.5, 1, 2, 5, 10, 15, 30, 60, 120, 300, 600, 1200, 3600,
] as const;

/**
 * Pick a major tick interval (in seconds) so labels stay readable at the
 * given timeline zoom (pixels per second). At least ~48px between labels.
 */
export function computeTickInterval(pixelsPerSecond: number): number {
  const pps =
    Number.isFinite(pixelsPerSecond) && pixelsPerSecond > 0
      ? pixelsPerSecond
      : 60;
  for (const step of TICK_STEPS) {
    if (step * pps >= 48) return step;
  }
  return TICK_STEPS[TICK_STEPS.length - 1];
}

/** Format a ruler label as MM:SS for whole seconds, or e.g. "0.25s" below 1s. */
export function formatTimeLabel(time: number): string {
  if (!Number.isFinite(time) || time < 0) return "00:00";
  if (Math.abs(time - Math.round(time)) > 1e-6) {
    return `${Number(time.toFixed(2))}s`;
  }
  const total = Math.round(time);
  const minutes = Math.floor(total / 60);
  const seconds = total % 60;
  return `${String(minutes).padStart(2, "0")}:${String(seconds).padStart(2, "0")}`;
}

export interface TimeRulerProps {
  /** Timeline zoom in pixels per second. */
  zoom: number;
  /** Total visible ruler span in seconds (ruler width = duration * zoom). */
  duration: number;
  /** Actual project content duration in seconds (used as default work-area span). */
  contentDuration?: number;
  currentTime: number;
  /** Project frame rate used for the MM:SS+FF playhead pill. */
  fps?: number;
  previewRange?: PreviewRange;
  snapGuides?: number[];
  markers?: readonly Marker[];
  renamingMarkerId?: string | null;
  onSeek: (time: number) => void;
  onPreviewRangeChange?: (startFrame: number, endFrame: number, enabled?: boolean) => void;
  onPreviewRangeClear?: () => void;
  onMarkerSeek?: (time: number) => void;
  onMarkerRename?: (id: string, name: string) => void;
  onMarkerDelete?: (id: string) => void;
  onRenameComplete?: () => void;
  className?: string;
}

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

export function TimeRuler({
  zoom,
  duration,
  contentDuration,
  currentTime,
  fps = 30,
  previewRange,
  snapGuides = [],
  markers = [],
  renamingMarkerId = null,
  onSeek,
  onPreviewRangeChange,
  onPreviewRangeClear,
  onMarkerSeek,
  onMarkerRename,
  onMarkerDelete,
  onRenameComplete,
  className,
}: TimeRulerProps) {
  const rootRef = useRef<HTMLDivElement>(null);
  const safeZoom = Number.isFinite(zoom) && zoom > 0 ? zoom : 60;
  const safeDuration =
    Number.isFinite(duration) && duration > 0 ? duration : 0;
  const effectiveContentDuration =
    typeof contentDuration === "number" &&
    Number.isFinite(contentDuration) &&
    contentDuration > 0
      ? contentDuration
      : safeDuration;
  const safeCurrentTime = Number.isFinite(currentTime) ? currentTime : 0;
  const safeFps = Number.isFinite(fps) && fps > 0 ? fps : 30;

  const major = computeTickInterval(safeZoom);
  const minor = major / 5;

  const majorTicks: number[] = [];
  const majorCount = Math.min(1000, Math.floor(safeDuration / major + 1e-9));
  for (let i = 0; i <= majorCount; i += 1) {
    majorTicks.push(Number((i * major).toFixed(6)));
  }

  const minorTicks: number[] = [];
  const minorCount = Math.min(2000, Math.floor(safeDuration / minor + 1e-9));
  for (let i = 0; i <= minorCount; i += 1) {
    const t = Number((i * minor).toFixed(6));
    if (Math.abs(t / major - Math.round(t / major)) > 1e-6) {
      minorTicks.push(t);
    }
  }

  const rangeEnabled = Boolean(
    previewRange?.enabled && previewRange.end > previewRange.start
  );
  const rangeStartSec = rangeEnabled
    ? Math.max(0, (previewRange?.start ?? 0) / safeFps)
    : 0;
  const rangeEndSec = rangeEnabled
    ? Math.max(rangeStartSec + 1 / safeFps, (previewRange?.end ?? 0) / safeFps)
    : Math.max(0, effectiveContentDuration);

  const beginScrub = (e: ReactMouseEvent) => {
    if (e.button !== 0) return;
    e.preventDefault();
    const rootEl = rootRef.current;
    if (!rootEl) return;

    const seekFromClientX = (clientX: number) => {
      const rect = rootEl.getBoundingClientRect();
      const x = clientX - rect.left;
      if (!Number.isFinite(x)) return;
      onSeek(Math.max(0, x / safeZoom));
    };

    seekFromClientX(e.clientX);

    const handleMove = (ev: MouseEvent) => {
      seekFromClientX(ev.clientX);
    };
    const handleUp = () => {
      window.removeEventListener("mousemove", handleMove);
      window.removeEventListener("mouseup", handleUp);
    };
    window.addEventListener("mousemove", handleMove);
    window.addEventListener("mouseup", handleUp);
  };

  const beginWorkAreaDrag =
    (edge: "start" | "end") => (e: ReactMouseEvent<HTMLDivElement>) => {
      if (e.button !== 0 || !onPreviewRangeChange) return;
      e.stopPropagation();
      e.preventDefault();
      const rootEl = rootRef.current;
      if (!rootEl) return;

      const minFrames = 1;
      const initialStartFrame = Math.round(rangeStartSec * safeFps);
      const initialEndFrame = Math.max(
        initialStartFrame + minFrames,
        Math.round(rangeEndSec * safeFps)
      );

      const updateFromClientX = (clientX: number) => {
        const rect = rootEl.getBoundingClientRect();
        const seconds = Math.max(0, (clientX - rect.left) / safeZoom);
        const frame = Math.round(seconds * safeFps);
        if (edge === "start") {
          const clamped = Math.min(initialEndFrame - minFrames, Math.max(0, frame));
          onPreviewRangeChange(clamped, initialEndFrame, true);
        } else {
          const clamped = Math.max(initialStartFrame + minFrames, frame);
          onPreviewRangeChange(initialStartFrame, clamped, true);
        }
      };

      updateFromClientX(e.clientX);

      const handleMove = (ev: MouseEvent) => updateFromClientX(ev.clientX);
      const handleUp = () => {
        window.removeEventListener("mousemove", handleMove);
        window.removeEventListener("mouseup", handleUp);
      };
      window.addEventListener("mousemove", handleMove);
      window.addEventListener("mouseup", handleUp);
    };

  const handleHandleMouseDown = (e: ReactMouseEvent<HTMLDivElement>) => {
    if (e.button !== 0) return;
    e.stopPropagation();
    beginScrub(e);
  };

  const handleHandleKeyDown = (e: ReactKeyboardEvent<HTMLDivElement>) => {
    const step = e.shiftKey ? major : major / 5;
    if (e.key === "ArrowLeft") {
      e.preventDefault();
      onSeek(Math.max(0, safeCurrentTime - step));
    } else if (e.key === "ArrowRight") {
      e.preventDefault();
      onSeek(safeCurrentTime + step);
    }
  };

  const handleMarkerSeek = onMarkerSeek ?? onSeek;
  const tickHeight = TIME_RULER_HEIGHT - WORK_AREA_HEIGHT;

  return (
    <div
      ref={rootRef}
      data-testid="time-ruler"
      className={`relative shrink-0 select-none overflow-hidden ${
        className ?? ""
      }`}
      style={{
        height: TIME_RULER_HEIGHT,
        backgroundColor: "var(--bg-header)",
        borderBottom: "1px solid var(--border-subtle)",
        cursor: "ew-resize",
      }}
      onMouseDown={beginScrub}
    >
      {/* Precision Tick Track */}
      <div
        className="relative w-full"
        style={{ height: tickHeight }}
      >
        {minorTicks.map((t) => (
          <div
            key={`minor-${t}`}
            className="pointer-events-none absolute bottom-0"
            style={{
              left: t * safeZoom,
              width: 1,
              height: 4,
              backgroundColor: "var(--border-strong)",
              opacity: 0.65,
            }}
          />
        ))}

        {majorTicks.map((t) => (
          <div key={`major-${t}`}>
            <div
              className="pointer-events-none absolute bottom-0"
              style={{
                left: t * safeZoom,
                width: 1,
                height: 11,
                backgroundColor: "var(--border-strong)",
              }}
            />
            <span
              className="pointer-events-none absolute select-none tabular-nums"
              style={{
                left: t === 0 ? 5 : t * safeZoom + 4,
                top: 2,
                fontFamily: "var(--font-mono)",
                fontSize: 10,
                lineHeight: "12px",
                color: "var(--text-muted)",
              }}
            >
              {formatTimeLabel(t)}
            </span>
          </div>
        ))}

        {markers.map((marker) => (
          <MarkerFlag
            key={marker.id}
            marker={marker}
            zoom={safeZoom}
            active={Math.abs(marker.time - safeCurrentTime) <= MARKER_ACTIVE_WINDOW}
            editing={renamingMarkerId === marker.id}
            onSeek={handleMarkerSeek}
            onRename={onMarkerRename}
            onDelete={onMarkerDelete}
            onEditComplete={onRenameComplete}
          />
        ))}
      </div>

      {/* Interactive Work Area / Preview Range Bar (After Effects style) */}
      <div
        data-testid="work-area-bar"
        title={
          rangeEnabled
            ? "Work Area (drag crimson handles to trim, double-click to clear)"
            : "Work Area (drag handles to set preview/loop range)"
        }
        className="relative w-full border-t"
        style={{
          height: WORK_AREA_HEIGHT,
          backgroundColor: "var(--bg-sunken)",
          borderColor: "var(--border-subtle)",
        }}
        onMouseDown={(e) => e.stopPropagation()}
        onDoubleClick={(e) => {
          e.stopPropagation();
          if (rangeEnabled) {
            onPreviewRangeClear?.();
          } else if (onPreviewRangeChange && effectiveContentDuration > 0) {
            const totalFrames = Math.max(
              2,
              Math.round(effectiveContentDuration * safeFps)
            );
            onPreviewRangeChange(0, totalFrames, true);
          }
        }}
      >
        {rangeEndSec > rangeStartSec ? (
          <div
            data-testid="work-area-span"
            data-enabled={rangeEnabled ? "true" : "false"}
            className="absolute bottom-[1px] top-[1px]"
            style={{
              left: rangeStartSec * safeZoom,
              width: Math.max(8, (rangeEndSec - rangeStartSec) * safeZoom),
              backgroundColor: rangeEnabled
                ? "rgba(217, 38, 75, 0.28)"
                : "rgba(168, 168, 181, 0.14)",
              borderTop: rangeEnabled
                ? "1px solid rgba(217, 38, 75, 0.65)"
                : "1px solid rgba(168, 168, 181, 0.24)",
            }}
          >
            {onPreviewRangeChange ? (
              <>
                <div
                  data-testid="work-area-start"
                  role="presentation"
                  title="Drag Work Area In"
                  onMouseDown={beginWorkAreaDrag("start")}
                  className="absolute bottom-0 left-0 top-0 w-1.5 cursor-ew-resize"
                  style={{
                    backgroundColor: rangeEnabled
                      ? "var(--accent-crimson)"
                      : "var(--border-strong)",
                  }}
                />
                <div
                  data-testid="work-area-end"
                  role="presentation"
                  title="Drag Work Area Out"
                  onMouseDown={beginWorkAreaDrag("end")}
                  className="absolute bottom-0 right-0 top-0 w-1.5 cursor-ew-resize"
                  style={{
                    backgroundColor: rangeEnabled
                      ? "var(--accent-crimson)"
                      : "var(--border-strong)",
                  }}
                />
              </>
            ) : null}
          </div>
        ) : null}
      </div>

      {snapGuides.map((guide, index) => (
        <div
          key={`ruler-snap-${guide}-${index}`}
          data-snap-guide={guide}
          className="pointer-events-none absolute top-0 bottom-0"
          style={{
            left: guide * safeZoom,
            borderLeft: "1px dashed var(--accent-amber)",
            opacity: 0.9,
          }}
        />
      ))}

      {/* Razor-sharp 1px Playhead */}
      <div
        className="pointer-events-none absolute top-0 bottom-0 z-10"
        data-testid="ruler-playhead"
        style={{
          left: safeCurrentTime * safeZoom,
          width: 1,
          backgroundColor: "var(--accent-crimson)",
        }}
      />

      <div
        role="slider"
        tabIndex={0}
        aria-label="Playhead"
        aria-valuemin={0}
        aria-valuemax={safeDuration}
        aria-valuenow={Number(safeCurrentTime.toFixed(3))}
        title="Drag playhead"
        data-testid="playhead-handle"
        className="absolute top-0 z-20 flex cursor-ew-resize flex-col items-center focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-[var(--accent-crimson-hover)]"
        style={{
          left: Math.max(26, safeCurrentTime * safeZoom),
          transform: "translateX(-50%)",
        }}
        onMouseDown={handleHandleMouseDown}
        onKeyDown={handleHandleKeyDown}
      >
        <span
          aria-hidden="true"
          className="whitespace-nowrap rounded-b-[2px] px-1 font-mono text-[9.5px] font-semibold leading-[14px] tabular-nums text-white"
          style={{
            backgroundColor: "var(--accent-crimson)",
          }}
        >
          {formatPlayheadPill(safeCurrentTime, safeFps)}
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
    </div>
  );
}

export default TimeRuler;
