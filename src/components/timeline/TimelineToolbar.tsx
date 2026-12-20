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
  Music,
  Palette,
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
  type Marker,
  type StripColorTag,
} from "../../types/project";
import {
  MenuDropdown,
  type MenuDropdownItem,
} from "../layout/MenuDropdown";
import { SnapPopover } from "./SnapPopover";

const MARKER_NEARBY_WINDOW = 0.5;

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
  const clipboard = useEditorStore((s) => s.clipboard);
  const toolMode = useEditorStore((s) => s.toolMode);
  const setToolMode = useEditorStore((s) => s.setToolMode);
  const magnetEnabled = useEditorStore((s) => s.magnetEnabled);
  const toggleMagnet = useEditorStore((s) => s.toggleMagnet);
  const showKeyframes = useEditorStore((s) => s.showKeyframes);
  const toggleKeyframes = useEditorStore((s) => s.toggleKeyframes);
  const zoomIn = useEditorStore((s) => s.zoomIn);
  const zoomOut = useEditorStore((s) => s.zoomOut);
  const zoomFit = useEditorStore((s) => s.zoomFit);
  const selectClip = useEditorStore((s) => s.selectClip);
  const clearSelection = useEditorStore((s) => s.clearSelection);
  const cutSelected = useEditorStore((s) => s.cutSelected);
  const pasteClipboard = useEditorStore((s) => s.pasteClipboard);
  const deleteSelected = useEditorStore((s) => s.deleteSelected);
  const splitAtPlayhead = useEditorStore((s) => s.splitAtPlayhead);
  const duplicateSelected = useEditorStore((s) => s.duplicateSelected);
  const moveClipToChannel = useEditorStore((s) => s.moveClipToChannel);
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
    const filePath = Array.isArray(picked) ? picked[0] : picked;
    if (typeof filePath === "string" && filePath.length > 0) {
      await addStripFromMedia(filePath, mediaKind);
    }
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
      label: "Show Keyframes",
      shortcut: "K",
      checked: showKeyframes,
      onSelect: () => toggleKeyframes(),
    },
  ];

  const selectItems: MenuDropdownItem[] = [
    {
      kind: "action",
      label: "Select All",
      disabled: clips.length === 0,
      onSelect: () => selectClip(clips.map((clip) => clip.id)),
    },
    {
      kind: "action",
      label: "Clear Selection",
      disabled: selectedClipIds.length === 0 && !selectedKeyframe,
      onSelect: () => clearSelection(),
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
    { kind: "separator" },
    {
      kind: "action",
      label: "Generate Speech (TTS)…",
      ariaLabel: "Generate Speech (TTS)",
      disabled: !onOpenSpeech,
      onSelect: () => onOpenSpeech?.(),
    },
    {
      kind: "action",
      label: "Insert Template…",
      ariaLabel: "Insert Template",
      disabled: !onOpenTemplates,
      onSelect: () => onOpenTemplates?.(),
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
      disabled: !singleSelectedVisual,
      items: [
        {
          kind: "action",
          label: "Add Bright/Contrast",
          disabled: !singleSelectedVisual,
          onSelect: () => {
            if (singleSelectedVisual) {
              addClipModifier(singleSelectedVisual.id, "brightness_contrast");
            }
          },
        },
        {
          kind: "action",
          label: "Add Blur",
          disabled: !singleSelectedVisual,
          onSelect: () => {
            if (singleSelectedVisual) {
              addClipModifier(singleSelectedVisual.id, "blur");
            }
          },
        },
      ],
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
          className="ml-1 h-5 w-28 rounded-[4px] border px-1.5 text-xs focus:outline-none"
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
          className="inline-flex h-6 w-6 shrink-0 items-center justify-center rounded-[4px] text-[var(--text-secondary)] transition-colors hover:bg-[var(--bg-elevated)] hover:text-[var(--text-primary)] focus:outline-none"
        >
          <LayoutTemplate size={13} aria-hidden="true" />
        </button>

        <button
          type="button"
          aria-label="Speech"
          title="Speech (TTS)"
          data-testid="toolbar-speech"
          onClick={() => onOpenSpeech?.()}
          className="inline-flex h-6 shrink-0 items-center gap-1 rounded-[4px] border px-2 text-[11px] font-medium transition-colors hover:bg-[var(--bg-elevated)] focus:outline-none"
          style={{
            color: "var(--track-voice)",
            borderColor:
              "color-mix(in srgb, var(--track-voice) 55%, var(--border-subtle))",
            backgroundColor:
              "color-mix(in srgb, var(--track-voice) 14%, transparent)",
          }}
        >
          <AudioLines size={13} aria-hidden="true" />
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
              "inline-flex h-6 shrink-0 items-center gap-1 rounded-[4px] px-2 text-[11px] font-medium transition-colors focus:outline-none",
              magnetEnabled
                ? "bg-[var(--accent-blue)] text-white"
                : "bg-[var(--bg-elevated)] text-[var(--text-secondary)] hover:text-[var(--text-primary)]",
            ].join(" ")}
          >
            <Magnet size={13} aria-hidden="true" />
            Snap
          </button>
          <SnapPopover />
        </div>

        <div
          className="flex h-6 shrink-0 items-center overflow-hidden rounded-[4px] border"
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
            className="flex h-full w-6 items-center justify-center text-xs font-medium text-[var(--text-secondary)] transition-colors hover:bg-[var(--bg-elevated)] hover:text-[var(--text-primary)] focus:outline-none"
          >
            −
          </button>
          <button
            type="button"
            aria-label="Zoom In"
            title="Zoom In (+)"
            onClick={() => zoomIn()}
            className="flex h-full w-6 items-center justify-center border-l text-xs font-medium text-[var(--text-secondary)] transition-colors hover:bg-[var(--bg-elevated)] hover:text-[var(--text-primary)] focus:outline-none"
            style={{ borderColor: "var(--border-subtle)" }}
          >
            +
          </button>
        </div>
      </div>
    </div>
  );
}

export default TimelineToolbar;
