import "@testing-library/jest-dom/vitest";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { VideoStage } from "../VideoStage";
import { useEditorStore } from "../../../store/useEditorStore";
import {
  DEFAULT_CLIP_TRANSFORM,
  type Clip,
  type ProjectManifest,
  type Track,
} from "../../../types/project";

interface RecordedOp {
  type: string;
  [key: string]: unknown;
}

interface FakeCtx {
  canvas: HTMLCanvasElement;
  ops: RecordedOp[];
  [key: string]: unknown;
}

const contextByCanvas = new WeakMap<HTMLCanvasElement, FakeCtx>();
const trackedCanvases = new Set<HTMLCanvasElement>();

function createFakeContext(canvas: HTMLCanvasElement): FakeCtx {
  const ops: RecordedOp[] = [];
  const state: Record<string, unknown> = {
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
  const stack: Array<Record<string, unknown>> = [];
  let transform: unknown[] = [];
  const transformStack: unknown[][] = [];

  const ctx: Record<string, unknown> = {
    canvas,
    ops,
    save() {
      ops.push({ type: "save" });
      stack.push({ ...state });
      transformStack.push([...transform]);
    },
    restore() {
      ops.push({ type: "restore" });
      const previous = stack.pop();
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
    strokeRect() {
      ops.push({ type: "strokeRect", strokeStyle: state.strokeStyle });
    },
    stroke() {
      ops.push({ type: "stroke", strokeStyle: state.strokeStyle });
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
    arc() {
      ops.push({ type: "arc" });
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
        textAlign: state.textAlign,
        textBaseline: state.textBaseline,
        shadowColor: state.shadowColor,
        shadowBlur: state.shadowBlur,
      });
    },
    strokeText(text: string, x: number, y: number) {
      ops.push({ type: "strokeText", text, x, y, strokeStyle: state.strokeStyle });
    },
    measureText(text: string) {
      return { width: String(text).length * 10 };
    },
    setLineDash(segments: number[]) {
      ops.push({ type: "setLineDash", segments });
    },
  };

  for (const key of Object.keys(state)) {
    Object.defineProperty(ctx, key, {
      get: () => state[key],
      set: (value: unknown) => {
        state[key] = value;
      },
      configurable: true,
      enumerable: true,
    });
  }

  return ctx as unknown as FakeCtx;
}

function allOps(): RecordedOp[] {
  const ops: RecordedOp[] = [];
  for (const canvas of trackedCanvases) {
    const ctx = contextByCanvas.get(canvas);
    if (ctx) ops.push(...ctx.ops);
  }
  return ops;
}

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
    id: "stage-compositor-test",
    name: "Compositor Stage",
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

function loadManifest(manifest: ProjectManifest): void {
  useEditorStore.getState().loadProject(manifest);
}

let getContextSpy: { mockRestore: () => void };

beforeEach(() => {
  vi.clearAllMocks();
  useEditorStore.getState().reset();
  trackedCanvases.clear();
  getContextSpy = vi
    .spyOn(HTMLCanvasElement.prototype, "getContext")
    .mockImplementation(function (this: HTMLCanvasElement, type: string) {
      if (type !== "2d") return null as unknown as RenderingContext;
      trackedCanvases.add(this);
      let ctx = contextByCanvas.get(this);
      if (!ctx) {
        ctx = createFakeContext(this);
        contextByCanvas.set(this, ctx);
      }
      return ctx as unknown as RenderingContext;
    });
});

afterEach(() => {
  cleanup();
  getContextSpy.mockRestore();
});

describe("VideoStage compositor integration", () => {
  it("composites color and text strips onto the preview canvas", () => {
    loadManifest(
      makeManifest(
        [makeTrack("bg", 1), makeTrack("title", 2)],
        [
          makeClip({
            id: "bg-color",
            trackId: "bg",
            stripType: "color",
            color: "#ff0000",
          }),
          makeClip({
            id: "title-text",
            trackId: "title",
            stripType: "text",
            text: {
              text: "Hello Stage",
              size: 100,
              color: "#ffffff",
              align: "center",
              valign: "middle",
            },
          }),
        ]
      )
    );
    render(<VideoStage />);

    const canvas = screen.getByLabelText("Preview compositor canvas");
    expect(canvas).toBeInTheDocument();
    const ops = allOps();
    expect(
      ops.some((op) => op.type === "fillRect" && op.fillStyle === "#ff0000")
    ).toBe(true);
    expect(
      ops.some(
        (op) =>
          op.type === "fillText" &&
          op.text === "Hello Stage" &&
          op.fillStyle === "#ffffff"
      )
    ).toBe(true);
  });

  it("renders effect strips and blend modes without throwing", () => {
    loadManifest(
      makeManifest(
        [makeTrack("a", 1), makeTrack("b", 2), makeTrack("fx", 3)],
        [
          makeClip({
            id: "red",
            trackId: "a",
            stripType: "color",
            color: "#ff0000",
            blendMode: "screen",
          }),
          makeClip({
            id: "blue",
            trackId: "b",
            stripType: "color",
            color: "#0000ff",
            blendMode: "multiply",
          }),
          makeClip({
            id: "cross",
            trackId: "fx",
            stripType: "effect",
            effect: { type: "crossfade" },
          }),
        ]
      )
    );

    expect(() => render(<VideoStage />)).not.toThrow();
    expect(screen.getByLabelText("Preview compositor canvas")).toBeInTheDocument();
    const ops = allOps();
    expect(ops.some((op) => op.type === "drawImage")).toBe(true);
    // At progress 0 the crossfade draws input2 with alpha 0.
    expect(
      ops.some(
        (op) =>
          op.type === "drawImage" &&
          typeof op.alpha === "number" &&
          op.alpha < 1
      )
    ).toBe(true);
  });

  it("caps the canvas backing store for 4K projects", () => {
    loadManifest(
      makeManifest(
        [makeTrack("bg", 1)],
        [
          makeClip({
            id: "bg-color",
            trackId: "bg",
            stripType: "color",
            color: "#00ff00",
          }),
        ],
        { width: 3840, height: 2160 }
      )
    );
    render(<VideoStage />);
    const canvas = screen.getByLabelText(
      "Preview compositor canvas"
    ) as HTMLCanvasElement;
    expect(canvas.width).toBeLessThanOrEqual(1920);
    expect(canvas.height).toBeLessThanOrEqual(1080);
    expect(canvas.width).toBe(960);
    expect(canvas.height).toBe(540);
  });

  it("mounts hidden image elements for image strips", () => {
    loadManifest(
      makeManifest(
        [makeTrack("img-track", 1)],
        [
          makeClip({
            id: "img-1",
            trackId: "img-track",
            kind: "b_cut",
            stripType: "image",
            sourcePath: "/media/photo.png",
          }),
        ]
      )
    );
    render(<VideoStage />);
    const image = screen.getByTestId("image-layer-img-1");
    expect(image).toBeInTheDocument();
    expect(image).toHaveAttribute("src", "/media/photo.png");
    expect(image).toHaveAttribute("aria-hidden", "true");
  });

  it("repaints the canvas after a media source error", async () => {
    loadManifest(
      makeManifest(
        [makeTrack("vid", 1)],
        [
          makeClip({
            id: "vid-1",
            trackId: "vid",
            kind: "b_cut",
            stripType: "movie",
            sourcePath: "/media/broken.mp4",
          }),
        ]
      )
    );
    render(<VideoStage />);
    const canvas = screen.getByLabelText(
      "Preview compositor canvas"
    ) as HTMLCanvasElement;
    const ctx = contextByCanvas.get(canvas);
    expect(ctx).toBeTruthy();
    const opsBefore = ctx!.ops.length;
    fireEvent.error(screen.getByTestId("video-layer-vid-1"));
    await waitFor(() => {
      expect(screen.getByTestId("video-placeholder-vid-1")).toBeInTheDocument();
      expect(contextByCanvas.get(canvas)!.ops.length).toBeGreaterThan(opsBefore);
    });
  });

  it("respects hidden tracks and still renders visible strips", () => {
    loadManifest(
      makeManifest(
        [makeTrack("hidden", 1, { hidden: true }), makeTrack("visible", 2)],
        [
          makeClip({
            id: "hidden-color",
            trackId: "hidden",
            stripType: "color",
            color: "#123456",
          }),
          makeClip({
            id: "visible-color",
            trackId: "visible",
            stripType: "color",
            color: "#abcdef",
          }),
        ]
      )
    );
    render(<VideoStage />);
    const ops = allOps();
    expect(
      ops.some((op) => op.type === "fillRect" && op.fillStyle === "#abcdef")
    ).toBe(true);
    expect(
      ops.some((op) => op.type === "fillRect" && op.fillStyle === "#123456")
    ).toBe(false);
  });

  it("draws a Blender-style amber selection frame when showOverlays is true and hides it when false", () => {
    loadManifest(
      makeManifest(
        [makeTrack("bg", 1)],
        [
          makeClip({
            id: "selected-color",
            trackId: "bg",
            stripType: "color",
            color: "#334455",
            transform: { x: 40, y: -20, scale: 0.75, rotation: 15, opacity: 1 },
          }),
        ]
      )
    );
    useEditorStore.getState().selectClip("selected-color");

    const { rerender } = render(<VideoStage showOverlays />);
    const canvas = screen.getByLabelText(
      "Preview compositor canvas"
    ) as HTMLCanvasElement;
    expect(screen.getByTestId("video-stage-backdrop")).toBeInTheDocument();

    const ctx = contextByCanvas.get(canvas)!;
    expect(
      ctx.ops.some(
        (op) => op.type === "strokeRect" && op.strokeStyle === "#F59E0B"
      )
    ).toBe(true);
    expect(
      ctx.ops.some((op) => op.type === "stroke" && op.strokeStyle === "#F59E0B")
    ).toBe(true);

    // Turning overlays off suppresses the amber selection outline.
    ctx.ops.length = 0;
    rerender(<VideoStage showOverlays={false} />);
    expect(
      ctx.ops.some(
        (op) => op.type === "strokeRect" && op.strokeStyle === "#F59E0B"
      )
    ).toBe(false);
  });
});
