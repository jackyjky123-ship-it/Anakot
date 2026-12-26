import { describe, expect, it } from "vitest";
import {
  BLEND_TO_COMPOSITE,
  CanvasBufferPool,
  applyColorManagementPixels,
  blendToComposite,
  colorManagementFilterFor,
  brightPassPixels,
  compositeBuffers,
  computeCrossfadeMix,
  computeLayerGeometry,
  computePreviewBufferSize,
  glowThreshold,
  layoutText,
  lerp,
  mixRgbaPixels,
  resolveWipeMask,
  smoothingForFilter,
  subtractRgbaPixels,
  traceWipeMask,
  renderCompositedFrame,
  wrapTextLines,
} from "../compositor";
import {
  evaluateFrame,
  type EvaluatedFrame,
  type EvaluatedLayer,
} from "../sequencer";
import {
  BLEND_MODES,
  DEFAULT_CLIP_TRANSFORM,
  type Clip,
  type ProjectManifest,
  type Track,
} from "../../types/project";

/* ------------------------------------------------------------------------- */
/* Fake 2D context / canvas (jsdom has no real canvas)                        */
/* ------------------------------------------------------------------------- */

interface FakeOp {
  type: string;
  [key: string]: unknown;
}

interface FakeContext {
  canvas: FakeCanvas;
  ops: FakeOp[];
  [key: string]: unknown;
}

interface FakeCanvas {
  width: number;
  height: number;
  __ctx: FakeContext | null;
  getContext: (type: string) => FakeContext | null;
}

const CONTEXT_PROPS: Record<string, unknown> = {
  globalAlpha: 1,
  globalCompositeOperation: "source-over",
  filter: "none",
  imageSmoothingEnabled: true,
  imageSmoothingQuality: "low",
  shadowColor: "rgba(0, 0, 0, 0)",
  shadowBlur: 0,
  shadowOffsetX: 0,
  shadowOffsetY: 0,
  lineWidth: 1,
  lineJoin: "miter",
  lineCap: "butt",
  fillStyle: "#000000",
  strokeStyle: "#000000",
  font: "10px sans-serif",
  textAlign: "start",
  textBaseline: "alphabetic",
  lineDashOffset: 0,
};

function createFakeContext(canvas: FakeCanvas): FakeContext {
  const state: Record<string, unknown> = { ...CONTEXT_PROPS };
  let transform: unknown[] = [];
  const stateStack: Array<Record<string, unknown>> = [];
  const transformStack: unknown[][] = [];
  const ops: FakeOp[] = [];

  const ctx: FakeContext = {
    canvas,
    ops,
    save() {
      ops.push({ type: "save" });
      stateStack.push({ ...state });
      transformStack.push([...transform]);
    },
    restore() {
      ops.push({ type: "restore" });
      const previous = stateStack.pop();
      if (previous) Object.assign(state, previous);
      const previousTransform = transformStack.pop();
      if (previousTransform) transform = previousTransform;
    },
    translate(x: number, y: number) {
      transform.push(["translate", x, y]);
      ops.push({ type: "translate", x, y });
    },
    rotate(angle: number) {
      transform.push(["rotate", angle]);
      ops.push({ type: "rotate", angle });
    },
    scale(x: number, y: number) {
      transform.push(["scale", x, y]);
      ops.push({ type: "scale", x, y });
    },
    setTransform(a: number, b: number, c: number, d: number, e: number, f: number) {
      transform = [["setTransform", a, b, c, d, e, f]];
      ops.push({ type: "setTransform", a, b, c, d, e, f });
    },
    clearRect(x: number, y: number, width: number, height: number) {
      ops.push({ type: "clearRect", x, y, width, height });
    },
    drawImage(source: unknown, ...args: unknown[]) {
      ops.push({
        type: "drawImage",
        source,
        args,
        composite: state.globalCompositeOperation,
        alpha: state.globalAlpha,
        filter: state.filter,
        smoothing: state.imageSmoothingEnabled,
        quality: state.imageSmoothingQuality,
        transform: [...transform],
      });
    },
    fillRect(x: number, y: number, width: number, height: number) {
      ops.push({
        type: "fillRect",
        x,
        y,
        width,
        height,
        fillStyle: state.fillStyle,
        composite: state.globalCompositeOperation,
        alpha: state.globalAlpha,
        filter: state.filter,
        transform: [...transform],
      });
    },
    strokeRect(x: number, y: number, width: number, height: number) {
      ops.push({
        type: "strokeRect",
        x,
        y,
        width,
        height,
        strokeStyle: state.strokeStyle,
        lineWidth: state.lineWidth,
      });
    },
    beginPath() {
      ops.push({ type: "beginPath" });
    },
    closePath() {
      ops.push({ type: "closePath" });
    },
    rect(x: number, y: number, width: number, height: number) {
      ops.push({ type: "rect", x, y, width, height });
    },
    moveTo(x: number, y: number) {
      ops.push({ type: "moveTo", x, y });
    },
    lineTo(x: number, y: number) {
      ops.push({ type: "lineTo", x, y });
    },
    arc(
      x: number,
      y: number,
      radius: number,
      startAngle: number,
      endAngle: number,
      counterclockwise?: boolean
    ) {
      ops.push({
        type: "arc",
        x,
        y,
        radius,
        startAngle,
        endAngle,
        counterclockwise: Boolean(counterclockwise),
      });
    },
    clip() {
      ops.push({ type: "clip" });
    },
    fillText(text: string, x: number, y: number) {
      ops.push({
        type: "fillText",
        text,
        x,
        y,
        fillStyle: state.fillStyle,
        font: state.font,
        textAlign: state.textAlign,
        textBaseline: state.textBaseline,
        shadowColor: state.shadowColor,
        shadowBlur: state.shadowBlur,
        shadowOffsetX: state.shadowOffsetX,
        shadowOffsetY: state.shadowOffsetY,
        transform: [...transform],
      });
    },
    strokeText(text: string, x: number, y: number) {
      ops.push({
        type: "strokeText",
        text,
        x,
        y,
        strokeStyle: state.strokeStyle,
        lineWidth: state.lineWidth,
        lineJoin: state.lineJoin,
        transform: [...transform],
      });
    },
    measureText(text: string) {
      return { width: String(text).length * 10 };
    },
    setLineDash(segments: number[]) {
      ops.push({ type: "setLineDash", segments });
    },
  };

  for (const key of Object.keys(CONTEXT_PROPS)) {
    Object.defineProperty(ctx, key, {
      get: () => state[key],
      set: (value: unknown) => {
        state[key] = value;
      },
      configurable: true,
      enumerable: true,
    });
  }

  return ctx;
}

function createFakeCanvas(width = 320, height = 180): FakeCanvas {
  const canvas: FakeCanvas = {
    width,
    height,
    __ctx: null,
    getContext(type: string) {
      if (type !== "2d") return null;
      if (!canvas.__ctx) canvas.__ctx = createFakeContext(canvas);
      return canvas.__ctx;
    },
  };
  return canvas;
}

