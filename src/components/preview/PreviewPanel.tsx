import { memo, useCallback, useEffect, useRef, useState } from "react";
import {
  Crop,
  Download,
  Layers,
  Maximize2,
  Minimize2,
  Monitor,
} from "lucide-react";
import { isEditableTarget } from "../../hooks/useKeyboardShortcuts";
import { getCurrentTime, subscribeCurrentTime } from "../../lib/playbackClock";
import { useEditorStore } from "../../store/useEditorStore";
import type { ProjectManifest } from "../../types/project";
import {
  VideoStage,
  findActiveClipsAtTime,
  isClipOnHiddenTrack,
  type AspectRatioOption,
} from "./VideoStage";
import { TransportBar, type ZoomMode } from "./TransportBar";
import { ExportModal } from "./ExportModal";

export interface PreviewPanelProps {
  /** Overrides the store manifest (optional for integration flexibility). */
  manifest?: ProjectManifest | null;
  /** Map of motion module path -> TypeScript source. */
  motionSources?: Record<string, string>;
  /** Initial/forced aspect override; defaults to project dimensions. */
  aspectRatio?: AspectRatioOption;
  projectRoot?: string;
  overlayDir?: string;
  createOverlayDir?: (projectRoot: string, runId?: string) => Promise<string>;
  writeOverlayFrame?: (
    filePath: string,
    pngData: Uint8Array | string
  ) => void | Promise<void>;
  cleanupOverlayDir?: (overlayDir: string) => void | Promise<void>;
  overlayFrameLimit?: number;
  onExported?: (outputPath: string) => void;
  /** Hides the embedded transport bar when rendered elsewhere. */
  hideTransport?: boolean;
  /** When provided, the TopBar owns the Export trigger (hides inline Export). */
  onOpenExport?: () => void;
  /** Focus a transform field in the Properties inspector (kept for API parity). */
  onFocusTransformField?: (field: "x" | "rotation" | "scale") => void;
  className?: string;
}

const aspectOptions: ReadonlyArray<{
  value: AspectRatioOption;
  label: string;
  title: string;
}> = [
  { value: "project", label: "Auto", title: "Match project aspect ratio" },
  { value: "16:9", label: "16:9", title: "Lock monitor to 16:9" },
  { value: "9:16", label: "9:16", title: "Lock monitor to 9:16" },
  { value: "1:1", label: "1:1", title: "Lock monitor to 1:1" },
];

const zoomOptions: ReadonlyArray<{ value: ZoomMode; label: string }> = [
  { value: "fit", label: "Fit" },
  { value: "50", label: "50%" },
  { value: "100", label: "100%" },
];

function computeActiveCount(
  manifest: ProjectManifest | null | undefined,
  time: number
): number {
  if (!manifest) return 0;
  return findActiveClipsAtTime(manifest.clips, time).filter(
    (clip) => !isClipOnHiddenTrack(clip, manifest)
  ).length;
}

/**
 * Isolated leaf badge updated directly via `playbackClock` so playback ticks
 * never re-render PreviewPanel, its header controls, or ExportModal.
 */
const ActiveClipCountBadge = memo(function ActiveClipCountBadge({
  manifest,
}: {
  manifest: ProjectManifest | null | undefined;
}) {
  const badgeRef = useRef<HTMLSpanElement | null>(null);
  const initialCount = computeActiveCount(manifest, getCurrentTime());

  useEffect(() => {
    const sync = (time: number) => {
      if (badgeRef.current) {
        badgeRef.current.textContent = `${computeActiveCount(manifest, time)} active`;
      }
    };
    sync(getCurrentTime());
    return subscribeCurrentTime(sync);
  }, [manifest]);

  return <span ref={badgeRef}>{initialCount} active</span>;
});

/**
 * Isolated fullscreen scrubber synced transiently via `playbackClock`
 * so playback updates never re-render PreviewPanel.
 */
const FullscreenScrubber = memo(function FullscreenScrubber({
  duration,
  fps,
  onSeek,
}: {
  duration: number;
  fps: number;
  onSeek: (time: number) => void;
}) {
  const inputRef = useRef<HTMLInputElement | null>(null);
  const clampSafe = (t: number) =>
    Number.isFinite(t) ? Math.max(0, Math.min(duration || t, t)) : 0;

  useEffect(() => {
    const sync = (time: number) => {
      if (inputRef.current) {
        inputRef.current.value = String(clampSafe(time));
      }
    };
    sync(getCurrentTime());
    return subscribeCurrentTime(sync);
  }, [duration]);

  return (
    <div
      data-testid="preview-fullscreen-scrubber"
      className="flex shrink-0 items-center gap-2 border-t px-3 py-1.5"
      style={{
        backgroundColor: "var(--bg-header)",
        borderColor: "var(--border-subtle)",
      }}
    >
      <input
        ref={inputRef}
        type="range"
        min={0}
        max={duration}
        step={1 / fps}
        defaultValue={clampSafe(getCurrentTime())}
        aria-label="Fullscreen timeline scrubber"
        onChange={(event) => onSeek(Number(event.target.value))}
        className="studio-slider w-full"
      />
    </div>
  );
});

