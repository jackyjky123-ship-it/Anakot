import {
  DEFAULT_CLIP_TRANSFORM,
  EFFECT_STRIP_TYPES,
  type Clip,
  type EasingType,
  type EffectStripType,
  type Keyframe,
  type KeyframableProperty,
  type Marker,
  type MediaMetadata,
  type ProjectManifest,
  type StripEffect,
  type StripModifier,
  type StripModifierType,
  type StripType,
  type TextStripData,
  type Track,
  type TrackKind,
} from "../types/project";
import { evaluateKeyframes } from "./keyframes";
import { channelOfTrack } from "./normalizeManifest";

export const MIN_CLIP_DURATION = 0.05;

/**
 * Defaults used by the pure sequencer strip builders (Task 03). Kept in one
 * place so UI panels and tests can reference the same values without
 * duplicating literals.
 */
export const DEFAULT_STRIP_DURATION = 3;
export const DEFAULT_IMAGE_STRIP_DURATION = 4;
/** Mirrors the `--track-motion` / Blender strip blue token from index.css. */
export const DEFAULT_COLOR_STRIP_COLOR = "#38BDF8";
export const DEFAULT_TEXT_STRIP_COLOR = "#FFFFFF";
export const DEFAULT_TEXT_SIZE_RATIO = 0.05;

const EPSILON = 1e-9;
let fallbackIdCounter = 0;

const EFFECT_TYPE_SET = new Set<string>(EFFECT_STRIP_TYPES);
const SINGLE_INPUT_EFFECT_SET = new Set<EffectStripType>([
  "glow",
  "gaussian_blur",
  "speed",
]);
const MODIFIER_TYPE_SET = new Set<StripModifierType>([
  "brightness_contrast",
  "blur",
]);

/** Human-readable labels for generated effect strips. */
export const EFFECT_STRIP_LABELS: Record<EffectStripType, string> = {
  crossfade: "Crossfade",
  gamma_cross: "Gamma Crossfade",
  wipe: "Wipe",
  add: "Add",
  subtract: "Subtract",
  multiply: "Multiply",
  alpha_over: "Alpha Over",
  alpha_under: "Alpha Under",
  color_mix: "Color Mix",
  glow: "Glow",
  gaussian_blur: "Gaussian Blur",
  speed: "Speed Control",
};

/**
 * Sensible per-type defaults for `StripEffect`. Only fields present on the
 * Task 01 `StripEffect` contract are used (`power`, `angle`, `transition`,
 * `blur`, `speed`). `input1`/`input2` are filled from resolved clips.
 */
export const DEFAULT_EFFECT_PARAMS: Record<
  EffectStripType,
  Partial<StripEffect>
> = {
  crossfade: {},
  gamma_cross: {},
  wipe: { transition: "single", angle: 0 },
  add: {},
  subtract: {},
  multiply: {},
  alpha_over: {},
  alpha_under: {},
  color_mix: { power: 0.5 },
  glow: { power: 1.5, blur: 8 },
  gaussian_blur: { blur: 8 },
  speed: { speed: 2 },
};

/**
 * Generate a unique id prefix_uuid. Works in browser, Node and jsdom;
 * falls back to a timestamp/counter/random string if crypto.randomUUID
 * is unavailable.
 */
export function generateId(prefix = "id"): string {
  const cryptoObj =
    typeof globalThis !== "undefined" ? globalThis.crypto : undefined;
  if (cryptoObj && typeof cryptoObj.randomUUID === "function") {
    try {
      return `${prefix}_${cryptoObj.randomUUID()}`;
    } catch {
      // fall through to deterministic fallback
    }
  }
  fallbackIdCounter += 1;
  const random = Math.random().toString(36).slice(2, 10);
  return `${prefix}_${Date.now().toString(36)}_${fallbackIdCounter}_${random}`;
}

function cloneKeyframesMap(
  map?: Partial<Record<KeyframableProperty, Keyframe[]>>
): Partial<Record<KeyframableProperty, Keyframe[]>> | undefined {
  if (!map) return undefined;
  const next: Partial<Record<KeyframableProperty, Keyframe[]>> = {};
  const entries = Object.entries(map) as [
    KeyframableProperty,
    Keyframe[] | undefined,
  ][];
  for (const [property, frames] of entries) {
    if (frames) next[property] = frames.map((kf) => ({ ...kf }));
  }
  return next;
}

/** Deep-enough immutable copy of a clip (transform, props, keyframes, peaks, effects). */
export function cloneClip(clip: Clip): Clip {
  const next: Clip = {
    ...clip,
    transform: { ...clip.transform },
  };
  if (clip.props) next.props = { ...clip.props };
  const keyframes = cloneKeyframesMap(clip.keyframes);
  if (keyframes) next.keyframes = keyframes;
  if (clip.waveformPeaks) next.waveformPeaks = [...clip.waveformPeaks];
  if (clip.effect) next.effect = { ...clip.effect };
  if (clip.text) {
    next.text = { ...clip.text };
    if (clip.text.outline) next.text.outline = { ...clip.text.outline };
    if (clip.text.shadow) next.text.shadow = { ...clip.text.shadow };
  }
  if (clip.modifiers) {
    next.modifiers = clip.modifiers.map((modifier) => ({ ...modifier }));
  }
  if (clip.crop) next.crop = { ...clip.crop };
  return next;
}

function byTime(a: Keyframe, b: Keyframe): number {
  return a.time - b.time;
}

function propertyFallback(clip: Clip, property: KeyframableProperty): number {
  switch (property) {
    case "x":
      return clip.transform.x;
    case "y":
      return clip.transform.y;
    case "scale":
      return clip.transform.scale;
    case "rotation":
      return clip.transform.rotation;
    case "opacity":
      return clip.transform.opacity;
    case "volume":
      return clip.volume;
    default: {
      if (property.startsWith("prop.")) {
        const value = clip.props?.[property.slice("prop.".length)];
        return typeof value === "number" ? value : 0;
      }
      return 0;
    }
  }
}

export interface SplitResult {
  clips: Clip[];
  /** Original clip id (left half); undefined when no split occurred. */
  leftId?: string;
  /** New right-half clip id; undefined when no split occurred. */
  rightId?: string;
}

