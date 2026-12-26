import { useEffect, useRef, useState } from "react";
import type {
  KeyboardEvent as ReactKeyboardEvent,
  MouseEvent as ReactMouseEvent,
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
  pixelThresholdToSeconds,
} from "../../engine/magnet";
import { stripTypeOf } from "../../engine/sequencer";
import { trimClipEdge } from "../../engine/timelineOps";
import { useEditorStore } from "../../store/useEditorStore";
import type {
  BlendMode,
  Clip,
  StripEffect,
  StripType,
  ToolMode,
  TrackKind,
} from "../../types/project";
import {
  KeyframeLane,
  getKeyframedProperties,
} from "./KeyframeLane";
import { COLOR_TAG_META } from "./TimelineToolbar";

export const CLIP_HEIGHT = 36;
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
        "color-mix(in srgb, var(--accent-blue) 45%, var(--track-voice-fill))",
      iconColor: "var(--track-voice)",
      borderBase: "var(--track-voice)",
    };
  }
  if (stripType === "text") {
    return {
      backgroundColor:
        clip.kind === "channel"
          ? "color-mix(in srgb, var(--track-acut-fill) 65%, var(--bg-surface))"
          : TRACK_FILL_VAR[clip.kind],
      iconColor: "var(--track-acut)",
      borderBase: "var(--track-acut)",
    };
  }
  if (clip.kind === "channel") {
    if (stripType === "sound") {
      return {
        backgroundColor: "var(--track-voice-fill)",
        iconColor: "var(--track-voice)",
        borderBase: "var(--track-voice-fill)",
      };
    }
    if (stripType === "image") {
      return {
        backgroundColor: "var(--track-acut-fill)",
        iconColor: "var(--track-acut)",
        borderBase: "var(--track-acut-fill)",
      };
    }
    if (stripType === "movie") {
      return {
        backgroundColor: "var(--track-bcut-fill)",
        iconColor: "var(--track-bcut)",
        borderBase: "var(--track-bcut-fill)",
      };
    }
  }
  const color = TRACK_COLOR_VAR[clip.kind] ?? "var(--track-bcut)";
  const fill = TRACK_FILL_VAR[clip.kind] ?? "var(--track-bcut-fill)";
  return {
    backgroundColor: fill,
    iconColor: color,
    borderBase: fill,
  };
}

function WaveformBars({
  clipId,
  peaks,
  half = false,
}: {
  clipId: string;
  peaks: number[] | undefined;
  half?: boolean;
}) {
  const data =
    peaks && peaks.length > 0 ? peaks : FALLBACK_WAVEFORM;
  const count = data.length;
  const viewHeight = 18;

  return (
    <svg
      data-testid={`waveform-${clipId}`}
      aria-hidden="true"
      viewBox={`0 0 ${count} ${viewHeight}`}
      preserveAspectRatio="none"
      className={`pointer-events-none absolute bottom-0 left-0 right-0 w-full ${
        half ? "h-2.5" : "h-5"
      }`}
      style={{ color: "var(--track-voice)", opacity: half ? 0.25 : 0.38 }}
    >
      {data.map((raw, index) => {
        const value = Number.isFinite(raw) ? Math.abs(raw) : 0.05;
        const normalized = Math.min(1, Math.max(0.05, value));
        const barHeight = Math.max(1, normalized * viewHeight);
        const y = (viewHeight - barHeight) / 2;
        return (
          <rect
            key={index}
            x={index + 0.15}
            y={y}
            width={0.7}
            height={barHeight}
            fill="currentColor"
          />
        );
      })}
    </svg>
  );
}

export interface ChannelHitResult {
  channel: number;
  locked: boolean;
}

export interface ClipBlockProps {
  clip: Clip;
  zoom: number;
  allClips: Clip[];
  selected: boolean;
  toolMode: ToolMode;
  magnetEnabled: boolean;
  currentTime: number;
  channelNumber?: number;
  locked?: boolean;
  hidden?: boolean;
  trackMuted?: boolean;
  keyframeLaneExpanded: boolean;
  onToggleKeyframeLane: (clipId: string) => void;
  onSnapGuideChange?: (guideTime: number | null) => void;
  resolveChannelAtClientY?: (clientY: number) => ChannelHitResult | null;
  onDragChannelHover?: (channel: number | null) => void;
}

