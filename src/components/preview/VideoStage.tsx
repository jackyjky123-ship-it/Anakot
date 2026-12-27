import {
  memo,
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
  type CSSProperties,
  type MouseEvent as ReactMouseEvent,
  type PointerEvent as ReactPointerEvent,
} from "react";
import { Film } from "lucide-react";
import { useEditorStore } from "../../store/useEditorStore";
import type { Clip, ProjectManifest } from "../../types/project";
import { resolveClipStateAtTime } from "../../engine/keyframes";
import { resolvePreviewRange } from "../../engine/previewRange";
import { renderMotion } from "../../engine/motionRunner";
import {
  CanvasBufferPool,
  computePreviewBufferSize,
  renderCompositedFrame,
  resolveMotionSource,
} from "../../engine/compositor";
import {
  evaluateFrame,
  isVisualStrip,
  resolveActiveClips as resolveSequencerActiveClips,
  stripTypeOf,
  type EvaluatedFrame,
  type EvaluatedLayer,
} from "../../engine/sequencer";
import { channelOfTrack } from "../../engine/normalizeManifest";
import { getTimelineDuration, isClipLocked } from "../../engine/timelineOps";
import { convertFileSrc } from "../../lib/tauriBridge";
import type { ZoomMode } from "./TransportBar";
import {
  clientPointToCanvasPoint,
  hitTestSelectObject,
  isPointSelectionGesture,
  type StageViewportRect,
} from "./selectObjectGeometry";

export { resolveMotionSource };

export type AspectRatioPreset = "16:9" | "9:16" | "1:1";
export type AspectRatioOption = AspectRatioPreset | "project";

export interface VideoStageProps {
  /** Overrides the manifest from the store (undefined uses the store). */
  manifest?: ProjectManifest | null;
  /** Map of motion module path -> TypeScript source. */
  motionSources?: Record<string, string>;
  /** Aspect override; defaults to the manifest dimensions. */
  aspectRatio?: AspectRatioOption;
  zoom?: ZoomMode;
  showSafeZones?: boolean;
  showOverlays?: boolean;
  /** Reports whether a 2D canvas context is available for the HUD. */
  onCanvasAvailabilityChange?: (available: boolean) => void;
  className?: string;
}

export interface MotionDiagnostic {
  clipId: string;
  clipName: string;
  modulePath: string;
  ok: boolean;
  error: string | null;
}

export interface DrawMotionFrameOptions {
  ctx: CanvasRenderingContext2D;
  manifest: ProjectManifest;
  time: number;
  motionSources?: Record<string, string>;
  width?: number;
  height?: number;
  showSafeZones?: boolean;
  selectedClipIds?: readonly string[];
  drawPlaceholders?: boolean;
}

const MOTION_ACCENT = "#89B4FA";
const AMBER_ACCENT = "#E11D48";
const CHECKER_DARK = "#11111B";
const CHECKER_LIGHT = "#181825";

let cachedCheckerTile: HTMLCanvasElement | null = null;

function getCheckerTileCanvas(): HTMLCanvasElement | null {
  if (cachedCheckerTile) return cachedCheckerTile;
  if (typeof document === "undefined") return null;
  try {
    const tile = document.createElement("canvas");
    const size = 16;
    tile.width = size * 2;
    tile.height = size * 2;
    const tileCtx = tile.getContext("2d");
    if (!tileCtx) return null;
    tileCtx.fillStyle = CHECKER_DARK;
    tileCtx.fillRect(0, 0, size * 2, size * 2);
    tileCtx.fillStyle = CHECKER_LIGHT;
    tileCtx.fillRect(0, 0, size, size);
    tileCtx.fillRect(size, size, size, size);
    cachedCheckerTile = tile;
    return tile;
  } catch {
    return null;
  }
}

/**
 * Draw a subtle dark Blender VSE transparency checkerboard behind the
 * already-composited frame using `destination-over`.
 */
function drawTransparencyCheckerboard(
  ctx: CanvasRenderingContext2D,
  width: number,
  height: number
): void {
  if (width <= 0 || height <= 0) return;
  let saved = false;
  try {
    if (typeof ctx.save === "function") {
      ctx.save();
      saved = true;
    }
    if (typeof ctx.setTransform === "function") {
      ctx.setTransform(1, 0, 0, 1, 0, 0);
    }
    ctx.globalAlpha = 1;
    ctx.globalCompositeOperation = "destination-over";
    const tile = getCheckerTileCanvas();
    const pattern =
      tile && typeof ctx.createPattern === "function"
        ? ctx.createPattern(tile, "repeat")
        : null;
    if (pattern) {
      ctx.fillStyle = pattern;
      ctx.fillRect(0, 0, width, height);
    } else {
      ctx.fillStyle = CHECKER_DARK;
      ctx.fillRect(0, 0, width, height);
    }
  } catch {
    // Best-effort backdrop rendering on partial contexts.
  } finally {
    if (saved) {
      try {
        ctx.restore();
      } catch {
        // ignore
      }
    }
  }
}

function clamp(value: number, min: number, max: number): number {
  if (!Number.isFinite(value)) return min;
  return Math.min(max, Math.max(min, value));
}

function formatErrorMessage(error: unknown): string {
  if (error instanceof Error) {
    return error.message || error.name || "Unknown error";
  }
  if (typeof error === "string") return error || "Unknown error";
  try {
    return String(error);
  } catch {
    return "Unknown error";
  }
}

/**
 * Return clips active on the timeline at `time`.
 * Intervals are half-open: a clip is active for
 * `[timelineStart, timelineStart + duration)`.
 * Delegates to the shared sequencer evaluation engine.
 */
export function resolveActiveClips(
  clips: readonly Clip[],
  time: number
): Clip[] {
  return resolveSequencerActiveClips(clips, time);
}

/** Alias for {@link resolveActiveClips}. */
export const findActiveClipsAtTime = resolveActiveClips;

/** True when the clip's track is hidden from the preview compositor. */
export function isClipOnHiddenTrack(
  clip: Clip,
  manifest: ProjectManifest | null | undefined
): boolean {
  if (!manifest) return false;
  const track = manifest.tracks.find((entry) => entry.id === clip.trackId);
  return Boolean(track?.hidden);
}

function drawDashedRect(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  width: number,
  height: number,
  color: string,
  lineWidth: number,
  dash: number[]
): void {
  try {
    ctx.strokeStyle = color;
    ctx.lineWidth = lineWidth;
    if (typeof ctx.setLineDash === "function") ctx.setLineDash(dash);
    ctx.strokeRect(x, y, width, height);
  } catch {
    // Broken/partial canvas contexts are ignored.
  }
}

function drawSafeZones(
  ctx: CanvasRenderingContext2D,
  width: number,
  height: number
): void {
  try {
    ctx.save();
    const line = Math.max(1, Math.min(width, height) / 540);
    drawDashedRect(
      ctx,
      width * 0.05,
      height * 0.05,
      width * 0.9,
      height * 0.9,
      "rgba(241, 245, 249, 0.55)",
      line,
      [10, 8]
    );
    drawDashedRect(
      ctx,
      width * 0.1,
      height * 0.1,
      width * 0.8,
      height * 0.8,
      "rgba(245, 158, 11, 0.65)",
      line,
      [8, 6]
    );
    if (typeof ctx.setLineDash === "function") ctx.setLineDash([]);
    ctx.strokeStyle = "rgba(241, 245, 249, 0.28)";
    ctx.lineWidth = line;
    ctx.beginPath();
    ctx.moveTo(width / 2, 0);
    ctx.lineTo(width / 2, height);
    ctx.moveTo(0, height / 2);
    ctx.lineTo(width, height / 2);
    ctx.stroke();
    ctx.restore();
  } catch {
    try {
      ctx.restore();
    } catch {
      // ignore
    }
  }
}

/**
 * Draw a crisp Blender-style active-strip selection frame (thin amber outline,
 * corner ticks, and center pivot crosshair) when a single visual strip is
 * selected and active at `time`.
 */
function drawSelectionOutlines(
  ctx: CanvasRenderingContext2D,
  manifest: ProjectManifest,
  time: number,
  width: number,
  height: number,
  selectedClipIds?: readonly string[]
): void {
  if (!selectedClipIds || selectedClipIds.length !== 1) return;
  const targetId = selectedClipIds[0];
  const clip = resolveActiveClips(manifest.clips, time).find(
    (candidate) =>
      candidate.id === targetId &&
      !isClipOnHiddenTrack(candidate, manifest) &&
      isVisualStrip(candidate)
  );
  if (!clip) return;

  const localTime = Math.max(
    0,
    Math.min(clip.duration, time - clip.timelineStart)
  );
  const resolved = resolveClipStateAtTime(clip, localTime);
  const transform = resolved.transform;
  const tx = Number.isFinite(transform.x) ? transform.x : 0;
  const ty = Number.isFinite(transform.y) ? transform.y : 0;
  const rotation = Number.isFinite(transform.rotation) ? transform.rotation : 0;
  const scale = Number.isFinite(transform.scale) ? transform.scale : 1;
  const safeAbsScale = Math.max(0.05, Math.abs(scale));
  const invScale = 1 / safeAbsScale;
  const minDim = Math.min(width, height);
  const baseLine = Math.max(1.5, minDim / 540);
  const halfW = width / 2;
  const halfH = height / 2;
  const tickLen = Math.min(minDim * 0.14, minDim * 0.035 * invScale);
  const crossLen = Math.min(minDim * 0.08, minDim * 0.018 * invScale);
  const cornerDot = Math.min(minDim * 0.025, baseLine * 2.4 * invScale);

  let saved = false;
  try {
    if (typeof ctx.save !== "function") return;
    ctx.save();
    saved = true;
    ctx.globalAlpha = 1;
    ctx.globalCompositeOperation = "source-over";
    ctx.translate(halfW + tx, halfH + ty);
    ctx.rotate((rotation * Math.PI) / 180);
    ctx.scale(scale, scale);

    // Thin solid amber selection outline
    if (typeof ctx.setLineDash === "function") ctx.setLineDash([]);
    ctx.strokeStyle = AMBER_ACCENT;
    ctx.lineWidth = baseLine * invScale;
    ctx.strokeRect(-halfW, -halfH, width, height);

    // Corner bracket ticks & crisp corner handles
    if (
      typeof ctx.beginPath === "function" &&
      typeof ctx.moveTo === "function" &&
      typeof ctx.lineTo === "function" &&
      typeof ctx.stroke === "function"
    ) {
      ctx.lineWidth = baseLine * 1.9 * invScale;
      ctx.beginPath();
      // Top-left
      ctx.moveTo(-halfW, -halfH + tickLen);
      ctx.lineTo(-halfW, -halfH);
      ctx.lineTo(-halfW + tickLen, -halfH);
      // Top-right
      ctx.moveTo(halfW - tickLen, -halfH);
      ctx.lineTo(halfW, -halfH);
      ctx.lineTo(halfW, -halfH + tickLen);
      // Bottom-right
      ctx.moveTo(halfW, halfH - tickLen);
      ctx.lineTo(halfW, halfH);
      ctx.lineTo(halfW - tickLen, halfH);
      // Bottom-left
      ctx.moveTo(-halfW + tickLen, halfH);
      ctx.lineTo(-halfW, halfH);
      ctx.lineTo(-halfW, halfH - tickLen);
      ctx.stroke();

      // Center pivot crosshair
      ctx.lineWidth = baseLine * 1.15 * invScale;
      ctx.beginPath();
      ctx.moveTo(-crossLen, 0);
      ctx.lineTo(crossLen, 0);
      ctx.moveTo(0, -crossLen);
      ctx.lineTo(0, crossLen);
      ctx.stroke();
    }

    // Small corner & center pivot dots (also work on partial mocks)
    ctx.fillStyle = AMBER_ACCENT;
    const halfDot = cornerDot / 2;
    ctx.fillRect(-halfW - halfDot, -halfH - halfDot, cornerDot, cornerDot);
    ctx.fillRect(halfW - halfDot, -halfH - halfDot, cornerDot, cornerDot);
    ctx.fillRect(halfW - halfDot, halfH - halfDot, cornerDot, cornerDot);
    ctx.fillRect(-halfW - halfDot, halfH - halfDot, cornerDot, cornerDot);
    ctx.fillRect(-halfDot, -halfDot, cornerDot, cornerDot);
  } catch {
    // Selection outline drawing is best-effort.
  } finally {
    if (saved) {
      try {
        ctx.restore();
      } catch {
        // ignore
      }
    }
  }
}

