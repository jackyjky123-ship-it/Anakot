import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import type { ReactNode } from "react";
import { Film, Music, Plus } from "lucide-react";
import { channelOfTrack } from "../../engine/normalizeManifest";
import { useEditorStore } from "../../store/useEditorStore";
import {
  TRACK_KIND_ORDER,
  type Clip,
  type Marker,
  type Track,
  type TrackKind,
} from "../../types/project";
import type { ChannelHitResult } from "./ClipBlock";
import { getKeyframedProperties } from "./KeyframeLane";
import { TimeRuler, TIME_RULER_HEIGHT } from "./TimeRuler";
import { TimelineToolbar } from "./TimelineToolbar";
import { TrackRow, TRACK_HEADER_WIDTH } from "./TrackRow";

const FALLBACK_TRACK_META: Record<
  TrackKind,
  { id: string; name: string }
> = {
  motion_gfx: { id: "track-motion", name: "Motion GFX" },
  b_cut: { id: "track-bcut", name: "B-Cut" },
  a_cut: { id: "track-acut", name: "A-Cut" },
  voice: { id: "track-voice", name: "Voice" },
  channel: { id: "track-channel", name: "Channel" },
};

function createFallbackTracks(): Track[] {
  return TRACK_KIND_ORDER.map((kind, order) => {
    const meta = FALLBACK_TRACK_META[kind];
    return {
      id: meta.id,
      kind,
      name: meta.name,
      muted: false,
      hidden: false,
      locked: false,
      order,
      channel: TRACK_KIND_ORDER.length - order,
    };
  });
}

function formatPlayheadTime(time: number): string {
  if (!Number.isFinite(time) || time < 0) return "00:00.00";
  const minutes = Math.floor(time / 60);
  const seconds = time - minutes * 60;
  return `${String(minutes).padStart(2, "0")}:${seconds
    .toFixed(2)
    .padStart(5, "0")}`;
}

export interface TimelinePanelProps {
  onOpenSpeech?: () => void;
  onOpenTemplates?: () => void;
  footer?: ReactNode;
  className?: string;
}

