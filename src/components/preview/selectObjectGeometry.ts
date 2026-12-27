import { resolveClipStateAtTime } from "../../engine/keyframes";
import { channelOfTrack } from "../../engine/normalizeManifest";
import { resolveActiveClips, stripTypeOf } from "../../engine/sequencer";
import type {
  Clip,
  ProjectManifest,
  SelectedObjectRef,
  StripType,
} from "../../types/project";

export interface StageViewportRect {
  left: number;
  top: number;
  width: number;
  height: number;
}

export interface CanvasPoint {
  x: number;
  y: number;
}

export interface CanvasRect {
  x: number;
  y: number;
  width: number;
  height: number;
}

const EXCLUDED_OBJECT_STRIP_TYPES: ReadonlySet<StripType> = new Set([
  "sound",
  "adjustment",
  "effect",
  "meta",
]);

function finiteOr(value: number | undefined, fallback: number): number {
  return typeof value === "number" && Number.isFinite(value) ? value : fallback;
}

function clamp(value: number, min: number, max: number): number {
  if (!Number.isFinite(value)) return min;
  return Math.min(max, Math.max(min, value));
}

/**
 * Compute the rendered canvas sub-rectangle inside a letterboxed/pillarboxed
 * container when an aspect ratio differs from the container's aspect ratio.
 */
export function computeFittedCanvasRect(
  containerRect: StageViewportRect,
  canvasWidth: number,
  canvasHeight: number
): StageViewportRect {
  if (
    containerRect.width <= 0 ||
    containerRect.height <= 0 ||
    canvasWidth <= 0 ||
    canvasHeight <= 0
  ) {
    return { ...containerRect };
  }
  const scale = Math.min(
    containerRect.width / canvasWidth,
    containerRect.height / canvasHeight
  );
  const renderedWidth = canvasWidth * scale;
  const renderedHeight = canvasHeight * scale;
  return {
    left: containerRect.left + (containerRect.width - renderedWidth) / 2,
    top: containerRect.top + (containerRect.height - renderedHeight) / 2,
    width: renderedWidth,
    height: renderedHeight,
  };
}

/**
 * Convert a pointer position in viewport CSS pixels into manifest canvas
 * coordinates, accounting for stage scaling and optional letterboxing.
 */
export function clientPointToCanvasPoint(
  clientX: number,
  clientY: number,
  stageRect: StageViewportRect,
  canvasWidth: number,
  canvasHeight: number,
  options?: { letterboxed?: boolean; clampToCanvas?: boolean }
): CanvasPoint {
  const safeW = canvasWidth > 0 ? canvasWidth : 1920;
  const safeH = canvasHeight > 0 ? canvasHeight : 1080;
  const targetRect = options?.letterboxed
    ? computeFittedCanvasRect(stageRect, safeW, safeH)
    : stageRect;
  const scaleX = targetRect.width > 0 ? safeW / targetRect.width : 1;
  const scaleY = targetRect.height > 0 ? safeH / targetRect.height : 1;
  const rawX = (finiteOr(clientX, 0) - targetRect.left) * scaleX;
  const rawY = (finiteOr(clientY, 0) - targetRect.top) * scaleY;
  if (options?.clampToCanvas) {
    return {
      x: clamp(rawX, 0, safeW),
      y: clamp(rawY, 0, safeH),
    };
  }
  return { x: rawX, y: rawY };
}

/** Normalize two corner points into a non-negative axis-aligned rectangle. */
export function normalizeCanvasRect(
  start: CanvasPoint,
  end: CanvasPoint
): CanvasRect {
  const minX = Math.min(start.x, end.x);
  const minY = Math.min(start.y, end.y);
  const maxX = Math.max(start.x, end.x);
  const maxY = Math.max(start.y, end.y);
  return {
    x: minX,
    y: minY,
    width: maxX - minX,
    height: maxY - minY,
  };
}

/**
 * Treat a tiny drag (< thresholdPx in CSS pixels) as a point click hit-test.
 */
export function isPointSelectionGesture(
  startClient: CanvasPoint,
  endClient: CanvasPoint,
  thresholdPx = 4
): boolean {
  const dx = finiteOr(endClient.x, 0) - finiteOr(startClient.x, 0);
  const dy = finiteOr(endClient.y, 0) - finiteOr(startClient.y, 0);
  return Math.hypot(dx, dy) < thresholdPx;
}

/**
 * True if a clip can be selected by the Preview "Select Object" marquee tool.
 * Includes motion, movie, image, text, and color strips on visible tracks;
 * excludes hidden tracks, audio/sound, adjustment, effect, and meta strips.
 */
export function isSelectableVisualClip(
  clip: Clip,
  manifest: ProjectManifest
): boolean {
  const track = manifest.tracks.find((t) => t.id === clip.trackId);
  if (track?.hidden) return false;
  const st = stripTypeOf(clip);
  return !EXCLUDED_OBJECT_STRIP_TYPES.has(st);
}