function drawMotionPlaceholder(
  ctx: CanvasRenderingContext2D,
  width: number,
  height: number,
  label: string
): void {
  try {
    if (typeof ctx.save !== "function") return;
    ctx.save();
    const boxW = width * 0.56;
    const boxH = Math.max(60, height * 0.16);
    const boxX = (width - boxW) / 2;
    const boxY = (height - boxH) / 2;
    drawDashedRect(
      ctx,
      boxX,
      boxY,
      boxW,
      boxH,
      MOTION_ACCENT,
      Math.max(2, Math.min(width, height) / 480),
      [12, 8]
    );
    if (typeof ctx.fillText === "function") {
      if (typeof ctx.setLineDash === "function") ctx.setLineDash([]);
      ctx.fillStyle = MOTION_ACCENT;
      ctx.font = `600 ${Math.max(16, Math.round(height * 0.034))}px "Inter", system-ui, sans-serif`;
      ctx.textAlign = "center";
      ctx.textBaseline = "middle";
      ctx.fillText(
        label.length > 42 ? `${label.slice(0, 41)}…` : label,
        width / 2,
        height / 2
      );
    }
    ctx.restore();
  } catch {
    try {
      ctx.restore();
    } catch {
      // ignore
    }
  }
}

interface ActiveMotionDrawItem {
  clip: Clip;
  localTime: number;
  channel: number;
  nestedChannel: number;
  orderIndex: number;
  parentOpacity: number;
}

/**
 * Collect all active visible motion strips at `time` (including `channel`-track
 * strips with `stripType === "motion"` and motion children nested inside
 * visible `meta` strips), sorted bottom-to-top in compositor channel order.
 */
export function collectActiveMotionClipsAtTime(
  manifest: ProjectManifest,
  time: number
): ActiveMotionDrawItem[] {
  const tracksById = new Map(manifest.tracks.map((t) => [t.id, t] as const));
  const results: ActiveMotionDrawItem[] = [];
  let orderCounter = 0;

  const visit = (
    clips: readonly Clip[],
    evalTime: number,
    parentHidden: boolean,
    parentChannel: number | null,
    parentOpacity: number,
    visiting: Set<string>
  ) => {
    for (const clip of clips) {
      if (!clip || typeof clip !== "object") continue;
      if (!Number.isFinite(clip.duration) || clip.duration <= 0) continue;
      if (evalTime < clip.timelineStart || evalTime >= clip.timelineStart + clip.duration) {
        continue;
      }
      const hidden = parentHidden || isClipOnHiddenTrack(clip, manifest);
      if (hidden) continue;

      const track = tracksById.get(clip.trackId);
      const ownChannel = track ? channelOfTrack(track, manifest.tracks) : 0;
      const effectiveChannel = parentChannel ?? ownChannel;
      const nestedChannel = parentChannel !== null ? ownChannel : 0;
      const localTime = clamp(evalTime - clip.timelineStart, 0, clip.duration);
      const st = stripTypeOf(clip);

      if (st === "motion" || clip.kind === "motion_gfx") {
        results.push({
          clip,
          localTime,
          channel: effectiveChannel,
          nestedChannel,
          orderIndex: orderCounter++,
          parentOpacity,
        });
      } else if (
        st === "meta" &&
        Array.isArray(clip.metaClips) &&
        !visiting.has(clip.id)
      ) {
        const metaResolved = resolveClipStateAtTime(clip, localTime);
        const metaOpacity = clamp(metaResolved.transform.opacity, 0, 1);
        visiting.add(clip.id);
        visit(
          clip.metaClips,
          localTime,
          hidden,
          effectiveChannel,
          parentOpacity * metaOpacity,
          visiting
        );
        visiting.delete(clip.id);
      }
    }
  };

  visit(manifest.clips, time, false, null, 1, new Set());

  results.sort((a, b) => {
    if (a.channel !== b.channel) return a.channel - b.channel;
    if (a.nestedChannel !== b.nestedChannel) {
      return a.nestedChannel - b.nestedChannel;
    }
    return a.orderIndex - b.orderIndex;
  });

  return results;
}

/**
 * Clear and render one compositor overlay frame (motion graphics, safe zones
 * and selection outline) at `time` on the supplied Canvas2D context.
 * Shared by the live preview and the export overlay PNG pass.
 */
export function drawMotionFrame(
  options: DrawMotionFrameOptions
): MotionDiagnostic[] {
  const {
    ctx,
    manifest,
    time,
    motionSources,
    showSafeZones = false,
    selectedClipIds,
    drawPlaceholders = true,
  } = options;
  const width =
    Number.isFinite(options.width) && (options.width ?? 0) > 0
      ? Math.round(options.width as number)
      : Number.isFinite(manifest.width) && manifest.width > 0
        ? Math.round(manifest.width)
        : 1920;
  const height =
    Number.isFinite(options.height) && (options.height ?? 0) > 0
      ? Math.round(options.height as number)
      : Number.isFinite(manifest.height) && manifest.height > 0
        ? Math.round(manifest.height)
        : 1080;

  try {
    ctx.clearRect(0, 0, width, height);
  } catch {
    // ignore clearing failures on partial contexts
  }

  const diagnostics: MotionDiagnostic[] = [];
  const activeClips = resolveActiveClips(manifest.clips, time).filter(
    (clip) => !isClipOnHiddenTrack(clip, manifest)
  );
  const motionItems = collectActiveMotionClipsAtTime(manifest, time);

  for (const { clip, localTime, parentOpacity } of motionItems) {
    const resolved = resolveClipStateAtTime(clip, localTime);
    const transform = {
      x: Number.isFinite(resolved.transform.x) ? resolved.transform.x : 0,
      y: Number.isFinite(resolved.transform.y) ? resolved.transform.y : 0,
      scale: Number.isFinite(resolved.transform.scale)
        ? resolved.transform.scale
        : 1,
      rotation: Number.isFinite(resolved.transform.rotation)
        ? resolved.transform.rotation
        : 0,
      opacity: clamp(resolved.transform.opacity, 0, 1) * clamp(parentOpacity, 0, 1),
    };
    const source = resolveMotionSource(clip, motionSources, manifest);
    const modulePath = clip.motionModule ?? "";

    if (!source) {
      if (drawPlaceholders) {
        const saved = { ok: false };
        try {
          if (typeof ctx.save === "function") {
            ctx.save();
            saved.ok = true;
            ctx.translate(width / 2 + transform.x, height / 2 + transform.y);
            ctx.rotate((transform.rotation * Math.PI) / 180);
            ctx.scale(transform.scale, transform.scale);
            ctx.translate(-width / 2, -height / 2);
            drawMotionPlaceholder(
              ctx,
              width,
              height,
              `${clip.name} — no motion source`
            );
          }
        } catch {
          // ignore
        } finally {
          if (saved.ok) {
            try {
              ctx.restore();
            } catch {
              // ignore
            }
          }
        }
      }
      diagnostics.push({
        clipId: clip.id,
        clipName: clip.name,
        modulePath,
        ok: false,
        error: `No motion source found for ${modulePath || clip.name}`,
      });
      continue;
    }

    let saved = false;
    let outcome: { ok: boolean; error: string | null } = {
      ok: false,
      error: "Motion render failed",
    };
    try {
      if (typeof ctx.save === "function") {
        ctx.save();
        saved = true;
      }
      ctx.globalAlpha = transform.opacity;
      ctx.translate(width / 2 + transform.x, height / 2 + transform.y);
      ctx.rotate((transform.rotation * Math.PI) / 180);
      ctx.scale(transform.scale, transform.scale);
      ctx.translate(-width / 2, -height / 2);
      outcome = renderMotion(ctx, source, {
        width,
        height,
        time: localTime,
        duration: clip.duration,
        progress:
          clip.duration > 0 ? clamp(localTime / clip.duration, 0, 1) : 0,
        props: resolved.props,
      });
    } catch (error) {
      outcome = { ok: false, error: formatErrorMessage(error) };
    } finally {
      if (saved) {
        try {
          ctx.restore();
        } catch {
          // ignore
        }
      }
    }

    diagnostics.push({
      clipId: clip.id,
      clipName: clip.name,
      modulePath,
      ok: outcome.ok,
      error: outcome.error,
    });
  }

  if (showSafeZones) {
    drawSafeZones(ctx, width, height);
  }

  if (selectedClipIds && selectedClipIds.length > 0) {
    const selectedSet = new Set(selectedClipIds);
    const selectedActive = activeClips.filter((clip) =>
      selectedSet.has(clip.id)
    );
    for (const clip of selectedActive) {
      const localTime = Math.max(
        0,
        Math.min(clip.duration, time - clip.timelineStart)
      );
      const resolved = resolveClipStateAtTime(clip, localTime);
      const transform = resolved.transform;
      try {
        if (typeof ctx.save !== "function") continue;
        ctx.save();
        ctx.globalAlpha = 1;
        ctx.translate(
          width / 2 + (Number.isFinite(transform.x) ? transform.x : 0),
          height / 2 + (Number.isFinite(transform.y) ? transform.y : 0)
        );
        ctx.rotate(
          ((Number.isFinite(transform.rotation) ? transform.rotation : 0) *
            Math.PI) /
            180
        );
        const scale = Number.isFinite(transform.scale) ? transform.scale : 1;
        ctx.scale(scale, scale);
        drawDashedRect(
          ctx,
          -width / 2,
          -height / 2,
          width,
          height,
          AMBER_ACCENT,
          Math.max(2, Math.min(width, height) / 360),
          [14, 9]
        );
        ctx.restore();
      } catch {
        try {
          ctx.restore();
        } catch {
          // ignore
        }
      }
    }
  }

  return diagnostics;
}

