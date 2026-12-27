import type {
  Clip,
  OverlapMode,
  ProjectManifest,
  Track,
} from "../types/project";
import type { SnapSettings } from "../store/useEditorStore";
import { computeMagneticSnap } from "./magnet";
import { channelOfTrack } from "./normalizeManifest";
import {
  MIN_CLIP_DURATION,
  isClipLocked,
  moveClipsBatchDetailed,
} from "./timelineOps";

const EPSILON = 1e-9;
const MIN_TIMELINE_ZOOM = 10;
const MAX_TIMELINE_ZOOM = 400;
const DEFAULT_TIMELINE_ZOOM = 60;

function isFiniteNumber(value: unknown): value is number {
  return typeof value === "number" && Number.isFinite(value);
}

function isSoundClip(clip: Clip): boolean {
  return clip.stripType === "sound" || (!clip.stripType && clip.kind === "voice");
}

/**
 * Partition tracks consistently into Video (top) vs Audio (bottom) across
 * engine and UI.
 * - `voice` tracks are always audio.
 * - Canonical visual tracks (`motion_gfx`, `b_cut`, `a_cut`) are always visual.
 * - Generic `channel` tracks are audio when `clips` are provided and every clip
 *   on the track is an audio/sound strip (with at least one clip).
 */
export function isAudioTrack(
  track: Track,
  clips?: readonly Clip[]
): boolean {
  if (track.kind === "voice") return true;
  if (track.kind !== "channel") return false;
  if (!Array.isArray(clips) || clips.length === 0) return false;

  let trackClipCount = 0;
  for (const clip of clips) {
    if (clip.trackId !== track.id) continue;
    trackClipCount += 1;
    if (!isSoundClip(clip)) return false;
  }
  return trackClipCount > 0;
}

export interface DragPreviewInput {
  manifest: ProjectManifest;
  draggedClipIds: readonly string[];
  anchorClipId: string;
  rawDeltaSeconds: number;
  channelDelta: number;
  overlapMode: OverlapMode;
  magnetEnabled: boolean;
  playheadTime: number;
  snapThresholdSeconds: number;
  snapSettings: SnapSettings;
}

export interface ClipVisualPlacement {
  clipId: string;
  start: number;
  duration: number;
  channel: number;
  trackId: string;
  kind: "dragged" | "displaced" | "trimmed";
}

export interface DragPreviewResult {
  effectiveDeltaSeconds: number;
  effectiveChannelDelta: number;
  snapGuideTime: number | null;
  placements: Record<string, ClipVisualPlacement>;
  overwrittenIds: string[];
  hasConflict: boolean;
  blockedByLock: boolean;
}

/**
 * Compute live snapped drag coordinates and simulated visual placements for
 * both dragged clips and any displaced/trimmed/overwritten neighbors before
 * committing to the store.
 */
