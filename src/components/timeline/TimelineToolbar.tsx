import { useMemo, useState } from "react";
import {
  AudioLines,
  Blend,
  Copy,
  Film,
  Flag,
  Image,
  LayoutTemplate,
  Lock,
  Magnet,
  Minus,
  Music,
  Palette,
  Plus,
  Scissors,
  SlidersHorizontal,
  Sparkles,
  Tag,
  Type,
  Wand2,
} from "lucide-react";
import { channelOfTrack } from "../../engine/normalizeManifest";
import { stripTypeOf } from "../../engine/sequencer";
import { nextMarker, prevMarker } from "../../engine/timelineOps";
import { openFileDialog, type DialogFilter } from "../../lib/tauriBridge";
import { useEditorStore } from "../../store/useEditorStore";
import {
  STRIP_COLOR_TAGS,
  STRIP_MODIFIER_TYPES,
  type Marker,
  type PlaybackSyncMode,
  type PreviewDisplayMode,
  type SelectGroupedCriterion,
  type StripColorTag,
  type StripModifierType,
} from "../../types/project";
import {
  MenuDropdown,
  type MenuDropdownItem,
} from "../layout/MenuDropdown";
import { MODIFIER_LABELS } from "../properties/ModifiersPanel";
import { SnapPopover } from "./SnapPopover";

const MARKER_NEARBY_WINDOW = 0.5;

const PLAYBACK_SYNC_OPTIONS: readonly {
  mode: PlaybackSyncMode;
  label: string;
}[] = [
  { mode: "av_sync", label: "Audio/Video Sync" },
  { mode: "drop_frames", label: "Drop Frames" },
  { mode: "every_frame", label: "Every Frame" },
];

const PREVIEW_DISPLAY_OPTIONS: readonly {
  mode: PreviewDisplayMode;
  label: string;
}[] = [
  { mode: "image", label: "Image" },
  { mode: "luma_waveform", label: "Luma Waveform" },
  { mode: "vectorscope", label: "Vectorscope" },
  { mode: "histogram", label: "Histogram" },
  { mode: "rgb_parade", label: "RGB Parade" },
];

const MOVIE_FILTERS: DialogFilter[] = [
  { name: "Video", extensions: ["mp4", "mov", "mkv", "webm", "avi", "m4v"] },
];

const SOUND_FILTERS: DialogFilter[] = [
  { name: "Audio", extensions: ["wav", "mp3", "aac", "flac", "ogg", "m4a"] },
];

const IMAGE_FILTERS: DialogFilter[] = [
  {
    name: "Image",
    extensions: ["png", "jpg", "jpeg", "webp", "gif", "bmp", "svg"],
  },
];

export const COLOR_TAG_META: Record<
  StripColorTag,
  { label: string; colorVar: string }
> = {
  none: { label: "None", colorVar: "var(--border-strong)" },
  red: { label: "Red", colorVar: "var(--accent-danger)" },
  orange: { label: "Orange", colorVar: "var(--track-bcut)" },
  yellow: { label: "Yellow", colorVar: "var(--accent-amber)" },
  green: { label: "Green", colorVar: "var(--accent-success)" },
  teal: { label: "Teal", colorVar: "#14B8A6" },
  blue: { label: "Blue", colorVar: "var(--accent-blue)" },
  indigo: { label: "Indigo", colorVar: "#6366F1" },
  purple: { label: "Purple", colorVar: "var(--track-voice)" },
  pink: { label: "Pink", colorVar: "#EC4899" },
};

function findNearbyMarker(
  markers: readonly Marker[],
  currentTime: number
): Marker | null {
  let closest: Marker | null = null;
  let minDistance = Infinity;
  for (const marker of markers) {
    const distance = Math.abs(marker.time - currentTime);
    if (distance <= MARKER_NEARBY_WINDOW && distance < minDistance) {
      minDistance = distance;
      closest = marker;
    }
  }
  return closest;
}

export interface TimelineToolbarProps {
  onOpenSpeech?: () => void;
  onOpenTemplates?: () => void;
  onRequestRenameMarker?: (markerId: string) => void;
  viewportWidth?: number;
  className?: string;
}

