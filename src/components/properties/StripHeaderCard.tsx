import { useEffect, useState } from "react";
import {
  Film,
  Image as ImageIcon,
  LayoutTemplate,
  Lock,
  Palette,
  SlidersHorizontal,
  Sparkles,
  Type,
  Unlock,
  Volume2,
  VolumeX,
} from "lucide-react";
import {
  STRIP_COLOR_TAGS,
  type Clip,
  type StripColorTag,
  type StripType,
} from "../../types/project";

export interface StripHeaderCardProps {
  clip: Clip;
  stripType: StripType;
  localTime: number;
  locked: boolean;
  trackLocked: boolean;
  hidePanelTitle: boolean;
  onRename: (name: string) => void;
  onToggleMute: () => void;
  onToggleLock: () => void;
  onSelectColorTag: (tag: StripColorTag) => void;
}

const STRIP_TYPE_LABELS: Record<StripType, string> = {
  movie: "Movie",
  image: "Image",
  sound: "Sound",
  text: "Text",
  color: "Color",
  adjustment: "Adjustment",
  effect: "Effect",
  motion: "Motion GFX",
  meta: "Meta",
};

const STRIP_TYPE_COLORS: Record<StripType, string> = {
  movie: "var(--track-bcut-fill)",
  image: "var(--track-acut-fill)",
  sound: "var(--track-voice-fill)",
  text: "var(--accent-blue)",
  color: "var(--accent-amber)",
  adjustment: "var(--bg-elevated)",
  effect: "var(--track-motion-fill)",
  motion: "var(--accent-blue)",
  meta: "var(--bg-elevated)",
};

const COLOR_TAG_SWATCH: Record<StripColorTag, string> = {
  none: "transparent",
  red: "var(--accent-danger)",
  orange: "var(--track-bcut)",
  yellow: "var(--accent-amber)",
  green: "var(--accent-success)",
  teal: "#14B8A6",
  blue: "var(--track-motion)",
  indigo: "#6366F1",
  purple: "var(--track-voice)",
  pink: "#EC4899",
};

function StripTypeIcon({ stripType }: { stripType: StripType }) {
  const props = { size: 13, className: "shrink-0", "aria-hidden": true as const };
  switch (stripType) {
    case "movie":
      return <Film {...props} style={{ color: "var(--track-bcut)" }} />;
    case "image":
      return <ImageIcon {...props} style={{ color: "var(--track-acut)" }} />;
    case "sound":
      return <Volume2 {...props} style={{ color: "var(--track-voice)" }} />;
    case "text":
      return <Type {...props} style={{ color: "var(--accent-blue)" }} />;
    case "color":
      return <Palette {...props} style={{ color: "var(--accent-amber)" }} />;
    case "adjustment":
      return (
        <SlidersHorizontal {...props} style={{ color: "var(--text-secondary)" }} />
      );
    case "effect":
      return <Sparkles {...props} style={{ color: "var(--track-motion)" }} />;
    case "motion":
      return (
        <LayoutTemplate {...props} style={{ color: "var(--track-motion)" }} />
      );
    case "meta":
      return (
        <LayoutTemplate {...props} style={{ color: "var(--accent-blue)" }} />
      );
  }
}

