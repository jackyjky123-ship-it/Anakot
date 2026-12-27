import { useEffect, useMemo, useRef, useState } from "react";
import {
  AlertTriangle,
  CheckCircle2,
  Download,
  FolderOpen,
  Loader2,
  RotateCcw,
  X,
} from "lucide-react";
import { useEditorStore } from "../../store/useEditorStore";
import type {
  Clip,
  ExportProgress,
  ExportRequest,
  ExportStatus,
  ProjectManifest,
} from "../../types/project";
import { stripTypeOf } from "../../engine/sequencer";
import { getTimelineDuration } from "../../engine/timelineOps";
import {
  cleanupExportOverlayDir,
  createExportOverlayDir,
  exportVideo,
  onExportProgress,
  saveFileDialog,
  writeOverlayFrameFile,
  type UnlistenFn,
} from "../../lib/tauriBridge";
import {
  drawMotionFrame,
  isClipOnHiddenTrack,
  resolveMotionSource,
} from "./VideoStage";

type ModalStatus = "idle" | ExportStatus;

export interface ExportModalProps {
  open: boolean;
  onClose: () => void;
  /** Overrides the store manifest. */
  manifest?: ProjectManifest | null;
  /** Overrides the manifest / store project root. */
  projectRoot?: string;
  motionSources?: Record<string, string>;
  /** Explicit directory for the motion overlay PNG sequence. */
  overlayDir?: string;
  /** Optional creator for unique project-scoped overlay directories. */
  createOverlayDir?: (projectRoot: string, runId?: string) => Promise<string>;
  /**
   * Optional writer hook for the offscreen overlay PNG pass. Receives the
   * frame path (`<overlayDir>/frame_%06d.png`) and raw PNG bytes (or base64).
   */
  writeOverlayFrame?: (
    filePath: string,
    pngData: Uint8Array | string
  ) => void | Promise<void>;
  /** Optional cleanup hook for temporary overlay directories. */
  cleanupOverlayDir?: (overlayDir: string) => void | Promise<void>;
  overlayFrameLimit?: number;
  onExported?: (outputPath: string) => void;
}

export interface OverlayFrameInfo {
  index: number;
  time: number;
  fileName: string;
  path: string;
}

export interface OverlayPassResult {
  frames: OverlayFrameInfo[];
  skipped: boolean;
  reason: string | null;
  error?: string | null;
  hasMotionClips: boolean;
}

export interface GenerateOverlayFramesOptions {
  manifest: ProjectManifest;
  motionSources?: Record<string, string>;
  overlayDir?: string;
  maxFrames?: number;
  shouldCancel?: () => boolean;
  onFrameProgress?: (completed: number, total: number) => void;
  writeFrame?: (
    frame: OverlayFrameInfo,
    pngData: Uint8Array
  ) => void | Promise<void>;
}

export function buildDefaultOutputPath(
  manifest: ProjectManifest | null | undefined,
  projectRoot?: string
): string {
  const root = (projectRoot ?? manifest?.rootDir ?? "")
    .trim()
    .replace(/[\\/]+$/, "");
  const rawName = (manifest?.name ?? "anakot_export").trim() || "anakot_export";
  const safeName =
    rawName
      .replace(/[^a-zA-Z0-9_-]+/g, "_")
      .replace(/^_+|_+$/g, "") || "anakot_export";
  const fileName = safeName.toLowerCase().endsWith(".mp4")
    ? safeName
    : `${safeName}.mp4`;
  return root ? `${root}/exports/${fileName}` : fileName;
}

function joinPath(dir: string | undefined, fileName: string): string {
  const trimmed = (dir ?? "").trim().replace(/[\\/]+$/, "");
  return trimmed ? `${trimmed}/${fileName}` : fileName;
}

function clampPercent(value: number): number {
  if (!Number.isFinite(value)) return 0;
  return Math.min(100, Math.max(0, value));
}

function formatError(error: unknown): string {
  if (error instanceof Error) return error.message || error.name || "Export failed";
  if (typeof error === "string") return error || "Export failed";
  try {
    const text = String(error);
    return text || "Export failed";
  } catch {
    return "Export failed";
  }
}