const PAUSED_SEEK_THRESHOLD_SEC = 0.04;
const PLAYING_START_SEEK_THRESHOLD_SEC = 0.05;
const PLAYING_DRIFT_THRESHOLD_SEC = 0.35;
const PLAYING_SEEK_GRACE_MS = 500;

function getNowMs(): number {
  return typeof performance !== "undefined" &&
    typeof performance.now === "function"
    ? performance.now()
    : Date.now();
}

function isAbsoluteOrUrlPath(path: string): boolean {
  return (
    path.startsWith("/") ||
    path.startsWith("\\\\") ||
    /^[a-zA-Z]:[\\/]/.test(path) ||
    path.startsWith("http://") ||
    path.startsWith("https://") ||
    path.startsWith("blob:") ||
    path.startsWith("data:") ||
    path.startsWith("asset:")
  );
}

/**
 * Resolve a clip's `sourcePath` against an absolute `projectRoot` before
 * converting it for the Tauri asset protocol. Absolute paths and URLs are
 * preserved as-is; non-absolute demo roots leave relative paths untouched.
 */
export function resolveClipMediaSrc(
  sourcePath: string | undefined,
  projectRoot?: string
): string {
  const trimmed = sourcePath?.trim() ?? "";
  if (!trimmed) return "";
  if (isAbsoluteOrUrlPath(trimmed)) {
    return convertFileSrc(trimmed);
  }
  const root = projectRoot?.trim() ?? "";
  if (root && isAbsoluteOrUrlPath(root)) {
    const cleanRoot = root.replace(/[\\/]+$/, "");
    const cleanRel = trimmed.replace(/^[\\/]+/, "");
    return convertFileSrc(`${cleanRoot}/${cleanRel}`);
  }
  return convertFileSrc(trimmed);
}

interface MediaSyncOptions {
  sourceTime: number;
  isPlaying: boolean;
  playbackRate?: number;
  muted: boolean;
  volume: number;
}

function useMediaSync<T extends HTMLMediaElement>(options: MediaSyncOptions) {
  const ref = useRef<T | null>(null);
  const latestRef = useRef(options);
  latestRef.current = options;
  const wasPlayingRef = useRef(false);
  const playPendingRef = useRef(false);
  const lastSeekAtRef = useRef(0);
  const lastSeekTargetRef = useRef<number | null>(null);
  const prevSourceTimeRef = useRef<number | null>(null);

  const markPlaying = () => {
    playPendingRef.current = false;
  };

  const sync = () => {
    const element = ref.current;
    if (!element) return;
    const latest = latestRef.current;
    try {
      if (element.muted !== latest.muted) {
        element.muted = latest.muted;
      }
      const targetVolume = clamp(latest.volume, 0, 1);
      if (element.volume !== targetVolume) {
        try {
          element.volume = targetVolume;
        } catch {
          // volume can be read-only in some environments
        }
      }
      const targetRate = clamp(
        typeof latest.playbackRate === "number" &&
          Number.isFinite(latest.playbackRate) &&
          latest.playbackRate > 0
          ? latest.playbackRate
          : 1,
        0.25,
        4
      );
      if (
        typeof element.playbackRate === "number" &&
        Math.abs(element.playbackRate - targetRate) > 0.001
      ) {
        try {
          element.playbackRate = targetRate;
        } catch {
          // playbackRate may be unsupported in partial environments
        }
      }

      const now = getNowMs();
      const justStarted = latest.isPlaying && !wasPlayingRef.current;
      wasPlayingRef.current = latest.isPlaying;

      const hasValidTime = Number.isFinite(latest.sourceTime);
      const targetTime = hasValidTime ? Math.max(0, latest.sourceTime) : 0;
      const prevSourceTime = prevSourceTimeRef.current;
      if (hasValidTime) {
        prevSourceTimeRef.current = targetTime;
      }

      // jsdom leaves readyState at 0; only touch seeking/playback once media
      // metadata is actually available.
      const canSeek =
        typeof element.readyState === "number" &&
        element.readyState >= 1 &&
        hasValidTime &&
        Number.isFinite(element.currentTime);
      const isSeeking = Boolean(element.seeking);

      if (latest.isPlaying) {
        if (canSeek && !isSeeking) {
          const drift = Math.abs(element.currentTime - targetTime);
          const jumpThreshold = Math.max(
            PLAYING_DRIFT_THRESHOLD_SEC,
            0.3 * targetRate
          );
          const discontinuousJump =
            prevSourceTime !== null &&
            Math.abs(targetTime - prevSourceTime) > jumpThreshold;
          const needsStartAlign =
            (justStarted || (element.paused !== false && !playPendingRef.current)) &&
            drift > PLAYING_START_SEEK_THRESHOLD_SEC;
          const pastGraceWindow =
            now - lastSeekAtRef.current >= PLAYING_SEEK_GRACE_MS;
          const needsDriftCorrection =
            discontinuousJump ||
            (pastGraceWindow && drift > PLAYING_DRIFT_THRESHOLD_SEC);

          if (needsStartAlign || needsDriftCorrection) {
            try {
              element.currentTime = targetTime;
              lastSeekAtRef.current = now;
              lastSeekTargetRef.current = targetTime;
            } catch {
              // seeking can fail before metadata is ready
            }
          }
        }

        if (
          typeof element.readyState === "number" &&
          element.readyState >= 2 &&
          element.paused !== false &&
          !playPendingRef.current
        ) {
          lastSeekAtRef.current = now;
          try {
            const playResult = element.play() as Promise<void> | undefined;
            if (playResult && typeof playResult.then === "function") {
              playPendingRef.current = true;
              playResult.then(
                () => {
                  playPendingRef.current = false;
                },
                () => {
                  playPendingRef.current = false;
                }
              );
            }
          } catch {
            playPendingRef.current = false;
            // Autoplay / media errors are non-fatal for the preview.
          }
        }
      } else {
        playPendingRef.current = false;
        if (element.paused === false) {
          try {
            element.pause();
          } catch {
            // ignore
          }
        }
        if (canSeek) {
          const drift = Math.abs(element.currentTime - targetTime);
          const targetChanged =
            lastSeekTargetRef.current === null ||
            Math.abs(lastSeekTargetRef.current - targetTime) >
              PAUSED_SEEK_THRESHOLD_SEC;
          if (drift > PAUSED_SEEK_THRESHOLD_SEC && (!isSeeking || targetChanged)) {
            try {
              element.currentTime = targetTime;
              lastSeekAtRef.current = now;
              lastSeekTargetRef.current = targetTime;
            } catch {
              // seeking can fail before metadata is ready
            }
          }
        }
      }
    } catch {
      // Media synchronization is always best-effort.
    }
  };

  useEffect(() => {
    sync();
  });

  return { ref, sync, markPlaying };
}

interface VideoMediaLayerProps {
  clip: Clip;
  projectRoot?: string;
  sourceTime: number;
  isPlaying: boolean;
  playbackRate: number;
  muted: boolean;
  volume: number;
  registerElement?: (clipId: string, element: HTMLVideoElement | null) => void;
  onReady?: () => void;
  onError: (clipId: string) => void;
}

const HIDDEN_MEDIA_STYLE: CSSProperties = { opacity: 0 };

const VideoMediaLayer = memo(function VideoMediaLayer({
  clip,
  projectRoot,
  sourceTime,
  isPlaying,
  playbackRate,
  muted,
  volume,
  registerElement,
  onReady,
  onError,
}: VideoMediaLayerProps) {
  const { ref, sync, markPlaying } = useMediaSync<HTMLVideoElement>({
    sourceTime,
    isPlaying,
    playbackRate,
    muted,
    volume,
  });
  const sourceElement = resolveClipMediaSrc(clip.sourcePath, projectRoot);
  const handleRef = useCallback(
    (element: HTMLVideoElement | null) => {
      ref.current = element;
      registerElement?.(clip.id, element);
    },
    [clip.id, ref, registerElement]
  );
  const handleError = useCallback(() => {
    onError(clip.id);
  }, [clip.id, onError]);

  return (
    <video
      ref={handleRef}
      src={sourceElement}
      muted={muted}
      playsInline
      preload="auto"
      className="pointer-events-none absolute inset-0 h-full w-full object-cover opacity-0"
      style={HIDDEN_MEDIA_STYLE}
      aria-hidden="true"
      onLoadedMetadata={sync}
      onLoadedData={() => {
        sync();
        onReady?.();
      }}
      onSeeked={() => {
        sync();
        onReady?.();
      }}
      onPlaying={() => {
        markPlaying();
        onReady?.();
      }}
      onCanPlay={sync}
      onError={handleError}
      data-clip-id={clip.id}
      data-testid={`video-layer-${clip.id}`}
    />
  );
});

interface ImageMediaLayerProps {
  clip: Clip;
  projectRoot?: string;
  registerElement?: (clipId: string, element: HTMLImageElement | null) => void;
  onReady?: () => void;
  onError: (clipId: string) => void;
}

const ImageMediaLayer = memo(function ImageMediaLayer({
  clip,
  projectRoot,
  registerElement,
  onReady,
  onError,
}: ImageMediaLayerProps) {
  const sourceElement = resolveClipMediaSrc(clip.sourcePath, projectRoot);
  const handleRef = useCallback(
    (element: HTMLImageElement | null) => {
      registerElement?.(clip.id, element);
    },
    [clip.id, registerElement]
  );
  const handleError = useCallback(() => {
    onError(clip.id);
  }, [clip.id, onError]);

  return (
    <img
      ref={handleRef}
      src={sourceElement}
      alt=""
      aria-hidden="true"
      draggable={false}
      className="pointer-events-none absolute inset-0 h-full w-full object-cover opacity-0"
      onLoad={() => onReady?.()}
      onError={handleError}
      data-clip-id={clip.id}
      data-testid={`image-layer-${clip.id}`}
    />
  );
});

