import { create } from "zustand";
import {
  BLEND_MODES,
  STRIP_COLOR_TAGS,
  type BlendMode,
  type Clip,
  type ClipTransform,
  type EasingType,
  type EffectStripType,
  type Keyframe,
  type KeyframableProperty,
  type Marker,
  type MediaMetadata,
  type ProjectManifest,
  type PropValue,
  type StripColorTag,
  type StripEffect,
  type StripModifier,
  type StripModifierType,
  type TextStripData,
  type ToolMode,
  type Track,
  type TrackKind,
} from "../types/project";
import { importMedia } from "../lib/tauriBridge";
import { normalizeManifest } from "../engine/normalizeManifest";
import {
  addChannelToManifest,
  addEffectStripToManifest,
  addMarker as addMarkerToManifest,
  cloneClip,
  createAdjustmentStrip,
  createColorStrip,
  createMediaStrip,
  createTextStrip,
  deleteClips,
  deleteMarker as deleteMarkerFromManifest,
  duplicateClips,
  generateId,
  getTimelineDuration,
  isClipLocked,
  moveClip as moveClipPure,
  moveClipToChannel as moveClipToChannelPure,
  modifierDefaults,
  isValidModifierType,
  removeChannelFromManifest,
  removeKeyframe as removeKeyframePure,
  retimeKeyframe as retimeKeyframePure,
  splitClipAtTime,
  trimClipEdge,
  updateMarker as updateMarkerInManifest,
  upsertKeyframe,
  type TrimOptions,
} from "../engine/timelineOps";

export const MIN_ZOOM = 10;
export const MAX_ZOOM = 400;
export const DEFAULT_ZOOM = 60;
export const MAX_HISTORY = 100;

const ZOOM_FACTOR = 1.25;

export interface SnapSettings {
  snapToMarkers: boolean;
  snapToCurrentFrame: boolean;
  ignoreMuted: boolean;
}

export const DEFAULT_SNAP_SETTINGS: SnapSettings = {
  snapToMarkers: true,
  snapToCurrentFrame: false,
  ignoreMuted: false,
};

export const SNAP_SETTINGS_STORAGE_KEY = "cutcode.snap.v1";

function readStoredSnapSettings(): SnapSettings {
  const fallback: SnapSettings = { ...DEFAULT_SNAP_SETTINGS };
  try {
    if (typeof window === "undefined" || !window.localStorage) return fallback;
    const raw = window.localStorage.getItem(SNAP_SETTINGS_STORAGE_KEY);
    if (!raw) return fallback;
    const parsed = JSON.parse(raw) as Partial<SnapSettings> | null;
    if (!parsed || typeof parsed !== "object") return fallback;
    return {
      snapToMarkers:
        typeof parsed.snapToMarkers === "boolean"
          ? parsed.snapToMarkers
          : fallback.snapToMarkers,
      snapToCurrentFrame:
        typeof parsed.snapToCurrentFrame === "boolean"
          ? parsed.snapToCurrentFrame
          : fallback.snapToCurrentFrame,
      ignoreMuted:
        typeof parsed.ignoreMuted === "boolean"
          ? parsed.ignoreMuted
          : fallback.ignoreMuted,
    };
  } catch {
    return fallback;
  }
}

function persistSnapSettings(settings: SnapSettings): void {
  try {
    if (typeof window === "undefined" || !window.localStorage) return;
    window.localStorage.setItem(
      SNAP_SETTINGS_STORAGE_KEY,
      JSON.stringify(settings)
    );
  } catch {
    // Best-effort persistence, mirrors AppShell layout storage.
  }
}

export interface SelectedKeyframe {
  clipId: string;
  property: KeyframableProperty;
  keyframeId: string;
}

export interface EditorHistory {
  past: ProjectManifest[];
  future: ProjectManifest[];
}

export interface NewKeyframeInput {
  id?: string;
  time: number;
  value: number;
  easing?: EasingType;
}

export interface EditorState {
  // Project data
  manifest: ProjectManifest | null;
  projectRoot: string;
  duration: number;
  currentTime: number;
  isPlaying: boolean;

  // Selections & tools
  selectedClipIds: string[];
  selectedKeyframe: SelectedKeyframe | null;
  toolMode: ToolMode;
  magnetEnabled: boolean;
  showKeyframes: boolean;
  zoom: number;
  snapSettings: SnapSettings;
  setSnapSetting: (key: keyof SnapSettings, value: boolean) => void;

  // Clipboard & history
  clipboard: Clip[];
  history: EditorHistory;

  // Playback prefs
  loop: boolean;
  volume: number;
  muted: boolean;

  // Project lifecycle
  loadProject: (manifest: ProjectManifest) => void;
  initialize: (manifest: ProjectManifest) => void;
  applyExternalManifest: (manifest: ProjectManifest) => void;
  reset: () => void;

  // Transport & playback
  setCurrentTime: (time: number) => void;
  seek: (time: number) => void;
  play: () => void;
  pause: () => void;
  togglePlayback: () => void;
  stop: () => void;
  setLoop: (loop: boolean) => void;
  toggleLoop: () => void;
  setVolume: (volume: number) => void;
  toggleMute: () => void;
  setMuted: (muted: boolean) => void;

  // UI tool state
  setToolMode: (mode: ToolMode) => void;
  toggleMagnet: (enabled?: boolean) => void;
  toggleKeyframes: (visible?: boolean) => void;
  setZoom: (zoom: number) => void;
  zoomIn: () => void;
  zoomOut: () => void;
  zoomFit: (viewportWidth?: number) => void;