/**
 * Return active selectable visual clips at `currentTime`, sorted topmost first
 * by sequencer channel descending, then clip order descending (matching
 * compositor paint order).
 */
export function sortSelectableVisualClipsTopDown(
  manifest: ProjectManifest,
  currentTime: number
): Clip[] {
  const tracksById = new Map(manifest.tracks.map((t) => [t.id, t] as const));
  const indexById = new Map(
    manifest.clips.map((c, index) => [c.id, index] as const)
  );
  return resolveActiveClips(manifest.clips, currentTime)
    .filter((clip) => isSelectableVisualClip(clip, manifest))
    .sort((a, b) => {
      const trackA = tracksById.get(a.trackId);
      const trackB = tracksById.get(b.trackId);
      const chA = trackA ? channelOfTrack(trackA, manifest.tracks) : 0;
      const chB = trackB ? channelOfTrack(trackB, manifest.tracks) : 0;
      if (chB !== chA) return chB - chA;
      return (indexById.get(b.id) ?? 0) - (indexById.get(a.id) ?? 0);
    });
}

function getClipLocalHalfSize(
  clip: Clip,
  canvasWidth: number,
  canvasHeight: number
): { halfW: number; halfH: number } {
  const st = stripTypeOf(clip);
  if (st === "color") {
    const w =
      typeof clip.colorWidth === "number" &&
      Number.isFinite(clip.colorWidth) &&
      clip.colorWidth > 0
        ? clip.colorWidth
        : canvasWidth;
    const h =
      typeof clip.colorHeight === "number" &&
      Number.isFinite(clip.colorHeight) &&
      clip.colorHeight > 0
        ? clip.colorHeight
        : canvasHeight;
    return { halfW: w / 2, halfH: h / 2 };
  }
  return { halfW: canvasWidth / 2, halfH: canvasHeight / 2 };
}

function getClipLocalCroppedBounds(
  clip: Clip,
  canvasWidth: number,
  canvasHeight: number
): { minX: number; maxX: number; minY: number; maxY: number } | null {
  const { halfW, halfH } = getClipLocalHalfSize(clip, canvasWidth, canvasHeight);
  const fullW = halfW * 2;
  const fullH = halfH * 2;
  const left = clamp(finiteOr(clip.crop?.left, 0), 0, 1);
  const right = clamp(finiteOr(clip.crop?.right, 0), 0, 1);
  const top = clamp(finiteOr(clip.crop?.top, 0), 0, 1);
  const bottom = clamp(finiteOr(clip.crop?.bottom, 0), 0, 1);
  if (left + right >= 1 || top + bottom >= 1) {
    return null;
  }
  return {
    minX: -halfW + left * fullW,
    maxX: halfW - right * fullW,
    minY: -halfH + top * fullH,
    maxY: halfH - bottom * fullH,
  };
}

/**
 * Compute the 4 transformed canvas-space corners of a clip's oriented bounding
 * box at `currentTime`, accounting for clip transform and `crop`.
 * Returns an empty array if the clip is completely cropped away.
 */
export function getClipTransformedCorners(
  clip: Clip,
  currentTime: number,
  canvasWidth: number,
  canvasHeight: number
): CanvasPoint[] {
  const bounds = getClipLocalCroppedBounds(clip, canvasWidth, canvasHeight);
  if (!bounds) return [];

  const localTime = clamp(currentTime - clip.timelineStart, 0, clip.duration);
  const resolved = resolveClipStateAtTime(clip, localTime);
  const tx = finiteOr(resolved.transform.x, 0);
  const ty = finiteOr(resolved.transform.y, 0);
  const baseScale = finiteOr(resolved.transform.scale, 1);
  const scaleX = finiteOr(resolved.transform.scaleX, baseScale);
  const scaleY = finiteOr(resolved.transform.scaleY, baseScale);
  const rotationRad = (finiteOr(resolved.transform.rotation, 0) * Math.PI) / 180;
  const cos = Math.cos(rotationRad);
  const sin = Math.sin(rotationRad);

  const cx = canvasWidth / 2 + tx;
  const cy = canvasHeight / 2 + ty;
  const minX = bounds.minX * scaleX;
  const maxX = bounds.maxX * scaleX;
  const minY = bounds.minY * scaleY;
  const maxY = bounds.maxY * scaleY;

  const transformLocal = (lx: number, ly: number): CanvasPoint => ({
    x: cx + lx * cos - ly * sin,
    y: cy + lx * sin + ly * cos,
  });

  return [
    transformLocal(minX, minY),
    transformLocal(maxX, minY),
    transformLocal(maxX, maxY),
    transformLocal(minX, maxY),
  ];
}