export function computeDragPreview(input: DragPreviewInput): DragPreviewResult {
  const { manifest } = input;
  if (!manifest || !Array.isArray(input.draggedClipIds) || input.draggedClipIds.length === 0) {
    return {
      effectiveDeltaSeconds: 0,
      effectiveChannelDelta: 0,
      snapGuideTime: null,
      placements: {},
      overwrittenIds: [],
      hasConflict: false,
      blockedByLock: false,
    };
  }

  const draggedSet = new Set(input.draggedClipIds);
  const movableClips: Clip[] = [];
  let hasLockedDragged = false;

  for (const clip of manifest.clips) {
    if (!draggedSet.has(clip.id)) continue;
    if (isClipLocked(manifest, clip)) {
      hasLockedDragged = true;
    } else {
      movableClips.push(clip);
    }
  }

  if (movableClips.length === 0) {
    return {
      effectiveDeltaSeconds: 0,
      effectiveChannelDelta: 0,
      snapGuideTime: null,
      placements: {},
      overwrittenIds: [],
      hasConflict: false,
      blockedByLock: hasLockedDragged,
    };
  }

  const movableIdSet = new Set(movableClips.map((clip) => clip.id));
  const minStart = Math.min(
    ...movableClips.map((clip) =>
      isFiniteNumber(clip.timelineStart) ? Math.max(0, clip.timelineStart) : 0
    )
  );
  const maxEnd = Math.max(
    ...movableClips.map((clip) => {
      const start = isFiniteNumber(clip.timelineStart)
        ? Math.max(0, clip.timelineStart)
        : 0;
      const dur =
        isFiniteNumber(clip.duration) && clip.duration > 0
          ? clip.duration
          : MIN_CLIP_DURATION;
      return start + dur;
    })
  );

  const safeRawDelta = isFiniteNumber(input.rawDeltaSeconds)
    ? input.rawDeltaSeconds
    : 0;
  const clampedRawDelta = Math.max(-minStart, safeRawDelta);

  let effectiveDeltaSeconds = clampedRawDelta;
  let snapGuideTime: number | null = null;

  const threshold = isFiniteNumber(input.snapThresholdSeconds)
    ? Math.max(0, input.snapThresholdSeconds)
    : 0;

  if (input.magnetEnabled && threshold > 0) {
    const nonDraggedClips = manifest.clips.filter(
      (clip) => !movableIdSet.has(clip.id)
    );
    const anchorClip =
      movableClips.find((clip) => clip.id === input.anchorClipId) ??
      movableClips[0];

    let snapTrackId = anchorClip.trackId;
    if (isFiniteNumber(input.channelDelta) && Math.round(input.channelDelta) !== 0) {
      const channelOnly = moveClipsBatchDetailed(manifest, {
        clipIds: input.draggedClipIds,
        deltaSeconds: 0,
        channelDelta: input.channelDelta,
        applyOverlap: false,
      });
      const shiftedAnchor = channelOnly.manifest.clips.find(
        (c) => c.id === anchorClip.id
      );
      if (shiftedAnchor) {
        snapTrackId = shiftedAnchor.trackId;
      }
    }

    const fps = isFiniteNumber(manifest.fps) && manifest.fps > 0 ? manifest.fps : 30;
    const frameRangeStart = isFiniteNumber(manifest.startFrame)
      ? Math.max(0, manifest.startFrame) / fps
      : undefined;
    const frameRangeEnd =
      isFiniteNumber(manifest.endFrame) &&
      manifest.endFrame > (manifest.startFrame ?? 0)
        ? manifest.endFrame / fps
        : undefined;

    const commonSnapOpts = {
      trackId: snapTrackId,
      delta: clampedRawDelta,
      clips: nonDraggedClips,
      playheadTime: isFiniteNumber(input.playheadTime)
        ? input.playheadTime
        : undefined,
      threshold,
      snapToZero: true,
      markers: manifest.markers,
      snapToMarkers: input.snapSettings.snapToMarkers,
      snapToCurrentFrame: input.snapSettings.snapToCurrentFrame,
      snapToFrameRange: input.snapSettings.snapToFrameRange,
      frameRangeStart,
      frameRangeEnd,
      ignoreMuted: input.snapSettings.ignoreMuted,
      ignoreSound: input.snapSettings.ignoreSound,
      allChannels: input.snapSettings.allChannels,
    };

    const candidates = [
      computeMagneticSnap({
        ...commonSnapOpts,
        clipId: "__drag_group__",
        originalStart: minStart,
        duration: Math.max(0, maxEnd - minStart),
      }),
    ];

    const anchorStart = isFiniteNumber(anchorClip.timelineStart)
      ? Math.max(0, anchorClip.timelineStart)
      : 0;
    const anchorDur =
      isFiniteNumber(anchorClip.duration) && anchorClip.duration > 0
        ? anchorClip.duration
        : MIN_CLIP_DURATION;

    if (
      Math.abs(anchorStart - minStart) > EPSILON ||
      Math.abs(anchorStart + anchorDur - maxEnd) > EPSILON
    ) {
      candidates.push(
        computeMagneticSnap({
          ...commonSnapOpts,
          clipId: anchorClip.id,
          originalStart: anchorStart,
          duration: anchorDur,
        })
      );
    }

    let bestDistance = Number.POSITIVE_INFINITY;
    for (const candidate of candidates) {
      if (!candidate.snapped) continue;
      if (minStart + candidate.delta < -EPSILON) continue;
      const distance = Math.abs(candidate.delta - clampedRawDelta);
      if (distance < bestDistance - 1e-12) {
        bestDistance = distance;
        effectiveDeltaSeconds = Math.max(-minStart, candidate.delta);
        snapGuideTime = candidate.guideTime;
      }
    }
  }

  const simulated = moveClipsBatchDetailed(manifest, {
    clipIds: input.draggedClipIds,
    deltaSeconds: effectiveDeltaSeconds,
    channelDelta: input.channelDelta,
    overlapMode: input.overlapMode,
    applyOverlap: true,
  });

  const simTracks = simulated.manifest.tracks ?? [];
  const origTracks = manifest.tracks ?? [];
  const simChannelByTrack = new Map(
    simTracks.map((track) => [track.id, channelOfTrack(track, simTracks)])
  );
  const origChannelByTrack = new Map(
    origTracks.map((track) => [track.id, channelOfTrack(track, origTracks)])
  );

  const origById = new Map(manifest.clips.map((clip) => [clip.id, clip]));
  const simById = new Map(simulated.manifest.clips.map((clip) => [clip.id, clip]));

  const placements: Record<string, ClipVisualPlacement> = {};
  let neighborModifiedCount = 0;

  for (const simClip of simulated.manifest.clips) {
    const simChannel = simChannelByTrack.get(simClip.trackId) ?? 1;

    if (movableIdSet.has(simClip.id)) {
      placements[simClip.id] = {
        clipId: simClip.id,
        start: simClip.timelineStart,
        duration: simClip.duration,
        channel: simChannel,
        trackId: simClip.trackId,
        kind: "dragged",
      };
      continue;
    }

    const origClip = origById.get(simClip.id);
    if (!origClip) {
      // Newly created split piece from overwrite mode
      neighborModifiedCount += 1;
      placements[simClip.id] = {
        clipId: simClip.id,
        start: simClip.timelineStart,
        duration: simClip.duration,
        channel: simChannel,
        trackId: simClip.trackId,
        kind: "trimmed",
      };
      continue;
    }

    const origChannel = origChannelByTrack.get(origClip.trackId) ?? 1;
    const durationChanged =
      Math.abs(simClip.duration - origClip.duration) > EPSILON;
    const startChanged =
      Math.abs(simClip.timelineStart - origClip.timelineStart) > EPSILON;
    const trackChanged =
      simClip.trackId !== origClip.trackId || simChannel !== origChannel;

    if (durationChanged) {
      neighborModifiedCount += 1;
      placements[simClip.id] = {
        clipId: simClip.id,
        start: simClip.timelineStart,
        duration: simClip.duration,
        channel: simChannel,
        trackId: simClip.trackId,
        kind: "trimmed",
      };
    } else if (startChanged || trackChanged) {
      neighborModifiedCount += 1;
      placements[simClip.id] = {
        clipId: simClip.id,
        start: simClip.timelineStart,
        duration: simClip.duration,
        channel: simChannel,
        trackId: simClip.trackId,
        kind: "displaced",
      };
    }
  }

  const overwrittenIds: string[] = [];
  for (const origClip of manifest.clips) {
    if (!simById.has(origClip.id)) {
      overwrittenIds.push(origClip.id);
    }
  }

  const hasConflict =
    neighborModifiedCount > 0 ||
    overwrittenIds.length > 0 ||
    simulated.expandedClipIds.length > 0 ||
    simulated.overlapsLockedStationary;

  const blockedByLock =
    hasLockedDragged ||
    simulated.channelBlockedByLock ||
    simulated.overlapsLockedStationary;

  return {
    effectiveDeltaSeconds: simulated.effectiveDeltaSeconds,
    effectiveChannelDelta: simulated.effectiveChannelDelta,
    snapGuideTime,
    placements,
    overwrittenIds,
    hasConflict,
    blockedByLock,
  };
}