  // Selection
  selectClip: (ids: string | string[], additive?: boolean) => void;
  clearSelection: () => void;
  selectKeyframe: (
    clipIdOrSelection: string | SelectedKeyframe | null,
    property?: KeyframableProperty,
    keyframeId?: string
  ) => void;

  // History
  undo: () => void;
  redo: () => void;
  canUndo: () => boolean;
  canRedo: () => boolean;
  commit: (updater: (manifest: ProjectManifest) => ProjectManifest) => void;
  withHistory: (updater: (manifest: ProjectManifest) => ProjectManifest) => void;

  // Clipboard
  copySelected: () => void;
  cutSelected: () => void;
  pasteClipboard: () => void;

  // Clip editing
  splitAtPlayhead: (atTime?: number) => void;
  splitClip: (clipId: string, atTime?: number) => void;
  deleteSelected: () => void;
  deleteClip: (clipId: string) => void;
  trimClip: (
    clipId: string,
    edge: "start" | "end",
    newTime: number,
    opts?: TrimOptions
  ) => void;
  moveClip: (clipId: string, newStart: number) => void;
  updateClip: (
    clipId: string,
    patch: Partial<Clip> | ((clip: Clip) => Clip)
  ) => void;
  updateClipTransform: (clipId: string, patch: Partial<ClipTransform>) => void;
  updateClipProp: (clipId: string, key: string, value: PropValue) => void;

  // Sequencer: channels, strips, effects, markers, modifiers
  addChannel: () => Track | null;
  removeChannel: (trackId: string) => void;
  moveClipToChannel: (clipId: string, channel: number) => void;
  setClipChannel: (clipId: string, channel: number) => void;
  addStripFromMedia: (
    sourcePath: string,
    mediaKind: "video" | "image" | "sound",
    opts?: { atTime?: number; startChannel?: number }
  ) => Promise<Clip | null>;
  addColorStrip: (opts?: {
    atTime?: number;
    duration?: number;
    color?: string;
  }) => Clip | null;
  addTextStrip: (opts?: {
    atTime?: number;
    duration?: number;
    text?: string;
  }) => Clip | null;
  addAdjustmentStrip: (opts?: {
    atTime?: number;
    duration?: number;
  }) => Clip | null;
  addEffectStrip: (
    type: EffectStripType,
    inputClipIds?: string[]
  ) => Clip | null;
  duplicateSelected: () => void;
  updateClipEffect: (clipId: string, patch: Partial<StripEffect>) => void;
  updateClipText: (clipId: string, patch: Partial<TextStripData>) => void;
  setClipBlend: (
    clipId: string,
    patch: { blendMode?: BlendMode; opacity?: number }
  ) => void;
  addClipModifier: (
    clipId: string,
    type: StripModifierType
  ) => StripModifier | null;
  updateClipModifier: (
    clipId: string,
    modifierId: string,
    patch: Partial<StripModifier>
  ) => void;
  removeClipModifier: (clipId: string, modifierId: string) => void;
  setClipColorTag: (clipId: string, colorTag: StripColorTag) => void;
  setClipLocked: (clipId: string, locked: boolean) => void;
  addMarker: (time?: number, name?: string) => Marker | null;
  updateMarker: (
    markerId: string,
    patch: Partial<Pick<Marker, "name" | "time" | "color">>
  ) => void;
  deleteMarker: (markerId: string) => void;

  // Keyframes
  addKeyframeForProperty: (
    clipId: string,
    property: KeyframableProperty,
    keyframe: NewKeyframeInput
  ) => Keyframe | null;
  removeKeyframe: (
    clipId: string,
    property: KeyframableProperty,
    keyframeId: string
  ) => void;
  retimeKeyframe: (
    clipId: string,
    property: KeyframableProperty,
    keyframeId: string,
    newTime: number
  ) => void;
  removeSelectedKeyframe: () => void;
}

function createInitialData() {
  return {
    manifest: null as ProjectManifest | null,
    projectRoot: "",
    duration: 0,
    currentTime: 0,
    isPlaying: false,
    selectedClipIds: [] as string[],
    selectedKeyframe: null as SelectedKeyframe | null,
    toolMode: "select" as ToolMode,
    magnetEnabled: true,
    showKeyframes: true,
    zoom: DEFAULT_ZOOM,
    snapSettings: { ...DEFAULT_SNAP_SETTINGS } as SnapSettings,
    clipboard: [] as Clip[],
    history: { past: [] as ProjectManifest[], future: [] as ProjectManifest[] },
    loop: false,
    volume: 1,
    muted: false,
  };
}

function cloneManifest(manifest: ProjectManifest): ProjectManifest {
  if (typeof structuredClone === "function") {
    try {
      return structuredClone(manifest);
    } catch {
      // fall through to JSON clone
    }
  }
  return JSON.parse(JSON.stringify(manifest)) as ProjectManifest;
}

function deepEqual(a: unknown, b: unknown): boolean {
  if (a === b) return true;
  if (typeof a !== typeof b) return false;
  if (a === null || b === null) return false;
  if (Array.isArray(a) || Array.isArray(b)) {
    if (!Array.isArray(a) || !Array.isArray(b) || a.length !== b.length) {
      return false;
    }
    for (let i = 0; i < a.length; i++) {
      if (!deepEqual(a[i], b[i])) return false;
    }
    return true;
  }
  if (typeof a === "object") {
    const ao = a as Record<string, unknown>;
    const bo = b as Record<string, unknown>;
    const aKeys = Object.keys(ao).filter((key) => ao[key] !== undefined);
    const bKeys = Object.keys(bo).filter((key) => bo[key] !== undefined);
    if (aKeys.length !== bKeys.length) return false;
    for (const key of aKeys) {
      if (
        !Object.prototype.hasOwnProperty.call(bo, key) ||
        !deepEqual(ao[key], bo[key])
      ) {
        return false;
      }
    }
    return true;
  }
  return false;
}

