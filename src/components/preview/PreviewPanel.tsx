import { useEffect, useMemo, useState } from "react";
import { Crop, Download, Layers, Monitor } from "lucide-react";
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
  writeOverlayFrame?: (
    filePath: string,
    pngBase64: string
  ) => void | Promise<void>;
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

export function PreviewPanel({
  manifest: manifestProp,
  motionSources,
  aspectRatio,
  projectRoot,
  overlayDir,
  writeOverlayFrame,
  overlayFrameLimit,
  onExported,
  hideTransport = false,
  onOpenExport,
  className,
}: PreviewPanelProps) {
  const storeManifest = useEditorStore((state) => state.manifest);
  const manifest = manifestProp === undefined ? storeManifest : manifestProp;
  const currentTime = useEditorStore((state) => state.currentTime);

  const [zoom, setZoom] = useState<ZoomMode>("fit");
  const [showSafeZones, setShowSafeZones] = useState(false);
  const [showOverlays, setShowOverlays] = useState(true);
  const [exportOpen, setExportOpen] = useState(false);
  const [aspect, setAspect] = useState<AspectRatioOption>(
    aspectRatio ?? "project"
  );
  const [canvasAvailable, setCanvasAvailable] = useState(true);

  useEffect(() => {
    if (aspectRatio) setAspect(aspectRatio);
  }, [aspectRatio]);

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

  const activeCount = useMemo(() => {
    if (!manifest) return 0;
    return findActiveClipsAtTime(manifest.clips, currentTime).filter(
      (clip) => !isClipOnHiddenTrack(clip, manifest)
    ).length;
  }, [manifest, currentTime]);

  const showInlineExport = !onOpenExport && !hideTransport;

  return (
    <section
      className={`@container flex h-full min-h-0 w-full flex-col overflow-hidden ${className ?? ""}`}
      aria-label="Video Preview"
      data-testid="preview-panel"
    >
      <span className="sr-only" data-testid="preview-project-name">
        {manifest?.name ?? "Untitled Project"}
      </span>

      {/* Clean frosted Preview header */}
      <header
        className="glass-header flex shrink-0 items-center justify-between gap-2 px-2.5"
        style={{ height: "var(--panel-header-h)" }}
      >
        <div className="flex min-w-0 items-center gap-2">
          <span
            className="inline-flex shrink-0 items-center gap-1.5 text-xs font-semibold"
            style={{ color: "var(--text-primary)" }}
          >
            <Monitor
              className="h-3.5 w-3.5"
              aria-hidden="true"
              style={{ color: "var(--accent-crimson-soft)" }}
            />
            Preview
          </span>

          <div
            className="flex items-center gap-0.5 rounded-[var(--radius-sm)] border p-0.5"
            style={{
              backgroundColor: "rgba(17, 17, 27, 0.55)",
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
                    "h-5 rounded-[4px] px-1.5 text-[10.5px] font-semibold transition-all",
                    active
                      ? "glass-pill-active"
                      : "text-[var(--text-secondary)] hover:text-[var(--text-primary)]",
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

        <div className="flex shrink-0 items-center gap-1.5">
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
              "inline-flex h-6 w-6 items-center justify-center rounded-[var(--radius-sm)] transition-all",
              showOverlays
                ? "glass-pill-active"
                : "glass-pill text-[var(--text-secondary)] hover:text-[var(--text-primary)]",
            ].join(" ")}
          >
            <Layers className="h-3.5 w-3.5" aria-hidden="true" />
          </button>

          <button
            type="button"
            className={[
              "inline-flex h-6 items-center gap-1 rounded-[var(--radius-sm)] px-2 text-[11px] font-medium transition-all",
              showSafeZones
                ? "glass-pill-active"
                : "glass-pill text-[var(--text-secondary)] hover:text-[var(--text-primary)]",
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
              backgroundColor: "rgba(17, 17, 27, 0.55)",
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
                    "h-5 rounded-[4px] px-1.5 text-[10.5px] font-semibold transition-all",
                    active
                      ? "glass-pill-active"
                      : "text-[var(--text-secondary)] hover:text-[var(--text-primary)]",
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

          {showInlineExport ? (
            <button
              type="button"
              className="glass-cta inline-flex h-6 items-center gap-1.5 rounded-[var(--radius-sm)] px-2.5 text-[11px] font-semibold"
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
        style={{ backgroundColor: "rgba(17, 17, 27, 0.72)" }}
      >
        <div
          className="pointer-events-none absolute left-2.5 top-2.5 z-10 flex items-center gap-1.5 rounded-full border px-2.5 py-0.5 text-[10.5px] tabular-nums"
          style={{
            backgroundColor: "rgba(24, 24, 37, 0.78)",
            borderColor: "var(--border-subtle)",
            color: "var(--text-secondary)",
          }}
          data-testid="preview-diagnostics"
        >
          <span
            style={{
              color: canvasAvailable
                ? "var(--accent-crimson-soft)"
                : "var(--text-muted)",
            }}
          >
            {canvasAvailable ? "Canvas 2D" : "Canvas N/A"}
          </span>
          <span aria-hidden="true" style={{ color: "var(--text-muted)" }}>
            ·
          </span>
          <span>
            {hudWidth}×{hudHeight}
          </span>
          <span aria-hidden="true" style={{ color: "var(--text-muted)" }}>
            ·
          </span>
          <span>{hudFps} fps</span>
          <span aria-hidden="true" style={{ color: "var(--text-muted)" }}>
            ·
          </span>
          <span>{activeCount} active</span>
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
        writeOverlayFrame={writeOverlayFrame}
        overlayFrameLimit={overlayFrameLimit}
        onExported={onExported}
      />
    </section>
  );
}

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