function uniqueClipId(clips: Clip[], preferred?: string): string {
  const existing = new Set(clips.map((clip) => clip.id));
  if (preferred && !existing.has(preferred)) return preferred;
  let id = generateId("clip");
  while (existing.has(id)) id = generateId("clip");
  return id;
}

function partitionKeyframes(
  clip: Clip,
  offset: number
): {
  left?: Partial<Record<KeyframableProperty, Keyframe[]>>;
  right?: Partial<Record<KeyframableProperty, Keyframe[]>>;
} {
  if (!clip.keyframes) return {};
  const leftMap: Partial<Record<KeyframableProperty, Keyframe[]>> = {};
  const rightMap: Partial<Record<KeyframableProperty, Keyframe[]>> = {};
  const entries = Object.entries(clip.keyframes) as [
    KeyframableProperty,
    Keyframe[] | undefined,
  ][];

  for (const [property, frames] of entries) {
    if (!frames || frames.length === 0) continue;
    const sorted = [...frames].sort(byTime);
    const exact = sorted.find(
      (kf) => Math.abs(kf.time - offset) <= EPSILON
    );
    const left: Keyframe[] = [];
    const right: Keyframe[] = [];

    if (exact) {
      for (const kf of sorted) {
        if (kf.time <= offset + EPSILON) left.push({ ...kf });
      }
      for (const kf of sorted) {
        if (kf.time >= offset - EPSILON) {
          right.push({
            ...kf,
            id: Math.abs(kf.time - offset) <= EPSILON
              ? generateId("kf")
              : kf.id,
            time: Math.max(0, kf.time - offset),
          });
        }
      }
    } else {
      const boundaryValue = evaluateKeyframes(
        sorted,
        offset,
        propertyFallback(clip, property)
      );
      const previous = [...sorted].reverse().find((kf) => kf.time < offset);
      const boundaryEasing: EasingType = (previous ?? sorted[0]).easing;

      for (const kf of sorted) {
        if (kf.time < offset - EPSILON) left.push({ ...kf });
      }
      left.push({
        id: generateId("kf"),
        time: offset,
        value: boundaryValue,
        easing: boundaryEasing,
      });

      right.push({
        id: generateId("kf"),
        time: 0,
        value: boundaryValue,
        easing: boundaryEasing,
      });
      for (const kf of sorted) {
        if (kf.time > offset + EPSILON) {
          right.push({ ...kf, time: kf.time - offset });
        }
      }
    }

    left.sort(byTime);
    right.sort(byTime);
    if (left.length > 0) leftMap[property] = left;
    if (right.length > 0) rightMap[property] = right;
  }

  return {
    left: Object.keys(leftMap).length > 0 ? leftMap : undefined,
    right: Object.keys(rightMap).length > 0 ? rightMap : undefined,
  };
}

/**
 * Split the clip `clipId` at timeline time `atTime` into two clips.
 * Boundary splits within MIN_CLIP_DURATION of either edge are no-ops that
 * return the original `clips` array and no ids.
 *
 * The left half keeps the original id and timelineStart; the right half gets
 * a new unique id, starts at `timelineStart + offset`, has duration
 * `originalDuration - offset`, and (for media kinds) `sourceIn + offset`.
 * Keyframes are clip-local; they are partitioned and shifted, inserting
 * boundary keyframes where needed so both halves preserve the animated
 * state at the split point.
 */
export function splitClipAtTime(
  clips: Clip[],
  clipId: string,
  atTime: number,
  newClipId?: string
): SplitResult {
  const index = clips.findIndex((clip) => clip.id === clipId);
  if (index < 0) return { clips };

  const clip = clips[index];
  const offset = atTime - clip.timelineStart;
  if (
    !Number.isFinite(offset) ||
    offset < MIN_CLIP_DURATION - EPSILON ||
    clip.duration - offset < MIN_CLIP_DURATION - EPSILON
  ) {
    return { clips };
  }

  const left = cloneClip(clip);
  const right = cloneClip(clip);

  const rightId = uniqueClipId(clips, newClipId);
  left.id = clip.id;
  left.duration = offset;

  right.id = rightId;
  right.timelineStart = clip.timelineStart + offset;
  right.duration = clip.duration - offset;
  if (clip.kind !== "motion_gfx") {
    right.sourceIn = clip.sourceIn + offset;
  }

  const partitioned = partitionKeyframes(clip, offset);
  if (clip.keyframes) {
    if (partitioned.left) left.keyframes = partitioned.left;
    else delete left.keyframes;
    if (partitioned.right) right.keyframes = partitioned.right;
    else delete right.keyframes;
  }

  const nextClips = [
    ...clips.slice(0, index),
    left,
    right,
    ...clips.slice(index + 1),
  ];
  return { clips: nextClips, leftId: left.id, rightId: right.id };
}

/**
 * Remove clips with ids in `clipIds`; returns a new array.
 * Any remaining effect strip whose `input1`/`input2` referenced a removed
 * clip has that reference cleared so auto-resolution can take over.
 */
export function deleteClips(clips: Clip[], clipIds: string[]): Clip[] {
  if (clipIds.length === 0) return clips;
  const remove = new Set(clipIds);
  const result: Clip[] = [];
  for (const clip of clips) {
    if (remove.has(clip.id)) continue;
    if (!clip.effect) {
      result.push(clip);
      continue;
    }
    const input1 = clip.effect.input1;
    const input2 = clip.effect.input2;
    const clear1 = input1 !== undefined && remove.has(input1);
    const clear2 = input2 !== undefined && remove.has(input2);
    if (!clear1 && !clear2) {
      result.push(clip);
      continue;
    }
    const effect: StripEffect = { ...clip.effect };
    if (clear1) delete effect.input1;
    if (clear2) delete effect.input2;
    result.push({ ...clip, effect });
  }
  return result;
}

export interface TrimOptions {
  /** Minimum resulting duration; defaults to MIN_CLIP_DURATION. */
  minDuration?: number;
}

function clampNumber(value: number, min: number, max: number): number {
  return Math.min(max, Math.max(min, value));
}