function asHtmlCanvas(canvas: FakeCanvas): HTMLCanvasElement {
  return canvas as unknown as HTMLCanvasElement;
}

function createPoolHarness() {
  const created: FakeCanvas[] = [];
  const factory = (width: number, height: number) => {
    const canvas = createFakeCanvas(Math.max(1, width), Math.max(1, height));
    created.push(canvas);
    return asHtmlCanvas(canvas);
  };
  return { created, factory, pool: new CanvasBufferPool(factory) };
}

function opsOf(canvas: FakeCanvas): FakeOp[] {
  return canvas.__ctx?.ops ?? [];
}

function allCanvasOps(canvases: FakeCanvas[]): Array<{ canvas: FakeCanvas; op: FakeOp }> {
  const entries: Array<{ canvas: FakeCanvas; op: FakeOp }> = [];
  for (const canvas of canvases) {
    for (const op of opsOf(canvas)) {
      entries.push({ canvas, op });
    }
  }
  return entries;
}

/* ------------------------------------------------------------------------- */
/* Manifest / clip builders                                                   */
/* ------------------------------------------------------------------------- */

function makeTrack(
  id: string,
  channel: number,
  overrides: Partial<Track> = {}
): Track {
  return {
    id,
    kind: "channel",
    name: id,
    muted: false,
    hidden: false,
    locked: false,
    order: channel - 1,
    channel,
    ...overrides,
  };
}

function makeClip(overrides: Partial<Clip> = {}): Clip {
  return {
    id: "clip-1",
    trackId: "track-1",
    kind: "channel",
    name: "Clip",
    timelineStart: 0,
    duration: 5,
    sourceIn: 0,
    transform: { ...DEFAULT_CLIP_TRANSFORM },
    volume: 1,
    ...overrides,
  };
}

function makeManifest(
  tracks: Track[],
  clips: Clip[],
  overrides: Partial<ProjectManifest> = {}
): ProjectManifest {
  return {
    version: "1.0.0",
    id: "compositor-test",
    name: "Compositor Test",
    rootDir: "/tmp/project",
    width: 1920,
    height: 1080,
    fps: 30,
    tracks,
    clips,
    templates: [],
    createdAt: "2026-12-14T00:00:00Z",
    updatedAt: "2026-12-14T00:00:00Z",
    ...overrides,
  };
}

function colorClip(
  id: string,
  trackId: string,
  color: string,
  overrides: Partial<Clip> = {}
): Clip {
  return makeClip({
    id,
    trackId,
    stripType: "color",
    color,
    ...overrides,
  });
}

function renderManifest(manifest: ProjectManifest, time = 0, width = 320, height = 180) {
  const target = createFakeCanvas(width, height);
  const ctx = target.getContext("2d");
  if (!ctx) throw new Error("fake context unavailable");
  const harness = createPoolHarness();
  const result = renderCompositedFrame({
    ctx: ctx as unknown as CanvasRenderingContext2D,
    manifest,
    time,
    width: manifest.width,
    height: manifest.height,
    bufferWidth: width,
    bufferHeight: height,
    pool: harness.pool,
  });
  return { result, target, created: harness.created, ctx };
}

/* ------------------------------------------------------------------------- */
/* Blend mapping                                                              */
/* ------------------------------------------------------------------------- */

