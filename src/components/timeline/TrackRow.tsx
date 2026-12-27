import { memo, useCallback, useEffect, useRef, useState } from "react";
import type {
  CSSProperties,
  DragEvent as ReactDragEvent,
  KeyboardEvent as ReactKeyboardEvent,
  MouseEvent as ReactMouseEvent,
  PointerEvent as ReactPointerEvent,
  ReactNode,
} from "react";
import {
  ChevronDown,
  ChevronRight,
  Diamond,
  Eye,
  EyeOff,
  Lock,
  LockOpen,
  Volume2,
  VolumeX,
} from "lucide-react";
import { isAudioTrack as isAudioTrackHelper } from "../../engine/timelineDrag";
import {
  useEditorStore,
  type MediaBinAsset,
} from "../../store/useEditorStore";
import { MEDIA_DRAG_MIME } from "../media/MediaBinTab";
import {
  BLEND_MODES,
  type BlendMode,
  type Clip,
  type KeyframableProperty,
  type ToolMode,
  type Track,
} from "../../types/project";
import {
  CLIP_HEIGHT,
  ClipBlock,
  TRACK_COLOR_VAR,
  TRACK_LANE_PADDING,
  type ChannelHitResult,
  type ClipDragVisual,
  type StartClipDragParams,
} from "./ClipBlock";
import {
  KEYFRAME_LANE_ROW_HEIGHT,
  getKeyframeLaneHeight,
  getKeyframedProperties,
} from "./KeyframeLane";
import { computeTickInterval } from "./TimeRuler";

export const TRACK_HEADER_WIDTH = 228;
export const TRACK_HEADER_MODES_WIDTH = 296;

type TrackFlag = "muted" | "hidden" | "locked";

const BLEND_MODE_SHORT: Record<BlendMode, string> = {
  normal: "Normal",
  alpha_over: "Alpha",
  add: "Add",
  multiply: "Multiply",
  screen: "Screen",
  overlay: "Overlay",
  darken: "Darken",
  lighten: "Lighten",
  soft_light: "Soft Lt",
  hard_light: "Hard Lt",
  difference: "Diff",
  exclusion: "Excl",
  color_dodge: "Dodge",
  color_burn: "Burn",
};

function toggleFlag(track: Track, flag: TrackFlag): Track {
  switch (flag) {
    case "muted":
      return { ...track, muted: !track.muted };
    case "hidden":
      return { ...track, hidden: !track.hidden };
    case "locked":
      return { ...track, locked: !track.locked };
    default:
      return track;
  }
}

interface SwitchButtonProps {
  label: string;
  title?: string;
  pressed: boolean;
  activeColor: string;
  dimmed?: boolean;
  icon: ReactNode;
  onClick: () => void;
}

function SwitchButton({
  label,
  title,
  pressed,
  activeColor,
  dimmed = false,
  icon,
  onClick,
}: SwitchButtonProps) {
  return (
    <button
      type="button"
      aria-label={label}
      title={title ?? label}
      aria-pressed={pressed}
      onClick={onClick}
      className="flex h-[20px] w-[20px] shrink-0 items-center justify-center rounded-[2px] border border-[var(--sw-border)] bg-[var(--sw-bg)] text-[var(--sw-color)] transition-colors hover:bg-[var(--bg-surface1)] hover:text-[var(--text-primary)]"
      style={
        {
          "--sw-bg": pressed
            ? `color-mix(in srgb, ${activeColor} 18%, var(--bg-sunken))`
            : "transparent",
          "--sw-border": pressed
            ? `color-mix(in srgb, ${activeColor} 55%, transparent)`
            : "transparent",
          "--sw-color": pressed
            ? activeColor
            : dimmed
              ? "var(--text-muted)"
              : "var(--text-secondary)",
        } as CSSProperties
      }
    >
      {icon}
    </button>
  );
}