function manifestComparable(manifest: ProjectManifest): unknown {
  // updatedAt is deliberately excluded to avoid watcher feedback loops.
  return {
    version: manifest.version,
    id: manifest.id,
    name: manifest.name,
    rootDir: manifest.rootDir,
    width: manifest.width,
    height: manifest.height,
    fps: manifest.fps,
    tracks: manifest.tracks,
    clips: manifest.clips,
    templates: manifest.templates,
    markers: manifest.markers,
    createdAt: manifest.createdAt,
  };
}

function manifestContentEqual(a: ProjectManifest, b: ProjectManifest): boolean {
  return deepEqual(manifestComparable(a), manifestComparable(b));
}

function clampTime(time: number, duration: number): number {
  if (!Number.isFinite(time)) return 0;
  const max = Number.isFinite(duration) && duration > 0 ? duration : 0;
  return Math.min(max, Math.max(0, time));
}

function clampZoom(zoom: number): number {
  if (!Number.isFinite(zoom)) return DEFAULT_ZOOM;
  return Math.min(MAX_ZOOM, Math.max(MIN_ZOOM, zoom));
}

function pruneSelection(
  manifest: ProjectManifest | null,
  selectedClipIds: string[],
  selectedKeyframe: SelectedKeyframe | null
): {
  selectedClipIds: string[];
  selectedKeyframe: SelectedKeyframe | null;
} {
  if (!manifest) return { selectedClipIds: [], selectedKeyframe: null };
  const byId = new Map(manifest.clips.map((clip) => [clip.id, clip]));
  const nextIds = selectedClipIds.filter((id) => byId.has(id));
  let nextKeyframe = selectedKeyframe;
  if (nextKeyframe) {
    const clip = byId.get(nextKeyframe.clipId);
    const frames = clip?.keyframes?.[nextKeyframe.property];
    const keyframeId = nextKeyframe.keyframeId;
    if (!clip || !frames || !frames.some((kf) => kf.id === keyframeId)) {
      nextKeyframe = null;
    }
  }
  return { selectedClipIds: nextIds, selectedKeyframe: nextKeyframe };
}