export interface MarqueeRect {
  startTime: number;
  endTime: number;
  channelMin: number;
  channelMax: number;
}

/**
 * Return IDs of all clips intersecting `[startTime, endTime]` and
 * `[channelMin, channelMax]`, ignoring clips on hidden tracks.
 */
export function hitTestMarqueeClips(
  manifest: ProjectManifest,
  rect: MarqueeRect
): string[] {
  if (!manifest) return [];
  if (
    !isFiniteNumber(rect.startTime) ||
    !isFiniteNumber(rect.endTime) ||
    !isFiniteNumber(rect.channelMin) ||
    !isFiniteNumber(rect.channelMax)
  ) {
    return [];
  }

  const minTime = Math.min(rect.startTime, rect.endTime);
  const maxTime = Math.max(rect.startTime, rect.endTime);
  const minCh = Math.min(rect.channelMin, rect.channelMax);
  const maxCh = Math.max(rect.channelMin, rect.channelMax);
  const zeroWidth = Math.abs(maxTime - minTime) <= EPSILON;

  const tracks = manifest.tracks ?? [];
  const trackInfoById = new Map(
    tracks.map((track) => [
      track.id,
      {
        channel: channelOfTrack(track, tracks),
        hidden: Boolean(track.hidden),
      },
    ])
  );

  const hits: string[] = [];
  for (const clip of manifest.clips ?? []) {
    const info = trackInfoById.get(clip.trackId);
    if (info?.hidden) continue;
    const channel = info?.channel ?? 1;
    if (channel < minCh - EPSILON || channel > maxCh + EPSILON) continue;

    const clipStart = isFiniteNumber(clip.timelineStart)
      ? clip.timelineStart
      : 0;
    const clipDuration = isFiniteNumber(clip.duration) ? clip.duration : 0;
    const clipEnd = clipStart + Math.max(0, clipDuration);

    const intersectsTime = zeroWidth
      ? clipStart <= minTime + EPSILON && clipEnd >= minTime - EPSILON
      : clipStart < maxTime - EPSILON && clipEnd > minTime + EPSILON;

    if (intersectsTime) {
      hits.push(clip.id);
    }
  }

  return hits;
}

