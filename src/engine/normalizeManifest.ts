import {
  BLEND_MODES,
  EFFECT_STRIP_TYPES,
  STRIP_COLOR_TAGS,
  STRIP_FILTERS,
  STRIP_MODIFIER_TYPES,
  STRIP_TYPES,
  TEXT_ALIGNS,
  TEXT_VALIGNS,
  WIPE_TRANSITIONS,
  type BlendMode,
  type Clip,
  type ColorRgbTuple,
  type EffectStripType,
  type Marker,
  type ProjectManifest,
  type StripColorTag,
  type StripEffect,
  type StripFilter,
  type StripModifier,
  type StripModifierType,
  type StripType,
  type TextAlign,
  type TextStripData,
  type TextValign,
  type Track,
  type WipeTransition,
} from "../types/project";

const STRIP_TYPE_SET = new Set<string>(STRIP_TYPES);
const EFFECT_TYPE_SET = new Set<string>(EFFECT_STRIP_TYPES);
const BLEND_MODE_SET = new Set<string>(BLEND_MODES);
const MODIFIER_TYPE_SET = new Set<string>(STRIP_MODIFIER_TYPES);
const FILTER_SET = new Set<string>(STRIP_FILTERS);
const COLOR_TAG_SET = new Set<string>(STRIP_COLOR_TAGS);
const WIPE_TRANSITION_SET = new Set<string>(WIPE_TRANSITIONS);
const TEXT_ALIGN_SET = new Set<string>(TEXT_ALIGNS);
const TEXT_VALIGN_SET = new Set<string>(TEXT_VALIGNS);

const IMAGE_EXTENSIONS = [
  ".png",
  ".jpg",
  ".jpeg",
  ".webp",
  ".gif",
  ".bmp",
  ".svg",
  ".tif",
  ".tiff",
  ".avif",
  ".ico",
] as const;

const MIN_DURATION = 0.001;
const MIN_SCALE = 0.001;
const SOUND_OFFSET_MIN = -10;
const SOUND_OFFSET_MAX = 10;
/** Color-balance/curves channel tuples clamp to `[0, 2]` with neutral `1`. */
const MODIFIER_RGB_MIN = 0;
const MODIFIER_RGB_MAX = 2;
const DEFAULT_MODIFIER_RGB: ColorRgbTuple = [1, 1, 1];
const EQ_BAND_MIN = -12;
const EQ_BAND_MAX = 12;
const EQ_MIN_BANDS = 3;
const HEX_COLOR_RE =
  /^#(?:[0-9a-fA-F]{3}|[0-9a-fA-F]{4}|[0-9a-fA-F]{6}|[0-9a-fA-F]{8})$/;

function clamp(value: number, min: number, max: number): number {
  return Math.min(max, Math.max(min, value));
}

function isFiniteNumber(value: unknown): value is number {
  return typeof value === "number" && Number.isFinite(value);
}

function isPositiveInt(value: unknown): value is number {
  return (
    typeof value === "number" &&
    Number.isFinite(value) &&
    Number.isInteger(value) &&
    value >= 1
  );
}