function shiftAndClampKeyframes(
  keyframes: Partial<Record<KeyframableProperty, Keyframe[]>> | undefined,
  shift: number,
  duration: number
): Partial<Record<KeyframableProperty, Keyframe[]>> | undefined {
  if (!keyframes) return undefined;
  const result: Partial<Record<KeyframableProperty, Keyframe[]>> = {};
  const entries = Object.entries(keyframes) as [
    KeyframableProperty,
    Keyframe[] | undefined,
  ][];
  const maxTime = Math.max(0, duration);
  for (const [property, frames] of entries) {
    if (!frames) continue;
    result[property] = frames
      .map((kf) => ({
        ...kf,
        time: clampNumber(kf.time + shift, 0, maxTime),
      }))
      .sort(byTime);
  }
  return result;
}

/**
 * Trim the start or end edge of a clip to `newTime` (a timeline time).
 * - "start": `newTime` is the new timeline start. Clamped to >= 0, >= 0
 *   sourceIn, and so duration stays >= minDuration. timelineStart, duration,
 *   and sourceIn update; keyframes shift and clamp.
 * - "end": `newTime` is the new timeline end. Duration is clamped to
 *   minDuration and `sourceDuration - sourceIn` when sourceDuration is set.
 *   Keyframes are clamped into [0, duration].
 */
export function trimClipEdge(
  clip: Clip,
  edge: "start" | "end",
  newTime: number,
  opts: TrimOptions = {}
): Clip {
  const requestedMin = opts.minDuration ?? MIN_CLIP_DURATION;
  const minDuration = Number.isFinite(requestedMin)
    ? Math.max(0.0001, requestedMin)
    : MIN_CLIP_DURATION;

  if (edge === "start") {
    const oldStart = clip.timelineStart;
    const oldEnd = oldStart + clip.duration;
    const sourceIn = Math.max(0, clip.sourceIn);
    const lower = Math.max(0, oldStart - sourceIn);
    const upper = oldEnd - minDuration;
    if (lower > upper) return cloneClip(clip);

    const requested = Number.isFinite(newTime) ? newTime : oldStart;
    const newStart = clampNumber(requested, lower, upper);
    const delta = newStart - oldStart;
    const newDuration = oldEnd - newStart;

    const next = cloneClip(clip);
    next.timelineStart = newStart;
    next.duration = newDuration;
    next.sourceIn = Math.max(0, sourceIn + delta);
    if (clip.keyframes) {
      next.keyframes = shiftAndClampKeyframes(
        clip.keyframes,
        -delta,
        newDuration
      );
    }
    return next;
  }

  const start = clip.timelineStart;
  const sourceIn = Math.max(0, clip.sourceIn);
  let maxDuration = Number.POSITIVE_INFINITY;
  if (clip.sourceDuration !== undefined) {
    const remaining = clip.sourceDuration - sourceIn;
    if (remaining < minDuration) return cloneClip(clip);
    maxDuration = remaining;
  }

  const minEnd = start + minDuration;
  const maxEnd = Number.isFinite(maxDuration)
    ? start + maxDuration
    : Number.POSITIVE_INFINITY;
  const requested = Number.isFinite(newTime) ? newTime : start + clip.duration;
  const clampedEnd = clampNumber(requested, minEnd, maxEnd);
  const newDuration = clampedEnd - start;

  const next = cloneClip(clip);
  next.sourceIn = sourceIn;
  next.duration = newDuration;
  if (clip.keyframes) {
    next.keyframes = shiftAndClampKeyframes(
      clip.keyframes,
      0,
      newDuration
    );
  }
  return next;
}

/** Move a clip to a new timeline start (clamped >= 0). */
export function moveClip(clip: Clip, newStart: number): Clip {
  const next = cloneClip(clip);
  next.timelineStart = Number.isFinite(newStart)
    ? Math.max(0, newStart)
    : clip.timelineStart;
  return next;
}

/** Insert or replace (by keyframe id) a keyframe; array stays sorted by time. */
export function upsertKeyframe(
  clip: Clip,
  property: KeyframableProperty,
  keyframe: Keyframe
): Clip {
  const next = cloneClip(clip);
  const map = next.keyframes ?? {};
  const frames = map[property] ? [...map[property]!] : [];
  const index = frames.findIndex((kf) => kf.id === keyframe.id);
  if (index >= 0) frames[index] = { ...keyframe };
  else frames.push({ ...keyframe });
  frames.sort(byTime);
  map[property] = frames;
  next.keyframes = map;
  return next;
}

/** Remove a keyframe by id; removes the property entry when it becomes empty. */
export function removeKeyframe(
  clip: Clip,
  property: KeyframableProperty,
  keyframeId: string
): Clip {
  const next = cloneClip(clip);
  if (!next.keyframes || !next.keyframes[property]) return next;
  const frames = next.keyframes[property]!.filter(
    (kf) => kf.id !== keyframeId
  );
  if (frames.length === 0) {
    delete next.keyframes[property];
    if (Object.keys(next.keyframes).length === 0) delete next.keyframes;
  } else {
    frames.sort(byTime);
    next.keyframes[property] = frames;
  }
  return next;
}

/** Change a keyframe's local time; array stays sorted by time. */
export function retimeKeyframe(
  clip: Clip,
  property: KeyframableProperty,
  keyframeId: string,
  newTime: number
): Clip {
  const next = cloneClip(clip);
  const frames = next.keyframes?.[property];
  if (!frames) return next;
  const index = frames.findIndex((kf) => kf.id === keyframeId);
  if (index < 0) return next;
  frames[index] = { ...frames[index], time: newTime };
  frames.sort(byTime);
  return next;
}

/** Maximum (timelineStart + duration) across clips, or 0 when empty. */
export function getTimelineDuration(clips: Clip[]): number {
  let max = 0;
  for (const clip of clips) {
    const end = clip.timelineStart + clip.duration;
    if (Number.isFinite(end) && end > max) max = end;
  }
  return max;
}

// ---------------------------------------------------------------------------
// Sequencer pure helpers (Task 03)
// ---------------------------------------------------------------------------

function isFiniteNumber(value: unknown): value is number {
  return typeof value === "number" && Number.isFinite(value);
}