export function StripHeaderCard({
  clip,
  stripType,
  localTime,
  locked,
  trackLocked,
  hidePanelTitle,
  onRename,
  onToggleMute,
  onToggleLock,
  onSelectColorTag,
}: StripHeaderCardProps) {
  const [editingName, setEditingName] = useState(false);
  const [nameDraft, setNameDraft] = useState(clip.name);

  useEffect(() => {
    setEditingName(false);
    setNameDraft(clip.name);
  }, [clip.id, clip.name]);

  const commitName = () => {
    setEditingName(false);
    const trimmed = nameDraft.trim();
    if (trimmed && trimmed !== clip.name) {
      onRename(trimmed);
    } else {
      setNameDraft(clip.name);
    }
  };

  const activeColorTag: StripColorTag = clip.colorTag ?? "none";

  return (
    <header
      data-testid="strip-header-card"
      className="shrink-0 space-y-1.5 border-b border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 py-2"
    >
      {!hidePanelTitle ? (
        <div className="flex items-center gap-1.5">
          <SlidersHorizontal
            size={14}
            style={{ color: "var(--accent-blue)" }}
            aria-hidden="true"
          />
          <h2 className="text-xs font-semibold text-[var(--text-secondary)]">
            Properties
          </h2>
        </div>
      ) : null}

      <div className="flex items-center justify-between gap-1.5">
        <div className="flex min-w-0 flex-1 items-center gap-1.5">
          <StripTypeIcon stripType={stripType} />
          {editingName && !locked ? (
            <input
              type="text"
              aria-label="Strip name"
              autoFocus
              value={nameDraft}
              onChange={(event) => setNameDraft(event.target.value)}
              onBlur={commitName}
              onKeyDown={(event) => {
                if (event.key === "Enter") {
                  event.preventDefault();
                  commitName();
                } else if (event.key === "Escape") {
                  event.preventDefault();
                  setNameDraft(clip.name);
                  setEditingName(false);
                }
              }}
              className="h-6 min-w-0 flex-1 rounded-[4px] border border-[var(--accent-blue)] bg-[var(--bg-elevated)] px-1.5 text-[12px] font-semibold text-[var(--text-primary)] outline-none"
            />
          ) : (
            <button
              type="button"
              disabled={locked}
              title={locked ? clip.name : "Click to rename strip"}
              onClick={() => {
                if (!locked) {
                  setNameDraft(clip.name);
                  setEditingName(true);
                }
              }}
              className="min-w-0 flex-1 truncate rounded-[3px] px-0.5 text-left text-[13px] font-bold text-[var(--text-primary)] transition-colors hover:bg-[var(--bg-elevated)] disabled:cursor-default disabled:hover:bg-transparent"
            >
              {clip.name}
            </button>
          )}
        </div>

        <div className="flex shrink-0 items-center gap-1">
          <button
            type="button"
            aria-label="Toggle strip mute"
            aria-pressed={Boolean(clip.muted)}
            title={clip.muted ? "Unmute strip" : "Mute strip"}
            disabled={locked}
            onClick={onToggleMute}
            className={[
              "flex h-6 w-6 items-center justify-center rounded-[4px] border transition-colors disabled:cursor-not-allowed disabled:opacity-40",
              clip.muted
                ? "border-[var(--accent-amber)] bg-[var(--bg-elevated)] text-[var(--accent-amber)]"
                : "border-transparent text-[var(--text-secondary)] hover:bg-[var(--bg-elevated)] hover:text-[var(--text-primary)]",
            ].join(" ")}
          >
            {clip.muted ? (
              <VolumeX size={12} aria-hidden="true" />
            ) : (
              <Volume2 size={12} aria-hidden="true" />
            )}
          </button>

          <button
            type="button"
            aria-label={clip.locked ? "Unlock strip" : "Lock strip"}
            aria-pressed={Boolean(clip.locked)}
            title={clip.locked ? "Unlock strip" : "Lock strip"}
            onClick={onToggleLock}
            className={[
              "flex h-6 w-6 items-center justify-center rounded-[4px] border transition-colors",
              clip.locked
                ? "border-[var(--accent-amber)] bg-[var(--bg-elevated)] text-[var(--accent-amber)]"
                : "border-transparent text-[var(--text-secondary)] hover:bg-[var(--bg-elevated)] hover:text-[var(--text-primary)]",
            ].join(" ")}
          >
            {clip.locked ? (
              <Lock size={12} aria-hidden="true" />
            ) : (
              <Unlock size={12} aria-hidden="true" />
            )}
          </button>
        </div>
      </div>

      <div className="flex items-center justify-between gap-2">
        <div
          role="group"
          aria-label="Color tag"
          className="flex items-center gap-1"
        >
          {STRIP_COLOR_TAGS.map((tag) => {
            const active = activeColorTag === tag;
            return (
              <button
                key={tag}
                type="button"
                aria-label={`Color tag ${tag}`}
                aria-pressed={active}
                title={`Color tag: ${tag}`}
                disabled={locked}
                onClick={() => onSelectColorTag(tag)}
                className="flex h-[var(--control-xs)] w-[var(--control-xs)] items-center justify-center rounded-full transition-transform disabled:cursor-not-allowed disabled:opacity-40"
              >
                <span
                  aria-hidden="true"
                  className={[
                    "block h-3 w-3 rounded-full border transition-transform",
                    active
                      ? "scale-110 border-[var(--text-primary)] ring-1 ring-[var(--accent-blue)]"
                      : "border-[var(--border-strong)] hover:scale-105",
                  ].join(" ")}
                  style={{ backgroundColor: COLOR_TAG_SWATCH[tag] }}
                />
              </button>
            );
          })}
        </div>

        <div className="flex shrink-0 items-center gap-1.5">
          <span
            className="shrink-0 rounded-[3px] px-1.5 py-0.5 text-[11px] font-semibold leading-none text-[var(--text-primary)]"
            style={{ backgroundColor: STRIP_TYPE_COLORS[stripType] }}
          >
            {STRIP_TYPE_LABELS[stripType]}
          </span>
          <span className="font-mono text-[11px] tabular-nums text-[var(--text-muted)]">
            {localTime.toFixed(2)}s
          </span>
        </div>
      </div>

      {locked ? (
        <div
          role="note"
          data-testid="strip-locked-note"
          className="flex items-center gap-1.5 rounded-[4px] border border-[var(--border-strong)] bg-[var(--bg-panel)] px-2 py-1 text-[11px] text-[var(--accent-amber)]"
        >
          <Lock size={12} className="shrink-0" aria-hidden="true" />
          <span className="truncate">
            {clip.locked
              ? "Strip locked — unlock to edit"
              : trackLocked
                ? "Channel locked — unlock channel to edit"
                : "Locked"}
          </span>
        </div>
      ) : null}
    </header>
  );
}