export function TimelinePanel({
  onOpenSpeech,
  onOpenTemplates,
  footer,
  className,
}: TimelinePanelProps) {
  const manifest = useEditorStore((s) => s.manifest);
  const duration = useEditorStore((s) => s.duration);
  const currentTime = useEditorStore((s) => s.currentTime);
  const zoom = useEditorStore((s) => s.zoom);
  const toolMode = useEditorStore((s) => s.toolMode);
  const magnetEnabled = useEditorStore((s) => s.magnetEnabled);
  const showKeyframes = useEditorStore((s) => s.showKeyframes);
  const selectedClipIds = useEditorStore((s) => s.selectedClipIds);
  const setCurrentTime = useEditorStore((s) => s.setCurrentTime);
  const addChannel = useEditorStore((s) => s.addChannel);
  const addVideoTrack = useEditorStore((s) => s.addVideoTrack);
  const addAudioTrack = useEditorStore((s) => s.addAudioTrack);
  const updateMarker = useEditorStore((s) => s.updateMarker);
  const deleteMarker = useEditorStore((s) => s.deleteMarker);

  const scrollRef = useRef<HTMLDivElement>(null);
  const laneRefs = useRef<Map<string, HTMLDivElement>>(new Map());
  const [viewportWidth, setViewportWidth] = useState(1000);
  const [snapGuides, setSnapGuides] = useState<number[]>([]);
  const [dragTargetChannel, setDragTargetChannel] = useState<number | null>(
    null
  );
  const [renamingMarkerId, setRenamingMarkerId] = useState<string | null>(null);
  const [collapsedKeyframeIds, setCollapsedKeyframeIds] = useState<
    Set<string>
  >(() => new Set());
  const [explicitExpandedKeyframeIds, setExplicitExpandedKeyframeIds] =
    useState<Set<string>>(() => new Set());

  useEffect(() => {
    const el = scrollRef.current;
    const update = () => {
      const width = el?.clientWidth ?? 0;
      if (width > 0) setViewportWidth(width);
    };
    update();
    let observer: ResizeObserver | null = null;
    if (typeof ResizeObserver !== "undefined" && el) {
      observer = new ResizeObserver(update);
      observer.observe(el);
    } else if (typeof window !== "undefined") {
      window.addEventListener("resize", update);
    }
    return () => {
      if (observer) {
        observer.disconnect();
      } else if (typeof window !== "undefined") {
        window.removeEventListener("resize", update);
      }
    };
  }, []);

  const clips = useMemo<Clip[]>(() => manifest?.clips ?? [], [manifest]);

  const tracks = useMemo<Track[]>(() => {
    if (manifest && manifest.tracks.length > 0) {
      return [...manifest.tracks].sort((a, b) => a.order - b.order);
    }
    return createFallbackTracks();
  }, [manifest]);

  const markers = useMemo<Marker[]>(() => {
    const raw = manifest?.markers ?? [];
    return [...raw].sort((a, b) => a.time - b.time);
  }, [manifest]);

  const safeZoom = Number.isFinite(zoom) && zoom > 0 ? zoom : 60;
  const laneViewportWidth = Math.max(240, viewportWidth - TRACK_HEADER_WIDTH);
  const contentSeconds = Math.max(duration, currentTime, 1) + 2;
  const timelineWidth = Math.max(
    Math.ceil(contentSeconds * safeZoom),
    laneViewportWidth
  );
  const rulerDuration = timelineWidth / safeZoom;

  const isKeyframeLaneExpanded = (clip: Clip): boolean => {
    if (!showKeyframes) return false;
    if (getKeyframedProperties(clip).length === 0) return false;
    if (collapsedKeyframeIds.has(clip.id)) return false;
    return (
      selectedClipIds.includes(clip.id) ||
      explicitExpandedKeyframeIds.has(clip.id)
    );
  };

  const handleToggleKeyframeLane = (clipId: string) => {
    const clip = clips.find((candidate) => candidate.id === clipId);
    const expanded = clip ? isKeyframeLaneExpanded(clip) : false;

    setCollapsedKeyframeIds((prev) => {
      const next = new Set(prev);
      if (expanded) next.add(clipId);
      else next.delete(clipId);
      return next;
    });
    setExplicitExpandedKeyframeIds((prev) => {
      const next = new Set(prev);
      if (expanded) next.delete(clipId);
      else next.add(clipId);
      return next;
    });
  };

  const handleSnapGuideChange = (guideTime: number | null) => {
    setSnapGuides(guideTime === null ? [] : [guideTime]);
  };

  const resolveChannelAtClientY = useCallback(
    (clientY: number): ChannelHitResult | null => {
      for (const track of tracks) {
        const el = laneRefs.current.get(track.id);
        if (!el) continue;
        const rect = el.getBoundingClientRect();
        if (rect.height <= 0) continue;
        if (clientY >= rect.top && clientY <= rect.bottom) {
          return {
            channel: channelOfTrack(track, tracks),
            locked: track.locked,
          };
        }
      }
      return null;
    },
    [tracks]
  );

  const registerLaneRef = useCallback(
    (trackId: string) => (el: HTMLDivElement | null) => {
      if (el) laneRefs.current.set(trackId, el);
      else laneRefs.current.delete(trackId);
    },
    []
  );

  return (
    <section
      aria-label="Timeline"
      data-testid="timeline-panel"
      className={`flex h-full min-h-[180px] w-full flex-col overflow-hidden ${
        className ?? ""
      }`}
      style={{
        backgroundColor: "var(--bg-panel)",
      }}
    >
      <TimelineToolbar
        onOpenSpeech={onOpenSpeech}
        onOpenTemplates={onOpenTemplates}
        onRequestRenameMarker={(markerId) => setRenamingMarkerId(markerId)}
        viewportWidth={laneViewportWidth}
      />

      <div
        ref={scrollRef}
        data-testid="timeline-scroll"
        className="relative flex-1 overflow-auto"
        style={{ backgroundColor: "rgba(17, 17, 27, 0.72)" }}
      >
        <div
          className="relative"
          style={{
            width: TRACK_HEADER_WIDTH + timelineWidth,
            minWidth: "100%",
          }}
        >
          <div className="flex">
            <div
              className="sticky left-0 z-30 flex shrink-0 items-center justify-between gap-1 border-r border-b px-2"
              style={{
                width: TRACK_HEADER_WIDTH,
                height: TIME_RULER_HEIGHT,
                backgroundColor: "rgba(24, 24, 37, 0.92)",
                borderColor: "var(--border-subtle)",
              }}
            >
              <div className="flex min-w-0 items-center gap-1">
                <span
                  className="truncate text-xs font-semibold"
                  style={{ color: "var(--text-muted)" }}
                >
                  Timeline
                </span>
                <button
                  type="button"
                  aria-label="Add Channel"
                  title="Add Channel"
                  data-testid="add-channel-btn"
                  disabled={!manifest}
                  onClick={() => addChannel()}
                  className="flex h-[var(--control-sm)] w-[var(--control-sm)] shrink-0 items-center justify-center rounded-[3px] transition-colors hover:bg-[var(--bg-elevated)] hover:text-[var(--text-primary)] disabled:cursor-not-allowed disabled:opacity-40"
                  style={{ color: "var(--text-secondary)" }}
                >
                  <Plus size={12} aria-hidden="true" />
                </button>
              </div>
              <span
                className="shrink-0 tabular-nums text-[11px]"
                style={{
                  color: "var(--accent-amber)",
                  fontFamily: "var(--font-mono)",
                }}
              >
                {formatPlayheadTime(currentTime)}
              </span>
            </div>
            <div className="shrink-0" style={{ width: timelineWidth }}>
              <TimeRuler
                zoom={safeZoom}
                duration={rulerDuration}
                currentTime={currentTime}
                fps={manifest?.fps ?? 30}
                snapGuides={snapGuides}
                markers={markers}
                renamingMarkerId={renamingMarkerId}
                onSeek={setCurrentTime}
                onMarkerSeek={setCurrentTime}
                onMarkerRename={(id, name) => updateMarker(id, { name })}
                onMarkerDelete={(id) => deleteMarker(id)}
                onRenameComplete={() => setRenamingMarkerId(null)}
              />
            </div>
          </div>

          {tracks.map((track) => {
            const channelNumber = channelOfTrack(track, tracks);
            return (
              <TrackRow
                key={track.id}
                track={track}
                channelNumber={channelNumber}
                clips={clips.filter((clip) => clip.trackId === track.id)}
                allClips={clips}
                zoom={safeZoom}
                timelineWidth={timelineWidth}
                selectedClipIds={selectedClipIds}
                toolMode={toolMode}
                magnetEnabled={magnetEnabled}
                currentTime={currentTime}
                isDropTarget={dragTargetChannel === channelNumber}
                laneRef={registerLaneRef(track.id)}
                isKeyframeLaneExpanded={isKeyframeLaneExpanded}
                onToggleKeyframeLane={handleToggleKeyframeLane}
                onSnapGuideChange={handleSnapGuideChange}
                resolveChannelAtClientY={resolveChannelAtClientY}
                onDragChannelHover={setDragTargetChannel}
              />
            );
          })}

          <div
            data-testid="timeline-playhead"
            aria-hidden="true"
            className="pointer-events-none absolute top-0 bottom-0 z-[20]"
            style={{
              left: TRACK_HEADER_WIDTH + currentTime * safeZoom,
              width: 2,
              backgroundColor: "var(--accent-crimson)",
              boxShadow: "0 0 8px rgba(225, 29, 72, 0.7)",
            }}
          />

          {snapGuides.map((guide, index) => (
            <div
              key={`snap-guide-${guide}-${index}`}
              data-testid="timeline-snap-guide"
              data-snap-guide={guide}
              aria-hidden="true"
              className="pointer-events-none absolute top-0 bottom-0 z-[19]"
              style={{
                left: TRACK_HEADER_WIDTH + guide * safeZoom,
                borderLeft: "1px dashed var(--accent-crimson-soft)",
                opacity: 0.95,
              }}
            />
          ))}
        </div>
      </div>

      {/* Add Video / Audio Track bar */}
      <div
        className="glass-header flex shrink-0 items-center gap-2 border-t px-2.5 py-1"
        style={{ borderColor: "var(--border-subtle)" }}
      >
        <button
          type="button"
          disabled={!manifest}
          onClick={() => addVideoTrack()}
          className="glass-pill inline-flex h-6 items-center gap-1 rounded-[var(--radius-sm)] px-2 text-[11px] font-medium text-[var(--text-secondary)] hover:text-[var(--text-primary)] disabled:opacity-40"
        >
          <Film className="h-3 w-3" aria-hidden="true" />
          <span>+ Add Video Track</span>
        </button>
        <button
          type="button"
          disabled={!manifest}
          onClick={() => addAudioTrack()}
          className="glass-pill inline-flex h-6 items-center gap-1 rounded-[var(--radius-sm)] px-2 text-[11px] font-medium text-[var(--text-secondary)] hover:text-[var(--text-primary)] disabled:opacity-40"
        >
          <Music className="h-3 w-3" aria-hidden="true" />
          <span>+ Add Audio Track</span>
        </button>
      </div>

      {footer}
    </section>
  );
}

export default TimelinePanel;