function safeTimelineTime(value: unknown, fallback = 0): number {
  return isFiniteNumber(value) ? Math.max(0, value) : fallback;
}

function safePositiveDuration(value: unknown, fallback: number): number {
  return isFiniteNumber(value) && value > 0 ? value : fallback;
}

function rangesOverlap(
  aStart: number,
  aDuration: number,
  bStart: number,
  bDuration: number
): boolean {
  if (!(aDuration > 0) || !(bDuration > 0)) return false;
  const aEnd = aStart + aDuration;
  const bEnd = bStart + bDuration;
  return aStart < bEnd - EPSILON && aEnd > bStart + EPSILON;
}

/** True when `clip.locked` or its owning track is locked. */
export function isClipLocked(
  manifest: ProjectManifest,
  clip: Clip
): boolean {
  if (clip.locked) return true;
  const track = (manifest.tracks ?? []).find(
    (candidate) => candidate.id === clip.trackId
  );
  return Boolean(track?.locked);
}

function uniqueChannelTrackId(tracks: readonly Track[]): string {
  const used = new Set(tracks.map((track) => track.id));
  let n = 1;
  while (used.has(`track-channel-${n}`)) n += 1;
  return `track-channel-${n}`;
}

function channelMap(tracks: readonly Track[]): Map<number, Track> {
  const result = new Map<number, Track>();
  for (const track of tracks) {
    const channel = channelOfTrack(track, tracks);
    if (!result.has(channel)) result.set(channel, track);
  }
  return result;
}

function maxTrackChannel(tracks: readonly Track[]): number {
  let max = 0;
  for (const track of tracks) {
    const channel = channelOfTrack(track, tracks);
    if (channel > max) max = channel;
  }
  return max;
}

function minTrackOrder(tracks: readonly Track[]): number {
  let min: number | undefined;
  for (const track of tracks) {
    if (!isFiniteNumber(track.order)) continue;
    if (min === undefined || track.order < min) min = track.order;
  }
  return min ?? 0;
}

function maxTrackOrder(tracks: readonly Track[]): number {
  let max: number | undefined;
  for (const track of tracks) {
    if (!isFiniteNumber(track.order)) continue;
    if (max === undefined || track.order > max) max = track.order;
  }
  return max ?? 0;
}

export interface AddChannelResult {
  manifest: ProjectManifest;
  track: Track;
}

/**
 * Append a generic `"channel"` track at the top of the stack
 * (`channel = maxExisting + 1`, `order = minOrder - 1`).
 */
export function addChannelToManifest(
  manifest: ProjectManifest,
  name?: string
): AddChannelResult {
  const tracks = manifest.tracks ?? [];
  const channel = maxTrackChannel(tracks) + 1;
  const track: Track = {
    id: uniqueChannelTrackId(tracks),
    kind: "channel",
    name:
      typeof name === "string" && name.trim().length > 0
        ? name.trim()
        : `Channel ${channel}`,
    muted: false,
    hidden: false,
    locked: false,
    order: tracks.length > 0 ? minTrackOrder(tracks) - 1 : 0,
    channel,
  };
  return {
    manifest: { ...manifest, tracks: [...tracks, track] },
    track,
  };
}

export interface RemoveChannelOptions {
  /** Reassign strips on the removed channel to an existing target track. */
  moveToTrackId?: string;
  /** Alias for `moveToTrackId`. */
  targetTrackId?: string;
  /** Delete strips on the removed channel. */
  deleteStrips?: boolean;
  /** Alias for `deleteStrips`. */
  delete?: boolean;
  /** Explicit strategy form (`"delete"` or `"move"`). */
  strategy?: "delete" | "move";
}

/**
 * Remove a channel track. A non-empty channel is refused (returns the input
 * manifest unchanged) unless a move or delete strategy is supplied. Locked
 * tracks are never removed.
 */
export function removeChannelFromManifest(
  manifest: ProjectManifest,
  trackId: string,
  options: RemoveChannelOptions = {}
): ProjectManifest {
  const tracks = manifest.tracks ?? [];
  const track = tracks.find((candidate) => candidate.id === trackId);
  if (!track || track.locked) return manifest;

  const clipsOnTrack = manifest.clips.filter(
    (clip) => clip.trackId === trackId
  );
  const deleteStrips =
    options.deleteStrips === true ||
    options.delete === true ||
    options.strategy === "delete";
  let nextClips = manifest.clips;

  if (clipsOnTrack.length > 0) {
    if (deleteStrips) {
      nextClips = deleteClips(
        manifest.clips,
        clipsOnTrack.map((clip) => clip.id)
      );
    } else if (options.moveToTrackId || options.targetTrackId) {
      const targetId = options.moveToTrackId ?? options.targetTrackId;
      const target = tracks.find((candidate) => candidate.id === targetId);
      if (!target || target.id === trackId || target.locked) return manifest;
      nextClips = manifest.clips.map((clip) =>
        clip.trackId === trackId
          ? { ...clip, trackId: target.id, kind: target.kind }
          : clip
      );
    } else {
      return manifest;
    }
  }

  return {
    ...manifest,
    tracks: tracks.filter((candidate) => candidate.id !== trackId),
    clips: nextClips,
  };
}

export interface FindFreeChannelOptions {
  /** Minimum candidate channel (default 1). */
  startChannel?: number;
  /**
   * When set, only existing tracks of this kind may be reused; occupied
   * channels of other kinds are skipped and new tracks are created with this
   * kind. Imported media uses `"channel"` to avoid polluting semantic tracks.
   */
  trackKind?: TrackKind;
  /** Name for a newly created channel track. */
  name?: string;
}

export interface FreeChannelResult {
  manifest: ProjectManifest;
  channel: number;
  track: Track;
  created: boolean;
}

/**
 * Find the lowest positive channel whose track has no overlapping strip in
 * `[start, start + duration)`. Muted/hidden channels still count for
 * collision. Locked tracks are skipped. Creates a new channel track when the
 * chosen channel does not exist (e.g. all existing channels are occupied).
 */
