import { memo, useEffect, useMemo, useRef, useState } from "react";
import type {
  CSSProperties,
  KeyboardEvent as ReactKeyboardEvent,
  MouseEvent as ReactMouseEvent,
  PointerEvent as ReactPointerEvent,
} from "react";
import {
  AudioLines,
  Copy,
  Diamond,
  Film,
  Image,
  Lock,
  Palette,
  Scissors,
  SlidersHorizontal,
  Sparkles,
  Trash2,
  Type,
  Unlock,
  Volume2,
  VolumeX,
  Wand2,
} from "lucide-react";
import {
  computeMagneticSnap,
  computeTrimSnap,
  pixelThresholdToSeconds,
} from "../../engine/magnet";
import { stripTypeOf } from "../../engine/sequencer";
import { trimClipEdge } from "../../engine/timelineOps";
import { getCurrentTime } from "../../lib/playbackClock";
import { useEditorStore } from "../../store/useEditorStore";
import type {
  BlendMode,
  Clip,
  StripEffect,
  StripType,
  ToolMode,
  TrackKind,
} from "../../types/project";
import { KeyframeLane, getKeyframedProperties } from "./KeyframeLane";
import { COLOR_TAG_META } from "./TimelineToolbar";

export const CLIP_HEIGHT = 38;
export const TRACK_LANE_PADDING = 3;
const SNAP_PIXEL_THRESHOLD = 8;

export const TRACK_COLOR_VAR: Record<TrackKind, string> = {
  motion_gfx: "var(--track-motion)",
  b_cut: "var(--track-bcut)",
  a_cut: "var(--track-acut)",
  voice: "var(--track-voice)",
  channel: "var(--text-secondary)",
};

export const TRACK_FILL_VAR: Record<TrackKind, string> = {
  motion_gfx: "var(--track-motion-fill)",
  b_cut: "var(--track-bcut-fill)",
  a_cut: "var(--track-acut-fill)",
  voice: "var(--track-voice-fill)",
  channel: "var(--bg-elevated)",
};

const STRIP_TYPE_ICONS: Record<StripType, typeof Film> = {
  motion: Sparkles,
  movie: Film,
  image: Image,
  sound: AudioLines,
  text: Type,
  color: Palette,
  adjustment: SlidersHorizontal,
  effect: Wand2,
  meta: Film,
};

const STRIP_TYPE_LABELS: Record<StripType, string> = {
  motion: "Motion",
  movie: "Movie",
  image: "Image",
  sound: "Sound",
  text: "Text",
  color: "Color",
  adjustment: "Adjustment",
  effect: "Effect",
  meta: "Meta",
};

const BLEND_MODE_LABELS: Record<BlendMode, string> = {
  normal: "Normal",
  alpha_over: "Alpha Over",
  add: "Add",
  multiply: "Multiply",
  screen: "Screen",
  overlay: "Overlay",
  darken: "Darken",
  lighten: "Lighten",
  soft_light: "Soft Light",
  hard_light: "Hard Light",
  difference: "Difference",
  exclusion: "Exclusion",
  color_dodge: "Color Dodge",
  color_burn: "Color Burn",
};

const FALLBACK_WAVEFORM = Array.from(
  { length: 48 },
  (_, index) => 0.2 + 0.6 * Math.abs(Math.sin(index * 0.45))
);

function formatClipDuration(duration: number): string {
  if (!Number.isFinite(duration) || duration <= 0) return "0s";
  return `${Number(duration.toFixed(2))}s`;
}

function fileLabel(path: string | undefined): string | undefined {
  if (!path) return undefined;
  const parts = path.split(/[\\/]/);
  return parts[parts.length - 1] || undefined;
}

export function formatEffectLabel(effect: StripEffect | undefined): string {
  if (!effect) return "Effect";
  switch (effect.type) {
    case "crossfade":
      return "Crossfade";
    case "gamma_cross":
      return "Gamma Cross";
    case "wipe":
      return "Wipe";
    case "add":
      return "Add";
    case "subtract":
      return "Subtract";
    case "multiply":
      return "Multiply";
    case "alpha_over":
      return "Alpha Over";
    case "alpha_under":
      return "Alpha Under";
    case "color_mix":
      return "Color Mix";
    case "glow":
      return "Glow";
    case "gaussian_blur":
      return "Blur";
    case "speed": {
      const speed =
        typeof effect.speed === "number" && Number.isFinite(effect.speed)
          ? effect.speed
          : 1;
      return `Speed ×${Number(speed.toFixed(2))}`;
    }
    default:
      return "Effect";
  }
}

function formatEffectInputs(
  effect: StripEffect | undefined,
  allClips: readonly Clip[]
): string | null {
  if (!effect) return null;
  const byId = new Map(allClips.map((candidate) => [candidate.id, candidate]));
  const in1 = effect.input1
    ? (byId.get(effect.input1)?.name ?? effect.input1)
    : null;
  const in2 = effect.input2
    ? (byId.get(effect.input2)?.name ?? effect.input2)
    : null;
  if (in1 && in2) return `${in1} → ${in2}`;
  if (in1) return `← ${in1}`;
  return null;
}

