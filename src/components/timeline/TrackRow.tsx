import { useEffect, useRef, useState } from "react";
import type {
  CSSProperties,
  DragEvent as ReactDragEvent,
  KeyboardEvent as ReactKeyboardEvent,
  ReactNode,
} from "react";
import {
  Check,
  Lock,
  LockOpen,
  Volume2,
  VolumeX,
} from "lucide-react";
import {
  useEditorStore,
  type MediaBinAsset,
} from "../../store/useEditorStore";
import { MEDIA_DRAG_MIME } from "../media/MediaBinTab";
import type { Clip, ToolMode, Track } from "../../types/project";
import {
  CLIP_HEIGHT,
  ClipBlock,
  TRACK_COLOR_VAR,
  TRACK_LANE_PADDING,
  type ChannelHitResult,
} from "./ClipBlock";
import { getKeyframeLaneHeight } from "./KeyframeLane";
import { computeTickInterval } from "./TimeRuler";

export const TRACK_HEADER_WIDTH = 152;

type TrackFlag = "muted" | "hidden" | "locked";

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

interface FlagButtonProps {
  label: string;
  pressed: boolean;
  activeColor: string;
  icon: ReactNode;
  onClick: () => void;
}

function FlagButton({
  label,
  pressed,
  activeColor,
  icon,
  onClick,
}: FlagButtonProps) {
  return (
    <button
      type="button"
      aria-label={label}
      title={label}
      aria-pressed={pressed}
      onClick={onClick}
      className="flex h-[var(--control-sm)] w-[var(--control-sm)] shrink-0 items-center justify-center rounded-[3px] bg-[var(--flag-bg)] text-[var(--flag-color)] transition-colors hover:bg-[var(--bg-elevated)] hover:text-[var(--text-primary)]"
      style={{
        "--flag-bg": pressed
          ? `color-mix(in srgb, ${activeColor} 16%, transparent)`
          : "transparent",
        "--flag-color": pressed ? activeColor : "var(--text-muted)",
      } as CSSProperties}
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
  timelineWidth: number;
  selectedClipIds: string[];
  toolMode: ToolMode;
  magnetEnabled: boolean;
  currentTime: number;
  isDropTarget?: boolean;
  laneRef?: (el: HTMLDivElement | null) => void;
  isKeyframeLaneExpanded: (clip: Clip) => boolean;
  onToggleKeyframeLane: (clipId: string) => void;
  onSnapGuideChange?: (guideTime: number | null) => void;
  resolveChannelAtClientY?: (clientY: number) => ChannelHitResult | null;
  onDragChannelHover?: (channel: number | null) => void;
}

export function TrackRow({
  track,
  channelNumber,
  clips,
  allClips,
  zoom,
  timelineWidth,
  selectedClipIds,
  toolMode,
  magnetEnabled,
  currentTime,
  isDropTarget = false,
  laneRef,
  isKeyframeLaneExpanded,
  onToggleKeyframeLane,
  onSnapGuideChange,
  resolveChannelAtClientY,
  onDragChannelHover,
}: TrackRowProps) {
  const withHistory = useEditorStore((s) => s.withHistory);
  const clearSelection = useEditorStore((s) => s.clearSelection);
  const renameTrack = useEditorStore((s) => s.renameTrack);
  const addBinAssetToTimeline = useEditorStore((s) => s.addBinAssetToTimeline);

  const [isRenaming, setIsRenaming] = useState(false);
  const [renameDraft, setRenameDraft] = useState(track.name);
  const [mediaDragOver, setMediaDragOver] = useState(false);
  const renameInputRef = useRef<HTMLInputElement | null>(null);

  useEffect(() => {
    if (!isRenaming) return;
    const input = renameInputRef.current;
    if (input) {
      input.focus();
      input.select();
    }
  }, [isRenaming]);

  const safeZoom = Number.isFinite(zoom) && zoom > 0 ? zoom : 60;
  const testIdSuffix = track.kind === "channel" ? track.id : track.kind;
  const kindTickColor = TRACK_COLOR_VAR[track.kind] ?? "var(--text-secondary)";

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

  const maxLaneExtra = clips.reduce((max, clip) => {
    if (!isKeyframeLaneExpanded(clip)) return max;
    return Math.max(max, getKeyframeLaneHeight(clip));
  }, 0);
  const laneHeight = TRACK_LANE_PADDING * 2 + CLIP_HEIGHT + maxLaneExtra;
  const gridSize = Math.max(8, computeTickInterval(safeZoom) * safeZoom);
  const activeDropHighlight = (isDropTarget || mediaDragOver) && !track.locked;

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

  return (
    <div
      data-testid={`track-row-${testIdSuffix}`}
      data-track-id={track.id}
      data-track-kind={track.kind}
      data-channel={channelNumber}
      aria-label={`Channel ${channelNumber}`}
      className="flex"
      style={{ width: TRACK_HEADER_WIDTH + timelineWidth }}
    >
      <div
        className="sticky left-0 z-30 flex shrink-0 items-center gap-1 border-r pr-1.5 pl-1"
        style={{
          width: TRACK_HEADER_WIDTH,
          backgroundColor: track.hidden
            ? "rgba(17, 17, 27, 0.85)"
            : "rgba(24, 24, 37, 0.90)",
          borderColor: "var(--border-subtle)",
          borderBottom: "1px solid var(--border-subtle)",
        }}
      >
        <span
          aria-hidden="true"
          className="h-5 w-[3px] shrink-0 rounded-full"
          style={{
            backgroundColor: kindTickColor,
            opacity: track.hidden ? 0.35 : 0.9,
          }}
        />
        <span
          data-testid={`track-channel-${testIdSuffix}`}
          aria-label={`Channel ${channelNumber}`}
          className="w-3.5 shrink-0 text-center font-mono text-[11px] tabular-nums text-[var(--text-muted)]"
        >
          {channelNumber}
        </span>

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
            className="h-4 min-w-0 flex-1 rounded-[2px] border px-1 text-[11px] font-medium focus-visible:outline-none"
            style={{
              backgroundColor: "var(--bg-canvas)",
              borderColor: "var(--accent-amber)",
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
            className="min-w-0 flex-1 cursor-text truncate text-[11px] font-medium"
            title={`${track.name} (double-click to rename)`}
            style={{
              color: track.hidden ? "var(--text-muted)" : "var(--text-primary)",
            }}
          >
            {track.name}
          </span>
        )}

        <div className="flex shrink-0 items-center gap-0.5">
          <button
            type="button"
            aria-label={`Hide ${track.name}`}
            title={track.hidden ? `Show ${track.name}` : `Hide ${track.name}`}
            aria-pressed={track.hidden}
            onClick={() => handleToggleFlag("hidden")}
            className={[
              "flex h-[var(--control-sm)] w-[var(--control-sm)] shrink-0 items-center justify-center rounded-[3px] border transition-colors",
              track.hidden
                ? "border-[var(--border-subtle)] bg-transparent text-[var(--text-muted)] hover:border-[var(--border-strong)] hover:bg-[var(--bg-elevated)] hover:text-[var(--text-primary)]"
                : "border-[var(--accent-blue)] bg-[var(--accent-blue)] text-white hover:border-[var(--accent-blue-hover)] hover:bg-[var(--accent-blue-hover)]",
            ].join(" ")}
          >
            {track.hidden ? null : (
              <Check size={12} strokeWidth={3} aria-hidden="true" />
            )}
          </button>
          <FlagButton
            label={`Lock ${track.name}`}
            pressed={track.locked}
            activeColor="var(--accent-amber)"
            icon={
              track.locked ? (
                <Lock size={12} aria-hidden="true" />
              ) : (
                <LockOpen size={12} aria-hidden="true" />
              )
            }
            onClick={() => handleToggleFlag("locked")}
          />
          <FlagButton
            label={`Mute ${track.name}`}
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
        </div>
      </div>

      <div
        ref={laneRef}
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
            ? "rgba(225, 29, 72, 0.16)"
            : track.hidden
              ? "rgba(17, 17, 27, 0.80)"
              : "rgba(24, 24, 37, 0.56)",
          borderBottom: "1px solid var(--border-subtle)",
          boxShadow: activeDropHighlight
            ? "inset 0 0 0 1.5px var(--accent-crimson)"
            : undefined,
          backgroundImage:
            "linear-gradient(to right, rgba(205, 214, 244, 0.05) 1px, transparent 1px)",
          backgroundSize: `${gridSize}px 100%`,
        }}
        onDragOver={handleLaneDragOver}
        onDragLeave={handleLaneDragLeave}
        onDrop={handleLaneDrop}
        onMouseDown={(e) => {
          if (e.target === e.currentTarget && toolMode === "select") {
            clearSelection();
          }
        }}
      >
        {clips.map((clip) => (
          <ClipBlock
            key={clip.id}
            clip={clip}
            zoom={safeZoom}
            allClips={allClips}
            selected={selectedClipIds.includes(clip.id)}
            toolMode={toolMode}
            magnetEnabled={magnetEnabled}
            currentTime={currentTime}
            channelNumber={channelNumber}
            locked={track.locked}
            hidden={track.hidden}
            trackMuted={track.muted}
            keyframeLaneExpanded={isKeyframeLaneExpanded(clip)}
            onToggleKeyframeLane={onToggleKeyframeLane}
            onSnapGuideChange={onSnapGuideChange}
            resolveChannelAtClientY={resolveChannelAtClientY}
            onDragChannelHover={onDragChannelHover}
          />
        ))}
      </div>
    </div>
  );
}

export default TrackRow;