export function findFreeChannelForRange(
  manifest: ProjectManifest,
  start: number,
  duration: number,
  options: FindFreeChannelOptions = {}
): FreeChannelResult {
  const tracks = manifest.tracks ?? [];
  const byChannel = channelMap(tracks);
  const clips = manifest.clips ?? [];
  const rangeStart = safeTimelineTime(start, 0);
  const rangeDuration = isFiniteNumber(duration) ? Math.max(0, duration) : 0;
  const requestedStart = isFiniteNumber(options.startChannel)
    ? Math.max(1, Math.floor(options.startChannel))
    : 1;
  const maxExisting = maxTrackChannel(tracks);

  for (let candidate = requestedStart; candidate < requestedStart + 10000; candidate++) {
    const existing = byChannel.get(candidate);
    if (existing) {
      if (options.trackKind && existing.kind !== options.trackKind) continue;
      if (existing.locked) continue;
      const collides = clips.some(
        (clip) =>
          clip.trackId === existing.id &&
          rangesOverlap(
            safeTimelineTime(clip.timelineStart, 0),
            isFiniteNumber(clip.duration) ? clip.duration : 0,
            rangeStart,
            rangeDuration
          )
      );
      if (collides) continue;
      return {
        manifest,
        channel: candidate,
        track: existing,
        created: false,
      };
    }

    const kind: TrackKind = options.trackKind ?? "channel";
    const order =
      tracks.length === 0
        ? 0
        : candidate > maxExisting
          ? minTrackOrder(tracks) - 1
          : maxTrackOrder(tracks) + 1;
    const track: Track = {
      id: uniqueChannelTrackId(tracks),
      kind,
      name:
        typeof options.name === "string" && options.name.trim().length > 0
          ? options.name.trim()
          : `Channel ${candidate}`,
      muted: false,
      hidden: false,
      locked: false,
      order,
      channel: candidate,
    };
    return {
      manifest: { ...manifest, tracks: [...tracks, track] },
      channel: candidate,
      track,
      created: true,
    };
  }

  // Unreachable in practice; return a safe fallback on the highest channel.
  const fallbackChannel = maxExisting + 1;
  const track: Track = {
    id: uniqueChannelTrackId(tracks),
    kind: options.trackKind ?? "channel",
    name: options.name?.trim() || `Channel ${fallbackChannel}`,
    muted: false,
    hidden: false,
    locked: false,
    order: tracks.length > 0 ? minTrackOrder(tracks) - 1 : 0,
    channel: fallbackChannel,
  };
  return {
    manifest: { ...manifest, tracks: [...tracks, track] },
    channel: fallbackChannel,
    track,
    created: true,
  };
}

interface GeneratedStripSpec {
  stripType: StripType;
  atTime?: number;
  timelineStart?: number;
  duration?: number;
  defaultDuration?: number;
  startChannel?: number;
  trackKind?: TrackKind;
  channelName?: string;
  name?: string;
  fields?: Partial<Clip>;
}

export interface CreateStripResult {
  manifest: ProjectManifest;
  clip: Clip;
}

function createGeneratedStrip(
  manifest: ProjectManifest,
  spec: GeneratedStripSpec
): CreateStripResult | null {
  if (!manifest) return null;
  const start = safeTimelineTime(spec.atTime ?? spec.timelineStart, 0);
  const fallbackDuration = spec.defaultDuration ?? DEFAULT_STRIP_DURATION;
  const duration = safePositiveDuration(spec.duration, fallbackDuration);
  const found = findFreeChannelForRange(manifest, start, duration, {
    startChannel: spec.startChannel,
    trackKind: spec.trackKind,
    name: spec.channelName,
  });
  const clip: Clip = {
    id: generateId("clip"),
    trackId: found.track.id,
    kind: found.track.kind,
    name: spec.name ?? spec.stripType,
    timelineStart: start,
    duration,
    sourceIn: 0,
    transform: { ...DEFAULT_CLIP_TRANSFORM },
    volume: 1,
    stripType: spec.stripType,
    ...(spec.fields ?? {}),
  };
  return {
    manifest: {
      ...found.manifest,
      clips: [...found.manifest.clips, clip],
    },
    clip,
  };
}

export interface CreateColorStripInput {
  atTime?: number;
  timelineStart?: number;
  duration?: number;
  color?: string;
  /** Target channel; alias of `startChannel`. */
  channel?: number;
  startChannel?: number;
  trackKind?: TrackKind;
  name?: string;
}

export function createColorStrip(
  manifest: ProjectManifest,
  input: CreateColorStripInput = {}
): CreateStripResult | null {
  const color =
    typeof input.color === "string" && input.color.trim().length > 0
      ? input.color.trim()
      : DEFAULT_COLOR_STRIP_COLOR;
  return createGeneratedStrip(manifest, {
    stripType: "color",
    atTime: input.atTime ?? input.timelineStart,
    duration: input.duration,
    startChannel: input.startChannel ?? input.channel,
    trackKind: input.trackKind,
    name: input.name ?? "Color",
    fields: { color },
  });
}

export interface CreateTextStripInput {
  atTime?: number;
  timelineStart?: number;
  duration?: number;
  text?: string;
  color?: string;
  size?: number;
  textData?: Partial<TextStripData>;
  /** Target channel; alias of `startChannel`. */
  channel?: number;
  startChannel?: number;
  trackKind?: TrackKind;
  name?: string;
}

export function createTextStrip(
  manifest: ProjectManifest,
  input: CreateTextStripInput = {}
): CreateStripResult | null {
  const height =
    isFiniteNumber(manifest?.height) && manifest.height > 0
      ? manifest.height
      : 1080;
  const text =
    input.text ??
    input.textData?.text ??
    "Text";
  const size =
    isFiniteNumber(input.textData?.size) && input.textData!.size > 0
      ? input.textData!.size
      : isFiniteNumber(input.size) && input.size > 0
        ? input.size
        : height * DEFAULT_TEXT_SIZE_RATIO;
  const color =
    input.textData?.color ?? input.color ?? DEFAULT_TEXT_STRIP_COLOR;
  const textData: TextStripData = {
    ...(input.textData ?? {}),
    text,
    size,
    color,
    align: input.textData?.align ?? "left",
  };
  return createGeneratedStrip(manifest, {
    stripType: "text",
    atTime: input.atTime ?? input.timelineStart,
    duration: input.duration,
    startChannel: input.startChannel ?? input.channel,
    trackKind: input.trackKind,
    name: input.name ?? text,
    fields: { text: textData },
  });
}