/**
 * Compute clamped zoom and scrollLeft keeping the timeline timestamp directly
 * under `cursorOffsetPx` pinned when zooming with `Ctrl/Cmd+Wheel`.
 */
export function computeCursorAnchoredZoom(params: {
  currentZoom: number;
  nextZoom: number;
  scrollLeft: number;
  cursorOffsetPx: number;
}): { zoom: number; scrollLeft: number } {
  const safeCurrentZoom =
    isFiniteNumber(params.currentZoom) && params.currentZoom > 0
      ? params.currentZoom
      : DEFAULT_TIMELINE_ZOOM;
  const rawNextZoom = isFiniteNumber(params.nextZoom)
    ? params.nextZoom
    : safeCurrentZoom;
  const clampedZoom = Math.min(
    MAX_TIMELINE_ZOOM,
    Math.max(MIN_TIMELINE_ZOOM, rawNextZoom)
  );
  const safeScrollLeft =
    isFiniteNumber(params.scrollLeft) && params.scrollLeft > 0
      ? params.scrollLeft
      : 0;
  const safeCursorPx = isFiniteNumber(params.cursorOffsetPx)
    ? params.cursorOffsetPx
    : 0;

  const anchorTime = (safeScrollLeft + safeCursorPx) / safeCurrentZoom;
  const nextScrollLeft = Math.max(0, anchorTime * clampedZoom - safeCursorPx);

  return {
    zoom: clampedZoom,
    scrollLeft: nextScrollLeft,
  };
}