function collectVisibleMotionClips(
  manifest: ProjectManifest,
  clips: readonly Clip[] = manifest.clips,
  parentHidden = false,
  visiting: Set<string> = new Set()
): Clip[] {
  const result: Clip[] = [];
  for (const clip of clips) {
    if (!clip || typeof clip !== "object") continue;
    if (!Number.isFinite(clip.duration) || clip.duration <= 0) continue;
    const hidden = parentHidden || isClipOnHiddenTrack(clip, manifest);
    if (hidden) continue;
    const st = stripTypeOf(clip);
    if (st === "motion" || clip.kind === "motion_gfx") {
      result.push(clip);
    } else if (
      st === "meta" &&
      Array.isArray(clip.metaClips) &&
      !visiting.has(clip.id)
    ) {
      visiting.add(clip.id);
      result.push(
        ...collectVisibleMotionClips(manifest, clip.metaClips, hidden, visiting)
      );
      visiting.delete(clip.id);
    }
  }
  return result;
}

async function encodeCanvasToPngBytes(
  canvas: HTMLCanvasElement
): Promise<Uint8Array | null> {
  if (typeof canvas.toBlob !== "function") {
    return null;
  }
  const blob = await new Promise<Blob | null>((resolve) => {
    try {
      canvas.toBlob((result) => resolve(result), "image/png");
    } catch {
      resolve(null);
    }
  });
  if (!blob) return null;
  if (typeof blob.arrayBuffer === "function") {
    const buffer = await blob.arrayBuffer();
    return buffer.byteLength > 0 ? new Uint8Array(buffer) : null;
  }
  if (typeof FileReader !== "undefined") {
    const buffer = await new Promise<ArrayBuffer | null>((resolve) => {
      try {
        const reader = new FileReader();
        reader.onload = () =>
          resolve(reader.result instanceof ArrayBuffer ? reader.result : null);
        reader.onerror = () => resolve(null);
        reader.readAsArrayBuffer(blob);
      } catch {
        resolve(null);
      }
    });
    return buffer && buffer.byteLength > 0 ? new Uint8Array(buffer) : null;
  }
  return null;
}

/**
 * Offscreen Canvas2D pass that renders every motion_gfx frame as a PNG via
 * async `canvas.toBlob` and streams raw bytes directly to disk without
 * accumulating base64 frames in memory.
 */