export interface CreateAdjustmentStripInput {
  atTime?: number;
  timelineStart?: number;
  duration?: number;
  /** Target channel; alias of `startChannel`. */
  channel?: number;
  startChannel?: number;
  trackKind?: TrackKind;
  name?: string;
}

export function createAdjustmentStrip(
  manifest: ProjectManifest,
  input: CreateAdjustmentStripInput = {}
): CreateStripResult | null {
  return createGeneratedStrip(manifest, {
    stripType: "adjustment",
    atTime: input.atTime ?? input.timelineStart,
    duration: input.duration,
    startChannel: input.startChannel ?? input.channel,
    trackKind: input.trackKind,
    name: input.name ?? "Adjustment",
  });
}

export interface CreateMediaStripInput {
  atTime?: number;
  timelineStart?: number;
  duration?: number;
  /** Target channel; alias of `startChannel`. */
  channel?: number;
  startChannel?: number;
  trackKind?: TrackKind;
  name?: string;
  sourcePath?: string;
  sourceIn?: number;
  sourceDuration?: number;
  waveformPeaks?: number[];
  metadata?: MediaMetadata;
  color?: string;
}

function createMediaStripOfType(
  manifest: ProjectManifest,
  stripType: "movie" | "image" | "sound",
  input: CreateMediaStripInput = {}
): CreateStripResult | null {
  if (!manifest) return null;
  const metadata = input.metadata;
  const metaDuration =
    metadata && isFiniteNumber(metadata.duration) ? metadata.duration : undefined;
  const fallbackDuration =
    stripType === "image"
      ? DEFAULT_IMAGE_STRIP_DURATION
      : DEFAULT_STRIP_DURATION;
  const duration =
    input.duration !== undefined
      ? safePositiveDuration(input.duration, fallbackDuration)
      : metaDuration !== undefined && metaDuration > 0
        ? metaDuration
        : fallbackDuration;
  const sourcePath = input.sourcePath ?? metadata?.assetPath;
  const fileName =
    metadata?.fileName ??
    (typeof sourcePath === "string" && sourcePath.length > 0
      ? sourcePath.split(/[\\/]/).pop() || sourcePath
      : stripType === "sound"
        ? "Sound"
        : stripType === "image"
          ? "Image"
          : "Movie");
  const sourceIn = safeTimelineTime(input.sourceIn, 0);
  const resolvedSourceDuration =
    input.sourceDuration !== undefined
      ? input.sourceDuration
      : metaDuration;
  const peaks = input.waveformPeaks ?? metadata?.waveformPeaks;
  const fields: Partial<Clip> = {
    sourceIn,
    ...(sourcePath !== undefined ? { sourcePath } : {}),
    ...(isFiniteNumber(resolvedSourceDuration) && resolvedSourceDuration > 0
      ? { sourceDuration: resolvedSourceDuration }
      : {}),
    ...(peaks ? { waveformPeaks: [...peaks] } : {}),
  };
  return createGeneratedStrip(manifest, {
    stripType,
    atTime: input.atTime ?? input.timelineStart,
    duration,
    startChannel: input.startChannel ?? input.channel,
    trackKind: input.trackKind,
    name: input.name ?? fileName,
    fields,
  });
}

export function createMovieStrip(
  manifest: ProjectManifest,
  input: CreateMediaStripInput = {}
): CreateStripResult | null {
  return createMediaStripOfType(manifest, "movie", input);
}

export function createImageStrip(
  manifest: ProjectManifest,
  input: CreateMediaStripInput = {}
): CreateStripResult | null {
  return createMediaStripOfType(manifest, "image", input);
}

export function createSoundStrip(
  manifest: ProjectManifest,
  input: CreateMediaStripInput = {}
): CreateStripResult | null {
  return createMediaStripOfType(manifest, "sound", input);
}

export function createMediaStrip(
  manifest: ProjectManifest,
  stripType: "movie" | "image" | "sound",
  input: CreateMediaStripInput = {}
): CreateStripResult | null {
  return createMediaStripOfType(manifest, stripType, input);
}

export interface CreateStripInput extends CreateMediaStripInput {
  stripType?: StripType;
  /** Alias for `stripType` for callers using a discriminated `type` key. */
  type?: StripType;
  text?: string;
  size?: number;
  textData?: Partial<TextStripData>;
  effectType?: EffectStripType;
  inputClipIds?: string[];
}

/**
 * Generic strip builder dispatching on `stripType` (or `type`).
 * `motion` strips are template-owned and not generated here (returns null).
 */
export function createStrip(
  manifest: ProjectManifest,
  input: CreateStripInput
): CreateStripResult | null {
  const stripType = input.stripType ?? input.type;
  switch (stripType) {
    case "movie":
      return createMovieStrip(manifest, input);
    case "image":
      return createImageStrip(manifest, input);
    case "sound":
      return createSoundStrip(manifest, input);
    case "color":
      return createColorStrip(manifest, input);
    case "text":
      return createTextStrip(manifest, input);
    case "adjustment":
      return createAdjustmentStrip(manifest, input);
    case "effect":
      if (!input.effectType) return null;
      return addEffectStripToManifest(
        manifest,
        input.effectType,
        input.inputClipIds ?? []
      );
    default:
      return null;
  }
}

export interface EffectStripPlacementOptions {
  /** Reserved for callers that want to reason about placement time; the
   *  effect window itself always follows the resolved input strips. */
  atTime?: number;
}

/**
 * Normalize the duration of a speed effect at creation time:
 * `outputDuration = inputDuration / speed`. Non-speed effects and invalid
 * values return the input (or `MIN_CLIP_DURATION` for invalid duration).
 * Subsequent speed edits intentionally do not auto-resize the strip.
 */