describe("BLEND_TO_COMPOSITE", () => {
  it("covers every BlendMode with an explicit expected composite op", () => {
    const expected: Record<(typeof BLEND_MODES)[number], string> = {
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
    for (const mode of BLEND_MODES) {
      expect(expected[mode]).toBeTruthy();
      expect(BLEND_TO_COMPOSITE[mode]).toBe(expected[mode]);
      expect(blendToComposite(mode)).toBe(expected[mode]);
      expect(String(BLEND_TO_COMPOSITE[mode]).length).toBeGreaterThan(0);
    }
    expect(Object.keys(BLEND_TO_COMPOSITE).sort()).toEqual([...BLEND_MODES].sort());
  });

  it("falls back to source-over for unknown modes", () => {
    expect(blendToComposite("not-a-mode")).toBe("source-over");
    expect(blendToComposite(undefined)).toBe("source-over");
  });
});

/* ------------------------------------------------------------------------- */
/* Geometry / sampling                                                        */
/* ------------------------------------------------------------------------- */

describe("computeLayerGeometry", () => {
  it("fits a 100x50 source into 1920x1080 with contain/letterbox", () => {
    const geometry = computeLayerGeometry({
      frameWidth: 1920,
      frameHeight: 1080,
      sourceWidth: 100,
      sourceHeight: 50,
    });
    expect(geometry.sourceRect).toEqual({ x: 0, y: 0, width: 100, height: 50 });
    expect(geometry.fitRect).toEqual({ x: 0, y: 60, width: 1920, height: 960 });
    expect(geometry.destRect).toEqual({ x: 0, y: 60, width: 1920, height: 960 });
    expect(geometry.origin).toEqual({ x: 960, y: 540 });
    expect(geometry.rotation).toBe(0);
    expect(geometry.scale).toBe(1);
    expect(geometry.flipX).toBe(false);
    expect(geometry.flipY).toBe(false);
  });

  it("applies crop fractions before fitting and transforms", () => {
    const geometry = computeLayerGeometry({
      frameWidth: 1920,
      frameHeight: 1080,
      sourceWidth: 100,
      sourceHeight: 50,
      crop: { left: 0.1, right: 0.2, top: 0.1, bottom: 0.2 },
      transform: { x: 100, y: -50, scale: 2, rotation: 30 },
      flipX: true,
      flipY: true,
    });
    // Source crop: 10..80 x 5..40 (70 x 35 px).
    expect(geometry.sourceRect).toEqual({ x: 10, y: 5, width: 70, height: 35 });
    // Contain scale 19.2, letterbox top 60.
    expect(geometry.destRect.x).toBeCloseTo(192, 6);
    expect(geometry.destRect.y).toBeCloseTo(60 + 5 * 19.2, 6);
    expect(geometry.destRect.width).toBeCloseTo(70 * 19.2, 6);
    expect(geometry.destRect.height).toBeCloseTo(35 * 19.2, 6);
    // Centre-origin translate: (960 + 100, 540 - 50).
    expect(geometry.origin).toEqual({ x: 1060, y: 490 });
    expect(geometry.rotation).toBe(30);
    expect(geometry.scale).toBe(2);
    expect(geometry.flipX).toBe(true);
    expect(geometry.flipY).toBe(true);
  });

  it("supports cover and stretch fits and clamps invalid crop values", () => {
    const cover = computeLayerGeometry({
      frameWidth: 1920,
      frameHeight: 1080,
      sourceWidth: 100,
      sourceHeight: 50,
      fit: "cover",
    });
    expect(cover.fitRect.width).toBeCloseTo(2160, 6);
    expect(cover.fitRect.height).toBe(1080);
    expect(cover.fitRect.x).toBeCloseTo(-120, 6);
    expect(cover.fitRect.y).toBe(0);

    const stretch = computeLayerGeometry({
      frameWidth: 1920,
      frameHeight: 1080,
      sourceWidth: 100,
      sourceHeight: 50,
      fit: "stretch",
    });
    expect(stretch.fitRect).toEqual({ x: 0, y: 0, width: 1920, height: 1080 });

    const clamped = computeLayerGeometry({
      frameWidth: 1920,
      frameHeight: 1080,
      sourceWidth: 100,
      sourceHeight: 50,
      crop: { left: 0.8, right: 0.8, top: -4, bottom: 0.5 },
    });
    expect(clamped.sourceRect.width).toBe(0);
    expect(clamped.sourceRect.height).toBe(25);
  });

  it("maps filters to image smoothing settings", () => {
    expect(smoothingForFilter("nearest")).toEqual({
      enabled: false,
      quality: "low",
    });
    expect(smoothingForFilter("bilinear")).toEqual({
      enabled: true,
      quality: "low",
    });
    expect(smoothingForFilter("bicubic")).toEqual({
      enabled: true,
      quality: "high",
    });
    expect(smoothingForFilter(undefined)).toEqual({
      enabled: true,
      quality: "low",
    });
  });
});

/* ------------------------------------------------------------------------- */
/* Wipe masks / crossfade helpers                                             */
/* ------------------------------------------------------------------------- */

describe("resolveWipeMask", () => {
  it("selects single/double/iris/clock masks by transition", () => {
    const single = resolveWipeMask({ transition: "single", angle: 0, progress: 0.5 });
    expect(single.transition).toBe("single");
    expect(single.empty).toBe(false);
    expect(single.full).toBe(false);
    expect(single.polygon).toHaveLength(4);
    // Angle 0 (left -> right) at 50%: polygon covers the left half.
    const xValues = single.polygon!.map((point) => point.x);
    expect(Math.max(...xValues)).toBeCloseTo(960, 6);
    expect(Math.min(...xValues)).toBeLessThan(0);

    const double = resolveWipeMask({ transition: "double", angle: 0, progress: 0.5 });
    expect(double.transition).toBe("double");
    expect(double.polygon).toHaveLength(4);
    const doubleXs = double.polygon!.map((point) => point.x);
    expect(Math.min(...doubleXs)).toBeCloseTo(480, 6);
    expect(Math.max(...doubleXs)).toBeCloseTo(1440, 6);

    const iris = resolveWipeMask({ transition: "iris", progress: 0.5 });
    expect(iris.transition).toBe("iris");
    expect(iris.radius).toBeCloseTo(Math.hypot(960, 540) * 0.5, 6);

    const clock = resolveWipeMask({ transition: "clock", angle: 90, progress: 0.25 });
    expect(clock.transition).toBe("clock");
    expect(clock.startAngle).toBeCloseTo(-Math.PI / 2 + Math.PI / 2, 6);
    expect(clock.endAngle).toBeCloseTo(clock.startAngle! + Math.PI * 2 * 0.25, 6);
  });

  it("rotates the wipe direction with angle and handles endpoints", () => {
    // Angle 90° (top -> bottom): at 50% the polygon covers the top half.
    const down = resolveWipeMask({ transition: "single", angle: 90, progress: 0.5 });
    const ys = down.polygon!.map((point) => point.y);
    expect(Math.max(...ys)).toBeCloseTo(540, 6);

    const empty = resolveWipeMask({ transition: "single", progress: 0 });
    expect(empty.empty).toBe(true);
    expect(empty.polygon).toEqual([]);

    const full = resolveWipeMask({ transition: "double", progress: 1 });
    expect(full.full).toBe(true);
    expect(full.empty).toBe(false);

    // Unknown transition normalizes to single; negative angles wrap.
    const wrapped = resolveWipeMask({ transition: "bogus", angle: -90, progress: 0.5 });
    expect(wrapped.transition).toBe("single");
    expect(wrapped.angle).toBe(270);
  });

  it("traces masks into a clip path on a 2D context", () => {
    const canvas = createFakeCanvas(100, 100);
    const ctx = canvas.getContext("2d") as unknown as CanvasRenderingContext2D;
    traceWipeMask(ctx, resolveWipeMask({ transition: "iris", progress: 0.5 }));
    const ops = opsOf(canvas);
    expect(ops.some((op) => op.type === "beginPath")).toBe(true);
    expect(ops.some((op) => op.type === "arc")).toBe(true);
    expect(ops.some((op) => op.type === "closePath")).toBe(true);

    const rectCanvas = createFakeCanvas(100, 100);
    const rectCtx = rectCanvas.getContext("2d") as unknown as CanvasRenderingContext2D;
    traceWipeMask(rectCtx, resolveWipeMask({ transition: "single", progress: 1 }));
    expect(opsOf(rectCanvas).some((op) => op.type === "rect")).toBe(true);
  });
});

describe("crossfade mixing", () => {
  it("computes lerp endpoints and optional power", () => {
    expect(lerp(0, 100, 0.25)).toBe(25);
    expect(computeCrossfadeMix(0)).toBe(0);
    expect(computeCrossfadeMix(1)).toBe(1);
    expect(computeCrossfadeMix(0.5)).toBe(0.5);
    expect(computeCrossfadeMix(0.5, 2)).toBeCloseTo(0.25, 6);
    expect(computeCrossfadeMix(-3)).toBe(0);
    expect(computeCrossfadeMix(3)).toBe(1);
  });

  it("composites crossfade endpoints onto input1 and input2", () => {
    const target = createFakeCanvas(64, 64);
    const a = createFakeCanvas(64, 64);
    const b = createFakeCanvas(64, 64);
    const ctx = target.getContext("2d") as unknown as CanvasRenderingContext2D;

    compositeBuffers(ctx, asHtmlCanvas(a), asHtmlCanvas(b), "crossfade", 0);
    let draws = opsOf(target).filter((op) => op.type === "drawImage");
    expect(draws).toHaveLength(2);
    expect(draws[0].source).toBe(a);
    expect(draws[0].alpha).toBe(1);
    expect(draws[1].source).toBe(b);
    expect(draws[1].alpha).toBe(0);

    const target2 = createFakeCanvas(64, 64);
    const ctx2 = target2.getContext("2d") as unknown as CanvasRenderingContext2D;
    compositeBuffers(ctx2, asHtmlCanvas(a), asHtmlCanvas(b), "crossfade", 1);
    draws = opsOf(target2).filter((op) => op.type === "drawImage");
    expect(draws[0].source).toBe(a);
    expect(draws[1].source).toBe(b);
    expect(draws[1].alpha).toBe(1);

    const target3 = createFakeCanvas(64, 64);
    const ctx3 = target3.getContext("2d") as unknown as CanvasRenderingContext2D;
    compositeBuffers(ctx3, asHtmlCanvas(a), asHtmlCanvas(b), "gamma_cross", 0.5, {
      power: 2,
    });
    draws = opsOf(target3).filter((op) => op.type === "drawImage");
    expect(draws[1].alpha).toBeCloseTo(0.25, 6);
  });

  it("maps buffer-level composite operations", () => {
    const a = createFakeCanvas(32, 32);
    const b = createFakeCanvas(32, 32);

    const run = (op: Parameters<typeof compositeBuffers>[3], progress = 0.5) => {
      const target = createFakeCanvas(32, 32);
      const ctx = target.getContext("2d") as unknown as CanvasRenderingContext2D;
      compositeBuffers(ctx, asHtmlCanvas(a), asHtmlCanvas(b), op, progress);
      return opsOf(target).filter((entry) => entry.type === "drawImage");
    };

    const addOps = run("add");
    expect(addOps.map((entry) => entry.composite)).toEqual([
      "source-over",
      "lighter",
    ]);

    const multiplyOps = run("multiply");
    expect(multiplyOps.map((entry) => entry.composite)).toEqual([
      "source-over",
      "multiply",
    ]);

    const alphaOver = run("alpha_over");
    expect(alphaOver.map((entry) => entry.source)).toEqual([a, b]);
    expect(alphaOver.map((entry) => entry.composite)).toEqual([
      "source-over",
      "source-over",
    ]);

    const alphaUnder = run("alpha_under");
    expect(alphaUnder.map((entry) => entry.source)).toEqual([b, a]);
    expect(alphaUnder.map((entry) => entry.composite)).toEqual([
      "source-over",
      "source-over",
    ]);

    const colorMix = run("color_mix", 0.4);
    expect(colorMix[1].alpha).toBeCloseTo(0.4, 6);

    const subtractOps = run("subtract");
    expect(subtractOps[0].source).toBe(a);
    expect(subtractOps[0].composite).toBe("source-over");
    expect(subtractOps[1].source).toBe(b);
    expect(subtractOps[1].composite).toBe("difference");
  });

  it("subtracts RGBA pixels with clamping", () => {
    const a = new Uint8ClampedArray([200, 100, 50, 255, 10, 20, 30, 128]);
    const b = new Uint8ClampedArray([50, 150, 25, 255, 40, 5, 10, 255]);
    subtractRgbaPixels(a, b);
    expect(Array.from(a)).toEqual([150, 0, 25, 255, 0, 15, 20, 255]);
  });

  it("mixes RGBA pixels with premultiplied alpha and exact endpoints", () => {
    const opaqueRed = new Uint8ClampedArray([255, 0, 0, 255]);
    const transparent = new Uint8ClampedArray([0, 0, 0, 0]);
    const half = mixRgbaPixels(
      new Uint8ClampedArray(opaqueRed),
      transparent,
      0.5
    );
    // Fading alpha halves while keeping red straight (no dark fringe).
    expect(Array.from(half)).toEqual([255, 0, 0, 128]);

    const atStart = mixRgbaPixels(
      new Uint8ClampedArray(opaqueRed),
      new Uint8ClampedArray([0, 0, 255, 255]),
      0
    );
    expect(Array.from(atStart)).toEqual([255, 0, 0, 255]);

    const atEnd = mixRgbaPixels(
      new Uint8ClampedArray([255, 0, 0, 255]),
      new Uint8ClampedArray([0, 0, 0, 0]),
      1
    );
    expect(Array.from(atEnd)).toEqual([0, 0, 0, 0]);
  });

  it("uses pixel interpolation for crossfade on pixel-capable canvases", () => {
    interface PixelCanvas {
      canvas: HTMLCanvasElement;
      data: Uint8ClampedArray;
      draws: number;
      ctx: CanvasRenderingContext2D;
    }
    const makePixelCanvas = (
      width: number,
      height: number,
      pixels: number[]
    ): PixelCanvas => {
      const data = new Uint8ClampedArray(pixels);
      let draws = 0;
      const canvas = {
        width,
        height,
        getContext() {
          return ctx;
        },
      } as unknown as HTMLCanvasElement;
      const ctx = {
        canvas,
        globalAlpha: 1,
        globalCompositeOperation: "source-over",
        filter: "none",
        save() {},
        restore() {},
        drawImage() {
          draws += 1;
        },
        getImageData() {
          return {
            data: new Uint8ClampedArray(data),
            width,
            height,
          };
        },
        putImageData(image: { data: Uint8ClampedArray }) {
          data.set(image.data);
        },
      } as unknown as CanvasRenderingContext2D;
      return {
        canvas,
        get data() {
          return data;
        },
        get draws() {
          return draws;
        },
        ctx,
      };
    };

    const a = makePixelCanvas(1, 1, [255, 0, 0, 255]);
    const b = makePixelCanvas(1, 1, [0, 0, 0, 0]);
    const target = makePixelCanvas(1, 1, [0, 0, 255, 255]);
    compositeBuffers(target.ctx, a.canvas, b.canvas, "crossfade", 1);
    // Progress 1 must yield input2 exactly (transparent), not input2 over input1.
    expect(Array.from(target.data)).toEqual([0, 0, 0, 0]);
    expect(target.draws).toBe(0);
  });
});

/* ------------------------------------------------------------------------- */
/* Text layout                                                                */
/* ------------------------------------------------------------------------- */

describe("text layout", () => {
  const measure = (text: string, size: number) => text.length * size * 0.5;

  it("wraps words at wrapWidth and preserves explicit newlines", () => {
    expect(
      wrapTextLines("one two three four", 400, (value) => measure(value, 100))
    ).toEqual(["one two", "three", "four"]);
    expect(wrapTextLines("hello\nworld", 1000, (value) => measure(value, 10))).toEqual([
      "hello",
      "world",
    ]);
    expect(wrapTextLines("", 400, (value) => value.length * 10)).toEqual([""]);
  });

  it("aligns left/center/right and valign top/middle/bottom", () => {
    const base = {
      frameWidth: 1920,
      frameHeight: 1080,
      text: {
        text: "one two three four",
        size: 100,
        color: "#ffffff",
        align: "left" as const,
        valign: "middle" as const,
        wrapWidth: 400,
      },
      measure,
    };
    const middle = layoutText(base);
    expect(middle.lines.map((line) => line.text)).toEqual([
      "one two",
      "three",
      "four",
    ]);
    expect(middle.box).toEqual({ x: 760, y: 0, width: 400, height: 1080 });
    expect(middle.lines[0].x).toBe(760);
    const total = 3 * 100 * 1.2;
    expect(middle.lines[0].y).toBeCloseTo((1080 - total) / 2, 6);
    expect(middle.lines[1].y - middle.lines[0].y).toBeCloseTo(120, 6);

    const centered = layoutText({
      ...base,
      text: { ...base.text, align: "center" },
    });
    expect(centered.lines[0].x).toBe(960);

    const right = layoutText({
      ...base,
      text: { ...base.text, align: "right" },
    });
    expect(right.lines[0].x).toBe(1160);

    const top = layoutText({
      ...base,
      text: { ...base.text, valign: "top" },
    });
    expect(top.lines[0].y).toBe(0);

    const bottom = layoutText({
      ...base,
      text: { ...base.text, valign: "bottom" },
    });
    expect(bottom.lines[0].y).toBeCloseTo(1080 - total, 6);
  });
});

/* ------------------------------------------------------------------------- */
/* Glow helpers / preview buffer cap / pool                                   */
/* ------------------------------------------------------------------------- */

describe("glow and blur helpers", () => {
  it("derives the bright-pass threshold from power", () => {
    expect(glowThreshold(2)).toBeCloseTo(0.5, 6);
    expect(glowThreshold(4)).toBeCloseTo(0.75, 6);
    expect(glowThreshold(undefined)).toBe(0.5);
  });

  it("zeros pixels below the brightness threshold", () => {
    const data = new Uint8ClampedArray([
      255, 255, 255, 255, // bright (luma 1)
      20, 20, 20, 255, // dark (luma ~0.08)
    ]);
    brightPassPixels(data, 0.5);
    expect(Array.from(data.slice(0, 4))).toEqual([255, 255, 255, 255]);
    expect(Array.from(data.slice(4, 8))).toEqual([0, 0, 0, 0]);
  });
});

describe("computePreviewBufferSize", () => {
  it("caps buffers to displayed size times devicePixelRatio", () => {
    expect(computePreviewBufferSize(3840, 2160, 960, 540, 2)).toEqual({
      width: 1920,
      height: 1080,
    });
    expect(computePreviewBufferSize(1920, 1080, 400, 300, 1)).toEqual({
      width: 400,
      height: 225,
    });
    expect(computePreviewBufferSize(1920, 1080, 4000, 4000, 4)).toEqual({
      width: 1920,
      height: 1080,
    });
    expect(computePreviewBufferSize(1920, 1080)).toEqual({
      width: 960,
      height: 540,
    });
  });
});

describe("CanvasBufferPool", () => {
  it("reuses canvases per key and resizes only when dimensions change", () => {
    const { created, factory, pool } = createPoolHarness();
    expect(pool.size).toBe(0);

    const first = pool.getSurface("a", 100, 50, 1920, 1080);
    expect(first).not.toBeNull();
    expect(created).toHaveLength(1);
    expect(created[0].width).toBe(100);
    expect(created[0].height).toBe(50);

    const second = pool.getSurface("a", 100, 50, 1920, 1080);
    expect(created).toHaveLength(1);
    expect(second?.canvas).toBe(first?.canvas);
    expect(pool.size).toBe(1);

    const resized = pool.getSurface("a", 200, 100, 1920, 1080);
    expect(created).toHaveLength(1);
    expect(resized?.canvas).toBe(first?.canvas);
    expect(created[0].width).toBe(200);
    expect(created[0].height).toBe(100);

    const other = pool.getSurface("b", 10, 10, 10, 10);
    expect(created).toHaveLength(2);
    expect(other?.canvas).not.toBe(first?.canvas);
    expect(pool.size).toBe(2);

    // Context is scaled from buffer pixels to logical frame coordinates.
    const ops = opsOf(created[0]);
    const transforms = ops.filter((op) => op.type === "setTransform");
    expect(transforms[transforms.length - 1]).toMatchObject({
      a: 200 / 1920,
      d: 100 / 1080,
    });

    pool.clear();
    expect(pool.size).toBe(0);
    expect(factory(1, 1)).toBeTruthy();
  });
});

/* ------------------------------------------------------------------------- */
/* Full frame compositing                                                     */
/* ------------------------------------------------------------------------- */

describe("renderCompositedFrame", () => {
  it("draws channels bottom -> top in ascending channel order", () => {
    const manifest = makeManifest(
      [makeTrack("bottom", 1), makeTrack("top", 2)],
      [
        colorClip("bottom-red", "bottom", "#ff0000"),
        colorClip("top-blue", "top", "#0000ff"),
      ]
    );
    const { created } = renderManifest(manifest);
    const accumCtx = created[0].__ctx;
    expect(accumCtx).toBeTruthy();

    const redCanvas = created.find((canvas) =>
      opsOf(canvas).some(
        (op) => op.type === "fillRect" && op.fillStyle === "#ff0000"
      )
    );
    const blueCanvas = created.find((canvas) =>
      opsOf(canvas).some(
        (op) => op.type === "fillRect" && op.fillStyle === "#0000ff"
      )
    );
    expect(redCanvas).toBeTruthy();
    expect(blueCanvas).toBeTruthy();

    const accumDraws = (accumCtx?.ops ?? []).filter(
      (op) => op.type === "drawImage"
    );
    const redIndex = accumDraws.findIndex((op) => op.source === redCanvas);
    const blueIndex = accumDraws.findIndex((op) => op.source === blueCanvas);
    expect(redIndex).toBeGreaterThanOrEqual(0);
    expect(blueIndex).toBeGreaterThan(redIndex);
  });

  it("skips hidden tracks", () => {
    const manifest = makeManifest(
      [makeTrack("bottom", 1), makeTrack("top", 2, { hidden: true })],
      [
        colorClip("bottom-red", "bottom", "#ff0000"),
        colorClip("top-blue", "top", "#0000ff"),
      ]
    );
    const { created } = renderManifest(manifest);
    const fills = allCanvasOps(created).filter((entry) => entry.op.type === "fillRect");
    expect(fills.some((entry) => entry.op.fillStyle === "#ff0000")).toBe(true);
    expect(fills.some((entry) => entry.op.fillStyle === "#0000ff")).toBe(false);
  });

  it("applies adjustment modifiers, opacity and blend to the accumulated frame", () => {
    const manifest = makeManifest(
      [makeTrack("base", 1), makeTrack("adjust", 2)],
      [
        colorClip("white", "base", "#ffffff"),
        makeClip({
          id: "adj",
          trackId: "adjust",
          stripType: "adjustment",
          blendMode: "normal",
          transform: { ...DEFAULT_CLIP_TRANSFORM, opacity: 1 },
          modifiers: [
            {
              id: "m1",
              type: "brightness_contrast",
              enabled: true,
              brightness: 0.5,
              contrast: 0,
            },
          ],
        }),
      ]
    );
    const { created } = renderManifest(manifest);
    const accum = created[0];
    const filtered = created.find((canvas) =>
      opsOf(canvas).some(
        (op) =>
          op.type === "drawImage" &&
          typeof op.filter === "string" &&
          op.filter.includes("brightness(1.5)")
      )
    );
    expect(filtered).toBeTruthy();
    const accumOps = opsOf(accum);
    expect(
      accumOps.some(
        (op) =>
          op.type === "drawImage" &&
          op.source === filtered &&
          op.composite === "copy"
      )
    ).toBe(true);
  });

  it("applies opacity, canvasFilter and blend mode per visual layer", () => {
    const manifest = makeManifest(
      [makeTrack("base", 1)],
      [
        colorClip("red", "base", "#ff0000", {
          blendMode: "multiply",
          filter: "nearest",
          transform: { ...DEFAULT_CLIP_TRANSFORM, opacity: 0.5 },
          modifiers: [
            { id: "b1", type: "blur", enabled: true, blur: 4 },
          ],
        }),
      ]
    );
    const { created } = renderManifest(manifest);
    const appearance = created.find((canvas) =>
      opsOf(canvas).some(
        (op) =>
          op.type === "drawImage" &&
          op.alpha === 0.5 &&
          typeof op.filter === "string" &&
          op.filter.includes("blur(4px)")
      )
    );
    expect(appearance).toBeTruthy();
    const accumOps = opsOf(created[0]);
    expect(
      accumOps.some(
        (op) =>
          op.type === "drawImage" &&
          op.source === appearance &&
          op.composite === "multiply"
      )
    ).toBe(true);
  });

  it("crops color strips and respects transforms", () => {
    const manifest = makeManifest(
      [makeTrack("colors", 1)],
      [
        colorClip("red", "colors", "#ff0000", {
          crop: { left: 0.25, right: 0, top: 0, bottom: 0 },
          transform: { ...DEFAULT_CLIP_TRANSFORM, x: 10, y: -20, scale: 1.5, rotation: 45 },
        }),
      ]
    );
    const { created } = renderManifest(manifest);
    const redCanvas = created.find((canvas) =>
      opsOf(canvas).some((op) => op.type === "fillRect" && op.fillStyle === "#ff0000")
    );
    expect(redCanvas).toBeTruthy();
    const ops = opsOf(redCanvas!);
    const fill = ops.find(
      (op) => op.type === "fillRect" && op.fillStyle === "#ff0000"
    );
    // Crop left 25% of a 1920-wide full-frame color strip.
    expect(fill).toMatchObject({ x: 480, y: 0, width: 1440, height: 1080 });

    const transformOps = ops
      .filter((op) => ["translate", "rotate", "scale"].includes(op.type))
      .map((op) => op.type);
    expect(transformOps).toEqual([
      "translate",
      "rotate",
      "scale",
      "translate",
    ]);
    const firstTranslate = ops.find((op) => op.type === "translate");
    expect(firstTranslate).toMatchObject({ x: 960 + 10, y: 540 - 20 });
  });

  it("applies flip and crop geometry to text layers", () => {
    const manifest = makeManifest(
      [makeTrack("text", 1)],
      [
        makeClip({
          id: "text-flip",
          trackId: "text",
          stripType: "text",
          flipX: true,
          crop: { left: 0.25, right: 0, top: 0, bottom: 0 },
          text: {
            text: "HI",
            size: 100,
            color: "#ffffff",
            align: "left",
            valign: "top",
          },
        }),
      ]
    );
    const { created } = renderManifest(manifest);
    const ops = allCanvasOps(created);
    expect(
      ops.some(
        (entry) =>
          entry.op.type === "rect" &&
          entry.op.x === 480 &&
          entry.op.width === 1440
      )
    ).toBe(true);
    const fillText = ops.find((entry) => entry.op.type === "fillText");
    expect(fillText).toBeTruthy();
    expect(
      (fillText!.op.transform as unknown[][]).some(
        (entry) => entry[0] === "scale" && entry[1] === -1 && entry[2] === 1
      )
    ).toBe(true);
  });

  it("renders text strips with wrap, alignment, outline and shadow", () => {
    const manifest = makeManifest(
      [makeTrack("text", 1)],
      [
        makeClip({
          id: "text1",
          trackId: "text",
          stripType: "text",
          text: {
            text: "Hello world",
            size: 100,
            color: "#ff0000",
            align: "center",
            valign: "middle",
            wrapWidth: 600,
            outline: { width: 4, color: "#000000" },
            shadow: { dx: 2, dy: 3, blur: 5, color: "rgba(0,0,0,0.5)" },
          },
        }),
      ]
    );
    const { created } = renderManifest(manifest);
    const fillText = allCanvasOps(created).find(
      (entry) => entry.op.type === "fillText"
    );
    expect(fillText).toBeTruthy();
    expect(fillText!.op).toMatchObject({
      text: "Hello world",
      fillStyle: "#ff0000",
      textAlign: "center",
      textBaseline: "top",
      shadowColor: "rgba(0,0,0,0.5)",
      shadowBlur: 5,
      shadowOffsetX: 2,
      shadowOffsetY: 3,
    });
    // Wrap width 600 centered in a 1920 frame -> box starts 660, centre 960.
    expect(fillText!.op.x).toBeCloseTo(960, 6);

    const stroke = allCanvasOps(created).find(
      (entry) => entry.op.type === "strokeText"
    );
    expect(stroke).toBeTruthy();
    expect(stroke!.op).toMatchObject({
      text: "Hello world",
      strokeStyle: "#000000",
      lineWidth: 4,
    });
  });

  it("consumes effect inputs and renders single-input effects once", () => {
    const manifest = makeManifest(
      [makeTrack("input", 1), makeTrack("fx", 2)],
      [
        colorClip("red", "input", "#ff0000"),
        makeClip({
          id: "speed1",
          trackId: "fx",
          stripType: "effect",
          effect: { type: "speed", speed: 2 },
        }),
      ]
    );
    const frame = evaluateFrame(manifest, 0);
    expect(
      frame.channels.some((channel) =>
        channel.layers.some((layer) => layer.kind === "effect")
      )
    ).toBe(true);

    const { result, created } = renderManifest(manifest);
    expect(result.skippedEffects).toBe(0);
    const redFills = allCanvasOps(created).filter(
      (entry) => entry.op.type === "fillRect" && entry.op.fillStyle === "#ff0000"
    );
    // The source is consumed by the effect and not drawn a second time.
    expect(redFills).toHaveLength(1);
  });

  it("renders two-input crossfade, wipe, glow and blur effects without throwing", () => {
    const cases: Array<{
      type: "crossfade" | "wipe" | "glow" | "gaussian_blur";
      effect?: Record<string, unknown>;
      check: (created: FakeCanvas[]) => void;
    }> = [
      {
        type: "crossfade",
        effect: { type: "crossfade", power: 1 },
        check: (created) => {
          const ops = allCanvasOps(created).filter(
            (entry) => entry.op.type === "drawImage"
          );
          expect(
            ops.some(
              (entry) =>
                typeof entry.op.alpha === "number" && entry.op.alpha < 1
            )
          ).toBe(true);
        },
      },
      {
        type: "wipe",
        effect: { type: "wipe", transition: "iris", progress: 0.5 },
        check: (created) => {
          const ops = allCanvasOps(created);
          expect(ops.some((entry) => entry.op.type === "arc")).toBe(true);
          expect(ops.some((entry) => entry.op.type === "clip")).toBe(true);
        },
      },
      {
        type: "glow",
        effect: { type: "glow", power: 2, blur: 6 },
        check: (created) => {
          const ops = allCanvasOps(created);
          expect(
            ops.some(
              (entry) =>
                entry.op.type === "drawImage" &&
                typeof entry.op.filter === "string" &&
                entry.op.filter.includes("blur(6px)")
            )
          ).toBe(true);
          expect(
            ops.some(
              (entry) =>
                entry.op.type === "drawImage" &&
                entry.op.composite === "lighter"
            )
          ).toBe(true);
        },
      },
      {
        type: "gaussian_blur",
        effect: { type: "gaussian_blur", blur: 8 },
        check: (created) => {
          const ops = allCanvasOps(created);
          expect(
            ops.some(
              (entry) =>
                entry.op.type === "drawImage" &&
                typeof entry.op.filter === "string" &&
                entry.op.filter.includes("blur(8px)")
            )
          ).toBe(true);
        },
      },
    ];

    for (const testCase of cases) {
      const manifest = makeManifest(
        [makeTrack("a", 1), makeTrack("b", 2), makeTrack("fx", 3)],
        [
          colorClip("red", "a", "#ff0000"),
          colorClip("blue", "b", "#0000ff"),
          makeClip({
            id: `fx-${testCase.type}`,
            trackId: "fx",
            stripType: "effect",
            effect: {
              type: testCase.type,
              ...(testCase.effect ?? {}),
            } as Clip["effect"],
          }),
        ]
      );
      const { result, created } = renderManifest(manifest, 2.5);
      expect(result.skippedEffects).toBe(0);
      testCase.check(created);
    }
  });

  it("skips missing effect inputs gracefully and still draws inputs", () => {
    // crossfade requires two inputs, but only one strip is present.
    const manifest = makeManifest(
      [makeTrack("a", 1), makeTrack("fx", 2)],
      [
        colorClip("red", "a", "#ff0000"),
        makeClip({
          id: "cross",
          trackId: "fx",
          stripType: "effect",
          effect: { type: "crossfade" },
        }),
      ]
    );
    const frame = evaluateFrame(manifest, 0);
    // evaluateFrame omits the unsatisfied effect; the input remains.
    expect(
      frame.channels.some((channel) =>
        channel.layers.some((layer) => layer.stripId === "cross")
      )
    ).toBe(false);

    const rendered = renderManifest(manifest);
    expect(
      allCanvasOps(rendered.created).some(
        (entry) => entry.op.type === "fillRect" && entry.op.fillStyle === "#ff0000"
      )
    ).toBe(true);

    // Manually injected effect layer with missing sources: guard counter.
    const synthetic: EvaluatedFrame = {
      ...frame,
      channels: frame.channels.map((channel) =>
        channel.channel === 2
          ? {
              ...channel,
              layers: [
                ...channel.layers,
                {
                  stripId: "missing-fx",
                  trackId: "fx",
                  channel: 2,
                  kind: "effect",
                  stripType: "effect",
                  localTime: 0,
                  state: frame.channels[0].layers[0].state,
                  opacity: 1,
                  blendMode: "normal",
                  transform: { x: 0, y: 0, scale: 1, rotation: 0 },
                  crop: { left: 0, right: 0, top: 0, bottom: 0 },
                  flipX: false,
                  flipY: false,
                  filter: "bilinear",
                  colorMatrix: { saturation: 1, multiply: 1 },
                  canvasFilter: "none",
                  effect: { type: "crossfade", progress: 0.5 },
                  muted: false,
                } satisfies EvaluatedLayer,
              ],
            }
          : channel
      ),
    };
    const target = createFakeCanvas(160, 90);
    const ctx = target.getContext("2d") as unknown as CanvasRenderingContext2D;
    const harness = createPoolHarness();
    const result = renderCompositedFrame({
      ctx,
      manifest,
      time: 0,
      width: manifest.width,
      height: manifest.height,
      bufferWidth: 160,
      bufferHeight: 90,
      frame: synthetic,
      pool: harness.pool,
    });
    expect(result.skippedEffects).toBe(1);
    expect(
      allCanvasOps(harness.created).some(
        (entry) => entry.op.type === "fillRect" && entry.op.fillStyle === "#ff0000"
      )
    ).toBe(true);
  });

  it("keeps effect inputs drawn when an input media raster is unavailable", () => {
    const manifest = makeManifest(
      [makeTrack("color", 1), makeTrack("photo", 2), makeTrack("fx", 3)],
      [
        colorClip("red", "color", "#ff0000"),
        makeClip({
          id: "photo",
          trackId: "photo",
          stripType: "image",
          sourcePath: "/media/missing.png",
        }),
        makeClip({
          id: "cross",
          trackId: "fx",
          stripType: "effect",
          effect: { type: "crossfade" },
        }),
      ]
    );
    const target = createFakeCanvas(160, 90);
    const ctx = target.getContext("2d") as unknown as CanvasRenderingContext2D;
    const harness = createPoolHarness();
    const result = renderCompositedFrame({
      ctx,
      manifest,
      time: 0,
      width: manifest.width,
      height: manifest.height,
      bufferWidth: 160,
      bufferHeight: 90,
      pool: harness.pool,
      getMediaElement: () => null,
    });
    // The crossfade cannot render without the image, so it must not consume the
    // colour input into oblivion; the colour draws normally on its channel.
    expect(
      allCanvasOps(harness.created).some(
        (entry) => entry.op.type === "fillRect" && entry.op.fillStyle === "#ff0000"
      )
    ).toBe(true);
    expect(result.skippedEffects).toBeGreaterThanOrEqual(1);
  });

  it("reports motion diagnostics for missing motion sources", () => {
    const manifest = makeManifest(
      [makeTrack("motion", 1)],
      [
        makeClip({
          id: "m1",
          trackId: "motion",
          kind: "motion_gfx",
          stripType: "motion",
          motionModule: "motion/missing.ts",
          name: "Missing Motion",
        }),
      ]
    );
    const { result } = renderManifest(manifest);
    expect(result.diagnostics).toHaveLength(1);
    expect(result.diagnostics[0]).toMatchObject({
      clipId: "m1",
      ok: false,
      modulePath: "motion/missing.ts",
    });
    expect(result.diagnostics[0].error).toContain("No motion source");
  });

  it("reuses pooled buffers across frames with identical dimensions", () => {
    const manifest = makeManifest(
      [makeTrack("colors", 1)],
      [colorClip("red", "colors", "#ff0000")]
    );
    const target = createFakeCanvas(160, 90);
    const ctx = target.getContext("2d") as unknown as CanvasRenderingContext2D;
    const harness = createPoolHarness();
    renderCompositedFrame({
      ctx,
      manifest,
      time: 0,
      width: manifest.width,
      height: manifest.height,
      bufferWidth: 160,
      bufferHeight: 90,
      pool: harness.pool,
    });
    const createdAfterFirst = harness.created.length;
    expect(createdAfterFirst).toBeGreaterThan(0);

    renderCompositedFrame({
      ctx,
      manifest,
      time: 1,
      width: manifest.width,
      height: manifest.height,
      bufferWidth: 160,
      bufferHeight: 90,
      pool: harness.pool,
    });
    expect(harness.created.length).toBe(createdAfterFirst);
  });

  it("renders movie layers from a supplied media element with contain fit", () => {
    const manifest = makeManifest(
      [makeTrack("vid", 1)],
      [
        makeClip({
          id: "movie1",
          trackId: "vid",
          stripType: "movie",
          kind: "b_cut",
          sourcePath: "/media/clip.mp4",
          filter: "bicubic",
        }),
      ]
    );
    const media = createFakeCanvas(100, 50);
    Object.assign(media, { videoWidth: 100, videoHeight: 50 });
    const target = createFakeCanvas(320, 180);
    const ctx = target.getContext("2d") as unknown as CanvasRenderingContext2D;
    const harness = createPoolHarness();
    renderCompositedFrame({
      ctx,
      manifest,
      time: 0,
      width: manifest.width,
      height: manifest.height,
      bufferWidth: 320,
      bufferHeight: 180,
      pool: harness.pool,
      getMediaElement: () => asHtmlCanvas(media),
    });
    const draw = allCanvasOps(harness.created).find(
      (entry) =>
        entry.op.type === "drawImage" && entry.op.source === asHtmlCanvas(media)
    );
    expect(draw).toBeTruthy();
    // Contain fit: 100x50 -> 1920x960 at y=60 in frame coordinates.
    expect(draw!.op.args).toEqual([0, 0, 100, 50, 0, 60, 1920, 960]);
    expect(draw!.op.smoothing).toBe(true);
    expect(draw!.op.quality).toBe("high");
  });
});

describe("color management and extended strip rendering", () => {
  it("applyColorManagementPixels applies exposure, gamma, view transforms, and preserves alpha", () => {
    const identity = new Uint8ClampedArray([10, 20, 30, 128]);
    expect(
      Array.from(
        applyColorManagementPixels(identity, {
          viewTransform: "standard",
          exposure: 0,
          gamma: 1,
        })
      )
    ).toEqual([10, 20, 30, 128]);

    const exposed = new Uint8ClampedArray([100, 200, 50, 64]);
    applyColorManagementPixels(exposed, {
      viewTransform: "standard",
      exposure: 1,
      gamma: 1,
    });
    expect(Array.from(exposed)).toEqual([200, 255, 100, 64]);

    const gamma = new Uint8ClampedArray([64, 128, 255, 7]);
    applyColorManagementPixels(gamma, {
      viewTransform: "standard",
      exposure: 0,
      gamma: 2,
    });
    // out = (in/255)^(1/2) * 255
    expect(Array.from(gamma)).toEqual([128, 181, 255, 7]);

    for (const viewTransform of ["filmic", "agx"] as const) {
      const data = new Uint8ClampedArray([32, 32, 32, 200]);
      applyColorManagementPixels(data, {
        viewTransform,
        exposure: 0,
        gamma: 1,
      });
      expect(data[0]).toBeGreaterThan(32);
      expect(data[0]).toBeLessThan(255);
      expect(data[3]).toBe(200);
    }
  });

  it("colorManagementFilterFor mirrors identity and non-identity settings", () => {
    expect(
      colorManagementFilterFor({
        viewTransform: "standard",
        exposure: 0,
        gamma: 1,
      })
    ).toBe("none");
    expect(colorManagementFilterFor(undefined)).toBe("none");

    const exposed = colorManagementFilterFor({
      viewTransform: "agx",
      exposure: 1,
      gamma: 1,
    });
    expect(exposed).toContain("brightness(2)");
    expect(exposed).toContain("saturate(0.9)");

    const filmic = colorManagementFilterFor({
      viewTransform: "filmic",
      exposure: 0,
      gamma: 2,
    });
    expect(filmic).toContain("contrast(1.1)");
    expect(filmic).toContain("brightness(1.4142)");
  });

  it("centers color strips with custom colorWidth/colorHeight", () => {
    const manifest = makeManifest(
      [makeTrack("colors", 1)],
      [
        colorClip("red", "colors", "#ff0000", {
          colorWidth: 960,
          colorHeight: 540,
        }),
      ]
    );
    const { created } = renderManifest(manifest);
    const fill = allCanvasOps(created).find(
      (entry) => entry.op.type === "fillRect" && entry.op.fillStyle === "#ff0000"
    );
    expect(fill).toBeTruthy();
    expect(fill!.op).toMatchObject({
      x: 480,
      y: 270,
      width: 960,
      height: 540,
    });
  });

  it("applies multiply as RGB brightness and only scales alpha when multiplyAlpha is set", () => {
    const base = makeManifest(
      [makeTrack("colors", 1)],
      [
        colorClip("red", "colors", "#804020", {
          multiply: 0.5,
          transform: { ...DEFAULT_CLIP_TRANSFORM, opacity: 0.8 },
        }),
      ]
    );
    const plain = renderManifest(base);
    const plainAppearance = plain.created.find((canvas) =>
      opsOf(canvas).some(
        (op) =>
          op.type === "drawImage" &&
          typeof op.filter === "string" &&
          op.filter.includes("brightness(0.5)") &&
          Math.abs((op.alpha as number) - 0.8) < 1e-9
      )
    );
    expect(plainAppearance).toBeTruthy();

    const alphaBase = makeManifest(
      [makeTrack("colors", 1)],
      [
        colorClip("red", "colors", "#804020", {
          multiply: 0.5,
          multiplyAlpha: true,
          transform: { ...DEFAULT_CLIP_TRANSFORM, opacity: 0.8 },
        }),
      ]
    );
    const withAlpha = renderManifest(alphaBase);
    const alphaAppearance = withAlpha.created.find((canvas) =>
      opsOf(canvas).some(
        (op) =>
          op.type === "drawImage" &&
          typeof op.filter === "string" &&
          op.filter.includes("brightness(0.5)") &&
          Math.abs((op.alpha as number) - 0.4) < 1e-9
      )
    );
    expect(alphaAppearance).toBeTruthy();
  });

  it("applies color management to the final composited output", () => {
    const manifest = makeManifest(
      [makeTrack("base", 1)],
      [colorClip("red", "base", "#ff0000")],
      {
        colorManagement: {
          viewTransform: "standard",
          exposure: 1,
          gamma: 1,
        },
      }
    );
    const { target } = renderManifest(manifest);
    const finalDraw = opsOf(target)
      .filter((op) => op.type === "drawImage")
      .pop();
    expect(finalDraw).toBeTruthy();
    expect(finalDraw!.filter).toContain("brightness(2)");
  });
});