export async function generateMotionOverlayFrames(
  options: GenerateOverlayFramesOptions
): Promise<OverlayPassResult> {
  const {
    manifest,
    motionSources,
    overlayDir,
    writeFrame,
    shouldCancel,
    onFrameProgress,
  } = options;
  const visibleMotionClips = collectVisibleMotionClips(manifest);
  const hasMotionClips = visibleMotionClips.length > 0;
  if (!hasMotionClips) {
    return {
      frames: [],
      skipped: false,
      reason: "No motion graphics clips",
      error: null,
      hasMotionClips: false,
    };
  }

  const missingSources = visibleMotionClips
    .filter((clip) => !resolveMotionSource(clip, motionSources, manifest))
    .map((clip) => clip.motionModule || clip.name || clip.id);
  if (missingSources.length > 0) {
    const message = `Missing motion module source for: ${missingSources.join(", ")}`;
    return {
      frames: [],
      skipped: false,
      reason: message,
      error: message,
      hasMotionClips: true,
    };
  }

  const duration = getTimelineDuration(manifest.clips);
  if (!Number.isFinite(duration) || duration <= 0) {
    return {
      frames: [],
      skipped: true,
      reason: "Timeline has no duration",
      error: "Timeline has no duration for motion overlays.",
      hasMotionClips: true,
    };
  }

  if (
    typeof document === "undefined" ||
    typeof document.createElement !== "function"
  ) {
    return {
      frames: [],
      skipped: true,
      reason: "Canvas unavailable",
      error: "Canvas is unavailable for rendering motion overlays.",
      hasMotionClips: true,
    };
  }

  const width =
    Number.isFinite(manifest.width) && manifest.width > 0
      ? Math.round(manifest.width)
      : 1920;
  const height =
    Number.isFinite(manifest.height) && manifest.height > 0
      ? Math.round(manifest.height)
      : 1080;

  let canvas: HTMLCanvasElement;
  try {
    canvas = document.createElement("canvas");
    canvas.width = width;
    canvas.height = height;
  } catch {
    return {
      frames: [],
      skipped: true,
      reason: "Canvas unavailable",
      error: "Canvas could not be created for motion overlays.",
      hasMotionClips: true,
    };
  }

  let ctx: CanvasRenderingContext2D | null = null;
  try {
    ctx = canvas.getContext("2d");
  } catch {
    ctx = null;
  }
  if (!ctx) {
    return {
      frames: [],
      skipped: true,
      reason: "Canvas 2D unavailable",
      error: "Canvas 2D context is unavailable for rendering motion overlays.",
      hasMotionClips: true,
    };
  }

  const fps =
    Number.isFinite(manifest.fps) && manifest.fps > 0 ? manifest.fps : 30;
  const totalFrames = Math.max(1, Math.ceil(duration * fps));
  const explicitLimit =
    Number.isFinite(options.maxFrames) && (options.maxFrames ?? 0) > 0
      ? Math.floor(options.maxFrames as number)
      : null;
  const frameCount =
    explicitLimit !== null ? Math.min(totalFrames, explicitLimit) : totalFrames;
  const frames: OverlayFrameInfo[] = [];

  for (let index = 0; index < frameCount; index += 1) {
    if (shouldCancel?.()) {
      return {
        frames,
        skipped: true,
        reason: "Export cancelled",
        error: null,
        hasMotionClips: true,
      };
    }

    const time = index / fps;
    let diagnostics: ReturnType<typeof drawMotionFrame> = [];
    try {
      diagnostics = drawMotionFrame({
        ctx,
        manifest,
        time,
        motionSources,
        width,
        height,
        drawPlaceholders: false,
      });
    } catch (drawError) {
      const msg = `Motion frame render failed at ${time.toFixed(2)}s: ${formatError(drawError)}`;
      return {
        frames,
        skipped: false,
        reason: msg,
        error: msg,
        hasMotionClips: true,
      };
    }

    const failedDiag = diagnostics.find((diag) => !diag.ok && diag.error);
    if (failedDiag) {
      const msg = `Motion graphics error (${failedDiag.modulePath || failedDiag.clipName}): ${failedDiag.error}`;
      return {
        frames,
        skipped: false,
        reason: msg,
        error: msg,
        hasMotionClips: true,
      };
    }

    const pngBytes = await encodeCanvasToPngBytes(canvas);
    if (shouldCancel?.()) {
      return {
        frames,
        skipped: true,
        reason: "Export cancelled",
        error: null,
        hasMotionClips: true,
      };
    }
    if (!pngBytes || pngBytes.byteLength === 0) {
      const msg = "PNG encoding unavailable (canvas.toBlob returned empty data).";
      return {
        frames,
        skipped: true,
        reason: msg,
        error: msg,
        hasMotionClips: true,
      };
    }

    const fileName = `frame_${String(index).padStart(6, "0")}.png`;
    const frame: OverlayFrameInfo = {
      index,
      time,
      fileName,
      path: joinPath(overlayDir, fileName),
    };
    if (writeFrame) {
      await writeFrame(frame, pngBytes);
    }
    frames.push(frame);
    onFrameProgress?.(index + 1, frameCount);

    // Yield back to the UI event loop so Cancel/Close and progress stay responsive.
    await new Promise<void>((resolve) => {
      setTimeout(resolve, 0);
    });
  }

  return { frames, skipped: false, reason: null, error: null, hasMotionClips: true };
}

const statusLabels: Record<ModalStatus, string> = {
  idle: "Ready",
  preparing: "Preparing",
  encoding: "Encoding",
  completed: "Completed",
  failed: "Failed",
};