function resolveStripAppearance(
  clip: Clip,
  stripType: StripType
): {
  backgroundColor: string;
  backgroundImage?: string;
  iconColor: string;
  borderBase: string;
} {
  if (stripType === "color") {
    const fill = clip.color || "var(--bg-elevated)";
    return {
      backgroundColor: fill,
      iconColor: "var(--text-primary)",
      borderBase: "var(--border-strong)",
    };
  }
  if (stripType === "adjustment") {
    return {
      backgroundColor: "var(--bg-surface)",
      backgroundImage:
        "repeating-linear-gradient(-45deg, transparent, transparent 6px, color-mix(in srgb, var(--text-secondary) 14%, transparent) 6px, color-mix(in srgb, var(--text-secondary) 14%, transparent) 12px)",
      iconColor: "var(--text-primary)",
      borderBase: "var(--border-strong)",
    };
  }
  if (stripType === "effect") {
    return {
      backgroundColor:
        "color-mix(in srgb, var(--track-motion) 36%, var(--bg-surface))",
      iconColor: "var(--track-motion)",
      borderBase: "var(--track-motion)",
    };
  }
  if (stripType === "text") {
    return {
      backgroundColor:
        clip.kind === "channel"
          ? "var(--track-overlay-fill)"
          : TRACK_FILL_VAR[clip.kind],
      iconColor:
        clip.kind === "channel"
          ? "var(--track-overlay)"
          : TRACK_COLOR_VAR[clip.kind],
      borderBase:
        clip.kind === "channel"
          ? "var(--track-overlay)"
          : TRACK_COLOR_VAR[clip.kind],
    };
  }
  if (clip.kind === "channel") {
    if (stripType === "sound") {
      return {
        backgroundColor: "var(--track-voice-fill)",
        iconColor: "var(--track-voice)",
        borderBase: "var(--track-voice)",
      };
    }
    if (stripType === "image") {
      return {
        backgroundColor: "var(--track-overlay-fill)",
        iconColor: "var(--track-overlay)",
        borderBase: "var(--track-overlay)",
      };
    }
    if (stripType === "movie") {
      return {
        backgroundColor: "var(--track-acut-fill)",
        iconColor: "var(--track-acut)",
        borderBase: "var(--track-acut)",
      };
    }
    if (stripType === "motion") {
      return {
        backgroundColor: "var(--track-motion-fill)",
        iconColor: "var(--track-motion)",
        borderBase: "var(--track-motion)",
      };
    }
  }
  const color = TRACK_COLOR_VAR[clip.kind] ?? "var(--track-acut)";
  const fill = TRACK_FILL_VAR[clip.kind] ?? "var(--track-acut-fill)";
  return {
    backgroundColor: fill,
    iconColor: color,
    borderBase: color,
  };
}

/**
 * Single-path memoized SVG waveform renderer. Replaces 48–200 individual
 * `<rect>` DOM nodes with one crisp `<path>` for silky 60fps timeline perf.
 */
const WaveformPath = memo(function WaveformPath({
  clipId,
  peaks,
  half = false,
}: {
  clipId: string;
  peaks: number[] | undefined;
  half?: boolean;
}) {
  const data = peaks && peaks.length > 0 ? peaks : FALLBACK_WAVEFORM;
  const count = data.length;
  const viewHeight = 20;

  const pathD = useMemo(() => {
    const segments: string[] = new Array(count);
    for (let index = 0; index < count; index += 1) {
      const raw = data[index];
      const value = Number.isFinite(raw) ? Math.abs(raw) : 0.08;
      const normalized = Math.min(1, Math.max(0.08, value));
      const barHeight = Math.max(1.4, normalized * viewHeight);
      const yTop = Number(((viewHeight - barHeight) / 2).toFixed(2));
      const yBottom = Number((yTop + barHeight).toFixed(2));
      const x = Number((index + 0.5).toFixed(2));
      segments[index] = `M${x} ${yTop}V${yBottom}`;
    }
    return segments.join(" ");
  }, [data, count]);

  return (
    <svg
      data-testid={`waveform-${clipId}`}
      data-peaks-count={count}
      aria-hidden="true"
      viewBox={`0 0 ${count} ${viewHeight}`}
      preserveAspectRatio="none"
      className={`pointer-events-none absolute bottom-0 left-0 right-0 w-full ${
        half ? "h-3" : "h-6"
      }`}
      style={{
        color: "var(--track-voice)",
        opacity: half ? 0.42 : 0.62,
      }}
    >
      <path
        d={pathD}
        fill="none"
        stroke="currentColor"
        strokeWidth={0.72}
        strokeLinecap="round"
        vectorEffect="non-scaling-stroke"
      />
    </svg>
  );
});

export interface ChannelHitResult {
  channel: number;
  locked: boolean;
}

export interface ClipDragVisual {
  kind: "dragged" | "displaced" | "trimmed" | "overwritten";
  dxPx: number;
  dyPx: number;
  previewStart: number;
  previewDuration: number;
  isAnchor?: boolean;
  blockedByLock?: boolean;
}

export interface StartClipDragParams {
  clip: Clip;
  channelNumber: number;
  clientX: number;
  clientY: number;
  mode: "pointer" | "mouse";
  pointerId?: number;
  pointerTarget?: HTMLElement | null;
  collapseSelectionOnClick: boolean;
}

export interface ClipBlockProps {
  clip: Clip;
  zoom: number;
  fps?: number;
  allClips: Clip[];
  selected: boolean;
  toolMode: ToolMode;
  magnetEnabled: boolean;
  /** Optional fallback time for standalone tests; TimelinePanel leaves this undefined. */
  currentTime?: number;
  channelNumber?: number;
  locked?: boolean;
  hidden?: boolean;
  trackMuted?: boolean;
  dragVisual?: ClipDragVisual | null;
  keyframeLaneExpanded: boolean;
  onToggleKeyframeLane: (clipId: string) => void;
  onSnapGuideChange?: (guideTime: number | null) => void;
  resolveChannelAtClientY?: (clientY: number) => ChannelHitResult | null;
  onDragChannelHover?: (channel: number | null) => void;
  onStartClipDrag?: (params: StartClipDragParams) => void;
}

