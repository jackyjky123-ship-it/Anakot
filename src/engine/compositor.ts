/**
 * Preview compositor (Task 04).
 *
 * Evaluates the sequencer frame (`evaluateFrame` in `sequencer.ts`) and draws
 * the resulting layers bottom -> top (ascending Blender channel) onto a single
 * 2D canvas. The same math is mirrored by the FFmpeg exporter (Task 05):
 *
 * - Layer order: higher channel composites on top; hidden tracks are already
 *   excluded by `evaluateFrame`.
 * - Source raster:
 *   - `movie` / `image`: drawn from the synchronized DOM `<video>` / `<img>`
 *     element using the legacy exporter fit rule (contain + centred pad).
 *   - `motion`: rendered through `renderMotion` (same runner as the legacy
 *     `drawMotionFrame` helper).
 *   - `color`: fills the full project frame with `clip.color ?? "#000000"`.
 *     Blender colour strips have their own width/height; in the core scope the
 *     strip fills the whole frame unless a `crop` rectangle is set (documented
 *     simplification).
 *   - `text`: wrapped/aligned text raster with optional outline and shadow,
 *     then transformed like any other visual strip.
 *   - `adjustment`: pass-through layer; its modifiers, blend mode and opacity
 *     are applied to the accumulated composite beneath it. Adjustment strip
 *     transforms/crops are ignored (Blender adjustment layers are full-frame).
 * - Geometry (centre-origin): translate by `(width/2 + x, height/2 + y)`,
 *   rotate by `rotation` degrees, scale by `scale`, flip around the source draw
 *   centre (`flipX`/`flipY`), draw source. `crop` is applied as a source-rect
 *   crop (left/right/top/bottom fractions of the source raster) before the
 *   strip transform, in the same fitting space as the exporter.
 * - Sampling: `filter` maps to Canvas2D smoothing:
 *   - `nearest`  -> `imageSmoothingEnabled = false`
 *   - `bilinear` -> `imageSmoothingEnabled = true`, quality `"low"`
 *   - `bicubic`  -> `imageSmoothingEnabled = true`, quality `"high"`
 * - Appearance: `ctx.filter = layer.canvasFilter` (composed by
 *   `canvasFilterFor` in `sequencer.ts`) and `ctx.globalAlpha = opacity`.
 * - Blend: {@link BLEND_TO_COMPOSITE}. `normal`/`alpha_over` -> `source-over`,
 *   `add` -> `lighter`; all other Task 01 blend modes map to their matching
 *   Canvas2D `globalCompositeOperation`. The two-input `alpha_under` effect is
 *   not a blend mode; it is handled by {@link compositeBuffers} which draws
 *   input1 over input2.
 * - Effect strips: inputs are rendered into their own offscreen buffers
 *   (recursively, bottom-up) and combined into one buffer. Input strips
 *   consumed by a present effect are not drawn again on their own channels; if
 *   an effect is missing an input (`evaluateFrame` emits no effect layer) the
 *   inputs remain in the normal layer list and draw pass-through.
 *   - `crossfade` / `gamma_cross`: `lerp(input1, input2, progress)` in sRGB
 *     space (gamma crossfade approximates the same sRGB lerp; documented
 *     simplification). Optional `power` raises the progress (`progress^power`).
 *     Pixel `getImageData`/`putImageData` mixing is premultiplied so alpha and
 *     transparent endpoints stay exact; partial contexts fall back to layered
 *     `drawImage` alpha.
 *   - `wipe`: `single` / `double` half-plane masks at `angle`, `iris` circle,
 *     `clock` radial sweep, compositing input2 over input1 through the mask.
 *   - `add` / `subtract` / `multiply` / `alpha_over` / `alpha_under` /
 *     `color_mix`: buffer-level composites via {@link compositeBuffers}.
 *     `subtract` uses a per-pixel fallback when `getImageData` is available and
 *     degrades to a `difference` composite otherwise.
 *   - `glow`: bright pass (luma above {@link glowThreshold}) -> blur ->
 *     additive composite over the input.
 *   - `gaussian_blur`: blurred copy composited over the input buffer.
 *   - `speed`: source-time remap is already applied by `sequencer.ts`; draws
 *     the mapped input as-is.
 * - Preview buffers: offscreen canvases are pooled per strip/effect key and
 *   only resized when the frame dimensions change. `computePreviewBufferSize`
 *   caps the working buffers to the displayed stage size × devicePixelRatio
 *   (never allocating full 4K buffers for the preview stage).
 */

import {
  EFFECT_STRIP_TYPES,
  type BlendMode,
  type Clip,
  type ColorManagementSettings,
  type ColorViewTransform,
  type EffectStripType,
  type ProjectManifest,
  type StripCrop,
  type StripFilter,
  type TextAlign,
  type TextStripData,
  type TextValign,
  type WipeTransition,
} from "../types/project";
import { BUILTIN_TEMPLATES } from "../templates/builtinTemplates";
import { renderMotion } from "./motionRunner";
import {
  evaluateFrame,
  isSingleInputEffect,
  type EvaluatedFrame,
  type EvaluatedLayer,
} from "./sequencer";

/** Mapping from Task 01 blend modes to Canvas2D composite operations. */
export const BLEND_TO_COMPOSITE: Record<BlendMode, GlobalCompositeOperation> = {
  normal: "source-over",
  alpha_over: "source-over",
  add: "lighter",
  multiply: "multiply",
  screen: "screen",
  overlay: "overlay",
  darken: "darken",
  lighten: "lighten",
  soft_light: "soft-light",
  hard_light: "hard-light",
  difference: "difference",
  exclusion: "exclusion",
  color_dodge: "color-dodge",
  color_burn: "color-burn",
};

const EFFECT_TYPE_SET = new Set<string>(EFFECT_STRIP_TYPES);
const MAX_EFFECT_DEPTH = 16;

/** Resolve a blend mode to a valid Canvas2D composite operation. */
export function blendToComposite(
  mode: BlendMode | string | undefined
): GlobalCompositeOperation {
  if (typeof mode === "string" && mode in BLEND_TO_COMPOSITE) {
    return BLEND_TO_COMPOSITE[mode as BlendMode];
  }
  return "source-over";
}

/** Image smoothing settings derived from a strip `filter`. */
export interface SmoothingSettings {
  enabled: boolean;
  quality: ImageSmoothingQuality;
}

/** Map a strip filter (`nearest`/`bilinear`/`bicubic`) to smoothing settings. */
export function smoothingForFilter(
  filter: StripFilter | string | undefined
): SmoothingSettings {
  switch (filter) {
    case "nearest":
      return { enabled: false, quality: "low" };
    case "bicubic":
      return { enabled: true, quality: "high" };
    case "bilinear":
    default:
      return { enabled: true, quality: "low" };
  }
}

/* ------------------------------------------------------------------------- */
/* Geometry                                                                   */
/* ------------------------------------------------------------------------- */