export function normalizeClipDuration(
  inputDuration: number,
  typeOrSpeed?:
    | number
    | EffectStripType
    | Pick<StripEffect, "type" | "speed">,
  maybeSpeed?: number
): number {
  let type: EffectStripType | undefined;
  let speed = 1;
  if (typeof typeOrSpeed === "number") {
    speed = typeOrSpeed;
  } else if (typeof typeOrSpeed === "string") {
    type = typeOrSpeed;
    speed = maybeSpeed ?? 1;
  } else if (typeOrSpeed && typeof typeOrSpeed === "object") {
    type = typeOrSpeed.type;
    speed = typeOrSpeed.speed ?? 1;
  }
  if (type !== undefined && type !== "speed") {
    return inputDuration;
  }
  if (!(isFiniteNumber(inputDuration) && inputDuration > 0)) {
    return MIN_CLIP_DURATION;
  }
  if (!(isFiniteNumber(speed) && speed > 0)) speed = 1;
  return Math.max(MIN_CLIP_DURATION, inputDuration / speed);
}

/**
 * Create a Blender-style effect strip above its inputs.
 * - Two-input effects span the overlap of both inputs' ranges.
 * - Single-input effects inherit the input range; `speed` uses the speed
 *   default / normalization rule for duration.
 * - Channel = `max(inputChannel) + 1` (or the next free channel above).
 * Returns null for unknown types, missing/invalid inputs, or no overlap.
 */
export function addEffectStripToManifest(
  manifest: ProjectManifest,
  type: EffectStripType,
  inputClipIds: readonly string[] = [],
  options?: EffectStripPlacementOptions | number
): CreateStripResult | null {
  if (!manifest || !EFFECT_TYPE_SET.has(type)) return null;
  const required = SINGLE_INPUT_EFFECT_SET.has(type) ? 1 : 2;
  const ids = Array.from(new Set(inputClipIds ?? []));
  if (ids.length !== required) return null;

  const clipById = new Map(manifest.clips.map((clip) => [clip.id, clip]));
  const selected: Clip[] = [];
  for (const id of ids) {
    const clip = clipById.get(id);
    if (!clip) return null;
    selected.push(clip);
  }

  const tracks = manifest.tracks ?? [];
  const channelForClip = (clip: Clip): number => {
    const track = tracks.find((candidate) => candidate.id === clip.trackId);
    return track ? channelOfTrack(track, tracks) : 1;
  };
  selected.sort((a, b) => {
    const channelDiff = channelForClip(a) - channelForClip(b);
    if (channelDiff !== 0) return channelDiff;
    const startDiff =
      safeTimelineTime(a.timelineStart, 0) -
      safeTimelineTime(b.timelineStart, 0);
    if (startDiff !== 0) return startDiff;
    return a.id.localeCompare(b.id);
  });

  const effectParams: Partial<StripEffect> = {
    ...(DEFAULT_EFFECT_PARAMS[type] ?? {}),
  };
  const maxInputChannel = Math.max(...selected.map(channelForClip));

  let start: number;
  let duration: number;
  if (required === 1) {
    const input = selected[0];
    start = safeTimelineTime(input.timelineStart, 0);
    const inputDuration = safePositiveDuration(
      input.duration,
      MIN_CLIP_DURATION
    );
    if (type === "speed") {
      const speed =
        isFiniteNumber(effectParams.speed) && effectParams.speed > 0
          ? effectParams.speed
          : 1;
      duration = normalizeClipDuration(inputDuration, "speed", speed);
    } else {
      duration = inputDuration;
    }
  } else {
    const [first, second] = selected;
    const firstStart = safeTimelineTime(first.timelineStart, 0);
    const secondStart = safeTimelineTime(second.timelineStart, 0);
    const firstEnd =
      firstStart + safePositiveDuration(first.duration, MIN_CLIP_DURATION);
    const secondEnd =
      secondStart + safePositiveDuration(second.duration, MIN_CLIP_DURATION);
    start = Math.max(firstStart, secondStart);
    const end = Math.min(firstEnd, secondEnd);
    if (!(end > start + EPSILON)) return null;
    duration = end - start;
  }

  // Accept the optional placement argument without changing derived timing.
  void options;
  if (!(duration > 0)) return null;

  const found = findFreeChannelForRange(manifest, start, duration, {
    startChannel: maxInputChannel + 1,
  });
  const effect: StripEffect = {
    type,
    ...effectParams,
    input1: selected[0].id,
    ...(required === 2 ? { input2: selected[1].id } : {}),
  };
  const clip: Clip = {
    id: generateId("clip"),
    trackId: found.track.id,
    kind: found.track.kind,
    name: EFFECT_STRIP_LABELS[type],
    timelineStart: start,
    duration,
    sourceIn: 0,
    transform: { ...DEFAULT_CLIP_TRANSFORM },
    volume: 1,
    stripType: "effect",
    effect,
  };
  return {
    manifest: {
      ...found.manifest,
      clips: [...found.manifest.clips, clip],
    },
    clip,
  };
}

export function modifierDefaults(
  type: StripModifierType
): Partial<StripModifier> {
  if (type === "brightness_contrast") {
    return { brightness: 0, contrast: 0 };
  }
  return { blur: 5 };
}

export function isValidModifierType(
  type: string
): type is StripModifierType {
  return MODIFIER_TYPE_SET.has(type as StripModifierType);
}

/** Move a clip to the existing track owning `channel`; rejects locked clips/tracks. */
export function moveClipToChannel(
  manifest: ProjectManifest,
  clipId: string,
  channel: number
): ProjectManifest {
  if (!manifest || !isFiniteNumber(channel) || channel < 1) return manifest;
  const index = manifest.clips.findIndex((clip) => clip.id === clipId);
  if (index < 0) return manifest;
  const clip = manifest.clips[index];
  if (isClipLocked(manifest, clip)) return manifest;
  const tracks = manifest.tracks ?? [];
  const target = tracks.find(
    (track) => channelOfTrack(track, tracks) === Math.floor(channel)
  );
  if (!target || target.locked) return manifest;
  if (clip.trackId === target.id) return manifest;
  const clips = [...manifest.clips];
  clips[index] = { ...clip, trackId: target.id, kind: target.kind };
  return { ...manifest, clips };
}