export const PreviewPanel = memo(function PreviewPanel({
  manifest: manifestProp,
  motionSources,
  aspectRatio,
  projectRoot,
  overlayDir,
  createOverlayDir,
  writeOverlayFrame,
  cleanupOverlayDir,
  overlayFrameLimit,
  onExported,
  hideTransport = false,
  onOpenExport,
  className,
}: PreviewPanelProps) {
  // Intentionally do NOT subscribe to `currentTime` here so 60fps playback
  // ticks cause 0 React re-renders on PreviewPanel chrome and modals.
  const storeManifest = useEditorStore((state) => state.manifest);
  const manifest = manifestProp === undefined ? storeManifest : manifestProp;
  const duration = useEditorStore((state) => state.duration);
  const setCurrentTime = useEditorStore((state) => state.setCurrentTime);

  const panelRef = useRef<HTMLElement | null>(null);
  const [zoom, setZoom] = useState<ZoomMode>("fit");
  const [showSafeZones, setShowSafeZones] = useState(false);
  const [showOverlays, setShowOverlays] = useState(true);
  const [exportOpen, setExportOpen] = useState(false);
  const [isMaximized, setIsMaximized] = useState(false);
  const [aspect, setAspect] = useState<AspectRatioOption>(
    aspectRatio ?? "project"
  );
  const [canvasAvailable, setCanvasAvailable] = useState(true);

  useEffect(() => {
    if (aspectRatio) setAspect(aspectRatio);
  }, [aspectRatio]);

  const enterMaximize = useCallback(() => {
    setIsMaximized(true);
    const el = panelRef.current;
    if (
      el &&
      typeof el.requestFullscreen === "function" &&
      typeof document !== "undefined" &&
      document.fullscreenElement !== el
    ) {
      Promise.resolve(el.requestFullscreen()).catch(() => {
        // Fallback: stay in full-window maximized mode when OS fullscreen is blocked
      });
    }
  }, []);

  const exitMaximize = useCallback(() => {
    setIsMaximized(false);
    if (
      typeof document !== "undefined" &&
      document.fullscreenElement &&
      typeof document.exitFullscreen === "function"
    ) {
      Promise.resolve(document.exitFullscreen()).catch(() => {});
    }
  }, []);

  const toggleMaximize = useCallback(() => {
    if (isMaximized) exitMaximize();
    else enterMaximize();
  }, [enterMaximize, exitMaximize, isMaximized]);

  useEffect(() => {
    if (typeof document === "undefined") return;
    const handleFullscreenChange = () => {
      if (!document.fullscreenElement) {
        setIsMaximized(false);
      }
    };
    document.addEventListener("fullscreenchange", handleFullscreenChange);
    return () => {
      document.removeEventListener("fullscreenchange", handleFullscreenChange);
    };
  }, []);

  useEffect(() => {
    if (typeof window === "undefined") return;
    const handleKeyDown = (event: KeyboardEvent) => {
      if (event.defaultPrevented) return;
      if (event.key === "Escape" && isMaximized) {
        event.preventDefault();
        event.stopPropagation();
        exitMaximize();
        return;
      }
      if (
        !event.metaKey &&
        !event.ctrlKey &&
        !event.altKey &&
        !event.shiftKey &&
        event.key.toLowerCase() === "f" &&
        !isEditableTarget(event.target)
      ) {
        event.preventDefault();
        event.stopPropagation();
        toggleMaximize();
      }
    };
    window.addEventListener("keydown", handleKeyDown);
    return () => window.removeEventListener("keydown", handleKeyDown);
  }, [exitMaximize, isMaximized, toggleMaximize]);

  const hudWidth =
    manifest && Number.isFinite(manifest.width) && manifest.width > 0
      ? Math.round(manifest.width)
      : 1920;
  const hudHeight =
    manifest && Number.isFinite(manifest.height) && manifest.height > 0
      ? Math.round(manifest.height)
      : 1080;
  const hudFps =
    manifest && Number.isFinite(manifest.fps) && manifest.fps > 0
      ? manifest.fps
      : 30;

  const showInlineExport = !onOpenExport && !hideTransport;
  const safeDuration =
    Number.isFinite(duration) && duration > 0 ? duration : 0;

  return (
    <section
      ref={panelRef}
      className={
        isMaximized
          ? "@container fixed inset-0 z-50 flex h-screen w-screen flex-col overflow-hidden bg-[var(--bg-canvas)]"
          : `@container flex h-full min-h-0 w-full flex-col overflow-hidden ${className ?? ""}`
      }
      aria-label="Video Preview"
      data-testid="preview-panel"
      data-maximized={isMaximized ? "true" : "false"}
    >
      <span className="sr-only" data-testid="preview-project-name">
        {manifest?.name ?? "Untitled Project"}
      </span>

      {/* Docked Program Monitor header */}
      <header
        className="studio-tab-bar studio-no-select flex shrink-0 items-center justify-between gap-2 pr-2"
        style={{ height: "var(--panel-header-h)" }}
      >
        <div className="flex h-full min-w-0 items-center gap-2">
          <span
            onDoubleClick={toggleMaximize}
            title="Double-click to toggle full screen preview (F)"
            className="inline-flex h-full shrink-0 cursor-default select-none items-center gap-1.5 border-r px-2.5 text-[11.5px] font-semibold"
            style={{
              backgroundColor: "var(--bg-panel)",
              borderColor: "var(--border-subtle)",
              color: "var(--text-primary)",
              boxShadow: "inset 0 2px 0 0 var(--accent-crimson)",
            }}
          >
            <Monitor
              className="h-3.5 w-3.5"
              aria-hidden="true"
              style={{ color: "var(--text-secondary)" }}
            />
            Preview
          </span>

          <div
            className="flex items-center gap-0.5 rounded-[var(--radius-sm)] border p-0.5"
            style={{
              backgroundColor: "var(--bg-sunken)",
              borderColor: "var(--border-subtle)",
            }}
            role="group"
            aria-label="Aspect ratio"
          >
            {aspectOptions.map((option) => {
              const active = aspect === option.value;
              return (
                <button
                  key={option.value}
                  type="button"
                  className={[
                    "h-[18px] rounded-[2px] px-1.5 font-mono text-[10px] font-medium transition-colors",
                    active
                      ? "bg-[var(--bg-surface1)] text-[var(--text-primary)]"
                      : "text-[var(--text-muted)] hover:text-[var(--text-primary)]",
                  ].join(" ")}
                  onClick={() => setAspect(option.value)}
                  aria-pressed={active}
                  title={option.title}
                >
                  {option.label}
                </button>
              );
            })}
          </div>
        </div>

        <div className="flex shrink-0 items-center gap-1">
          <button
            type="button"
            aria-label="Toggle overlays"
            aria-pressed={showOverlays}
            title={
              showOverlays
                ? "Hide selection handles & overlays"
                : "Show selection handles & overlays"
            }
            onClick={() => setShowOverlays((prev) => !prev)}
            className={[
              "inline-flex h-[22px] w-[22px] items-center justify-center rounded-[var(--radius-sm)] border transition-colors",
              showOverlays
                ? "border-[var(--border-strong)] bg-[var(--bg-surface1)] text-[var(--text-primary)]"
                : "border-transparent text-[var(--text-muted)] hover:bg-[var(--bg-surface)] hover:text-[var(--text-primary)]",
            ].join(" ")}
          >
            <Layers className="h-3.5 w-3.5" aria-hidden="true" />
          </button>

          <button
            type="button"
            className={[
              "inline-flex h-[22px] items-center gap-1 rounded-[var(--radius-sm)] border px-1.5 text-[10.5px] font-medium transition-colors",
              showSafeZones
                ? "border-[var(--accent-crimson)] bg-[var(--marquee-fill)] text-[var(--text-primary)]"
                : "border-transparent text-[var(--text-secondary)] hover:bg-[var(--bg-surface)] hover:text-[var(--text-primary)]",
            ].join(" ")}
            onClick={() => setShowSafeZones((prev) => !prev)}
            aria-pressed={showSafeZones}
            title="Toggle title/action safe zones"
          >
            <Crop className="h-3 w-3" aria-hidden="true" />
            Safe zones
          </button>

          <div
            className="flex items-center gap-0.5 rounded-[var(--radius-sm)] border p-0.5"
            style={{
              backgroundColor: "var(--bg-sunken)",
              borderColor: "var(--border-subtle)",
            }}
            role="group"
            aria-label="Preview zoom"
          >
            {zoomOptions.map((option) => {
              const active = zoom === option.value;
              return (
                <button
                  key={option.value}
                  type="button"
                  className={[
                    "h-[18px] rounded-[2px] px-1.5 font-mono text-[10px] font-medium transition-colors",
                    active
                      ? "bg-[var(--bg-surface1)] text-[var(--text-primary)]"
                      : "text-[var(--text-muted)] hover:text-[var(--text-primary)]",
                  ].join(" ")}
                  onClick={() => setZoom(option.value)}
                  aria-pressed={active}
                  title={`Preview zoom ${option.label}`}
                >
                  {option.label}
                </button>
              );
            })}
          </div>

          <button
            type="button"
            aria-label={
              isMaximized ? "Exit fullscreen preview" : "Maximize preview"
            }
            aria-pressed={isMaximized}
            title={
              isMaximized
                ? "Exit fullscreen preview (Esc or F)"
                : "Maximize preview to fullscreen (F)"
            }
            data-testid="preview-maximize-btn"
            onClick={toggleMaximize}
            className={[
              "inline-flex h-[22px] items-center justify-center gap-1 rounded-[var(--radius-sm)] border transition-colors",
              isMaximized
                ? "border-[var(--accent-crimson)] bg-[var(--marquee-fill)] px-1.5 text-[10.5px] font-medium text-[var(--text-primary)]"
                : "w-[22px] border-transparent text-[var(--text-secondary)] hover:border-[var(--border-subtle)] hover:bg-[var(--bg-surface)] hover:text-[var(--text-primary)]",
            ].join(" ")}
          >
            {isMaximized ? (
              <>
                <Minimize2 className="h-3.5 w-3.5" aria-hidden="true" />
                <span>Exit</span>
              </>
            ) : (
              <Maximize2 className="h-3.5 w-3.5" aria-hidden="true" />
            )}
          </button>

          {showInlineExport ? (
            <button
              type="button"
              className="glass-cta ml-0.5 inline-flex h-[22px] items-center gap-1 rounded-[var(--radius-sm)] px-2 text-[11px] font-semibold"
              onClick={() => setExportOpen(true)}
              title="Export MP4 video"
            >
              <Download className="h-3 w-3" aria-hidden="true" />
              Export
            </button>
          ) : null}
        </div>
      </header>

      {/* Interactive preview stage */}
      <div
        className="relative flex min-h-0 min-w-0 flex-1"
        style={{ backgroundColor: "var(--bg-canvas)" }}
      >
        <div
          className="pointer-events-none absolute left-2 top-2 z-10 flex items-center gap-1.5 rounded-[2px] border px-2 py-0.5 font-mono text-[10px] tabular-nums"
          style={{
            backgroundColor: "color-mix(in srgb, var(--bg-canvas) 84%, transparent)",
            borderColor: "var(--border-subtle)",
            color: "var(--text-secondary)",
          }}
          data-testid="preview-diagnostics"
        >
          <span
            style={{
              color: canvasAvailable
                ? "var(--text-primary)"
                : "var(--text-muted)",
            }}
          >
            {canvasAvailable ? "Canvas 2D" : "Canvas N/A"}
          </span>
          <span aria-hidden="true" style={{ color: "var(--border-strong)" }}>
            |
          </span>
          <span>
            {hudWidth}×{hudHeight}
          </span>
          <span aria-hidden="true" style={{ color: "var(--border-strong)" }}>
            |
          </span>
          <span>{hudFps} fps</span>
          <span aria-hidden="true" style={{ color: "var(--border-strong)" }}>
            |
          </span>
          <ActiveClipCountBadge manifest={manifest} />
        </div>

        <VideoStage
          manifest={manifestProp}
          motionSources={motionSources}
          aspectRatio={aspect}
          zoom={zoom}
          showSafeZones={showSafeZones}
          showOverlays={showOverlays}
          onCanvasAvailabilityChange={setCanvasAvailable}
        />
      </div>

      {/* Cinema scrubber bar when maximized so you can seek anywhere in fullscreen */}
      {isMaximized && safeDuration > 0 ? (
        <FullscreenScrubber
          duration={safeDuration}
          fps={hudFps}
          onSeek={setCurrentTime}
        />
      ) : null}

      {/* Centered TransportBar directly underneath the Preview stage */}
      {!hideTransport ? (
        <TransportBar zoom={zoom} onZoomChange={setZoom} />
      ) : null}

      {/* Export modal */}
      <ExportModal
        open={exportOpen}
        onClose={() => setExportOpen(false)}
        manifest={manifestProp === undefined ? undefined : manifestProp}
        projectRoot={projectRoot}
        motionSources={motionSources}
        overlayDir={overlayDir}
        createOverlayDir={createOverlayDir}
        writeOverlayFrame={writeOverlayFrame}
        cleanupOverlayDir={cleanupOverlayDir}
        overlayFrameLimit={overlayFrameLimit}
        onExported={onExported}
      />
    </section>
  );
});

export {
  drawMotionFrame,
  findActiveClipsAtTime,
  resolveActiveClips,
  resolveMotionSource,
} from "./VideoStage";
export { formatTimecode } from "./TransportBar";
export {
  buildDefaultOutputPath,
  generateMotionOverlayFrames,
} from "./ExportModal";
export type { AspectRatioOption, AspectRatioPreset } from "./VideoStage";
export type { ZoomMode } from "./TransportBar";

export default PreviewPanel;