function hasImageExtension(sourcePath: string | undefined): boolean {
  if (!sourcePath) return false;
  const clean = sourcePath.split(/[?#]/, 1)[0].toLowerCase();
  return IMAGE_EXTENSIONS.some((ext) => clean.endsWith(ext));
}

/**
 * Infer the default Blender-style `stripType` for a legacy clip that lacks one:
 * `motion_gfx` -> `"motion"`, `voice` -> `"sound"`, image `sourcePath` -> `"image"`,
 * otherwise `"movie"`.
 */
export function inferStripType(
  clip: Pick<Clip, "kind" | "sourcePath">
): StripType {
  if (clip.kind === "motion_gfx") return "motion";
  if (clip.kind === "voice") return "sound";
  if (hasImageExtension(clip.sourcePath)) return "image";
  return "movie";
}

function legacyDerivedChannels(tracks: readonly Track[]): Map<string, number> {
  const indexed = tracks.map((track, index) => ({ track, index }));
  indexed.sort((a, b) => {
    const orderA = Number.isFinite(a.track.order) ? a.track.order : 0;
    const orderB = Number.isFinite(b.track.order) ? b.track.order : 0;
    if (orderA !== orderB) return orderA - orderB;
    return a.index - b.index;
  });

  const result = new Map<string, number>();
  const total = indexed.length;
  for (let i = 0; i < total; i++) {
    result.set(indexed[i].track.id, total - i);
  }
  return result;
}

/**
 * Return the 1-based sequencer channel for `track`.
 * Explicit positive integer `channel` always wins; otherwise channels are
 * derived from `order` ascending so the top track gets the highest channel
 * (for default tracks: voice=1, a_cut=2, b_cut=3, motion_gfx=4).
 */
export function channelOfTrack(track: Track, tracks: readonly Track[]): number {
  if (typeof track.channel === "number" && Number.isFinite(track.channel)) {
    const floored = Math.floor(track.channel);
    if (floored >= 1) return floored;
  }

  const indexed = tracks.map((item, index) => ({ item, index }));
  indexed.sort((a, b) => {
    const orderA = Number.isFinite(a.item.order) ? a.item.order : 0;
    const orderB = Number.isFinite(b.item.order) ? b.item.order : 0;
    if (orderA !== orderB) return orderA - orderB;
    return a.index - b.index;
  });

  const foundIndex = indexed.findIndex(
    (entry) => entry.item === track || entry.item.id === track.id
  );
  if (foundIndex === -1) return 1;
  return indexed.length - foundIndex;
}

function normalizeTracks(tracks: readonly Track[]): Track[] {
  const derived = legacyDerivedChannels(tracks);
  const used = new Set<number>();
  const assigned = new Array<number>(tracks.length);

  // Pass 1: honor explicit valid channels first, bumping duplicates to next free integer.
  for (let i = 0; i < tracks.length; i++) {
    const raw = tracks[i].channel;
    if (typeof raw === "number" && Number.isFinite(raw) && Math.floor(raw) >= 1) {
      let candidate = Math.floor(raw);
      while (used.has(candidate)) {
        candidate += 1;
      }
      used.add(candidate);
      assigned[i] = candidate;
    }
  }

  // Pass 2: assign legacy-derived channels to tracks without an explicit one.
  for (let i = 0; i < tracks.length; i++) {
    if (isPositiveInt(assigned[i])) continue;
    let candidate = derived.get(tracks[i].id) ?? tracks.length - i;
    if (candidate < 1) candidate = 1;
    while (used.has(candidate)) {
      candidate += 1;
    }
    used.add(candidate);
    assigned[i] = candidate;
  }

  return tracks.map((track, i) => ({
    ...track,
    channel: assigned[i],
  }));
}

function normalizeEffect(effect: StripEffect | undefined): StripEffect | undefined {
  if (!effect || typeof effect !== "object") return undefined;
  if (typeof effect.type !== "string" || !EFFECT_TYPE_SET.has(effect.type)) {
    return undefined;
  }

  const normalized: StripEffect = {
    ...effect,
    type: effect.type as EffectStripType,
  };

  if (effect.transition !== undefined) {
    if (
      typeof effect.transition === "string" &&
      WIPE_TRANSITION_SET.has(effect.transition)
    ) {
      normalized.transition = effect.transition as WipeTransition;
    } else {
      delete normalized.transition;
    }
  }

  if (effect.blur !== undefined) {
    normalized.blur = Number.isFinite(effect.blur)
      ? clamp(effect.blur, 0, 100)
      : 0;
  }

  return normalized;
}

function normalizeText(text: TextStripData | undefined): TextStripData | undefined {
  if (!text || typeof text !== "object") return undefined;

  const normalized: TextStripData = {
    ...text,
    align:
      typeof text.align === "string" && TEXT_ALIGN_SET.has(text.align)
        ? (text.align as TextAlign)
        : "left",
  };

  if (text.valign !== undefined) {
    if (typeof text.valign === "string" && TEXT_VALIGN_SET.has(text.valign)) {
      normalized.valign = text.valign as TextValign;
    } else {
      delete normalized.valign;
    }
  }

  return normalized;
}

function normalizeRgbTuple(value: unknown): ColorRgbTuple {
  if (!Array.isArray(value)) return [...DEFAULT_MODIFIER_RGB] as ColorRgbTuple;
  const tuple: ColorRgbTuple = [...DEFAULT_MODIFIER_RGB] as ColorRgbTuple;
  for (let i = 0; i < 3; i++) {
    const entry = value[i];
    tuple[i] = isFiniteNumber(entry)
      ? clamp(entry, MODIFIER_RGB_MIN, MODIFIER_RGB_MAX)
      : DEFAULT_MODIFIER_RGB[i];
  }
  return tuple;
}

function normalizeEqBands(value: unknown): number[] {
  const bands: number[] = [];
  if (Array.isArray(value)) {
    for (const raw of value) {
      bands.push(
        isFiniteNumber(raw) ? clamp(raw, EQ_BAND_MIN, EQ_BAND_MAX) : 0
      );
    }
  }
  // Keep at least three bands (low/mid/high); extra bands are preserved.
  while (bands.length < EQ_MIN_BANDS) bands.push(0);
  return bands;
}

function normalizeModifiers(
  modifiers: readonly StripModifier[] | undefined
): StripModifier[] | undefined {
  if (!Array.isArray(modifiers)) return undefined;

  const kept: StripModifier[] = [];
  for (const mod of modifiers) {
    if (!mod || typeof mod !== "object") continue;
    if (typeof mod.type !== "string" || !MODIFIER_TYPE_SET.has(mod.type)) {
      continue;
    }
    // Required stable identifier; invalid modifiers are dropped.
    if (typeof mod.id !== "string") continue;
    const id = mod.id.trim();
    if (id.length === 0) continue;

    const next: StripModifier = {
      ...mod,
      id,
      type: mod.type as StripModifierType,
      enabled: typeof mod.enabled === "boolean" ? mod.enabled : true,
    };

    if (mod.name !== undefined) {
      if (typeof mod.name === "string" && mod.name.trim().length > 0) {
        next.name = mod.name.trim();
      } else {
        delete next.name;
      }
    }

    if (mod.maskInfluence !== undefined) {
      next.maskInfluence = isFiniteNumber(mod.maskInfluence)
        ? clamp(mod.maskInfluence, 0, 1)
        : 1;
    }
    if (mod.brightness !== undefined) {
      next.brightness = isFiniteNumber(mod.brightness)
        ? clamp(mod.brightness, -1, 1)
        : 0;
    }
    if (mod.contrast !== undefined) {
      next.contrast = isFiniteNumber(mod.contrast)
        ? clamp(mod.contrast, -100, 100)
        : 0;
    }
    if (mod.blur !== undefined) {
      next.blur = isFiniteNumber(mod.blur) ? clamp(mod.blur, 0, 100) : 0;
    }
    if (mod.lift !== undefined) {
      next.lift = normalizeRgbTuple(mod.lift);
    }
    if (mod.gamma !== undefined) {
      next.gamma = normalizeRgbTuple(mod.gamma);
    }
    if (mod.gain !== undefined) {
      next.gain = normalizeRgbTuple(mod.gain);
    }
    if (mod.hueShift !== undefined) {
      next.hueShift = isFiniteNumber(mod.hueShift)
        ? clamp(mod.hueShift, -180, 180)
        : 0;
    }
    if (mod.satShift !== undefined) {
      next.satShift = isFiniteNumber(mod.satShift)
        ? clamp(mod.satShift, -1, 2)
        : 0;
    }
    if (mod.valShift !== undefined) {
      next.valShift = isFiniteNumber(mod.valShift)
        ? clamp(mod.valShift, -1, 2)
        : 0;
    }
    if (mod.whiteColor !== undefined) {
      const raw =
        typeof mod.whiteColor === "string" ? mod.whiteColor.trim() : "";
      next.whiteColor = HEX_COLOR_RE.test(raw) ? raw : "#FFFFFF";
    }
    if (mod.toneKey !== undefined) {
      next.toneKey = isFiniteNumber(mod.toneKey)
        ? clamp(mod.toneKey, 0.01, 1)
        : 0.18;
    }
    if (mod.eqBands !== undefined) {
      next.eqBands = normalizeEqBands(mod.eqBands);
    }

    kept.push(next);
  }

  if (modifiers.length === 0) return [];
  return kept.length > 0 ? kept : undefined;
}

function normalizeClip(clip: Clip): Clip {
  const next: Clip = { ...clip };

  // Duration > 0
  next.duration =
    Number.isFinite(clip.duration) && clip.duration > 0
      ? clip.duration
      : MIN_DURATION;

  // Transform clamping (opacity 0..1, scale > 0)
  const transform = clip.transform ?? {
    x: 0,
    y: 0,
    scale: 1,
    rotation: 0,
    opacity: 1,
  };
  next.transform = {
    ...transform,
    scale: Number.isFinite(transform.scale)
      ? Math.max(MIN_SCALE, transform.scale)
      : 1,
    opacity: Number.isFinite(transform.opacity)
      ? clamp(transform.opacity, 0, 1)
      : 1,
  };
  if (transform.scaleX !== undefined) {
    next.transform.scaleX = Number.isFinite(transform.scaleX)
      ? Math.max(MIN_SCALE, transform.scaleX)
      : 1;
  }
  if (transform.scaleY !== undefined) {
    next.transform.scaleY = Number.isFinite(transform.scaleY)
      ? Math.max(MIN_SCALE, transform.scaleY)
      : 1;
  }
  if (transform.originX !== undefined) {
    next.transform.originX = Number.isFinite(transform.originX)
      ? transform.originX
      : 0.5;
  }
  if (transform.originY !== undefined) {
    next.transform.originY = Number.isFinite(transform.originY)
      ? transform.originY
      : 0.5;
  }

  // Enum validation / fallback
  if (
    typeof clip.stripType === "string" &&
    STRIP_TYPE_SET.has(clip.stripType)
  ) {
    next.stripType = clip.stripType as StripType;
  } else {
    next.stripType = inferStripType(clip);
  }

  if (clip.blendMode !== undefined) {
    if (
      typeof clip.blendMode === "string" &&
      BLEND_MODE_SET.has(clip.blendMode)
    ) {
      next.blendMode = clip.blendMode as BlendMode;
    } else {
      delete next.blendMode;
    }
  }

  if (clip.filter !== undefined) {
    if (typeof clip.filter === "string" && FILTER_SET.has(clip.filter)) {
      next.filter = clip.filter as StripFilter;
    } else {
      delete next.filter;
    }
  }

  if (clip.colorTag !== undefined) {
    if (typeof clip.colorTag === "string" && COLOR_TAG_SET.has(clip.colorTag)) {
      next.colorTag = clip.colorTag as StripColorTag;
    } else {
      delete next.colorTag;
    }
  }

  if (clip.effect !== undefined) {
    const effect = normalizeEffect(clip.effect);
    if (effect) next.effect = effect;
    else delete next.effect;
  }

  if (clip.text !== undefined) {
    const text = normalizeText(clip.text);
    if (text) next.text = text;
    else delete next.text;
  }

  if (clip.modifiers !== undefined) {
    const modifiers = normalizeModifiers(clip.modifiers);
    if (modifiers !== undefined) next.modifiers = modifiers;
    else delete next.modifiers;
  }

  if (clip.saturation !== undefined) {
    next.saturation = Number.isFinite(clip.saturation)
      ? Math.max(0, clip.saturation)
      : 1;
  }

  if (clip.multiply !== undefined) {
    next.multiply = Number.isFinite(clip.multiply)
      ? Math.max(0, clip.multiply)
      : 1;
  }

  if (clip.connectedGroupId !== undefined) {
    if (typeof clip.connectedGroupId === "string") {
      const trimmed = clip.connectedGroupId.trim();
      if (trimmed.length > 0) next.connectedGroupId = trimmed;
      else delete next.connectedGroupId;
    } else {
      delete next.connectedGroupId;
    }
  }

  if (clip.reverseFrames !== undefined) {
    if (typeof clip.reverseFrames === "boolean") {
      next.reverseFrames = clip.reverseFrames;
    } else {
      delete next.reverseFrames;
    }
  }

  if (clip.showWaveform !== undefined) {
    if (typeof clip.showWaveform === "boolean") {
      next.showWaveform = clip.showWaveform;
    } else {
      delete next.showWaveform;
    }
  }

  if (clip.multiplyAlpha !== undefined) {
    if (typeof clip.multiplyAlpha === "boolean") {
      next.multiplyAlpha = clip.multiplyAlpha;
    } else {
      delete next.multiplyAlpha;
    }
  }

  if (clip.soundOffset !== undefined) {
    if (isFiniteNumber(clip.soundOffset)) {
      next.soundOffset = clamp(
        clip.soundOffset,
        SOUND_OFFSET_MIN,
        SOUND_OFFSET_MAX
      );
    } else {
      delete next.soundOffset;
    }
  }

  if (clip.pan !== undefined) {
    if (isFiniteNumber(clip.pan)) {
      next.pan = clamp(clip.pan, -2, 2);
    } else {
      delete next.pan;
    }
  }

  if (clip.strobe !== undefined) {
    if (isFiniteNumber(clip.strobe)) {
      next.strobe = Math.max(1, clip.strobe);
    } else {
      delete next.strobe;
    }
  }

  if (clip.holdStart !== undefined) {
    if (isFiniteNumber(clip.holdStart)) {
      next.holdStart = Math.max(0, clip.holdStart);
    } else {
      delete next.holdStart;
    }
  }

  if (clip.holdEnd !== undefined) {
    if (isFiniteNumber(clip.holdEnd)) {
      next.holdEnd = Math.max(0, clip.holdEnd);
    } else {
      delete next.holdEnd;
    }
  }

  if (clip.colorWidth !== undefined) {
    if (isFiniteNumber(clip.colorWidth)) {
      next.colorWidth = Math.max(1, clip.colorWidth);
    } else {
      delete next.colorWidth;
    }
  }

  if (clip.colorHeight !== undefined) {
    if (isFiniteNumber(clip.colorHeight)) {
      next.colorHeight = Math.max(1, clip.colorHeight);
    } else {
      delete next.colorHeight;
    }
  }

  if (clip.metaClips !== undefined) {
    if (Array.isArray(clip.metaClips)) {
      next.metaClips = clip.metaClips
        .filter(
          (nested): nested is Clip =>
            Boolean(nested && typeof nested === "object")
        )
        .map(normalizeClip);
    } else {
      delete next.metaClips;
    }
  }

  return next;
}

function normalizeMarkers(
  markers: readonly Marker[] | undefined
): Marker[] | undefined {
  if (!Array.isArray(markers)) return undefined;
  return markers
    .map((marker) => ({
      ...marker,
      time: Number.isFinite(marker.time) ? Math.max(0, marker.time) : 0,
    }))
    .sort((a, b) => a.time - b.time);
}

/**
 * Return a normalized copy of `manifest` without mutating the input.
 * Safe to run repeatedly: `normalizeManifest(normalizeManifest(m))` deep-equals
 * `normalizeManifest(m)`.
 */
export function normalizeManifest(manifest: ProjectManifest): ProjectManifest {
  const next: ProjectManifest = {
    ...manifest,
    tracks: Array.isArray(manifest.tracks) ? normalizeTracks(manifest.tracks) : [],
    clips: Array.isArray(manifest.clips)
      ? manifest.clips
          .filter(
            (clip): clip is Clip => Boolean(clip && typeof clip === "object")
          )
          .map(normalizeClip)
      : [],
  };

  if (manifest.markers !== undefined) {
    const markers = normalizeMarkers(manifest.markers);
    if (markers !== undefined) next.markers = markers;
    else delete next.markers;
  }

  if (manifest.startFrame !== undefined) {
    next.startFrame = Number.isFinite(manifest.startFrame)
      ? Math.max(0, Math.floor(manifest.startFrame))
      : 0;
  }

  if (manifest.endFrame !== undefined) {
    const minEnd = next.startFrame ?? 0;
    next.endFrame = Number.isFinite(manifest.endFrame)
      ? Math.max(minEnd, Math.floor(manifest.endFrame))
      : minEnd;
  }

  if (manifest.previewRange !== undefined) {
    if (manifest.previewRange && typeof manifest.previewRange === "object") {
      const start = Number.isFinite(manifest.previewRange.start)
        ? Math.max(0, manifest.previewRange.start)
        : 0;
      const end = Number.isFinite(manifest.previewRange.end)
        ? Math.max(start, manifest.previewRange.end)
        : start;
      next.previewRange = {
        enabled: Boolean(manifest.previewRange.enabled),
        start,
        end,
      };
    } else {
      delete next.previewRange;
    }
  }

  if (manifest.colorManagement !== undefined) {
    if (manifest.colorManagement && typeof manifest.colorManagement === "object") {
      const rawVt = manifest.colorManagement.viewTransform;
      const viewTransform =
        rawVt === "agx" || rawVt === "filmic" || rawVt === "standard"
          ? rawVt
          : "standard";
      next.colorManagement = {
        viewTransform,
        exposure: Number.isFinite(manifest.colorManagement.exposure)
          ? clamp(manifest.colorManagement.exposure, -10, 10)
          : 0,
        gamma: Number.isFinite(manifest.colorManagement.gamma)
          ? clamp(manifest.colorManagement.gamma, 0.1, 5)
          : 1,
      };
    } else {
      delete next.colorManagement;
    }
  }

  return next;
}
