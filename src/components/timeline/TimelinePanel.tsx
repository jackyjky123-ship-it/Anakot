import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import type {
  MouseEvent as ReactMouseEvent,
  PointerEvent as ReactPointerEvent,
  ReactNode,
} from "react";
import { Eye, Film, Lock, Music, Plus, Volume2, X } from "lucide-react";
import { pixelThresholdToSeconds } from "../../engine/magnet";
import { channelOfTrack } from "../../engine/normalizeManifest";
import {
  computeCursorAnchoredZoom,
  computeDragPreview,
  hitTestMarqueeClips,
  isAudioTrack,
  type DragPreviewResult,
} from "../../engine/timelineDrag";
import { getCurrentTime } from "../../lib/playbackClock";
import { useEditorStore } from "../../store/useEditorStore";
import {
  TRACK_KIND_ORDER,
  type Clip,
  type Marker,
  type Track,
  type TrackKind,
} from "../../types/project";
import {
  CLIP_HEIGHT,
  TRACK_LANE_PADDING,
  type ChannelHitResult,
  type ClipDragVisual,
  type StartClipDragParams,
} from "./ClipBlock";
import { getKeyframedProperties } from "./KeyframeLane";
import { PlayheadOverlay } from "./PlayheadOverlay";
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

const SNAP_PIXEL_THRESHOLD = 8;
const EDGE_SCROLL_MARGIN_PX = 36;
const EDGE_SCROLL_MAX_SPEED_PX = 16;
const BASE_ROW_HEIGHT = CLIP_HEIGHT + TRACK_LANE_PADDING * 2;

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

function sameStringArray(a: readonly string[], b: readonly string[]): boolean {
  if (a.length !== b.length) return false;
  for (let i = 0; i < a.length; i += 1) {
    if (a[i] !== b[i]) return false;
  }
  return true;
}

interface MarqueeBoxState {
  left: number;
  top: number;
  width: number;
  height: number;
}

interface ActiveDragVisualState {
  anchorClipId: string;
  preview: DragPreviewResult;
  visualsByClipId: Record<string, ClipDragVisual>;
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
  // Intentionally do NOT subscribe to `currentTime` here so 60fps playback
  // ticks cause 0 React re-renders of TimelinePanel, TrackRow, and ClipBlock.
  const manifest = useEditorStore((s) => s.manifest);
  const duration = useEditorStore((s) => s.duration);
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
  const contentRef = useRef<HTMLDivElement>(null);
  const laneRefs = useRef<Map<string, HTMLDivElement>>(new Map());
  const soloSnapshotRef = useRef<
    Record<string, { hidden: boolean; muted: boolean }> | null
  >(null);
  const activeCleanupRef = useRef<(() => void) | null>(null);
  const panPointerHandledRef = useRef(false);

