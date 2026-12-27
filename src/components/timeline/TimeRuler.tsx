import { memo, useCallback, useEffect, useMemo, useRef, useState } from "react";
import type {
  MouseEvent as ReactMouseEvent,
  PointerEvent as ReactPointerEvent,
} from "react";
import { getCurrentTime, subscribeCurrentTime } from "../../lib/playbackClock";
import type { Marker, PreviewRange } from "../../types/project";
import { MarkerFlag } from "./MarkerFlag";
import { PlayheadOverlay, formatPlayheadPill } from "./PlayheadOverlay";

export { formatPlayheadPill };

export const TIME_RULER_HEIGHT = 34;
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

interface RulerTickLayerProps {
  zoom: number;
  duration: number;
  fps: number;
}

/**
 * Memoized static ruler ticks + Remotion-style frame/time labels.
 * Recomputes strictly when zoom, duration, or fps changes — never during playback.
 */
const RulerTickLayer = memo(function RulerTickLayer({
  zoom,
  duration,
  fps,
}: RulerTickLayerProps) {
  const { majorTicks, minorTicks, showFrameLabels } = useMemo(() => {
    const major = computeTickInterval(zoom);
    const minor = major / 5;

    const majors: number[] = [];
    const majorCount = Math.min(1000, Math.floor(duration / major + 1e-9));
    for (let i = 0; i <= majorCount; i += 1) {
      majors.push(Number((i * major).toFixed(6)));
    }

    const minors: number[] = [];
    const minorCount = Math.min(2000, Math.floor(duration / minor + 1e-9));
    for (let i = 0; i <= minorCount; i += 1) {
      const t = Number((i * minor).toFixed(6));
      if (Math.abs(t / major - Math.round(t / major)) > 1e-6) {
        minors.push(t);
      }
    }

    return {
      majorTicks: majors,
      minorTicks: minors,
      showFrameLabels: major * zoom >= 56,
    };
  }, [zoom, duration]);

  return (
    <>
      {minorTicks.map((t) => (
        <div
          key={`minor-${t}`}
          className="pointer-events-none absolute bottom-0"
          style={{
            left: t * zoom,
            width: 1,
            height: 4,
            backgroundColor: "var(--border-strong)",
            opacity: 0.65,
          }}
        />
      ))}

      {majorTicks.map((t) => {
        const frameNum = Math.round(t * fps);
        return (
          <div key={`major-${t}`}>
            <div
              className="pointer-events-none absolute bottom-0"
              style={{
                left: t * zoom,
                width: 1,
                height: 11,
                backgroundColor: "var(--border-strong)",
              }}
            />
            <span
              className="pointer-events-none absolute flex items-baseline gap-1 select-none tabular-nums"
              style={{
                left: t === 0 ? 5 : t * zoom + 4,
                top: 2,
                fontFamily: "var(--font-mono)",
                fontSize: 10,
                lineHeight: "12px",
                color: "var(--text-secondary)",
              }}
            >
              <span>{formatTimeLabel(t)}</span>
              {showFrameLabels ? (
                <span
                  data-testid={`ruler-frame-${frameNum}`}
                  style={{
                    fontSize: 9,
                    color: "var(--text-muted)",
                  }}
                >
                  {frameNum}f
                </span>
              ) : null}
            </span>
          </div>
        );
      })}
    </>
  );
});

interface RulerMarkerItemProps {
  marker: Marker;
  zoom: number;
  controlledTime?: number;
  editing: boolean;
  onSeek: (time: number) => void;
  onRename?: (id: string, name: string) => void;
  onDelete?: (id: string) => void;
  onEditComplete?: () => void;
}

/**
 * Isolates marker active-proximity highlight so playback ticks only trigger
 * a re-render on the rare frame when the playhead enters/leaves a marker window.
 */