export function ClipBlock({
  clip,
  zoom,
  allClips,
  selected,
  toolMode,
  magnetEnabled,
  currentTime,
  channelNumber,
  locked = false,
  hidden = false,
  trackMuted = false,
  keyframeLaneExpanded,
  onToggleKeyframeLane,
  onSnapGuideChange,
  resolveChannelAtClientY,
  onDragChannelHover,
}: ClipBlockProps) {
  const selectClip = useEditorStore((s) => s.selectClip);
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
  const snapSettings = useEditorStore((s) => s.snapSettings);
  const markers = useEditorStore((s) => s.manifest?.markers);
  const showWaveforms = useEditorStore((s) => s.sequencerOverlays.showWaveforms);
  const halfWaveforms = useEditorStore((s) => s.sequencerOverlays.halfWaveforms);

  const [previewStart, setPreviewStart] = useState<number | null>(null);
  const [previewTrim, setPreviewTrim] = useState<{
    start: number;
    duration: number;
  } | null>(null);
  const [isRenaming, setIsRenaming] = useState(false);
  const [renameDraft, setRenameDraft] = useState(clip.name);
  const [contextMenu, setContextMenu] = useState<{
    x: number;
    y: number;
  } | null>(null);
  const renameInputRef = useRef<HTMLInputElement | null>(null);
  const didDragRef = useRef(false);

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
  const stripType = stripTypeOf(clip);
  const showWaveform =
    (stripType === "sound" || clip.kind === "voice") &&
    clip.showWaveform !== false &&
    showWaveforms !== "off";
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
      : "color-mix(in srgb, white 28%, transparent)";

  const effectiveStart = previewTrim
    ? previewTrim.start
    : previewStart ?? clip.timelineStart;
  const effectiveDuration = previewTrim
    ? previewTrim.duration
    : clip.duration;
  const leftPx = effectiveStart * safeZoom;
  const widthPx = Math.max(2, effectiveDuration * safeZoom);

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

  const handleMouseDown = (e: ReactMouseEvent<HTMLDivElement>) => {
    if (e.button !== 0 || isRenaming) return;
    e.stopPropagation();
    if (toolMode === "split") return;
    didDragRef.current = false;
    selectClip(clip.id, e.shiftKey);
    if (isLocked || toolMode !== "select") return;

    const startX = e.clientX;
    const startY = e.clientY;
    const baseClip = clip;
    let moved = false;
    let finalStart = baseClip.timelineStart;
    let lastGuide: number | null = null;
    let hoveredChannel: number | null = null;

    const handleMove = (ev: MouseEvent) => {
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
          playheadTime: currentTime,
          threshold: pixelThresholdToSeconds(
            SNAP_PIXEL_THRESHOLD,
            safeZoom
          ),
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
      setPreviewStart(nextStart);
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
      window.removeEventListener("mousemove", handleMove);
      window.removeEventListener("mouseup", handleUp);
      setPreviewStart(null);
      if (lastGuide !== null) onSnapGuideChange?.(null);
      if (hoveredChannel !== null) onDragChannelHover?.(null);
      const horizontalChanged =
        moved && Math.abs(finalStart - baseClip.timelineStart) > 1e-6;
      const channelChanged =
        moved && hoveredChannel !== null && hoveredChannel !== channelNumber;
      if (horizontalChanged && channelChanged) {
        // Commit horizontal + vertical track move as a single Undo entry.
        moveClipAndChannel(baseClip.id, finalStart, hoveredChannel!);
      } else if (horizontalChanged) {
        moveClip(baseClip.id, finalStart);
      } else if (channelChanged) {
        moveClipToChannel(baseClip.id, hoveredChannel!);
      }
    };

    window.addEventListener("mousemove", handleMove);
    window.addEventListener("mouseup", handleUp);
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
    if (didDragRef.current) {
      didDragRef.current = false;
      return;
    }
    selectClip(clip.id, e.shiftKey);
  };

  const handleTrimMouseDown =
    (edge: "start" | "end") =>
    (e: ReactMouseEvent<HTMLDivElement>) => {
      if (e.button !== 0) return;
      e.stopPropagation();
      e.preventDefault();
      if (isLocked || toolMode !== "select") return;
      selectClip(clip.id);

      const startX = e.clientX;
      const baseClip = clip;
      let moved = false;
      let lastRequested =
        edge === "start"
          ? baseClip.timelineStart
          : baseClip.timelineStart + baseClip.duration;
      let lastTrimmed = baseClip;

      const handleMove = (ev: MouseEvent) => {
        const dx = ev.clientX - startX;
        if (!moved && Math.abs(dx) < 1) return;
        moved = true;
        const delta = dx / safeZoom;
        lastRequested =
          edge === "start"
            ? baseClip.timelineStart + delta
            : baseClip.timelineStart + baseClip.duration + delta;
        lastTrimmed = trimClipEdge(baseClip, edge, lastRequested);
        setPreviewTrim({
          start: lastTrimmed.timelineStart,
          duration: lastTrimmed.duration,
        });
      };

      const handleUp = () => {
        window.removeEventListener("mousemove", handleMove);
        window.removeEventListener("mouseup", handleUp);
        setPreviewTrim(null);
        if (
          moved &&
          (lastTrimmed.timelineStart !== baseClip.timelineStart ||
            lastTrimmed.duration !== baseClip.duration)
        ) {
          trimClip(baseClip.id, edge, lastRequested);
        }
      };

      window.addEventListener("mousemove", handleMove);
      window.addEventListener("mouseup", handleUp);
    };

  return (
    <div
      data-testid={`clip-${clip.id}`}
      data-clip-id={clip.id}
      data-kind={clip.kind}
      data-strip-type={stripType}
      data-selected={selected ? "true" : "false"}
      data-locked={isLocked ? "true" : "false"}
      role="button"
      tabIndex={0}
      aria-label={`Clip ${clip.name}`}
      className={`group absolute flex flex-col ${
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
        opacity: hidden ? 0.35 : effectivelyMuted ? 0.58 : isLocked ? 0.82 : 1,
      }}
      onMouseDown={handleMouseDown}
      onClick={handleClick}
      onContextMenu={(e) => {
        e.preventDefault();
        e.stopPropagation();
        if (!selected) selectClip(clip.id);
        setContextMenu({ x: e.clientX, y: e.clientY });
      }}
    >
      <div
        className="relative flex flex-col justify-center overflow-hidden rounded-[3px] border pl-2.5 pr-1.5"
        style={{
          height: CLIP_HEIGHT,
          backgroundColor: appearance.backgroundColor,
          backgroundImage: appearance.backgroundImage,
          borderColor: selected
            ? "var(--accent-crimson)"
            : `color-mix(in srgb, ${appearance.iconColor} 44%, #26262e)`,
          borderWidth: 1,
          borderStyle: "solid",
          boxShadow: selected
            ? "inset 0 0 0 1px var(--accent-crimson)"
            : "inset 0 1px 0 rgba(255, 255, 255, 0.06)",
        }}
      >
        <span
          aria-hidden="true"
          className="absolute bottom-0 left-0 top-0 w-[3px]"
          style={{
            backgroundColor:
              clip.colorTag && clip.colorTag !== "none"
                ? accentBarColor
                : appearance.iconColor,
          }}
        />

        {showWaveform && (
          <WaveformBars
            clipId={clip.id}
            peaks={clip.waveformPeaks}
            half={halfWaveforms}
          />
        )}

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
              className="shrink-0 rounded-[3px] px-1 py-0.5 font-mono text-[11px] leading-none"
              style={{
                backgroundColor:
                  "color-mix(in srgb, var(--bg-canvas) 65%, transparent)",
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
              <Lock size={12} aria-hidden="true" />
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
              <VolumeX size={12} aria-hidden="true" />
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
              className="ml-auto flex h-[var(--control-sm)] w-[var(--control-sm)] shrink-0 items-center justify-center rounded transition-colors hover:bg-[var(--bg-canvas)] focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-[var(--accent-amber)]"
              style={{
                color: keyframeLaneExpanded
                  ? "var(--accent-amber)"
                  : "var(--text-muted)",
              }}
              onMouseDown={(e) => e.stopPropagation()}
              onClick={(e) => {
                e.stopPropagation();
                onToggleKeyframeLane(clip.id);
              }}
            >
              <Diamond
                size={12}
                fill={keyframeLaneExpanded ? "var(--accent-amber)" : "none"}
                aria-hidden="true"
              />
            </button>
          )}
        </div>

        <div
          className="relative z-10 flex min-w-0 items-center gap-1 overflow-hidden whitespace-nowrap font-mono text-[10px] leading-tight tabular-nums"
          style={{ color: "rgba(234, 234, 239, 0.68)" }}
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

          <span className="shrink-0">
            {formatClipDuration(effectiveDuration)}
          </span>

          {effectInputsChip ? (
            <span
              data-testid={`effect-inputs-${clip.id}`}
              className="truncate rounded-[2px] px-1 text-[10px]"
              style={{
                backgroundColor: "rgba(11, 11, 13, 0.55)",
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

      {!isLocked && toolMode === "select" && (
        <>
          <div
            data-testid={`trim-start-${clip.id}`}
            role="presentation"
            title="Trim start"
            className={`absolute left-0 top-0 z-20 flex w-2 cursor-ew-resize items-center justify-center transition-opacity ${
              selected ? "opacity-100" : "opacity-0 group-hover:opacity-100"
            }`}
            style={{ height: CLIP_HEIGHT }}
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
            title="Trim end"
            className={`absolute right-0 top-0 z-20 flex w-2 cursor-ew-resize items-center justify-center transition-opacity ${
              selected ? "opacity-100" : "opacity-0 group-hover:opacity-100"
            }`}
            style={{ height: CLIP_HEIGHT }}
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
}

export default ClipBlock;