/** Test if a canvas-space point lies inside a clip's transformed & cropped bounds. */
export function pointHitsClip(
  point: CanvasPoint,
  clip: Clip,
  currentTime: number,
  canvasWidth: number,
  canvasHeight: number
): boolean {
  const bounds = getClipLocalCroppedBounds(clip, canvasWidth, canvasHeight);
  if (!bounds) return false;

  const localTime = clamp(currentTime - clip.timelineStart, 0, clip.duration);
  const resolved = resolveClipStateAtTime(clip, localTime);
  const tx = finiteOr(resolved.transform.x, 0);
  const ty = finiteOr(resolved.transform.y, 0);
  const baseScale = finiteOr(resolved.transform.scale, 1);
  const scaleX = Math.max(0.05, Math.abs(finiteOr(resolved.transform.scaleX, baseScale)));
  const scaleY = Math.max(0.05, Math.abs(finiteOr(resolved.transform.scaleY, baseScale)));
  const rotRad = (finiteOr(resolved.transform.rotation, 0) * Math.PI) / 180;

  const dx = point.x - (canvasWidth / 2 + tx);
  const dy = point.y - (canvasHeight / 2 + ty);
  const cos = Math.cos(-rotRad);
  const sin = Math.sin(-rotRad);
  const localX = (dx * cos - dy * sin) / scaleX;
  const localY = (dx * sin + dy * cos) / scaleY;
  return (
    localX >= bounds.minX &&
    localX <= bounds.maxX &&
    localY >= bounds.minY &&
    localY <= bounds.maxY
  );
}

function projectPolygon(
  points: readonly CanvasPoint[],
  axis: CanvasPoint
): { min: number; max: number } {
  let min = Infinity;
  let max = -Infinity;
  for (const p of points) {
    const proj = p.x * axis.x + p.y * axis.y;
    if (proj < min) min = proj;
    if (proj > max) max = proj;
  }
  return { min, max };
}

/**
 * Exact Separating Axis Theorem (SAT) intersection test between an axis-aligned
 * marquee rectangle and an oriented 4-corner clip bounding box.
 */
export function rectIntersectsPolygon(
  rect: CanvasRect,
  polygon: readonly CanvasPoint[]
): boolean {
  if (polygon.length === 0) return false;
  const rectCorners: CanvasPoint[] = [
    { x: rect.x, y: rect.y },
    { x: rect.x + rect.width, y: rect.y },
    { x: rect.x + rect.width, y: rect.y + rect.height },
    { x: rect.x, y: rect.y + rect.height },
  ];

  const axes: CanvasPoint[] = [
    { x: 1, y: 0 },
    { x: 0, y: 1 },
  ];

  for (let i = 0; i < polygon.length; i += 1) {
    const p1 = polygon[i];
    const p2 = polygon[(i + 1) % polygon.length];
    const edgeX = p2.x - p1.x;
    const edgeY = p2.y - p1.y;
    const len = Math.hypot(edgeX, edgeY);
    if (len > 1e-6) {
      axes.push({ x: -edgeY / len, y: edgeX / len });
    }
  }

  for (const axis of axes) {
    const projA = projectPolygon(rectCorners, axis);
    const projB = projectPolygon(polygon, axis);
    if (projA.max < projB.min - 1e-6 || projB.max < projA.min - 1e-6) {
      return false;
    }
  }
  return true;
}

/** Build a `SelectedObjectRef` payload from a manifest clip. */
export function buildSelectedObjectRef(
  manifest: ProjectManifest,
  clip: Clip
): SelectedObjectRef {
  const track = manifest.tracks.find((t) => t.id === clip.trackId);
  return {
    clipId: clip.id,
    name: clip.name,
    stripType: stripTypeOf(clip),
    trackId: clip.trackId,
    ...(track?.name ? { trackName: track.name } : {}),
    ...(clip.motionModule ? { motionModule: clip.motionModule } : {}),
  };
}

/**
 * Hit-test the topmost active selectable visual clip at `currentTime` using
 * either a marquee rectangle or a single-point gesture.
 */
export function hitTestSelectObject(
  manifest: ProjectManifest,
  currentTime: number,
  canvasWidth: number,
  canvasHeight: number,
  gesture: {
    start: CanvasPoint;
    end: CanvasPoint;
    isPoint: boolean;
  }
): SelectedObjectRef | null {
  const candidates = sortSelectableVisualClipsTopDown(manifest, currentTime);
  if (candidates.length === 0) return null;

  const rect = normalizeCanvasRect(gesture.start, gesture.end);
  for (const clip of candidates) {
    if (gesture.isPoint) {
      if (pointHitsClip(gesture.end, clip, currentTime, canvasWidth, canvasHeight)) {
        return buildSelectedObjectRef(manifest, clip);
      }
    } else {
      const corners = getClipTransformedCorners(
        clip,
        currentTime,
        canvasWidth,
        canvasHeight
      );
      if (rectIntersectsPolygon(rect, corners)) {
        return buildSelectedObjectRef(manifest, clip);
      }
    }
  }
  return null;
}