export interface DuplicateClipsResult {
  manifest: ProjectManifest;
  clipIds: string[];
}

/**
 * Duplicate unlocked clips in `selectedIds`, shifting copies by the selection
 * span (`max(end) - min(start)`) and remapping effect inputs when both the
 * effect and its input clip are part of the selection.
 */
export function duplicateClips(
  manifest: ProjectManifest,
  selectedIds: readonly string[]
): DuplicateClipsResult | null {
  if (!manifest || selectedIds.length === 0) return null;
  const selectedSet = new Set(selectedIds);
  const originals = manifest.clips.filter(
    (clip) => selectedSet.has(clip.id) && !isClipLocked(manifest, clip)
  );
  if (originals.length === 0) return null;

  const minStart = Math.min(
    ...originals.map((clip) => safeTimelineTime(clip.timelineStart, 0))
  );
  const maxEnd = Math.max(
    ...originals.map(
      (clip) =>
        safeTimelineTime(clip.timelineStart, 0) +
        safePositiveDuration(clip.duration, MIN_CLIP_DURATION)
    )
  );
  const span = Math.max(MIN_CLIP_DURATION, maxEnd - minStart);

  const idMap = new Map<string, string>();
  for (const original of originals) {
    idMap.set(original.id, generateId("clip"));
  }

  const copies = originals.map((original) => {
    const copy = cloneClip(original);
    copy.id = idMap.get(original.id)!;
    copy.timelineStart = Math.max(
      0,
      safeTimelineTime(original.timelineStart, 0) + span
    );
    if (copy.keyframes) {
      const nextFrames: Partial<
        Record<KeyframableProperty, Keyframe[]>
      > = {};
      for (const [property, frames] of Object.entries(copy.keyframes) as [
        KeyframableProperty,
        Keyframe[] | undefined,
      ][]) {
        if (!frames) continue;
        nextFrames[property] = frames.map((frame) => ({
          ...frame,
          id: generateId("kf"),
        }));
      }
      copy.keyframes = nextFrames;
    }
    if (copy.modifiers) {
      copy.modifiers = copy.modifiers.map((modifier) => ({
        ...modifier,
        id: generateId("modifier"),
      }));
    }
    if (copy.effect) {
      const effect: StripEffect = { ...copy.effect };
      if (effect.input1 && idMap.has(effect.input1)) {
        effect.input1 = idMap.get(effect.input1)!;
      }
      if (effect.input2 && idMap.has(effect.input2)) {
        effect.input2 = idMap.get(effect.input2)!;
      }
      copy.effect = effect;
    }
    return copy;
  });

  return {
    manifest: { ...manifest, clips: [...manifest.clips, ...copies] },
    clipIds: copies.map((copy) => copy.id),
  };
}

// --- Markers ---------------------------------------------------------------

function sortedMarkers(markers: readonly Marker[]): Marker[] {
  return [...markers].sort((a, b) => a.time - b.time);
}

export interface AddMarkerInput {
  time?: number;
  name?: string;
  color?: string;
}

export interface AddMarkerResult {
  manifest: ProjectManifest;
  marker: Marker;
}

export function addMarker(
  manifest: ProjectManifest,
  input: AddMarkerInput = {}
): AddMarkerResult {
  const existing = Array.isArray(manifest?.markers)
    ? manifest.markers
    : [];
  const time = safeTimelineTime(input.time, 0);
  const marker: Marker = {
    id: generateId("marker"),
    name:
      typeof input.name === "string" && input.name.trim().length > 0
        ? input.name.trim()
        : `Marker ${existing.length + 1}`,
    time,
    ...(typeof input.color === "string" && input.color.length > 0
      ? { color: input.color }
      : {}),
  };
  const nextMarkers = sortedMarkers([...existing, marker]);
  return {
    manifest: { ...manifest, markers: nextMarkers },
    marker,
  };
}

export function updateMarker(
  manifest: ProjectManifest,
  markerId: string,
  patch: Partial<Pick<Marker, "name" | "time" | "color">>
): ProjectManifest {
  const markers = Array.isArray(manifest?.markers)
    ? manifest.markers
    : [];
  const index = markers.findIndex((marker) => marker.id === markerId);
  if (index < 0) return manifest;
  const current = markers[index];
  const nextMarker: Marker = { ...current };
  if (typeof patch.name === "string") nextMarker.name = patch.name;
  if (isFiniteNumber(patch.time)) {
    nextMarker.time = Math.max(0, patch.time);
  }
  if ("color" in patch) {
    if (typeof patch.color === "string" && patch.color.length > 0) {
      nextMarker.color = patch.color;
    } else if (patch.color === undefined) {
      delete nextMarker.color;
    }
  }
  const nextMarkers = markers.slice();
  nextMarkers[index] = nextMarker;
  return {
    ...manifest,
    markers: sortedMarkers(nextMarkers),
  };
}

export function deleteMarker(
  manifest: ProjectManifest,
  markerId: string
): ProjectManifest {
  const markers = Array.isArray(manifest?.markers)
    ? manifest.markers
    : [];
  if (!markers.some((marker) => marker.id === markerId)) return manifest;
  return {
    ...manifest,
    markers: sortedMarkers(
      markers.filter((marker) => marker.id !== markerId)
    ),
  };
}

/** Return the next marker strictly after `time`, or null. */
export function nextMarker(
  manifest: ProjectManifest,
  time: number
): Marker | null {
  const markers = sortedMarkers(
    Array.isArray(manifest?.markers) ? manifest.markers : []
  );
  const from = isFiniteNumber(time) ? time : 0;
  for (const marker of markers) {
    if (marker.time > from + EPSILON) return marker;
  }
  return null;
}

/** Return the previous marker strictly before `time`, or null. */
export function prevMarker(
  manifest: ProjectManifest,
  time: number
): Marker | null {
  const markers = sortedMarkers(
    Array.isArray(manifest?.markers) ? manifest.markers : []
  );
  const from = isFiniteNumber(time) ? time : 0;
  for (let i = markers.length - 1; i >= 0; i--) {
    if (markers[i].time < from - EPSILON) return markers[i];
  }
  return null;
}