export interface TrackRowProps {
  track: Track;
  channelNumber: number;
  clips: Clip[];
  allClips: Clip[];
  zoom: number;
  fps?: number;
  timelineWidth: number;
  headerWidth?: number;
  showModes?: boolean;
  soloed?: boolean;
  onToggleSolo?: (trackId: string) => void;
  selectedClipIds: string[];
  toolMode: ToolMode;
  magnetEnabled: boolean;
  /** Optional legacy prop; omitted inside TimelinePanel so playback ticks trigger 0 re-renders. */
  currentTime?: number;
  isDropTarget?: boolean;
  dragVisualsByClipId?: Readonly<Record<string, ClipDragVisual>> | null;
  registerLaneRef?: (trackId: string, el: HTMLDivElement | null) => void;
  laneRef?: (el: HTMLDivElement | null) => void;
  expandedKeyframeClipIds?: ReadonlySet<string>;
  isKeyframeLaneExpanded?: (clip: Clip) => boolean;
  onToggleKeyframeLane: (clipId: string) => void;
  onSnapGuideChange?: (guideTime: number | null) => void;
  resolveChannelAtClientY?: (clientY: number) => ChannelHitResult | null;
  onDragChannelHover?: (channel: number | null) => void;
  onStartClipDrag?: (params: StartClipDragParams) => void;
  onStartMarquee?: (
    e: ReactPointerEvent<HTMLDivElement> | ReactMouseEvent<HTMLDivElement>,
    mode: "pointer" | "mouse",
    channelNumber: number
  ) => void;
}