interface AudioMediaLayerProps {
  clip: Clip;
  projectRoot?: string;
  sourceTime: number;
  isPlaying: boolean;
  playbackRate: number;
  muted: boolean;
  volume: number;
}

const AudioMediaLayer = memo(function AudioMediaLayer({
  clip,
  projectRoot,
  sourceTime,
  isPlaying,
  playbackRate,
  muted,
  volume,
}: AudioMediaLayerProps) {
  const { ref, sync, markPlaying } = useMediaSync<HTMLAudioElement>({
    sourceTime,
    isPlaying,
    playbackRate,
    muted,
    volume,
  });
  const src = resolveClipMediaSrc(clip.sourcePath, projectRoot);
  return (
    <audio
      ref={ref}
      src={src}
      muted={muted}
      preload="auto"
      className="hidden"
      onLoadedMetadata={sync}
      onLoadedData={sync}
      onSeeked={sync}
      onPlaying={markPlaying}
      onCanPlay={sync}
      data-clip-id={clip.id}
      data-testid={`audio-layer-${clip.id}`}
    />
  );
});

interface ResolvedDimensions {
  width: number;
  height: number;
  ratioLabel: string;
}

function resolveStageDimensions(
  manifest: ProjectManifest | null | undefined,
  aspectRatio: AspectRatioOption
): ResolvedDimensions {
  const baseWidth =
    manifest && Number.isFinite(manifest.width) && manifest.width > 0
      ? Math.round(manifest.width)
      : 1920;
  const baseHeight =
    manifest && Number.isFinite(manifest.height) && manifest.height > 0
      ? Math.round(manifest.height)
      : 1080;

  let width = baseWidth;
  let height = baseHeight;
  let preset: AspectRatioPreset | null = null;

  if (aspectRatio === "16:9") {
    preset = "16:9";
    width = Math.max(baseWidth, baseHeight);
    height = Math.max(1, Math.round((width * 9) / 16));
  } else if (aspectRatio === "9:16") {
    preset = "9:16";
    height = Math.max(baseWidth, baseHeight);
    width = Math.max(1, Math.round((height * 9) / 16));
  } else if (aspectRatio === "1:1") {
    preset = "1:1";
    const size = Math.max(1, Math.min(baseWidth, baseHeight));
    width = size;
    height = size;
  }

  if (preset) {
    return { width, height, ratioLabel: preset };
  }

  const ratio = width / height;
  let ratioLabel = `${width}:${height}`;
  if (Math.abs(ratio - 16 / 9) < 0.01) ratioLabel = "16:9";
  else if (Math.abs(ratio - 9 / 16) < 0.01) ratioLabel = "9:16";
  else if (Math.abs(ratio - 1) < 0.01) ratioLabel = "1:1";
  return { width, height, ratioLabel };
}