export function TimelineToolbar({
  onOpenSpeech,
  onOpenTemplates,
  onRequestRenameMarker,
  viewportWidth = 1000,
  className,
}: TimelineToolbarProps) {
  const manifest = useEditorStore((s) => s.manifest);
  const currentTime = useEditorStore((s) => s.currentTime);
  const selectedClipIds = useEditorStore((s) => s.selectedClipIds);
  const selectedKeyframe = useEditorStore((s) => s.selectedKeyframe);
  const activeClipId = useEditorStore((s) => s.activeClipId);
  const activeMetaClipId = useEditorStore((s) => s.activeMetaClipId);
  const history = useEditorStore((s) => s.history);
  const clipboard = useEditorStore((s) => s.clipboard);
  const toolMode = useEditorStore((s) => s.toolMode);
  const setToolMode = useEditorStore((s) => s.setToolMode);
  const magnetEnabled = useEditorStore((s) => s.magnetEnabled);
  const toggleMagnet = useEditorStore((s) => s.toggleMagnet);
  const showKeyframes = useEditorStore((s) => s.showKeyframes);
  const toggleKeyframes = useEditorStore((s) => s.toggleKeyframes);
  const showGizmos = useEditorStore((s) => s.showGizmos);
  const toggleGizmos = useEditorStore((s) => s.toggleGizmos);
  const sequencerOverlays = useEditorStore((s) => s.sequencerOverlays);
  const setSequencerOverlay = useEditorStore((s) => s.setSequencerOverlay);
  const previewOverlays = useEditorStore((s) => s.previewOverlays);
  const setPreviewOverlay = useEditorStore((s) => s.setPreviewOverlay);
  const previewDisplayMode = useEditorStore((s) => s.previewDisplayMode);
  const setPreviewDisplayMode = useEditorStore((s) => s.setPreviewDisplayMode);
  const playbackReverse = useEditorStore((s) => s.playbackReverse);
  const togglePlaybackReverse = useEditorStore((s) => s.togglePlaybackReverse);
  const playbackSync = useEditorStore((s) => s.playbackSync);
  const setPlaybackSync = useEditorStore((s) => s.setPlaybackSync);
  const audioScrubbing = useEditorStore((s) => s.audioScrubbing);
  const toggleAudioScrubbing = useEditorStore((s) => s.toggleAudioScrubbing);
  const followPlayhead = useEditorStore((s) => s.followPlayhead);
  const toggleFollowPlayhead = useEditorStore((s) => s.toggleFollowPlayhead);
  const loop = useEditorStore((s) => s.loop);
  const toggleLoop = useEditorStore((s) => s.toggleLoop);
  const autoKeying = useEditorStore((s) => s.autoKeying);
  const toggleAutoKeying = useEditorStore((s) => s.toggleAutoKeying);
  const zoomIn = useEditorStore((s) => s.zoomIn);
  const zoomOut = useEditorStore((s) => s.zoomOut);
  const zoomFit = useEditorStore((s) => s.zoomFit);
  const undo = useEditorStore((s) => s.undo);
  const redo = useEditorStore((s) => s.redo);
  const selectAllClips = useEditorStore((s) => s.selectAllClips);
  const clearSelection = useEditorStore((s) => s.clearSelection);
  const invertSelection = useEditorStore((s) => s.invertSelection);
  const selectSideOfPlayhead = useEditorStore((s) => s.selectSideOfPlayhead);
  const selectChannelClips = useEditorStore((s) => s.selectChannelClips);
  const selectGroupedClips = useEditorStore((s) => s.selectGroupedClips);
  const cutSelected = useEditorStore((s) => s.cutSelected);
  const pasteClipboard = useEditorStore((s) => s.pasteClipboard);
  const deleteSelected = useEditorStore((s) => s.deleteSelected);
  const splitAtPlayhead = useEditorStore((s) => s.splitAtPlayhead);
  const duplicateSelected = useEditorStore((s) => s.duplicateSelected);
  const moveClipToChannel = useEditorStore((s) => s.moveClipToChannel);
  const rippleDeleteSelected = useEditorStore((s) => s.rippleDeleteSelected);
  const insertGapAtPlayhead = useEditorStore((s) => s.insertGapAtPlayhead);
  const removeGapAtPlayhead = useEditorStore((s) => s.removeGapAtPlayhead);
  const slipClip = useEditorStore((s) => s.slipClip);
  const addFadeToSelected = useEditorStore((s) => s.addFadeToSelected);
  const swapEffectInputs = useEditorStore((s) => s.swapEffectInputs);
  const makeMetaStrip = useEditorStore((s) => s.makeMetaStrip);
  const unmetaStrip = useEditorStore((s) => s.unmetaStrip);
  const toggleMetaEdit = useEditorStore((s) => s.toggleMetaEdit);
  const copyModifiersToSelected = useEditorStore(
    (s) => s.copyModifiersToSelected
  );
  const removeClipModifier = useEditorStore((s) => s.removeClipModifier);
  const connectSelectedClips = useEditorStore((s) => s.connectSelectedClips);
  const disconnectSelectedClips = useEditorStore(
    (s) => s.disconnectSelectedClips
  );
  const snapSelectedToPlayhead = useEditorStore(
    (s) => s.snapSelectedToPlayhead
  );
  const jumpStripEdge = useEditorStore((s) => s.jumpStripEdge);
  const jumpKeyframe = useEditorStore((s) => s.jumpKeyframe);
  const addStripFromMedia = useEditorStore((s) => s.addStripFromMedia);
  const addColorStrip = useEditorStore((s) => s.addColorStrip);
  const addTextStrip = useEditorStore((s) => s.addTextStrip);
  const addAdjustmentStrip = useEditorStore((s) => s.addAdjustmentStrip);
  const addEffectStrip = useEditorStore((s) => s.addEffectStrip);
  const addClipModifier = useEditorStore((s) => s.addClipModifier);
  const setClipColorTag = useEditorStore((s) => s.setClipColorTag);
  const setClipLocked = useEditorStore((s) => s.setClipLocked);
  const updateClip = useEditorStore((s) => s.updateClip);
  const addMarker = useEditorStore((s) => s.addMarker);
  const updateMarker = useEditorStore((s) => s.updateMarker);
  const deleteMarker = useEditorStore((s) => s.deleteMarker);
  const setCurrentTime = useEditorStore((s) => s.setCurrentTime);

  const [inlineMarkerEdit, setInlineMarkerEdit] = useState<{
    id: string;
    value: string;
  } | null>(null);

  const clips = manifest?.clips ?? [];
  const tracks = manifest?.tracks ?? [];
  const markers = manifest?.markers ?? [];

  const selectedClips = useMemo(() => {
    const selectedSet = new Set(selectedClipIds);
    return clips.filter((clip) => selectedSet.has(clip.id));
  }, [clips, selectedClipIds]);

  const selectedSoundClips = useMemo(
    () => selectedClips.filter((clip) => stripTypeOf(clip) === "sound"),
    [selectedClips]
  );

  const selectedVisualClips = useMemo(
    () => selectedClips.filter((clip) => stripTypeOf(clip) !== "sound"),
    [selectedClips]
  );

  const canAddSingleVisualEffect =
    Boolean(manifest) &&
    selectedVisualClips.length === 1 &&
    selectedSoundClips.length === 0;

  const canAddTwoVisualEffect =
    Boolean(manifest) &&
    selectedVisualClips.length === 2 &&
    selectedSoundClips.length === 0;

  const canAddSoundCrossfade =
    Boolean(manifest) &&
    selectedSoundClips.length === 2 &&
    selectedVisualClips.length === 0;

  const singleSelectedVisual =
    selectedClips.length === 1 && selectedVisualClips.length === 1
      ? selectedVisualClips[0]
      : null;

  const singleSelectedSound =
    selectedClips.length === 1 && selectedSoundClips.length === 1
      ? selectedSoundClips[0]
      : null;

  const singleSelectedClip =
    selectedClips.length === 1 ? selectedClips[0] : null;

  const activeSelectedClip = useMemo(() => {
    if (selectedClips.length === 0) return null;
    if (activeClipId) {
      const active = selectedClips.find((clip) => clip.id === activeClipId);
      if (active) return active;
    }
    return selectedClips[selectedClips.length - 1];
  }, [selectedClips, activeClipId]);

  const unlockedSelectedClips = useMemo(
    () => selectedClips.filter((clip) => !clip.locked),
    [selectedClips]
  );

  const modifierVisualTarget =
    singleSelectedVisual && !singleSelectedVisual.locked
      ? singleSelectedVisual
      : null;
  const modifierSoundTarget =
    singleSelectedSound && !singleSelectedSound.locked
      ? singleSelectedSound
      : null;
  const modifierTargetFor = (type: StripModifierType) =>
    type === "sound_eq" ? modifierSoundTarget : modifierVisualTarget;
  const modifierSingleTarget = modifierVisualTarget ?? modifierSoundTarget;
  const canCopyModifiers = Boolean(
    manifest &&
      activeSelectedClip &&
      selectedClips.length >= 2 &&
      (activeSelectedClip.modifiers?.length ?? 0) > 0 &&
      selectedClips.some(
        (clip) => clip.id !== activeSelectedClip.id && !clip.locked
      )
  );
  const canRemoveLastModifier = Boolean(
    manifest &&
      modifierSingleTarget &&
      (modifierSingleTarget.modifiers?.length ?? 0) > 0
  );

  const selectedMetaClip = useMemo(() => {
    if (activeSelectedClip && stripTypeOf(activeSelectedClip) === "meta") {
      return activeSelectedClip;
    }
    return selectedClips.find((clip) => stripTypeOf(clip) === "meta") ?? null;
  }, [activeSelectedClip, selectedClips]);

  const activeMetaClip = useMemo(() => {
    if (!activeMetaClipId) return null;
    return clips.find((clip) => clip.id === activeMetaClipId) ?? null;
  }, [activeMetaClipId, clips]);

  const metaActionTarget = selectedMetaClip ?? activeMetaClip;
  const canMakeMeta = Boolean(manifest) && unlockedSelectedClips.length > 0;
  const canUnmeta = Boolean(
    manifest &&
      metaActionTarget &&
      !metaActionTarget.locked &&
      (metaActionTarget.metaClips?.length ?? 0) > 0
  );
  const canToggleMetaEdit = Boolean(
    manifest && (metaActionTarget || activeMetaClipId)
  );

  const canRippleDelete = Boolean(manifest) && unlockedSelectedClips.length > 0;
  const canInsertGap = Boolean(manifest) && clips.length > 0;
  const canSnapSelected = Boolean(manifest) && unlockedSelectedClips.length > 0;
  const fadeDisabled = !manifest || unlockedSelectedClips.length === 0;

  const swapEffectTarget = activeSelectedClip;
  const canSwapEffectInputs = Boolean(
    manifest &&
      swapEffectTarget &&
      !swapEffectTarget.locked &&
      swapEffectTarget.effect &&
      (swapEffectTarget.effect.input1 || swapEffectTarget.effect.input2) &&
      swapEffectTarget.effect.input1 !== swapEffectTarget.effect.input2
  );

  const canConnectSelected = Boolean(manifest) && unlockedSelectedClips.length >= 2;
  const canDisconnectSelected = Boolean(
    manifest &&
      selectedClips.some(
        (clip) => !clip.locked && Boolean(clip.connectedGroupId)
      )
  );

  const slipTarget =
    singleSelectedClip && !singleSelectedClip.locked ? singleSelectedClip : null;
  const frameRate =
    manifest && Number.isFinite(manifest.fps) && manifest.fps > 0
      ? manifest.fps
      : 30;
  const frameDelta = 1 / frameRate;
  const slipPresets: ReadonlyArray<{ label: string; delta: number }> = [
    { label: "Slip Backward 1 Frame", delta: -frameDelta },
    { label: "Slip Forward 1 Frame", delta: frameDelta },
    { label: "Slip Backward 0.5 s", delta: -0.5 },
    { label: "Slip Forward 0.5 s", delta: 0.5 },
    { label: "Slip Backward 1 s", delta: -1 },
    { label: "Slip Forward 1 s", delta: 1 },
  ];

  const hasAnyKeyframe = useMemo(() => {
    const scope = selectedClips.length > 0 ? selectedClips : clips;
    return scope.some(
      (clip) =>
        clip.keyframes &&
        Object.values(clip.keyframes).some(
          (frames) => Array.isArray(frames) && frames.length > 0
        )
    );
  }, [selectedClips, clips]);

  const nearbyMarker = useMemo(
    () => findNearbyMarker(markers, currentTime),
    [markers, currentTime]
  );
  const nextMarkerTarget = manifest ? nextMarker(manifest, currentTime) : null;
  const prevMarkerTarget = manifest ? prevMarker(manifest, currentTime) : null;

  const channelEntries = useMemo(
    () =>
      tracks
        .map((track) => ({
          track,
          channel: channelOfTrack(track, tracks),
        }))
        .sort((a, b) => a.channel - b.channel),
    [tracks]
  );

  const selectedChannels = useMemo(() => {
    const set = new Set<number>();
    for (const clip of selectedClips) {
      const track = tracks.find((candidate) => candidate.id === clip.trackId);
      if (track) set.add(channelOfTrack(track, tracks));
    }
    return set;
  }, [selectedClips, tracks]);

  const handleImportMedia = async (
    mediaKind: "video" | "image" | "sound",
    title: string,
    filters: DialogFilter[]
  ) => {
    const picked = await openFileDialog({
      title,
      multiple: false,
      filters,
    });
    const pickedPaths = Array.isArray(picked) ? picked : picked ? [picked] : [];
    const seen = new Set<string>();
    for (const filePath of pickedPaths) {
      if (
        typeof filePath !== "string" ||
        filePath.length === 0 ||
        seen.has(filePath)
      ) {
        continue;
      }
      seen.add(filePath);
      await addStripFromMedia(filePath, mediaKind);
    }
  };

  const selectGroupedBy = (criterion: SelectGroupedCriterion) => {
    if (!activeSelectedClip) return;
    selectGroupedClips(criterion, activeSelectedClip.id);
  };

  const viewItems: MenuDropdownItem[] = [
    {
      kind: "action",
      label: "Zoom In",
      shortcut: "+",
      onSelect: () => zoomIn(),
    },
    {
      kind: "action",
      label: "Zoom Out",
      shortcut: "-",
      onSelect: () => zoomOut(),
    },
    {
      kind: "action",
      label: "Fit Timeline",
      shortcut: "Shift+Z",
      onSelect: () => zoomFit(viewportWidth),
    },
    { kind: "separator" },
    {
      kind: "action",
      label: "Undo",
      shortcut: "Ctrl+Z",
      disabled: history.past.length === 0,
      onSelect: () => undo(),
    },
    {
      kind: "action",
      label: "Redo",
      shortcut: "Ctrl+Shift+Z",
      disabled: history.future.length === 0,
      onSelect: () => redo(),
    },
    { kind: "separator" },
    {
      kind: "action",
      label: "Show Keyframes",
      shortcut: "K",
      checked: showKeyframes,
      onSelect: () => toggleKeyframes(),
    },
    { kind: "separator" },
    {
      kind: "submenu",
      label: "Sequencer Overlays",
      items: [
        {
          kind: "action",
          label: "Show Grid",
          checked: sequencerOverlays.showGrid,
          onSelect: () =>
            setSequencerOverlay("showGrid", !sequencerOverlays.showGrid),
        },
        {
          kind: "action",
          label: "Show Thumbnails",
          checked: sequencerOverlays.showThumbnails,
          onSelect: () =>
            setSequencerOverlay(
              "showThumbnails",
              !sequencerOverlays.showThumbnails
            ),
        },
        {
          kind: "action",
          label: "Show Waveforms",
          checked: sequencerOverlays.showWaveforms !== "off",
          onSelect: () =>
            setSequencerOverlay(
              "showWaveforms",
              sequencerOverlays.showWaveforms === "off" ? "strip" : "off"
            ),
        },
        {
          kind: "action",
          label: "Half Waveforms",
          checked: sequencerOverlays.halfWaveforms,
          onSelect: () =>
            setSequencerOverlay(
              "halfWaveforms",
              !sequencerOverlays.halfWaveforms
            ),
        },
        {
          kind: "action",
          label: "Show Offsets",
          checked: sequencerOverlays.showOffsets,
          onSelect: () =>
            setSequencerOverlay("showOffsets", !sequencerOverlays.showOffsets),
        },
        {
          kind: "action",
          label: "Show F-Curves",
          checked: sequencerOverlays.showFcurves,
          onSelect: () =>
            setSequencerOverlay("showFcurves", !sequencerOverlays.showFcurves),
        },
        {
          kind: "action",
          label: "Show Strip Names",
          checked: sequencerOverlays.showStripName,
          onSelect: () =>
            setSequencerOverlay(
              "showStripName",
              !sequencerOverlays.showStripName
            ),
        },
        {
          kind: "action",
          label: "Show Strip Sources",
          checked: sequencerOverlays.showStripSource,
          onSelect: () =>
            setSequencerOverlay(
              "showStripSource",
              !sequencerOverlays.showStripSource
            ),
        },
        {
          kind: "action",
          label: "Show Strip Duration",
          checked: sequencerOverlays.showStripDuration,
          onSelect: () =>
            setSequencerOverlay(
              "showStripDuration",
              !sequencerOverlays.showStripDuration
            ),
        },
        {
          kind: "action",
          label: "Show Color Tags",
          checked: sequencerOverlays.showColorTags,
          onSelect: () =>
            setSequencerOverlay(
              "showColorTags",
              !sequencerOverlays.showColorTags
            ),
        },
        {
          kind: "action",
          label: "Show Seconds",
          checked: sequencerOverlays.showSeconds,
          onSelect: () =>
            setSequencerOverlay("showSeconds", !sequencerOverlays.showSeconds),
        },
      ],
    },
    {
      kind: "submenu",
      label: "Preview Overlays",
      items: [
        {
          kind: "action",
          label: "Show Overlays",
          checked: previewOverlays.enabled,
          onSelect: () =>
            setPreviewOverlay("enabled", !previewOverlays.enabled),
        },
        {
          kind: "action",
          label: "Safe Areas",
          checked: previewOverlays.safeAreas,
          onSelect: () =>
            setPreviewOverlay("safeAreas", !previewOverlays.safeAreas),
        },
        {
          kind: "action",
          label: "Show Outline",
          checked: previewOverlays.outline,
          onSelect: () =>
            setPreviewOverlay("outline", !previewOverlays.outline),
        },
        {
          kind: "action",
          label: "Show Metadata",
          checked: previewOverlays.metadata,
          onSelect: () =>
            setPreviewOverlay("metadata", !previewOverlays.metadata),
        },
        {
          kind: "action",
          label: "Show Cursor",
          checked: previewOverlays.cursor,
          onSelect: () => setPreviewOverlay("cursor", !previewOverlays.cursor),
        },
        {
          kind: "action",
          label: "Show Annotations",
          checked: previewOverlays.annotations,
          onSelect: () =>
            setPreviewOverlay("annotations", !previewOverlays.annotations),
        },
      ],
    },
    {
      kind: "action",
      label: "Show Gizmos",
      checked: showGizmos,
      onSelect: () => toggleGizmos(),
    },
    { kind: "separator" },
    {
      kind: "action",
      label: "Playback Reverse",
      checked: playbackReverse,
      onSelect: () => togglePlaybackReverse(),
    },
    {
      kind: "action",
      label: "Loop Playback",
      checked: loop,
      onSelect: () => toggleLoop(),
    },
    {
      kind: "action",
      label: "Audio Scrubbing",
      checked: audioScrubbing,
      onSelect: () => toggleAudioScrubbing(),
    },
    {
      kind: "action",
      label: "Follow Playhead",
      checked: followPlayhead,
      onSelect: () => toggleFollowPlayhead(),
    },
    {
      kind: "action",
      label: "Auto Keying",
      checked: autoKeying,
      onSelect: () => toggleAutoKeying(),
    },
    { kind: "separator" },
    {
      kind: "submenu",
      label: "Playback Sync",
      items: PLAYBACK_SYNC_OPTIONS.map(({ mode, label }) => ({
        kind: "action" as const,
        label,
        checked: playbackSync === mode,
        onSelect: () => setPlaybackSync(mode),
      })),
    },
    {
      kind: "submenu",
      label: "Preview Display",
      items: PREVIEW_DISPLAY_OPTIONS.map(({ mode, label }) => ({
        kind: "action" as const,
        label,
        checked: previewDisplayMode === mode,
        onSelect: () => setPreviewDisplayMode(mode),
      })),
    },
  ];

  const selectItems: MenuDropdownItem[] = [
    {
      kind: "action",
      label: "Select All",
      disabled: clips.length === 0,
      onSelect: () => selectAllClips(),
    },
    {
      kind: "action",
      label: "Clear Selection",
      disabled: selectedClipIds.length === 0 && !selectedKeyframe,
      onSelect: () => clearSelection(),
    },
    {
      kind: "action",
      label: "Invert Selection",
      disabled: clips.length === 0,
      onSelect: () => invertSelection(),
    },
    {
      kind: "action",
      label: "Box Select Tool",
      checked: toolMode === "box_select",
      onSelect: () => setToolMode("box_select"),
    },
    { kind: "separator" },
    {
      kind: "submenu",
      label: "Select Side of Playhead",
      disabled: !manifest || clips.length === 0,
      items: [
        {
          kind: "action",
          label: "Before Playhead",
          disabled: clips.length === 0,
          onSelect: () => selectSideOfPlayhead("left"),
        },
        {
          kind: "action",
          label: "After Playhead",
          disabled: clips.length === 0,
          onSelect: () => selectSideOfPlayhead("right"),
        },
        {
          kind: "action",
          label: "At Playhead",
          disabled: clips.length === 0,
          onSelect: () => selectSideOfPlayhead("current"),
        },
      ],
    },
    {
      kind: "submenu",
      label: "Select Channel",
      disabled: !manifest || clips.length === 0 || channelEntries.length === 0,
      items: channelEntries.map(({ track, channel }) => {
        const isCurrentChannel =
          selectedChannels.size === 1 && selectedChannels.has(channel);
        const label =
          track.name === `Channel ${channel}`
            ? `Channel ${channel}`
            : `Channel ${channel} (${track.name})`;
        const hasClips = clips.some((clip) => clip.trackId === track.id);
        return {
          kind: "action" as const,
          label,
          ariaLabel: `Channel ${channel}`,
          checked: isCurrentChannel,
          disabled: !hasClips,
          onSelect: () => selectChannelClips(channel),
        };
      }),
    },
    {
      kind: "submenu",
      label: "Select Grouped",
      disabled: !activeSelectedClip,
      items: [
        {
          kind: "action",
          label: "Type",
          disabled: !activeSelectedClip,
          onSelect: () => selectGroupedBy("type"),
        },
        {
          kind: "action",
          label: "Color Tag",
          disabled: !activeSelectedClip,
          onSelect: () => selectGroupedBy("color_tag"),
        },
        {
          kind: "action",
          label: "Channel",
          disabled: !activeSelectedClip,
          onSelect: () => selectGroupedBy("channel"),
        },
        {
          kind: "action",
          label: "Connected",
          disabled: !activeSelectedClip || !activeSelectedClip.connectedGroupId,
          onSelect: () => selectGroupedBy("connected"),
        },
        {
          kind: "action",
          label: "Effect",
          disabled: !activeSelectedClip || !activeSelectedClip.effect?.type,
          onSelect: () => selectGroupedBy("effect"),
        },
        {
          kind: "action",
          label: "Overlap",
          disabled: !activeSelectedClip,
          onSelect: () => selectGroupedBy("overlap"),
        },
      ],
    },
    { kind: "separator" },
    {
      kind: "action",
      label: "Delete Selected",
      shortcut: "Del",
      disabled: selectedClipIds.length === 0 && !selectedKeyframe,
      onSelect: () => deleteSelected(),
    },
  ];

  const markerItems: MenuDropdownItem[] = [
    {
      kind: "action",
      label: "Add Marker",
      shortcut: "M",
      icon: <Flag size={12} aria-hidden="true" />,
      disabled: !manifest,
      onSelect: () => {
        addMarker(currentTime);
      },
    },
    {
      kind: "action",
      label: "Rename Marker…",
      ariaLabel: "Rename Marker",
      disabled: !nearbyMarker,
      onSelect: () => {
        if (!nearbyMarker) return;
        if (onRequestRenameMarker) {
          onRequestRenameMarker(nearbyMarker.id);
        } else {
          setInlineMarkerEdit({
            id: nearbyMarker.id,
            value: nearbyMarker.name,
          });
        }
      },
    },
    {
      kind: "action",
      label: "Delete Marker",
      disabled: !nearbyMarker,
      onSelect: () => {
        if (nearbyMarker) deleteMarker(nearbyMarker.id);
      },
    },
    { kind: "separator" },
    {
      kind: "action",
      label: "Jump to Next Marker",
      disabled: !nextMarkerTarget,
      onSelect: () => {
        if (nextMarkerTarget) setCurrentTime(nextMarkerTarget.time);
      },
    },
    {
      kind: "action",
      label: "Jump to Previous Marker",
      disabled: !prevMarkerTarget,
      onSelect: () => {
        if (prevMarkerTarget) setCurrentTime(prevMarkerTarget.time);
      },
    },
  ];

  const addItems: MenuDropdownItem[] = [
    {
      kind: "action",
      label: "Movie…",
      ariaLabel: "Movie",
      icon: <Film size={12} aria-hidden="true" />,
      disabled: !manifest,
      onSelect: () => {
        void handleImportMedia("video", "Add Movie Strip", MOVIE_FILTERS);
      },
    },
    {
      kind: "action",
      label: "Sound…",
      ariaLabel: "Sound",
      icon: <Music size={12} aria-hidden="true" />,
      disabled: !manifest,
      onSelect: () => {
        void handleImportMedia("sound", "Add Sound Strip", SOUND_FILTERS);
      },
    },
    {
      kind: "action",
      label: "Image/Sequence…",
      ariaLabel: "Image/Sequence",
      icon: <Image size={12} aria-hidden="true" />,
      disabled: !manifest,
      onSelect: () => {
        void handleImportMedia("image", "Add Image Strip", IMAGE_FILTERS);
      },
    },
    { kind: "separator" },
    {
      kind: "action",
      label: "Color",
      icon: <Palette size={12} aria-hidden="true" />,
      disabled: !manifest,
      onSelect: () => {
        addColorStrip();
      },
    },
    {
      kind: "action",
      label: "Text",
      icon: <Type size={12} aria-hidden="true" />,
      disabled: !manifest,
      onSelect: () => {
        addTextStrip();
      },
    },
    {
      kind: "action",
      label: "Adjustment Layer",
      icon: <SlidersHorizontal size={12} aria-hidden="true" />,
      disabled: !manifest,
      onSelect: () => {
        addAdjustmentStrip();
      },
    },
    { kind: "separator" },
    {
      kind: "submenu",
      label: "Effect Strip",
      icon: <Sparkles size={12} aria-hidden="true" />,
      disabled: !manifest,
      items: [
        {
          kind: "action",
          label: "Speed Control",
          disabled: !canAddSingleVisualEffect,
          onSelect: () => {
            addEffectStrip("speed");
          },
        },
        {
          kind: "action",
          label: "Glow",
          disabled: !canAddSingleVisualEffect,
          onSelect: () => {
            addEffectStrip("glow");
          },
        },
        {
          kind: "action",
          label: "Gaussian Blur",
          disabled: !canAddSingleVisualEffect,
          onSelect: () => {
            addEffectStrip("gaussian_blur");
          },
        },
        { kind: "separator" },
        {
          kind: "action",
          label: "Add",
          disabled: !canAddTwoVisualEffect,
          onSelect: () => {
            addEffectStrip("add");
          },
        },
        {
          kind: "action",
          label: "Subtract",
          disabled: !canAddTwoVisualEffect,
          onSelect: () => {
            addEffectStrip("subtract");
          },
        },
        {
          kind: "action",
          label: "Multiply",
          disabled: !canAddTwoVisualEffect,
          onSelect: () => {
            addEffectStrip("multiply");
          },
        },
        {
          kind: "action",
          label: "Alpha Over",
          disabled: !canAddTwoVisualEffect,
          onSelect: () => {
            addEffectStrip("alpha_over");
          },
        },
        {
          kind: "action",
          label: "Alpha Under",
          disabled: !canAddTwoVisualEffect,
          onSelect: () => {
            addEffectStrip("alpha_under");
          },
        },
        {
          kind: "action",
          label: "Color Mix",
          disabled: !canAddTwoVisualEffect,
          onSelect: () => {
            addEffectStrip("color_mix");
          },
        },
      ],
    },
    {
      kind: "submenu",
      label: "Transition",
      icon: <Blend size={12} aria-hidden="true" />,
      disabled: !manifest,
      items: [
        {
          kind: "action",
          label: "Crossfade",
          disabled: !canAddTwoVisualEffect,
          onSelect: () => {
            addEffectStrip("crossfade");
          },
        },
        {
          kind: "action",
          label: "Gamma Crossfade",
          disabled: !canAddTwoVisualEffect,
          onSelect: () => {
            addEffectStrip("gamma_cross");
          },
        },
        {
          kind: "action",
          label: "Wipe",
          disabled: !canAddTwoVisualEffect,
          onSelect: () => {
            addEffectStrip("wipe");
          },
        },
        { kind: "separator" },
        {
          kind: "action",
          label: "Sound Crossfade",
          disabled: !canAddSoundCrossfade,
          onSelect: () => {
            addEffectStrip("crossfade");
          },
        },
      ],
    },
  ];

  const hasLockedClips = clips.some((clip) => Boolean(clip.locked));
  const hasMutedClips = clips.some((clip) => Boolean(clip.muted));
  const commonColorTag: StripColorTag | null =
    selectedClips.length > 0 &&
    selectedClips.every(
      (clip) =>
        (clip.colorTag ?? "none") === (selectedClips[0].colorTag ?? "none")
    )
      ? (selectedClips[0].colorTag ?? "none")
      : null;

  const stripItems: MenuDropdownItem[] = [
    {
      kind: "action",
      label: "Move Tool",
      shortcut: "V",
      checked: toolMode === "select",
      onSelect: () => setToolMode("select"),
    },
    {
      kind: "action",
      label: "Split Tool",
      shortcut: "C",
      checked: toolMode === "split",
      onSelect: () => setToolMode("split"),
    },
    { kind: "separator" },
    {
      kind: "action",
      label: "Split at Playhead",
      icon: <Scissors size={12} aria-hidden="true" />,
      disabled: !manifest || clips.length === 0,
      onSelect: () => splitAtPlayhead(),
    },
    {
      kind: "action",
      label: "Duplicate",
      shortcut: "Shift+D",
      icon: <Copy size={12} aria-hidden="true" />,
      disabled: selectedClips.length === 0,
      onSelect: () => duplicateSelected(),
    },
    {
      kind: "action",
      label: "Ripple Delete",
      disabled: !canRippleDelete,
      onSelect: () => rippleDeleteSelected(),
    },
    {
      kind: "submenu",
      label: "Move to Channel",
      disabled: selectedClips.length === 0 || channelEntries.length === 0,
      items: channelEntries.map(({ track, channel }) => {
        const isCurrentChannel =
          selectedChannels.size === 1 && selectedChannels.has(channel);
        const label =
          track.name === `Channel ${channel}`
            ? `Channel ${channel}`
            : `Channel ${channel} (${track.name})`;
        return {
          kind: "action" as const,
          label,
          ariaLabel: `Channel ${channel}`,
          checked: isCurrentChannel,
          disabled: track.locked || isCurrentChannel,
          onSelect: () => {
            for (const clip of selectedClips) {
              moveClipToChannel(clip.id, channel);
            }
          },
        };
      }),
    },
    { kind: "separator" },
    {
      kind: "submenu",
      label: "Lock / Mute",
      icon: <Lock size={12} aria-hidden="true" />,
      disabled: !manifest || clips.length === 0,
      items: [
        {
          kind: "action",
          label: "Lock Selected",
          disabled: selectedClips.length === 0,
          onSelect: () => {
            for (const clip of selectedClips) {
              setClipLocked(clip.id, true);
            }
          },
        },
        {
          kind: "action",
          label: "Unlock All",
          disabled: !hasLockedClips,
          onSelect: () => {
            for (const clip of clips) {
              if (clip.locked) setClipLocked(clip.id, false);
            }
          },
        },
        { kind: "separator" },
        {
          kind: "action",
          label: "Mute Selected",
          disabled: selectedClips.length === 0,
          onSelect: () => {
            for (const clip of selectedClips) {
              updateClip(clip.id, { muted: true });
            }
          },
        },
        {
          kind: "action",
          label: "Mute Unselected",
          disabled:
            selectedClips.length === 0 || selectedClips.length === clips.length,
          onSelect: () => {
            const selectedSet = new Set(selectedClipIds);
            for (const clip of clips) {
              if (!selectedSet.has(clip.id)) {
                updateClip(clip.id, { muted: true });
              }
            }
          },
        },
        {
          kind: "action",
          label: "Unmute All",
          disabled: !hasMutedClips,
          onSelect: () => {
            for (const clip of clips) {
              if (clip.muted) updateClip(clip.id, { muted: false });
            }
          },
        },
      ],
    },
    {
      kind: "submenu",
      label: "Color Tag",
      icon: <Tag size={12} aria-hidden="true" />,
      disabled: selectedClips.length === 0,
      items: STRIP_COLOR_TAGS.map((tag) => {
        const meta = COLOR_TAG_META[tag];
        return {
          kind: "action" as const,
          label: meta.label,
          checked: commonColorTag === tag,
          icon:
            tag === "none" ? undefined : (
              <span
                aria-hidden="true"
                className="h-2.5 w-2.5 rounded-full"
                style={{ backgroundColor: meta.colorVar }}
              />
            ),
          onSelect: () => {
            for (const clip of selectedClips) {
              setClipColorTag(clip.id, tag);
            }
          },
        };
      }),
    },
    {
      kind: "submenu",
      label: "Modifiers",
      icon: <Wand2 size={12} aria-hidden="true" />,
      disabled: !manifest || clips.length === 0,
      items: [
        ...STRIP_MODIFIER_TYPES.map((type) => {
          const target = modifierTargetFor(type);
          return {
            kind: "action" as const,
            label: `Add ${MODIFIER_LABELS[type]}`,
            disabled: !target,
            onSelect: () => {
              if (target) addClipModifier(target.id, type);
            },
          };
        }),
        { kind: "separator" as const },
        {
          kind: "action" as const,
          label: "Copy Modifiers to Selected",
          disabled: !canCopyModifiers,
          onSelect: () => {
            if (activeSelectedClip) {
              copyModifiersToSelected(activeSelectedClip.id, selectedClipIds);
            }
          },
        },
        {
          kind: "action" as const,
          label: "Remove Last Modifier",
          disabled: !canRemoveLastModifier,
          onSelect: () => {
            if (!modifierSingleTarget) return;
            const modifiers = modifierSingleTarget.modifiers ?? [];
            const last = modifiers[modifiers.length - 1];
            if (last) removeClipModifier(modifierSingleTarget.id, last.id);
          },
        },
      ],
    },
    {
      kind: "submenu",
      label: "Fade",
      disabled: fadeDisabled,
      items: [
        {
          kind: "action",
          label: "Fade In",
          disabled: fadeDisabled,
          onSelect: () => addFadeToSelected("in"),
        },
        {
          kind: "action",
          label: "Fade Out",
          disabled: fadeDisabled,
          onSelect: () => addFadeToSelected("out"),
        },
        {
          kind: "action",
          label: "Fade In and Out",
          disabled: fadeDisabled,
          onSelect: () => addFadeToSelected("in_out"),
        },
        { kind: "separator" },
        {
          kind: "action",
          label: "Fade from Playhead",
          disabled: fadeDisabled,
          onSelect: () =>
            addFadeToSelected("from_playhead", { playheadTime: currentTime }),
        },
        {
          kind: "action",
          label: "Fade to Playhead",
          disabled: fadeDisabled,
          onSelect: () =>
            addFadeToSelected("to_playhead", { playheadTime: currentTime }),
        },
        { kind: "separator" },
        {
          kind: "action",
          label: "Clear Fade",
          disabled: fadeDisabled,
          onSelect: () => addFadeToSelected("clear"),
        },
      ],
    },
    {
      kind: "submenu",
      label: "Meta",
      disabled: !manifest,
      items: [
        {
          kind: "action",
          label: "Make Meta Strip",
          disabled: !canMakeMeta,
          onSelect: () => {
            makeMetaStrip();
          },
        },
        {
          kind: "action",
          label: "Unmeta Strip",
          disabled: !canUnmeta,
          onSelect: () => {
            if (metaActionTarget) unmetaStrip(metaActionTarget.id);
          },
        },
        {
          kind: "action",
          label: "Toggle Meta Edit",
          checked: Boolean(activeMetaClipId),
          disabled: !canToggleMetaEdit,
          onSelect: () => {
            if (metaActionTarget) toggleMetaEdit(metaActionTarget.id);
            else toggleMetaEdit();
          },
        },
      ],
    },
    {
      kind: "submenu",
      label: "Slip Clip",
      disabled: !slipTarget,
      items: slipPresets.map(({ label, delta }) => ({
        kind: "action" as const,
        label,
        disabled: !slipTarget,
        onSelect: () => {
          if (slipTarget) slipClip(slipTarget.id, delta);
        },
      })),
    },
    { kind: "separator" },
    {
      kind: "action",
      label: "Insert Gap at Playhead",
      disabled: !canInsertGap,
      onSelect: () => insertGapAtPlayhead(),
    },
    {
      kind: "action",
      label: "Remove Gap at Playhead",
      disabled: !canInsertGap,
      onSelect: () => removeGapAtPlayhead(),
    },
    {
      kind: "action",
      label: "Snap Selected to Playhead",
      disabled: !canSnapSelected,
      onSelect: () => snapSelectedToPlayhead(),
    },
    {
      kind: "action",
      label: "Swap Effect Inputs",
      disabled: !canSwapEffectInputs,
      onSelect: () => {
        if (swapEffectTarget) swapEffectInputs(swapEffectTarget.id);
      },
    },
    {
      kind: "action",
      label: "Connect Selected Clips",
      disabled: !canConnectSelected,
      onSelect: () => connectSelectedClips(),
    },
    {
      kind: "action",
      label: "Disconnect Selected Clips",
      disabled: !canDisconnectSelected,
      onSelect: () => disconnectSelectedClips(),
    },
    { kind: "separator" },
    {
      kind: "action",
      label: "Jump to Previous Strip Edge",
      disabled: !manifest || clips.length === 0,
      onSelect: () => jumpStripEdge("prev"),
    },
    {
      kind: "action",
      label: "Jump to Next Strip Edge",
      disabled: !manifest || clips.length === 0,
      onSelect: () => jumpStripEdge("next"),
    },
    {
      kind: "action",
      label: "Jump to Previous Keyframe",
      disabled: !manifest || !hasAnyKeyframe,
      onSelect: () => jumpKeyframe("prev"),
    },
    {
      kind: "action",
      label: "Jump to Next Keyframe",
      disabled: !manifest || !hasAnyKeyframe,
      onSelect: () => jumpKeyframe("next"),
    },
    { kind: "separator" },
    {
      kind: "action",
      label: "Cut",
      shortcut: "Ctrl+X",
      disabled: selectedClips.length === 0,
      onSelect: () => cutSelected(),
    },
    {
      kind: "action",
      label: "Paste",
      shortcut: "Ctrl+V",
      disabled: clipboard.length === 0,
      onSelect: () => pasteClipboard(),
    },
    {
      kind: "action",
      label: "Delete",
      shortcut: "Del",
      disabled: selectedClips.length === 0 && !selectedKeyframe,
      onSelect: () => deleteSelected(),
    },
  ];

  const commitInlineMarkerEdit = () => {
    if (!inlineMarkerEdit) return;
    const trimmed = inlineMarkerEdit.value.trim();
    if (trimmed.length > 0) {
      updateMarker(inlineMarkerEdit.id, { name: trimmed });
    }
    setInlineMarkerEdit(null);
  };

  return (
    <div
      role="toolbar"
      aria-label="Timeline toolbar"
      data-testid="timeline-toolbar"
      className={`relative z-30 flex shrink-0 flex-nowrap items-center gap-1 overflow-visible border-b px-2 ${
        className ?? ""
      }`}
      style={{
        height: "var(--panel-header-h)",
        backgroundColor: "var(--bg-surface)",
        borderColor: "var(--border-subtle)",
      }}
    >
      <span
        className="inline-flex h-6 shrink-0 items-center gap-1.5 rounded-[4px] px-1 text-xs font-semibold"
        style={{ color: "var(--text-primary)" }}
      >
        <Film
          className="h-3.5 w-3.5"
          aria-hidden="true"
          style={{ color: "var(--accent-blue)" }}
        />
        Sequencer
      </span>

      <nav aria-label="Sequencer menus" className="flex items-center gap-0.5">
        <MenuDropdown label="View" items={viewItems} />
        <MenuDropdown label="Select" items={selectItems} />
        <MenuDropdown label="Marker" items={markerItems} />
        <MenuDropdown label="Add" items={addItems} />
        <MenuDropdown label="Strip" items={stripItems} />
      </nav>

      {inlineMarkerEdit ? (
        <input
          type="text"
          autoFocus
          aria-label="Rename marker"
          data-testid="toolbar-marker-rename-input"
          value={inlineMarkerEdit.value}
          onChange={(event) =>
            setInlineMarkerEdit({
              ...inlineMarkerEdit,
              value: event.target.value,
            })
          }
          onBlur={commitInlineMarkerEdit}
          onKeyDown={(event) => {
            event.stopPropagation();
            if (event.key === "Enter") {
              event.preventDefault();
              commitInlineMarkerEdit();
            } else if (event.key === "Escape") {
              event.preventDefault();
              setInlineMarkerEdit(null);
            }
          }}
          className="ml-1 h-5 w-28 rounded-[4px] border px-1.5 text-xs focus-visible:outline-none"
          style={{
            backgroundColor: "var(--bg-canvas)",
            borderColor: "var(--accent-amber)",
            color: "var(--text-primary)",
          }}
        />
      ) : null}

      <div className="ml-auto flex shrink-0 items-center gap-1.5 pl-2">
        <button
          type="button"
          aria-label="Templates"
          title="Templates"
          onClick={() => onOpenTemplates?.()}
          className="inline-flex h-[var(--control-sm)] w-[var(--control-sm)] shrink-0 items-center justify-center rounded-[4px] text-[var(--text-secondary)] transition-colors hover:bg-[var(--bg-elevated)] hover:text-[var(--text-primary)]"
        >
          <LayoutTemplate size={14} aria-hidden="true" />
        </button>

        <button
          type="button"
          aria-label="Speech"
          title="Speech (TTS)"
          data-testid="toolbar-speech"
          onClick={() => onOpenSpeech?.()}
          className="inline-flex h-[var(--control-sm)] shrink-0 items-center gap-1 rounded-[4px] border border-[color-mix(in_srgb,var(--track-voice)_55%,var(--border-subtle))] bg-[color-mix(in_srgb,var(--track-voice)_14%,transparent)] px-2 text-[11px] font-medium text-[var(--track-voice)] transition-colors hover:bg-[color-mix(in_srgb,var(--track-voice)_26%,transparent)]"
        >
          <AudioLines size={14} aria-hidden="true" />
          Speech
        </button>

        <div className="flex shrink-0 items-center gap-0.5">
          <button
            type="button"
            aria-label="Magnet"
            title="Snap (N)"
            aria-pressed={magnetEnabled}
            onClick={() => toggleMagnet()}
            className={[
              "inline-flex h-[var(--control-sm)] shrink-0 items-center gap-1 rounded-[4px] px-2 text-[11px] font-medium transition-colors",
              magnetEnabled
                ? "bg-[var(--accent-blue)] text-white"
                : "bg-[var(--bg-elevated)] text-[var(--text-secondary)] hover:text-[var(--text-primary)]",
            ].join(" ")}
          >
            <Magnet size={14} aria-hidden="true" />
            Snap
          </button>
          <SnapPopover />
        </div>

        <div
          className="flex h-[var(--control-sm)] shrink-0 items-center overflow-hidden rounded-[4px] border"
          style={{
            borderColor: "var(--border-subtle)",
            backgroundColor: "var(--bg-panel)",
          }}
        >
          <button
            type="button"
            aria-label="Zoom Out"
            title="Zoom Out (-)"
            onClick={() => zoomOut()}
            className="flex h-full w-7 items-center justify-center text-[var(--text-secondary)] transition-colors hover:bg-[var(--bg-elevated)] hover:text-[var(--text-primary)]"
          >
            <Minus size={12} aria-hidden="true" />
          </button>
          <button
            type="button"
            aria-label="Zoom In"
            title="Zoom In (+)"
            onClick={() => zoomIn()}
            className="flex h-full w-7 items-center justify-center border-l text-[var(--text-secondary)] transition-colors hover:bg-[var(--bg-elevated)] hover:text-[var(--text-primary)]"
            style={{ borderColor: "var(--border-subtle)" }}
          >
            <Plus size={12} aria-hidden="true" />
          </button>
        </div>
      </div>
    </div>
  );
}

export default TimelineToolbar;
