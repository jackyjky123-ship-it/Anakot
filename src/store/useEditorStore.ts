import { create } from "zustand";
import {
  BLEND_MODES,
  STRIP_COLOR_TAGS,
  type BlendMode,
  type Clip,
  type ClipTransform,
  type ColorManagementSettings,
  type Cursor2D,
  type EasingType,
  type EffectStripType,
  type FadeMode,
  type Keyframe,
  type KeyframableProperty,
  type Marker,
  type MediaMetadata,
  type OverlapMode,
  type PlaybackSyncMode,
  type PreviewChannelView,
  type PreviewDisplayMode,
  type PreviewOverlays,
  type PreviewRange,
  type ProjectManifest,
  type ProjectPreferences,
  type PropValue,
  type SelectedHandle,
  type SelectedObjectRef,
  type SelectGroupedCriterion,
  type SequencerOverlays,
  type StripColorTag,
  type StripEffect,
  type StripModifier,
  type StripModifierType,
  type TextStripData,
  type ToolMode,
  type Track,
  type TrackKind,
  type VideoFormat,
  type VoiceoverMode,
  type WorkspaceId,
} from "../types/project";
import {
  importMedia,
  readProjectPreferences,
  writeProjectPreferences,
} from "../lib/tauriBridge";
import { isDemoManifest } from "../templates/demoProject";
import { channelOfTrack, normalizeManifest } from "../engine/normalizeManifest";
import { stripTypeOf } from "../engine/sequencer";
import { isAudioTrack } from "../engine/timelineDrag";
import {
  addChannelToManifest,
  addEffectStripToManifest,
  addFadeToClip,
  addMarker as addMarkerToManifest,
  applyOverlapMode as applyOverlapModePure,
  cloneClip,
  copyModifiersToSelected as copyModifiersToSelectedPure,
  createAdjustmentStrip,
  createColorStrip,
  createMediaStrip,
  createTextStrip,
  deleteClips,
  deleteMarker as deleteMarkerFromManifest,
  duplicateClips,
  generateId,
  getTimelineDuration,
  insertGapAtTime,
  isClipLocked,
  makeMetaStrip as makeMetaStripPure,
  moveClip as moveClipPure,
  moveClipsBatch as moveClipsBatchPure,
  moveClipToChannel as moveClipToChannelPure,
  modifierDefaults,
  isValidModifierType,
  removeChannelFromManifest,
  removeGapAtTime,
  removeKeyframe as removeKeyframePure,
  reorderClipModifier as reorderClipModifierPure,
  retimeKeyframe as retimeKeyframePure,
  rippleDeleteClips,
  slipClip as slipClipPure,
  splitClipAtTime,
  swapEffectInputs as swapEffectInputsPure,
  trimClipEdge,
  unmetaStrip as unmetaStripPure,
  updateMarker as updateMarkerInManifest,
  upsertKeyframe,
  type RemoveChannelOptions,
  type TrimOptions,
} from "../engine/timelineOps";

export type {
  ColorManagementSettings,
  Cursor2D,
  FadeMode,
  OverlapMode,
  PlaybackSyncMode,
  PreviewChannelView,
  PreviewDisplayMode,
  PreviewOverlays,
  PreviewRange,
  SelectedHandle,
  SelectGroupedCriterion,
  SequencerOverlays,
  WorkspaceId,
};

export const MIN_ZOOM = 10;
export const MAX_ZOOM = 400;
export const DEFAULT_ZOOM = 60;
export const MAX_HISTORY = 100;

export const VIDEO_FORMAT_PRESETS: Record<
  VideoFormat,
  { width: number; height: number }
> = {
  "16:9": { width: 1920, height: 1080 },
  "9:16": { width: 1080, height: 1920 },
};

const ZOOM_FACTOR = 1.25;

export interface SnapSettings {
  snapToMarkers: boolean;
  snapToCurrentFrame: boolean;
  ignoreMuted: boolean;
  snapToFrameRange: boolean;
  allChannels: boolean;
  ignoreSound: boolean;
}

export const DEFAULT_SNAP_SETTINGS: SnapSettings = {
  snapToMarkers: true,
  snapToCurrentFrame: false,
  ignoreMuted: false,
  snapToFrameRange: false,
  allChannels: true,
  ignoreSound: false,
};

export const DEFAULT_SEQUENCER_OVERLAYS: SequencerOverlays = {
  showGrid: true,
  showThumbnails: true,
  showWaveforms: "strip",
  halfWaveforms: false,
  showOffsets: true,
  showFcurves: true,
  showStripName: true,
  showStripSource: false,
  showStripDuration: true,
  showColorTags: true,
  showSeconds: true,
};