export function ExportModal({
  open,
  onClose,
  manifest: manifestProp,
  projectRoot: projectRootProp,
  motionSources,
  overlayDir,
  createOverlayDir,
  writeOverlayFrame,
  cleanupOverlayDir,
  overlayFrameLimit,
  onExported,
}: ExportModalProps) {
  const storeManifest = useEditorStore((state) => state.manifest);
  const storeProjectRoot = useEditorStore((state) => state.projectRoot);
  const manifest = manifestProp === undefined ? storeManifest : manifestProp;
  const projectRoot =
    projectRootProp !== undefined
      ? projectRootProp
      : storeProjectRoot || manifest?.rootDir || "";

  const mountedRef = useRef(true);
  const wasOpenRef = useRef(false);
  const runIdRef = useRef(0);
  const activeProgressRef = useRef(false);
  const terminalRef = useRef<"completed" | "failed" | null>(null);
  const unlistenRef = useRef<(() => void) | null>(null);
  const handlerRef = useRef<(payload: ExportProgress) => void>(() => {});

  const [outputPath, setOutputPath] = useState("");
  const [includeMotionOverlays, setIncludeMotionOverlays] = useState(true);
  const [crfInput, setCrfInput] = useState("20");
  const [status, setStatus] = useState<ModalStatus>("idle");
  const [progress, setProgress] = useState<ExportProgress | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [finishedPath, setFinishedPath] = useState<string | null>(null);
  const [overlayNote, setOverlayNote] = useState<string | null>(null);

  const outputPathRef = useRef(outputPath);
  outputPathRef.current = outputPath;

  const defaultOutputPath = useMemo(
    () => buildDefaultOutputPath(manifest, projectRoot),
    [manifest, projectRoot]
  );

  const isExporting = status === "preparing" || status === "encoding";

  // Lifecycle ref for async export work.
  useEffect(() => {
    mountedRef.current = true;
    return () => {
      mountedRef.current = false;
      runIdRef.current += 1;
      activeProgressRef.current = false;
    };
  }, []);

  // Reset the form each time the modal transitions to open.
  useEffect(() => {
    if (open && !wasOpenRef.current) {
      runIdRef.current += 1;
      activeProgressRef.current = false;
      terminalRef.current = null;
      setOutputPath(defaultOutputPath);
      setIncludeMotionOverlays(true);
      setCrfInput("20");
      setStatus("idle");
      setProgress(null);
      setError(null);
      setFinishedPath(null);
      setOverlayNote(null);
    }
    if (!open) {
      runIdRef.current += 1;
      activeProgressRef.current = false;
      const cleanup = unlistenRef.current;
      unlistenRef.current = null;
      if (cleanup) {
        try {
          cleanup();
        } catch {
          // ignore unlisten errors
        }
      }
    }
    wasOpenRef.current = open;
  }, [open, defaultOutputPath]);

  const cleanupProgressListener = () => {
    const fn = unlistenRef.current;
    unlistenRef.current = null;
    if (fn) {
      try {
        fn();
      } catch {
        // ignore unlisten errors
      }
    }
  };

  // Subscribe to export progress while the modal is open; clean up on close
  // or unmount.
  useEffect(() => {
    if (!open) return;

    let disposed = false;
    let unlisten: (() => void) | null = null;
    let resolveUnlistenIntentional = false;

    const cleanup = () => {
      if (unlisten) {
        const fn = unlisten;
        unlisten = null;
        try {
          fn();
        } catch {
          // ignore unlisten errors
        }
      }
    };
    unlistenRef.current = cleanup;

    try {
      const result = onExportProgress((payload) => {
        if (!disposed) handlerRef.current(payload);
      }) as unknown;

      if (typeof result === "function") {
        unlisten = result as () => void;
      } else if (
        result &&
        typeof (result as Promise<unknown>).then === "function"
      ) {
        (result as Promise<UnlistenFn | void>)
          .then((fn) => {
            if (typeof fn !== "function") return;
            if (disposed || unlistenRef.current !== cleanup) {
              // Subscribe resolved after teardown; immediately unsubscribe.
              if (!resolveUnlistenIntentional) {
                try {
                  fn();
                } catch {
                  // ignore
                }
              }
              return;
            }
            unlisten = fn as () => void;
          })
          .catch(() => {
            resolveUnlistenIntentional = true;
          });
      }
    } catch {
      // Subscription failure should not prevent exporting.
    }

    return () => {
      disposed = true;
      activeProgressRef.current = false;
      cleanup();
      if (unlistenRef.current === cleanup) {
        unlistenRef.current = null;
      }
    };
  }, [open]);

  const handleProgressEvent = (payload: ExportProgress) => {
    if (!payload || typeof payload !== "object") return;
    const nextStatus = payload.status;
    if (
      nextStatus !== "preparing" &&
      nextStatus !== "encoding" &&
      nextStatus !== "completed" &&
      nextStatus !== "failed"
    ) {
      return;
    }
    if (!activeProgressRef.current) return;

    const percent = clampPercent(payload.percent);

    if (nextStatus === "preparing" || nextStatus === "encoding") {
      setStatus(nextStatus);
      setProgress({ ...payload, percent });
      return;
    }

    if (nextStatus === "completed") {
      activeProgressRef.current = false;
      terminalRef.current = "completed";
      const finalPath =
        typeof payload.outputPath === "string" && payload.outputPath.trim()
          ? payload.outputPath
          : outputPathRef.current;
      setStatus("completed");
      setFinishedPath(finalPath);
      setError(null);
      setProgress({
        ...payload,
        percent: 100,
        status: "completed",
        outputPath: finalPath,
      });
      return;
    }

    activeProgressRef.current = false;
    terminalRef.current = "failed";
    const message =
      typeof payload.message === "string" && payload.message.trim()
        ? payload.message
        : "Export failed";
    setStatus("failed");
    setError(message);
    setProgress({
      ...payload,
      percent,
      status: "failed",
      message,
    });
  };

  handlerRef.current = handleProgressEvent;

  const handleClose = () => {
    runIdRef.current += 1;
    activeProgressRef.current = false;
    cleanupProgressListener();
    onClose();
  };

  useEffect(() => {
    if (!open || typeof window === "undefined") return;
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.preventDefault();
        event.stopPropagation();
        runIdRef.current += 1;
        activeProgressRef.current = false;
        cleanupProgressListener();
        onClose();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [open, onClose]);

  const handleBrowse = async () => {
    try {
      const selected = await saveFileDialog({
        title: "Export MP4 Video",
        defaultPath: outputPathRef.current || defaultOutputPath,
        filters: [{ name: "MP4 Video", extensions: ["mp4"] }],
      });
      if (typeof selected === "string" && selected.trim().length > 0) {
        setOutputPath(selected);
      }
    } catch (browseError) {
      setError(formatError(browseError));
    }
  };

  const handleExport = async () => {
    const targetPath = outputPath.trim();
    if (!targetPath) {
      setStatus("failed");
      setError("Choose an output file path before exporting.");
      return;
    }
    if (!manifest) {
      setStatus("failed");
      setError("No project is loaded.");
      return;
    }

    let crfValue: number | undefined;
    const crfTrimmed = crfInput.trim();
    if (crfTrimmed !== "") {
      const parsedCrf = Number(crfTrimmed);
      if (!Number.isFinite(parsedCrf) || parsedCrf < 0 || parsedCrf > 51) {
        setStatus("failed");
        setError("CRF must be a number between 0 and 51.");
        return;
      }
      crfValue = Math.round(parsedCrf);
    }

    const duration = getTimelineDuration(manifest.clips);
    const runId = ++runIdRef.current;
    activeProgressRef.current = true;
    terminalRef.current = null;
    setError(null);
    setFinishedPath(null);
    setOverlayNote(null);
    setStatus("preparing");
    setProgress({
      percent: 0,
      currentTimeSec: 0,
      totalDurationSec: duration,
      status: "preparing",
      message: "Preparing export…",
    });

    const root = projectRoot.trim() || manifest.rootDir || "";
    const effectiveCreateOverlayDir = createOverlayDir ?? createExportOverlayDir;
    const effectiveWriteOverlayFrame = writeOverlayFrame ?? writeOverlayFrameFile;
    const effectiveCleanupOverlayDir =
      cleanupOverlayDir ?? cleanupExportOverlayDir;
    let requestOverlayDir: string | undefined = undefined;
    let createdOverlayDir: string | null = null;
    let effectiveIncludeMotionOverlays = false;

    try {
      const hasVisibleMotion = collectVisibleMotionClips(manifest).length > 0;
      if (includeMotionOverlays && hasVisibleMotion && duration > 0) {
        let effectiveDir = overlayDir?.trim() || "";
        if (!effectiveDir) {
          if (!root) {
            throw new Error(
              "A project folder is required to render motion graphics overlays."
            );
          }
          createdOverlayDir = await effectiveCreateOverlayDir(
            root,
            `export_${Date.now()}_${runId}`
          );
          effectiveDir = createdOverlayDir;
        }

        const pass = await generateMotionOverlayFrames({
          manifest,
          motionSources,
          overlayDir: effectiveDir,
          maxFrames: overlayFrameLimit,
          shouldCancel: () =>
            runId !== runIdRef.current || !mountedRef.current,
          onFrameProgress: (done, total) => {
            if (runId !== runIdRef.current || !mountedRef.current) return;
            setProgress({
              percent: Math.round((done / Math.max(1, total)) * 20),
              currentTimeSec: 0,
              totalDurationSec: duration,
              status: "preparing",
              message: `Rendering motion overlay ${done}/${total}…`,
            });
          },
          writeFrame: async (frame, pngBytes) => {
            await effectiveWriteOverlayFrame(frame.path, pngBytes);
          },
        });
        if (runId !== runIdRef.current || !mountedRef.current) return;

        if (pass.error || pass.skipped || pass.frames.length === 0) {
          const failureMessage =
            pass.error ||
            pass.reason ||
            "Motion graphics overlay pass failed (0 frames rendered).";
          activeProgressRef.current = false;
          terminalRef.current = "failed";
          setStatus("failed");
          setError(failureMessage);
          setOverlayNote(`Overlay render failed: ${failureMessage}`);
          setProgress({
            percent: 0,
            currentTimeSec: 0,
            totalDurationSec: duration,
            status: "failed",
            message: failureMessage,
          });
          return;
        }

        setOverlayNote(
          `${pass.frames.length} motion overlay frame${
            pass.frames.length === 1 ? "" : "s"
          } rendered`
        );
        requestOverlayDir = effectiveDir;
        effectiveIncludeMotionOverlays = true;
      } else {
        requestOverlayDir = undefined;
        effectiveIncludeMotionOverlays = false;
      }

      if (runId !== runIdRef.current) return;

      if (activeProgressRef.current) {
        setStatus((prev) => (prev === "preparing" ? "encoding" : prev));
        setProgress((prev) =>
          prev && prev.status === "preparing"
            ? {
                ...prev,
                status: "encoding",
                message: "Starting FFmpeg export…",
              }
            : prev
        );
      }

      const request: ExportRequest = {
        projectRoot: root,
        manifest,
        outputPath: targetPath,
        ...(requestOverlayDir ? { overlayDir: requestOverlayDir } : {}),
        includeMotionOverlays: effectiveIncludeMotionOverlays,
        ...(crfValue !== undefined ? { crf: crfValue } : {}),
      };

      const result = await exportVideo(request);
      if (runId !== runIdRef.current || !mountedRef.current) return;
      if (terminalRef.current === "failed") return;

      const finalPath =
        typeof result === "string" && result.trim().length > 0
          ? result
          : targetPath;
      activeProgressRef.current = false;
      terminalRef.current = "completed";
      setStatus("completed");
      setError(null);
      setFinishedPath(finalPath);
      setProgress({
        percent: 100,
        currentTimeSec: duration,
        totalDurationSec: duration,
        status: "completed",
        message: "Export complete",
        outputPath: finalPath,
      });
      if (onExported) onExported(finalPath);
    } catch (exportError) {
      if (runId !== runIdRef.current || !mountedRef.current) return;
      activeProgressRef.current = false;
      terminalRef.current = "failed";
      const message = formatError(exportError);
      setStatus("failed");
      setError(message);
      setProgress((prev) => ({
        percent: prev ? clampPercent(prev.percent) : 0,
        currentTimeSec: prev?.currentTimeSec ?? 0,
        totalDurationSec: prev?.totalDurationSec ?? duration,
        status: "failed",
        message,
      }));
    } finally {
      if (createdOverlayDir) {
        try {
          await effectiveCleanupOverlayDir(createdOverlayDir);
        } catch {
          // Ignore temporary overlay cleanup failures.
        }
      }
    }
  };

  if (!open) return null;

  const percent =
    status === "completed"
      ? 100
      : progress
        ? clampPercent(progress.percent)
        : 0;
  const statusLabel = statusLabels[status] ?? "Ready";
  const progressColor =
    status === "failed"
      ? "var(--accent-danger)"
      : status === "completed"
        ? "var(--accent-success)"
        : "var(--accent-crimson)";

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/75 p-4"
      onMouseDown={(event) => {
        if (event.target === event.currentTarget) handleClose();
      }}
    >
      <div
        role="dialog"
        aria-modal="true"
        aria-label="Export MP4 Video"
        className="glass-popover flex w-full max-w-lg flex-col overflow-hidden rounded-[var(--radius-md)]"
        style={{
          backgroundColor: "var(--bg-panel)",
          color: "var(--text-primary)",
        }}
      >
        {/* Header */}
        <div
          className="flex items-center justify-between border-b px-4 py-3"
          style={{
            backgroundColor: "var(--bg-header)",
            borderColor: "var(--border-subtle)",
          }}
        >
          <div className="flex items-center gap-2">
            <Download
              className="h-4 w-4"
              style={{ color: "var(--accent-crimson-soft)" }}
              aria-hidden="true"
            />
            <h2 className="text-[13.5px] font-semibold tracking-tight">
              Export MP4 Video
            </h2>
          </div>
          <button
            type="button"
            className="inline-flex h-7 w-7 items-center justify-center rounded-md border border-[var(--border-subtle)] bg-[var(--bg-surface)] text-[var(--text-secondary)] transition-colors hover:border-[var(--border-strong)] hover:bg-[var(--bg-elevated)] hover:text-[var(--text-primary)]"
            onClick={handleClose}
            aria-label="Close modal"
            title="Close"
          >
            <X className="h-3.5 w-3.5" aria-hidden="true" />
          </button>
        </div>

        {/* Body */}
        <div className="flex flex-col gap-3 p-4 text-xs">
          <div
            className="flex flex-wrap items-center gap-x-3 gap-y-1 rounded-md border px-3 py-2"
            style={{
              backgroundColor: "var(--bg-surface)",
              borderColor: "var(--border-subtle)",
              color: "var(--text-secondary)",
            }}
          >
            <span
              className="font-medium"
              style={{ color: "var(--text-primary)" }}
            >
              {manifest?.name ?? "Untitled Project"}
            </span>
            {manifest ? (
              <>
                <span>
                  {manifest.width}×{manifest.height}
                </span>
                <span>{manifest.fps} fps</span>
                <span className="font-mono tabular-nums">
                  {getTimelineDuration(manifest.clips).toFixed(2)}s
                </span>
              </>
            ) : null}
          </div>

          {/* Output path */}
          <div className="flex flex-col gap-1.5">
            <label
              htmlFor="export-output-path"
              className="font-medium"
              style={{ color: "var(--text-secondary)" }}
            >
              Output path
            </label>
            <div className="flex items-center gap-2">
              <input
                id="export-output-path"
                type="text"
                value={outputPath}
                onChange={(event) => setOutputPath(event.target.value)}
                disabled={isExporting}
                placeholder="/path/to/export.mp4"
                className="min-w-0 flex-1 rounded-md border px-2.5 py-1.5 font-mono text-xs outline-none disabled:opacity-60"
                style={{
                  backgroundColor: "var(--bg-canvas)",
                  borderColor: "var(--border-subtle)",
                  color: "var(--text-primary)",
                }}
              />
              <button
                type="button"
                className="inline-flex items-center gap-1.5 rounded-md border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 py-1.5 font-medium text-[var(--text-primary)] transition-colors hover:border-[var(--border-strong)] hover:bg-[var(--bg-elevated)] disabled:cursor-not-allowed disabled:opacity-50"
                onClick={() => {
                  void handleBrowse();
                }}
                disabled={isExporting}
                title="Choose output file"
              >
                <FolderOpen className="h-3.5 w-3.5" aria-hidden="true" />
                Browse
              </button>
            </div>
          </div>

          {/* Options */}
          <div className="flex flex-wrap items-center justify-between gap-3">
            <label className="flex cursor-pointer items-center gap-2">
              <input
                type="checkbox"
                checked={includeMotionOverlays}
                onChange={(event) =>
                  setIncludeMotionOverlays(event.target.checked)
                }
                disabled={isExporting}
                className="h-3.5 w-3.5"
                style={{ accentColor: "var(--accent-amber)" }}
                aria-label="Include motion overlays"
              />
              <span style={{ color: "var(--text-primary)" }}>
                Include motion graphics overlays
              </span>
            </label>

            <label className="flex items-center gap-2">
              <span style={{ color: "var(--text-secondary)" }}>CRF</span>
              <input
                type="number"
                min={0}
                max={51}
                step={1}
                value={crfInput}
                onChange={(event) => setCrfInput(event.target.value)}
                disabled={isExporting}
                className="w-16 rounded-md border px-2 py-1 font-mono text-xs outline-none disabled:opacity-60"
                style={{
                  backgroundColor: "var(--bg-canvas)",
                  borderColor: "var(--border-subtle)",
                  color: "var(--text-primary)",
                }}
                title="CRF quality (0–51, lower is higher quality)"
              />
            </label>
          </div>

          {overlayNote ? (
            <div
              className="rounded-md border px-2.5 py-1.5"
              style={{
                backgroundColor: "var(--bg-surface)",
                borderColor: "var(--border-subtle)",
                color: "var(--text-secondary)",
              }}
              data-testid="export-overlay-note"
            >
              {overlayNote}
            </div>
          ) : null}

          {/* Progress */}
          <div
            className="flex flex-col gap-1.5 rounded-md border p-3"
            style={{
              backgroundColor: "var(--bg-surface)",
              borderColor: "var(--border-subtle)",
            }}
          >
            <div className="flex items-center justify-between gap-2">
              <span
                className="text-xs font-semibold"
                style={{ color: progressColor }}
                data-testid="export-status"
              >
                {statusLabel}
              </span>
              <span
                className="font-mono text-[11px] tabular-nums"
                style={{ color: "var(--text-primary)" }}
                data-testid="export-percent"
              >
                {Math.round(percent)}%
              </span>
            </div>
            <div
              className="h-2 w-full overflow-hidden rounded-full"
              style={{ backgroundColor: "var(--bg-canvas)" }}
              role="progressbar"
              aria-label="Export progress"
              aria-valuemin={0}
              aria-valuemax={100}
              aria-valuenow={Math.round(percent)}
            >
              <div
                className="h-full rounded-full transition-[width] duration-150"
                style={{
                  width: `${Math.max(0, Math.min(100, percent))}%`,
                  backgroundColor: progressColor,
                }}
              />
            </div>
            <div
              className="flex items-center justify-between gap-2 font-mono text-[11px] tabular-nums"
              style={{ color: "var(--text-muted)" }}
            >
              <span className="truncate">
                {progress?.message ??
                  (status === "idle" ? "Ready to export" : statusLabel)}
              </span>
              {progress && status !== "idle" ? (
                <span className="shrink-0">
                  {Math.max(0, progress.currentTimeSec).toFixed(1)}s /{" "}
                  {Math.max(0, progress.totalDurationSec).toFixed(1)}s
                </span>
              ) : null}
            </div>
          </div>

          {/* Error */}
          {error ? (
            <div
              role="alert"
              className="flex flex-col gap-2 rounded-md border px-2.5 py-2"
              style={{
                backgroundColor:
                  "color-mix(in srgb, var(--accent-danger) 12%, var(--bg-surface))",
                borderColor: "var(--accent-danger)",
                color: "var(--text-primary)",
              }}
            >
              <div className="flex items-start gap-2">
                <AlertTriangle
                  className="mt-0.5 h-3.5 w-3.5 shrink-0"
                  style={{ color: "var(--accent-danger)" }}
                  aria-hidden="true"
                />
                <span className="min-w-0 break-words">{error}</span>
              </div>
              {!isExporting ? (
                <div className="flex justify-end">
                  <button
                    type="button"
                    onClick={() => {
                      void handleExport();
                    }}
                    className="glass-pill inline-flex h-6 items-center gap-1 rounded-[var(--radius-sm)] px-2 text-[11px] font-semibold text-[var(--text-primary)]"
                  >
                    <RotateCcw className="h-3 w-3" aria-hidden="true" />
                    Retry
                  </button>
                </div>
              ) : null}
            </div>
          ) : null}

          {/* Success */}
          {status === "completed" && finishedPath ? (
            <div
              className="flex items-start gap-2 rounded-md border px-2.5 py-2"
              style={{
                backgroundColor:
                  "color-mix(in srgb, var(--accent-success) 12%, var(--bg-surface))",
                borderColor: "var(--accent-success)",
                color: "var(--text-primary)",
              }}
              data-testid="export-success"
            >
              <CheckCircle2
                className="mt-0.5 h-3.5 w-3.5 shrink-0"
                style={{ color: "var(--accent-success)" }}
                aria-hidden="true"
              />
              <div className="min-w-0">
                <div className="font-medium">Export complete</div>
                <div
                  className="break-all font-mono text-[11px]"
                  style={{ color: "var(--text-secondary)" }}
                  data-testid="export-success-path"
                >
                  {finishedPath}
                </div>
              </div>
            </div>
          ) : null}
        </div>

        {/* Footer */}
        <div
          className="flex items-center justify-end gap-2 border-t px-4 py-3"
          style={{ borderColor: "var(--border-subtle)" }}
        >
          <button
            type="button"
            className="rounded-md border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3 py-1.5 text-xs font-medium text-[var(--text-primary)] transition-colors hover:border-[var(--border-strong)] hover:bg-[var(--bg-elevated)]"
            onClick={handleClose}
          >
            {isExporting ? "Cancel" : "Close"}
          </button>
          <button
            type="button"
            className="glass-cta inline-flex items-center gap-1.5 rounded-[var(--radius-sm)] px-3 py-1.5 text-xs font-semibold disabled:cursor-not-allowed disabled:opacity-55"
            onClick={() => {
              void handleExport();
            }}
            disabled={isExporting}
            aria-label="Start Export"
            title="Start exporting MP4 with FFmpeg"
          >
            {isExporting ? (
              <Loader2
                className="h-3.5 w-3.5 animate-spin"
                aria-hidden="true"
              />
            ) : (
              <Download className="h-3.5 w-3.5" aria-hidden="true" />
            )}
            {isExporting ? "Exporting…" : "Start Export"}
          </button>
        </div>
      </div>
    </div>
  );
}

export default ExportModal;