export const TrackRow = memo(function TrackRow({
  track,
  channelNumber,
  clips,
  allClips,
  zoom,
  fps = 30,
  timelineWidth,
  headerWidth = TRACK_HEADER_WIDTH,
  showModes = false,
  soloed = false,
  onToggleSolo,
  selectedClipIds,
  toolMode,
  magnetEnabled,
  currentTime,
  isDropTarget = false,
  dragVisualsByClipId = null,
  registerLaneRef,
  laneRef,
  expandedKeyframeClipIds,
  isKeyframeLaneExpanded,
  onToggleKeyframeLane,
  onSnapGuideChange,
  resolveChannelAtClientY,
  onDragChannelHover,
  onStartClipDrag,
  onStartMarquee,
}: TrackRowProps) {
  const withHistory = useEditorStore((s) => s.withHistory);
  const clearSelection = useEditorStore((s) => s.clearSelection);
  const renameTrack = useEditorStore((s) => s.renameTrack);
  const addBinAssetToTimeline = useEditorStore((s) => s.addBinAssetToTimeline);
  const setClipBlend = useEditorStore((s) => s.setClipBlend);

  const [isRenaming, setIsRenaming] = useState(false);
  const [renameDraft, setRenameDraft] = useState(track.name);
  const [mediaDragOver, setMediaDragOver] = useState(false);
  const renameInputRef = useRef<HTMLInputElement | null>(null);
  const lanePointerHandledRef = useRef(false);

  useEffect(() => {
    if (!isRenaming) return;
    const input = renameInputRef.current;
    if (input) {
      input.focus();
      input.select();
    }
  }, [isRenaming]);

  const setLaneElement = useCallback(
    (el: HTMLDivElement | null) => {
      registerLaneRef?.(track.id, el);
      laneRef?.(el);
    },
    [laneRef, registerLaneRef, track.id]
  );

  const safeZoom = Number.isFinite(zoom) && zoom > 0 ? zoom : 60;
  const testIdSuffix = track.kind === "channel" ? track.id : track.kind;
  const audioTrack = isAudioTrackHelper(track, allClips);
  const kindTickColor =
    track.kind === "channel"
      ? audioTrack
        ? "var(--track-voice)"
        : "var(--track-acut)"
      : TRACK_COLOR_VAR[track.kind] ?? "var(--track-acut)";

  const checkKeyframeExpanded = (clip: Clip): boolean => {
    if (expandedKeyframeClipIds) {
      return expandedKeyframeClipIds.has(clip.id);
    }
    return isKeyframeLaneExpanded ? isKeyframeLaneExpanded(clip) : false;
  };

  const handleToggleFlag = (flag: TrackFlag) => {
    withHistory((manifest) => ({
      ...manifest,
      tracks: manifest.tracks.map((candidate) =>
        candidate.id === track.id ? toggleFlag(candidate, flag) : candidate
      ),
    }));
  };

  const commitRename = () => {
    const trimmed = renameDraft.trim();
    if (trimmed.length > 0 && trimmed !== track.name) {
      renameTrack(track.id, trimmed);
    }
    setIsRenaming(false);
  };

  const cancelRename = () => {
    setRenameDraft(track.name);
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

  const keyframedClips = clips.filter(
    (clip) => getKeyframedProperties(clip).length > 0
  );
  const expandedClip = clips.find((clip) => checkKeyframeExpanded(clip));
  const expandedProperties: KeyframableProperty[] = expandedClip
    ? getKeyframedProperties(expandedClip)
    : [];

  const maxLaneExtra = clips.reduce((max, clip) => {
    if (!checkKeyframeExpanded(clip)) return max;
    return Math.max(max, getKeyframeLaneHeight(clip));
  }, 0);
  const baseRowHeight = TRACK_LANE_PADDING * 2 + CLIP_HEIGHT;
  const laneHeight = baseRowHeight + maxLaneExtra;
  const gridSize = Math.max(8, computeTickInterval(safeZoom) * safeZoom);
  const activeDropHighlight = (isDropTarget || mediaDragOver) && !track.locked;

  // Primary clip on this track for inline Blend Mode quick-control when Modes is open.
  const primaryClip =
    clips.find((c) => selectedClipIds.includes(c.id)) ?? clips[0] ?? null;

  const handleLaneDragOver = (event: ReactDragEvent<HTMLDivElement>) => {
    if (track.locked) return;
    if (event.dataTransfer.types.includes(MEDIA_DRAG_MIME)) {
      event.preventDefault();
      event.dataTransfer.dropEffect = "copy";
      if (!mediaDragOver) setMediaDragOver(true);
    }
  };

  const handleLaneDragLeave = (event: ReactDragEvent<HTMLDivElement>) => {
    if (!event.currentTarget.contains(event.relatedTarget as Node | null)) {
      setMediaDragOver(false);
    }
  };

  const handleLaneDrop = (event: ReactDragEvent<HTMLDivElement>) => {
    setMediaDragOver(false);
    if (track.locked) return;
    const raw = event.dataTransfer.getData(MEDIA_DRAG_MIME);
    if (!raw) return;
    event.preventDefault();
    try {
      const asset = JSON.parse(raw) as MediaBinAsset;
      const rect = event.currentTarget.getBoundingClientRect();
      const offsetX = Math.max(0, event.clientX - rect.left);
      const dropTime = Number((offsetX / safeZoom).toFixed(3));
      addBinAssetToTimeline(asset, {
        atTime: dropTime,
        channel: channelNumber,
      });
    } catch {
      // ignore malformed drop payloads
    }
  };

  const handleLanePointerDown = (e: ReactPointerEvent<HTMLDivElement>) => {
    if (e.target !== e.currentTarget || e.button !== 0 || e.altKey) return;
    lanePointerHandledRef.current = true;
    if (toolMode === "select") {
      if (onStartMarquee) {
        onStartMarquee(e, "pointer", channelNumber);
      } else {
        clearSelection();
      }
    }
  };

  const handleLaneMouseDown = (e: ReactMouseEvent<HTMLDivElement>) => {
    if (lanePointerHandledRef.current) {
      lanePointerHandledRef.current = false;
      return;
    }
    if (e.target !== e.currentTarget || e.button !== 0 || e.altKey) return;
    if (toolMode === "select") {
      if (onStartMarquee) {
        onStartMarquee(e, "mouse", channelNumber);
      } else {
        clearSelection();
      }
    }
  };

  return (
    <div
      data-testid={`track-row-${testIdSuffix}`}
      data-track-id={track.id}
      data-track-kind={track.kind}
      data-track-group={audioTrack ? "audio" : "video"}
      data-channel={channelNumber}
      aria-label={`Channel ${channelNumber}`}
      className="flex"
      style={{ width: headerWidth + timelineWidth }}
    >
      {/* Structured Left Track Header Table */}
      <div
        className="sticky left-0 z-30 flex shrink-0 flex-col border-r border-b"
        style={{
          width: headerWidth,
          minHeight: laneHeight,
          backgroundColor: track.hidden
            ? "var(--bg-sunken)"
            : "var(--bg-panel)",
          borderColor: "var(--border-subtle)",
        }}
      >
        <div
          className="flex shrink-0 items-center gap-1 px-1.5"
          style={{ height: baseRowHeight }}
        >
          {/* Aligned Switch Columns: Eye · Mute · Solo · Lock */}
          <div className="flex shrink-0 items-center gap-0.5">
            <SwitchButton
              label={`Hide ${track.name}`}
              title={track.hidden ? `Show ${track.name}` : `Hide ${track.name}`}
              pressed={track.hidden}
              activeColor="var(--text-muted)"
              dimmed={track.hidden}
              icon={
                track.hidden ? (
                  <EyeOff size={12} aria-hidden="true" />
                ) : (
                  <Eye size={12} aria-hidden="true" />
                )
              }
              onClick={() => handleToggleFlag("hidden")}
            />
            <SwitchButton
              label={`Mute ${track.name}`}
              title={track.muted ? `Unmute ${track.name}` : `Mute ${track.name}`}
              pressed={track.muted}
              activeColor="var(--accent-danger)"
              icon={
                track.muted ? (
                  <VolumeX size={12} aria-hidden="true" />
                ) : (
                  <Volume2 size={12} aria-hidden="true" />
                )
              }
              onClick={() => handleToggleFlag("muted")}
            />
            <SwitchButton
              label={`Solo ${track.name}`}
              title={soloed ? `Unsolo ${track.name}` : `Solo ${track.name}`}
              pressed={soloed}
              activeColor="var(--accent-amber)"
              icon={
                <span className="font-mono text-[10px] font-bold leading-none">
                  S
                </span>
              }
              onClick={() => onToggleSolo?.(track.id)}
            />
            <SwitchButton
              label={`Lock ${track.name}`}
              title={track.locked ? `Unlock ${track.name}` : `Lock ${track.name}`}
              pressed={track.locked}
              activeColor="var(--accent-amber)"
              icon={
                track.locked ? (
                  <Lock size={11} aria-hidden="true" />
                ) : (
                  <LockOpen size={11} aria-hidden="true" />
                )
              }
              onClick={() => handleToggleFlag("locked")}
            />
          </div>

          <span
            aria-hidden="true"
            className="mx-0.5 h-5 w-[3px] shrink-0 rounded-[1px]"
            style={{
              backgroundColor: kindTickColor,
              opacity: track.hidden ? 0.3 : 0.95,
            }}
          />

          <span
            data-testid={`track-channel-${testIdSuffix}`}
            aria-label={`Channel ${channelNumber}`}
            className="w-3.5 shrink-0 text-center font-mono text-[10.5px] tabular-nums text-[var(--text-muted)]"
          >
            {channelNumber}
          </span>

          {/* Keyframe disclosure chevron when any clip on track has keyframes */}
          {keyframedClips.length > 0 ? (
            <button
              type="button"
              aria-label={`Toggle keyframes for track ${track.name}`}
              title={
                expandedClip
                  ? "Collapse keyframe lanes"
                  : "Expand keyframe lanes"
              }
              onClick={() =>
                onToggleKeyframeLane((expandedClip ?? keyframedClips[0]).id)
              }
              className="flex h-4 w-4 shrink-0 items-center justify-center rounded-[2px] text-[var(--text-muted)] hover:bg-[var(--bg-surface1)] hover:text-[var(--text-primary)]"
            >
              {expandedClip ? (
                <ChevronDown size={11} aria-hidden="true" />
              ) : (
                <ChevronRight size={11} aria-hidden="true" />
              )}
            </button>
          ) : null}

          {isRenaming ? (
            <input
              ref={renameInputRef}
              type="text"
              aria-label={`Rename ${track.name}`}
              data-testid={`track-rename-input-${track.id}`}
              value={renameDraft}
              onChange={(event) => setRenameDraft(event.target.value)}
              onBlur={commitRename}
              onKeyDown={handleRenameKeyDown}
              className="h-5 min-w-0 flex-1 rounded-[2px] border px-1 text-[11px] font-medium focus-visible:outline-none"
              style={{
                backgroundColor: "var(--bg-sunken)",
                borderColor: "var(--accent-crimson)",
                color: "var(--text-primary)",
              }}
            />
          ) : (
            <span
              data-testid={`track-name-${track.id}`}
              onDoubleClick={() => {
                setRenameDraft(track.name);
                setIsRenaming(true);
              }}
              className="min-w-0 flex-1 cursor-text truncate text-[11.5px] font-medium"
              title={`${track.name} (double-click to rename)`}
              style={{
                color: track.hidden
                  ? "var(--text-muted)"
                  : "var(--text-primary)",
              }}
            >
              {track.name}
            </span>
          )}

          {/* Optional Toggleable Modes Column */}
          {showModes ? (
            <div className="ml-1 flex w-[64px] shrink-0 items-center justify-end border-l border-[var(--border-subtle)] pl-1.5">
              {!audioTrack && primaryClip ? (
                <select
                  aria-label={`Blend mode for ${track.name}`}
                  value={primaryClip.blendMode ?? "normal"}
                  disabled={track.locked || Boolean(primaryClip.locked)}
                  onChange={(e) =>
                    setClipBlend(primaryClip.id, {
                      blendMode: e.target.value as BlendMode,
                    })
                  }
                  className="h-5 w-full rounded-[2px] border border-[var(--border-subtle)] bg-[var(--bg-sunken)] px-1 text-[10px] text-[var(--text-secondary)] outline-none focus:border-[var(--accent-crimson)] disabled:opacity-40"
                >
                  {BLEND_MODES.map((mode) => (
                    <option key={mode} value={mode}>
                      {BLEND_MODE_SHORT[mode]}
                    </option>
                  ))}
                </select>
              ) : (
                <span className="truncate font-mono text-[10px] text-[var(--text-muted)]">
                  {audioTrack ? "Audio" : "—"}
                </span>
              )}
            </div>
          ) : null}
        </div>

        {/* Synchronized Left-Header Keyframe Property Rows */}
        {expandedProperties.length > 0 ? (
          <div
            data-testid={`track-keyframe-header-${track.id}`}
            className="flex flex-col"
            style={{ marginTop: -1 }}
          >
            {expandedProperties.map((property) => (
              <div
                key={property}
                className="flex items-center justify-between border-t px-2 pl-7 text-[10.5px]"
                style={{
                  height: KEYFRAME_LANE_ROW_HEIGHT,
                  backgroundColor: "var(--bg-sunken)",
                  borderColor: "var(--border-subtle)",
                  color: "var(--text-secondary)",
                }}
              >
                <span className="flex min-w-0 items-center gap-1.5 truncate capitalize">
                  <Diamond
                    size={9}
                    fill="var(--accent-amber)"
                    style={{ color: "var(--accent-amber)" }}
                    aria-hidden="true"
                  />
                  <span className="truncate">
                    {property.startsWith("prop.")
                      ? property.slice(5)
                      : property}
                  </span>
                </span>
                <span className="font-mono text-[10px] tabular-nums text-[var(--text-muted)]">
                  {expandedClip?.keyframes?.[property]?.length ?? 0}
                </span>
              </div>
            ))}
          </div>
        ) : null}
      </div>

      {/* Horizontal Multi-Clip Track Lane */}
      <div
        ref={setLaneElement}
        data-testid={`track-lane-${testIdSuffix}`}
        data-channel={channelNumber}
        data-drop-target={activeDropHighlight ? "true" : "false"}
        className={`relative shrink-0 transition-colors ${
          track.locked ? "cursor-not-allowed" : ""
        }`}
        style={{
          width: timelineWidth,
          height: laneHeight,
          backgroundColor: activeDropHighlight
            ? "var(--drop-target-fill)"
            : track.hidden
              ? "var(--bg-crust)"
              : "var(--bg-sunken)",
          borderBottom: "1px solid var(--border-subtle)",
          boxShadow: activeDropHighlight
            ? "inset 0 0 0 1px var(--drop-target-border)"
            : undefined,
          backgroundImage:
            "linear-gradient(to right, var(--timeline-grid-line) 1px, transparent 1px)",
          backgroundSize: `${gridSize}px 100%`,
        }}
        onDragOver={handleLaneDragOver}
        onDragLeave={handleLaneDragLeave}
        onDrop={handleLaneDrop}
        onPointerDown={handleLanePointerDown}
        onMouseDown={handleLaneMouseDown}
      >
        {clips.map((clip) => (
          <ClipBlock
            key={clip.id}
            clip={clip}
            zoom={safeZoom}
            fps={fps}
            allClips={allClips}
            selected={selectedClipIds.includes(clip.id)}
            toolMode={toolMode}
            magnetEnabled={magnetEnabled}
            currentTime={currentTime}
            channelNumber={channelNumber}
            locked={track.locked}
            hidden={track.hidden}
            trackMuted={track.muted}
            dragVisual={dragVisualsByClipId?.[clip.id] ?? null}
            keyframeLaneExpanded={checkKeyframeExpanded(clip)}
            onToggleKeyframeLane={onToggleKeyframeLane}
            onSnapGuideChange={onSnapGuideChange}
            resolveChannelAtClientY={resolveChannelAtClientY}
            onDragChannelHover={onDragChannelHover}
            onStartClipDrag={onStartClipDrag}
          />
        ))}
      </div>
    </div>
  );
});

export default TrackRow;