export const useEditorStore = create<EditorState>()((set, get) => {
  function commitNextManifest(
    nextManifest: ProjectManifest,
    extra: Partial<EditorState> = {}
  ): boolean {
    const state = get();
    if (!state.manifest) return false;
    if (manifestContentEqual(state.manifest, nextManifest)) return false;

    const past = [...state.history.past, cloneManifest(state.manifest)];
    if (past.length > MAX_HISTORY) {
      past.splice(0, past.length - MAX_HISTORY);
    }
    const duration = getTimelineDuration(nextManifest.clips);
    const pruned = pruneSelection(
      nextManifest,
      state.selectedClipIds,
      state.selectedKeyframe
    );

    set({
      manifest: nextManifest,
      projectRoot: nextManifest.rootDir,
      duration,
      currentTime: clampTime(state.currentTime, duration),
      history: { past, future: [] },
      selectedClipIds: pruned.selectedClipIds,
      selectedKeyframe: pruned.selectedKeyframe,
      ...extra,
    });
    return true;
  }

  function commitClips(
    nextClips: Clip[],
    extra: Partial<EditorState> = {}
  ): boolean {
    const state = get();
    if (!state.manifest) return false;
    return commitNextManifest(
      { ...state.manifest, clips: nextClips },
      extra
    );
  }

  function replaceClip(index: number, nextClip: Clip): boolean {
    const state = get();
    if (!state.manifest) return false;
    const clips = [...state.manifest.clips];
    clips[index] = nextClip;
    return commitClips(clips);
  }

  function commitNormalizedManifest(
    nextManifest: ProjectManifest,
    extra: Partial<EditorState> = {}
  ): boolean {
    return commitNextManifest(normalizeManifest(nextManifest), extra);
  }

  function editableClip(
    manifest: ProjectManifest,
    clipId: string
  ): { clip: Clip; index: number } | null {
    const index = manifest.clips.findIndex((clip) => clip.id === clipId);
    if (index < 0) return null;
    const clip = manifest.clips[index];
    if (isClipLocked(manifest, clip)) return null;
    return { clip, index };
  }

  function replaceClipNormalized(
    index: number,
    nextClip: Clip,
    extra: Partial<EditorState> = {}
  ): boolean {
    const state = get();
    if (!state.manifest) return false;
    const clips = [...state.manifest.clips];
    clips[index] = nextClip;
    return commitNormalizedManifest({ ...state.manifest, clips }, extra);
  }

  return {
    ...createInitialData(),
    snapSettings: { ...readStoredSnapSettings() },

    loadProject: (manifest) => {
      const cloned = normalizeManifest(cloneManifest(manifest));
      const snapSettings = get().snapSettings;
      set({
        ...createInitialData(),
        snapSettings: { ...snapSettings },
        manifest: cloned,
        projectRoot: cloned.rootDir,
        duration: getTimelineDuration(cloned.clips),
      });
    },

    initialize: (manifest) => {
      get().loadProject(manifest);
    },

    applyExternalManifest: (incoming) => {
      const nextManifest = normalizeManifest(cloneManifest(incoming));
      const state = get();
      if (!state.manifest) {
        const duration = getTimelineDuration(nextManifest.clips);
        const pruned = pruneSelection(
          nextManifest,
          state.selectedClipIds,
          state.selectedKeyframe
        );
        set({
          manifest: nextManifest,
          projectRoot: nextManifest.rootDir,
          duration,
          currentTime: clampTime(state.currentTime, duration),
          selectedClipIds: pruned.selectedClipIds,
          selectedKeyframe: pruned.selectedKeyframe,
        });
        return;
      }
      if (manifestContentEqual(state.manifest, nextManifest)) return;

      const past = [...state.history.past, cloneManifest(state.manifest)];
      if (past.length > MAX_HISTORY) {
        past.splice(0, past.length - MAX_HISTORY);
      }
      const duration = getTimelineDuration(nextManifest.clips);
      const pruned = pruneSelection(
        nextManifest,
        state.selectedClipIds,
        state.selectedKeyframe
      );
      set({
        manifest: nextManifest,
        projectRoot: nextManifest.rootDir,
        duration,
        currentTime: clampTime(state.currentTime, duration),
        history: { past, future: [] },
        selectedClipIds: pruned.selectedClipIds,
        selectedKeyframe: pruned.selectedKeyframe,
      });
    },

    reset: () => {
      set(createInitialData());
    },

    setCurrentTime: (time) => {
      set((state) => ({ currentTime: clampTime(time, state.duration) }));
    },

    seek: (time) => {
      get().setCurrentTime(time);
    },

    play: () => set({ isPlaying: true }),
    pause: () => set({ isPlaying: false }),
    togglePlayback: () =>
      set((state) => ({ isPlaying: !state.isPlaying })),
    stop: () => set({ isPlaying: false, currentTime: 0 }),

    setLoop: (loop) => set({ loop }),
    toggleLoop: () => set((state) => ({ loop: !state.loop })),
    setVolume: (volume) => {
      const clamped = Number.isFinite(volume)
        ? Math.min(1, Math.max(0, volume))
        : 1;
      set({ volume: clamped });
    },
    toggleMute: () => set((state) => ({ muted: !state.muted })),
    setMuted: (muted) => set({ muted }),

    setToolMode: (mode) => set({ toolMode: mode }),
    toggleMagnet: (enabled) =>
      set((state) => ({
        magnetEnabled:
          typeof enabled === "boolean" ? enabled : !state.magnetEnabled,
      })),
    toggleKeyframes: (visible) =>
      set((state) => ({
        showKeyframes:
          typeof visible === "boolean" ? visible : !state.showKeyframes,
      })),
    setZoom: (zoom) => set({ zoom: clampZoom(zoom) }),
    zoomIn: () => set((state) => ({ zoom: clampZoom(state.zoom * ZOOM_FACTOR) })),
    zoomOut: () =>
      set((state) => ({ zoom: clampZoom(state.zoom / ZOOM_FACTOR) })),
    zoomFit: (viewportWidth = 1000) => {
      const state = get();
      const width =
        Number.isFinite(viewportWidth) && viewportWidth > 0
          ? viewportWidth
          : 1000;
      const contentDuration = state.duration > 0 ? state.duration : 1;
      set({ zoom: clampZoom((width - 24) / contentDuration) });
    },

    setSnapSetting: (key, value) => {
      if (!(key in DEFAULT_SNAP_SETTINGS)) return;
      const current = get().snapSettings;
      const next: SnapSettings = { ...current, [key]: Boolean(value) };
      if (current[key] !== next[key]) set({ snapSettings: next });
      persistSnapSettings(next);
    },

    selectClip: (ids, additive = false) => {
      const state = get();
      const rawIds = Array.isArray(ids) ? ids : [ids];
      const existing = new Set(
        state.manifest?.clips.map((clip) => clip.id) ?? []
      );
      const incoming = rawIds.filter((id) => existing.has(id));
      const nextIds = additive
        ? Array.from(new Set([...state.selectedClipIds, ...incoming]))
        : Array.from(new Set(incoming));
      let nextKeyframe = state.selectedKeyframe;
      if (nextKeyframe && !nextIds.includes(nextKeyframe.clipId)) {
        nextKeyframe = null;
      }
      set({ selectedClipIds: nextIds, selectedKeyframe: nextKeyframe });
    },

    clearSelection: () =>
      set({ selectedClipIds: [], selectedKeyframe: null }),

    selectKeyframe: (clipIdOrSelection, property, keyframeId) => {
      if (clipIdOrSelection === null) {
        set({ selectedKeyframe: null });
        return;
      }
      if (typeof clipIdOrSelection === "object") {
        set({ selectedKeyframe: { ...clipIdOrSelection } });
        return;
      }
      if (!property || !keyframeId) {
        set({ selectedKeyframe: null });
        return;
      }
      set({
        selectedKeyframe: {
          clipId: clipIdOrSelection,
          property,
          keyframeId,
        },
      });
    },

    undo: () => {
      const state = get();
      if (!state.manifest || state.history.past.length === 0) return;
      const past = state.history.past.slice();
      const previous = past.pop()!;
      const future = [
        ...state.history.future,
        cloneManifest(state.manifest),
      ];
      const duration = getTimelineDuration(previous.clips);
      const pruned = pruneSelection(
        previous,
        state.selectedClipIds,
        state.selectedKeyframe
      );
      set({
        manifest: previous,
        projectRoot: previous.rootDir,
        duration,
        currentTime: clampTime(state.currentTime, duration),
        history: { past, future },
        selectedClipIds: pruned.selectedClipIds,
        selectedKeyframe: pruned.selectedKeyframe,
      });
    },

    redo: () => {
      const state = get();
      if (!state.manifest || state.history.future.length === 0) return;
      const future = state.history.future.slice();
      const nextManifest = future.pop()!;
      const past = [...state.history.past, cloneManifest(state.manifest)];
      if (past.length > MAX_HISTORY) {
        past.splice(0, past.length - MAX_HISTORY);
      }
      const duration = getTimelineDuration(nextManifest.clips);
      const pruned = pruneSelection(
        nextManifest,
        state.selectedClipIds,
        state.selectedKeyframe
      );
      set({
        manifest: nextManifest,
        projectRoot: nextManifest.rootDir,
        duration,
        currentTime: clampTime(state.currentTime, duration),
        history: { past, future },
        selectedClipIds: pruned.selectedClipIds,
        selectedKeyframe: pruned.selectedKeyframe,
      });
    },

    canUndo: () => get().history.past.length > 0,
    canRedo: () => get().history.future.length > 0,

    commit: (updater) => {
      const state = get();
      if (!state.manifest) return;
      const working = cloneManifest(state.manifest);
      const next = normalizeManifest(updater(working));
      commitNextManifest(next);
    },

    withHistory: (updater) => {
      get().commit(updater);
    },

    copySelected: () => {
      const state = get();
      if (!state.manifest) return;
      const selectedSet = new Set(state.selectedClipIds);
      const selected = state.manifest.clips
        .filter((clip) => selectedSet.has(clip.id))
        .map((clip) => cloneClip(clip));
      if (selected.length === 0) return;
      set({ clipboard: selected });
    },

    cutSelected: () => {
      const state = get();
      if (!state.manifest) return;
      const selectedSet = new Set(state.selectedClipIds);
      const selected = state.manifest.clips.filter(
        (clip) =>
          selectedSet.has(clip.id) && !isClipLocked(state.manifest!, clip)
      );
      if (selected.length === 0) return;
      const clipboard = selected.map((clip) => cloneClip(clip));
      const nextClips = deleteClips(
        state.manifest.clips,
        selected.map((clip) => clip.id)
      );
      commitClips(nextClips, { clipboard });
    },

    pasteClipboard: () => {
      const state = get();
      const manifest = state.manifest;
      if (!manifest || state.clipboard.length === 0) return;

      const minStart = Math.min(
        ...state.clipboard.map((clip) => clip.timelineStart)
      );
      const offsetDelta = state.currentTime - minStart;
      const newIds: string[] = [];
      const pasted: Clip[] = [];

      for (const original of state.clipboard) {
        const clip = cloneClip(original);
        const newId = generateId("clip");
        clip.id = newId;
        clip.timelineStart = Math.max(
          0,
          original.timelineStart + offsetDelta
        );

        const currentTrack = manifest.tracks.find(
          (track) => track.id === clip.trackId
        );
        const targetTrack =
          currentTrack && currentTrack.kind === clip.kind
            ? currentTrack
            : manifest.tracks.find((track) => track.kind === clip.kind);
        if (!targetTrack || targetTrack.locked) continue;
        clip.trackId = targetTrack.id;

        if (clip.keyframes) {
          const nextMap: Partial<Record<KeyframableProperty, Keyframe[]>> = {};
          const entries = Object.entries(clip.keyframes) as [
            KeyframableProperty,
            Keyframe[] | undefined,
          ][];
          for (const [property, frames] of entries) {
            if (!frames) continue;
            nextMap[property] = frames.map((kf) => ({
              ...kf,
              id: generateId("kf"),
            }));
          }
          clip.keyframes = nextMap;
        }
        pasted.push(clip);
        newIds.push(newId);
      }

      if (pasted.length === 0) return;
      commitNextManifest(
        { ...manifest, clips: [...manifest.clips, ...pasted] },
        { selectedClipIds: newIds, selectedKeyframe: null }
      );
    },

    splitAtPlayhead: (atTime) => {
      const state = get();
      if (!state.manifest) return;
      const manifest = state.manifest;
      const time = atTime ?? state.currentTime;
      const selectedSet = new Set(state.selectedClipIds);
      const candidates = manifest.clips.filter((clip) => {
        if (isClipLocked(manifest, clip)) return false;
        if (selectedSet.size > 0 && !selectedSet.has(clip.id)) return false;
        return (
          time > clip.timelineStart &&
          time < clip.timelineStart + clip.duration
        );
      });
      if (candidates.length === 0) return;

      let clips = state.manifest.clips;
      let splitAny = false;
      for (const candidate of candidates) {
        const result = splitClipAtTime(clips, candidate.id, time);
        if (result.rightId) {
          clips = result.clips;
          splitAny = true;
        }
      }
      if (!splitAny) return;
      commitClips(clips);
    },

    splitClip: (clipId, atTime) => {
      const state = get();
      if (!state.manifest) return;
      const editable = editableClip(state.manifest, clipId);
      if (!editable) return;
      const time = atTime ?? state.currentTime;
      const result = splitClipAtTime(state.manifest.clips, clipId, time);
      if (!result.rightId) return;
      commitClips(result.clips);
    },

    deleteSelected: () => {
      const state = get();
      const manifest = state.manifest;
      if (!manifest) return;

      if (state.selectedClipIds.length > 0) {
        const selectedSet = new Set(state.selectedClipIds);
        const deletableIds = manifest.clips
          .filter(
            (clip) =>
              selectedSet.has(clip.id) && !isClipLocked(manifest, clip)
          )
          .map((clip) => clip.id);
        if (deletableIds.length > 0) {
          const nextClips = deleteClips(manifest.clips, deletableIds);
          if (nextClips.length !== manifest.clips.length) {
            commitClips(nextClips);
            return;
          }
        }
      }

      const selectedKeyframe = state.selectedKeyframe;
      if (selectedKeyframe) {
        get().removeKeyframe(
          selectedKeyframe.clipId,
          selectedKeyframe.property,
          selectedKeyframe.keyframeId
        );
      }
    },

    deleteClip: (clipId) => {
      const state = get();
      if (!state.manifest) return;
      if (!editableClip(state.manifest, clipId)) return;
      const nextClips = deleteClips(state.manifest.clips, [clipId]);
      if (nextClips.length === state.manifest.clips.length) return;
      commitClips(nextClips);
    },

    trimClip: (clipId, edge, newTime, opts) => {
      const state = get();
      if (!state.manifest) return;
      const index = state.manifest.clips.findIndex(
        (clip) => clip.id === clipId
      );
      if (index < 0) return;
      const current = state.manifest.clips[index];
      if (isClipLocked(state.manifest, current)) return;
      const trimmed = trimClipEdge(current, edge, newTime, opts);
      if (deepEqual(trimmed, current)) return;
      replaceClip(index, trimmed);
    },

    moveClip: (clipId, newStart) => {
      const state = get();
      if (!state.manifest) return;
      const index = state.manifest.clips.findIndex(
        (clip) => clip.id === clipId
      );
      if (index < 0) return;
      const current = state.manifest.clips[index];
      if (isClipLocked(state.manifest, current)) return;
      const moved = moveClipPure(current, newStart);
      if (moved.timelineStart === current.timelineStart) return;
      replaceClip(index, moved);
    },

    updateClip: (clipId, patch) => {
      const state = get();
      if (!state.manifest) return;
      const index = state.manifest.clips.findIndex(
        (clip) => clip.id === clipId
      );
      if (index < 0) return;
      const current = state.manifest.clips[index];
      if (isClipLocked(state.manifest, current)) return;
      const base = cloneClip(current);
      let next: Clip;
      if (typeof patch === "function") {
        next = patch(base);
      } else {
        next = { ...base, ...patch };
        if (patch.transform) {
          next.transform = { ...base.transform, ...patch.transform };
        }
        if (patch.props) {
          next.props = { ...(base.props ?? {}), ...patch.props };
        }
        if (patch.keyframes !== undefined) {
          const cloned = cloneClip({ ...base, keyframes: patch.keyframes });
          if (cloned.keyframes) next.keyframes = cloned.keyframes;
          else delete next.keyframes;
        }
      }
      if (deepEqual(next, current)) return;
      replaceClip(index, next);
    },

    updateClipTransform: (clipId, patch) => {
      const state = get();
      if (!state.manifest) return;
      const index = state.manifest.clips.findIndex(
        (clip) => clip.id === clipId
      );
      if (index < 0) return;
      const current = state.manifest.clips[index];
      if (isClipLocked(state.manifest, current)) return;
      const next = cloneClip(current);
      next.transform = { ...current.transform, ...patch };
      if (deepEqual(next, current)) return;
      replaceClip(index, next);
    },

    updateClipProp: (clipId, key, value) => {
      const state = get();
      if (!state.manifest) return;
      const index = state.manifest.clips.findIndex(
        (clip) => clip.id === clipId
      );
      if (index < 0) return;
      const current = state.manifest.clips[index];
      if (isClipLocked(state.manifest, current)) return;
      const next = cloneClip(current);
      next.props = { ...(current.props ?? {}), [key]: value };
      if (deepEqual(next, current)) return;
      replaceClip(index, next);
    },

    // --- Sequencer: channels, strips, effects, markers, modifiers ---

    addChannel: () => {
      const state = get();
      if (!state.manifest) return null;
      const result = addChannelToManifest(state.manifest);
      if (!commitNormalizedManifest(result.manifest)) return null;
      const stored = get().manifest?.tracks.find(
        (track) => track.id === result.track.id
      );
      return stored ?? result.track;
    },

    removeChannel: (trackId) => {
      const state = get();
      if (!state.manifest) return;
      const next = removeChannelFromManifest(state.manifest, trackId);
      if (next === state.manifest) return;
      commitNormalizedManifest(next);
    },

    moveClipToChannel: (clipId, channel) => {
      const state = get();
      if (!state.manifest) return;
      const next = moveClipToChannelPure(state.manifest, clipId, channel);
      if (next === state.manifest) return;
      commitNormalizedManifest(next);
    },

    setClipChannel: (clipId, channel) => {
      get().moveClipToChannel(clipId, channel);
    },

    addStripFromMedia: async (sourcePath, mediaKind, opts) => {
      const initial = get();
      if (!initial.manifest) return null;
      // Asset subfolders follow the existing Rust import convention:
      // video/image -> b_cut, sound -> voice. Placement still uses generic
      // "channel" tracks via findFreeChannelForRange.
      const targetKind: TrackKind =
        mediaKind === "sound" ? "voice" : "b_cut";
      let metadata: MediaMetadata;
      try {
        metadata = await importMedia(
          initial.projectRoot || initial.manifest.rootDir,
          sourcePath,
          targetKind
        );
      } catch {
        return null;
      }
      const current = get();
      const manifest = current.manifest;
      if (!manifest) return null;
      const stripType: "movie" | "image" | "sound" =
        mediaKind === "sound"
          ? "sound"
          : mediaKind === "image"
            ? "image"
            : metadata.hasVideo === false && metadata.hasAudio
              ? "sound"
              : "movie";
      const result = createMediaStrip(manifest, stripType, {
        atTime: opts?.atTime ?? current.currentTime,
        startChannel: opts?.startChannel,
        trackKind: "channel",
        metadata,
        sourcePath: metadata.assetPath || sourcePath,
      });
      if (!result) return null;
      const committed = commitNormalizedManifest(result.manifest, {
        selectedClipIds: [result.clip.id],
        selectedKeyframe: null,
      });
      if (!committed) return null;
      return (
        get().manifest?.clips.find((clip) => clip.id === result.clip.id) ??
        result.clip
      );
    },

    addColorStrip: (opts) => {
      const state = get();
      if (!state.manifest) return null;
      const result = createColorStrip(state.manifest, {
        atTime: opts?.atTime ?? state.currentTime,
        duration: opts?.duration,
        color: opts?.color,
      });
      if (!result) return null;
      const committed = commitNormalizedManifest(result.manifest, {
        selectedClipIds: [result.clip.id],
        selectedKeyframe: null,
      });
      if (!committed) return null;
      return (
        get().manifest?.clips.find((clip) => clip.id === result.clip.id) ??
        result.clip
      );
    },

    addTextStrip: (opts) => {
      const state = get();
      if (!state.manifest) return null;
      const result = createTextStrip(state.manifest, {
        atTime: opts?.atTime ?? state.currentTime,
        duration: opts?.duration,
        text: opts?.text,
      });
      if (!result) return null;
      const committed = commitNormalizedManifest(result.manifest, {
        selectedClipIds: [result.clip.id],
        selectedKeyframe: null,
      });
      if (!committed) return null;
      return (
        get().manifest?.clips.find((clip) => clip.id === result.clip.id) ??
        result.clip
      );
    },

    addAdjustmentStrip: (opts) => {
      const state = get();
      if (!state.manifest) return null;
      const result = createAdjustmentStrip(state.manifest, {
        atTime: opts?.atTime ?? state.currentTime,
        duration: opts?.duration,
      });
      if (!result) return null;
      const committed = commitNormalizedManifest(result.manifest, {
        selectedClipIds: [result.clip.id],
        selectedKeyframe: null,
      });
      if (!committed) return null;
      return (
        get().manifest?.clips.find((clip) => clip.id === result.clip.id) ??
        result.clip
      );
    },

    addEffectStrip: (type, inputClipIds) => {
      const state = get();
      const manifest = state.manifest;
      if (!manifest) return null;
      const ids = inputClipIds ?? state.selectedClipIds;
      const result = addEffectStripToManifest(manifest, type, ids);
      if (!result) return null;
      const committed = commitNormalizedManifest(result.manifest, {
        selectedClipIds: [result.clip.id],
        selectedKeyframe: null,
      });
      if (!committed) return null;
      return (
        get().manifest?.clips.find((clip) => clip.id === result.clip.id) ??
        result.clip
      );
    },

    duplicateSelected: () => {
      const state = get();
      if (!state.manifest) return;
      const result = duplicateClips(state.manifest, state.selectedClipIds);
      if (!result) return;
      commitNormalizedManifest(result.manifest, {
        selectedClipIds: result.clipIds,
        selectedKeyframe: null,
      });
    },

    updateClipEffect: (clipId, patch) => {
      const state = get();
      if (!state.manifest) return;
      const entry = editableClip(state.manifest, clipId);
      if (!entry) return;
      const current = entry.clip;
      if (!current.effect && !patch.type) return;
      const next = cloneClip(current);
      const baseEffect: StripEffect = next.effect ?? { type: patch.type! };
      next.effect = { ...baseEffect, ...patch };
      if (!next.effect.type) return;
      if (deepEqual(next, current)) return;
      replaceClipNormalized(entry.index, next);
    },

    updateClipText: (clipId, patch) => {
      const state = get();
      if (!state.manifest) return;
      const entry = editableClip(state.manifest, clipId);
      if (!entry) return;
      const current = entry.clip;
      if (current.stripType !== "text" && !current.text) return;
      const next = cloneClip(current);
      const height =
        Number.isFinite(state.manifest.height) && state.manifest.height > 0
          ? state.manifest.height
          : 1080;
      const base: TextStripData = next.text ?? {
        text: "Text",
        size: height * 0.05,
        color: "#FFFFFF",
        align: "left",
      };
      next.text = { ...base, ...patch };
      if (deepEqual(next, current)) return;
      replaceClipNormalized(entry.index, next);
    },

    setClipBlend: (clipId, patch) => {
      const state = get();
      if (!state.manifest) return;
      const entry = editableClip(state.manifest, clipId);
      if (!entry) return;
      const current = entry.clip;
      const next = cloneClip(current);
      if (
        patch.blendMode !== undefined &&
        BLEND_MODES.includes(patch.blendMode)
      ) {
        next.blendMode = patch.blendMode;
      }
      if (
        typeof patch.opacity === "number" &&
        Number.isFinite(patch.opacity)
      ) {
        next.transform = {
          ...next.transform,
          opacity: Math.min(1, Math.max(0, patch.opacity)),
        };
      }
      if (deepEqual(next, current)) return;
      replaceClipNormalized(entry.index, next);
    },

    addClipModifier: (clipId, type) => {
      const state = get();
      if (!state.manifest) return null;
      const entry = editableClip(state.manifest, clipId);
      if (!entry) return null;
      if (!isValidModifierType(type)) return null;
      const next = cloneClip(entry.clip);
      const modifier: StripModifier = {
        id: generateId("modifier"),
        type,
        enabled: true,
        ...modifierDefaults(type),
      };
      next.modifiers = [...(next.modifiers ?? []), modifier];
      if (!replaceClipNormalized(entry.index, next)) return null;
      return (
        get()
          .manifest?.clips.find((clip) => clip.id === clipId)
          ?.modifiers?.find((candidate) => candidate.id === modifier.id) ??
        modifier
      );
    },

    updateClipModifier: (clipId, modifierId, patch) => {
      const state = get();
      if (!state.manifest) return;
      const entry = editableClip(state.manifest, clipId);
      if (!entry) return;
      const current = entry.clip;
      const modifierIndex =
        current.modifiers?.findIndex(
          (modifier) => modifier.id === modifierId
        ) ?? -1;
      if (modifierIndex < 0) return;
      const next = cloneClip(current);
      const existing = next.modifiers![modifierIndex];
      const merged: StripModifier = {
        ...existing,
        ...patch,
        id: existing.id,
      };
      if (!isValidModifierType(merged.type)) merged.type = existing.type;
      next.modifiers = next.modifiers!.map((modifier, index) =>
        index === modifierIndex ? merged : modifier
      );
      if (deepEqual(next, current)) return;
      replaceClipNormalized(entry.index, next);
    },

    removeClipModifier: (clipId, modifierId) => {
      const state = get();
      if (!state.manifest) return;
      const entry = editableClip(state.manifest, clipId);
      if (!entry) return;
      const current = entry.clip;
      if (!current.modifiers?.some((modifier) => modifier.id === modifierId)) {
        return;
      }
      const next = cloneClip(current);
      const remaining = (next.modifiers ?? []).filter(
        (modifier) => modifier.id !== modifierId
      );
      if (remaining.length > 0) next.modifiers = remaining;
      else delete next.modifiers;
      replaceClipNormalized(entry.index, next);
    },

    setClipColorTag: (clipId, colorTag) => {
      const state = get();
      if (!state.manifest) return;
      const entry = editableClip(state.manifest, clipId);
      if (!entry) return;
      if (!STRIP_COLOR_TAGS.includes(colorTag)) return;
      if (entry.clip.colorTag === colorTag) return;
      const next = cloneClip(entry.clip);
      next.colorTag = colorTag;
      replaceClipNormalized(entry.index, next);
    },

    setClipLocked: (clipId, locked) => {
      const state = get();
      if (!state.manifest) return;
      const index = state.manifest.clips.findIndex(
        (clip) => clip.id === clipId
      );
      if (index < 0) return;
      const current = state.manifest.clips[index];
      if (current.locked === locked) return;
      const next = cloneClip(current);
      next.locked = locked;
      replaceClipNormalized(index, next);
    },

    addMarker: (time, name) => {
      const state = get();
      if (!state.manifest) return null;
      const markerTime = time ?? state.currentTime;
      const result = addMarkerToManifest(state.manifest, {
        time: markerTime,
        name,
      });
      if (!commitNormalizedManifest(result.manifest)) return null;
      return result.marker;
    },

    updateMarker: (markerId, patch) => {
      const state = get();
      if (!state.manifest) return;
      const next = updateMarkerInManifest(state.manifest, markerId, patch);
      if (next === state.manifest) return;
      commitNormalizedManifest(next);
    },

    deleteMarker: (markerId) => {
      const state = get();
      if (!state.manifest) return;
      const next = deleteMarkerFromManifest(state.manifest, markerId);
      if (next === state.manifest) return;
      commitNormalizedManifest(next);
    },

    addKeyframeForProperty: (clipId, property, keyframeInput) => {
      const state = get();
      if (!state.manifest) return null;
      const index = state.manifest.clips.findIndex(
        (clip) => clip.id === clipId
      );
      if (index < 0) return null;
      const current = state.manifest.clips[index];
      if (isClipLocked(state.manifest, current)) return null;
      const fullKeyframe: Keyframe = {
        id: keyframeInput.id ?? generateId("kf"),
        time: keyframeInput.time,
        value: keyframeInput.value,
        easing: keyframeInput.easing ?? "linear",
      };
      const next = upsertKeyframe(current, property, fullKeyframe);
      replaceClip(index, next);
      return fullKeyframe;
    },

    removeKeyframe: (clipId, property, keyframeId) => {
      const state = get();
      if (!state.manifest) return;
      const index = state.manifest.clips.findIndex(
        (clip) => clip.id === clipId
      );
      if (index < 0) return;
      const current = state.manifest.clips[index];
      if (isClipLocked(state.manifest, current)) return;
      const next = removeKeyframePure(current, property, keyframeId);
      if (deepEqual(next, current)) return;
      replaceClip(index, next);
    },

    retimeKeyframe: (clipId, property, keyframeId, newTime) => {
      const state = get();
      if (!state.manifest) return;
      const index = state.manifest.clips.findIndex(
        (clip) => clip.id === clipId
      );
      if (index < 0) return;
      const current = state.manifest.clips[index];
      if (isClipLocked(state.manifest, current)) return;
      const next = retimeKeyframePure(
        current,
        property,
        keyframeId,
        newTime
      );
      if (deepEqual(next, current)) return;
      replaceClip(index, next);
    },

    removeSelectedKeyframe: () => {
      const state = get();
      const selected = state.selectedKeyframe;
      if (!selected) return;
      const clip = state.manifest?.clips.find(
        (candidate) => candidate.id === selected.clipId
      );
      if (!clip) {
        set({ selectedKeyframe: null });
        return;
      }
      get().removeKeyframe(
        selected.clipId,
        selected.property,
        selected.keyframeId
      );
    },
  };
});
