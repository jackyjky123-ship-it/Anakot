import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import type { ReactNode } from "react";
import { Eye, Film, Lock, Music, Plus, Volume2, X } from "lucide-react";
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
import {
  TrackRow,
  TRACK_HEADER_MODES_WIDTH,
  TRACK_HEADER_WIDTH,
} from "./TrackRow";

const FALLBACK_TRACK_META: Record<TrackKind, { id: string; name: string }> = {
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
  const setPreviewRange = useEditorStore((s) => s.setPreviewRange);
  const clearPreviewRange = useEditorStore((s) => s.clearPreviewRange);
  const addChannel = useEditorStore((s) => s.addChannel);
  const addVideoTrack = useEditorStore((s) => s.addVideoTrack);
  const addAudioTrack = useEditorStore((s) => s.addAudioTrack);
  const updateMarker = useEditorStore((s) => s.updateMarker);
  const deleteMarker = useEditorStore((s) => s.deleteMarker);
  const withHistory = useEditorStore((s) => s.withHistory);

  const scrollRef = useRef<HTMLDivElement>(null);
  const laneRefs = useRef<Map<string, HTMLDivElement>>(new Map());
  const soloSnapshotRef = useRef<
    Record<string, { hidden: boolean; muted: boolean }> | null
  >(null);

  const [viewportWidth, setViewportWidth] = useState(1000);
  const [snapGuides, setSnapGuides] = useState<number[]>([]);
  const [dragTargetChannel, setDragTargetChannel] = useState<number | null>(
    null
  );
  const [renamingMarkerId, setRenamingMarkerId] = useState<string | null>(null);
  const [trackFilter, setTrackFilter] = useState("");
  const [showModes, setShowModes] = useState(false);
  const [soloTrackId, setSoloTrackId] = useState<string | null>(null);
  const [collapsedKeyframeIds, setCollapsedKeyframeIds] = useState<
    Set<string>
  >(() => new Set());
  const [explicitExpandedKeyframeIds, setExplicitExpandedKeyframeIds] =
    useState<Set<string>>(() => new Set());

  useEffect(() => {
    setSoloTrackId(null);
    soloSnapshotRef.current = null;
  }, [manifest?.id]);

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

  const visibleTracks = useMemo<Track[]>(() => {
    const q = trackFilter.trim().toLowerCase();
    if (!q) return tracks;
    return tracks.filter((track) => {
      if (track.name.toLowerCase().includes(q)) return true;
      return clips.some(
        (clip) =>
          clip.trackId === track.id && clip.name.toLowerCase().includes(q)
      );
    });
  }, [tracks, clips, trackFilter]);

  const markers = useMemo<Marker[]>(() => {
    const raw = manifest?.markers ?? [];
    return [...raw].sort((a, b) => a.time - b.time);
  }, [manifest]);

  const headerWidth = showModes ? TRACK_HEADER_MODES_WIDTH : TRACK_HEADER_WIDTH;
  const safeZoom = Number.isFinite(zoom) && zoom > 0 ? zoom : 60;
  const laneViewportWidth = Math.max(240, viewportWidth - headerWidth);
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

  const handleToggleSolo = useCallback(
    (trackId: string) => {
      if (!manifest) return;
      if (soloTrackId === trackId) {
        const snapshot = soloSnapshotRef.current;
        withHistory((current) => ({
          ...current,
          tracks: current.tracks.map((t) => {
            const saved = snapshot?.[t.id];
            return saved
              ? { ...t, hidden: saved.hidden, muted: saved.muted }
              : { ...t, hidden: false, muted: false };
          }),
        }));
        soloSnapshotRef.current = null;
        setSoloTrackId(null);
        return;
      }

      if (!soloSnapshotRef.current) {
        const snap: Record<string, { hidden: boolean; muted: boolean }> = {};
        for (const t of manifest.tracks) {
          snap[t.id] = { hidden: t.hidden, muted: t.muted };
        }
        soloSnapshotRef.current = snap;
      }
      withHistory((current) => ({
        ...current,
        tracks: current.tracks.map((t) =>
          t.id === trackId
            ? { ...t, hidden: false, muted: false }
            : { ...t, hidden: true, muted: true }
        ),
      }));
      setSoloTrackId(trackId);
    },
    [manifest, soloTrackId, withHistory]
  );

  const handleSnapGuideChange = (guideTime: number | null) => {
    setSnapGuides(guideTime === null ? [] : [guideTime]);
  };

  const resolveChannelAtClientY = useCallback(
    (clientY: number): ChannelHitResult | null => {
      for (const track of visibleTracks) {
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
    [tracks, visibleTracks]
  );

  const registerLaneRef = useCallback(
    (trackId: string) => (el: HTMLDivElement | null) => {
      if (el) laneRefs.current.set(trackId, el);
      else laneRefs.current.delete(trackId);
    },
    []
  );

  const workAreaActive = Boolean(
    manifest?.previewRange?.enabled &&
      manifest.previewRange.end > manifest.previewRange.start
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
        trackFilter={trackFilter}
        onTrackFilterChange={setTrackFilter}
        showModes={showModes}
        onToggleModes={() => setShowModes((prev) => !prev)}
      />

      <div
        ref={scrollRef}
        data-testid="timeline-scroll"
        className="relative flex-1 overflow-auto"
        style={{ backgroundColor: "var(--bg-sunken)" }}
      >
        <div
          className="relative"
          style={{
            width: headerWidth + timelineWidth,
            minWidth: "100%",
          }}
        >
          {/* Sticky Ruler + Aligned Track Column Header */}
          <div className="sticky top-0 z-30 flex">
            <div
              className="sticky left-0 z-40 flex shrink-0 items-center gap-1 border-r border-b px-1.5"
              style={{
                width: headerWidth,
                height: TIME_RULER_HEIGHT,
                backgroundColor: "var(--bg-header)",
                borderColor: "var(--border-subtle)",
              }}
            >
              {/* Aligned column header icons matching TrackRow switches */}
              <div
                className="flex shrink-0 items-center gap-0.5 text-[var(--text-muted)]"
                aria-hidden="true"
              >
                <span className="flex h-[20px] w-[20px] items-center justify-center">
                  <Eye size={11} />
                </span>
                <span className="flex h-[20px] w-[20px] items-center justify-center">
                  <Volume2 size={11} />
                </span>
                <span className="flex h-[20px] w-[20px] items-center justify-center font-mono text-[9.5px] font-bold">
                  S
                </span>
                <span className="flex h-[20px] w-[20px] items-center justify-center">
                  <Lock size={10} />
                </span>
              </div>

              <span
                aria-hidden="true"
                className="mx-0.5 h-3.5 w-px shrink-0"
                style={{ backgroundColor: "var(--border-subtle)" }}
              />

              <span
                className="min-w-0 flex-1 truncate text-[10px] font-semibold uppercase tracking-wider"
                style={{ color: "var(--text-muted)" }}
              >
                Track
              </span>

              <button
                type="button"
                aria-label="Add Channel"
                title="Add Channel"
                data-testid="add-channel-btn"
                disabled={!manifest}
                onClick={() => addChannel()}
                className="flex h-5 w-5 shrink-0 items-center justify-center rounded-[2px] text-[var(--text-secondary)] transition-colors hover:bg-[var(--bg-surface1)] hover:text-[var(--text-primary)] disabled:cursor-not-allowed disabled:opacity-35"
              >
                <Plus size={12} aria-hidden="true" />
              </button>

              {showModes ? (
                <span
                  className="ml-1 w-[64px] shrink-0 border-l pl-1.5 text-[10px] font-semibold uppercase tracking-wider"
                  style={{
                    borderColor: "var(--border-subtle)",
                    color: "var(--text-muted)",
                  }}
                >
                  Mode
                </span>
              ) : null}
            </div>

            <div className="shrink-0" style={{ width: timelineWidth }}>
              <TimeRuler
                zoom={safeZoom}
                duration={rulerDuration}
                contentDuration={duration}
                currentTime={currentTime}
                fps={manifest?.fps ?? 30}
                previewRange={manifest?.previewRange}
                snapGuides={snapGuides}
                markers={markers}
                renamingMarkerId={renamingMarkerId}
                onSeek={setCurrentTime}
                onPreviewRangeChange={
                  manifest
                    ? (start, end, enabled) =>
                        setPreviewRange(start, end, enabled)
                    : undefined
                }
                onPreviewRangeClear={manifest ? clearPreviewRange : undefined}
                onMarkerSeek={setCurrentTime}
                onMarkerRename={(id, name) => updateMarker(id, { name })}
                onMarkerDelete={(id) => deleteMarker(id)}
                onRenameComplete={() => setRenamingMarkerId(null)}
              />
            </div>
          </div>

          {visibleTracks.length > 0 ? (
            visibleTracks.map((track) => {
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
                  headerWidth={headerWidth}
                  showModes={showModes}
                  soloed={soloTrackId === track.id}
                  onToggleSolo={handleToggleSolo}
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
            })
          ) : (
            <div className="flex items-center gap-2 px-4 py-6 text-xs text-[var(--text-muted)]">
              <span>No tracks match “{trackFilter}”.</span>
              <button
                type="button"
                onClick={() => setTrackFilter("")}
                className="text-[var(--accent-crimson-soft)] underline hover:text-white"
              >
                Clear filter
              </button>
            </div>
          )}

          {/* Razor-sharp 1px Playhead Line across tracks */}
          <div
            data-testid="timeline-playhead"
            aria-hidden="true"
            className="pointer-events-none absolute top-0 bottom-0 z-[20]"
            style={{
              left: headerWidth + currentTime * safeZoom,
              width: 1,
              backgroundColor: "var(--accent-crimson)",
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
                left: headerWidth + guide * safeZoom,
                borderLeft: "1px dashed var(--accent-amber)",
                opacity: 0.9,
              }}
            />
          ))}
        </div>
      </div>

      {/* Slim integrated timeline footer: Add Video/Audio Track + Work Area status */}
      <div
        className="flex h-7 shrink-0 items-center justify-between gap-2 border-t px-2"
        style={{
          backgroundColor: "var(--bg-header)",
          borderColor: "var(--border-subtle)",
        }}
      >
        <div className="flex items-center gap-1.5">
          <button
            type="button"
            disabled={!manifest}
            onClick={() => addVideoTrack()}
            className="inline-flex h-5 items-center gap-1 rounded-[var(--radius-sm)] border border-transparent px-1.5 text-[10.5px] font-medium text-[var(--text-secondary)] transition-colors hover:border-[var(--border-subtle)] hover:bg-[var(--bg-surface)] hover:text-[var(--text-primary)] disabled:opacity-35"
          >
            <Film className="h-3 w-3" aria-hidden="true" />
            <span>+ Add Video Track</span>
          </button>
          <button
            type="button"
            disabled={!manifest}
            onClick={() => addAudioTrack()}
            className="inline-flex h-5 items-center gap-1 rounded-[var(--radius-sm)] border border-transparent px-1.5 text-[10.5px] font-medium text-[var(--text-secondary)] transition-colors hover:border-[var(--border-subtle)] hover:bg-[var(--bg-surface)] hover:text-[var(--text-primary)] disabled:opacity-35"
          >
            <Music className="h-3 w-3" aria-hidden="true" />
            <span>+ Add Audio Track</span>
          </button>
        </div>

        <div className="flex items-center gap-2 font-mono text-[10px] text-[var(--text-muted)]">
          {workAreaActive ? (
            <button
              type="button"
              onClick={() => clearPreviewRange()}
              className="inline-flex items-center gap-1 rounded-[2px] border border-[var(--border-crimson)] bg-[rgba(217,38,75,0.14)] px-1.5 py-0.5 text-[10px] text-[var(--accent-crimson-soft)] hover:text-white"
              title="Clear Work Area preview range"
            >
              <span>
                Work Area {manifest?.previewRange?.start}f–
                {manifest?.previewRange?.end}f
              </span>
              <X className="h-2.5 w-2.5" aria-hidden="true" />
            </button>
          ) : null}
          <span>
            {visibleTracks.length}/{tracks.length} tracks · {clips.length} clips
          </span>
        </div>
      </div>

      {footer}
    </section>
  );
}

export default TimelinePanel;