export const VideoStage = memo(function VideoStage({
  manifest: manifestProp,
  motionSources,
  aspectRatio = "project",
  zoom = "fit",
  showSafeZones = false,
  showOverlays = true,
  onCanvasAvailabilityChange,
  className,
}: VideoStageProps) {
  const storeManifest = useEditorStore((state) => state.manifest);
  const manifest = manifestProp === undefined ? storeManifest : manifestProp;
  const currentTime = useEditorStore((state) => state.currentTime);
  const isPlaying = useEditorStore((state) => state.isPlaying);
  const storeDuration = useEditorStore((state) => state.duration);
  const storeVolume = useEditorStore((state) => state.volume);
  const storeMuted = useEditorStore((state) => state.muted);
  const playbackRate = useEditorStore((state) => state.playbackRate);
  const playbackReverse = useEditorStore((state) => state.playbackReverse);
  const storeProjectRoot = useEditorStore((state) => state.projectRoot);
  const resolvedProjectRoot = manifest?.rootDir || storeProjectRoot;
  const selectedClipIds = useEditorStore((state) => state.selectedClipIds);
  const toolMode = useEditorStore((state) => state.toolMode);
  const selectClip = useEditorStore((state) => state.selectClip);
  const clearSelection = useEditorStore((state) => state.clearSelection);
  const setSelectedObject = useEditorStore((state) => state.setSelectedObject);
  const updateClipTransform = useEditorStore(
    (state) => state.updateClipTransform
  );
  const isBoxSelectMode = toolMode === "box_select";

  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const containerRef = useRef<HTMLDivElement | null>(null);
  const mediaElementsRef = useRef<
    Map<string, HTMLVideoElement | HTMLImageElement>
  >(new Map());
  const poolRef = useRef<CanvasBufferPool | null>(null);
  if (!poolRef.current) {
    poolRef.current = new CanvasBufferPool();
  }
  const dragRef = useRef<{
    clipId: string;
    startClientX: number;
    startClientY: number;
    startX: number;
    startY: number;
    scaleX: number;
    scaleY: number;
    lastX: number;
    lastY: number;
  } | null>(null);
  const dragListenersRef = useRef<{
    move: (event: MouseEvent) => void;
    up: () => void;
    mode: "pointer" | "mouse";
  } | null>(null);
  const scaleRef = useRef<{
    clipId: string;
    startClientX: number;
    startClientY: number;
    initialScale: number;
    signX: number;
    signY: number;
    lastScale: number;
  } | null>(null);
  const scaleListenersRef = useRef<{
    move: (event: MouseEvent) => void;
    up: () => void;
  } | null>(null);
  const marqueeRef = useRef<{
    startClientX: number;
    startClientY: number;
    currentClientX: number;
    currentClientY: number;
    stageRect: StageViewportRect;
    mode: "pointer" | "mouse";
    pointerId?: number;
    element: HTMLCanvasElement;
  } | null>(null);
  const marqueeListenersRef = useRef<{
    move: (event: MouseEvent) => void;
    up: (event: MouseEvent) => void;
    cancel: () => void;
    keyDown: (event: KeyboardEvent) => void;
    mode: "pointer" | "mouse";
  } | null>(null);

  const [containerSize, setContainerSize] = useState({ width: 0, height: 0 });
  const [canvasAvailable, setCanvasAvailable] = useState(true);
  const [, setDiagnostics] = useState<MotionDiagnostic[]>([]);
  const lastDiagnosticsKeyRef = useRef("");

  useEffect(() => {
    onCanvasAvailabilityChange?.(canvasAvailable);
  }, [canvasAvailable, onCanvasAvailabilityChange]);
  const [dragging, setDragging] = useState(false);
  const [scaling, setScaling] = useState(false);
  const [marqueeBox, setMarqueeBox] = useState<{
    left: number;
    top: number;
    width: number;
    height: number;
  } | null>(null);
  const [previewTransform, setPreviewTransform] = useState<{
    clipId: string;
    x?: number;
    y?: number;
    scale?: number;
  } | null>(null);
  const [mediaErrors, setMediaErrors] = useState<Record<string, boolean>>({});
  const [mediaRevision, setMediaRevision] = useState(0);

  const registerMediaElement = useCallback(
    (clipId: string, element: HTMLVideoElement | HTMLImageElement | null) => {
      if (element) {
        mediaElementsRef.current.set(clipId, element);
      } else {
        mediaElementsRef.current.delete(clipId);
      }
    },
    []
  );

  const handleMediaReady = useCallback(() => {
    setMediaRevision((value) => (value + 1) % 1000000);
  }, []);

  const markMediaError = useCallback((clipId: string) => {
    setMediaErrors((prev) =>
      prev[clipId] ? prev : { ...prev, [clipId]: true }
    );
    // Force a compositor repaint so stale pixels from the failed source are
    // cleared and the placeholder underneath becomes visible.
    setMediaRevision((value) => (value + 1) % 1000000);
  }, []);

  useEffect(() => {
    return () => {
      mediaElementsRef.current.clear();
    };
  }, []);

  const dimensions = useMemo(
    () => resolveStageDimensions(manifest, aspectRatio),
    [manifest, aspectRatio]
  );
  const effectiveWidth = dimensions.width;
  const effectiveHeight = dimensions.height;
  const timelineDuration = useMemo(() => {
    if (manifest) return getTimelineDuration(manifest.clips);
    return Number.isFinite(storeDuration) && storeDuration > 0
      ? storeDuration
      : 0;
  }, [manifest, storeDuration]);

  // Measure the available monitor area for fit / 50% / 100% sizing.
  useEffect(() => {
    const element = containerRef.current;
    if (!element) return;

    const measure = () => {
      try {
        const rect = element.getBoundingClientRect();
        if (rect.width > 0 && rect.height > 0) {
          setContainerSize((prev) => {
            const w = Math.round(rect.width);
            const h = Math.round(rect.height);
            return prev.width === w && prev.height === h
              ? prev
              : { width: w, height: h };
          });
        }
      } catch {
        // ignore measurement failures
      }
    };

    measure();
    if (typeof ResizeObserver !== "undefined") {
      const observer = new ResizeObserver(measure);
      observer.observe(element);
      return () => observer.disconnect();
    }
    if (typeof window !== "undefined" && typeof window.addEventListener === "function") {
      window.addEventListener("resize", measure);
      return () => window.removeEventListener("resize", measure);
    }
    return undefined;
  }, []);

  // requestAnimationFrame transport clock (with setTimeout fallback).
  useEffect(() => {
    if (!isPlaying || timelineDuration <= 0) return;
    let cancelled = false;
    let rafId: number | null = null;
    let timeoutId: ReturnType<typeof setTimeout> | null = null;
    let lastTimestamp: number | null = null;

    const now = () =>
      typeof performance !== "undefined" && typeof performance.now === "function"
        ? performance.now()
        : Date.now();

    const hasRaf =
      typeof window !== "undefined" &&
      typeof window.requestAnimationFrame === "function";

    const schedule = () => {
      if (cancelled) return;
      if (hasRaf) {
        rafId = window.requestAnimationFrame(tick);
      } else if (typeof setTimeout === "function") {
        timeoutId = setTimeout(() => tick(now()), 1000 / 60);
      }
    };

    const tick = (timestamp: number) => {
      if (cancelled) return;
      const state = useEditorStore.getState();
      if (!state.isPlaying) return;

      const durationValue = timelineDuration;
      if (durationValue <= 0) return;

      if (lastTimestamp === null) lastTimestamp = timestamp;
      let delta = (timestamp - lastTimestamp) / 1000;
      lastTimestamp = timestamp;
      if (!Number.isFinite(delta) || delta < 0) delta = 0;
      // Avoid jumping far ahead after a tab switch / long stall.
      if (delta > 0.25) delta = 0.25;

      const preview = resolvePreviewRange(manifest, durationValue);
      const lower = preview?.start ?? 0;
      const upper = preview?.end ?? durationValue;
      const span = upper - lower;
      const reverse = state.playbackReverse;

      // If the playhead starts outside an enabled preview range, enter it from
      // the appropriate edge before accumulating time.
      if (state.currentTime < lower || state.currentTime > upper) {
        state.setCurrentTime(reverse ? upper : lower);
        schedule();
        return;
      }

      const rate =
        Number.isFinite(state.playbackRate) && state.playbackRate > 0
          ? state.playbackRate
          : 1;
      const rawNext = state.currentTime + (reverse ? -delta * rate : delta * rate);
      if (reverse) {
        if (rawNext < lower) {
          if (state.loop && span > 0) {
            const wrapped = upper - ((lower - rawNext) % span);
            state.setCurrentTime(wrapped);
          } else {
            state.setCurrentTime(lower);
            state.pause();
            return;
          }
        } else {
          state.setCurrentTime(rawNext);
        }
      } else if (rawNext >= upper) {
        if (state.loop && span > 0) {
          const wrapped = lower + ((rawNext - lower) % span);
          state.setCurrentTime(wrapped);
        } else {
          state.setCurrentTime(upper);
          state.pause();
          return;
        }
      } else {
        state.setCurrentTime(rawNext);
      }
      schedule();
    };

    schedule();

    return () => {
      cancelled = true;
      if (rafId !== null && typeof window !== "undefined" && typeof window.cancelAnimationFrame === "function") {
        try {
          window.cancelAnimationFrame(rafId);
        } catch {
          // ignore
        }
      }
      if (timeoutId !== null) {
        try {
          clearTimeout(timeoutId);
        } catch {
          // ignore
        }
      }
    };
  }, [isPlaying, timelineDuration, manifest]);

  // Track map + active clip resolution.
  const tracksById = useMemo(
    () =>
      new Map(
        (manifest?.tracks ?? []).map((track) => [track.id, track] as const)
      ),
    [manifest]
  );

  const clipsById = useMemo(
    () =>
      new Map(
        (manifest?.clips ?? []).map((clip) => [clip.id, clip] as const)
      ),
    [manifest]
  );

  const activeClips = useMemo(
    () => (manifest ? resolveActiveClips(manifest.clips, currentTime) : []),
    [manifest, currentTime]
  );

  const activeVideoClips = useMemo(
    () =>
      activeClips
        .filter(
          (clip) =>
            (clip.kind === "a_cut" || clip.kind === "b_cut") &&
            !isClipOnHiddenTrack(clip, manifest)
        )
        .sort((a, b) => {
          if (a.kind === b.kind) return 0;
          return a.kind === "a_cut" ? -1 : 1;
        }),
    [activeClips, manifest]
  );

  const activeAudioClips = useMemo(
    () =>
      activeClips.filter(
        (clip) =>
          stripTypeOf(clip) === "sound" &&
          Boolean(clip.sourcePath) &&
          !isClipOnHiddenTrack(clip, manifest)
      ),
    [activeClips, manifest]
  );

  // Overlay local drag/scale preview transform onto manifest for smooth 60fps
  // feedback without pushing store undo entries on every pointermove.
  const renderManifest = useMemo<ProjectManifest | null>(() => {
    if (!manifest || !previewTransform) return manifest ?? null;
    return {
      ...manifest,
      clips: manifest.clips.map((clip) =>
        clip.id === previewTransform.clipId
          ? {
              ...clip,
              transform: {
                ...clip.transform,
                ...(previewTransform.x !== undefined
                  ? { x: previewTransform.x }
                  : {}),
                ...(previewTransform.y !== undefined
                  ? { y: previewTransform.y }
                  : {}),
                ...(previewTransform.scale !== undefined
                  ? { scale: previewTransform.scale }
                  : {}),
              },
            }
          : clip
      ),
    };
  }, [manifest, previewTransform]);

  // Evaluated sequencer frame: drives both the hidden media elements and the
  // single-canvas compositor.
  const evaluatedFrame = useMemo<EvaluatedFrame | null>(
    () => (renderManifest ? evaluateFrame(renderManifest, currentTime) : null),
    [renderManifest, currentTime]
  );

  // Unique movie/image layers in channel order; consumed effect inputs share
  // the same strip id as their channel layer, so dedupe by strip id.
  const mediaLayers = useMemo<EvaluatedLayer[]>(() => {
    if (!evaluatedFrame) return [];
    const seen = new Map<string, EvaluatedLayer>();
    for (const channel of evaluatedFrame.channels) {
      for (const layer of channel.layers) {
        if (
          layer.kind === "visual" &&
          (layer.stripType === "movie" || layer.stripType === "image") &&
          !seen.has(layer.stripId)
        ) {
          seen.set(layer.stripId, layer);
        }
      }
    }
    return Array.from(seen.values());
  }, [evaluatedFrame]);

  // Display size of the stage frame for the capped preview buffer size.
  const displaySize = useMemo(() => {
    if (containerSize.width > 0 && containerSize.height > 0) {
      const availableWidth = Math.max(64, containerSize.width - 24);
      const availableHeight = Math.max(64, containerSize.height - 24);
      let scale: number;
      if (zoom === "fit") {
        scale = Math.max(
          0.01,
          Math.min(
            availableWidth / effectiveWidth,
            availableHeight / effectiveHeight
          )
        );
      } else if (zoom === "50") {
        scale = 0.5;
      } else {
        scale = 1;
      }
      return {
        width: Math.max(1, Math.round(effectiveWidth * scale)),
        height: Math.max(1, Math.round(effectiveHeight * scale)),
      };
    }
    return { width: undefined as number | undefined, height: undefined as number | undefined };
  }, [containerSize, zoom, effectiveWidth, effectiveHeight]);

  const previewBufferSize = useMemo(() => {
    const dpr =
      typeof window !== "undefined" &&
      typeof window.devicePixelRatio === "number" &&
      window.devicePixelRatio > 0
        ? window.devicePixelRatio
        : 1;
    return computePreviewBufferSize(
      effectiveWidth,
      effectiveHeight,
      displaySize.width,
      displaySize.height,
      dpr
    );
  }, [effectiveWidth, effectiveHeight, displaySize.width, displaySize.height]);

  // Composite the evaluated frame onto the stage canvas, then draw safe zones
  // and selection outlines on top.
  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    let ctx: CanvasRenderingContext2D | null = null;
    try {
      ctx = canvas.getContext("2d");
    } catch {
      ctx = null;
    }
    if (!ctx) {
      setCanvasAvailable((prev) => (prev ? false : prev));
      return;
    }
    setCanvasAvailable((prev) => (prev ? prev : true));

    if (!renderManifest || !evaluatedFrame) {
      try {
        ctx.clearRect(0, 0, canvas.width, canvas.height);
      } catch {
        // ignore
      }
      if (lastDiagnosticsKeyRef.current !== "") {
        lastDiagnosticsKeyRef.current = "";
        setDiagnostics([]);
      }
      return;
    }

    let nextDiagnostics: MotionDiagnostic[] = [];
    try {
      const result = renderCompositedFrame({
        ctx,
        manifest: renderManifest,
        time: currentTime,
        width: effectiveWidth,
        height: effectiveHeight,
        bufferWidth: previewBufferSize.width,
        bufferHeight: previewBufferSize.height,
        motionSources,
        frame: evaluatedFrame,
        pool: poolRef.current ?? undefined,
        getMediaElement: (layer) =>
          mediaElementsRef.current.get(layer.stripId) ?? null,
      });
      nextDiagnostics = result.diagnostics;
    } catch {
      nextDiagnostics = [];
    }

    const hasVisualLayers = evaluatedFrame.channels.some(
      (channel) => channel.layers.length > 0
    );
    const hasMissingMediaPlaceholder = mediaLayers.some((layer) => {
      const clip = clipsById.get(layer.stripId);
      return Boolean(clip && (!clip.sourcePath || mediaErrors[clip.id]));
    });
    if (hasVisualLayers && !hasMissingMediaPlaceholder) {
      drawTransparencyCheckerboard(
        ctx,
        previewBufferSize.width,
        previewBufferSize.height
      );
    }

    try {
      ctx.save();
      if (typeof ctx.setTransform === "function") {
        const scaleX = previewBufferSize.width / effectiveWidth;
        const scaleY = previewBufferSize.height / effectiveHeight;
        ctx.setTransform(scaleX, 0, 0, scaleY, 0, 0);
      }
      if (showSafeZones) {
        drawSafeZones(ctx, effectiveWidth, effectiveHeight);
      }
      if (showOverlays && selectedClipIds.length === 1) {
        drawSelectionOutlines(
          ctx,
          renderManifest,
          currentTime,
          effectiveWidth,
          effectiveHeight,
          selectedClipIds
        );
      }
    } catch {
      // Overlay drawing is best-effort.
    } finally {
      try {
        ctx.restore();
      } catch {
        // ignore
      }
    }

    const key = nextDiagnostics
      .map(
        (entry) =>
          `${entry.clipId}:${entry.ok ? "1" : "0"}:${entry.error ?? ""}`
      )
      .join("|");
    if (key !== lastDiagnosticsKeyRef.current) {
      lastDiagnosticsKeyRef.current = key;
      setDiagnostics(nextDiagnostics);
    }
  }, [
    renderManifest,
    evaluatedFrame,
    currentTime,
    motionSources,
    effectiveWidth,
    effectiveHeight,
    previewBufferSize.width,
    previewBufferSize.height,
    showSafeZones,
    showOverlays,
    selectedClipIds,
    mediaLayers,
    clipsById,
    mediaErrors,
    mediaRevision,
  ]);

  // Active visual clips sorted top-to-bottom by sequencer channel so hit-testing
  // matches compositor Z-order.
  const activeVisualClipsTopDown = useMemo(() => {
    if (!manifest) return [];
    return activeClips
      .filter(
        (clip) => !isClipOnHiddenTrack(clip, manifest) && isVisualStrip(clip)
      )
      .sort((a, b) => {
        const trackA = tracksById.get(a.trackId);
        const trackB = tracksById.get(b.trackId);
        const chA = trackA ? channelOfTrack(trackA, manifest.tracks) : 0;
        const chB = trackB ? channelOfTrack(trackB, manifest.tracks) : 0;
        return chB - chA;
      });
  }, [manifest, activeClips, tracksById]);

  const selectedActiveClip = useMemo(() => {
    if (!manifest || selectedClipIds.length === 0) return null;
    for (const id of selectedClipIds) {
      const clip = activeClips.find(
        (candidate) =>
          candidate.id === id && !isClipOnHiddenTrack(candidate, manifest)
      );
      if (clip) return clip;
    }
    return null;
  }, [manifest, selectedClipIds, activeClips]);

  const selectedClipLocked = Boolean(
    manifest && selectedActiveClip && isClipLocked(manifest, selectedActiveClip)
  );

  // Hit-test active visual clips in top-to-bottom channel order.
  const hitTestVisualClip = (
    frameX: number,
    frameY: number
  ): Clip | null => {
    if (!manifest) return null;
    for (const clip of activeVisualClipsTopDown) {
      const localTime = Math.max(
        0,
        Math.min(clip.duration, currentTime - clip.timelineStart)
      );
      const resolved = resolveClipStateAtTime(clip, localTime);
      const tx = Number.isFinite(resolved.transform.x) ? resolved.transform.x : 0;
      const ty = Number.isFinite(resolved.transform.y) ? resolved.transform.y : 0;
      const scale = Math.max(
        0.05,
        Math.abs(
          Number.isFinite(resolved.transform.scale)
            ? resolved.transform.scale
            : 1
        )
      );
      const rotRad =
        ((Number.isFinite(resolved.transform.rotation)
          ? resolved.transform.rotation
          : 0) *
          Math.PI) /
        180;
      const dx = frameX - (effectiveWidth / 2 + tx);
      const dy = frameY - (effectiveHeight / 2 + ty);
      const cos = Math.cos(-rotRad);
      const sin = Math.sin(-rotRad);
      const localX = (dx * cos - dy * sin) / scale;
      const localY = (dx * sin + dy * cos) / scale;
      if (
        Math.abs(localX) <= effectiveWidth / 2 &&
        Math.abs(localY) <= effectiveHeight / 2
      ) {
        return clip;
      }
    }
    return null;
  };

  // Interactive canvas drag: preview smoothly in local state and commit ONE
  // undo entry on pointerup/mouseup.
  const applyDragMove = (rawClientX: number, rawClientY: number) => {
    const drag = dragRef.current;
    if (!drag) return;
    const clientX = Number.isFinite(rawClientX) ? rawClientX : 0;
    const clientY = Number.isFinite(rawClientY) ? rawClientY : 0;
    const dx = (clientX - drag.startClientX) * drag.scaleX;
    const dy = (clientY - drag.startClientY) * drag.scaleY;
    const nextX = Math.round((drag.startX + dx) * 100) / 100;
    const nextY = Math.round((drag.startY + dy) * 100) / 100;
    if (!Number.isFinite(nextX) || !Number.isFinite(nextY)) return;
    if (nextX === drag.lastX && nextY === drag.lastY) return;
    drag.lastX = nextX;
    drag.lastY = nextY;
    setPreviewTransform({ clipId: drag.clipId, x: nextX, y: nextY });
  };

  const detachDragListeners = () => {
    const listeners = dragListenersRef.current;
    if (!listeners || typeof window === "undefined") {
      dragListenersRef.current = null;
      return;
    }
    try {
      if (listeners.mode === "pointer") {
        window.removeEventListener("pointermove", listeners.move);
        window.removeEventListener("pointerup", listeners.up);
        window.removeEventListener("pointercancel", listeners.up);
      } else {
        window.removeEventListener("mousemove", listeners.move);
        window.removeEventListener("mouseup", listeners.up);
      }
    } catch {
      // ignore
    }
    dragListenersRef.current = null;
  };

  const detachScaleListeners = () => {
    const listeners = scaleListenersRef.current;
    if (!listeners || typeof window === "undefined") {
      scaleListenersRef.current = null;
      return;
    }
    try {
      window.removeEventListener("pointermove", listeners.move);
      window.removeEventListener("pointerup", listeners.up);
      window.removeEventListener("pointercancel", listeners.up);
    } catch {
      // ignore
    }
    scaleListenersRef.current = null;
  };

  const detachMarqueeListeners = () => {
    const listeners = marqueeListenersRef.current;
    if (!listeners || typeof window === "undefined") {
      marqueeListenersRef.current = null;
      return;
    }
    try {
      if (listeners.mode === "pointer") {
        window.removeEventListener("pointermove", listeners.move);
        window.removeEventListener("pointerup", listeners.up);
        window.removeEventListener("pointercancel", listeners.cancel);
      } else {
        window.removeEventListener("mousemove", listeners.move);
        window.removeEventListener("mouseup", listeners.up);
      }
      window.removeEventListener("keydown", listeners.keyDown);
    } catch {
      // ignore
    }
    marqueeListenersRef.current = null;
  };

  const releaseMarqueeCapture = (
    marquee: {
      mode: "pointer" | "mouse";
      pointerId?: number;
      element: HTMLCanvasElement;
    } | null
  ) => {
    if (!marquee || marquee.mode !== "pointer" || typeof marquee.pointerId !== "number") {
      return;
    }
    try {
      const el = marquee.element;
      if (typeof el.releasePointerCapture === "function") {
        if (
          typeof el.hasPointerCapture !== "function" ||
          el.hasPointerCapture(marquee.pointerId)
        ) {
          el.releasePointerCapture(marquee.pointerId);
        }
      }
    } catch {
      // pointer capture release is best-effort
    }
  };

  const cancelMarquee = () => {
    const active = marqueeRef.current;
    marqueeRef.current = null;
    releaseMarqueeCapture(active);
    setMarqueeBox(null);
    detachMarqueeListeners();
  };

  const updateMarqueeMove = (rawClientX: number, rawClientY: number) => {
    const m = marqueeRef.current;
    if (!m) return;
    const clientX = Number.isFinite(rawClientX) ? rawClientX : m.currentClientX;
    const clientY = Number.isFinite(rawClientY) ? rawClientY : m.currentClientY;
    m.currentClientX = clientX;
    m.currentClientY = clientY;
    const { left, top, width, height } = m.stageRect;
    const clampX = (v: number) =>
      width > 0 ? clamp(v - left, 0, width) : Math.max(0, v - left);
    const clampY = (v: number) =>
      height > 0 ? clamp(v - top, 0, height) : Math.max(0, v - top);
    const x1 = clampX(m.startClientX);
    const y1 = clampY(m.startClientY);
    const x2 = clampX(clientX);
    const y2 = clampY(clientY);
    setMarqueeBox({
      left: Math.min(x1, x2),
      top: Math.min(y1, y2),
      width: Math.abs(x2 - x1),
      height: Math.abs(y2 - y1),
    });
  };

  const finishMarquee = (rawClientX?: number, rawClientY?: number) => {
    const m = marqueeRef.current;
    marqueeRef.current = null;
    releaseMarqueeCapture(m);
    setMarqueeBox(null);
    detachMarqueeListeners();
    if (!m || !manifest) return;

    const endClientX =
      typeof rawClientX === "number" && Number.isFinite(rawClientX)
        ? rawClientX
        : m.currentClientX;
    const endClientY =
      typeof rawClientY === "number" && Number.isFinite(rawClientY)
        ? rawClientY
        : m.currentClientY;

    const startCanvas = clientPointToCanvasPoint(
      m.startClientX,
      m.startClientY,
      m.stageRect,
      effectiveWidth,
      effectiveHeight
    );
    const endCanvas = clientPointToCanvasPoint(
      endClientX,
      endClientY,
      m.stageRect,
      effectiveWidth,
      effectiveHeight
    );
    const isPoint = isPointSelectionGesture(
      { x: m.startClientX, y: m.startClientY },
      { x: endClientX, y: endClientY }
    );
    const hit = hitTestSelectObject(
      manifest,
      currentTime,
      effectiveWidth,
      effectiveHeight,
      { start: startCanvas, end: endCanvas, isPoint }
    );
    if (hit) {
      selectClip(hit.clipId);
      setSelectedObject(hit);
    } else {
      clearSelection();
    }
  };

  const startMarquee = (
    rawClientX: number,
    rawClientY: number,
    element: HTMLCanvasElement,
    mode: "pointer" | "mouse",
    pointerId?: number
  ) => {
    if (!manifest) return;
    let stageRect: StageViewportRect = {
      left: 0,
      top: 0,
      width: effectiveWidth,
      height: effectiveHeight,
    };
    try {
      const measured = element.getBoundingClientRect();
      if (measured.width > 0 && measured.height > 0) {
        stageRect = {
          left: measured.left,
          top: measured.top,
          width: measured.width,
          height: measured.height,
        };
      }
    } catch {
      // fallback to logical dimensions
    }
    const clientX = Number.isFinite(rawClientX) ? rawClientX : 0;
    const clientY = Number.isFinite(rawClientY) ? rawClientY : 0;
    if (marqueeListenersRef.current) detachMarqueeListeners();

    marqueeRef.current = {
      startClientX: clientX,
      startClientY: clientY,
      currentClientX: clientX,
      currentClientY: clientY,
      stageRect,
      mode,
      pointerId,
      element,
    };
    setMarqueeBox({
      left: Math.max(0, clientX - stageRect.left),
      top: Math.max(0, clientY - stageRect.top),
      width: 0,
      height: 0,
    });

    try {
      if (
        mode === "pointer" &&
        typeof element.setPointerCapture === "function" &&
        typeof pointerId === "number"
      ) {
        element.setPointerCapture(pointerId);
      }
    } catch {
      // pointer capture is optional
    }

    if (
      typeof window !== "undefined" &&
      typeof window.addEventListener === "function"
    ) {
      const move = (nativeEvent: MouseEvent) => {
        updateMarqueeMove(nativeEvent.clientX, nativeEvent.clientY);
      };
      const up = (nativeEvent: MouseEvent) => {
        finishMarquee(nativeEvent.clientX, nativeEvent.clientY);
      };
      const cancel = () => {
        cancelMarquee();
      };
      const keyDown = (nativeEvent: KeyboardEvent) => {
        if (nativeEvent.key === "Escape") {
          nativeEvent.preventDefault();
          nativeEvent.stopPropagation();
          cancelMarquee();
        }
      };
      marqueeListenersRef.current = { move, up, cancel, keyDown, mode };
      if (mode === "pointer") {
        window.addEventListener("pointermove", move);
        window.addEventListener("pointerup", up);
        window.addEventListener("pointercancel", cancel);
      } else {
        window.addEventListener("mousemove", move);
        window.addEventListener("mouseup", up);
      }
      window.addEventListener("keydown", keyDown);
    }
  };

  const finishDrag = () => {
    const drag = dragRef.current;
    dragRef.current = null;
    setDragging(false);
    setPreviewTransform(null);
    detachDragListeners();
    if (
      drag &&
      (drag.lastX !== drag.startX || drag.lastY !== drag.startY)
    ) {
      updateClipTransform(drag.clipId, { x: drag.lastX, y: drag.lastY });
    }
  };

  const finishScale = () => {
    const sc = scaleRef.current;
    scaleRef.current = null;
    setScaling(false);
    setPreviewTransform(null);
    detachScaleListeners();
    if (sc && sc.lastScale !== sc.initialScale) {
      updateClipTransform(sc.clipId, { scale: sc.lastScale });
    }
  };

  useEffect(() => {
    return () => {
      detachDragListeners();
      detachScaleListeners();
      detachMarqueeListeners();
    };
  }, []);

  useEffect(() => {
    if (!isBoxSelectMode && marqueeRef.current) {
      cancelMarquee();
    }
  }, [isBoxSelectMode]);

  const startDrag = (
    rawClientX: number,
    rawClientY: number,
    element: HTMLCanvasElement,
    mode: "pointer" | "mouse",
    pointerId?: number
  ) => {
    if (!manifest) return;
    let rect = { left: 0, top: 0, width: 0, height: 0 };
    try {
      const measured = element.getBoundingClientRect();
      rect = {
        left: measured.left,
        top: measured.top,
        width: measured.width,
        height: measured.height,
      };
    } catch {
      rect = { left: 0, top: 0, width: 0, height: 0 };
    }
    const scaleX = rect.width > 0 ? effectiveWidth / rect.width : 1;
    const scaleY = rect.height > 0 ? effectiveHeight / rect.height : 1;
    const clientX = Number.isFinite(rawClientX) ? rawClientX : 0;
    const clientY = Number.isFinite(rawClientY) ? rawClientY : 0;

    let targetClip: Clip | null = null;
    if (rect.width > 0 && rect.height > 0) {
      const frameX = (clientX - rect.left) * scaleX;
      const frameY = (clientY - rect.top) * scaleY;
      targetClip = hitTestVisualClip(frameX, frameY);
      if (targetClip && targetClip.id !== selectedActiveClip?.id) {
        selectClip(targetClip.id);
      }
    }
    if (!targetClip) {
      targetClip = selectedActiveClip ?? activeVisualClipsTopDown[0] ?? null;
      if (targetClip && targetClip.id !== selectedActiveClip?.id) {
        selectClip(targetClip.id);
      }
    }
    if (!targetClip) return;
    // Locked clips/tracks can be selected but cannot be dragged.
    if (isClipLocked(manifest, targetClip)) return;
    if (dragListenersRef.current) detachDragListeners();

    const baseX = targetClip.transform.x;
    const baseY = targetClip.transform.y;
    dragRef.current = {
      clipId: targetClip.id,
      startClientX: clientX,
      startClientY: clientY,
      startX: Number.isFinite(baseX) ? baseX : 0,
      startY: Number.isFinite(baseY) ? baseY : 0,
      scaleX,
      scaleY,
      lastX: Number.isFinite(baseX) ? baseX : 0,
      lastY: Number.isFinite(baseY) ? baseY : 0,
    };
    setDragging(true);

    try {
      if (
        mode === "pointer" &&
        typeof element.setPointerCapture === "function" &&
        typeof pointerId === "number"
      ) {
        element.setPointerCapture(pointerId);
      }
    } catch {
      // pointer capture is optional
    }

    if (
      typeof window !== "undefined" &&
      typeof window.addEventListener === "function"
    ) {
      const move = (nativeEvent: MouseEvent) => {
        applyDragMove(nativeEvent.clientX, nativeEvent.clientY);
      };
      const up = () => {
        finishDrag();
      };
      dragListenersRef.current = { move, up, mode };
      if (mode === "pointer") {
        window.addEventListener("pointermove", move);
        window.addEventListener("pointerup", up);
        window.addEventListener("pointercancel", up);
      } else {
        window.addEventListener("mousemove", move);
        window.addEventListener("mouseup", up);
      }
    }
  };

  const handlePointerDown = (event: ReactPointerEvent<HTMLCanvasElement>) => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    if (isBoxSelectMode) {
      if (event.button !== 0) return;
      startMarquee(
        event.clientX,
        event.clientY,
        canvas,
        "pointer",
        event.pointerId
      );
      return;
    }
    startDrag(event.clientX, event.clientY, canvas, "pointer", event.pointerId);
  };

  const handleMouseDown = (event: ReactMouseEvent<HTMLCanvasElement>) => {
    // Avoid starting a duplicate mouse drag when pointerdown already began one.
    if (dragRef.current || marqueeRef.current) return;
    const canvas = canvasRef.current;
    if (!canvas) return;
    if (isBoxSelectMode) {
      if (event.button !== 0) return;
      startMarquee(event.clientX, event.clientY, canvas, "mouse");
      return;
    }
    startDrag(event.clientX, event.clientY, canvas, "mouse");
  };

  const handlePointerMove = (event: ReactPointerEvent<HTMLCanvasElement>) => {
    if (marqueeRef.current) {
      updateMarqueeMove(event.clientX, event.clientY);
      return;
    }
    if (!dragRef.current) return;
    applyDragMove(event.clientX, event.clientY);
  };

  const handleMouseMove = (event: ReactMouseEvent<HTMLCanvasElement>) => {
    if (marqueeRef.current) {
      updateMarqueeMove(event.clientX, event.clientY);
      return;
    }
    if (!dragRef.current) return;
    applyDragMove(event.clientX, event.clientY);
  };

  const startScaleHandle = (
    corner: "nw" | "ne" | "se" | "sw",
    event: ReactPointerEvent<HTMLButtonElement>
  ) => {
    if (!manifest || !selectedActiveClip) return;
    if (isClipLocked(manifest, selectedActiveClip)) return;
    event.stopPropagation();
    event.preventDefault();
    detachScaleListeners();

    const initialScale =
      Number.isFinite(selectedActiveClip.transform.scale) &&
      selectedActiveClip.transform.scale > 0
        ? selectedActiveClip.transform.scale
        : 1;
    const signX = corner === "ne" || corner === "se" ? 1 : -1;
    const signY = corner === "se" || corner === "sw" ? 1 : -1;

    scaleRef.current = {
      clipId: selectedActiveClip.id,
      startClientX: event.clientX,
      startClientY: event.clientY,
      initialScale,
      signX,
      signY,
      lastScale: initialScale,
    };
    setScaling(true);

    const handleMove = (ev: MouseEvent) => {
      const sc = scaleRef.current;
      if (!sc) return;
      const dx = (ev.clientX - sc.startClientX) * sc.signX;
      const dy = (ev.clientY - sc.startClientY) * sc.signY;
      const delta = (dx + dy) / 260;
      const nextScale =
        Math.round(clamp(sc.initialScale + delta, 0.05, 5) * 100) / 100;
      if (nextScale === sc.lastScale) return;
      sc.lastScale = nextScale;
      setPreviewTransform({ clipId: sc.clipId, scale: nextScale });
    };

    const handleUp = () => {
      finishScale();
    };

    scaleListenersRef.current = { move: handleMove, up: handleUp };
    window.addEventListener("pointermove", handleMove);
    window.addEventListener("pointerup", handleUp);
    window.addEventListener("pointercancel", handleUp);
  };

  const handlePointerUp = (event: ReactPointerEvent<HTMLCanvasElement>) => {
    if (marqueeRef.current) {
      finishMarquee(event.clientX, event.clientY);
      return;
    }
    if (dragRef.current) finishDrag();
  };

  const handlePointerCancel = () => {
    if (marqueeRef.current) {
      cancelMarquee();
      return;
    }
    if (dragRef.current) finishDrag();
  };

  const handleMouseUp = (event: ReactMouseEvent<HTMLCanvasElement>) => {
    if (marqueeRef.current) {
      finishMarquee(event.clientX, event.clientY);
      return;
    }
    if (dragRef.current) finishDrag();
  };

  // Compute selected clip's live transformed bounds in stage % coordinates for
  // positioning the corner scale handles accurately on the clip itself.
  const selectedClipDisplayTransform = useMemo(() => {
    if (!selectedActiveClip) return null;
    const tx =
      previewTransform?.clipId === selectedActiveClip.id &&
      previewTransform.x !== undefined
        ? previewTransform.x
        : Number.isFinite(selectedActiveClip.transform.x)
          ? selectedActiveClip.transform.x
          : 0;
    const ty =
      previewTransform?.clipId === selectedActiveClip.id &&
      previewTransform.y !== undefined
        ? previewTransform.y
        : Number.isFinite(selectedActiveClip.transform.y)
          ? selectedActiveClip.transform.y
          : 0;
    const scale =
      previewTransform?.clipId === selectedActiveClip.id &&
      previewTransform.scale !== undefined
        ? previewTransform.scale
        : Number.isFinite(selectedActiveClip.transform.scale) &&
            selectedActiveClip.transform.scale > 0
          ? selectedActiveClip.transform.scale
          : 1;
    const halfW = (effectiveWidth / 2) * scale;
    const halfH = (effectiveHeight / 2) * scale;
    const cx = effectiveWidth / 2 + tx;
    const cy = effectiveHeight / 2 + ty;
    const leftPct = clamp(((cx - halfW) / effectiveWidth) * 100, 1, 99);
    const rightPct = clamp(((cx + halfW) / effectiveWidth) * 100, 1, 99);
    const topPct = clamp(((cy - halfH) / effectiveHeight) * 100, 1, 99);
    const bottomPct = clamp(((cy + halfH) / effectiveHeight) * 100, 1, 99);
    return { x: tx, y: ty, scale, leftPct, rightPct, topPct, bottomPct };
  }, [selectedActiveClip, previewTransform, effectiveWidth, effectiveHeight]);

  const stageStyle = useMemo<CSSProperties>(() => {
    const ratio = `${effectiveWidth} / ${effectiveHeight}`;
    if (containerSize.width > 0 && containerSize.height > 0) {
      const availableWidth = Math.max(64, containerSize.width - 24);
      const availableHeight = Math.max(64, containerSize.height - 24);
      let scale: number;
      if (zoom === "fit") {
        scale = Math.min(
          availableWidth / effectiveWidth,
          availableHeight / effectiveHeight
        );
        scale = Math.max(0.01, scale);
      } else if (zoom === "50") {
        scale = 0.5;
      } else {
        scale = 1;
      }
      return {
        width: `${Math.max(1, Math.round(effectiveWidth * scale))}px`,
        height: `${Math.max(1, Math.round(effectiveHeight * scale))}px`,
        aspectRatio: ratio,
      };
    }
    return {
      width: zoom === "50" ? "50%" : "100%",
      aspectRatio: ratio,
      maxHeight: "100%",
    };
  }, [containerSize, zoom, effectiveWidth, effectiveHeight]);

  const safeZoneAttr = showSafeZones ? "true" : "false";
  const overlaysAttr = showOverlays ? "true" : "false";

  return (
    <div
      ref={containerRef}
      className={`relative flex min-h-0 flex-1 items-center justify-center overflow-auto p-3 ${className ?? ""}`}
      style={{ backgroundColor: "var(--bg-sunken)" }}
      data-testid="video-stage"
    >
      <div
        className="relative shrink-0 overflow-hidden rounded-md border shadow-lg"
        style={{
          ...stageStyle,
          backgroundColor: "var(--bg-canvas)",
          borderColor: "var(--border-subtle)",
          boxShadow: "0 18px 40px rgba(0, 0, 0, 0.45)",
        }}
        data-testid="video-stage-frame"
        data-aspect-ratio={dimensions.ratioLabel}
        data-safe-zones={safeZoneAttr}
        data-overlays={overlaysAttr}
        data-zoom={zoom}
      >
        {/* Base Blender-style transparency checkerboard backdrop */}
        <div
          data-testid="video-stage-backdrop"
          className="absolute inset-0"
          style={{
            backgroundColor: "var(--bg-canvas)",
            backgroundImage:
              "repeating-conic-gradient(var(--bg-sunken) 0% 25%, var(--bg-canvas) 0% 50%)",
            backgroundSize: "16px 16px",
          }}
        />

        {manifest && activeVideoClips.length === 0 ? (
          <div
            className="absolute inset-0 flex flex-col items-center justify-center gap-1.5 text-center"
            style={{ color: "var(--text-muted)" }}
            data-testid="stage-empty-media"
          >
            <Film className="h-6 w-6" aria-hidden="true" />
            <span className="text-xs font-medium">
              {manifest.name
                ? "No A/B-cut footage at playhead"
                : "No footage at playhead"}
            </span>
          </div>
        ) : null}

        {/* Hidden synchronized video/image sources consumed by the canvas
            compositor (kept mounted so decoding/seek tests keep working). */}
        {mediaLayers.map((layer) => {
          const clip = clipsById.get(layer.stripId);
          if (!clip) return null;
          const track = tracksById.get(clip.trackId);
          const clipMuted = Boolean(storeMuted || track?.muted || clip.muted);
          const clipVolume = clamp(
            storeVolume *
              (Number.isFinite(layer.state.volume) ? layer.state.volume : 1),
            0,
            1
          );
          const sourceTime = Math.max(
            0,
            (Number.isFinite(clip.sourceIn) ? clip.sourceIn : 0) +
              layer.localTime
          );
          const hasSource =
            Boolean(clip.sourcePath) && !mediaErrors[clip.id];

          if (hasSource) {
            if (layer.stripType === "image") {
              return (
                <ImageMediaLayer
                  key={clip.id}
                  clip={clip}
                  projectRoot={resolvedProjectRoot}
                  registerElement={registerMediaElement}
                  onReady={handleMediaReady}
                  onError={markMediaError}
                />
              );
            }
            return (
              <VideoMediaLayer
                key={clip.id}
                clip={clip}
                projectRoot={resolvedProjectRoot}
                sourceTime={sourceTime}
                isPlaying={isPlaying && !playbackReverse}
                playbackRate={playbackRate}
                muted={clipMuted}
                volume={clipVolume}
                registerElement={registerMediaElement}
                onReady={handleMediaReady}
                onError={markMediaError}
              />
            );
          }

          const trackColor =
            clip.kind === "b_cut"
              ? "var(--track-bcut)"
              : clip.kind === "a_cut"
                ? "var(--track-acut)"
                : "var(--accent-blue)";
          const label =
            clip.kind === "b_cut"
              ? "B-Cut"
              : clip.kind === "a_cut"
                ? "A-Cut"
                : layer.stripType === "image"
                  ? "Image"
                  : "Media";

          return (
            <div
              key={clip.id}
              className="absolute inset-0 flex flex-col items-center justify-center gap-1"
              style={{
                backgroundImage: `linear-gradient(135deg, color-mix(in srgb, ${trackColor} 22%, var(--bg-canvas)), var(--bg-canvas) 70%)`,
              }}
              data-testid={`video-placeholder-${clip.id}`}
            >
              <span
                className="rounded-[var(--radius-sm)] px-1.5 py-0.5 font-mono text-[11px]"
                style={{
                  backgroundColor: "color-mix(in srgb, var(--bg-surface) 78%, transparent)",
                  color: trackColor,
                }}
              >
                {label}
              </span>
              <span
                className="max-w-[80%] truncate text-xs font-medium"
                style={{ color: "var(--text-secondary)" }}
              >
                {clip.name}
              </span>
              <span className="text-[11px]" style={{ color: "var(--text-muted)" }}>
                {clip.sourcePath ? "Media unavailable" : "No media source"}
              </span>
            </div>
          );
        })}

        {/* Audio layers (sound strips / legacy voice, hidden and synced) */}
        {activeAudioClips.map((clip) => {
          if (!clip.sourcePath) return null;
          const localTime = currentTime - clip.timelineStart;
          const resolved = resolveClipStateAtTime(clip, localTime);
          const track = tracksById.get(clip.trackId);
          const clipMuted = Boolean(storeMuted || track?.muted || clip.muted);
          const clipVolume = clamp(storeVolume * resolved.volume, 0, 1);
          const sourceTime = Math.max(
            0,
            clip.sourceIn + (currentTime - clip.timelineStart)
          );
          return (
            <AudioMediaLayer
              key={clip.id}
              clip={clip}
              projectRoot={resolvedProjectRoot}
              sourceTime={sourceTime}
              isPlaying={isPlaying && !playbackReverse}
              playbackRate={playbackRate}
              muted={clipMuted}
              volume={clipVolume}
            />
          );
        })}

        {/* Single-canvas preview compositor (all visual strips, overlays) */}
        <canvas
          ref={canvasRef}
          width={previewBufferSize.width}
          height={previewBufferSize.height}
          className="absolute inset-0 h-full w-full"
          style={{
            touchAction: "none",
            cursor: isBoxSelectMode
              ? "crosshair"
              : selectedClipLocked
                ? "not-allowed"
                : selectedActiveClip || activeVisualClipsTopDown.length > 0
                  ? dragging
                    ? "grabbing"
                    : "grab"
                  : "default",
          }}
          aria-label="Preview compositor canvas"
          data-testid="preview-canvas"
          data-tool-mode={toolMode}
          onPointerDown={handlePointerDown}
          onPointerMove={handlePointerMove}
          onPointerUp={handlePointerUp}
          onPointerCancel={handlePointerCancel}
          onMouseDown={handleMouseDown}
          onMouseMove={handleMouseMove}
          onMouseUp={handleMouseUp}
        />

        {/* Marquee selection rectangle for Select Object tool */}
        {isBoxSelectMode && marqueeBox ? (
          <div
            data-testid="preview-marquee-box"
            aria-hidden="true"
            className="pointer-events-none absolute z-30 rounded-[2px]"
            style={{
              left: `${marqueeBox.left}px`,
              top: `${marqueeBox.top}px`,
              width: `${marqueeBox.width}px`,
              height: `${marqueeBox.height}px`,
              border: "1.5px solid var(--accent-crimson)",
              backgroundColor:
                "color-mix(in srgb, var(--accent-crimson) 18%, transparent)",
            }}
          />
        ) : null}

        {/* Interactive corner scale handles positioned around the selected clip's transformed bounds */}
        {showOverlays &&
        !isBoxSelectMode &&
        selectedActiveClip &&
        selectedClipDisplayTransform &&
        !selectedClipLocked &&
        isVisualStrip(selectedActiveClip) ? (
          <div
            data-testid="preview-transform-handles"
            className="pointer-events-none absolute inset-0 z-20"
          >
            {(
              [
                [
                  "nw",
                  selectedClipDisplayTransform.leftPct,
                  selectedClipDisplayTransform.topPct,
                  "cursor-nwse-resize",
                ],
                [
                  "ne",
                  selectedClipDisplayTransform.rightPct,
                  selectedClipDisplayTransform.topPct,
                  "cursor-nesw-resize",
                ],
                [
                  "sw",
                  selectedClipDisplayTransform.leftPct,
                  selectedClipDisplayTransform.bottomPct,
                  "cursor-nesw-resize",
                ],
                [
                  "se",
                  selectedClipDisplayTransform.rightPct,
                  selectedClipDisplayTransform.bottomPct,
                  "cursor-nwse-resize",
                ],
              ] as const
            ).map(([corner, leftPct, topPct, cursorClass]) => (
              <button
                key={corner}
                type="button"
                aria-label={`Scale clip (${corner})`}
                data-testid={`scale-handle-${corner}`}
                onPointerDown={(e) => startScaleHandle(corner, e)}
                className={`pointer-events-auto absolute h-3 w-3 -translate-x-1/2 -translate-y-1/2 rounded-[2px] border border-white shadow ${cursorClass}`}
                style={{
                  left: `${leftPct}%`,
                  top: `${topPct}%`,
                  backgroundColor: "var(--accent-crimson)",
                  boxShadow: "0 0 8px rgba(225, 29, 72, 0.7)",
                }}
              />
            ))}

            {dragging || scaling ? (
              <div
                data-testid="preview-transform-readout"
                className="glass-popover pointer-events-none absolute bottom-2 left-1/2 -translate-x-1/2 rounded-full px-2.5 py-0.5 text-[11px] font-semibold tabular-nums text-white"
              >
                X {Math.round(selectedClipDisplayTransform.x)} · Y{" "}
                {Math.round(selectedClipDisplayTransform.y)} ·{" "}
                {Math.round(selectedClipDisplayTransform.scale * 100)}%
              </div>
            ) : null}
          </div>
        ) : null}

      </div>
    </div>
  );
});

export default VideoStage;