export const ClipBlock = memo(function ClipBlock({
  clip,
  zoom,
  fps = 30,
  allClips,
  selected,
  toolMode,
  magnetEnabled,
  currentTime,
  channelNumber = 1,
  locked = false,
  hidden = false,
  trackMuted = false,
  dragVisual = null,
  keyframeLaneExpanded,
  onToggleKeyframeLane,
  onSnapGuideChange,
  resolveChannelAtClientY,
  onDragChannelHover,
  onStartClipDrag,
}: ClipBlockProps) {
  const selectClip = useEditorStore((s) => s.selectClip);
  const toggleClipSelection = useEditorStore((s) => s.toggleClipSelection);
  const moveClip = useEditorStore((s) => s.moveClip);
  const moveClipToChannel = useEditorStore((s) => s.moveClipToChannel);
  const moveClipAndChannel = useEditorStore((s) => s.moveClipAndChannel);
  const trimClip = useEditorStore((s) => s.trimClip);
  const splitClip = useEditorStore((s) => s.splitClip);
  const splitAtPlayhead = useEditorStore((s) => s.splitAtPlayhead);
  const duplicateSelected = useEditorStore((s) => s.duplicateSelected);
  const deleteSelected = useEditorStore((s) => s.deleteSelected);
  const rippleDeleteSelected = useEditorStore((s) => s.rippleDeleteSelected);
  const setClipLocked = useEditorStore((s) => s.setClipLocked);
  const updateClip = useEditorStore((s) => s.updateClip);
  const showWaveforms = useEditorStore((s) => s.sequencerOverlays.showWaveforms);
  const halfWaveforms = useEditorStore((s) => s.sequencerOverlays.halfWaveforms);

  const [fallbackPreviewStart, setFallbackPreviewStart] = useState<
    number | null
  >(null);
  const [previewTrim, setPreviewTrim] = useState<{
    start: number;
    duration: number;
    edge: "start" | "end";
  } | null>(null);
  const [isRenaming, setIsRenaming] = useState(false);
  const [renameDraft, setRenameDraft] = useState(clip.name);
  const [contextMenu, setContextMenu] = useState<{
    x: number;
    y: number;
  } | null>(null);

  const renameInputRef = useRef<HTMLInputElement | null>(null);
  const didDragRef = useRef(false);
  const pointerDownHandledRef = useRef(false);
  const downHandledRef = useRef(false);
  const trimPointerHandledRef = useRef(false);
  const activeGestureCleanupRef = useRef<(() => void) | null>(null);

  useEffect(() => {
    return () => {
      activeGestureCleanupRef.current?.();
      activeGestureCleanupRef.current = null;
    };
  }, []);

  useEffect(() => {
    if (!contextMenu) return;
    const close = () => setContextMenu(null);
    const onKey = (ev: KeyboardEvent) => {
      if (ev.key === "Escape") setContextMenu(null);
    };
    window.addEventListener("mousedown", close);
    window.addEventListener("keydown", onKey);
    return () => {
      window.removeEventListener("mousedown", close);
      window.removeEventListener("keydown", onKey);
    };
  }, [contextMenu]);

  useEffect(() => {
    if (!isRenaming) return;
    const input = renameInputRef.current;
    if (input) {
      input.focus();
      input.select();
    }
  }, [isRenaming]);

  const safeZoom = Number.isFinite(zoom) && zoom > 0 ? zoom : 60;
  const safeFps = Number.isFinite(fps) && fps > 0 ? fps : 30;
  const stripType = stripTypeOf(clip);
  const isVisualClip =
    stripType === "movie" || stripType === "motion" || stripType === "image";
  const showWaveform =
    (stripType === "sound" || clip.kind === "voice") &&
    clip.showWaveform !== false &&
    showWaveforms !== "off";
  const showMovieAudioStrip = stripType === "movie" && !showWaveform;
  const appearance = resolveStripAppearance(clip, stripType);
  const StripIcon = STRIP_TYPE_ICONS[stripType] ?? Film;
  const keyframedProperties = getKeyframedProperties(clip);
  const hasKeyframes = keyframedProperties.length > 0;
  const isLocked = locked || Boolean(clip.locked);
  const effectivelyMuted = Boolean(clip.muted) || trackMuted;
  const propsCount = clip.props ? Object.keys(clip.props).length : 0;
  const sourceLabel = fileLabel(clip.sourcePath);

  const effectLabel =
    stripType === "effect" ? formatEffectLabel(clip.effect) : null;
  const effectInputsChip =
    stripType === "effect" ? formatEffectInputs(clip.effect, allClips) : null;

  const blendBadgeText =
    clip.blendMode && clip.blendMode !== "normal"
      ? clip.transform.opacity < 0.999
        ? `× ${BLEND_MODE_LABELS[clip.blendMode]} · ${Math.round(
            clip.transform.opacity * 100
          )}%`
        : `× ${BLEND_MODE_LABELS[clip.blendMode]}`
      : null;

  const accentBarColor =
    clip.colorTag && clip.colorTag !== "none"
      ? COLOR_TAG_META[clip.colorTag].colorVar
      : appearance.iconColor;

  const isDraggingVisual = dragVisual?.kind === "dragged";
  const isDisplacedVisual = dragVisual?.kind === "displaced";
  const isTrimmedVisual = dragVisual?.kind === "trimmed";
  const isOverwrittenVisual = dragVisual?.kind === "overwritten";

  const baseStart = previewTrim
    ? previewTrim.start
    : isTrimmedVisual && dragVisual
      ? dragVisual.previewStart
      : fallbackPreviewStart ?? clip.timelineStart;
  const effectiveDuration = previewTrim
    ? previewTrim.duration
    : isTrimmedVisual && dragVisual
      ? dragVisual.previewDuration
      : clip.duration;
  const displayStart =
    dragVisual && (isDraggingVisual || isDisplacedVisual)
      ? dragVisual.previewStart
      : baseStart;

  const leftPx = baseStart * safeZoom;
  const widthPx = Math.max(2, effectiveDuration * safeZoom);
  const startFrame = Math.max(0, Math.round(displayStart * safeFps));
  const durationFrames = Math.max(1, Math.round(effectiveDuration * safeFps));
  const endFrame = startFrame + durationFrames;

  const commitRename = () => {
    const trimmed = renameDraft.trim();
    if (trimmed.length > 0 && trimmed !== clip.name) {
      updateClip(clip.id, { name: trimmed });
    }
    setIsRenaming(false);
  };

  const cancelRename = () => {
    setRenameDraft(clip.name);
    setIsRenaming(false);
  };

  const handleRenameKeyDown = (event: ReactKeyboardEvent<HTMLInputElement>) => {
    event.stopPropagation();
    if (event.key === "Enter") {
      event.preventDefault();
      commitRename();
    } else if (event.key === "Escape") {
      event.preventDefault();
      cancelRename();
    }
  };

  const startStandaloneDrag = (startX: number, startY: number) => {
    activeGestureCleanupRef.current?.();
    const baseClip = clip;
    const storeState = useEditorStore.getState();
    const markers = storeState.manifest?.markers;
    const snapSettings = storeState.snapSettings;
    const playheadTime =
      typeof currentTime === "number" && Number.isFinite(currentTime)
        ? currentTime
        : getCurrentTime();

    let moved = false;
    let cancelled = false;
    let finalStart = baseClip.timelineStart;
    let lastGuide: number | null = null;
    let hoveredChannel: number | null = null;

    const cleanup = () => {
      activeGestureCleanupRef.current = null;
      window.removeEventListener("mousemove", handleMove);
      window.removeEventListener("mouseup", handleUp);
      window.removeEventListener("keydown", handleKeyDown, true);
      window.removeEventListener("blur", handleAbort);
      setFallbackPreviewStart(null);
      if (lastGuide !== null) onSnapGuideChange?.(null);
      if (hoveredChannel !== null) onDragChannelHover?.(null);
    };

    const handleAbort = () => {
      cancelled = true;
      cleanup();
    };

    const handleKeyDown = (ev: KeyboardEvent) => {
      if (ev.key === "Escape") {
        ev.preventDefault();
        ev.stopPropagation();
        handleAbort();
      }
    };

    const handleMove = (ev: MouseEvent) => {
      if (cancelled) return;
      const dx = ev.clientX - startX;
      const dy = ev.clientY - startY;
      if (!moved && Math.abs(dx) < 2 && Math.abs(dy) < 2) return;
      moved = true;
      didDragRef.current = true;

      const deltaSeconds = dx / safeZoom;
      let nextStart = baseClip.timelineStart + deltaSeconds;
      let guide: number | null = null;

      if (magnetEnabled && Math.abs(dx) >= 1) {
        const snap = computeMagneticSnap({
          clipId: baseClip.id,
          trackId: baseClip.trackId,
          originalStart: baseClip.timelineStart,
          delta: deltaSeconds,
          duration: baseClip.duration,
          clips: allClips,
          playheadTime,
          threshold: pixelThresholdToSeconds(SNAP_PIXEL_THRESHOLD, safeZoom),
          snapToZero: true,
          markers,
          snapToMarkers: snapSettings.snapToMarkers,
          snapToCurrentFrame: snapSettings.snapToCurrentFrame,
          ignoreMuted: snapSettings.ignoreMuted,
        });
        nextStart = snap.start;
        guide = snap.snapped ? snap.guideTime : null;
      }

      nextStart = Number.isFinite(nextStart)
        ? Math.max(0, nextStart)
        : baseClip.timelineStart;

      finalStart = nextStart;
      setFallbackPreviewStart(nextStart);
      if (guide !== lastGuide) {
        lastGuide = guide;
        onSnapGuideChange?.(guide);
      }

      if (resolveChannelAtClientY) {
        const hit = resolveChannelAtClientY(ev.clientY);
        const nextHover =
          hit && !hit.locked && hit.channel !== channelNumber
            ? hit.channel
            : null;
        if (nextHover !== hoveredChannel) {
          hoveredChannel = nextHover;
          onDragChannelHover?.(nextHover);
        }
      }
    };

    const handleUp = () => {
      cleanup();
      if (cancelled) return;
      const horizontalChanged =
        moved && Math.abs(finalStart - baseClip.timelineStart) > 1e-6;
      const channelChanged =
        moved && hoveredChannel !== null && hoveredChannel !== channelNumber;
      if (horizontalChanged && channelChanged) {
        moveClipAndChannel(baseClip.id, finalStart, hoveredChannel!, {
          applyOverlap: true,
        });
      } else if (horizontalChanged) {
        moveClip(baseClip.id, finalStart, { applyOverlap: true });
      } else if (channelChanged) {
        moveClipToChannel(baseClip.id, hoveredChannel!, { applyOverlap: true });
      }
    };

    activeGestureCleanupRef.current = handleAbort;
    window.addEventListener("mousemove", handleMove);
    window.addEventListener("mouseup", handleUp);
    window.addEventListener("keydown", handleKeyDown, true);
    window.addEventListener("blur", handleAbort);
  };

  const handleClipPress = (
    e: ReactPointerEvent<HTMLDivElement> | ReactMouseEvent<HTMLDivElement>,
    mode: "pointer" | "mouse",
    pointerId?: number
  ) => {
    if (e.button !== 0 || isRenaming) return;
    // Let Alt+Left-Drag bubble to TimelinePanel for smooth canvas panning.
    if (e.altKey) return;
    e.stopPropagation();
    if (toolMode === "split") return;

    downHandledRef.current = true;
    didDragRef.current = false;

    if (e.ctrlKey || e.metaKey) {
      toggleClipSelection(clip.id);
      return;
    }

    const currentSelectedIds = useEditorStore.getState().selectedClipIds;
    const alreadyInMultiSelection =
      !e.shiftKey &&
      currentSelectedIds.includes(clip.id) &&
      currentSelectedIds.length > 1;

    if (e.shiftKey) {
      selectClip(clip.id, true);
    } else if (!alreadyInMultiSelection) {
      selectClip(clip.id, false);
    }

    if (isLocked || toolMode !== "select") {
      if (alreadyInMultiSelection) {
        selectClip(clip.id, false);
      }
      return;
    }

    if (onStartClipDrag) {
      onStartClipDrag({
        clip,
        channelNumber,
        clientX: e.clientX,
        clientY: e.clientY,
        mode,
        pointerId,
        pointerTarget: e.currentTarget,
        collapseSelectionOnClick: alreadyInMultiSelection,
      });
    } else {
      startStandaloneDrag(e.clientX, e.clientY);
    }
  };

  const handlePointerDown = (e: ReactPointerEvent<HTMLDivElement>) => {
    if (e.button !== 0 || isRenaming || e.altKey) return;
    pointerDownHandledRef.current = true;
    handleClipPress(e, "pointer", e.pointerId);
  };

  const handleMouseDown = (e: ReactMouseEvent<HTMLDivElement>) => {
    if (pointerDownHandledRef.current) {
      pointerDownHandledRef.current = false;
      return;
    }
    handleClipPress(e, "mouse");
  };

  const handleClick = (e: ReactMouseEvent<HTMLDivElement>) => {
    if (isRenaming) return;
    if (toolMode === "split") {
      e.stopPropagation();
      if (isLocked) return;
      const rect = e.currentTarget.getBoundingClientRect();
      const offsetPx = e.clientX - rect.left;
      const clickedTime =
        clip.timelineStart +
        Math.max(0, Math.min(clip.duration, offsetPx / safeZoom));
      splitClip(clip.id, clickedTime);
      return;
    }
    if (downHandledRef.current) {
      downHandledRef.current = false;
      didDragRef.current = false;
      return;
    }
    if (didDragRef.current) {
      didDragRef.current = false;
      return;
    }
    if (e.ctrlKey || e.metaKey) {
      toggleClipSelection(clip.id);
    } else {
      selectClip(clip.id, e.shiftKey);
    }
  };

  const startTrimSession = (
    edge: "start" | "end",
    startX: number,
    mode: "pointer" | "mouse",
    pointerTarget?: HTMLElement | null,
    pointerId?: number
  ) => {
    if (isLocked || toolMode !== "select") return;
    activeGestureCleanupRef.current?.();
    selectClip(clip.id);

    const baseClip = clip;
    const storeState = useEditorStore.getState();
    const manifest = storeState.manifest;
    const markers = manifest?.markers;
    const snapSettings = storeState.snapSettings;
    const playheadTime =
      typeof currentTime === "number" && Number.isFinite(currentTime)
        ? currentTime
        : getCurrentTime();
    const manifestFps =
      manifest && Number.isFinite(manifest.fps) && manifest.fps > 0
        ? manifest.fps
        : safeFps;
    const frameRangeStart =
      manifest && typeof manifest.startFrame === "number"
        ? Math.max(0, manifest.startFrame) / manifestFps
        : undefined;
    const frameRangeEnd =
      manifest &&
      typeof manifest.endFrame === "number" &&
      manifest.endFrame > (manifest.startFrame ?? 0)
        ? manifest.endFrame / manifestFps
        : undefined;

    if (
      mode === "pointer" &&
      pointerTarget &&
      typeof pointerId === "number" &&
      typeof pointerTarget.setPointerCapture === "function"
    ) {
      try {
        pointerTarget.setPointerCapture(pointerId);
      } catch {
        // pointer capture is optional
      }
    }

    let moved = false;
    let cancelled = false;
    let lastRequested =
      edge === "start"
        ? baseClip.timelineStart
        : baseClip.timelineStart + baseClip.duration;
    let lastTrimmed = baseClip;
    let lastGuide: number | null = null;
    let rafId: number | null = null;
    let pendingClientX: number | null = null;

    const applyTrimX = (clientX: number) => {
      if (cancelled) return;
      const dx = clientX - startX;
      if (!moved && Math.abs(dx) < 1) return;
      moved = true;
      const delta = dx / safeZoom;
      const rawTime =
        edge === "start"
          ? baseClip.timelineStart + delta
          : baseClip.timelineStart + baseClip.duration + delta;

      let targetTime = rawTime;
      let guide: number | null = null;

      if (magnetEnabled) {
        const snap = computeTrimSnap({
          clipId: baseClip.id,
          trackId: baseClip.trackId,
          edge,
          rawTime,
          clips: allClips,
          playheadTime,
          threshold: pixelThresholdToSeconds(SNAP_PIXEL_THRESHOLD, safeZoom),
          snapToZero: true,
          markers,
          snapToMarkers: snapSettings.snapToMarkers,
          snapToCurrentFrame: snapSettings.snapToCurrentFrame,
          snapToFrameRange: snapSettings.snapToFrameRange,
          frameRangeStart,
          frameRangeEnd,
          ignoreMuted: snapSettings.ignoreMuted,
          ignoreSound: snapSettings.ignoreSound,
          allChannels: snapSettings.allChannels,
        });
        targetTime = snap.time;
        guide = snap.snapped ? snap.guideTime : null;
      }

      lastRequested = targetTime;
      lastTrimmed = trimClipEdge(baseClip, edge, targetTime);
      setPreviewTrim({
        start: lastTrimmed.timelineStart,
        duration: lastTrimmed.duration,
        edge,
      });
      if (guide !== lastGuide) {
        lastGuide = guide;
        onSnapGuideChange?.(guide);
      }
    };

    const flushPending = () => {
      rafId = null;
      if (pendingClientX !== null && !cancelled) {
        const nextX = pendingClientX;
        pendingClientX = null;
        applyTrimX(nextX);
        if (typeof window.requestAnimationFrame === "function") {
          rafId = window.requestAnimationFrame(flushPending);
        }
      }
    };

    const handleMove = (ev: MouseEvent) => {
      if (cancelled) return;
      if (rafId === null) {
        applyTrimX(ev.clientX);
        if (typeof window.requestAnimationFrame === "function") {
          rafId = window.requestAnimationFrame(flushPending);
        }
      } else {
        pendingClientX = ev.clientX;
      }
    };

    const cleanup = () => {
      activeGestureCleanupRef.current = null;
      if (rafId !== null && typeof window.cancelAnimationFrame === "function") {
        window.cancelAnimationFrame(rafId);
        rafId = null;
      }
      if (mode === "pointer") {
        window.removeEventListener("pointermove", handleMove);
        window.removeEventListener("pointerup", handleUp);
        window.removeEventListener("pointercancel", handleAbort);
        if (
          pointerTarget &&
          typeof pointerId === "number" &&
          typeof pointerTarget.releasePointerCapture === "function"
        ) {
          try {
            if (
              typeof pointerTarget.hasPointerCapture !== "function" ||
              pointerTarget.hasPointerCapture(pointerId)
            ) {
              pointerTarget.releasePointerCapture(pointerId);
            }
          } catch {
            // ignore
          }
        }
      } else {
        window.removeEventListener("mousemove", handleMove);
        window.removeEventListener("mouseup", handleUp);
      }
      window.removeEventListener("keydown", handleKeyDown, true);
      window.removeEventListener("blur", handleAbort);
      setPreviewTrim(null);
      if (lastGuide !== null) onSnapGuideChange?.(null);
    };

    const handleAbort = () => {
      cancelled = true;
      pendingClientX = null;
      cleanup();
    };

    const handleKeyDown = (ev: KeyboardEvent) => {
      if (ev.key === "Escape") {
        ev.preventDefault();
        ev.stopPropagation();
        handleAbort();
      }
    };

    const handleUp = () => {
      if (!cancelled && pendingClientX !== null) {
        const nextX = pendingClientX;
        pendingClientX = null;
        applyTrimX(nextX);
      }
      const shouldCommit =
        !cancelled &&
        moved &&
        (Math.abs(lastTrimmed.timelineStart - baseClip.timelineStart) > 1e-6 ||
          Math.abs(lastTrimmed.duration - baseClip.duration) > 1e-6);
      cleanup();
      if (shouldCommit) {
        trimClip(baseClip.id, edge, lastRequested);
      }
    };

    activeGestureCleanupRef.current = handleAbort;

    if (mode === "pointer") {
      window.addEventListener("pointermove", handleMove);
      window.addEventListener("pointerup", handleUp);
      window.addEventListener("pointercancel", handleAbort);
    } else {
      window.addEventListener("mousemove", handleMove);
      window.addEventListener("mouseup", handleUp);
    }
    window.addEventListener("keydown", handleKeyDown, true);
    window.addEventListener("blur", handleAbort);
  };

  const handleTrimPointerDown =
    (edge: "start" | "end") => (e: ReactPointerEvent<HTMLDivElement>) => {
      if (e.button !== 0) return;
      e.stopPropagation();
      e.preventDefault();
      trimPointerHandledRef.current = true;
      startTrimSession(edge, e.clientX, "pointer", e.currentTarget, e.pointerId);
    };

  const handleTrimMouseDown =
    (edge: "start" | "end") => (e: ReactMouseEvent<HTMLDivElement>) => {
      if (trimPointerHandledRef.current) {
        trimPointerHandledRef.current = false;
        return;
      }
      if (e.button !== 0) return;
      e.stopPropagation();
      e.preventDefault();
      startTrimSession(edge, e.clientX, "mouse", e.currentTarget);
    };

  const clipTransformStyle: CSSProperties = {};
  if (dragVisual && (isDraggingVisual || isDisplacedVisual)) {
    clipTransformStyle.transform = `translate3d(${dragVisual.dxPx}px, ${dragVisual.dyPx}px, 0)`;
  }

  const clipOpacity = isOverwrittenVisual
    ? 0.28
    : hidden
      ? 0.35
      : effectivelyMuted
        ? 0.58
        : isLocked
          ? 0.84
          : 1;

  return (
    <div
      data-testid={`clip-${clip.id}`}
      data-clip-id={clip.id}
      data-kind={clip.kind}
      data-strip-type={stripType}
      data-selected={selected ? "true" : "false"}
      data-locked={isLocked ? "true" : "false"}
      data-drag-state={dragVisual?.kind ?? "idle"}
      role="button"
      tabIndex={0}
      aria-label={`Clip ${clip.name}`}
      draggable={false}
      onDragStart={(e) => e.preventDefault()}
      className={`studio-no-select group absolute flex flex-col ${
        isDraggingVisual
          ? "timeline-clip-dragging"
          : isDisplacedVisual
            ? "timeline-clip-displaced"
            : ""
      } ${
        toolMode === "split"
          ? isLocked
            ? "cursor-not-allowed"
            : "cursor-crosshair"
          : isLocked
            ? "cursor-not-allowed"
            : "cursor-grab active:cursor-grabbing"
      }`}
      style={{
        left: leftPx,
        top: TRACK_LANE_PADDING,
        width: widthPx,
        opacity: clipOpacity,
        ...clipTransformStyle,
      }}
      onPointerDown={handlePointerDown}
      onMouseDown={handleMouseDown}
      onClick={handleClick}
      onContextMenu={(e) => {
        e.preventDefault();
        e.stopPropagation();
        if (!selected) selectClip(clip.id);
        setContextMenu({ x: e.clientX, y: e.clientY });
      }}
    >
      {/* Live drag start-time & frame readout pill */}
      {isDraggingVisual && dragVisual?.isAnchor ? (
        <div
          data-testid="drag-time-pill"
          aria-hidden="true"
          className="pointer-events-none absolute -top-5 left-0 z-50 flex items-center gap-1 whitespace-nowrap rounded-[2px] border px-1.5 py-0.5 font-mono text-[9.5px] font-semibold leading-none tabular-nums text-white shadow"
          style={{
            backgroundColor: dragVisual.blockedByLock
              ? "var(--accent-warning)"
              : "var(--bg-crust)",
            borderColor: dragVisual.blockedByLock
              ? "var(--accent-warning)"
              : "var(--accent-crimson)",
          }}
        >
          <span>{dragVisual.previewStart.toFixed(2)}s</span>
          <span className="opacity-75">{startFrame}f</span>
        </div>
      ) : null}

      {/* Live trim duration & frame readout pill */}
      {previewTrim ? (
        <div
          data-testid={`trim-readout-${clip.id}`}
          aria-hidden="true"
          className="pointer-events-none absolute -top-5 left-0 z-50 flex items-center gap-1 whitespace-nowrap rounded-[2px] border px-1.5 py-0.5 font-mono text-[9.5px] font-semibold leading-none tabular-nums text-white shadow"
          style={{
            backgroundColor: "var(--bg-crust)",
            borderColor: "var(--accent-amber)",
          }}
        >
          <span>{formatClipDuration(previewTrim.duration)}</span>
          <span className="opacity-75">{durationFrames}f</span>
        </div>
      ) : null}

      <div
        className="relative flex flex-col justify-center overflow-hidden rounded-[4px] border pl-2.5 pr-1.5"
        style={{
          height: CLIP_HEIGHT,
          backgroundColor: isOverwrittenVisual
            ? "var(--overwritten-fill)"
            : appearance.backgroundColor,
          backgroundImage: appearance.backgroundImage,
          borderColor: isOverwrittenVisual
            ? "var(--overwritten-border)"
            : selected
              ? "var(--accent-crimson)"
              : `color-mix(in srgb, ${appearance.iconColor} 52%, var(--border-subtle))`,
          borderWidth: 1,
          borderStyle: isOverwrittenVisual ? "dashed" : "solid",
          boxShadow: selected
            ? "inset 0 0 0 1px var(--accent-crimson)"
            : "inset 0 1px 0 var(--clip-specular)",
        }}
      >
        {/* Crisp left track/tag color rail */}
        <span
          aria-hidden="true"
          className="absolute bottom-0 left-0 top-0 w-[3px]"
          style={{
            backgroundColor: accentBarColor,
          }}
        />

        {/* Remotion-style subtle top frame-tick strip on visual clips */}
        {isVisualClip ? (
          <span
            aria-hidden="true"
            className="remotion-frame-strip pointer-events-none absolute left-[3px] right-0 top-0 h-[4px]"
          />
        ) : null}

        {/* Single-path high-contrast Remotion emerald waveform on audio clips */}
        {showWaveform && (
          <WaveformPath
            clipId={clip.id}
            peaks={clip.waveformPeaks}
            half={halfWaveforms}
          />
        )}

        {/* Subtle bottom emerald audio-strip cue on movie clips */}
        {showMovieAudioStrip ? (
          <span
            data-testid={`movie-audio-strip-${clip.id}`}
            aria-hidden="true"
            className="pointer-events-none absolute bottom-0 left-[3px] right-0 h-[3px]"
            style={{
              backgroundColor: "var(--track-voice)",
              opacity: effectivelyMuted ? 0.18 : 0.55,
            }}
          />
        ) : null}

        <div className="relative z-10 flex min-w-0 items-center gap-1">
          <StripIcon
            size={12}
            className="shrink-0"
            style={{ color: appearance.iconColor }}
            aria-hidden="true"
          />

          {isRenaming ? (
            <input
              ref={renameInputRef}
              type="text"
              aria-label={`Rename ${clip.name}`}
              data-testid={`clip-rename-input-${clip.id}`}
              value={renameDraft}
              onChange={(event) => setRenameDraft(event.target.value)}
              onBlur={commitRename}
              onKeyDown={handleRenameKeyDown}
              onPointerDown={(event) => event.stopPropagation()}
              onMouseDown={(event) => event.stopPropagation()}
              onClick={(event) => event.stopPropagation()}
              className="h-4 min-w-0 flex-1 rounded-[2px] border px-1 text-xs font-semibold focus-visible:outline-none"
              style={{
                backgroundColor: "var(--bg-canvas)",
                borderColor: "var(--accent-amber)",
                color: "var(--text-primary)",
              }}
            />
          ) : (
            <span
              data-testid={`clip-name-${clip.id}`}
              onDoubleClick={(event) => {
                if (isLocked) return;
                event.stopPropagation();
                setRenameDraft(clip.name);
                setIsRenaming(true);
              }}
              className="truncate text-xs font-semibold leading-tight text-white"
              style={{
                textDecoration: effectivelyMuted ? "line-through" : undefined,
              }}
            >
              {clip.name}
            </span>
          )}

          {blendBadgeText ? (
            <span
              data-testid={`blend-badge-${clip.id}`}
              className="shrink-0 rounded-[3px] px-1 py-0.5 font-mono text-[10px] leading-none"
              style={{
                backgroundColor: "var(--clip-badge-bg)",
                color: "var(--text-primary)",
              }}
            >
              {blendBadgeText}
            </span>
          ) : null}

          {isLocked ? (
            <span
              data-testid={`lock-cue-${clip.id}`}
              role="img"
              aria-label="Locked"
              title="Locked"
              className="flex shrink-0 items-center"
              style={{ color: "var(--accent-amber)" }}
            >
              <Lock size={11} aria-hidden="true" />
            </span>
          ) : null}

          {effectivelyMuted && (
            <span
              data-testid={`mute-cue-${clip.id}`}
              role="img"
              aria-label="Muted"
              title="Muted"
              className="flex shrink-0 items-center"
              style={{ color: "var(--accent-danger)" }}
            >
              <VolumeX size={11} aria-hidden="true" />
            </span>
          )}

          {hasKeyframes && !isLocked && (
            <button
              type="button"
              aria-label={`Toggle keyframes for ${clip.name}`}
              aria-pressed={keyframeLaneExpanded}
              title={
                keyframeLaneExpanded ? "Hide keyframes" : "Show keyframes"
              }
              data-testid={`toggle-keyframes-${clip.id}`}
              className="ml-auto flex h-[var(--control-xs)] w-[var(--control-xs)] shrink-0 items-center justify-center rounded transition-colors hover:bg-[var(--bg-canvas)] focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-[var(--accent-amber)]"
              style={{
                color: keyframeLaneExpanded
                  ? "var(--accent-amber)"
                  : "var(--text-muted)",
              }}
              onPointerDown={(e) => e.stopPropagation()}
              onMouseDown={(e) => e.stopPropagation()}
              onClick={(e) => {
                e.stopPropagation();
                onToggleKeyframeLane(clip.id);
              }}
            >
              <Diamond
                size={11}
                fill={keyframeLaneExpanded ? "var(--accent-amber)" : "none"}
                aria-hidden="true"
              />
            </button>
          )}
        </div>

        {/* Second metadata row: Type / Effect, Remotion frame span, duration, source */}
        <div
          className="relative z-10 flex min-w-0 items-center gap-1 overflow-hidden whitespace-nowrap font-mono text-[10px] leading-tight tabular-nums"
          style={{ color: "var(--clip-meta-text)" }}
        >
          {effectLabel ? (
            <span
              data-testid={`effect-label-${clip.id}`}
              className="shrink-0 font-sans font-medium"
            >
              {effectLabel}
            </span>
          ) : (
            <span className="shrink-0 font-sans font-medium">
              {STRIP_TYPE_LABELS[stripType]}
            </span>
          )}

          <span
            data-testid={`clip-frames-${clip.id}`}
            className="shrink-0 rounded-[2px] px-1 text-[9.5px]"
            style={{
              backgroundColor: "var(--clip-badge-bg)",
              color: "var(--text-primary)",
            }}
          >
            {startFrame}–{endFrame}f
          </span>

          <span className="shrink-0">
            {formatClipDuration(effectiveDuration)}
          </span>

          {effectInputsChip ? (
            <span
              data-testid={`effect-inputs-${clip.id}`}
              className="truncate rounded-[2px] px-1 text-[10px]"
              style={{
                backgroundColor: "var(--clip-badge-bg)",
                color: "var(--text-primary)",
              }}
            >
              {effectInputsChip}
            </span>
          ) : null}

          {sourceLabel && (
            <>
              <span className="shrink-0">·</span>
              <span className="truncate font-sans">{sourceLabel}</span>
            </>
          )}

          {stripType === "motion" && propsCount > 0 && (
            <span
              className="shrink-0"
              title={`${propsCount} motion prop${propsCount === 1 ? "" : "s"}`}
            >
              · {propsCount} props
            </span>
          )}
        </div>
      </div>

      {/* Magnetic 8px Trim Handles with crisp 3px hover/selected rail */}
      {!isLocked && toolMode === "select" && (
        <>
          <div
            data-testid={`trim-start-${clip.id}`}
            role="presentation"
            title="Trim start (magnetic snap, Esc to cancel)"
            className={`absolute left-0 top-0 z-20 flex w-2 cursor-ew-resize items-center justify-center transition-opacity ${
              selected ? "opacity-100" : "opacity-0 group-hover:opacity-100"
            }`}
            style={{ height: CLIP_HEIGHT }}
            onPointerDown={handleTrimPointerDown("start")}
            onMouseDown={handleTrimMouseDown("start")}
            onClick={(e) => e.stopPropagation()}
          >
            <span
              className="h-5 w-[3px] rounded-[1px]"
              style={{
                backgroundColor: selected
                  ? "var(--accent-crimson-hover)"
                  : "var(--text-primary)",
              }}
            />
          </div>
          <div
            data-testid={`trim-end-${clip.id}`}
            role="presentation"
            title="Trim end (magnetic snap, Esc to cancel)"
            className={`absolute right-0 top-0 z-20 flex w-2 cursor-ew-resize items-center justify-center transition-opacity ${
              selected ? "opacity-100" : "opacity-0 group-hover:opacity-100"
            }`}
            style={{ height: CLIP_HEIGHT }}
            onPointerDown={handleTrimPointerDown("end")}
            onMouseDown={handleTrimMouseDown("end")}
            onClick={(e) => e.stopPropagation()}
          >
            <span
              className="h-5 w-[3px] rounded-[1px]"
              style={{
                backgroundColor: selected
                  ? "var(--accent-crimson-hover)"
                  : "var(--text-primary)",
              }}
            />
          </div>
        </>
      )}

      {keyframeLaneExpanded && hasKeyframes && (
        <div
          data-testid={`keyframe-lanes-${clip.id}`}
          className="w-full"
          style={{ marginTop: 2 }}
          onPointerDown={(e) => e.stopPropagation()}
          onMouseDown={(e) => e.stopPropagation()}
          onClick={(e) => e.stopPropagation()}
        >
          {keyframedProperties.map((property) => (
            <KeyframeLane
              key={property}
              clip={clip}
              property={property}
              zoom={safeZoom}
              keyframes={clip.keyframes?.[property] ?? []}
              disabled={isLocked}
            />
          ))}
        </div>
      )}

      {contextMenu ? (
        <div
          role="menu"
          aria-label={`Clip actions for ${clip.name}`}
          data-testid={`clip-context-menu-${clip.id}`}
          onPointerDown={(e) => e.stopPropagation()}
          onMouseDown={(e) => e.stopPropagation()}
          onClick={(e) => e.stopPropagation()}
          className="glass-popover fixed z-50 min-w-[188px] rounded-[var(--radius-md)] p-1"
          style={{ left: contextMenu.x, top: contextMenu.y }}
        >
          <button
            type="button"
            role="menuitem"
            disabled={isLocked}
            onClick={() => {
              setContextMenu(null);
              splitAtPlayhead();
            }}
            className="flex w-full items-center gap-2 rounded-[4px] px-2 py-1.5 text-left text-xs text-[var(--text-primary)] hover:bg-[var(--bg-surface)] disabled:opacity-40"
          >
            <Scissors className="h-3.5 w-3.5" aria-hidden="true" />
            <span className="flex-1">Split at Playhead</span>
            <span className="text-[10px] text-[var(--text-muted)]">S</span>
          </button>
          <button
            type="button"
            role="menuitem"
            disabled={isLocked}
            onClick={() => {
              setContextMenu(null);
              duplicateSelected();
            }}
            className="flex w-full items-center gap-2 rounded-[4px] px-2 py-1.5 text-left text-xs text-[var(--text-primary)] hover:bg-[var(--bg-surface)] disabled:opacity-40"
          >
            <Copy className="h-3.5 w-3.5" aria-hidden="true" />
            <span className="flex-1">Duplicate</span>
            <span className="text-[10px] text-[var(--text-muted)]">Ctrl+D</span>
          </button>
          <button
            type="button"
            role="menuitem"
            disabled={isLocked}
            onClick={() => {
              setContextMenu(null);
              updateClip(clip.id, { muted: !clip.muted });
            }}
            className="flex w-full items-center gap-2 rounded-[4px] px-2 py-1.5 text-left text-xs text-[var(--text-primary)] hover:bg-[var(--bg-surface)] disabled:opacity-40"
          >
            {clip.muted ? (
              <Volume2 className="h-3.5 w-3.5" aria-hidden="true" />
            ) : (
              <VolumeX className="h-3.5 w-3.5" aria-hidden="true" />
            )}
            <span className="flex-1">{clip.muted ? "Unmute" : "Mute"}</span>
          </button>
          <button
            type="button"
            role="menuitem"
            onClick={() => {
              setContextMenu(null);
              setClipLocked(clip.id, !clip.locked);
            }}
            className="flex w-full items-center gap-2 rounded-[4px] px-2 py-1.5 text-left text-xs text-[var(--text-primary)] hover:bg-[var(--bg-surface)]"
          >
            {clip.locked ? (
              <Unlock className="h-3.5 w-3.5" aria-hidden="true" />
            ) : (
              <Lock className="h-3.5 w-3.5" aria-hidden="true" />
            )}
            <span className="flex-1">{clip.locked ? "Unlock" : "Lock"}</span>
          </button>
          <div
            role="separator"
            className="my-1 h-px"
            style={{ backgroundColor: "var(--border-subtle)" }}
          />
          <button
            type="button"
            role="menuitem"
            disabled={isLocked}
            onClick={() => {
              setContextMenu(null);
              rippleDeleteSelected();
            }}
            className="flex w-full items-center gap-2 rounded-[4px] px-2 py-1.5 text-left text-xs text-[var(--accent-crimson-soft)] hover:bg-[var(--bg-surface)] disabled:opacity-40"
          >
            <Trash2 className="h-3.5 w-3.5" aria-hidden="true" />
            <span className="flex-1">Ripple Delete</span>
            <span className="text-[10px] text-[var(--text-muted)]">
              Shift+Del
            </span>
          </button>
          <button
            type="button"
            role="menuitem"
            disabled={isLocked}
            onClick={() => {
              setContextMenu(null);
              deleteSelected();
            }}
            className="flex w-full items-center gap-2 rounded-[4px] px-2 py-1.5 text-left text-xs text-[var(--accent-crimson-soft)] hover:bg-[var(--bg-surface)] disabled:opacity-40"
          >
            <Trash2 className="h-3.5 w-3.5" aria-hidden="true" />
            <span className="flex-1">Delete</span>
            <span className="text-[10px] text-[var(--text-muted)]">Del</span>
          </button>
        </div>
      ) : null}
    </div>
  );
});

export default ClipBlock;