const RulerMarkerItem = memo(function RulerMarkerItem({
  marker,
  zoom,
  controlledTime,
  editing,
  onSeek,
  onRename,
  onDelete,
  onEditComplete,
}: RulerMarkerItemProps) {
  const [liveActive, setLiveActive] = useState<boolean>(() => {
    const t =
      typeof controlledTime === "number" && Number.isFinite(controlledTime)
        ? controlledTime
        : getCurrentTime();
    return Math.abs(marker.time - t) <= MARKER_ACTIVE_WINDOW;
  });

  useEffect(() => {
    if (typeof controlledTime === "number" && Number.isFinite(controlledTime)) {
      const next = Math.abs(marker.time - controlledTime) <= MARKER_ACTIVE_WINDOW;
      setLiveActive((prev) => (prev === next ? prev : next));
      return;
    }
    const sync = (t: number) => {
      const next = Math.abs(marker.time - t) <= MARKER_ACTIVE_WINDOW;
      setLiveActive((prev) => (prev === next ? prev : next));
    };
    sync(getCurrentTime());
    return subscribeCurrentTime(sync);
  }, [controlledTime, marker.time]);

  return (
    <MarkerFlag
      marker={marker}
      zoom={zoom}
      active={liveActive}
      editing={editing}
      onSeek={onSeek}
      onRename={onRename}
      onDelete={onDelete}
      onEditComplete={onEditComplete}
    />
  );
});

export interface TimeRulerProps {
  /** Timeline zoom in pixels per second. */
  zoom: number;
  /** Total visible ruler span in seconds (ruler width = duration * zoom). */
  duration: number;
  /** Actual project content duration in seconds (used as default work-area span). */
  contentDuration?: number;
  /**
   * Optional externally controlled time for standalone tests.
   * Leave omitted inside TimelinePanel so playback updates bypass React renders.
   */
  currentTime?: number;
  /** Project frame rate used for the MM:SS+FF playhead pill and frame ticks. */
  fps?: number;
  previewRange?: PreviewRange;
  snapGuides?: number[];
  markers?: readonly Marker[];
  renamingMarkerId?: string | null;
  onSeek: (time: number) => void;
  onPreviewRangeChange?: (
    startFrame: number,
    endFrame: number,
    enabled?: boolean
  ) => void;
  onPreviewRangeClear?: () => void;
  onMarkerSeek?: (time: number) => void;
  onMarkerRename?: (id: string, name: string) => void;
  onMarkerDelete?: (id: string) => void;
  onRenameComplete?: () => void;
  className?: string;
}