export interface RectF {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface LayerTransform {
  x: number;
  y: number;
  scale: number;
  rotation: number;
}

export type LayerFitMode = "contain" | "cover" | "stretch";

export interface LayerGeometryInput {
  frameWidth: number;
  frameHeight: number;
  sourceWidth: number;
  sourceHeight: number;
  transform?: Partial<LayerTransform>;
  crop?: Partial<StripCrop>;
  flipX?: boolean;
  flipY?: boolean;
  /** Default `"contain"` matches the exporter `scale`/`pad` fit. */
  fit?: LayerFitMode;
}

export interface LayerGeometry {
  /** Cropped source rectangle in source pixel coordinates. */
  sourceRect: RectF;
  /** Fitted source rectangle inside the frame before cropping/transform. */
  fitRect: RectF;
  /** Destination of the cropped source in frame coordinates before transform. */
  destRect: RectF;
  /** Frame-centre origin translated by the strip's x/y. */
  origin: { x: number; y: number };
  /** Rotation in degrees (passed through finite values). */
  rotation: number;
  /** Uniform scale factor. */
  scale: number;
  flipX: boolean;
  flipY: boolean;
}

function finiteNumber(value: unknown, fallback: number): number {
  return typeof value === "number" && Number.isFinite(value) ? value : fallback;
}

function positiveNumber(value: unknown, fallback: number): number {
  const numeric = finiteNumber(value, fallback);
  return numeric > 0 ? numeric : fallback;
}

function clamp(value: number, min: number, max: number): number {
  if (!Number.isFinite(value)) return min;
  return Math.min(max, Math.max(min, value));
}

function clamp01(value: number): number {
  return clamp(value, 0, 1);
}

function formatDecimal(value: number): string {
  if (!Number.isFinite(value)) return "0";
  const rounded = Number(value.toFixed(4));
  return Object.is(rounded, -0) ? "0" : String(rounded);
}

/* ------------------------------------------------------------------------- */
/* Color management                                                           */
/* ------------------------------------------------------------------------- */

interface SafeColorManagement {
  viewTransform: ColorViewTransform;
  exposure: number;
  gamma: number;
}

function safeColorManagement(
  settings: ColorManagementSettings | undefined
): SafeColorManagement | null {
  if (!settings || typeof settings !== "object") return null;
  const rawVt = settings.viewTransform;
  const viewTransform: ColorViewTransform =
    rawVt === "agx" || rawVt === "filmic" || rawVt === "standard"
      ? rawVt
      : "standard";
  const exposure = clamp(finiteNumber(settings.exposure, 0), -10, 10);
  const rawGamma = finiteNumber(settings.gamma, 1);
  const gamma = clamp(rawGamma > 0 ? rawGamma : 1, 0.1, 5);
  if (
    viewTransform === "standard" &&
    Math.abs(exposure) <= 1e-9 &&
    Math.abs(gamma - 1) <= 1e-9
  ) {
    return null;
  }
  return { viewTransform, exposure, gamma };
}

function filmicCurve(value: number): number {
  const x = Math.max(0, value);
  return Math.max(
    0,
    (x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14)
  );
}

function agxCurve(value: number): number {
  const x = Math.max(0, value);
  // Preview-scale AgX-like soft shoulder with a gentle midpoint lift.
  return Math.max(0, (1.05 * x) / (1 + 0.15 * x));
}

/**
 * Apply color management to straight RGBA bytes in place (mutates `data`)
 * and return it. Order: exposure (linear multiplier `2^exposure`), view
 * transform approximate tone curve (`filmic` ACES-fit / `agx` soft shoulder),
 * then output gamma (`out = in^(1/gamma)`). Alpha is preserved.
 */
export function applyColorManagementPixels(
  data: Uint8ClampedArray,
  settings?: ColorManagementSettings
): Uint8ClampedArray {
  const safe = safeColorManagement(settings);
  if (!safe) return data;
  const exposureFactor = Math.pow(2, safe.exposure);
  const gammaExponent = 1 / safe.gamma;
  for (let i = 0; i + 3 < data.length; i += 4) {
    for (let c = 0; c < 3; c += 1) {
      let value = (data[i + c] / 255) * exposureFactor;
      if (safe.viewTransform === "filmic") {
        value = filmicCurve(value);
      } else if (safe.viewTransform === "agx") {
        value = agxCurve(value);
      }
      if (Math.abs(gammaExponent - 1) > 1e-9) {
        value = Math.pow(Math.max(0, value), gammaExponent);
      }
      data[i + c] = Math.round(clamp01(value) * 255);
    }
  }
  return data;
}

/**
 * CSS filter approximation of {@link applyColorManagementPixels} used when a
 * Canvas2D context cannot read/write pixels (partial/fake contexts). Returns
 * `"none"` for identity color management.
 */
export function colorManagementFilterFor(
  settings?: ColorManagementSettings
): string {
  const safe = safeColorManagement(settings);
  if (!safe) return "none";
  const parts: string[] = [];
  const exposureFactor = Math.pow(2, safe.exposure);
  if (Math.abs(exposureFactor - 1) > 1e-6) {
    parts.push(`brightness(${formatDecimal(exposureFactor)})`);
  }
  if (safe.viewTransform === "filmic") {
    parts.push("contrast(1.1)");
    parts.push("saturate(0.95)");
  } else if (safe.viewTransform === "agx") {
    parts.push("brightness(1.03)");
    parts.push("contrast(1.05)");
    parts.push("saturate(0.9)");
  }
  if (Math.abs(safe.gamma - 1) > 1e-6) {
    // Approximate output gamma by matching mid-gray (0.5) brightness.
    const factor = clamp(
      Math.pow(0.5, 1 / safe.gamma - 1),
      0.05,
      20
    );
    if (Math.abs(factor - 1) > 1e-6) {
      parts.push(`brightness(${formatDecimal(factor)})`);
    }
  }
  return parts.length > 0 ? parts.join(" ") : "none";
}

function tryApplyColorManagementToCanvas(
  ctx: CanvasRenderingContext2D,
  width: number,
  height: number,
  settings?: ColorManagementSettings
): boolean {
  if (
    typeof ctx.getImageData !== "function" ||
    typeof ctx.putImageData !== "function" ||
    width <= 0 ||
    height <= 0
  ) {
    return false;
  }
  try {
    const image = ctx.getImageData(0, 0, width, height);
    if (!image || !image.data) return false;
    applyColorManagementPixels(image.data, settings);
    ctx.putImageData(image, 0, 0);
    return true;
  } catch {
    return false;
  }
}

/**
 * Compute crop source rect, contain/cover fit rect and final draw rect for a
 * layer. All returned rects are in frame coordinates unless noted; crop values
 * are fractions of the source raster in `[0, 1]`.
 */
export function computeLayerGeometry(input: LayerGeometryInput): LayerGeometry {
  const frameWidth = positiveNumber(input.frameWidth, 1920);
  const frameHeight = positiveNumber(input.frameHeight, 1080);
  const sourceWidth = positiveNumber(input.sourceWidth, 1);
  const sourceHeight = positiveNumber(input.sourceHeight, 1);

  const left = clamp01(finiteNumber(input.crop?.left, 0));
  const right = clamp01(finiteNumber(input.crop?.right, 0));
  const top = clamp01(finiteNumber(input.crop?.top, 0));
  const bottom = clamp01(finiteNumber(input.crop?.bottom, 0));
  const widthFraction = Math.max(0, 1 - left - right);
  const heightFraction = Math.max(0, 1 - top - bottom);

  const sourceRect: RectF = {
    x: sourceWidth * left,
    y: sourceHeight * top,
    width: sourceWidth * widthFraction,
    height: sourceHeight * heightFraction,
  };

  const fit = input.fit ?? "contain";
  let scaleX: number;
  let scaleY: number;
  if (fit === "stretch") {
    scaleX = frameWidth / sourceWidth;
    scaleY = frameHeight / sourceHeight;
  } else {
    const containScale = Math.min(
      frameWidth / sourceWidth,
      frameHeight / sourceHeight
    );
    const coverScale = Math.max(
      frameWidth / sourceWidth,
      frameHeight / sourceHeight
    );
    const scale = fit === "cover" ? coverScale : containScale;
    scaleX = scale;
    scaleY = scale;
  }

  const fittedWidth = sourceWidth * scaleX;
  const fittedHeight = sourceHeight * scaleY;
  const fitRect: RectF = {
    x: (frameWidth - fittedWidth) / 2,
    y: (frameHeight - fittedHeight) / 2,
    width: fittedWidth,
    height: fittedHeight,
  };

  const destRect: RectF = {
    x: fitRect.x + sourceRect.x * scaleX,
    y: fitRect.y + sourceRect.y * scaleY,
    width: sourceRect.width * scaleX,
    height: sourceRect.height * scaleY,
  };

  const transform = input.transform ?? {};
  const x = finiteNumber(transform.x, 0);
  const y = finiteNumber(transform.y, 0);
  const scale = positiveNumber(transform.scale, 1);
  const rotation = finiteNumber(transform.rotation, 0);

  return {
    sourceRect,
    fitRect,
    destRect,
    origin: {
      x: frameWidth / 2 + x,
      y: frameHeight / 2 + y,
    },
    rotation,
    scale,
    flipX: Boolean(input.flipX),
    flipY: Boolean(input.flipY),
  };
}

/* ------------------------------------------------------------------------- */
/* Wipe masks                                                                 */
/* ------------------------------------------------------------------------- */

export interface Point {
  x: number;
  y: number;
}

export interface WipeMaskSpec {
  transition: WipeTransition;
  progress: number;
  /** Normalized angle in degrees `[0, 360)`. */
  angle: number;
  width: number;
  height: number;
  center: Point;
  /** Polygon for `single`/`double` masks. */
  polygon?: Point[];
  /** Radius for `iris`/`clock` masks. */
  radius?: number;
  /** Start/end sweep angle (radians) for `clock` masks. */
  startAngle?: number;
  endAngle?: number;
  /** Nothing revealed yet (progress <= 0). */
  empty: boolean;
  /** Everything revealed (progress >= 1). */
  full: boolean;
}

function normalizeTransition(value: unknown): WipeTransition {
  return value === "double" || value === "iris" || value === "clock"
    ? value
    : "single";
}

function normalizeAngle(angle: unknown): number {
  const raw = finiteNumber(angle, 0);
  const wrapped = ((raw % 360) + 360) % 360;
  return Object.is(wrapped, -0) ? 0 : wrapped;
}

/**
 * Resolve the wipe mask geometry for a `wipe` effect.
 * - `single`: half-plane reveal moving in the direction of `angle`
 *   (0° = left -> right, 90° = top -> bottom).
 * - `double`: symmetric band expanding from the centre line both ways.
 * - `iris`: circle expanding from the frame centre.
 * - `clock`: radial sweep clockwise from 12 o'clock, rotated by `angle`.
 */
export function resolveWipeMask(options: {
  transition?: WipeTransition | string;
  angle?: number;
  progress?: number;
  width?: number;
  height?: number;
}): WipeMaskSpec {
  const transition = normalizeTransition(options.transition);
  const progress = clamp01(finiteNumber(options.progress, 0));
  const angle = normalizeAngle(options.angle);
  const width = positiveNumber(options.width, 1920);
  const height = positiveNumber(options.height, 1080);
  const center: Point = { x: width / 2, y: height / 2 };
  const empty = progress <= 0;
  const full = progress >= 1;

  const radians = (angle * Math.PI) / 180;
  const dx = Math.cos(radians);
  const dy = Math.sin(radians);
  const halfProjection =
    Math.abs(dx) * (width / 2) + Math.abs(dy) * (height / 2);
  const diagonal = Math.hypot(width, height);
  const reach = diagonal * 2;
  const perpendicular: Point = { x: -dy, y: dx };

  const spec: WipeMaskSpec = {
    transition,
    progress,
    angle,
    width,
    height,
    center,
    empty,
    full,
  };

  if (transition === "iris") {
    spec.radius = Math.hypot(width / 2, height / 2) * progress;
    return spec;
  }

  if (transition === "clock") {
    const startAngle = -Math.PI / 2 + radians;
    spec.radius = Math.hypot(width / 2, height / 2) + 2;
    spec.startAngle = startAngle;
    spec.endAngle = startAngle + Math.PI * 2 * progress;
    return spec;
  }

  if (transition === "double") {
    const offset = halfProjection * progress;
    const positiveCentre: Point = {
      x: center.x + dx * offset,
      y: center.y + dy * offset,
    };
    const negativeCentre: Point = {
      x: center.x - dx * offset,
      y: center.y - dy * offset,
    };
    if (empty) {
      spec.polygon = [];
      return spec;
    }
    spec.polygon = [
      {
        x: positiveCentre.x + perpendicular.x * reach,
        y: positiveCentre.y + perpendicular.y * reach,
      },
      {
        x: positiveCentre.x - perpendicular.x * reach,
        y: positiveCentre.y - perpendicular.y * reach,
      },
      {
        x: negativeCentre.x - perpendicular.x * reach,
        y: negativeCentre.y - perpendicular.y * reach,
      },
      {
        x: negativeCentre.x + perpendicular.x * reach,
        y: negativeCentre.y + perpendicular.y * reach,
      },
    ];
    return spec;
  }

  // single: half-plane `dot(p - center, dir) <= t`.
  const offset = -halfProjection + halfProjection * 2 * progress;
  const linePoint: Point = {
    x: center.x + dx * offset,
    y: center.y + dy * offset,
  };
  if (empty) {
    spec.polygon = [];
    return spec;
  }
  spec.polygon = [
    {
      x: linePoint.x + perpendicular.x * reach,
      y: linePoint.y + perpendicular.y * reach,
    },
    {
      x: linePoint.x - perpendicular.x * reach,
      y: linePoint.y - perpendicular.y * reach,
    },
    {
      x: linePoint.x - perpendicular.x * reach - dx * reach,
      y: linePoint.y - perpendicular.y * reach - dy * reach,
    },
    {
      x: linePoint.x + perpendicular.x * reach - dx * reach,
      y: linePoint.y + perpendicular.y * reach - dy * reach,
    },
  ];
  return spec;
}

/** Trace the wipe mask path on a 2D context (caller clips/draws). */
export function traceWipeMask(
  ctx: CanvasRenderingContext2D,
  spec: WipeMaskSpec
): void {
  if (!ctx) return;
  try {
    ctx.beginPath();
    if (spec.full) {
      ctx.rect(0, 0, spec.width, spec.height);
      ctx.closePath();
      return;
    }
    if (spec.empty) return;
    const transition = spec.transition;
    if (transition === "iris") {
      ctx.arc(
        spec.center.x,
        spec.center.y,
        Math.max(0, spec.radius ?? 0),
        0,
        Math.PI * 2
      );
      ctx.closePath();
      return;
    }
    if (transition === "clock") {
      ctx.moveTo(spec.center.x, spec.center.y);
      ctx.arc(
        spec.center.x,
        spec.center.y,
        Math.max(0, spec.radius ?? 0),
        spec.startAngle ?? -Math.PI / 2,
        spec.endAngle ?? Math.PI * 2,
        false
      );
      ctx.closePath();
      return;
    }
    const polygon = spec.polygon ?? [];
    if (polygon.length === 0) return;
    ctx.moveTo(polygon[0].x, polygon[0].y);
    for (let i = 1; i < polygon.length; i += 1) {
      ctx.lineTo(polygon[i].x, polygon[i].y);
    }
    ctx.closePath();
  } catch {
    // Path construction failures should not break the preview loop.
  }
}

/* ------------------------------------------------------------------------- */
/* Mixing / pixel helpers                                                     */
/* ------------------------------------------------------------------------- */

/** Linear interpolation `a + (b - a) * t`. */
export function lerp(a: number, b: number, t: number): number {
  return a + (b - a) * t;
}

/**
 * Crossfade mix factor for input2:
 * 0 -> input1 only, 1 -> input2 only. Optional `power` raises progress.
 */
export function computeCrossfadeMix(progress: number, power?: number): number {
  let t = clamp01(finiteNumber(progress, 0));
  if (typeof power === "number" && Number.isFinite(power) && power > 0) {
    t = Math.pow(t, power);
  }
  return t;
}

/** Bright-pass luminance threshold for a glow effect's `power`. */
export function glowThreshold(power?: number): number {
  if (typeof power === "number" && Number.isFinite(power) && power > 1) {
    return clamp(1 - 1 / power, 0.05, 0.95);
  }
  return 0.5;
}

/**
 * Zero out pixels whose luminance is <= `threshold` (mutates `data` in place).
 * Alpha is preserved for pixels kept in the bright pass.
 */
export function brightPassPixels(
  data: Uint8ClampedArray,
  threshold: number
): void {
  const cutoff = clamp01(finiteNumber(threshold, 0.5));
  for (let i = 0; i + 3 < data.length; i += 4) {
    const luma =
      (0.2126 * data[i] + 0.7152 * data[i + 1] + 0.0722 * data[i + 2]) / 255;
    if (luma <= cutoff) {
      data[i] = 0;
      data[i + 1] = 0;
      data[i + 2] = 0;
      data[i + 3] = 0;
    }
  }
}

/**
 * Per-pixel subtraction `max(0, a - b * alphaB)` on straight RGBA bytes.
 * Mutates `a` in place and returns it. Used by the `subtract` effect's
 * `getImageData` path; alpha becomes the max of both alphas.
 */
export function subtractRgbaPixels(
  a: Uint8ClampedArray,
  b: Uint8ClampedArray
): Uint8ClampedArray {
  const length = Math.min(a.length, b.length);
  for (let i = 0; i + 3 < length; i += 4) {
    const bAlpha = b[i + 3] / 255;
    a[i] = Math.max(0, a[i] - b[i] * bAlpha);
    a[i + 1] = Math.max(0, a[i + 1] - b[i + 1] * bAlpha);
    a[i + 2] = Math.max(0, a[i + 2] - b[i + 2] * bAlpha);
    a[i + 3] = Math.max(a[i + 3], b[i + 3]);
  }
  return a;
}

/**
 * Premultiplied per-pixel RGBA interpolation `a*(1 - mix) + b*mix`.
 * Mutates `a` in place and returns it. Premultiplying avoids the dark halos
 * and alpha errors of a `source-over` overlay when either input has
 * transparent regions (endpoints stay exact: mix 0 -> `a`, mix 1 -> `b`).
 */
export function mixRgbaPixels(
  a: Uint8ClampedArray,
  b: Uint8ClampedArray,
  mix: number
): Uint8ClampedArray {
  const t = clamp01(finiteNumber(mix, 0));
  const length = Math.min(a.length, b.length);
  if (t <= 0) return a;
  if (t >= 1) {
    for (let i = 0; i < length; i += 1) a[i] = b[i];
    return a;
  }
  for (let i = 0; i + 3 < length; i += 4) {
    const alphaA = a[i + 3] / 255;
    const alphaB = b[i + 3] / 255;
    const outAlpha = alphaA + (alphaB - alphaA) * t;
    if (outAlpha <= 1e-6) {
      a[i] = 0;
      a[i + 1] = 0;
      a[i + 2] = 0;
      a[i + 3] = 0;
      continue;
    }
    const weightA = alphaA * (1 - t);
    const weightB = alphaB * t;
    a[i] = (a[i] * weightA + b[i] * weightB) / outAlpha;
    a[i + 1] = (a[i + 1] * weightA + b[i + 1] * weightB) / outAlpha;
    a[i + 2] = (a[i + 2] * weightA + b[i + 2] * weightB) / outAlpha;
    a[i + 3] = outAlpha * 255;
  }
  return a;
}

/* ------------------------------------------------------------------------- */
/* Text layout                                                                */
/* ------------------------------------------------------------------------- */

export interface TextLayoutInput {
  frameWidth: number;
  frameHeight: number;
  text?: Partial<TextStripData>;
  measure?: (text: string, fontSize: number) => number;
}

export interface LaidOutTextLine {
  text: string;
  width: number;
  /** Anchor x according to `align` (left edge / centre / right edge). */
  x: number;
  /** Top y of the line box (draw with `textBaseline = "top"`). */
  y: number;
}

export interface TextLayoutResult {
  fontSize: number;
  lineHeight: number;
  align: TextAlign;
  valign: TextValign;
  box: { x: number; y: number; width: number; height: number };
  lines: LaidOutTextLine[];
}

function defaultTextMeasure(value: string, fontSize: number): number {
  return value.length * fontSize * 0.55;
}

/** Word-wrap text into lines fitting `maxWidth` (preserves explicit newlines). */
export function wrapTextLines(
  text: string,
  maxWidth: number,
  measure: (text: string) => number
): string[] {
  const width = positiveNumber(maxWidth, 1);
  const paragraphs = String(text ?? "").split(/\r?\n/);
  const lines: string[] = [];
  for (const paragraph of paragraphs) {
    const words = paragraph.split(/\s+/).filter((word) => word.length > 0);
    if (words.length === 0) {
      lines.push("");
      continue;
    }
    let current = "";
    for (const word of words) {
      const next = current ? `${current} ${word}` : word;
      let fits = false;
      try {
        const measured = measure(next);
        fits = Number.isFinite(measured) ? measured <= width : true;
      } catch {
        fits = true;
      }
      if (!current || fits) {
        current = next;
      } else {
        lines.push(current);
        current = word;
      }
    }
    if (current) lines.push(current);
  }
  return lines.length > 0 ? lines : [""];
}

/**
 * Lay out a text strip inside the frame:
 * - `wrapWidth` (when positive) is the text box width, centred horizontally.
 * - `align` positions each line at the left/center/right of that box.
 * - `valign` positions the block at the top/center/bottom of the frame.
 */
export function layoutText(input: TextLayoutInput): TextLayoutResult {
  const frameWidth = positiveNumber(input.frameWidth, 1920);
  const frameHeight = positiveNumber(input.frameHeight, 1080);
  const data = input.text ?? {};
  const fontSize = positiveNumber(data.size, frameHeight * 0.05);
  const measure =
    input.measure ?? ((value: string) => defaultTextMeasure(value, fontSize));

  const align: TextAlign =
    data.align === "center" || data.align === "right" ? data.align : "left";
  const valign: TextValign =
    data.valign === "middle" || data.valign === "bottom"
      ? data.valign
      : "top";

  const wrapWidth = finiteNumber(data.wrapWidth, 0);
  const boxWidth =
    wrapWidth > 0 ? Math.min(frameWidth, wrapWidth) : frameWidth;
  const boxX = (frameWidth - boxWidth) / 2;
  const box = { x: boxX, y: 0, width: boxWidth, height: frameHeight };

  const wrapped = wrapTextLines(
    String(data.text ?? ""),
    boxWidth,
    (value) => measure(value, fontSize)
  );
  const lineHeight = fontSize * 1.2;
  const totalHeight = wrapped.length * lineHeight;
  const startTop =
    valign === "middle"
      ? (frameHeight - totalHeight) / 2
      : valign === "bottom"
        ? frameHeight - totalHeight
        : 0;
  const anchorX =
    align === "center"
      ? boxX + boxWidth / 2
      : align === "right"
        ? boxX + boxWidth
        : boxX;

  const lines: LaidOutTextLine[] = wrapped.map((line, index) => {
    let width = 0;
    try {
      const measured = measure(line, fontSize);
      width = Number.isFinite(measured) && measured > 0 ? measured : 0;
    } catch {
      width = 0;
    }
    return {
      text: line,
      width,
      x: anchorX,
      y: startTop + index * lineHeight,
    };
  });

  return {
    fontSize,
    lineHeight,
    align,
    valign,
    box,
    lines,
  };
}

/* ------------------------------------------------------------------------- */
/* Motion source resolution (shared with VideoStage)                          */
/* ------------------------------------------------------------------------- */

function basename(path: string): string {
  const parts = path.replace(/\\/g, "/").split("/");
  return parts[parts.length - 1] || path;
}

function stripExtension(name: string): string {
  return name.replace(/\.(ts|tsx|js|jsx)$/i, "");
}

/**
 * Resolve the TypeScript source for a motion_gfx clip.
 * Looks in the explicit `motionSources` map first, then manifest template
 * metadata and finally the built-in templates.
 */
export function resolveMotionSource(
  clip: Clip,
  motionSources?: Record<string, string>,
  manifest?: ProjectManifest | null
): string | null {
  const modulePath = clip.motionModule?.trim();
  if (!modulePath) return null;
  const normalized = modulePath.replace(/\\/g, "/").replace(/^\.\//, "");
  const base = basename(normalized);
  const stem = stripExtension(base);

  if (motionSources) {
    const candidateKeys = [
      modulePath,
      normalized,
      base,
      stem,
      `motion/${base}`,
      `motion/${stem}.ts`,
    ];
    for (const key of candidateKeys) {
      const direct = motionSources[key];
      if (typeof direct === "string" && direct.trim().length > 0) {
        return direct;
      }
    }
    for (const [key, value] of Object.entries(motionSources)) {
      const normalizedKey = key.replace(/\\/g, "/").replace(/^\.\//, "");
      if (
        normalizedKey === normalized &&
        typeof value === "string" &&
        value.trim().length > 0
      ) {
        return value;
      }
    }
  }

  if (manifest) {
    const templates = Array.isArray(manifest.templates)
      ? manifest.templates
      : [];
    const meta = templates.find((template) => {
      if (!template) return false;
      const metaPath = template.modulePath
        ? template.modulePath.replace(/\\/g, "/").replace(/^\.\//, "")
        : "";
      return (
        metaPath === normalized ||
        (metaPath !== "" && basename(metaPath) === base) ||
        template.id === modulePath ||
        template.id === stem
      );
    });
    if (
      meta &&
      typeof meta.source === "string" &&
      meta.source.trim().length > 0
    ) {
      return meta.source;
    }
  }

  const builtin = BUILTIN_TEMPLATES.find((template) => {
    const templatePath = template.modulePath.replace(/^\.\//, "");
    return (
      templatePath === normalized ||
      templatePath === `motion/${normalized}` ||
      templatePath === `motion/${base}` ||
      templatePath === `motion/${stem}.ts` ||
      basename(templatePath) === base ||
      template.id === modulePath ||
      template.id === normalized ||
      template.id === stem
    );
  });
  return builtin?.source ?? null;
}

/* ------------------------------------------------------------------------- */
/* Canvas buffers                                                             */
/* ------------------------------------------------------------------------- */

export type CanvasFactory = (
  width: number,
  height: number
) => HTMLCanvasElement | null;

/** Default canvas factory: DOM canvas, falling back to OffscreenCanvas. */
export function defaultCanvasFactory(
  width: number,
  height: number
): HTMLCanvasElement | null {
  if (
    typeof document !== "undefined" &&
    typeof document.createElement === "function"
  ) {
    const canvas = document.createElement("canvas");
    canvas.width = Math.max(1, Math.round(width));
    canvas.height = Math.max(1, Math.round(height));
    return canvas;
  }
  if (typeof OffscreenCanvas !== "undefined") {
    try {
      return new OffscreenCanvas(
        Math.max(1, Math.round(width)),
        Math.max(1, Math.round(height))
      ) as unknown as HTMLCanvasElement;
    } catch {
      return null;
    }
  }
  return null;
}

export interface BufferSurface {
  canvas: HTMLCanvasElement;
  ctx: CanvasRenderingContext2D;
}

function get2dContext(
  canvas: HTMLCanvasElement | null | undefined
): CanvasRenderingContext2D | null {
  if (!canvas) return null;
  try {
    return canvas.getContext("2d");
  } catch {
    return null;
  }
}

function resetContextState(ctx: CanvasRenderingContext2D): void {
  const resettable = ctx as unknown as { reset?: () => void };
  if (typeof resettable.reset === "function") {
    try {
      resettable.reset();
      return;
    } catch {
      // fall through to manual reset
    }
  }
  try {
    if (typeof ctx.setTransform === "function") {
      ctx.setTransform(1, 0, 0, 1, 0, 0);
    }
    ctx.globalAlpha = 1;
    ctx.globalCompositeOperation = "source-over";
    if ("filter" in ctx || true) ctx.filter = "none";
    ctx.imageSmoothingEnabled = true;
    ctx.imageSmoothingQuality = "low";
    ctx.shadowBlur = 0;
    ctx.shadowColor = "rgba(0, 0, 0, 0)";
    ctx.shadowOffsetX = 0;
    ctx.shadowOffsetY = 0;
    ctx.lineWidth = 1;
    ctx.lineJoin = "miter";
    ctx.lineCap = "butt";
    ctx.fillStyle = "#000000";
    ctx.strokeStyle = "#000000";
    ctx.font = "10px sans-serif";
    ctx.textAlign = "start";
    ctx.textBaseline = "alphabetic";
    if (typeof ctx.setLineDash === "function") ctx.setLineDash([]);
    ctx.lineDashOffset = 0;
  } catch {
    // Partial contexts may not expose every property.
  }
}

function setFilter(ctx: CanvasRenderingContext2D, value: string): void {
  try {
    ctx.filter = value;
  } catch {
    // Older environments without filter support ignore the assignment.
  }
}

/**
 * Reusable offscreen canvas pool keyed by buffer role. Buffers only resize
 * when the requested dimensions change (resizing clears + resets a canvas).
 */
export class CanvasBufferPool {
  private readonly factory: CanvasFactory;
  private readonly canvases = new Map<string, HTMLCanvasElement>();

  constructor(factory: CanvasFactory = defaultCanvasFactory) {
    this.factory = factory;
  }

  acquire(
    key: string,
    width: number,
    height: number
  ): HTMLCanvasElement | null {
    const w = Math.max(1, Math.round(positiveNumber(width, 1)));
    const h = Math.max(1, Math.round(positiveNumber(height, 1)));
    let canvas = this.canvases.get(key);
    if (!canvas) {
      canvas = this.factory(w, h) ?? undefined;
      if (!canvas) return null;
      canvas.width = w;
      canvas.height = h;
      this.canvases.set(key, canvas);
      return canvas;
    }
    if (canvas.width !== w) canvas.width = w;
    if (canvas.height !== h) canvas.height = h;
    return canvas;
  }

  /**
   * Acquire a cleared buffer whose context is scaled so draw calls use the
   * logical `frameWidth` × `frameHeight` coordinate space.
   */
  getSurface(
    key: string,
    bufferWidth: number,
    bufferHeight: number,
    frameWidth: number,
    frameHeight: number
  ): BufferSurface | null {
    const canvas = this.acquire(key, bufferWidth, bufferHeight);
    if (!canvas) return null;
    const ctx = get2dContext(canvas);
    if (!ctx) return null;
    resetContextState(ctx);
    const bw = Math.max(1, canvas.width);
    const bh = Math.max(1, canvas.height);
    try {
      ctx.clearRect(0, 0, bw, bh);
    } catch {
      // ignore clear failures on partial contexts
    }
    const fw = positiveNumber(frameWidth, bw);
    const fh = positiveNumber(frameHeight, bh);
    try {
      if (typeof ctx.setTransform === "function") {
        ctx.setTransform(bw / fw, 0, 0, bh / fh, 0, 0);
      }
    } catch {
      // ignore transform failures
    }
    return { canvas, ctx };
  }

  clear(): void {
    this.canvases.clear();
  }

  get size(): number {
    return this.canvases.size;
  }
}

/**
 * Cap preview working buffer resolution to the displayed stage size times
 * `devicePixelRatio`, never exceeding the project frame resolution.
 */
export function computePreviewBufferSize(
  frameWidth: number,
  frameHeight: number,
  displayWidth?: number,
  displayHeight?: number,
  devicePixelRatio?: number
): { width: number; height: number } {
  const fw = Math.round(positiveNumber(frameWidth, 1920));
  const fh = Math.round(positiveNumber(frameHeight, 1080));
  const dpr =
    typeof devicePixelRatio === "number" &&
    Number.isFinite(devicePixelRatio) &&
    devicePixelRatio > 0
      ? devicePixelRatio
      : 1;
  const hasWidth =
    typeof displayWidth === "number" &&
    Number.isFinite(displayWidth) &&
    displayWidth > 0;
  const hasHeight =
    typeof displayHeight === "number" &&
    Number.isFinite(displayHeight) &&
    displayHeight > 0;
  let scale: number;
  if (hasWidth && hasHeight) {
    scale = Math.min(
      (displayWidth * dpr) / fw,
      (displayHeight * dpr) / fh
    );
  } else if (hasWidth) {
    scale = (displayWidth * dpr) / fw;
  } else if (hasHeight) {
    scale = (displayHeight * dpr) / fh;
  } else {
    // No layout info (jsdom / hidden stage): cap to 960 px wide.
    scale = Math.min(1, 960 / fw);
  }
  if (!Number.isFinite(scale) || scale <= 0) scale = 1;
  scale = Math.min(1, scale);
  return {
    width: Math.max(1, Math.round(fw * scale)),
    height: Math.max(1, Math.round(fh * scale)),
  };
}

/* ------------------------------------------------------------------------- */
/* Frame renderer                                                             */
/* ------------------------------------------------------------------------- */

export interface CompositorDiagnostic {
  clipId: string;
  clipName: string;
  modulePath: string;
  ok: boolean;
  error: string | null;
}

export interface RenderFrameOptions {
  ctx: CanvasRenderingContext2D;
  manifest: ProjectManifest;
  time: number;
  /** Logical frame width/height used for transforms/text and output. */
  width?: number;
  height?: number;
  /** Offscreen buffer pixel resolution (defaults to logical size). */
  bufferWidth?: number;
  bufferHeight?: number;
  motionSources?: Record<string, string>;
  /** Lookup for synced DOM `<video>` / `<img>` elements keyed by strip id. */
  getMediaElement?: (layer: EvaluatedLayer) => CanvasImageSource | null;
  pool?: CanvasBufferPool;
  canvasFactory?: CanvasFactory;
  /** Optional pre-evaluated frame (useful for tests / caching). */
  frame?: EvaluatedFrame;
}

export interface RenderFrameResult {
  frame: EvaluatedFrame;
  diagnostics: CompositorDiagnostic[];
  /** Number of effect layers skipped because an input was unavailable. */
  skippedEffects: number;
}

interface RenderContext {
  manifest: ProjectManifest;
  frameWidth: number;
  frameHeight: number;
  bufferWidth: number;
  bufferHeight: number;
  pool: CanvasBufferPool;
  motionSources?: Record<string, string>;
  getMediaElement?: (layer: EvaluatedLayer) => CanvasImageSource | null;
  clipById: Map<string, Clip>;
  diagnostics: CompositorDiagnostic[];
  skippedEffects: number;
}

function formatError(error: unknown): string {
  if (error instanceof Error) return error.message || error.name || "Unknown error";
  if (typeof error === "string") return error || "Unknown error";
  try {
    return String(error);
  } catch {
    return "Unknown error";
  }
}

function acquireBuffer(
  rctx: RenderContext,
  key: string
): BufferSurface | null {
  return rctx.pool.getSurface(
    key,
    rctx.bufferWidth,
    rctx.bufferHeight,
    rctx.frameWidth,
    rctx.frameHeight
  );
}

function collectConsumed(
  layer: EvaluatedLayer,
  consumed: Set<string>,
  rctx: RenderContext,
  visited: Set<string> = new Set()
): void {
  if (!layer || layer.kind !== "effect" || !layer.sources) return;
  if (visited.has(layer.stripId)) return;
  if (!canRenderLayer(layer, rctx)) return;
  visited.add(layer.stripId);
  const inputs = [layer.sources.input1, layer.sources.input2];
  for (const input of inputs) {
    if (!input) continue;
    consumed.add(input.stripId);
    collectConsumed(input, consumed, rctx, visited);
  }
}

function sourceDimensions(
  source: CanvasImageSource,
  stripType: EvaluatedLayer["stripType"]
): { width: number; height: number } | null {
  const candidate = source as unknown as {
    videoWidth?: number;
    videoHeight?: number;
    naturalWidth?: number;
    naturalHeight?: number;
    width?: number;
    height?: number;
  };
  let width: unknown;
  let height: unknown;
  if (stripType === "image") {
    width =
      candidate.naturalWidth && candidate.naturalWidth > 0
        ? candidate.naturalWidth
        : candidate.width;
    height =
      candidate.naturalHeight && candidate.naturalHeight > 0
        ? candidate.naturalHeight
        : candidate.height;
  } else {
    width =
      candidate.videoWidth && candidate.videoWidth > 0
        ? candidate.videoWidth
        : candidate.naturalWidth && candidate.naturalWidth > 0
          ? candidate.naturalWidth
          : candidate.width;
    height =
      candidate.videoHeight && candidate.videoHeight > 0
        ? candidate.videoHeight
        : candidate.naturalHeight && candidate.naturalHeight > 0
          ? candidate.naturalHeight
          : candidate.height;
  }
  if (
    typeof width === "number" &&
    Number.isFinite(width) &&
    width > 0 &&
    typeof height === "number" &&
    Number.isFinite(height) &&
    height > 0
  ) {
    return { width, height };
  }
  return null;
}

function rasterGeometryFor(
  layer: EvaluatedLayer,
  frameWidth: number,
  frameHeight: number
): LayerGeometry {
  return computeLayerGeometry({
    frameWidth,
    frameHeight,
    sourceWidth: frameWidth,
    sourceHeight: frameHeight,
    transform: layer.transform,
    crop: layer.crop,
    flipX: layer.flipX,
    flipY: layer.flipY,
  });
}

/**
 * Geometry for `"color"` strips. When `colorWidth`/`colorHeight` are provided
 * the solid raster has that pixel size and is centred in the frame (larger
 * strips extend past the frame edges); omitted dimensions default to the full
 * frame. Crop fractions apply to the color strip's own raster, and the strip
 * transform still pivots around the frame centre like other visual layers.
 */
function colorStripGeometryFor(
  layer: EvaluatedLayer,
  frameWidth: number,
  frameHeight: number
): LayerGeometry {
  const width = positiveNumber(layer.colorWidth, frameWidth);
  const height = positiveNumber(layer.colorHeight, frameHeight);
  const left = clamp01(finiteNumber(layer.crop?.left, 0));
  const right = clamp01(finiteNumber(layer.crop?.right, 0));
  const top = clamp01(finiteNumber(layer.crop?.top, 0));
  const bottom = clamp01(finiteNumber(layer.crop?.bottom, 0));
  const widthFraction = Math.max(0, 1 - left - right);
  const heightFraction = Math.max(0, 1 - top - bottom);
  const fitX = (frameWidth - width) / 2;
  const fitY = (frameHeight - height) / 2;
  const sourceRect: RectF = {
    x: width * left,
    y: height * top,
    width: width * widthFraction,
    height: height * heightFraction,
  };
  const destRect: RectF = {
    x: fitX + sourceRect.x,
    y: fitY + sourceRect.y,
    width: sourceRect.width,
    height: sourceRect.height,
  };
  const transform = layer.transform ?? {
    x: 0,
    y: 0,
    scale: 1,
    rotation: 0,
  };
  return {
    sourceRect,
    fitRect: { x: fitX, y: fitY, width, height },
    destRect,
    origin: {
      x: frameWidth / 2 + finiteNumber(transform.x, 0),
      y: frameHeight / 2 + finiteNumber(transform.y, 0),
    },
    rotation: finiteNumber(transform.rotation, 0),
    scale: positiveNumber(transform.scale, 1),
    flipX: Boolean(layer.flipX),
    flipY: Boolean(layer.flipY),
  };
}

function sourceForLayer(
  layer: EvaluatedLayer,
  rctx: RenderContext
): { source: CanvasImageSource; dims: { width: number; height: number } } | null {
  let source: CanvasImageSource | null = null;
  try {
    source = rctx.getMediaElement?.(layer) ?? null;
  } catch {
    return null;
  }
  if (!source) return null;
  const dims = sourceDimensions(source, layer.stripType);
  if (!dims) return null;
  return { source, dims };
}

/**
 * Non-mutating availability preflight used to decide whether an effect can
 * consume its inputs. Inputs of an effect whose media/text raster cannot be
 * drawn yet stay on their own channels (Task 04: skip the effect gracefully
 * and keep inputs drawn normally).
 */
function canRenderLayer(
  layer: EvaluatedLayer | undefined,
  rctx: RenderContext,
  depth = 0,
  visiting: Set<string> = new Set()
): boolean {
  if (!layer || depth > MAX_EFFECT_DEPTH) return false;
  if (layer.kind === "effect") {
    const effectType = layer.effect?.type;
    if (
      typeof effectType !== "string" ||
      !EFFECT_TYPE_SET.has(effectType) ||
      visiting.has(layer.stripId)
    ) {
      return false;
    }
    const required = isSingleInputEffect(effectType as EffectStripType) ? 1 : 2;
    const input1 = layer.sources?.input1;
    const input2 = layer.sources?.input2;
    if (!input1 || (required === 2 && !input2)) return false;
    visiting.add(layer.stripId);
    const ok =
      canRenderLayer(input1, rctx, depth + 1, visiting) &&
      (required === 1 || canRenderLayer(input2, rctx, depth + 1, visiting));
    visiting.delete(layer.stripId);
    return ok;
  }
  if (layer.kind !== "visual") return false;
  switch (layer.stripType) {
    case "movie":
    case "image": {
      const resolved = sourceForLayer(layer, rctx);
      if (!resolved) return false;
      const geometry = computeLayerGeometry({
        frameWidth: rctx.frameWidth,
        frameHeight: rctx.frameHeight,
        sourceWidth: resolved.dims.width,
        sourceHeight: resolved.dims.height,
        transform: layer.transform,
        crop: layer.crop,
        flipX: layer.flipX,
        flipY: layer.flipY,
        fit: "contain",
      });
      return geometry.destRect.width > 0 && geometry.destRect.height > 0;
    }
    case "color": {
      const geometry = colorStripGeometryFor(
        layer,
        rctx.frameWidth,
        rctx.frameHeight
      );
      return geometry.destRect.width > 0 && geometry.destRect.height > 0;
    }
    case "text": {
      const data = layer.text;
      if (!data || typeof data.text !== "string" || data.text.length === 0) {
        return false;
      }
      const geometry = rasterGeometryFor(
        layer,
        rctx.frameWidth,
        rctx.frameHeight
      );
      return geometry.destRect.width > 0 && geometry.destRect.height > 0;
    }
    case "motion":
      return true;
    default:
      return false;
  }
}

function withLayerTransform(
  ctx: CanvasRenderingContext2D,
  layer: EvaluatedLayer,
  frameWidth: number,
  frameHeight: number,
  draw: () => void
): void {
  ctx.save();
  try {
    ctx.translate(
      frameWidth / 2 + layer.transform.x,
      frameHeight / 2 + layer.transform.y
    );
    ctx.rotate((layer.transform.rotation * Math.PI) / 180);
    ctx.scale(layer.transform.scale, layer.transform.scale);
    ctx.translate(-frameWidth / 2, -frameHeight / 2);
    draw();
  } finally {
    try {
      ctx.restore();
    } catch {
      // ignore restore failures on partial contexts
    }
  }
}

function drawMotionPlaceholder(
  ctx: CanvasRenderingContext2D,
  width: number,
  height: number,
  label: string
): void {
  let saved = false;
  try {
    if (typeof ctx.save === "function") {
      ctx.save();
      saved = true;
    }
    const boxW = width * 0.56;
    const boxH = Math.max(60, height * 0.16);
    const boxX = (width - boxW) / 2;
    const boxY = (height - boxH) / 2;
    ctx.strokeStyle = "#38BDF8";
    ctx.lineWidth = Math.max(2, Math.min(width, height) / 480);
    if (typeof ctx.setLineDash === "function") ctx.setLineDash([12, 8]);
    ctx.strokeRect(boxX, boxY, boxW, boxH);
    if (typeof ctx.setLineDash === "function") ctx.setLineDash([]);
    if (typeof ctx.fillText === "function") {
      ctx.fillStyle = "#38BDF8";
      ctx.font = `600 ${Math.max(16, Math.round(height * 0.034))}px "Inter", system-ui, sans-serif`;
      ctx.textAlign = "center";
      ctx.textBaseline = "middle";
      ctx.fillText(
        label.length > 42 ? `${label.slice(0, 41)}…` : label,
        width / 2,
        height / 2
      );
    }
  } catch {
    // Placeholder rendering must never break the preview.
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

function textFont(fontSize: number): string {
  return `600 ${formatDecimal(fontSize)}px "Inter", system-ui, sans-serif`;
}

/**
 * Apply a full-frame raster's crop rect (clip to `destRect`) and `flipX`/
 * `flipY` (mirror around the raster's draw centre) before drawing text or
 * motion content. Movie/image layers crop via their source rect instead.
 */
function applyRasterCropAndFlip(
  ctx: CanvasRenderingContext2D,
  geometry: LayerGeometry,
  frameWidth: number,
  frameHeight: number
): void {
  const dest = geometry.destRect;
  const cropped =
    Math.abs(dest.x) > 1e-6 ||
    Math.abs(dest.y) > 1e-6 ||
    dest.width < frameWidth - 1e-6 ||
    dest.height < frameHeight - 1e-6;
  if (
    cropped &&
    typeof ctx.beginPath === "function" &&
    typeof ctx.rect === "function" &&
    typeof ctx.clip === "function"
  ) {
    ctx.beginPath();
    ctx.rect(dest.x, dest.y, dest.width, dest.height);
    ctx.clip();
  }
  if (geometry.flipX || geometry.flipY) {
    const cx = dest.x + dest.width / 2;
    const cy = dest.y + dest.height / 2;
    ctx.translate(cx, cy);
    ctx.scale(geometry.flipX ? -1 : 1, geometry.flipY ? -1 : 1);
    ctx.translate(-cx, -cy);
  }
}

function drawVisualRaster(
  layer: EvaluatedLayer,
  surface: BufferSurface,
  rctx: RenderContext
): boolean {
  const ctx = surface.ctx;
  const frameWidth = rctx.frameWidth;
  const frameHeight = rctx.frameHeight;

  if (layer.stripType === "movie" || layer.stripType === "image") {
    const resolved = sourceForLayer(layer, rctx);
    if (!resolved) return false;
    const { source, dims } = resolved;
    const geometry = computeLayerGeometry({
      frameWidth,
      frameHeight,
      sourceWidth: dims.width,
      sourceHeight: dims.height,
      transform: layer.transform,
      crop: layer.crop,
      flipX: layer.flipX,
      flipY: layer.flipY,
      fit: "contain",
    });
    if (geometry.destRect.width <= 0 || geometry.destRect.height <= 0) {
      return false;
    }
    const smoothing = smoothingForFilter(layer.filter);
    try {
      ctx.imageSmoothingEnabled = smoothing.enabled;
      ctx.imageSmoothingQuality = smoothing.quality;
    } catch {
      // ignore unsupported smoothing properties
    }
    try {
      withLayerTransform(ctx, layer, frameWidth, frameHeight, () => {
        const dest = geometry.destRect;
        if (geometry.flipX || geometry.flipY) {
          const cx = dest.x + dest.width / 2;
          const cy = dest.y + dest.height / 2;
          ctx.translate(cx, cy);
          ctx.scale(geometry.flipX ? -1 : 1, geometry.flipY ? -1 : 1);
          ctx.translate(-cx, -cy);
        }
        const src = geometry.sourceRect;
        ctx.drawImage(
          source,
          src.x,
          src.y,
          src.width,
          src.height,
          dest.x,
          dest.y,
          dest.width,
          dest.height
        );
      });
      return true;
    } catch {
      return false;
    }
  }

  if (layer.stripType === "color") {
    const color =
      typeof layer.color === "string" && layer.color.length > 0
        ? layer.color
        : "#000000";
    const geometry = colorStripGeometryFor(layer, frameWidth, frameHeight);
    if (geometry.destRect.width <= 0 || geometry.destRect.height <= 0) {
      return false;
    }
    try {
      withLayerTransform(ctx, layer, frameWidth, frameHeight, () => {
        // Flip around the color rect's own centre (solid fill is unaffected,
        // kept for geometry parity with other lit rasters).
        const dest = geometry.destRect;
        if (geometry.flipX || geometry.flipY) {
          const cx = dest.x + dest.width / 2;
          const cy = dest.y + dest.height / 2;
          ctx.translate(cx, cy);
          ctx.scale(geometry.flipX ? -1 : 1, geometry.flipY ? -1 : 1);
          ctx.translate(-cx, -cy);
        }
        ctx.fillStyle = color;
        ctx.fillRect(dest.x, dest.y, dest.width, dest.height);
      });
      return true;
    } catch {
      return false;
    }
  }

  if (layer.stripType === "text") {
    const data = layer.text;
    if (!data || typeof data.text !== "string" || data.text.length === 0) {
      return false;
    }
    const geometry = rasterGeometryFor(layer, frameWidth, frameHeight);
    if (geometry.destRect.width <= 0 || geometry.destRect.height <= 0) {
      return false;
    }
    const layout = layoutText({
      frameWidth,
      frameHeight,
      text: data,
      measure: (value, size) => {
        try {
          ctx.font = textFont(size);
          const metrics = ctx.measureText(value);
          if (metrics && Number.isFinite(metrics.width)) return metrics.width;
        } catch {
          // fall through to estimate
        }
        return defaultTextMeasure(value, size);
      },
    });
    try {
      withLayerTransform(ctx, layer, frameWidth, frameHeight, () => {
        applyRasterCropAndFlip(ctx, geometry, frameWidth, frameHeight);
        ctx.font = textFont(layout.fontSize);
        ctx.textAlign = layout.align;
        ctx.textBaseline = "top";
        ctx.fillStyle =
          typeof data.color === "string" && data.color.length > 0
            ? data.color
            : "#FFFFFF";
        const outline = data.outline;
        const shadow = data.shadow;
        if (shadow && typeof shadow === "object") {
          ctx.shadowColor =
            typeof shadow.color === "string" ? shadow.color : "rgba(0,0,0,0.75)";
          ctx.shadowBlur = finiteNumber(shadow.blur, 0);
          ctx.shadowOffsetX = finiteNumber(shadow.dx, 0);
          ctx.shadowOffsetY = finiteNumber(shadow.dy, 0);
        }
        const hasOutline =
          outline && typeof outline === "object" && finiteNumber(outline.width, 0) > 0;
        if (hasOutline && outline) {
          ctx.strokeStyle =
            typeof outline.color === "string" ? outline.color : "#000000";
          ctx.lineWidth = finiteNumber(outline.width, 0);
          ctx.lineJoin = "round";
        }
        for (const line of layout.lines) {
          if (hasOutline && typeof ctx.strokeText === "function") {
            ctx.strokeText(line.text, line.x, line.y);
          }
          if (typeof ctx.fillText === "function") {
            ctx.fillText(line.text, line.x, line.y);
          }
        }
      });
      return true;
    } catch {
      return false;
    }
  }

  if (layer.stripType === "motion") {
    const geometry = rasterGeometryFor(layer, frameWidth, frameHeight);
    if (geometry.destRect.width <= 0 || geometry.destRect.height <= 0) {
      return false;
    }
    const clip = rctx.clipById.get(layer.stripId);
    const fallbackClip = {
      id: layer.stripId,
      name: layer.stripId,
      motionModule: layer.motionModule,
      duration: Math.max(0, layer.localTime),
    } as Clip;
    const effectiveClip = clip ?? fallbackClip;
    const modulePath =
      layer.motionModule ?? effectiveClip.motionModule ?? "";
    const source = resolveMotionSource(
      effectiveClip,
      rctx.motionSources,
      rctx.manifest
    );
    const clipName = effectiveClip.name || layer.stripId;
    if (!source) {
      withLayerTransform(ctx, layer, frameWidth, frameHeight, () => {
        applyRasterCropAndFlip(ctx, geometry, frameWidth, frameHeight);
        drawMotionPlaceholder(
          ctx,
          frameWidth,
          frameHeight,
          `${clipName} — no motion source`
        );
      });
      rctx.diagnostics.push({
        clipId: layer.stripId,
        clipName,
        modulePath,
        ok: false,
        error: `No motion source found for ${modulePath || clipName}`,
      });
      return true;
    }

    const duration =
      typeof effectiveClip.duration === "number" &&
      Number.isFinite(effectiveClip.duration) &&
      effectiveClip.duration > 0
        ? effectiveClip.duration
        : 0;
    const rawTime = finiteNumber(layer.localTime, 0);
    const localTime = Math.max(0, rawTime);
    const progress = duration > 0 ? clamp01(localTime / duration) : 0;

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
      ctx.translate(
        frameWidth / 2 + layer.transform.x,
        frameHeight / 2 + layer.transform.y
      );
      ctx.rotate((layer.transform.rotation * Math.PI) / 180);
      ctx.scale(layer.transform.scale, layer.transform.scale);
      ctx.translate(-frameWidth / 2, -frameHeight / 2);
      applyRasterCropAndFlip(ctx, geometry, frameWidth, frameHeight);
      outcome = renderMotion(ctx, source, {
        width: frameWidth,
        height: frameHeight,
        time: localTime,
        duration,
        progress,
        props: layer.state.props,
      });
    } catch (error) {
      outcome = { ok: false, error: formatError(error) };
    } finally {
      if (saved) {
        try {
          ctx.restore();
        } catch {
          // ignore
        }
      }
    }
    rctx.diagnostics.push({
      clipId: layer.stripId,
      clipName,
      modulePath,
      ok: outcome.ok,
      error: outcome.error,
    });
    return true;
  }

  return false;
}

/**
 * Effective CSS filter for a layer: `canvasFilter` (all 8 modifiers +
 * saturation) followed by the clip's `colorMatrix.multiply` as an RGB
 * `brightness()` term. Canvas filters preserve alpha, so RGB multiplication
 * leaves alpha untouched unless `multiplyAlpha` is set.
 */
function layerAppearanceFilter(layer: EvaluatedLayer): string {
  const base =
    typeof layer.canvasFilter === "string" && layer.canvasFilter.length > 0
      ? layer.canvasFilter
      : "none";
  const multiply = finiteNumber(layer.colorMatrix?.multiply, 1);
  if (multiply >= 0 && Math.abs(multiply - 1) > 1e-6) {
    const term = `brightness(${formatDecimal(multiply)})`;
    return base === "none" ? term : `${base} ${term}`;
  }
  return base;
}

/**
 * Effective alpha for a layer. `opacity` is Blender's blend alpha; when
 * `multiplyAlpha` is true the `multiply` factor scales alpha as well (clamped
 * to `[0, 1]`), otherwise alpha is preserved and only RGB is multiplied.
 */
function layerAppearanceAlpha(layer: EvaluatedLayer): number {
  const opacity = clamp01(finiteNumber(layer.opacity, 1));
  const multiply = finiteNumber(layer.colorMatrix?.multiply, 1);
  if (layer.multiplyAlpha && multiply >= 0) {
    return clamp01(opacity * multiply);
  }
  return opacity;
}

function applyAppearance(
  raw: BufferSurface,
  layer: EvaluatedLayer,
  prefix: string,
  rctx: RenderContext
): BufferSurface | null {
  const filter = layerAppearanceFilter(layer);
  const alpha = layerAppearanceAlpha(layer);
  if (filter === "none" && alpha >= 1) return raw;
  const out = acquireBuffer(rctx, `${prefix}:appearance`);
  if (!out) return raw;
  out.ctx.save();
  try {
    out.ctx.globalAlpha = alpha;
    setFilter(out.ctx, filter);
    out.ctx.drawImage(
      raw.canvas,
      0,
      0,
      rctx.frameWidth,
      rctx.frameHeight
    );
  } catch {
    // keep opaque raw fallback
  } finally {
    try {
      out.ctx.restore();
    } catch {
      // ignore
    }
  }
  return out;
}

function drawSourceFull(
  ctx: CanvasRenderingContext2D,
  source: CanvasImageSource,
  rctx: RenderContext,
  alpha = 1,
  composite: GlobalCompositeOperation = "source-over"
): void {
  ctx.save();
  try {
    ctx.globalAlpha = clamp01(alpha);
    ctx.globalCompositeOperation = composite;
    setFilter(ctx, "none");
    ctx.drawImage(source, 0, 0, rctx.frameWidth, rctx.frameHeight);
  } catch {
    // ignore partial canvas failures
  } finally {
    try {
      ctx.restore();
    } catch {
      // ignore
    }
  }
}

function canvasFromSource(source: CanvasImageSource): HTMLCanvasElement | null {
  const candidate = source as unknown as {
    getContext?: unknown;
    width?: unknown;
    height?: unknown;
  };
  if (
    candidate &&
    typeof candidate.getContext === "function" &&
    typeof candidate.width === "number" &&
    typeof candidate.height === "number"
  ) {
    return source as unknown as HTMLCanvasElement;
  }
  return null;
}

function tryPixelSubtract(
  target: CanvasRenderingContext2D,
  input1: CanvasImageSource,
  input2: CanvasImageSource
): boolean {
  const canvas1 = canvasFromSource(input1);
  const canvas2 = canvasFromSource(input2);
  const targetCanvas = canvasFromSource(target.canvas);
  if (!canvas1 || !canvas2 || !targetCanvas) return false;
  const ctx1 = get2dContext(canvas1);
  const ctx2 = get2dContext(canvas2);
  if (
    !ctx1 ||
    !ctx2 ||
    typeof ctx1.getImageData !== "function" ||
    typeof ctx2.getImageData !== "function" ||
    typeof target.putImageData !== "function"
  ) {
    return false;
  }
  const width = Math.min(canvas1.width, canvas2.width);
  const height = Math.min(canvas1.height, canvas2.height);
  if (width <= 0 || height <= 0) return false;
  if (targetCanvas.width !== width || targetCanvas.height !== height) {
    return false;
  }
  try {
    const dataA = ctx1.getImageData(0, 0, width, height);
    const dataB = ctx2.getImageData(0, 0, width, height);
    subtractRgbaPixels(dataA.data, dataB.data);
    target.putImageData(dataA, 0, 0);
    return true;
  } catch {
    return false;
  }
}

function tryPixelCrossfade(
  target: CanvasRenderingContext2D,
  input1: CanvasImageSource,
  input2: CanvasImageSource,
  mix: number
): boolean {
  const canvas1 = canvasFromSource(input1);
  const canvas2 = canvasFromSource(input2);
  const targetCanvas = canvasFromSource(target.canvas);
  if (!canvas1 || !canvas2 || !targetCanvas) return false;
  const ctx1 = get2dContext(canvas1);
  const ctx2 = get2dContext(canvas2);
  if (
    !ctx1 ||
    !ctx2 ||
    typeof ctx1.getImageData !== "function" ||
    typeof ctx2.getImageData !== "function" ||
    typeof target.putImageData !== "function"
  ) {
    return false;
  }
  const width = canvas1.width;
  const height = canvas1.height;
  if (
    width <= 0 ||
    height <= 0 ||
    canvas2.width !== width ||
    canvas2.height !== height ||
    targetCanvas.width !== width ||
    targetCanvas.height !== height
  ) {
    return false;
  }
  try {
    const dataA = ctx1.getImageData(0, 0, width, height);
    const dataB = ctx2.getImageData(0, 0, width, height);
    mixRgbaPixels(dataA.data, dataB.data, mix);
    target.putImageData(dataA, 0, 0);
    return true;
  } catch {
    return false;
  }
}

export interface CompositeBuffersOptions {
  width?: number;
  height?: number;
  power?: number;
}

/**
 * Buffer-level two-input composite helper used by effect strips.
 * Draws `input1` (base) then `input2` according to `op`.
 * - `add` -> `lighter`, `multiply` -> `multiply`
 * - `alpha_over` -> input2 over input1, `alpha_under` -> input1 over input2
 * - `color_mix` -> input2 mixed over input1 with factor `power ?? progress`
 * - `crossfade`/`gamma_cross` -> premultiplied per-pixel `lerp` with
 *   `computeCrossfadeMix(progress, power)` when `getImageData` is available
 *   (partial/fake contexts fall back to alpha overlays)
 * - `subtract` -> per-pixel `max(0, a - b)` via `getImageData` when possible,
 *   falling back to a Canvas2D `difference` composite.
 */
export function compositeBuffers(
  target: CanvasRenderingContext2D,
  input1: CanvasImageSource | null,
  input2: CanvasImageSource | null,
  op: EffectStripType,
  progress: number,
  options: CompositeBuffersOptions = {}
): void {
  if (!target || !input1) return;
  const targetCanvas = target.canvas as HTMLCanvasElement | undefined;
  const width = positiveNumber(
    options.width,
    positiveNumber(targetCanvas?.width, 1)
  );
  const height = positiveNumber(
    options.height,
    positiveNumber(targetCanvas?.height, 1)
  );
  const t = clamp01(finiteNumber(progress, 0));

  const draw = (
    source: CanvasImageSource,
    alpha: number,
    composite: GlobalCompositeOperation
  ) => {
    target.save();
    try {
      target.globalAlpha = clamp01(alpha);
      target.globalCompositeOperation = composite;
      setFilter(target, "none");
      target.drawImage(source, 0, 0, width, height);
    } catch {
      // ignore partial canvas failures
    } finally {
      try {
        target.restore();
      } catch {
        // ignore
      }
    }
  };

  switch (op) {
    case "add":
      draw(input1, 1, "source-over");
      if (input2) draw(input2, 1, "lighter");
      return;
    case "multiply":
      draw(input1, 1, "source-over");
      if (input2) draw(input2, 1, "multiply");
      return;
    case "alpha_over":
      draw(input1, 1, "source-over");
      if (input2) draw(input2, 1, "source-over");
      return;
    case "alpha_under":
      if (input2) draw(input2, 1, "source-over");
      draw(input1, 1, "source-over");
      return;
    case "color_mix": {
      const factor =
        typeof options.power === "number" && Number.isFinite(options.power)
          ? clamp01(options.power)
          : t;
      draw(input1, 1, "source-over");
      if (input2) draw(input2, factor, "source-over");
      return;
    }
    case "crossfade":
    case "gamma_cross": {
      const mix = computeCrossfadeMix(t, options.power);
      if (input2 && tryPixelCrossfade(target, input1, input2, mix)) {
        return;
      }
      // Partial contexts without pixel access fall back to alpha overlays.
      draw(input1, 1, "source-over");
      if (input2) draw(input2, mix, "source-over");
      return;
    }
    case "subtract": {
      if (!input2) {
        draw(input1, 1, "source-over");
        return;
      }
      if (!tryPixelSubtract(target, input1, input2)) {
        draw(input1, 1, "source-over");
        draw(input2, 1, "difference");
      }
      return;
    }
    default:
      draw(input1, 1, "source-over");
      if (input2) draw(input2, 1, "source-over");
  }
}

function renderEffectSurface(
  layer: EvaluatedLayer,
  prefix: string,
  depth: number,
  rctx: RenderContext
): BufferSurface | null {
  if (depth > MAX_EFFECT_DEPTH || !layer.effect) return null;
  const effect = layer.effect;
  const type = effect.type;
  if (typeof type !== "string" || !EFFECT_TYPE_SET.has(type)) return null;
  const effectType = type as EffectStripType;

  const required = isSingleInputEffect(effectType) ? 1 : 2;
  const input1 = layer.sources?.input1;
  const input2 = required === 2 ? layer.sources?.input2 : undefined;
  if (!input1 || (required === 2 && !input2)) {
    rctx.skippedEffects += 1;
    return null;
  }

  const a = renderLayerSurface(input1, `${prefix}:in1`, depth + 1, rctx);
  const b = input2
    ? renderLayerSurface(input2, `${prefix}:in2`, depth + 1, rctx)
    : null;
  if (!a || (required === 2 && !b)) {
    rctx.skippedEffects += 1;
    return null;
  }

  let raw: BufferSurface | null = null;
  const progress = clamp01(finiteNumber(effect.progress, 0));

  switch (effectType) {
    case "speed":
      raw = a;
      break;
    case "crossfade":
    case "gamma_cross":
    case "add":
    case "subtract":
    case "multiply":
    case "alpha_over":
    case "alpha_under":
    case "color_mix": {
      if (!b) break;
      const out = acquireBuffer(rctx, `${prefix}:out`);
      if (!out) break;
      compositeBuffers(out.ctx, a.canvas, b.canvas, effectType, progress, {
        width: rctx.frameWidth,
        height: rctx.frameHeight,
        power: effect.power,
      });
      raw = out;
      break;
    }
    case "wipe": {
      if (!b) break;
      const out = acquireBuffer(rctx, `${prefix}:out`);
      if (!out) break;
      drawSourceFull(out.ctx, a.canvas, rctx, 1, "source-over");
      const mask = resolveWipeMask({
        transition: effect.transition,
        angle: effect.angle,
        progress,
        width: rctx.frameWidth,
        height: rctx.frameHeight,
      });
      if (!mask.empty) {
        if (mask.full) {
          drawSourceFull(out.ctx, b.canvas, rctx, 1, "source-over");
        } else {
          out.ctx.save();
          try {
            traceWipeMask(out.ctx, mask);
            if (typeof out.ctx.clip === "function") out.ctx.clip();
            drawSourceFull(out.ctx, b.canvas, rctx, 1, "source-over");
          } catch {
            // ignore mask failures
          } finally {
            try {
              out.ctx.restore();
            } catch {
              // ignore
            }
          }
        }
      }
      raw = out;
      break;
    }
    case "glow": {
      const out = acquireBuffer(rctx, `${prefix}:out`);
      if (!out) break;
      const bright = acquireBuffer(rctx, `${prefix}:glow-bright`);
      let brightReady = false;
      if (bright) {
        const threshold = glowThreshold(effect.power);
        try {
          const width = a.canvas.width;
          const height = a.canvas.height;
          if (
            width > 0 &&
            height > 0 &&
            typeof a.ctx.getImageData === "function" &&
            typeof bright.ctx.putImageData === "function"
          ) {
            const data = a.ctx.getImageData(0, 0, width, height);
            brightPassPixels(data.data, threshold);
            bright.ctx.putImageData(data, 0, 0);
            brightReady = true;
          }
        } catch {
          brightReady = false;
        }
        if (!brightReady) {
          drawSourceFull(bright.ctx, a.canvas, rctx, 1, "source-over");
          brightReady = true;
        }
      }
      const blur =
        typeof effect.blur === "number" &&
        Number.isFinite(effect.blur) &&
        effect.blur >= 0
          ? effect.blur
          : 8;
      let glowSource: CanvasImageSource | null =
        brightReady && bright ? bright.canvas : null;
      if (glowSource && blur > 0.001) {
        const blurred = acquireBuffer(rctx, `${prefix}:glow-blur`);
        if (blurred && bright) {
          let blurredOk = false;
          blurred.ctx.save();
          try {
            setFilter(blurred.ctx, `blur(${formatDecimal(blur)}px)`);
            blurred.ctx.drawImage(
              bright.canvas,
              0,
              0,
              rctx.frameWidth,
              rctx.frameHeight
            );
            blurredOk = true;
          } catch {
            blurredOk = false;
          } finally {
            try {
              blurred.ctx.restore();
            } catch {
              // ignore
            }
          }
          if (blurredOk) glowSource = blurred.canvas;
        }
      }
      drawSourceFull(out.ctx, a.canvas, rctx, 1, "source-over");
      if (glowSource) {
        drawSourceFull(out.ctx, glowSource, rctx, 1, "lighter");
      }
      raw = out;
      break;
    }
    case "gaussian_blur": {
      const out = acquireBuffer(rctx, `${prefix}:out`);
      if (!out) break;
      drawSourceFull(out.ctx, a.canvas, rctx, 1, "source-over");
      const blur =
        typeof effect.blur === "number" &&
        Number.isFinite(effect.blur) &&
        effect.blur >= 0
          ? effect.blur
          : 8;
      if (blur > 0.001) {
        const blurred = acquireBuffer(rctx, `${prefix}:blur`);
        if (blurred) {
          let blurredOk = false;
          blurred.ctx.save();
          try {
            setFilter(blurred.ctx, `blur(${formatDecimal(blur)}px)`);
            blurred.ctx.drawImage(
              a.canvas,
              0,
              0,
              rctx.frameWidth,
              rctx.frameHeight
            );
            blurredOk = true;
          } catch {
            blurredOk = false;
          } finally {
            try {
              blurred.ctx.restore();
            } catch {
              // ignore
            }
          }
          if (blurredOk) {
            drawSourceFull(out.ctx, blurred.canvas, rctx, 1, "source-over");
          }
        }
      }
      raw = out;
      break;
    }
    default:
      raw = a;
  }

  if (!raw) return null;
  return applyAppearance(raw, layer, prefix, rctx);
}

function renderLayerSurface(
  layer: EvaluatedLayer,
  prefix: string,
  depth: number,
  rctx: RenderContext
): BufferSurface | null {
  if (depth > MAX_EFFECT_DEPTH) return null;
  if (layer.kind === "effect") {
    return renderEffectSurface(layer, prefix, depth, rctx);
  }
  if (layer.kind !== "visual") return null;
  const raw = acquireBuffer(rctx, `${prefix}:raw`);
  if (!raw) return null;
  const drew = drawVisualRaster(layer, raw, rctx);
  if (!drew) return null;
  return applyAppearance(raw, layer, prefix, rctx);
}

function compositeSurfaceOnto(
  accum: BufferSurface,
  surface: BufferSurface,
  blendMode: BlendMode,
  rctx: RenderContext
): void {
  accum.ctx.save();
  try {
    accum.ctx.globalAlpha = 1;
    accum.ctx.globalCompositeOperation = blendToComposite(blendMode);
    setFilter(accum.ctx, "none");
    accum.ctx.drawImage(
      surface.canvas,
      0,
      0,
      rctx.frameWidth,
      rctx.frameHeight
    );
  } catch {
    // ignore partial canvas failures
  } finally {
    try {
      accum.ctx.restore();
    } catch {
      // ignore
    }
  }
}

function applyAdjustmentToAccum(
  accum: BufferSurface,
  layer: EvaluatedLayer,
  rctx: RenderContext
): void {
  const filtered = acquireBuffer(rctx, `adjust:${layer.stripId}:filtered`);
  if (!filtered) return;
  filtered.ctx.save();
  try {
    setFilter(filtered.ctx, layerAppearanceFilter(layer));
    filtered.ctx.drawImage(
      accum.canvas,
      0,
      0,
      rctx.frameWidth,
      rctx.frameHeight
    );
  } catch {
    // ignore
  } finally {
    try {
      filtered.ctx.restore();
    } catch {
      // ignore
    }
  }

  const alpha = layerAppearanceAlpha(layer);
  const composite = blendToComposite(layer.blendMode);
  accum.ctx.save();
  try {
    if (composite === "source-over" && alpha >= 1) {
      // Replace the accumulated frame with the filtered copy.
      accum.ctx.globalCompositeOperation = "copy";
      accum.ctx.globalAlpha = 1;
    } else {
      accum.ctx.globalCompositeOperation = composite;
      accum.ctx.globalAlpha = alpha;
    }
    setFilter(accum.ctx, "none");
    accum.ctx.drawImage(
      filtered.canvas,
      0,
      0,
      rctx.frameWidth,
      rctx.frameHeight
    );
  } catch {
    // ignore
  } finally {
    try {
      accum.ctx.restore();
    } catch {
      // ignore
    }
  }
}

/**
 * Evaluate `manifest` at `time` and composite the resulting layers onto
 * `options.ctx` (bottom -> top). Reuses `options.pool` buffers across frames.
 * Never throws on malformed strip data; render/compile failures are reported
 * in `diagnostics`.
 */
export function renderCompositedFrame(
  options: RenderFrameOptions
): RenderFrameResult {
  const manifest = options.manifest;
  const width = Math.round(
    positiveNumber(
      options.width,
      positiveNumber(manifest?.width, 1920)
    )
  );
  const height = Math.round(
    positiveNumber(
      options.height,
      positiveNumber(manifest?.height, 1080)
    )
  );
  const frame =
    options.frame ?? evaluateFrame(manifest, finiteNumber(options.time, 0));
  const result: RenderFrameResult = {
    frame,
    diagnostics: [],
    skippedEffects: 0,
  };
  if (!options.ctx || width <= 0 || height <= 0) return result;

  const bufferWidth = Math.round(
    positiveNumber(options.bufferWidth, width)
  );
  const bufferHeight = Math.round(
    positiveNumber(options.bufferHeight, height)
  );
  const pool =
    options.pool ?? new CanvasBufferPool(options.canvasFactory);
  const clipById = new Map<string, Clip>();
  for (const clip of Array.isArray(manifest?.clips) ? manifest.clips : []) {
    if (clip && typeof clip.id === "string") clipById.set(clip.id, clip);
  }

  const rctx: RenderContext = {
    manifest,
    frameWidth: width,
    frameHeight: height,
    bufferWidth,
    bufferHeight,
    pool,
    motionSources: options.motionSources,
    getMediaElement: options.getMediaElement,
    clipById,
    diagnostics: [],
    skippedEffects: 0,
  };

  const accum = pool.getSurface(
    "compositor:accum",
    bufferWidth,
    bufferHeight,
    width,
    height
  );
  if (!accum) {
    result.diagnostics = rctx.diagnostics;
    result.skippedEffects = rctx.skippedEffects;
    return result;
  }

  const consumed = new Set<string>();
  for (const channel of frame.channels) {
    for (const layer of channel.layers) {
      collectConsumed(layer, consumed, rctx);
    }
  }

  for (const channel of frame.channels) {
    for (const layer of channel.layers) {
      if (consumed.has(layer.stripId)) continue;
      if (layer.kind === "adjustment") {
        applyAdjustmentToAccum(accum, layer, rctx);
        continue;
      }
      const surface = renderLayerSurface(
        layer,
        `strip:${layer.stripId}`,
        0,
        rctx
      );
      if (!surface) continue;
      compositeSurfaceOnto(accum, surface, layer.blendMode, rctx);
    }
  }

  // Color management is applied to the final composite, after all strips and
  // adjustments. Prefer exact pixel math on the accumulated buffer; partial or
  // fake Canvas2D contexts fall back to an equivalent CSS filter on the final
  // draw so rendering never throws.
  let finalFilter = "none";
  if (safeColorManagement(manifest?.colorManagement)) {
    const pixelApplied = tryApplyColorManagementToCanvas(
      accum.ctx,
      accum.canvas.width,
      accum.canvas.height,
      manifest?.colorManagement
    );
    if (!pixelApplied) {
      finalFilter = colorManagementFilterFor(manifest?.colorManagement);
    }
  }

  try {
    options.ctx.save();
    try {
      if (typeof options.ctx.setTransform === "function") {
        options.ctx.setTransform(1, 0, 0, 1, 0, 0);
      }
      options.ctx.globalAlpha = 1;
      options.ctx.globalCompositeOperation = "source-over";
      setFilter(options.ctx, finalFilter);
      const targetCanvas = options.ctx.canvas as
        | HTMLCanvasElement
        | undefined;
      const targetWidth =
        targetCanvas && targetCanvas.width > 0 ? targetCanvas.width : width;
      const targetHeight =
        targetCanvas && targetCanvas.height > 0 ? targetCanvas.height : height;
      options.ctx.clearRect(0, 0, targetWidth, targetHeight);
      options.ctx.drawImage(accum.canvas, 0, 0, targetWidth, targetHeight);
    } finally {
      try {
        options.ctx.restore();
      } catch {
        // ignore
      }
    }
  } catch {
    // Partial contexts may not support drawImage/clearRect.
  }

  result.diagnostics = rctx.diagnostics;
  result.skippedEffects = rctx.skippedEffects;
  return result;
}