  const [viewportWidth, setViewportWidth] = useState(1000);
  const [snapGuides, setSnapGuides] = useState<number[]>([]);
  const [dragTargetChannel, setDragTargetChannel] = useState<number | null>(
    null
  );
  const [activeDrag, setActiveDrag] = useState<ActiveDragVisualState | null>(
    null
  );
  const [marqueeBox, setMarqueeBox] = useState<MarqueeBoxState | null>(null);
  const [isPanning, setIsPanning] = useState(false);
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
    return () => {
      activeCleanupRef.current?.();
      activeCleanupRef.current = null;
    };
  }, []);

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

  // Partition into Remotion Studio layout: Video/visual tracks UP, Audio/voice tracks DOWN.
  const { videoTracks, audioTracks, orderedVisibleTracks } = useMemo(() => {
    const videos: Track[] = [];
    const audios: Track[] = [];
    for (const track of visibleTracks) {
      if (isAudioTrack(track, clips)) {
        audios.push(track);
      } else {
        videos.push(track);
      }
    }
    return {
      videoTracks: videos,
      audioTracks: audios,
      orderedVisibleTracks: [...videos, ...audios],
    };
  }, [visibleTracks, clips]);

  const clipsByTrackId = useMemo(() => {
    const map = new Map<string, Clip[]>();
    for (const clip of clips) {
      const list = map.get(clip.trackId);
      if (list) list.push(clip);
      else map.set(clip.trackId, [clip]);
    }
    return map;
  }, [clips]);

  const emptyClipList = useMemo<Clip[]>(() => [], []);

  const markers = useMemo<Marker[]>(() => {
    const raw = manifest?.markers ?? [];
    return [...raw].sort((a, b) => a.time - b.time);
  }, [manifest]);

  const headerWidth = showModes ? TRACK_HEADER_MODES_WIDTH : TRACK_HEADER_WIDTH;
  const safeZoom = Number.isFinite(zoom) && zoom > 0 ? zoom : 60;
  const fps =
    manifest && Number.isFinite(manifest.fps) && manifest.fps > 0
      ? manifest.fps
      : 30;
  const laneViewportWidth = Math.max(240, viewportWidth - headerWidth);
  const contentSeconds = Math.max(duration, 1) + 2;
  const timelineWidth = Math.max(
    Math.ceil(contentSeconds * safeZoom),
    laneViewportWidth
  );
  const rulerDuration = timelineWidth / safeZoom;

  // Non-passive wheel listener for Ctrl/Cmd+Wheel cursor-anchored zoom & Shift+Wheel horizontal scroll.
  useEffect(() => {
    const scrollEl = scrollRef.current;
    if (!scrollEl) return;

    const handleWheel = (e: WheelEvent) => {
      if (e.ctrlKey || e.metaKey) {
        e.preventDefault();
        const rect = scrollEl.getBoundingClientRect();
        const cursorOffsetPx = Math.max(0, e.clientX - rect.left - headerWidth);
        const factor = e.deltaY < 0 ? 1.15 : 1 / 1.15;
        const state = useEditorStore.getState();
        const result = computeCursorAnchoredZoom({
          currentZoom: state.zoom,
          nextZoom: state.zoom * factor,
          scrollLeft: scrollEl.scrollLeft,
          cursorOffsetPx,
        });
        state.setZoom(result.zoom);
        scrollEl.scrollLeft = result.scrollLeft;
        return;
      }

      if (e.shiftKey) {
        e.preventDefault();
        const delta =
          Math.abs(e.deltaY) >= Math.abs(e.deltaX) ? e.deltaY : e.deltaX;
        scrollEl.scrollLeft = Math.max(0, scrollEl.scrollLeft + delta);
      }
    };

    scrollEl.addEventListener("wheel", handleWheel, { passive: false });
    return () => {
      scrollEl.removeEventListener("wheel", handleWheel);
    };
  }, [headerWidth]);

  const expandedKeyframeClipIds = useMemo(() => {
    const set = new Set<string>();
    if (!showKeyframes) return set;
    for (const clip of clips) {
      if (getKeyframedProperties(clip).length === 0) continue;
      if (collapsedKeyframeIds.has(clip.id)) continue;
      if (
        selectedClipIds.includes(clip.id) ||
        explicitExpandedKeyframeIds.has(clip.id)
      ) {
        set.add(clip.id);
      }
    }
    return set;
  }, [
    showKeyframes,
    clips,
    selectedClipIds,
    collapsedKeyframeIds,
    explicitExpandedKeyframeIds,
  ]);

  const handleToggleKeyframeLane = useCallback(
    (clipId: string) => {
      const expanded = expandedKeyframeClipIds.has(clipId);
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
    },
    [expandedKeyframeClipIds]
  );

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

  const handleSnapGuideChange = useCallback((guideTime: number | null) => {
    setSnapGuides(guideTime === null ? [] : [guideTime]);
  }, []);

  const resolveChannelAtClientY = useCallback(
    (clientY: number): ChannelHitResult | null => {
      for (const track of orderedVisibleTracks) {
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
    [tracks, orderedVisibleTracks]
  );

  const registerLaneRef = useCallback(
    (trackId: string, el: HTMLDivElement | null) => {
      if (el) laneRefs.current.set(trackId, el);
      else laneRefs.current.delete(trackId);
    },
    []
  );

  const handleRequestRenameMarker = useCallback((markerId: string) => {
    setRenamingMarkerId(markerId);
  }, []);

  const handleToggleModes = useCallback(() => {
    setShowModes((prev) => !prev);
  }, []);

  const handlePreviewRangeChange = useMemo(() => {
    if (!manifest) return undefined;
    return (start: number, end: number, enabled?: boolean) =>
      setPreviewRange(start, end, enabled);
  }, [manifest, setPreviewRange]);

  const handleMarkerRename = useCallback(
    (id: string, name: string) => updateMarker(id, { name }),
    [updateMarker]
  );

  const handleRenameComplete = useCallback(() => {
    setRenamingMarkerId(null);
  }, []);

  // Middle-mouse drag or Alt+Left-drag smooth timeline panning.
  const handleScrollAreaPanStart = useCallback(
    (
      e: ReactPointerEvent<HTMLDivElement> | ReactMouseEvent<HTMLDivElement>,
      mode: "pointer" | "mouse"
    ) => {
      if (mode === "pointer") {
        const isMiddle = e.button === 1;
        const isAltLeft = e.button === 0 && e.altKey;
        if (!isMiddle && !isAltLeft) return;
        panPointerHandledRef.current = true;
      } else if (panPointerHandledRef.current) {
        panPointerHandledRef.current = false;
        return;
      }

      const isMiddle = e.button === 1;
      const isAltLeft = e.button === 0 && e.altKey;
      if (!isMiddle && !isAltLeft) return;
      const scrollEl = scrollRef.current;
      if (!scrollEl) return;

      activeCleanupRef.current?.();
      e.preventDefault();
      e.stopPropagation();

      const startX = e.clientX;
      const startY = e.clientY;
      const startScrollLeft = scrollEl.scrollLeft;
      const startScrollTop = scrollEl.scrollTop;
      setIsPanning(true);

      let rafId: number | null = null;
      let pendingPoint: { x: number; y: number } | null = null;

      const applyPan = (x: number, y: number) => {
        scrollEl.scrollLeft = Math.max(0, startScrollLeft - (x - startX));
        scrollEl.scrollTop = Math.max(0, startScrollTop - (y - startY));
      };

      const flushPan = () => {
        rafId = null;
        if (pendingPoint) {
          const pt = pendingPoint;
          pendingPoint = null;
          applyPan(pt.x, pt.y);
          if (typeof window.requestAnimationFrame === "function") {
            rafId = window.requestAnimationFrame(flushPan);
          }
        }
      };

      const onMove = (ev: MouseEvent) => {
        if (rafId === null) {
          applyPan(ev.clientX, ev.clientY);
          if (typeof window.requestAnimationFrame === "function") {
            rafId = window.requestAnimationFrame(flushPan);
          }
        } else {
          pendingPoint = { x: ev.clientX, y: ev.clientY };
        }
      };

      const finish = () => {
        activeCleanupRef.current = null;
        if (rafId !== null && typeof window.cancelAnimationFrame === "function") {
          window.cancelAnimationFrame(rafId);
          rafId = null;
        }
        setIsPanning(false);
        if (mode === "pointer") {
          window.removeEventListener("pointermove", onMove);
          window.removeEventListener("pointerup", finish);
          window.removeEventListener("pointercancel", finish);
        } else {
          window.removeEventListener("mousemove", onMove);
          window.removeEventListener("mouseup", finish);
        }
        window.removeEventListener("blur", finish);
      };

      activeCleanupRef.current = finish;

      if (mode === "pointer") {
        window.addEventListener("pointermove", onMove);
        window.addEventListener("pointerup", finish);
        window.addEventListener("pointercancel", finish);
      } else {
        window.addEventListener("mousemove", onMove);
        window.addEventListener("mouseup", finish);
      }
      window.addEventListener("blur", finish);
    },
    []
  );

  // Unified pointer-captured rAF multi-clip X/Y drag controller with live neighbor push/auto/overwrite preview.
  const handleStartClipDrag = useCallback(
    (params: StartClipDragParams) => {
      activeCleanupRef.current?.();

      const store = useEditorStore.getState();
      const baseManifest = store.manifest;
      if (!baseManifest) return;

      const selectedAtStart = store.selectedClipIds.includes(params.clip.id)
        ? [...store.selectedClipIds]
        : [params.clip.id];
      const draggedClipIds = selectedAtStart;
      const anchorClip = params.clip;
      const anchorChannel = params.channelNumber;
      const startClientX = params.clientX;
      const startClientY = params.clientY;
      const scrollEl = scrollRef.current;
      const startScrollLeft = scrollEl?.scrollLeft ?? 0;
      const overlapMode = store.overlapMode;
      const magnet = store.magnetEnabled;
      const snapSettings = store.snapSettings;
      const playheadTime = getCurrentTime();
      const snapThresholdSeconds = pixelThresholdToSeconds(
        SNAP_PIXEL_THRESHOLD,
        safeZoom
      );

      const clipById = new Map(baseManifest.clips.map((c) => [c.id, c]));
      const origChannelByTrackId = new Map(
        (baseManifest.tracks ?? []).map((t) => [
          t.id,
          channelOfTrack(t, baseManifest.tracks),
        ])
      );

      if (
        params.mode === "pointer" &&
        params.pointerTarget &&
        typeof params.pointerId === "number" &&
        typeof params.pointerTarget.setPointerCapture === "function"
      ) {
        try {
          params.pointerTarget.setPointerCapture(params.pointerId);
        } catch {
          // pointer capture optional in synthetic environments
        }
      }

      let moved = false;
      let cancelled = false;
      let lastClientX = startClientX;
      let lastClientY = startClientY;
      let lastPreview: DragPreviewResult | null = null;
      let lastGuide: number | null = null;
      let lastHoverChannel: number | null = null;
      let rafId: number | null = null;
      let edgeScrollRafId: number | null = null;
      let pendingPoint: { x: number; y: number } | null = null;

      const buildVisuals = (
        preview: DragPreviewResult
      ): Record<string, ClipDragVisual> => {
        const visuals: Record<string, ClipDragVisual> = {};
        for (const placement of Object.values(preview.placements)) {
          const origClip = clipById.get(placement.clipId);
          if (!origClip) continue;
          const dxPx = (placement.start - origClip.timelineStart) * safeZoom;
          let dyPx = 0;
          if (placement.trackId !== origClip.trackId) {
            // Measure live lane rects so newly expanded keyframe lanes stay 1:1 aligned.
            const origRect = laneRefs.current
              .get(origClip.trackId)
              ?.getBoundingClientRect();
            const destRect = laneRefs.current
              .get(placement.trackId)
              ?.getBoundingClientRect();
            if (
              origRect &&
              destRect &&
              origRect.height > 0 &&
              destRect.height > 0
            ) {
              dyPx = destRect.top - origRect.top;
            } else {
              const origCh = origChannelByTrackId.get(origClip.trackId) ?? 1;
              dyPx = (origCh - placement.channel) * BASE_ROW_HEIGHT;
            }
          }
          visuals[placement.clipId] = {
            kind: placement.kind,
            dxPx,
            dyPx,
            previewStart: placement.start,
            previewDuration: placement.duration,
            isAnchor: placement.clipId === anchorClip.id,
            blockedByLock: preview.blockedByLock,
          };
        }
        for (const overwrittenId of preview.overwrittenIds) {
          const origClip = clipById.get(overwrittenId);
          if (!origClip) continue;
          visuals[overwrittenId] = {
            kind: "overwritten",
            dxPx: 0,
            dyPx: 0,
            previewStart: origClip.timelineStart,
            previewDuration: origClip.duration,
          };
        }
        return visuals;
      };

      const evaluateDragAt = (clientX: number, clientY: number) => {
        if (cancelled) return;
        lastClientX = clientX;
        lastClientY = clientY;
        const scrollDeltaX = (scrollEl?.scrollLeft ?? 0) - startScrollLeft;
        const dx = clientX - startClientX + scrollDeltaX;
        const dy = clientY - startClientY;
        if (!moved && Math.abs(dx) < 2 && Math.abs(dy) < 2) return;
        moved = true;

        const rawDeltaSeconds = dx / safeZoom;
        const hit = resolveChannelAtClientY(clientY);
        const channelDelta = hit ? hit.channel - anchorChannel : 0;
        const nextHoverChannel =
          hit && !hit.locked && hit.channel !== anchorChannel
            ? hit.channel
            : null;

        if (nextHoverChannel !== lastHoverChannel) {
          lastHoverChannel = nextHoverChannel;
          setDragTargetChannel(nextHoverChannel);
        }

        const preview = computeDragPreview({
          manifest: baseManifest,
          draggedClipIds,
          anchorClipId: anchorClip.id,
          rawDeltaSeconds,
          channelDelta,
          overlapMode,
          magnetEnabled: magnet && Math.abs(dx) >= 1,
          playheadTime,
          snapThresholdSeconds,
          snapSettings,
        });

        lastPreview = preview;
        if (preview.snapGuideTime !== lastGuide) {
          lastGuide = preview.snapGuideTime;
          setSnapGuides(
            preview.snapGuideTime === null ? [] : [preview.snapGuideTime]
          );
        }

        setActiveDrag({
          anchorClipId: anchorClip.id,
          preview,
          visualsByClipId: buildVisuals(preview),
        });
      };

      const stopEdgeScroll = () => {
        if (
          edgeScrollRafId !== null &&
          typeof window.cancelAnimationFrame === "function"
        ) {
          window.cancelAnimationFrame(edgeScrollRafId);
          edgeScrollRafId = null;
        }
      };

      const tickEdgeScroll = () => {
        edgeScrollRafId = null;
        if (cancelled || !moved || !scrollEl) return;
        const rect = scrollEl.getBoundingClientRect();
        if (rect.width <= 0) return;

        const leftBound = rect.left + headerWidth;
        const rightBound = rect.right;
        let scrollDx = 0;

        if (lastClientX < leftBound + EDGE_SCROLL_MARGIN_PX) {
          const ratio = Math.min(
            1,
            Math.max(
              0,
              (leftBound + EDGE_SCROLL_MARGIN_PX - lastClientX) /
                EDGE_SCROLL_MARGIN_PX
            )
          );
          scrollDx = -Math.ceil(ratio * EDGE_SCROLL_MAX_SPEED_PX);
        } else if (lastClientX > rightBound - EDGE_SCROLL_MARGIN_PX) {
          const ratio = Math.min(
            1,
            Math.max(
              0,
              (lastClientX - (rightBound - EDGE_SCROLL_MARGIN_PX)) /
                EDGE_SCROLL_MARGIN_PX
            )
          );
          scrollDx = Math.ceil(ratio * EDGE_SCROLL_MAX_SPEED_PX);
        }

        if (scrollDx !== 0) {
          const prevLeft = scrollEl.scrollLeft;
          scrollEl.scrollLeft = Math.max(0, prevLeft + scrollDx);
          if (scrollEl.scrollLeft !== prevLeft) {
            evaluateDragAt(lastClientX, lastClientY);
            if (typeof window.requestAnimationFrame === "function") {
              edgeScrollRafId = window.requestAnimationFrame(tickEdgeScroll);
            }
          }
        }
      };

      const maybeStartEdgeScroll = () => {
        if (
          edgeScrollRafId !== null ||
          !scrollEl ||
          typeof window.requestAnimationFrame !== "function"
        ) {
          return;
        }
        const rect = scrollEl.getBoundingClientRect();
        if (rect.width <= 0) return;
        const nearLeft = lastClientX < rect.left + headerWidth + EDGE_SCROLL_MARGIN_PX;
        const nearRight = lastClientX > rect.right - EDGE_SCROLL_MARGIN_PX;
        if (nearLeft || nearRight) {
          edgeScrollRafId = window.requestAnimationFrame(tickEdgeScroll);
        }
      };

      const flushPending = () => {
        rafId = null;
        if (pendingPoint && !cancelled) {
          const pt = pendingPoint;
          pendingPoint = null;
          evaluateDragAt(pt.x, pt.y);
          maybeStartEdgeScroll();
          if (typeof window.requestAnimationFrame === "function") {
            rafId = window.requestAnimationFrame(flushPending);
          }
        }
      };

      const handleMove = (ev: MouseEvent) => {
        if (cancelled) return;
        if (rafId === null) {
          evaluateDragAt(ev.clientX, ev.clientY);
          maybeStartEdgeScroll();
          if (typeof window.requestAnimationFrame === "function") {
            rafId = window.requestAnimationFrame(flushPending);
          }
        } else {
          pendingPoint = { x: ev.clientX, y: ev.clientY };
        }
      };

      const cleanup = () => {
        activeCleanupRef.current = null;
        if (rafId !== null && typeof window.cancelAnimationFrame === "function") {
          window.cancelAnimationFrame(rafId);
          rafId = null;
        }
        stopEdgeScroll();
        if (params.mode === "pointer") {
          window.removeEventListener("pointermove", handleMove);
          window.removeEventListener("pointerup", handleUp);
          window.removeEventListener("pointercancel", handleAbort);
          if (
            params.pointerTarget &&
            typeof params.pointerId === "number" &&
            typeof params.pointerTarget.releasePointerCapture === "function"
          ) {
            try {
              if (
                typeof params.pointerTarget.hasPointerCapture !== "function" ||
                params.pointerTarget.hasPointerCapture(params.pointerId)
              ) {
                params.pointerTarget.releasePointerCapture(params.pointerId);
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
        setActiveDrag(null);
        setSnapGuides([]);
        setDragTargetChannel(null);
      };

      const handleAbort = () => {
        cancelled = true;
        pendingPoint = null;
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
        if (!cancelled && pendingPoint) {
          const pt = pendingPoint;
          pendingPoint = null;
          evaluateDragAt(pt.x, pt.y);
        }
        const finalPreview = lastPreview;
        const didMove = moved;
        const wasCancelled = cancelled;
        cleanup();

        if (wasCancelled) return;

        if (!didMove) {
          if (params.collapseSelectionOnClick) {
            useEditorStore.getState().selectClip(anchorClip.id, false);
          }
          return;
        }

        if (!finalPreview) return;
        const timeChanged = Math.abs(finalPreview.effectiveDeltaSeconds) > 1e-6;
        const channelChanged = finalPreview.effectiveChannelDelta !== 0;
        if (timeChanged || channelChanged || finalPreview.hasConflict) {
          useEditorStore.getState().moveClipsBatch(
            draggedClipIds,
            finalPreview.effectiveDeltaSeconds,
            finalPreview.effectiveChannelDelta,
            { applyOverlap: true, overlapMode }
          );
        }
      };

      activeCleanupRef.current = handleAbort;

      if (params.mode === "pointer") {
        window.addEventListener("pointermove", handleMove);
        window.addEventListener("pointerup", handleUp);
        window.addEventListener("pointercancel", handleAbort);
      } else {
        window.addEventListener("mousemove", handleMove);
        window.addEventListener("mouseup", handleUp);
      }
      window.addEventListener("keydown", handleKeyDown, true);
      window.addEventListener("blur", handleAbort);
    },
    [headerWidth, resolveChannelAtClientY, safeZoom]
  );

  // Rubber-band marquee box-select on empty track lane space.
  const handleStartMarquee = useCallback(
    (
      e: ReactPointerEvent<HTMLDivElement> | ReactMouseEvent<HTMLDivElement>,
      mode: "pointer" | "mouse",
      startChannelNumber: number
    ) => {
      activeCleanupRef.current?.();
      const scrollEl = scrollRef.current;
      const contentEl = contentRef.current;
      const baseManifest = useEditorStore.getState().manifest;
      if (!scrollEl || !contentEl) return;

      e.preventDefault();

      const additive = e.shiftKey || e.ctrlKey || e.metaKey;
      const initialSelection = [...useEditorStore.getState().selectedClipIds];
      const startClientX = e.clientX;
      const startClientY = e.clientY;
      const contentRectAtStart = contentEl.getBoundingClientRect();

      const toContentCoords = (clientX: number, clientY: number) => {
        const scrollRect = scrollEl.getBoundingClientRect();
        if (scrollRect.width > 0 && scrollRect.height > 0) {
          return {
            x: Math.max(
              headerWidth,
              clientX - scrollRect.left + scrollEl.scrollLeft
            ),
            y: Math.max(
              TIME_RULER_HEIGHT,
              clientY - scrollRect.top + scrollEl.scrollTop
            ),
          };
        }
        const rect = contentEl.getBoundingClientRect();
        const refRect = rect.width > 0 ? rect : contentRectAtStart;
        return {
          x: Math.max(headerWidth, clientX - refRect.left),
          y: Math.max(TIME_RULER_HEIGHT, clientY - refRect.top),
        };
      };

      const startPt = toContentCoords(startClientX, startClientY);
      let dragging = false;
      let cancelled = false;
      let lastClientX = startClientX;
      let lastClientY = startClientY;
      let lastAppliedSelection = initialSelection;
      let rafId: number | null = null;
      let edgeScrollRafId: number | null = null;
      let pendingPoint: { x: number; y: number } | null = null;

      const applyMarquee = (clientX: number, clientY: number) => {
        if (cancelled) return;
        lastClientX = clientX;
        lastClientY = clientY;
        const dx = clientX - startClientX;
        const dy = clientY - startClientY;
        if (!dragging && Math.abs(dx) < 3 && Math.abs(dy) < 3) return;
        dragging = true;

        const curPt = toContentCoords(clientX, clientY);
        const minX = Math.min(startPt.x, curPt.x);
        const maxX = Math.max(startPt.x, curPt.x);
        const minY = Math.min(startPt.y, curPt.y);
        const maxY = Math.max(startPt.y, curPt.y);

        setMarqueeBox({
          left: minX,
          top: minY,
          width: Math.max(1, maxX - minX),
          height: Math.max(1, maxY - minY),
        });

        if (!baseManifest) return;

        const startTime = Math.max(0, (minX - headerWidth) / safeZoom);
        const endTime = Math.max(0, (maxX - headerWidth) / safeZoom);

        // Determine intersected track channels via live lane rects, with jsdom fallback.
        const minClientY = Math.min(startClientY, clientY);
        const maxClientY = Math.max(startClientY, clientY);
        const hitChannels: number[] = [];
        let hasMeasuredRects = false;

        for (const track of orderedVisibleTracks) {
          const el = laneRefs.current.get(track.id);
          if (!el) continue;
          const rect = el.getBoundingClientRect();
          if (rect.height <= 0) continue;
          hasMeasuredRects = true;
          if (rect.bottom >= minClientY && rect.top <= maxClientY) {
            hitChannels.push(channelOfTrack(track, tracks));
          }
        }

        if (!hasMeasuredRects) {
          hitChannels.push(startChannelNumber);
        }

        let hits: string[] = [];
        if (hitChannels.length > 0) {
          hits = hitTestMarqueeClips(baseManifest, {
            startTime,
            endTime,
            channelMin: Math.min(...hitChannels),
            channelMax: Math.max(...hitChannels),
          });
        }

        const nextSelection = additive
          ? Array.from(new Set([...initialSelection, ...hits]))
          : hits;

        if (!sameStringArray(nextSelection, lastAppliedSelection)) {
          lastAppliedSelection = nextSelection;
          if (nextSelection.length === 0) {
            useEditorStore.getState().clearSelection();
          } else {
            useEditorStore.getState().selectClip(nextSelection, false);
          }
        }
      };

      const stopEdgeScroll = () => {
        if (
          edgeScrollRafId !== null &&
          typeof window.cancelAnimationFrame === "function"
        ) {
          window.cancelAnimationFrame(edgeScrollRafId);
          edgeScrollRafId = null;
        }
      };

      const tickEdgeScroll = () => {
        edgeScrollRafId = null;
        if (cancelled || !dragging) return;
        const rect = scrollEl.getBoundingClientRect();
        if (rect.width <= 0) return;

        const leftBound = rect.left + headerWidth;
        const rightBound = rect.right;
        let scrollDx = 0;

        if (lastClientX < leftBound + EDGE_SCROLL_MARGIN_PX) {
          const ratio = Math.min(
            1,
            Math.max(
              0,
              (leftBound + EDGE_SCROLL_MARGIN_PX - lastClientX) /
                EDGE_SCROLL_MARGIN_PX
            )
          );
          scrollDx = -Math.ceil(ratio * EDGE_SCROLL_MAX_SPEED_PX);
        } else if (lastClientX > rightBound - EDGE_SCROLL_MARGIN_PX) {
          const ratio = Math.min(
            1,
            Math.max(
              0,
              (lastClientX - (rightBound - EDGE_SCROLL_MARGIN_PX)) /
                EDGE_SCROLL_MARGIN_PX
            )
          );
          scrollDx = Math.ceil(ratio * EDGE_SCROLL_MAX_SPEED_PX);
        }

        if (scrollDx !== 0) {
          const prevLeft = scrollEl.scrollLeft;
          scrollEl.scrollLeft = Math.max(0, prevLeft + scrollDx);
          if (scrollEl.scrollLeft !== prevLeft) {
            applyMarquee(lastClientX, lastClientY);
            if (typeof window.requestAnimationFrame === "function") {
              edgeScrollRafId = window.requestAnimationFrame(tickEdgeScroll);
            }
          }
        }
      };

      const maybeStartEdgeScroll = () => {
        if (
          edgeScrollRafId !== null ||
          !dragging ||
          typeof window.requestAnimationFrame !== "function"
        ) {
          return;
        }
        const rect = scrollEl.getBoundingClientRect();
        if (rect.width <= 0) return;
        const nearLeft =
          lastClientX < rect.left + headerWidth + EDGE_SCROLL_MARGIN_PX;
        const nearRight = lastClientX > rect.right - EDGE_SCROLL_MARGIN_PX;
        if (nearLeft || nearRight) {
          edgeScrollRafId = window.requestAnimationFrame(tickEdgeScroll);
        }
      };

      const flushPending = () => {
        rafId = null;
        if (pendingPoint && !cancelled) {
          const pt = pendingPoint;
          pendingPoint = null;
          applyMarquee(pt.x, pt.y);
          maybeStartEdgeScroll();
          if (typeof window.requestAnimationFrame === "function") {
            rafId = window.requestAnimationFrame(flushPending);
          }
        }
      };

      const handleMove = (ev: MouseEvent) => {
        if (cancelled) return;
        if (rafId === null) {
          applyMarquee(ev.clientX, ev.clientY);
          maybeStartEdgeScroll();
          if (typeof window.requestAnimationFrame === "function") {
            rafId = window.requestAnimationFrame(flushPending);
          }
        } else {
          pendingPoint = { x: ev.clientX, y: ev.clientY };
        }
      };

      const cleanup = () => {
        activeCleanupRef.current = null;
        if (rafId !== null && typeof window.cancelAnimationFrame === "function") {
          window.cancelAnimationFrame(rafId);
          rafId = null;
        }
        stopEdgeScroll();
        if (mode === "pointer") {
          window.removeEventListener("pointermove", handleMove);
          window.removeEventListener("pointerup", handleUp);
          window.removeEventListener("pointercancel", handleAbort);
        } else {
          window.removeEventListener("mousemove", handleMove);
          window.removeEventListener("mouseup", handleUp);
        }
        window.removeEventListener("keydown", handleKeyDown, true);
        window.removeEventListener("blur", handleAbort);
        setMarqueeBox(null);
      };

      const handleAbort = () => {
        cancelled = true;
        pendingPoint = null;
        cleanup();
        if (!sameStringArray(initialSelection, lastAppliedSelection)) {
          if (initialSelection.length === 0) {
            useEditorStore.getState().clearSelection();
          } else {
            useEditorStore.getState().selectClip(initialSelection, false);
          }
        }
      };

      const handleKeyDown = (ev: KeyboardEvent) => {
        if (ev.key === "Escape") {
          ev.preventDefault();
          ev.stopPropagation();
          handleAbort();
        }
      };

      const handleUp = () => {
        if (!cancelled && pendingPoint) {
          const pt = pendingPoint;
          pendingPoint = null;
          applyMarquee(pt.x, pt.y);
        }
        const didDrag = dragging;
        const wasCancelled = cancelled;
        cleanup();

        if (!wasCancelled && !didDrag && !additive) {
          useEditorStore.getState().clearSelection();
        }
      };

      activeCleanupRef.current = handleAbort;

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
    },
    [headerWidth, orderedVisibleTracks, safeZoom, tracks]
  );

  const workAreaActive = Boolean(
    manifest?.previewRange?.enabled &&
      manifest.previewRange.end > manifest.previewRange.start
  );

  const renderTrackRow = (track: Track) => {
    const channelNumber = channelOfTrack(track, tracks);
    return (
      <TrackRow
        key={track.id}
        track={track}
        channelNumber={channelNumber}
        clips={clipsByTrackId.get(track.id) ?? emptyClipList}
        allClips={clips}
        zoom={safeZoom}
        fps={fps}
        timelineWidth={timelineWidth}
        headerWidth={headerWidth}
        showModes={showModes}
        soloed={soloTrackId === track.id}
        onToggleSolo={handleToggleSolo}
        selectedClipIds={selectedClipIds}
        toolMode={toolMode}
        magnetEnabled={magnetEnabled}
        isDropTarget={dragTargetChannel === channelNumber}
        dragVisualsByClipId={activeDrag?.visualsByClipId ?? null}
        registerLaneRef={registerLaneRef}
        expandedKeyframeClipIds={expandedKeyframeClipIds}
        onToggleKeyframeLane={handleToggleKeyframeLane}
        onSnapGuideChange={handleSnapGuideChange}
        resolveChannelAtClientY={resolveChannelAtClientY}
        onDragChannelHover={setDragTargetChannel}
        onStartClipDrag={handleStartClipDrag}
        onStartMarquee={handleStartMarquee}
      />
    );
  };

  return (
    <section
      aria-label="Timeline"
      data-testid="timeline-panel"
      className={`studio-no-select flex h-full min-h-[180px] w-full flex-col overflow-hidden ${
        className ?? ""
      }`}
      style={{
        backgroundColor: "var(--bg-panel)",
      }}
    >
      <TimelineToolbar
        onOpenSpeech={onOpenSpeech}
        onOpenTemplates={onOpenTemplates}
        onRequestRenameMarker={handleRequestRenameMarker}
        viewportWidth={laneViewportWidth}
        trackFilter={trackFilter}
        onTrackFilterChange={setTrackFilter}
        showModes={showModes}
        onToggleModes={handleToggleModes}
      />

      <div
        ref={scrollRef}
        data-testid="timeline-scroll"
        className={`relative flex-1 overflow-auto ${
          isPanning ? "cursor-grabbing" : ""
        }`}
        style={{ backgroundColor: "var(--bg-sunken)" }}
        onPointerDown={(e) => handleScrollAreaPanStart(e, "pointer")}
        onMouseDown={(e) => handleScrollAreaPanStart(e, "mouse")}
      >
        <div
          ref={contentRef}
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
                fps={fps}
                previewRange={manifest?.previewRange}
                snapGuides={snapGuides}
                markers={markers}
                renamingMarkerId={renamingMarkerId}
                onSeek={setCurrentTime}
                onPreviewRangeChange={handlePreviewRangeChange}
                onPreviewRangeClear={manifest ? clearPreviewRange : undefined}
                onMarkerSeek={setCurrentTime}
                onMarkerRename={handleMarkerRename}
                onMarkerDelete={deleteMarker}
                onRenameComplete={handleRenameComplete}
              />
            </div>
          </div>

          {orderedVisibleTracks.length > 0 ? (
            <>
              {/* TOP GROUP: Video / Visual Tracks */}
              <div data-testid="timeline-video-group">
                {videoTracks.map(renderTrackRow)}
              </div>

              {/* Crisp Remotion Studio Video ↑ / Audio ↓ Divider */}
              {videoTracks.length > 0 && audioTracks.length > 0 ? (
                <div
                  data-testid="timeline-av-divider"
                  role="separator"
                  aria-label="Video and Audio tracks divider"
                  className="flex items-center"
                  style={{
                    width: headerWidth + timelineWidth,
                    height: 18,
                    backgroundColor: "var(--timeline-av-divider-bg)",
                    borderTop: "1px solid var(--timeline-av-divider)",
                    borderBottom: "1px solid var(--timeline-av-divider)",
                  }}
                >
                  <div
                    className="sticky left-0 z-30 flex h-full shrink-0 items-center justify-between border-r px-2 font-mono text-[9.5px] font-semibold uppercase tracking-wider"
                    style={{
                      width: headerWidth,
                      backgroundColor: "var(--timeline-av-divider-bg)",
                      borderColor: "var(--border-subtle)",
                      color: "var(--text-muted)",
                    }}
                  >
                    <span className="flex items-center gap-1">
                      <span
                        aria-hidden="true"
                        className="h-1.5 w-1.5 rounded-full"
                        style={{ backgroundColor: "var(--track-acut)" }}
                      />
                      <span>Video ↑</span>
                    </span>
                    <span className="flex items-center gap-1">
                      <span
                        aria-hidden="true"
                        className="h-1.5 w-1.5 rounded-full"
                        style={{ backgroundColor: "var(--track-voice)" }}
                      />
                      <span>Audio ↓</span>
                    </span>
                  </div>
                  <div
                    className="h-px flex-1"
                    style={{ backgroundColor: "var(--timeline-av-divider)" }}
                  />
                </div>
              ) : null}

              {/* BOTTOM GROUP: Audio / Voice Tracks */}
              <div data-testid="timeline-audio-group">
                {audioTracks.map(renderTrackRow)}
              </div>
            </>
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

          {/* Rubber-band Marquee Box Selection Overlay */}
          {marqueeBox ? (
            <div
              data-testid="timeline-marquee"
              aria-hidden="true"
              className="pointer-events-none absolute z-[35] rounded-[2px]"
              style={{
                left: marqueeBox.left,
                top: marqueeBox.top,
                width: marqueeBox.width,
                height: marqueeBox.height,
                border: "1px solid var(--marquee-border)",
                backgroundColor: "var(--marquee-fill)",
              }}
            />
          ) : null}

          {/* Zero-re-render 1px Playhead Line across all tracks */}
          <PlayheadOverlay
            mode="line"
            headerWidth={headerWidth}
            zoom={safeZoom}
            fps={fps}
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
            <Film
              className="h-3 w-3"
              style={{ color: "var(--track-acut)" }}
              aria-hidden="true"
            />
            <span>+ Add Video Track</span>
          </button>
          <button
            type="button"
            disabled={!manifest}
            onClick={() => addAudioTrack()}
            className="inline-flex h-5 items-center gap-1 rounded-[var(--radius-sm)] border border-transparent px-1.5 text-[10.5px] font-medium text-[var(--text-secondary)] transition-colors hover:border-[var(--border-subtle)] hover:bg-[var(--bg-surface)] hover:text-[var(--text-primary)] disabled:opacity-35"
          >
            <Music
              className="h-3 w-3"
              style={{ color: "var(--track-voice)" }}
              aria-hidden="true"
            />
            <span>+ Add Audio Track</span>
          </button>
        </div>

        <div className="flex items-center gap-2 font-mono text-[10px] text-[var(--text-muted)]">
          {workAreaActive ? (
            <button
              type="button"
              onClick={() => clearPreviewRange()}
              className="inline-flex items-center gap-1 rounded-[2px] border border-[var(--border-crimson)] bg-[var(--marquee-fill)] px-1.5 py-0.5 text-[10px] text-[var(--accent-crimson-soft)] hover:text-white"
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
            {orderedVisibleTracks.length}/{tracks.length} tracks ·{" "}
            {clips.length} clips
          </span>
        </div>
      </div>

      {footer}
    </section>
  );
}

export default TimelinePanel;