export const TimeRuler = memo(function TimeRuler({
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
  const pointerDownHandledRef = useRef(false);
  const safeZoom = Number.isFinite(zoom) && zoom > 0 ? zoom : 60;
  const safeDuration =
    Number.isFinite(duration) && duration > 0 ? duration : 0;
  const effectiveContentDuration =
    typeof contentDuration === "number" &&
    Number.isFinite(contentDuration) &&
    contentDuration > 0
      ? contentDuration
      : safeDuration;
  const safeFps = Number.isFinite(fps) && fps > 0 ? fps : 30;
  const major = computeTickInterval(safeZoom);

  const rangeEnabled = Boolean(
    previewRange?.enabled && previewRange.end > previewRange.start
  );
  const rangeStartSec = rangeEnabled
    ? Math.max(0, (previewRange?.start ?? 0) / safeFps)
    : 0;
  const rangeEndSec = rangeEnabled
    ? Math.max(rangeStartSec + 1 / safeFps, (previewRange?.end ?? 0) / safeFps)
    : Math.max(0, effectiveContentDuration);

  const startScrubSession = useCallback(
    (
      clientX: number,
      mode: "pointer" | "mouse",
      pointerId?: number
    ) => {
      const rootEl = rootRef.current;
      if (!rootEl) return;

      const seekFromClientX = (xClient: number) => {
        const rect = rootEl.getBoundingClientRect();
        const x = xClient - rect.left;
        if (!Number.isFinite(x)) return;
        onSeek(Math.max(0, x / safeZoom));
      };

      if (
        mode === "pointer" &&
        typeof pointerId === "number" &&
        typeof rootEl.setPointerCapture === "function"
      ) {
        try {
          rootEl.setPointerCapture(pointerId);
        } catch {
          // pointer capture optional in synthetic environments
        }
      }

      // Immediate seek on press
      seekFromClientX(clientX);

      // Leading + trailing rAF throttle: instant first move, coalesced 60fps subsequent moves
      let rafId: number | null = null;
      let pendingX: number | null = null;

      const flushPending = () => {
        rafId = null;
        if (pendingX !== null) {
          const x = pendingX;
          pendingX = null;
          seekFromClientX(x);
          if (typeof window.requestAnimationFrame === "function") {
            rafId = window.requestAnimationFrame(flushPending);
          }
        }
      };

      const handleMove = (ev: MouseEvent) => {
        if (rafId === null) {
          seekFromClientX(ev.clientX);
          if (typeof window.requestAnimationFrame === "function") {
            rafId = window.requestAnimationFrame(flushPending);
          }
        } else {
          pendingX = ev.clientX;
        }
      };

      const cleanup = () => {
        if (rafId !== null && typeof window.cancelAnimationFrame === "function") {
          window.cancelAnimationFrame(rafId);
          rafId = null;
        }
        if (pendingX !== null) {
          seekFromClientX(pendingX);
          pendingX = null;
        }
        if (mode === "pointer") {
          window.removeEventListener("pointermove", handleMove);
          window.removeEventListener("pointerup", cleanup);
          window.removeEventListener("pointercancel", cleanup);
          if (
            typeof pointerId === "number" &&
            typeof rootEl.releasePointerCapture === "function"
          ) {
            try {
              if (
                typeof rootEl.hasPointerCapture !== "function" ||
                rootEl.hasPointerCapture(pointerId)
              ) {
                rootEl.releasePointerCapture(pointerId);
              }
            } catch {
              // ignore
            }
          }
        } else {
          window.removeEventListener("mousemove", handleMove);
          window.removeEventListener("mouseup", cleanup);
        }
      };

      if (mode === "pointer") {
        window.addEventListener("pointermove", handleMove);
        window.addEventListener("pointerup", cleanup);
        window.addEventListener("pointercancel", cleanup);
      } else {
        window.addEventListener("mousemove", handleMove);
        window.addEventListener("mouseup", cleanup);
      }
    },
    [onSeek, safeZoom]
  );

  const handleScrubPointerDown = useCallback(
    (e: ReactPointerEvent<HTMLDivElement>) => {
      if (e.button !== 0) return;
      e.preventDefault();
      pointerDownHandledRef.current = true;
      startScrubSession(e.clientX, "pointer", e.pointerId);
    },
    [startScrubSession]
  );

  const handleScrubMouseDown = useCallback(
    (e: ReactMouseEvent<HTMLDivElement>) => {
      if (pointerDownHandledRef.current) {
        pointerDownHandledRef.current = false;
        return;
      }
      if (e.button !== 0) return;
      e.preventDefault();
      startScrubSession(e.clientX, "mouse");
    },
    [startScrubSession]
  );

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
          const clamped = Math.min(
            initialEndFrame - minFrames,
            Math.max(0, frame)
          );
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

  const handleMarkerSeek = onMarkerSeek ?? onSeek;
  const tickHeight = TIME_RULER_HEIGHT - WORK_AREA_HEIGHT;

  return (
    <div
      ref={rootRef}
      data-testid="time-ruler"
      className={`studio-no-select relative shrink-0 overflow-hidden ${
        className ?? ""
      }`}
      style={{
        height: TIME_RULER_HEIGHT,
        backgroundColor: "var(--bg-header)",
        borderBottom: "1px solid var(--border-subtle)",
        cursor: "ew-resize",
      }}
      onPointerDown={handleScrubPointerDown}
      onMouseDown={handleScrubMouseDown}
    >
      {/* Precision Tick Track */}
      <div className="relative w-full" style={{ height: tickHeight }}>
        <RulerTickLayer
          zoom={safeZoom}
          duration={safeDuration}
          fps={safeFps}
        />

        {markers.map((marker) => (
          <RulerMarkerItem
            key={marker.id}
            marker={marker}
            zoom={safeZoom}
            controlledTime={currentTime}
            editing={renamingMarkerId === marker.id}
            onSeek={handleMarkerSeek}
            onRename={onMarkerRename}
            onDelete={onMarkerDelete}
            onEditComplete={onRenameComplete}
          />
        ))}
      </div>

      {/* Interactive Work Area / Preview Range Bar */}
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
        onPointerDown={(e) => e.stopPropagation()}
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
                ? "color-mix(in srgb, var(--accent-crimson) 28%, transparent)"
                : "color-mix(in srgb, var(--text-secondary) 14%, transparent)",
              borderTop: rangeEnabled
                ? "1px solid var(--border-crimson)"
                : "1px solid var(--border-strong)",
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

      {/* Zero-re-render Ruler Playhead & Timecode/Frame Pill */}
      <PlayheadOverlay
        mode="ruler"
        zoom={safeZoom}
        fps={safeFps}
        duration={safeDuration}
        stepSeconds={major / 5}
        controlledTime={currentTime}
        onSeek={onSeek}
        onScrubPointerDown={handleScrubPointerDown}
        onScrubMouseDown={handleScrubMouseDown}
      />
    </div>
  );
});

export default TimeRuler;