export const DEFAULT_PREVIEW_OVERLAYS: PreviewOverlays = {
  enabled: true,
  safeAreas: false,
  outline: true,
  metadata: true,
  cursor: false,
  annotations: true,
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
      snapToFrameRange:
        typeof parsed.snapToFrameRange === "boolean"
          ? parsed.snapToFrameRange
          : fallback.snapToFrameRange,
      allChannels:
        typeof parsed.allChannels === "boolean"
          ? parsed.allChannels
          : fallback.allChannels,
      ignoreSound:
        typeof parsed.ignoreSound === "boolean"
          ? parsed.ignoreSound
          : fallback.ignoreSound,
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

export interface MediaBinAsset {
  id: string;
  name: string;
  sourcePath: string;
  relativePath?: string;
  mediaKind: "video" | "image" | "sound";
  duration: number;
  width?: number;
  height?: number;
  fps?: number;
  waveformPeaks?: number[];
  addedAt: string;
}

export type RightPanelTab = "chat" | "inspector" | "advanced";
export type TextPresetKind = "heading" | "caption" | "lower_third" | "callout";

export interface EditorState {
  // Project data
  manifest: ProjectManifest | null;
  projectRoot: string;
  duration: number;
  currentTime: number;
  isPlaying: boolean;

  // Selections & tools
  selectedClipIds: string[];
  activeClipId: string | null;
  selectedObject: SelectedObjectRef | null;
  selectedHandle: SelectedHandle | null;
  activeMetaClipId: string | null;
  selectedKeyframe: SelectedKeyframe | null;
  toolMode: ToolMode;
  magnetEnabled: boolean;
  showKeyframes: boolean;
  zoom: number;
  snapSettings: SnapSettings;
  setSnapSetting: (key: keyof SnapSettings, value: boolean) => void;

  // Onboarding & project editorial preferences
  projectPreferences: ProjectPreferences | null;
  projectPreferencesLoaded: boolean;
  projectPreferencesRoot: string | null;
  onboardingModalOpen: boolean;
  onboardingTriggerSource: "footage" | "chat" | null;
  setProjectPreferences: (
    prefs: ProjectPreferences | null,
    loaded?: boolean,
    rootDir?: string | null
  ) => void;
  loadProjectPreferences: (
    rootDir?: string,
    opts?: { force?: boolean }
  ) => Promise<ProjectPreferences | null>;
  saveProjectPreferences: (input: {
    videoFormat: VideoFormat;
    voiceoverMode: VoiceoverMode;
  }) => Promise<ProjectPreferences>;
  requestOnboarding: (source: "footage" | "chat") => void;
  closeOnboardingModal: () => void;
  maybeTriggerFootageOnboarding: () => Promise<boolean>;

  // VSE UI & playback preferences
  overlapMode: OverlapMode;
  setOverlapMode: (mode: OverlapMode) => void;
  sequencerOverlays: SequencerOverlays;
  setSequencerOverlay: <K extends keyof SequencerOverlays>(
    key: K,
    value: SequencerOverlays[K]
  ) => void;
  updateSequencerOverlays: (patch: Partial<SequencerOverlays>) => void;
  previewDisplayMode: PreviewDisplayMode;
  setPreviewDisplayMode: (mode: PreviewDisplayMode) => void;
  previewChannelView: PreviewChannelView;
  setPreviewChannelView: (view: PreviewChannelView) => void;
  previewSoloChannel: number;
  setPreviewSoloChannel: (channel: number) => void;
  previewOverlays: PreviewOverlays;
  setPreviewOverlay: <K extends keyof PreviewOverlays>(
    key: K,
    value: PreviewOverlays[K]
  ) => void;
  updatePreviewOverlays: (patch: Partial<PreviewOverlays>) => void;
  showGizmos: boolean;
  setShowGizmos: (show: boolean) => void;
  toggleGizmos: (show?: boolean) => void;
  cursor2D: Cursor2D;
  setCursor2D: (cursor: Cursor2D) => void;
  resetCursor2D: () => void;
  autoKeying: boolean;
  setAutoKeying: (enabled: boolean) => void;
  toggleAutoKeying: (enabled?: boolean) => void;
  playbackReverse: boolean;
  setPlaybackReverse: (reverse: boolean) => void;
  togglePlaybackReverse: () => void;
  playbackSync: PlaybackSyncMode;
  setPlaybackSync: (sync: PlaybackSyncMode) => void;
  audioScrubbing: boolean;
  setAudioScrubbing: (enabled: boolean) => void;
  toggleAudioScrubbing: (enabled?: boolean) => void;
  followPlayhead: boolean;
  setFollowPlayhead: (enabled: boolean) => void;
  toggleFollowPlayhead: (enabled?: boolean) => void;
  activeWorkspace: WorkspaceId;
  setActiveWorkspace: (workspace: WorkspaceId) => void;

  // Clipboard & history
  clipboard: Clip[];
  history: EditorHistory;

  // Playback prefs
  loop: boolean;
  volume: number;
  muted: boolean;
  playbackRate: number;

  // Media bin & studio panel coordination
  mediaBin: MediaBinAsset[];
  lastImportError: string | null;
  rightPanelTab: RightPanelTab;
  rightPanelOpenNonce: number;
  pendingAiPrompt: { text: string; nonce: number } | null;
  pendingOpenCodeFile: { path: string; nonce: number } | null;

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
  setPlaybackRate: (rate: number) => void;
  shuttleReverse: () => void;
  shuttlePause: () => void;
  shuttleForward: () => void;

  // Media bin, text presets & panel coordination
  importMediaToBin: (
    sourcePath: string,
    mediaKind: "video" | "image" | "sound"
  ) => Promise<MediaBinAsset | null>;
  addBinAssetToTimeline: (
    asset: MediaBinAsset,
    opts?: { atTime?: number; channel?: number }
  ) => Clip | null;
  removeBinAsset: (assetId: string) => void;
  addTextPreset: (
    preset: TextPresetKind,
    opts?: { atTime?: number }
  ) => Clip | null;
  addVideoTrack: (name?: string) => Track | null;
  addAudioTrack: (name?: string) => Track | null;
  moveClipAndChannel: (
    clipId: string,
    newStart: number,
    channel: number,
    opts?: { applyOverlap?: boolean; overlapMode?: OverlapMode }
  ) => void;
  setRightPanelTab: (tab: RightPanelTab, opts?: { openPanel?: boolean }) => void;
  requestAiPrompt: (text: string) => void;
  clearPendingAiPrompt: () => void;
  requestOpenCodeFile: (path: string) => void;
  clearPendingOpenCodeFile: () => void;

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
  toggleClipSelection: (clipId: string) => void;
  setActiveClipId: (clipId: string | null) => void;
  setSelectedObject: (obj: SelectedObjectRef | null) => void;
  clearSelectedObject: () => void;
  selectHandle: (handle: SelectedHandle | null) => void;
  setActiveMetaClipId: (clipId: string | null) => void;
  selectAllClips: () => void;
  clearSelection: () => void;
  invertSelection: () => void;
  selectSideOfPlayhead: (
    side: "left" | "right" | "current",
    opts?: { additive?: boolean; time?: number }
  ) => void;
  selectChannelClips: (
    trackIdOrChannel: string | number,
    opts?: { additive?: boolean }
  ) => void;
  selectGroupedClips: (
    criterion: SelectGroupedCriterion,
    referenceClipId?: string
  ) => void;
  boxSelectClips: (
    range: {
      startTime: number;
      endTime: number;
      trackIds?: string[];
      channels?: number[];
    },
    additive?: boolean
  ) => void;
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
  moveClip: (
    clipId: string,
    newStart: number,
    opts?: { applyOverlap?: boolean; overlapMode?: OverlapMode }
  ) => void;
  moveClipsBatch: (
    clipIds: readonly string[],
    deltaSeconds: number,
    channelDelta?: number,
    opts?: { applyOverlap?: boolean; overlapMode?: OverlapMode }
  ) => void;
  updateClip: (
    clipId: string,
    patch: Partial<Clip> | ((clip: Clip) => Clip)
  ) => void;
  updateClipTransform: (clipId: string, patch: Partial<ClipTransform>) => void;
  updateClipProp: (clipId: string, key: string, value: PropValue) => void;

  // Scene & preview range
  updateSceneSettings: (
    patch: Partial<
      Pick<
        ProjectManifest,
        | "name"
        | "width"
        | "height"
        | "fps"
        | "startFrame"
        | "endFrame"
        | "colorManagement"
      >
    >
  ) => void;
  setPreviewRange: (start: number, end: number, enabled?: boolean) => void;
  clearPreviewRange: () => void;

  // Sequencer: channels, strips, effects, markers, modifiers
  addChannel: () => Track | null;
  removeChannel: (trackId: string, options?: RemoveChannelOptions) => void;
  renameTrack: (trackId: string, name: string) => void;
  moveClipToChannel: (
    clipId: string,
    channel: number,
    opts?: { applyOverlap?: boolean; overlapMode?: OverlapMode }
  ) => void;
  setClipChannel: (clipId: string, channel: number) => void;
  applyOverlapMode: (clipId: string, mode?: OverlapMode) => void;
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

  // Blender VSE strip operators (Wave A)
  muteSelectedClips: () => void;
  unmuteSelectedClips: () => void;
  muteUnselectedClips: () => void;
  lockSelectedClips: () => void;
  unlockSelectedClips: () => void;
  snapSelectedToPlayhead: (atTime?: number) => void;
  jumpStripEdge: (direction: "prev" | "next") => void;
  jumpKeyframe: (direction: "prev" | "next") => void;
  rippleDeleteSelected: (opts?: { allTracks?: boolean }) => void;
  removeGapAtPlayhead: (opts?: { trackId?: string; atTime?: number }) => void;
  insertGapAtPlayhead: (
    gapDuration?: number,
    opts?: { trackId?: string; atTime?: number }
  ) => void;
  slipClip: (clipId: string, delta: number) => void;
  addFadeToSelected: (
    mode: FadeMode,
    opts?: { duration?: number; playheadTime?: number }
  ) => void;
  swapEffectInputs: (clipId?: string) => void;
  makeMetaStrip: (clipIds?: string[], name?: string) => Clip | null;
  unmetaStrip: (metaClipId?: string) => void;
  toggleMetaEdit: (metaClipId?: string) => void;
  reorderClipModifier: (
    clipId: string,
    fromIndex: number,
    toIndex: number
  ) => void;
  copyModifiersToSelected: (
    sourceClipId?: string,
    targetClipIds?: string[]
  ) => void;
  connectSelectedClips: () => void;
  disconnectSelectedClips: () => void;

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
    activeClipId: null as string | null,
    selectedObject: null as SelectedObjectRef | null,
    selectedHandle: null as SelectedHandle | null,
    activeMetaClipId: null as string | null,
    selectedKeyframe: null as SelectedKeyframe | null,
    toolMode: "select" as ToolMode,
    magnetEnabled: true,
    showKeyframes: true,
    zoom: DEFAULT_ZOOM,
    snapSettings: { ...DEFAULT_SNAP_SETTINGS } as SnapSettings,
    projectPreferences: null as ProjectPreferences | null,
    projectPreferencesLoaded: false,
    projectPreferencesRoot: null as string | null,
    onboardingModalOpen: false,
    onboardingTriggerSource: null as "footage" | "chat" | null,
    overlapMode: "shuffle" as OverlapMode,
    sequencerOverlays: { ...DEFAULT_SEQUENCER_OVERLAYS } as SequencerOverlays,
    previewDisplayMode: "image" as PreviewDisplayMode,
    previewChannelView: "color_alpha" as PreviewChannelView,
    previewSoloChannel: 0,
    previewOverlays: { ...DEFAULT_PREVIEW_OVERLAYS } as PreviewOverlays,
    showGizmos: true,
    cursor2D: { x: 0, y: 0 } as Cursor2D,
    autoKeying: false,
    playbackReverse: false,
    playbackSync: "av_sync" as PlaybackSyncMode,
    audioScrubbing: true,
    followPlayhead: false,
    activeWorkspace: "video_editing" as WorkspaceId,
    clipboard: [] as Clip[],
    history: { past: [] as ProjectManifest[], future: [] as ProjectManifest[] },
    loop: false,
    volume: 1,
    muted: false,
    playbackRate: 1,
    mediaBin: [] as MediaBinAsset[],
    lastImportError: null as string | null,
    rightPanelTab: "chat" as RightPanelTab,
    rightPanelOpenNonce: 0,
    pendingAiPrompt: null as { text: string; nonce: number } | null,
    pendingOpenCodeFile: null as { path: string; nonce: number } | null,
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
    startFrame: manifest.startFrame,
    endFrame: manifest.endFrame,
    previewRange: manifest.previewRange,
    colorManagement: manifest.colorManagement,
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

function insertTrackVideoUpAudioDown(
  tracks: readonly Track[],
  clips: readonly Clip[],
  newTrack: Track,
  group: "video" | "audio"
): Track[] {
  const sorted = tracks
    .map((track, index) => ({ track, index }))
    .sort((a, b) => a.track.order - b.track.order || a.index - b.index)
    .map((entry) => entry.track);
  const videoTracks = sorted.filter((t) => !isAudioTrack(t, clips));
  const audioTracks = sorted.filter((t) => isAudioTrack(t, clips));
  const ordered =
    group === "video"
      ? [newTrack, ...videoTracks, ...audioTracks]
      : [...videoTracks, ...audioTracks, newTrack];
  const total = ordered.length;
  return ordered.map((track, index) => ({
    ...track,
    order: index,
    channel: total - index,
  }));
}

function pruneSelection(
  manifest: ProjectManifest | null,
  selectedClipIds: string[],
  selectedKeyframe: SelectedKeyframe | null,
  activeClipId: string | null = null,
  selectedHandle: SelectedHandle | null = null,
  activeMetaClipId: string | null = null,
  selectedObject: SelectedObjectRef | null = null
): {
  selectedClipIds: string[];
  activeClipId: string | null;
  selectedHandle: SelectedHandle | null;
  activeMetaClipId: string | null;
  selectedKeyframe: SelectedKeyframe | null;
  selectedObject: SelectedObjectRef | null;
} {
  if (!manifest) {
    return {
      selectedClipIds: [],
      activeClipId: null,
      selectedHandle: null,
      activeMetaClipId: null,
      selectedKeyframe: null,
      selectedObject: null,
    };
  }
  const byId = new Map(manifest.clips.map((clip) => [clip.id, clip]));
  const tracksById = new Map(manifest.tracks.map((track) => [track.id, track]));
  const nextIds = selectedClipIds.filter((id) => byId.has(id));
  const nextActive =
    activeClipId && byId.has(activeClipId) && nextIds.includes(activeClipId)
      ? activeClipId
      : nextIds.length > 0
        ? nextIds[nextIds.length - 1]
        : null;
  const nextHandle =
    selectedHandle && byId.has(selectedHandle.clipId) ? selectedHandle : null;
  const nextMeta =
    activeMetaClipId && byId.get(activeMetaClipId)?.stripType === "meta"
      ? activeMetaClipId
      : null;
  let nextSelectedObject: SelectedObjectRef | null = null;
  if (selectedObject) {
    const objClip = byId.get(selectedObject.clipId);
    if (objClip) {
      const track = tracksById.get(objClip.trackId);
      nextSelectedObject = {
        clipId: objClip.id,
        name: objClip.name,
        stripType: stripTypeOf(objClip),
        trackId: objClip.trackId,
        ...(track?.name ? { trackName: track.name } : {}),
        ...(objClip.motionModule ? { motionModule: objClip.motionModule } : {}),
      };
    }
  }
  let nextKeyframe = selectedKeyframe;
  if (nextKeyframe) {
    const clip = byId.get(nextKeyframe.clipId);
    const frames = clip?.keyframes?.[nextKeyframe.property];
    const keyframeId = nextKeyframe.keyframeId;
    if (!clip || !frames || !frames.some((kf) => kf.id === keyframeId)) {
      nextKeyframe = null;
    }
  }
  return {
    selectedClipIds: nextIds,
    activeClipId: nextActive,
    selectedHandle: nextHandle,
    activeMetaClipId: nextMeta,
    selectedKeyframe: nextKeyframe,
    selectedObject: nextSelectedObject,
  };
}

function autoKeyClipProperty(
  clip: Clip,
  property: KeyframableProperty,
  value: number,
  currentTime: number
): Clip {
  if (!Number.isFinite(value) || !Number.isFinite(currentTime)) return clip;
  const localTime = currentTime - clip.timelineStart;
  if (localTime < -1e-6 || localTime > clip.duration + 1e-6) return clip;
  const clampedLocal = Math.min(clip.duration, Math.max(0, localTime));
  const existing = clip.keyframes?.[property]?.find(
    (kf) => Math.abs(kf.time - clampedLocal) <= 1e-4
  );
  return upsertKeyframe(clip, property, {
    id: existing?.id ?? generateId("kf"),
    time: clampedLocal,
    value,
    easing: existing?.easing ?? "linear",
  });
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
      state.selectedKeyframe,
      state.activeClipId,
      state.selectedHandle,
      state.activeMetaClipId,
      state.selectedObject
    );

    set({
      manifest: nextManifest,
      projectRoot: nextManifest.rootDir,
      duration,
      currentTime: clampTime(state.currentTime, duration),
      history: { past, future: [] },
      selectedClipIds: pruned.selectedClipIds,
      activeClipId: pruned.activeClipId,
      selectedHandle: pruned.selectedHandle,
      activeMetaClipId: pruned.activeMetaClipId,
      selectedKeyframe: pruned.selectedKeyframe,
      selectedObject: pruned.selectedObject,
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
          state.selectedKeyframe,
          state.activeClipId,
          state.selectedHandle,
          state.activeMetaClipId,
          state.selectedObject
        );
        set({
          manifest: nextManifest,
          projectRoot: nextManifest.rootDir,
          duration,
          currentTime: clampTime(state.currentTime, duration),
          selectedClipIds: pruned.selectedClipIds,
          activeClipId: pruned.activeClipId,
          selectedHandle: pruned.selectedHandle,
          activeMetaClipId: pruned.activeMetaClipId,
          selectedKeyframe: pruned.selectedKeyframe,
          selectedObject: pruned.selectedObject,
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
        state.selectedKeyframe,
        state.activeClipId,
        state.selectedHandle,
        state.activeMetaClipId,
        state.selectedObject
      );
      set({
        manifest: nextManifest,
        projectRoot: nextManifest.rootDir,
        duration,
        currentTime: clampTime(state.currentTime, duration),
        history: { past, future: [] },
        selectedClipIds: pruned.selectedClipIds,
        activeClipId: pruned.activeClipId,
        selectedHandle: pruned.selectedHandle,
        activeMetaClipId: pruned.activeMetaClipId,
        selectedKeyframe: pruned.selectedKeyframe,
        selectedObject: pruned.selectedObject,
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
      set((state) => ({
        isPlaying: !state.isPlaying,
        playbackRate: state.isPlaying ? state.playbackRate : 1,
      })),
    stop: () => set({ isPlaying: false, currentTime: 0, playbackRate: 1, playbackReverse: false }),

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

    setPlaybackRate: (rate) => {
      const safe = Number.isFinite(rate) && rate !== 0 ? Math.min(4, Math.max(-4, rate)) : 1;
      set({
        playbackRate: Math.abs(safe),
        playbackReverse: safe < 0,
      });
    },

    shuttleReverse: () =>
      set((state) => {
        if (!state.isPlaying || !state.playbackReverse) {
          return { isPlaying: true, playbackReverse: true, playbackRate: 1 };
        }
        const nextRate = state.playbackRate < 2 ? 2 : state.playbackRate < 4 ? 4 : 4;
        return { isPlaying: true, playbackReverse: true, playbackRate: nextRate };
      }),

    shuttlePause: () =>
      set({ isPlaying: false, playbackReverse: false, playbackRate: 1 }),

    shuttleForward: () =>
      set((state) => {
        if (!state.isPlaying || state.playbackReverse) {
          return { isPlaying: true, playbackReverse: false, playbackRate: 1 };
        }
        const nextRate = state.playbackRate < 2 ? 2 : state.playbackRate < 4 ? 4 : 4;
        return { isPlaying: true, playbackReverse: false, playbackRate: nextRate };
      }),

    setRightPanelTab: (tab, opts) =>
      set((state) => ({
        rightPanelTab: tab,
        rightPanelOpenNonce: opts?.openPanel
          ? state.rightPanelOpenNonce + 1
          : state.rightPanelOpenNonce,
      })),

    requestAiPrompt: (text) =>
      set((state) => ({
        rightPanelTab: "chat",
        rightPanelOpenNonce: state.rightPanelOpenNonce + 1,
        pendingAiPrompt: {
          text,
          nonce: (state.pendingAiPrompt?.nonce ?? 0) + 1,
        },
      })),

    clearPendingAiPrompt: () => set({ pendingAiPrompt: null }),

    requestOpenCodeFile: (path) =>
      set((state) => ({
        rightPanelTab: "advanced",
        rightPanelOpenNonce: state.rightPanelOpenNonce + 1,
        pendingOpenCodeFile: {
          path,
          nonce: (state.pendingOpenCodeFile?.nonce ?? 0) + 1,
        },
      })),

    clearPendingOpenCodeFile: () => set({ pendingOpenCodeFile: null }),

    moveClipAndChannel: (clipId, newStart, channel, opts) => {
      const state = get();
      if (!state.manifest) return;
      const entry = editableClip(state.manifest, clipId);
      if (!entry) return;
      const clampedStart =
        Number.isFinite(newStart) && newStart >= 0 ? newStart : 0;
      const movedHorizontal = moveClipPure(entry.clip, clampedStart);
      const clipsAfterMove = [...state.manifest.clips];
      clipsAfterMove[entry.index] = movedHorizontal;
      const withHorizontal: ProjectManifest = {
        ...state.manifest,
        clips: clipsAfterMove,
      };
      const withChannel = moveClipToChannelPure(withHorizontal, clipId, channel);
      const resolved = opts?.applyOverlap
        ? moveClipsBatchPure(withChannel, {
            clipIds: [clipId],
            deltaSeconds: 0,
            channelDelta: 0,
            overlapMode: opts.overlapMode ?? state.overlapMode,
            applyOverlap: true,
          })
        : withChannel;
      commitNormalizedManifest(resolved);
    },

    importMediaToBin: async (sourcePath, mediaKind) => {
      const initial = get();
      if (!initial.manifest) {
        set({ lastImportError: "Open or create a project before importing media." });
        return null;
      }
      set({ lastImportError: null });
      const targetKind: TrackKind = mediaKind === "sound" ? "voice" : "b_cut";
      let metadata: MediaMetadata;
      try {
        metadata = await importMedia(
          initial.projectRoot || initial.manifest.rootDir,
          sourcePath,
          targetKind
        );
      } catch (err) {
        const msg =
          err instanceof Error
            ? err.message
            : typeof err === "string"
              ? err
              : `Could not import ${sourcePath.split(/[\\/]/).pop() || sourcePath}`;
        set({ lastImportError: msg });
        return null;
      }
      const assetPath = metadata.assetPath || sourcePath;
      const inferredKind: "video" | "image" | "sound" =
        mediaKind === "sound"
          ? "sound"
          : mediaKind === "image"
            ? "image"
            : metadata.hasVideo === false && metadata.hasAudio
              ? "sound"
              : "video";
      const asset: MediaBinAsset = {
        id: generateId("asset"),
        name: metadata.fileName || sourcePath.split(/[\\/]/).pop() || "Media",
        sourcePath: assetPath,
        relativePath: metadata.relativePath,
        mediaKind: inferredKind,
        duration:
          Number.isFinite(metadata.duration) && metadata.duration > 0
            ? metadata.duration
            : inferredKind === "image"
              ? 4
              : 5,
        width: metadata.width,
        height: metadata.height,
        fps: metadata.fps,
        waveformPeaks: metadata.waveformPeaks,
        addedAt: new Date().toISOString(),
      };
      set((state) => {
        const exists = state.mediaBin.some(
          (item) => item.sourcePath === asset.sourcePath
        );
        return exists
          ? state
          : { mediaBin: [asset, ...state.mediaBin] };
      });
      return asset;
    },

    addBinAssetToTimeline: (asset, opts) => {
      const state = get();
      if (!state.manifest) return null;
      const stripType: "movie" | "image" | "sound" =
        asset.mediaKind === "sound"
          ? "sound"
          : asset.mediaKind === "image"
            ? "image"
            : "movie";
      const metadata: MediaMetadata = {
        assetPath: asset.sourcePath,
        relativePath: asset.relativePath ?? asset.sourcePath,
        fileName: asset.name,
        kind: asset.mediaKind === "sound" ? "voice" : "b_cut",
        duration: asset.duration,
        width: asset.width,
        height: asset.height,
        fps: asset.fps,
        hasAudio: asset.mediaKind !== "image",
        hasVideo: asset.mediaKind !== "sound",
        waveformPeaks: asset.waveformPeaks,
      };
      // Prefer an unlocked voice track when placing audio assets without an explicit target channel.
      let startChannel = opts?.channel;
      let preferredTrackKind: TrackKind = "channel";
      if (stripType === "sound" && startChannel === undefined) {
        const unlockedVoice = state.manifest.tracks.find(
          (t) => t.kind === "voice" && !t.locked
        );
        if (unlockedVoice) {
          startChannel = channelOfTrack(unlockedVoice, state.manifest.tracks);
          preferredTrackKind = "voice";
        }
      }
      const result = createMediaStrip(state.manifest, stripType, {
        atTime: opts?.atTime ?? state.currentTime,
        startChannel,
        trackKind: preferredTrackKind,
        metadata,
        sourcePath: asset.sourcePath,
      });
      if (!result) return null;
      const committed = commitNormalizedManifest(result.manifest, {
        selectedClipIds: [result.clip.id],
        activeClipId: result.clip.id,
        selectedKeyframe: null,
      });
      if (!committed) return null;
      return (
        get().manifest?.clips.find((clip) => clip.id === result.clip.id) ??
        result.clip
      );
    },

    removeBinAsset: (assetId) =>
      set((state) => ({
        mediaBin: state.mediaBin.filter((item) => item.id !== assetId),
      })),

    addTextPreset: (preset, opts) => {
      const state = get();
      if (!state.manifest) return null;
      // Note: layoutText (compositor.ts) & FFmpeg drawtext (filter_graph.rs) anchor
      // valign="bottom" at frameHeight - totalHeight and valign="top" at 0, then add
      // transform.y. Use negative y for bottom safe margins and positive y for top.
      const configs: Record<
        TextPresetKind,
        {
          name: string;
          text: string;
          duration: number;
          size: number;
          color: string;
          align: "left" | "center" | "right";
          valign: "top" | "middle" | "bottom";
          bold: boolean;
          boxEnabled: boolean;
          boxColor: string;
          x: number;
          y: number;
        }
      > = {
        heading: {
          name: "Heading",
          text: "Your Headline Here",
          duration: 4,
          size: 76,
          color: "#FFFFFF",
          align: "center",
          valign: "middle",
          bold: true,
          boxEnabled: false,
          boxColor: "#11111B",
          x: 0,
          y: 0,
        },
        caption: {
          name: "Caption",
          text: "Clean caption subtitle line",
          duration: 3.5,
          size: 44,
          color: "#FFFFFF",
          align: "center",
          valign: "bottom",
          bold: true,
          boxEnabled: true,
          boxColor: "#11111B",
          x: 0,
          y: -90,
        },
        lower_third: {
          name: "Lower Third",
          text: "Speaker Name — Creative Director",
          duration: 4.5,
          size: 38,
          color: "#CDD6F4",
          align: "left",
          valign: "bottom",
          bold: true,
          boxEnabled: true,
          boxColor: "#181825",
          x: 96,
          y: -110,
        },
        callout: {
          name: "Callout",
          text: "KEY TAKEAWAY",
          duration: 3,
          size: 48,
          color: "#F38BA8",
          align: "center",
          valign: "top",
          bold: true,
          boxEnabled: true,
          boxColor: "#1E1E2E",
          x: 0,
          y: 90,
        },
      };
      const cfg = configs[preset];
      const result = createTextStrip(state.manifest, {
        atTime: opts?.atTime ?? state.currentTime,
        duration: cfg.duration,
        text: cfg.text,
      });
      if (!result) return null;
      const styledClip: Clip = {
        ...result.clip,
        name: cfg.name,
        transform: {
          ...result.clip.transform,
          x: cfg.x,
          y: cfg.y,
        },
        text: {
          ...(result.clip.text ?? {
            text: cfg.text,
            size: cfg.size,
            color: cfg.color,
            align: cfg.align,
          }),
          text: cfg.text,
          size: cfg.size,
          color: cfg.color,
          align: cfg.align,
          valign: cfg.valign,
          bold: cfg.bold,
          boxEnabled: cfg.boxEnabled,
          boxColor: cfg.boxColor,
          boxMargin: 18,
          shadow: { dx: 0, dy: 4, blur: 12, color: "rgba(0,0,0,0.65)" },
        },
      };
      const nextManifest: ProjectManifest = {
        ...result.manifest,
        clips: result.manifest.clips.map((c) =>
          c.id === styledClip.id ? styledClip : c
        ),
      };
      const committed = commitNormalizedManifest(nextManifest, {
        selectedClipIds: [styledClip.id],
        activeClipId: styledClip.id,
        selectedKeyframe: null,
      });
      if (!committed) return null;
      return (
        get().manifest?.clips.find((clip) => clip.id === styledClip.id) ??
        styledClip
      );
    },

    addVideoTrack: (name) => {
      const state = get();
      if (!state.manifest) return null;
      const existingTracks = state.manifest.tracks;
      const clips = state.manifest.clips;
      const videoCount = existingTracks.filter(
        (t) => !isAudioTrack(t, clips)
      ).length;
      const usedIds = new Set(existingTracks.map((t) => t.id));
      let nextIdNum = 1;
      while (usedIds.has(`track-channel-${nextIdNum}`)) nextIdNum += 1;
      const trackName = name?.trim() || `Video ${videoCount + 1}`;
      const newTrack: Track = {
        id: `track-channel-${nextIdNum}`,
        kind: "channel",
        name: trackName,
        muted: false,
        hidden: false,
        locked: false,
        order: 0,
        channel: existingTracks.length + 1,
      };
      const nextTracks = insertTrackVideoUpAudioDown(
        existingTracks,
        clips,
        newTrack,
        "video"
      );
      const nextManifest: ProjectManifest = {
        ...state.manifest,
        tracks: nextTracks,
      };
      if (!commitNormalizedManifest(nextManifest)) return null;
      return (
        get().manifest?.tracks.find((t) => t.id === newTrack.id) ?? nextTracks[0]
      );
    },

    addAudioTrack: (name) => {
      const state = get();
      if (!state.manifest) return null;
      const existingTracks = state.manifest.tracks;
      const clips = state.manifest.clips;
      const audioCount = existingTracks.filter((t) =>
        isAudioTrack(t, clips)
      ).length;
      const trackName = name?.trim() || `Audio ${audioCount + 1}`;
      const newTrack: Track = {
        id: generateId("track"),
        kind: "voice",
        name: trackName,
        muted: false,
        hidden: false,
        locked: false,
        order: existingTracks.length,
        channel: 1,
      };
      const nextTracks = insertTrackVideoUpAudioDown(
        existingTracks,
        clips,
        newTrack,
        "audio"
      );
      const nextManifest: ProjectManifest = {
        ...state.manifest,
        tracks: nextTracks,
      };
      if (!commitNormalizedManifest(nextManifest)) return null;
      return (
        get().manifest?.tracks.find((t) => t.id === newTrack.id) ??
        nextTracks[nextTracks.length - 1]
      );
    },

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

    // Onboarding & project editorial preferences
    setProjectPreferences: (prefs, loaded = true, rootDir) =>
      set((state) => ({
        projectPreferences: prefs,
        projectPreferencesLoaded: loaded,
        projectPreferencesRoot:
          rootDir !== undefined ? rootDir : state.projectPreferencesRoot,
      })),

    loadProjectPreferences: async (rootDir, opts) => {
      const state = get();
      const targetRoot = (
        rootDir ??
        state.projectRoot ??
        state.manifest?.rootDir ??
        ""
      ).trim();
      if (!targetRoot || isDemoManifest(state.manifest)) {
        set({
          projectPreferences: null,
          projectPreferencesLoaded: true,
          projectPreferencesRoot: targetRoot || null,
        });
        return null;
      }
      if (
        !opts?.force &&
        state.projectPreferencesLoaded &&
        state.projectPreferencesRoot === targetRoot
      ) {
        return state.projectPreferences;
      }
      if (typeof readProjectPreferences !== "function") {
        const fallback: ProjectPreferences = {
          videoFormat: null,
          voiceoverMode: null,
          onboardingCompleted: false,
        };
        set({
          projectPreferences: fallback,
          projectPreferencesLoaded: true,
          projectPreferencesRoot: targetRoot,
        });
        return fallback;
      }
      try {
        const prefs = await readProjectPreferences(targetRoot);
        const latest = get();
        const latestRoot = (
          latest.projectRoot ||
          latest.manifest?.rootDir ||
          ""
        ).trim();
        if (latestRoot && latestRoot !== targetRoot) {
          return prefs;
        }
        set({
          projectPreferences: prefs,
          projectPreferencesLoaded: true,
          projectPreferencesRoot: targetRoot,
        });
        return prefs;
      } catch {
        const fallback: ProjectPreferences = {
          videoFormat: null,
          voiceoverMode: null,
          onboardingCompleted: false,
        };
        set({
          projectPreferences: fallback,
          projectPreferencesLoaded: true,
          projectPreferencesRoot: targetRoot,
        });
        return fallback;
      }
    },

    saveProjectPreferences: async ({ videoFormat, voiceoverMode }) => {
      const state = get();
      const targetRoot = (
        state.projectRoot ||
        state.manifest?.rootDir ||
        ""
      ).trim();
      const next: ProjectPreferences = {
        videoFormat,
        voiceoverMode,
        onboardingCompleted: true,
        updatedAt: new Date().toISOString(),
      };
      let saved = next;
      if (
        targetRoot &&
        !isDemoManifest(state.manifest) &&
        typeof writeProjectPreferences === "function"
      ) {
        saved = await writeProjectPreferences(targetRoot, next);
      }
      const preset = VIDEO_FORMAT_PRESETS[videoFormat];
      if (preset && get().manifest) {
        get().updateSceneSettings({
          width: preset.width,
          height: preset.height,
        });
      }
      set({
        projectPreferences: saved,
        projectPreferencesLoaded: true,
        projectPreferencesRoot: targetRoot || null,
        onboardingModalOpen: false,
        onboardingTriggerSource: null,
      });
      return saved;
    },

    requestOnboarding: (source) =>
      set({
        onboardingModalOpen: true,
        onboardingTriggerSource: source,
      }),

    closeOnboardingModal: () =>
      set({
        onboardingModalOpen: false,
        onboardingTriggerSource: null,
      }),

    maybeTriggerFootageOnboarding: async () => {
      const state = get();
      if (!state.manifest || isDemoManifest(state.manifest)) return false;
      const root = (state.projectRoot || state.manifest.rootDir || "").trim();
      if (!root) return false;
      if (state.onboardingModalOpen) return true;
      const prefs =
        state.projectPreferencesLoaded && state.projectPreferencesRoot === root
          ? state.projectPreferences
          : await get().loadProjectPreferences(root);
      if (prefs?.onboardingCompleted) return false;
      set({
        onboardingModalOpen: true,
        onboardingTriggerSource: "footage",
      });
      return true;
    },

    // VSE UI & playback preferences
    setOverlapMode: (mode) => set({ overlapMode: mode }),
    setSequencerOverlay: (key, value) =>
      set((state) => ({
        sequencerOverlays: { ...state.sequencerOverlays, [key]: value },
      })),
    updateSequencerOverlays: (patch) =>
      set((state) => ({
        sequencerOverlays: { ...state.sequencerOverlays, ...patch },
      })),
    setPreviewDisplayMode: (mode) => set({ previewDisplayMode: mode }),
    setPreviewChannelView: (view) => set({ previewChannelView: view }),
    setPreviewSoloChannel: (channel) => {
      const safe = Number.isFinite(channel) ? Math.max(0, Math.floor(channel)) : 0;
      set({ previewSoloChannel: safe });
    },
    setPreviewOverlay: (key, value) =>
      set((state) => ({
        previewOverlays: { ...state.previewOverlays, [key]: value },
      })),
    updatePreviewOverlays: (patch) =>
      set((state) => ({
        previewOverlays: { ...state.previewOverlays, ...patch },
      })),
    setShowGizmos: (show) => set({ showGizmos: Boolean(show) }),
    toggleGizmos: (show) =>
      set((state) => ({
        showGizmos: typeof show === "boolean" ? show : !state.showGizmos,
      })),
    setCursor2D: (cursor) => {
      const x = Number.isFinite(cursor.x) ? cursor.x : 0;
      const y = Number.isFinite(cursor.y) ? cursor.y : 0;
      set({ cursor2D: { x, y } });
    },
    resetCursor2D: () => set({ cursor2D: { x: 0, y: 0 } }),
    setAutoKeying: (enabled) => set({ autoKeying: Boolean(enabled) }),
    toggleAutoKeying: (enabled) =>
      set((state) => ({
        autoKeying: typeof enabled === "boolean" ? enabled : !state.autoKeying,
      })),
    setPlaybackReverse: (reverse) => set({ playbackReverse: Boolean(reverse) }),
    togglePlaybackReverse: () =>
      set((state) => ({ playbackReverse: !state.playbackReverse })),
    setPlaybackSync: (sync) => set({ playbackSync: sync }),
    setAudioScrubbing: (enabled) => set({ audioScrubbing: Boolean(enabled) }),
    toggleAudioScrubbing: (enabled) =>
      set((state) => ({
        audioScrubbing:
          typeof enabled === "boolean" ? enabled : !state.audioScrubbing,
      })),
    setFollowPlayhead: (enabled) => set({ followPlayhead: Boolean(enabled) }),
    toggleFollowPlayhead: (enabled) =>
      set((state) => ({
        followPlayhead:
          typeof enabled === "boolean" ? enabled : !state.followPlayhead,
      })),
    setActiveWorkspace: (workspace) => set({ activeWorkspace: workspace }),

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
      const nextActive =
        incoming.length > 0
          ? incoming[incoming.length - 1]
          : nextIds.length > 0
            ? state.activeClipId && nextIds.includes(state.activeClipId)
              ? state.activeClipId
              : nextIds[nextIds.length - 1]
            : null;
      let nextKeyframe = state.selectedKeyframe;
      if (nextKeyframe && !nextIds.includes(nextKeyframe.clipId)) {
        nextKeyframe = null;
      }
      const nextSelectedObject =
        state.selectedObject && nextIds.includes(state.selectedObject.clipId)
          ? state.selectedObject
          : null;
      set({
        selectedClipIds: nextIds,
        activeClipId: nextActive,
        selectedHandle: null,
        selectedKeyframe: nextKeyframe,
        selectedObject: nextSelectedObject,
      });
    },

    toggleClipSelection: (clipId) => {
      const state = get();
      if (!state.manifest) return;
      const exists = state.manifest.clips.some((clip) => clip.id === clipId);
      if (!exists) return;

      const alreadySelected = state.selectedClipIds.includes(clipId);
      const nextIds = alreadySelected
        ? state.selectedClipIds.filter((id) => id !== clipId)
        : [...state.selectedClipIds, clipId];

      const nextActive = alreadySelected
        ? state.activeClipId === clipId
          ? nextIds.length > 0
            ? nextIds[nextIds.length - 1]
            : null
          : state.activeClipId && nextIds.includes(state.activeClipId)
            ? state.activeClipId
            : nextIds.length > 0
              ? nextIds[nextIds.length - 1]
              : null
        : clipId;

      const nextKeyframe =
        state.selectedKeyframe && nextIds.includes(state.selectedKeyframe.clipId)
          ? state.selectedKeyframe
          : null;
      const nextSelectedObject =
        state.selectedObject && nextIds.includes(state.selectedObject.clipId)
          ? state.selectedObject
          : null;

      set({
        selectedClipIds: nextIds,
        activeClipId: nextActive,
        selectedHandle: null,
        selectedKeyframe: nextKeyframe,
        selectedObject: nextSelectedObject,
      });
    },

    setActiveClipId: (clipId) => {
      const state = get();
      if (clipId === null) {
        set({ activeClipId: null });
        return;
      }
      const exists = state.manifest?.clips.some((clip) => clip.id === clipId);
      if (!exists) return;
      const nextIds = state.selectedClipIds.includes(clipId)
        ? state.selectedClipIds
        : [...state.selectedClipIds, clipId];
      set({ activeClipId: clipId, selectedClipIds: nextIds });
    },

    setSelectedObject: (obj) => {
      if (obj === null) {
        set({ selectedObject: null });
        return;
      }
      const state = get();
      const clip = state.manifest?.clips.find((c) => c.id === obj.clipId);
      if (!clip) {
        set({ selectedObject: null });
        return;
      }
      const track = state.manifest?.tracks.find((t) => t.id === clip.trackId);
      set({
        selectedObject: {
          clipId: clip.id,
          name: obj.name || clip.name,
          stripType: obj.stripType || stripTypeOf(clip),
          trackId: obj.trackId || clip.trackId,
          ...(obj.trackName ?? track?.name
            ? { trackName: obj.trackName ?? track?.name }
            : {}),
          ...(obj.motionModule ?? clip.motionModule
            ? { motionModule: obj.motionModule ?? clip.motionModule }
            : {}),
        },
      });
    },

    clearSelectedObject: () => set({ selectedObject: null }),

    selectHandle: (handle) => {
      if (handle === null) {
        set({ selectedHandle: null });
        return;
      }
      const state = get();
      const exists = state.manifest?.clips.some(
        (clip) => clip.id === handle.clipId
      );
      if (!exists) return;
      set({
        selectedHandle: { ...handle },
        activeClipId: handle.clipId,
        selectedClipIds: state.selectedClipIds.includes(handle.clipId)
          ? state.selectedClipIds
          : [handle.clipId],
      });
    },

    setActiveMetaClipId: (clipId) => {
      if (clipId === null) {
        set({ activeMetaClipId: null });
        return;
      }
      const clip = get().manifest?.clips.find((c) => c.id === clipId);
      if (!clip || clip.stripType !== "meta") return;
      set({ activeMetaClipId: clipId });
    },

    selectAllClips: () => {
      const state = get();
      if (!state.manifest) return;
      const allIds = state.manifest.clips.map((clip) => clip.id);
      const nextActive =
        state.activeClipId && allIds.includes(state.activeClipId)
          ? state.activeClipId
          : allIds.length > 0
            ? allIds[allIds.length - 1]
            : null;
      set({
        selectedClipIds: allIds,
        activeClipId: nextActive,
        selectedHandle: null,
      });
    },

    clearSelection: () =>
      set({
        selectedClipIds: [],
        activeClipId: null,
        selectedHandle: null,
        selectedKeyframe: null,
        selectedObject: null,
      }),

    invertSelection: () => {
      const state = get();
      if (!state.manifest) return;
      const selected = new Set(state.selectedClipIds);
      const inverted = state.manifest.clips
        .filter((clip) => !selected.has(clip.id))
        .map((clip) => clip.id);
      const nextActive =
        inverted.length > 0 ? inverted[inverted.length - 1] : null;
      let nextKeyframe = state.selectedKeyframe;
      if (nextKeyframe && !inverted.includes(nextKeyframe.clipId)) {
        nextKeyframe = null;
      }
      const nextSelectedObject =
        state.selectedObject && inverted.includes(state.selectedObject.clipId)
          ? state.selectedObject
          : null;
      set({
        selectedClipIds: inverted,
        activeClipId: nextActive,
        selectedHandle: null,
        selectedKeyframe: nextKeyframe,
        selectedObject: nextSelectedObject,
      });
    },

    selectSideOfPlayhead: (side, opts) => {
      const state = get();
      if (!state.manifest) return;
      const time = opts?.time ?? state.currentTime;
      const matching = state.manifest.clips
        .filter((clip) => {
          const start = clip.timelineStart;
          const end = clip.timelineStart + clip.duration;
          if (side === "left") return start < time - 1e-9;
          if (side === "right") return end > time + 1e-9;
          return start <= time + 1e-9 && end >= time - 1e-9;
        })
        .map((clip) => clip.id);
      const nextIds = opts?.additive
        ? Array.from(new Set([...state.selectedClipIds, ...matching]))
        : matching;
      set({
        selectedClipIds: nextIds,
        activeClipId: nextIds.length > 0 ? nextIds[nextIds.length - 1] : null,
        selectedHandle: null,
        selectedObject:
          state.selectedObject && nextIds.includes(state.selectedObject.clipId)
            ? state.selectedObject
            : null,
      });
    },

    selectChannelClips: (trackIdOrChannel, opts) => {
      const state = get();
      if (!state.manifest) return;
      const tracks = state.manifest.tracks;
      const track =
        typeof trackIdOrChannel === "number"
          ? tracks.find((t) => channelOfTrack(t, tracks) === trackIdOrChannel)
          : tracks.find((t) => t.id === trackIdOrChannel);
      if (!track) return;
      const matching = state.manifest.clips
        .filter((clip) => clip.trackId === track.id)
        .map((clip) => clip.id);
      const nextIds = opts?.additive
        ? Array.from(new Set([...state.selectedClipIds, ...matching]))
        : matching;
      set({
        selectedClipIds: nextIds,
        activeClipId: nextIds.length > 0 ? nextIds[nextIds.length - 1] : null,
        selectedHandle: null,
        selectedObject:
          state.selectedObject && nextIds.includes(state.selectedObject.clipId)
            ? state.selectedObject
            : null,
      });
    },

    selectGroupedClips: (criterion, referenceClipId) => {
      const state = get();
      if (!state.manifest) return;
      const refId =
        referenceClipId ??
        state.activeClipId ??
        state.selectedClipIds[state.selectedClipIds.length - 1];
      if (!refId) return;
      const refClip = state.manifest.clips.find((c) => c.id === refId);
      if (!refClip) return;

      const refType = stripTypeOf(refClip);
      const refTag = refClip.colorTag ?? "none";
      const refStart = refClip.timelineStart;
      const refEnd = refClip.timelineStart + refClip.duration;

      const matching = state.manifest.clips
        .filter((clip) => {
          switch (criterion) {
            case "type":
              return stripTypeOf(clip) === refType;
            case "color_tag":
              return (clip.colorTag ?? "none") === refTag;
            case "channel":
              return clip.trackId === refClip.trackId;
            case "connected":
              return Boolean(
                refClip.connectedGroupId &&
                  clip.connectedGroupId === refClip.connectedGroupId
              );
            case "effect":
              return Boolean(
                refClip.effect?.type &&
                  clip.effect?.type === refClip.effect.type
              );
            case "overlap": {
              const start = clip.timelineStart;
              const end = clip.timelineStart + clip.duration;
              return start < refEnd - 1e-9 && end > refStart + 1e-9;
            }
          }
        })
        .map((clip) => clip.id);

      const nextIds = matching.includes(refClip.id)
        ? matching
        : [...matching, refClip.id];
      set({
        selectedClipIds: nextIds,
        activeClipId: refClip.id,
        selectedHandle: null,
        selectedObject:
          state.selectedObject && nextIds.includes(state.selectedObject.clipId)
            ? state.selectedObject
            : null,
      });
    },

    boxSelectClips: (range, additive = false) => {
      const state = get();
      if (!state.manifest) return;
      const minT = Math.min(range.startTime, range.endTime);
      const maxT = Math.max(range.startTime, range.endTime);
      const trackSet = range.trackIds ? new Set(range.trackIds) : null;
      const channelSet = range.channels ? new Set(range.channels) : null;
      const tracks = state.manifest.tracks;
      const channelByTrack = new Map(
        tracks.map((t) => [t.id, channelOfTrack(t, tracks)])
      );

      const matching = state.manifest.clips
        .filter((clip) => {
          const start = clip.timelineStart;
          const end = clip.timelineStart + clip.duration;
          if (end < minT - 1e-9 || start > maxT + 1e-9) return false;
          if (trackSet && !trackSet.has(clip.trackId)) return false;
          if (channelSet) {
            const ch = channelByTrack.get(clip.trackId);
            if (ch === undefined || !channelSet.has(ch)) return false;
          }
          return true;
        })
        .map((clip) => clip.id);

      const nextIds = additive
        ? Array.from(new Set([...state.selectedClipIds, ...matching]))
        : matching;
      set({
        selectedClipIds: nextIds,
        activeClipId: nextIds.length > 0 ? nextIds[nextIds.length - 1] : null,
        selectedHandle: null,
        selectedObject:
          state.selectedObject && nextIds.includes(state.selectedObject.clipId)
            ? state.selectedObject
            : null,
      });
    },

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
        state.selectedKeyframe,
        state.activeClipId,
        state.selectedHandle,
        state.activeMetaClipId,
        state.selectedObject
      );
      set({
        manifest: previous,
        projectRoot: previous.rootDir,
        duration,
        currentTime: clampTime(state.currentTime, duration),
        history: { past, future },
        selectedClipIds: pruned.selectedClipIds,
        activeClipId: pruned.activeClipId,
        selectedHandle: pruned.selectedHandle,
        activeMetaClipId: pruned.activeMetaClipId,
        selectedKeyframe: pruned.selectedKeyframe,
        selectedObject: pruned.selectedObject,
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
        state.selectedKeyframe,
        state.activeClipId,
        state.selectedHandle,
        state.activeMetaClipId,
        state.selectedObject
      );
      set({
        manifest: nextManifest,
        projectRoot: nextManifest.rootDir,
        duration,
        currentTime: clampTime(state.currentTime, duration),
        history: { past, future },
        selectedClipIds: pruned.selectedClipIds,
        activeClipId: pruned.activeClipId,
        selectedHandle: pruned.selectedHandle,
        activeMetaClipId: pruned.activeMetaClipId,
        selectedKeyframe: pruned.selectedKeyframe,
        selectedObject: pruned.selectedObject,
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
        {
          selectedClipIds: newIds,
          activeClipId: newIds[newIds.length - 1] ?? null,
          selectedKeyframe: null,
        }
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

    moveClip: (clipId, newStart, opts) => {
      const state = get();
      if (!state.manifest) return;
      const index = state.manifest.clips.findIndex(
        (clip) => clip.id === clipId
      );
      if (index < 0) return;
      const current = state.manifest.clips[index];
      if (isClipLocked(state.manifest, current)) return;
      const moved = moveClipPure(current, newStart);
      if (moved.timelineStart === current.timelineStart && !opts?.applyOverlap) {
        return;
      }
      const clips = [...state.manifest.clips];
      clips[index] = moved;
      const nextManifest: ProjectManifest = { ...state.manifest, clips };
      if (opts?.applyOverlap) {
        commitNormalizedManifest(
          moveClipsBatchPure(nextManifest, {
            clipIds: [clipId],
            deltaSeconds: 0,
            channelDelta: 0,
            overlapMode: opts.overlapMode ?? state.overlapMode,
            applyOverlap: true,
          })
        );
      } else {
        commitClips(clips);
      }
    },

    moveClipsBatch: (clipIds, deltaSeconds, channelDelta = 0, opts) => {
      const state = get();
      if (!state.manifest || clipIds.length === 0) return;
      const next = moveClipsBatchPure(state.manifest, {
        clipIds,
        deltaSeconds,
        channelDelta,
        overlapMode: opts?.overlapMode ?? state.overlapMode,
        applyOverlap: opts?.applyOverlap ?? true,
      });
      if (next === state.manifest) return;
      commitNormalizedManifest(next);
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
        if (state.autoKeying) {
          if (typeof patch.volume === "number" && Number.isFinite(patch.volume)) {
            next = autoKeyClipProperty(
              next,
              "volume",
              patch.volume,
              state.currentTime
            );
          }
          if (patch.transform) {
            const keyable: Array<
              keyof Pick<
                ClipTransform,
                "x" | "y" | "scale" | "rotation" | "opacity"
              >
            > = ["x", "y", "scale", "rotation", "opacity"];
            for (const prop of keyable) {
              const val = patch.transform[prop];
              if (typeof val === "number" && Number.isFinite(val)) {
                next = autoKeyClipProperty(next, prop, val, state.currentTime);
              }
            }
          }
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
      let next = cloneClip(current);
      next.transform = { ...current.transform, ...patch };
      if (state.autoKeying) {
        const keyable: Array<
          keyof Pick<
            ClipTransform,
            "x" | "y" | "scale" | "rotation" | "opacity"
          >
        > = ["x", "y", "scale", "rotation", "opacity"];
        for (const prop of keyable) {
          const val = patch[prop];
          if (typeof val === "number" && Number.isFinite(val)) {
            next = autoKeyClipProperty(next, prop, val, state.currentTime);
          }
        }
      }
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

    // --- Scene & preview range ---

    updateSceneSettings: (patch) => {
      const state = get();
      if (!state.manifest) return;
      const next: ProjectManifest = { ...state.manifest };
      if (typeof patch.name === "string" && patch.name.trim().length > 0) {
        next.name = patch.name.trim();
      }
      if (
        typeof patch.width === "number" &&
        Number.isFinite(patch.width) &&
        patch.width > 0
      ) {
        next.width = Math.round(patch.width);
      }
      if (
        typeof patch.height === "number" &&
        Number.isFinite(patch.height) &&
        patch.height > 0
      ) {
        next.height = Math.round(patch.height);
      }
      if (
        typeof patch.fps === "number" &&
        Number.isFinite(patch.fps) &&
        patch.fps > 0
      ) {
        next.fps = patch.fps;
      }
      if (typeof patch.startFrame === "number" && Number.isFinite(patch.startFrame)) {
        next.startFrame = Math.max(0, Math.floor(patch.startFrame));
      }
      if (typeof patch.endFrame === "number" && Number.isFinite(patch.endFrame)) {
        next.endFrame = Math.max(
          next.startFrame ?? 0,
          Math.floor(patch.endFrame)
        );
      }
      if (patch.colorManagement !== undefined) {
        next.colorManagement = { ...patch.colorManagement };
      }
      commitNormalizedManifest(next);
    },

    setPreviewRange: (start, end, enabled = true) => {
      const state = get();
      if (!state.manifest) return;
      const safeStart = Number.isFinite(start) ? Math.max(0, start) : 0;
      const safeEnd = Number.isFinite(end) ? Math.max(safeStart, end) : safeStart;
      const previewRange: PreviewRange = {
        enabled: Boolean(enabled),
        start: safeStart,
        end: safeEnd,
      };
      commitNormalizedManifest({ ...state.manifest, previewRange });
    },

    clearPreviewRange: () => {
      const state = get();
      if (!state.manifest || !state.manifest.previewRange) return;
      const next = { ...state.manifest };
      delete next.previewRange;
      commitNormalizedManifest(next);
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

    removeChannel: (trackId, options) => {
      const state = get();
      if (!state.manifest) return;
      const next = removeChannelFromManifest(state.manifest, trackId, options);
      if (next === state.manifest) return;
      commitNormalizedManifest(next);
    },

    renameTrack: (trackId, name) => {
      const state = get();
      if (!state.manifest) return;
      const trimmed = name.trim();
      if (trimmed.length === 0) return;
      const track = state.manifest.tracks.find(
        (candidate) => candidate.id === trackId
      );
      if (!track || track.name === trimmed) return;
      const nextTracks = state.manifest.tracks.map((candidate) =>
        candidate.id === trackId ? { ...candidate, name: trimmed } : candidate
      );
      commitNormalizedManifest({ ...state.manifest, tracks: nextTracks });
    },

    moveClipToChannel: (clipId, channel, opts) => {
      const state = get();
      if (!state.manifest) return;
      const moved = moveClipToChannelPure(state.manifest, clipId, channel);
      if (moved === state.manifest && !opts?.applyOverlap) return;
      const next = opts?.applyOverlap
        ? applyOverlapModePure(
            moved,
            clipId,
            opts.overlapMode ?? state.overlapMode
          )
        : moved;
      commitNormalizedManifest(next);
    },

    setClipChannel: (clipId, channel) => {
      get().moveClipToChannel(clipId, channel);
    },

    applyOverlapMode: (clipId, mode) => {
      const state = get();
      if (!state.manifest) return;
      const next = applyOverlapModePure(
        state.manifest,
        clipId,
        mode ?? state.overlapMode
      );
      if (next === state.manifest) return;
      commitNormalizedManifest(next);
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
        activeClipId: result.clip.id,
        selectedKeyframe: null,
      });
      if (!committed) return null;
      // Also surface imported media in the Media Bin for reuse.
      const binAssetPath = metadata.assetPath || sourcePath;
      const binKind: "video" | "image" | "sound" =
        stripType === "sound"
          ? "sound"
          : stripType === "image"
            ? "image"
            : "video";
      set((state) => {
        if (state.mediaBin.some((item) => item.sourcePath === binAssetPath)) {
          return state;
        }
        return {
          mediaBin: [
            {
              id: generateId("asset"),
              name:
                metadata.fileName ||
                binAssetPath.split(/[\\/]/).pop() ||
                "Media",
              sourcePath: binAssetPath,
              relativePath: metadata.relativePath,
              mediaKind: binKind,
              duration: metadata.duration || 5,
              width: metadata.width,
              height: metadata.height,
              fps: metadata.fps,
              waveformPeaks: metadata.waveformPeaks,
              addedAt: new Date().toISOString(),
            },
            ...state.mediaBin,
          ],
        };
      });
      void get().maybeTriggerFootageOnboarding();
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
        activeClipId: result.clip.id,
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
        activeClipId: result.clip.id,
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
        activeClipId: result.clip.id,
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
        activeClipId: result.clip.id,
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
        activeClipId: result.clipIds[result.clipIds.length - 1] ?? null,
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

    // --- Blender VSE strip operators (Wave A) ---

    muteSelectedClips: () => {
      const state = get();
      if (!state.manifest || state.selectedClipIds.length === 0) return;
      const selected = new Set(state.selectedClipIds);
      let changed = false;
      const nextClips = state.manifest.clips.map((clip) => {
        if (!selected.has(clip.id) || isClipLocked(state.manifest!, clip)) {
          return clip;
        }
        if (clip.muted === true) return clip;
        changed = true;
        return { ...cloneClip(clip), muted: true };
      });
      if (changed) commitClips(nextClips);
    },

    unmuteSelectedClips: () => {
      const state = get();
      if (!state.manifest || state.selectedClipIds.length === 0) return;
      const selected = new Set(state.selectedClipIds);
      let changed = false;
      const nextClips = state.manifest.clips.map((clip) => {
        if (!selected.has(clip.id) || isClipLocked(state.manifest!, clip)) {
          return clip;
        }
        if (!clip.muted) return clip;
        changed = true;
        return { ...cloneClip(clip), muted: false };
      });
      if (changed) commitClips(nextClips);
    },

    muteUnselectedClips: () => {
      const state = get();
      if (!state.manifest) return;
      const selected = new Set(state.selectedClipIds);
      let changed = false;
      const nextClips = state.manifest.clips.map((clip) => {
        if (selected.has(clip.id) || isClipLocked(state.manifest!, clip)) {
          return clip;
        }
        if (clip.muted === true) return clip;
        changed = true;
        return { ...cloneClip(clip), muted: true };
      });
      if (changed) commitClips(nextClips);
    },

    lockSelectedClips: () => {
      const state = get();
      if (!state.manifest || state.selectedClipIds.length === 0) return;
      const selected = new Set(state.selectedClipIds);
      let changed = false;
      const nextClips = state.manifest.clips.map((clip) => {
        if (!selected.has(clip.id) || clip.locked === true) return clip;
        changed = true;
        return { ...cloneClip(clip), locked: true };
      });
      if (changed) commitClips(nextClips);
    },

    unlockSelectedClips: () => {
      const state = get();
      if (!state.manifest || state.selectedClipIds.length === 0) return;
      const selected = new Set(state.selectedClipIds);
      let changed = false;
      const nextClips = state.manifest.clips.map((clip) => {
        if (!selected.has(clip.id) || !clip.locked) return clip;
        changed = true;
        return { ...cloneClip(clip), locked: false };
      });
      if (changed) commitClips(nextClips);
    },

    snapSelectedToPlayhead: (atTime) => {
      const state = get();
      if (!state.manifest || state.selectedClipIds.length === 0) return;
      const targetTime = Math.max(0, atTime ?? state.currentTime);
      const selected = new Set(state.selectedClipIds);
      const unlocked = state.manifest.clips.filter(
        (clip) => selected.has(clip.id) && !isClipLocked(state.manifest!, clip)
      );
      if (unlocked.length === 0) return;
      const minStart = Math.min(...unlocked.map((c) => c.timelineStart));
      const delta = targetTime - minStart;
      if (Math.abs(delta) <= 1e-9) return;
      const nextClips = state.manifest.clips.map((clip) => {
        if (!selected.has(clip.id) || isClipLocked(state.manifest!, clip)) {
          return clip;
        }
        return moveClipPure(clip, Math.max(0, clip.timelineStart + delta));
      });
      commitClips(nextClips);
    },

    jumpStripEdge: (direction) => {
      const state = get();
      if (!state.manifest || state.manifest.clips.length === 0) return;
      const eps = 1e-6;
      const edges = new Set<number>([0]);
      for (const clip of state.manifest.clips) {
        if (Number.isFinite(clip.timelineStart)) {
          edges.add(Math.max(0, clip.timelineStart));
        }
        const end = clip.timelineStart + clip.duration;
        if (Number.isFinite(end)) {
          edges.add(Math.max(0, end));
        }
      }
      const sorted = Array.from(edges).sort((a, b) => a - b);
      const now = state.currentTime;
      if (direction === "next") {
        const next = sorted.find((t) => t > now + eps);
        if (next !== undefined) get().setCurrentTime(next);
      } else {
        for (let i = sorted.length - 1; i >= 0; i--) {
          if (sorted[i] < now - eps) {
            get().setCurrentTime(sorted[i]);
            return;
          }
        }
      }
    },

    jumpKeyframe: (direction) => {
      const state = get();
      if (!state.manifest) return;
      const eps = 1e-6;
      const scope =
        state.selectedClipIds.length > 0
          ? state.manifest.clips.filter((c) =>
              state.selectedClipIds.includes(c.id)
            )
          : state.manifest.clips;
      const times = new Set<number>();
      for (const clip of scope) {
        if (!clip.keyframes) continue;
        for (const frames of Object.values(clip.keyframes)) {
          if (!frames) continue;
          for (const kf of frames) {
            const absTime = clip.timelineStart + kf.time;
            if (Number.isFinite(absTime)) times.add(Math.max(0, absTime));
          }
        }
      }
      if (times.size === 0) return;
      const sorted = Array.from(times).sort((a, b) => a - b);
      const now = state.currentTime;
      if (direction === "next") {
        const next = sorted.find((t) => t > now + eps);
        if (next !== undefined) get().setCurrentTime(next);
      } else {
        for (let i = sorted.length - 1; i >= 0; i--) {
          if (sorted[i] < now - eps) {
            get().setCurrentTime(sorted[i]);
            return;
          }
        }
      }
    },

    rippleDeleteSelected: (opts) => {
      const state = get();
      if (!state.manifest || state.selectedClipIds.length === 0) return;
      const next = rippleDeleteClips(
        state.manifest,
        state.selectedClipIds,
        opts
      );
      if (next === state.manifest) return;
      commitNormalizedManifest(next);
    },

    removeGapAtPlayhead: (opts) => {
      const state = get();
      if (!state.manifest) return;
      const time = opts?.atTime ?? state.currentTime;
      const next = removeGapAtTime(state.manifest, time, {
        trackId: opts?.trackId,
      });
      if (next === state.manifest) return;
      commitNormalizedManifest(next);
    },

    insertGapAtPlayhead: (gapDuration = 1, opts) => {
      const state = get();
      if (!state.manifest) return;
      const time = opts?.atTime ?? state.currentTime;
      const next = insertGapAtTime(state.manifest, time, gapDuration, {
        trackId: opts?.trackId,
      });
      if (next === state.manifest) return;
      commitNormalizedManifest(next);
    },

    slipClip: (clipId, delta) => {
      const state = get();
      if (!state.manifest) return;
      const entry = editableClip(state.manifest, clipId);
      if (!entry) return;
      const slipped = slipClipPure(entry.clip, delta);
      if (deepEqual(slipped, entry.clip)) return;
      replaceClipNormalized(entry.index, slipped);
    },

    addFadeToSelected: (mode, opts) => {
      const state = get();
      if (!state.manifest || state.selectedClipIds.length === 0) return;
      const selected = new Set(state.selectedClipIds);
      let changed = false;
      const nextClips = state.manifest.clips.map((clip) => {
        if (!selected.has(clip.id) || isClipLocked(state.manifest!, clip)) {
          return clip;
        }
        const faded = addFadeToClip(clip, mode, {
          duration: opts?.duration,
          playheadTime: opts?.playheadTime ?? state.currentTime,
        });
        if (!deepEqual(faded, clip)) changed = true;
        return faded;
      });
      if (changed) commitClips(nextClips);
    },

    swapEffectInputs: (clipId) => {
      const state = get();
      if (!state.manifest) return;
      const targetId =
        clipId ??
        state.activeClipId ??
        state.selectedClipIds[state.selectedClipIds.length - 1];
      if (!targetId) return;
      const next = swapEffectInputsPure(state.manifest, targetId);
      if (next === state.manifest) return;
      commitNormalizedManifest(next);
    },

    makeMetaStrip: (clipIds, name) => {
      const state = get();
      if (!state.manifest) return null;
      const ids = clipIds ?? state.selectedClipIds;
      const result = makeMetaStripPure(state.manifest, ids, name);
      if (!result) return null;
      const committed = commitNormalizedManifest(result.manifest, {
        selectedClipIds: [result.clip.id],
        activeClipId: result.clip.id,
        selectedKeyframe: null,
      });
      if (!committed) return null;
      return (
        get().manifest?.clips.find((clip) => clip.id === result.clip.id) ??
        result.clip
      );
    },

    unmetaStrip: (metaClipId) => {
      const state = get();
      if (!state.manifest) return;
      const targetId =
        metaClipId ??
        state.activeMetaClipId ??
        state.activeClipId ??
        state.selectedClipIds[state.selectedClipIds.length - 1];
      if (!targetId) return;
      const result = unmetaStripPure(state.manifest, targetId);
      if (!result) return;
      commitNormalizedManifest(result.manifest, {
        selectedClipIds: result.clipIds,
        activeClipId: result.clipIds[result.clipIds.length - 1] ?? null,
        activeMetaClipId:
          state.activeMetaClipId === targetId ? null : state.activeMetaClipId,
        selectedKeyframe: null,
      });
    },

    toggleMetaEdit: (metaClipId) => {
      const state = get();
      if (!state.manifest) return;
      if (state.activeMetaClipId && (!metaClipId || metaClipId === state.activeMetaClipId)) {
        set({ activeMetaClipId: null });
        return;
      }
      const targetId =
        metaClipId ??
        state.activeClipId ??
        state.selectedClipIds[state.selectedClipIds.length - 1];
      if (!targetId) return;
      const clip = state.manifest.clips.find((c) => c.id === targetId);
      if (!clip || clip.stripType !== "meta") return;
      set({ activeMetaClipId: clip.id });
    },

    reorderClipModifier: (clipId, fromIndex, toIndex) => {
      const state = get();
      if (!state.manifest) return;
      const entry = editableClip(state.manifest, clipId);
      if (!entry) return;
      const reordered = reorderClipModifierPure(entry.clip, fromIndex, toIndex);
      if (deepEqual(reordered, entry.clip)) return;
      replaceClipNormalized(entry.index, reordered);
    },

    copyModifiersToSelected: (sourceClipId, targetClipIds) => {
      const state = get();
      if (!state.manifest) return;
      const srcId =
        sourceClipId ??
        state.activeClipId ??
        state.selectedClipIds[state.selectedClipIds.length - 1];
      if (!srcId) return;
      const targets = targetClipIds ?? state.selectedClipIds;
      const next = copyModifiersToSelectedPure(state.manifest, srcId, targets);
      if (next === state.manifest) return;
      commitNormalizedManifest(next);
    },

    connectSelectedClips: () => {
      const state = get();
      if (!state.manifest || state.selectedClipIds.length < 2) return;
      const selected = new Set(state.selectedClipIds);
      const unlocked = state.manifest.clips.filter(
        (clip) => selected.has(clip.id) && !isClipLocked(state.manifest!, clip)
      );
      if (unlocked.length < 2) return;
      const groupId = generateId("group");
      const unlockedSet = new Set(unlocked.map((c) => c.id));
      const nextClips = state.manifest.clips.map((clip) =>
        unlockedSet.has(clip.id)
          ? { ...cloneClip(clip), connectedGroupId: groupId }
          : clip
      );
      commitClips(nextClips);
    },

    disconnectSelectedClips: () => {
      const state = get();
      if (!state.manifest || state.selectedClipIds.length === 0) return;
      const selected = new Set(state.selectedClipIds);
      let changed = false;
      const nextClips = state.manifest.clips.map((clip) => {
        if (
          !selected.has(clip.id) ||
          isClipLocked(state.manifest!, clip) ||
          !clip.connectedGroupId
        ) {
          return clip;
        }
        changed = true;
        const next = cloneClip(clip);
        delete next.connectedGroupId;
        return next;
      });
      if (changed) commitClips(nextClips);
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
