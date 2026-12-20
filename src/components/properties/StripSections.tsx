import type { ReactNode, Ref } from "react";
import { Trash2 } from "lucide-react";
import {
  BLEND_MODES,
  STRIP_FILTERS,
  TEXT_ALIGNS,
  TEXT_VALIGNS,
  WIPE_TRANSITIONS,
  type BlendMode,
  type Clip,
  type ClipTransform,
  type KeyframableProperty,
  type ProjectManifest,
  type StripCrop,
  type StripEffect,
  type StripFilter,
  type StripModifier,
  type StripModifierType,
  type StripType,
  type TextAlign,
  type TextStripData,
  type TextValign,
  type WipeTransition,
} from "../../types/project";
import { channelOfTrack } from "../../engine/normalizeManifest";
import {
  orderedChannels,
  resolveEffectInputs,
  type ChannelClips,
} from "../../engine/sequencer";
import {
  DEFAULT_COLOR_STRIP_COLOR,
  DEFAULT_TEXT_SIZE_RATIO,
  DEFAULT_TEXT_STRIP_COLOR,
  EFFECT_STRIP_LABELS,
} from "../../engine/timelineOps";
import { MenuDropdown, type MenuDropdownItem } from "../layout/MenuDropdown";
import { ScrubNumberInput } from "./ScrubNumberInput";
import {
  clamp,
  ColorRow,
  domId,
  ReadOnlyRow,
  Section,
  SelectRow,
} from "./InspectorPrimitives";

export interface KeyframedScrubOptions {
  min?: number;
  max?: number;
  step?: number;
  precision?: number;
  suffix?: string;
  id?: string;
  disabled?: boolean;
  labelWidthClass?: string;
}

export type RenderKeyframedScrub = (
  property: KeyframableProperty,
  label: string,
  value: number,
  onChange: (next: number) => void,
  options?: KeyframedScrubOptions
) => ReactNode;

const MIN_DURATION = 0.05;

const BLEND_MODE_LABELS: Record<BlendMode, string> = {
  normal: "Normal",
  alpha_over: "Alpha Over",
  add: "Add",
  multiply: "Multiply",
  screen: "Screen",
  overlay: "Overlay",
  darken: "Darken",
  lighten: "Lighten",
  soft_light: "Soft Light",
  hard_light: "Hard Light",
  difference: "Difference",
  exclusion: "Exclusion",
  color_dodge: "Color Dodge",
  color_burn: "Color Burn",
};

const FILTER_LABELS: Record<StripFilter, string> = {
  nearest: "Nearest",
  bilinear: "Bilinear",
  bicubic: "Bicubic",
};

const WIPE_TRANSITION_LABELS: Record<WipeTransition, string> = {
  single: "Single",
  double: "Double",
  iris: "Iris",
  clock: "Clock",
};

const TEXT_ALIGN_LABELS: Record<TextAlign, { short: string; label: string }> = {
  left: { short: "L", label: "Align left" },
  center: { short: "C", label: "Align center" },
  right: { short: "R", label: "Align right" },
};

const TEXT_VALIGN_LABELS: Record<TextValign, { short: string; label: string }> = {
  top: { short: "T", label: "Vertical align top" },
  middle: { short: "M", label: "Vertical align middle" },
  bottom: { short: "B", label: "Vertical align bottom" },
};

const MODIFIER_LABELS: Record<StripModifierType, string> = {
  brightness_contrast: "Bright/Contrast",
  blur: "Blur",
  color_balance: "Color Balance",
  curves: "Curves",
  hue_correct: "Hue Correct",
  white_balance: "White Balance",
  tone_map: "Tone Map",
  sound_eq: "Sound Equalizer",
};

function formatSeconds(value: number): string {
  const safe = Number.isFinite(value) ? value : 0;
  const normalized = Object.is(safe, -0) || Math.abs(safe) < 1e-12 ? 0 : safe;
  return `${normalized.toFixed(2)}s`;
}

// --- Time Section ---

export interface TimeSectionProps {
  clip: Clip;
  manifest: ProjectManifest;
  currentTime: number;
  locked: boolean;
  open: boolean;
  onToggle: () => void;
  sectionRef?: Ref<HTMLElement>;
  onMoveClip: (clipId: string, newStart: number) => void;
  onUpdateClip: (clipId: string, patch: Partial<Clip>) => void;
  onMoveClipToChannel: (clipId: string, channel: number) => void;
}

export function TimeSection({
  clip,
  manifest,
  currentTime,
  locked,
  open,
  onToggle,
  sectionRef,
  onMoveClip,
  onUpdateClip,
  onMoveClipToChannel,
}: TimeSectionProps) {
  const tracks = orderedChannels(manifest);
  const currentTrack = tracks.find((track) => track.id === clip.trackId);
  const currentChannel = currentTrack
    ? channelOfTrack(currentTrack, manifest.tracks)
    : 1;

  const channelOptions = tracks.map((track) => {
    const channel = channelOfTrack(track, manifest.tracks);
    return {
      value: String(channel),
      label: `Channel ${channel} — ${track.name}`,
      disabled: track.locked && track.id !== clip.trackId,
    };
  });

  const maxDuration =
    typeof clip.sourceDuration === "number" &&
    Number.isFinite(clip.sourceDuration)
      ? Math.max(MIN_DURATION, clip.sourceDuration - clip.sourceIn)
      : undefined;

  const rightHandle = clip.timelineStart + clip.duration;
  const contentEnd = clip.sourceIn + clip.duration;
  const playheadOffset = currentTime - clip.timelineStart;

  return (
    <Section
      title="Time"
      open={open}
      onToggle={onToggle}
      sectionRef={sectionRef}
    >
      <SelectRow
        id={domId("time-channel", clip.id)}
        label="Channel"
        value={String(currentChannel)}
        options={channelOptions}
        disabled={locked || channelOptions.length === 0}
        onChange={(value) => {
          const parsed = Number(value);
          if (Number.isFinite(parsed) && parsed >= 1) {
            onMoveClipToChannel(clip.id, parsed);
          }
        }}
      />

      <ScrubNumberInput
        label="Left Handle"
        labelWidthClass="w-[82px]"
        value={clip.timelineStart}
        onChange={(next) => onMoveClip(clip.id, Math.max(0, next))}
        min={0}
        step={0.05}
        precision={2}
        suffix="s"
        disabled={locked}
      />

      <ScrubNumberInput
        label="Duration"
        labelWidthClass="w-[82px]"
        value={clip.duration}
        onChange={(next) =>
          onUpdateClip(clip.id, {
            duration: clamp(
              next,
              MIN_DURATION,
              maxDuration ?? Number.POSITIVE_INFINITY
            ),
          })
        }
        min={MIN_DURATION}
        max={maxDuration}
        step={0.05}
        precision={2}
        suffix="s"
        disabled={locked}
      />

      <ReadOnlyRow
        label="Right Handle"
        value={formatSeconds(rightHandle)}
        testId="time-right-handle"
      />

      <ScrubNumberInput
        label="Content Start"
        labelWidthClass="w-[82px]"
        value={clip.sourceIn}
        onChange={(next) => onUpdateClip(clip.id, { sourceIn: Math.max(0, next) })}
        min={0}
        step={0.05}
        precision={2}
        suffix="s"
        disabled={locked}
      />

      <ReadOnlyRow
        label="Content Dur."
        value={
          typeof clip.sourceDuration === "number" &&
          Number.isFinite(clip.sourceDuration)
            ? formatSeconds(clip.sourceDuration)
            : "—"
        }
        testId="time-content-duration"
      />

      <ReadOnlyRow
        label="Content End"
        value={formatSeconds(contentEnd)}
        testId="time-content-end"
      />

      <ReadOnlyRow
        label="Playhead Offset"
        value={`${playheadOffset > 1e-12 ? "+" : ""}${formatSeconds(playheadOffset)}`}
        testId="time-playhead-offset"
      />
    </Section>
  );
}

// --- Transform Section ---

export interface TransformSectionProps {
  clip: Clip;
  locked: boolean;
  open: boolean;
  onToggle: () => void;
  sectionRef?: Ref<HTMLElement>;
  renderScrubWithKeyframes: RenderKeyframedScrub;
  onUpdateTransform: (key: keyof ClipTransform, value: number) => void;
  onUpdateClip: (clipId: string, patch: Partial<Clip>) => void;
}

export function TransformSection({
  clip,
  locked,
  open,
  onToggle,
  sectionRef,
  renderScrubWithKeyframes,
  onUpdateTransform,
  onUpdateClip,
}: TransformSectionProps) {
  const filterOptions = STRIP_FILTERS.map((filter) => ({
    value: filter,
    label: FILTER_LABELS[filter],
  }));

  const crop: StripCrop = {
    left: clip.crop?.left ?? 0,
    right: clip.crop?.right ?? 0,
    top: clip.crop?.top ?? 0,
    bottom: clip.crop?.bottom ?? 0,
  };

  const updateCrop = (edge: keyof StripCrop, next: number) => {
    onUpdateClip(clip.id, {
      crop: {
        ...crop,
        [edge]: clamp(next, 0, 1),
      },
    });
  };

  return (
    <Section
      title="Transform"
      open={open}
      onToggle={onToggle}
      sectionRef={sectionRef}
    >
      <SelectRow
        id={domId("transform-filter", clip.id)}
        label="Filter"
        labelWidthClass="w-[64px]"
        value={clip.filter ?? "bilinear"}
        options={filterOptions}
        disabled={locked}
        onChange={(value) =>
          onUpdateClip(clip.id, { filter: value as StripFilter })
        }
      />

      <div className="space-y-0.5" data-testid="transform-position-group">
        <span className="block pb-0.5 text-[10px] font-semibold uppercase tracking-wide text-[var(--text-muted)]">
          Position
        </span>
        {renderScrubWithKeyframes(
          "x",
          "X",
          clip.transform.x,
          (next) => onUpdateTransform("x", next),
          {
            step: 1,
            precision: 0,
            suffix: "px",
            id: "property-field-x",
            disabled: locked,
          }
        )}

        {renderScrubWithKeyframes(
          "y",
          "Y",
          clip.transform.y,
          (next) => onUpdateTransform("y", next),
          { step: 1, precision: 0, suffix: "px", disabled: locked }
        )}
      </div>

      {renderScrubWithKeyframes(
        "scale",
        "Scale",
        clip.transform.scale,
        (next) => onUpdateTransform("scale", next),
        {
          min: 0.01,
          step: 0.01,
          precision: 2,
          id: "property-field-scale",
          disabled: locked,
        }
      )}

      {renderScrubWithKeyframes(
        "rotation",
        "Rotation",
        clip.transform.rotation,
        (next) => onUpdateTransform("rotation", next),
        {
          step: 1,
          precision: 0,
          suffix: "°",
          id: "property-field-rotation",
          disabled: locked,
        }
      )}

      <div className="flex min-w-0 items-center gap-2">
        <span
          className={[
            "w-[64px] shrink-0 text-right text-[11px] font-medium text-[var(--text-secondary)]",
            locked ? "opacity-50" : "",
          ].join(" ")}
        >
          Mirror
        </span>
        <div
          role="group"
          aria-label="Mirror"
          className="grid min-w-0 flex-1 grid-cols-2 gap-1"
        >
          <button
            type="button"
            aria-label="Mirror X"
            aria-pressed={Boolean(clip.flipX)}
            disabled={locked}
            onClick={() => onUpdateClip(clip.id, { flipX: !clip.flipX })}
            className={[
              "h-[22px] rounded-[4px] border text-[11px] font-medium transition-colors disabled:cursor-not-allowed disabled:opacity-50",
              clip.flipX
                ? "border-[var(--accent-blue)] bg-[var(--accent-blue)] text-[var(--text-primary)]"
                : "border-[var(--border-subtle)] bg-[var(--bg-elevated)] text-[var(--text-secondary)] hover:text-[var(--text-primary)]",
            ].join(" ")}
          >
            Flip X
          </button>
          <button
            type="button"
            aria-label="Mirror Y"
            aria-pressed={Boolean(clip.flipY)}
            disabled={locked}
            onClick={() => onUpdateClip(clip.id, { flipY: !clip.flipY })}
            className={[
              "h-[22px] rounded-[4px] border text-[11px] font-medium transition-colors disabled:cursor-not-allowed disabled:opacity-50",
              clip.flipY
                ? "border-[var(--accent-blue)] bg-[var(--accent-blue)] text-[var(--text-primary)]"
                : "border-[var(--border-subtle)] bg-[var(--bg-elevated)] text-[var(--text-secondary)] hover:text-[var(--text-primary)]",
            ].join(" ")}
          >
            Flip Y
          </button>
        </div>
      </div>

      <div
        className="space-y-0.5 border-t border-[var(--border-subtle)] pt-1.5"
        data-testid="transform-crop-group"
      >
        <span className="block pb-0.5 text-[10px] font-semibold uppercase tracking-wide text-[var(--text-muted)]">
          Crop
        </span>
        <ScrubNumberInput
          label="Crop Left"
          labelWidthClass="w-[74px]"
          value={crop.left}
          onChange={(next) => updateCrop("left", next)}
          min={0}
          max={1}
          step={0.01}
          precision={2}
          disabled={locked}
        />
        <ScrubNumberInput
          label="Crop Right"
          labelWidthClass="w-[74px]"
          value={crop.right}
          onChange={(next) => updateCrop("right", next)}
          min={0}
          max={1}
          step={0.01}
          precision={2}
          disabled={locked}
        />
        <ScrubNumberInput
          label="Crop Top"
          labelWidthClass="w-[74px]"
          value={crop.top}
          onChange={(next) => updateCrop("top", next)}
          min={0}
          max={1}
          step={0.01}
          precision={2}
          disabled={locked}
        />
        <ScrubNumberInput
          label="Crop Bottom"
          labelWidthClass="w-[74px]"
          value={crop.bottom}
          onChange={(next) => updateCrop("bottom", next)}
          min={0}
          max={1}
          step={0.01}
          precision={2}
          disabled={locked}
        />
      </div>
    </Section>
  );
}

// --- Compositing Section ---

export interface CompositingSectionProps {
  clip: Clip;
  locked: boolean;
  open: boolean;
  onToggle: () => void;
  sectionRef?: Ref<HTMLElement>;
  renderScrubWithKeyframes: RenderKeyframedScrub;
  onSetClipBlend: (
    clipId: string,
    patch: { blendMode?: BlendMode; opacity?: number }
  ) => void;
}

export function CompositingSection({
  clip,
  locked,
  open,
  onToggle,
  sectionRef,
  renderScrubWithKeyframes,
  onSetClipBlend,
}: CompositingSectionProps) {
  const blendOptions = BLEND_MODES.map((mode) => ({
    value: mode,
    label: BLEND_MODE_LABELS[mode],
  }));

  return (
    <Section
      title="Compositing"
      open={open}
      onToggle={onToggle}
      sectionRef={sectionRef}
    >
      <SelectRow
        id={domId("compositing-blend", clip.id)}
        label="Blend"
        labelWidthClass="w-[64px]"
        value={clip.blendMode ?? "normal"}
        options={blendOptions}
        disabled={locked}
        onChange={(value) =>
          onSetClipBlend(clip.id, { blendMode: value as BlendMode })
        }
      />

      {renderScrubWithKeyframes(
        "opacity",
        "Opacity",
        clip.transform.opacity,
        (next) => onSetClipBlend(clip.id, { opacity: next }),
        { min: 0, max: 1, step: 0.01, precision: 2, disabled: locked }
      )}
    </Section>
  );
}

// --- Effect Strip Section ---

export interface EffectStripSectionProps {
  clip: Clip;
  manifest: ProjectManifest;
  locked: boolean;
  open: boolean;
  onToggle: () => void;
  sectionRef?: Ref<HTMLElement>;
  onUpdateClipEffect: (clipId: string, patch: Partial<StripEffect>) => void;
}

export function EffectStripSection({
  clip,
  manifest,
  locked,
  open,
  onToggle,
  sectionRef,
  onUpdateClipEffect,
}: EffectStripSectionProps) {
  const effect = clip.effect;
  if (!effect) return null;

  const sortedTracks = orderedChannels(manifest);
  const channelClips: ChannelClips[] = sortedTracks.map((track) => ({
    track,
    channel: channelOfTrack(track, manifest.tracks),
    clips: manifest.clips.filter((candidate) => candidate.trackId === track.id),
  }));
  const resolved = resolveEffectInputs(clip, channelClips);

  const wipeOptions = WIPE_TRANSITIONS.map((transition) => ({
    value: transition,
    label: WIPE_TRANSITION_LABELS[transition],
  }));

  const typeLabel = EFFECT_STRIP_LABELS[effect.type] ?? effect.type;

  return (
    <Section
      title="Effect Strip"
      hint={typeLabel}
      open={open}
      onToggle={onToggle}
      sectionRef={sectionRef}
    >
      <ReadOnlyRow label="Type" value={typeLabel} testId="effect-type-label" />

      {effect.type === "crossfade" || effect.type === "gamma_cross" ? (
        <ScrubNumberInput
          label="Power"
          labelWidthClass="w-[82px]"
          value={effect.power ?? 1}
          onChange={(next) => onUpdateClipEffect(clip.id, { power: next })}
          min={0.1}
          max={5}
          step={0.05}
          precision={2}
          disabled={locked}
        />
      ) : null}

      {effect.type === "wipe" ? (
        <>
          <SelectRow
            id={domId("effect-wipe-transition", clip.id)}
            label="Transition"
            value={effect.transition ?? "single"}
            options={wipeOptions}
            disabled={locked}
            onChange={(value) =>
              onUpdateClipEffect(clip.id, {
                transition: value as WipeTransition,
              })
            }
          />
          <ScrubNumberInput
            label="Angle"
            labelWidthClass="w-[82px]"
            value={effect.angle ?? 0}
            onChange={(next) => onUpdateClipEffect(clip.id, { angle: next })}
            min={0}
            max={360}
            step={1}
            precision={0}
            suffix="°"
            disabled={locked}
          />
        </>
      ) : null}

      {effect.type === "glow" ? (
        <>
          <ScrubNumberInput
            label="Power"
            labelWidthClass="w-[82px]"
            value={effect.power ?? 1.5}
            onChange={(next) => onUpdateClipEffect(clip.id, { power: next })}
            min={0.1}
            max={10}
            step={0.1}
            precision={2}
            disabled={locked}
          />
          <ScrubNumberInput
            label="Blur Radius"
            labelWidthClass="w-[82px]"
            value={effect.blur ?? 8}
            onChange={(next) => onUpdateClipEffect(clip.id, { blur: next })}
            min={0}
            max={100}
            step={0.5}
            precision={1}
            suffix="px"
            disabled={locked}
          />
        </>
      ) : null}

      {effect.type === "gaussian_blur" ? (
        <ScrubNumberInput
          label="Blur Radius"
          labelWidthClass="w-[82px]"
          value={effect.blur ?? 8}
          onChange={(next) => onUpdateClipEffect(clip.id, { blur: next })}
          min={0}
          max={100}
          step={0.5}
          precision={1}
          suffix="px"
          disabled={locked}
        />
      ) : null}

      {effect.type === "speed" ? (
        <ScrubNumberInput
          label="Speed"
          labelWidthClass="w-[82px]"
          value={effect.speed ?? 2}
          onChange={(next) => onUpdateClipEffect(clip.id, { speed: next })}
          min={0.1}
          max={10}
          step={0.1}
          precision={2}
          suffix="×"
          disabled={locked}
        />
      ) : null}

      {effect.type === "color_mix" ? (
        <ScrubNumberInput
          label="Factor"
          labelWidthClass="w-[82px]"
          value={effect.power ?? 0.5}
          onChange={(next) => onUpdateClipEffect(clip.id, { power: next })}
          min={0}
          max={1}
          step={0.01}
          precision={2}
          disabled={locked}
        />
      ) : null}

      <div className="space-y-1.5 border-t border-[var(--border-subtle)] pt-2">
        <span className="block text-[10px] font-semibold uppercase tracking-wide text-[var(--text-muted)]">
          Inputs
        </span>
        <div className="flex flex-wrap items-center gap-1.5">
          <span
            data-testid="effect-input-1"
            className="inline-flex max-w-full items-center gap-1 rounded-[4px] border border-[var(--border-subtle)] bg-[var(--bg-panel)] px-2 py-0.5 text-[11px] text-[var(--text-primary)]"
          >
            <span className="text-[10px] text-[var(--text-muted)]">In 1:</span>
            <span className="truncate font-medium">
              {resolved.input1?.name ?? "None"}
            </span>
          </span>
          {resolved.required === 2 ? (
            <span
              data-testid="effect-input-2"
              className="inline-flex max-w-full items-center gap-1 rounded-[4px] border border-[var(--border-subtle)] bg-[var(--bg-panel)] px-2 py-0.5 text-[11px] text-[var(--text-primary)]"
            >
              <span className="text-[10px] text-[var(--text-muted)]">
                In 2:
              </span>
              <span className="truncate font-medium">
                {resolved.input2?.name ?? "None"}
              </span>
            </span>
          ) : null}
        </div>
        {!resolved.satisfied && resolved.diagnostics.length > 0 ? (
          <p className="text-[10px] text-[var(--accent-amber)]">
            {resolved.diagnostics[0].message}
          </p>
        ) : null}
      </div>
    </Section>
  );
}

// --- Text Strip Section ---

export interface TextStripSectionProps {
  clip: Clip;
  manifest: ProjectManifest;
  locked: boolean;
  open: boolean;
  onToggle: () => void;
  sectionRef?: Ref<HTMLElement>;
  onUpdateClipText: (clipId: string, patch: Partial<TextStripData>) => void;
}

export function TextStripSection({
  clip,
  manifest,
  locked,
  open,
  onToggle,
  sectionRef,
  onUpdateClipText,
}: TextStripSectionProps) {
  const defaultSize = Math.round(
    (Number.isFinite(manifest.height) && manifest.height > 0
      ? manifest.height
      : 1080) * DEFAULT_TEXT_SIZE_RATIO
  );
  const textData: TextStripData = clip.text ?? {
    text: "",
    size: defaultSize,
    color: DEFAULT_TEXT_STRIP_COLOR,
    align: "left",
  };
  const valign: TextValign = textData.valign ?? "top";
  const outline = textData.outline ?? { width: 0, color: "#000000" };
  const shadow = textData.shadow ?? {
    dx: 0,
    dy: 0,
    blur: 0,
    color: "#000000",
  };
  const maxWrapWidth =
    Number.isFinite(manifest.width) && manifest.width > 0
      ? manifest.width
      : 3840;

  return (
    <Section
      title="Text"
      open={open}
      onToggle={onToggle}
      sectionRef={sectionRef}
    >
      <div className="space-y-1">
        <label
          htmlFor={domId("text-content", clip.id)}
          className="block text-[11px] font-medium text-[var(--text-secondary)]"
        >
          Content
        </label>
        <textarea
          id={domId("text-content", clip.id)}
          aria-label="Text content"
          rows={3}
          value={textData.text}
          disabled={locked}
          onChange={(event) =>
            onUpdateClipText(clip.id, { text: event.target.value })
          }
          className="w-full resize-y rounded-[4px] border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-2 py-1.5 text-xs text-[var(--text-primary)] outline-none transition-colors focus:border-[var(--accent-blue)] disabled:cursor-not-allowed disabled:opacity-50"
        />
      </div>

      <ScrubNumberInput
        label="Size"
        labelWidthClass="w-[82px]"
        value={textData.size}
        onChange={(next) => onUpdateClipText(clip.id, { size: next })}
        min={6}
        max={400}
        step={1}
        precision={0}
        suffix="px"
        disabled={locked}
      />

      <ColorRow
        id={domId("text-color", clip.id)}
        label="Text Color"
        value={textData.color}
        disabled={locked}
        onChange={(hex) => onUpdateClipText(clip.id, { color: hex })}
      />

      <div className="flex min-w-0 items-center gap-2">
        <span
          className={[
            "w-[82px] shrink-0 text-right text-[11px] font-medium text-[var(--text-secondary)]",
            locked ? "opacity-50" : "",
          ].join(" ")}
        >
          Align
        </span>
        <div
          role="group"
          aria-label="Text align"
          className="grid min-w-0 flex-1 grid-cols-3 gap-1"
        >
          {TEXT_ALIGNS.map((align) => {
            const active = textData.align === align;
            const meta = TEXT_ALIGN_LABELS[align];
            return (
              <button
                key={align}
                type="button"
                aria-label={meta.label}
                aria-pressed={active}
                disabled={locked}
                onClick={() => onUpdateClipText(clip.id, { align })}
                className={[
                  "h-[22px] rounded-[4px] border text-[11px] font-medium transition-colors disabled:cursor-not-allowed disabled:opacity-50",
                  active
                    ? "border-[var(--accent-blue)] bg-[var(--accent-blue)] text-[var(--text-primary)]"
                    : "border-[var(--border-subtle)] bg-[var(--bg-elevated)] text-[var(--text-secondary)] hover:text-[var(--text-primary)]",
                ].join(" ")}
              >
                {meta.short}
              </button>
            );
          })}
        </div>
      </div>

      <div className="flex min-w-0 items-center gap-2">
        <span
          className={[
            "w-[82px] shrink-0 text-right text-[11px] font-medium text-[var(--text-secondary)]",
            locked ? "opacity-50" : "",
          ].join(" ")}
        >
          V-Align
        </span>
        <div
          role="group"
          aria-label="Vertical align"
          className="grid min-w-0 flex-1 grid-cols-3 gap-1"
        >
          {TEXT_VALIGNS.map((nextValign) => {
            const active = valign === nextValign;
            const meta = TEXT_VALIGN_LABELS[nextValign];
            return (
              <button
                key={nextValign}
                type="button"
                aria-label={meta.label}
                aria-pressed={active}
                disabled={locked}
                onClick={() => onUpdateClipText(clip.id, { valign: nextValign })}
                className={[
                  "h-[22px] rounded-[4px] border text-[11px] font-medium transition-colors disabled:cursor-not-allowed disabled:opacity-50",
                  active
                    ? "border-[var(--accent-blue)] bg-[var(--accent-blue)] text-[var(--text-primary)]"
                    : "border-[var(--border-subtle)] bg-[var(--bg-elevated)] text-[var(--text-secondary)] hover:text-[var(--text-primary)]",
                ].join(" ")}
              >
                {meta.short}
              </button>
            );
          })}
        </div>
      </div>

      <ScrubNumberInput
        label="Wrap Width"
        labelWidthClass="w-[82px]"
        value={textData.wrapWidth ?? 0}
        onChange={(next) => onUpdateClipText(clip.id, { wrapWidth: next })}
        min={0}
        max={maxWrapWidth}
        step={10}
        precision={0}
        suffix="px"
        disabled={locked}
      />

      <div className="space-y-1.5 border-t border-[var(--border-subtle)] pt-2">
        <span className="block text-[10px] font-semibold uppercase tracking-wide text-[var(--text-muted)]">
          Outline
        </span>
        <ScrubNumberInput
          label="Outline Width"
          labelWidthClass="w-[82px]"
          value={outline.width}
          onChange={(next) =>
            onUpdateClipText(clip.id, {
              outline: { width: next, color: outline.color },
            })
          }
          min={0}
          max={40}
          step={0.5}
          precision={1}
          suffix="px"
          disabled={locked}
        />
        <ColorRow
          id={domId("text-outline-color", clip.id)}
          label="Outline Color"
          value={outline.color}
          disabled={locked}
          onChange={(hex) =>
            onUpdateClipText(clip.id, {
              outline: { width: outline.width, color: hex },
            })
          }
        />
      </div>

      <div className="space-y-1.5 border-t border-[var(--border-subtle)] pt-2">
        <span className="block text-[10px] font-semibold uppercase tracking-wide text-[var(--text-muted)]">
          Shadow
        </span>
        <ScrubNumberInput
          label="Shadow X"
          labelWidthClass="w-[82px]"
          value={shadow.dx}
          onChange={(next) =>
            onUpdateClipText(clip.id, {
              shadow: { ...shadow, dx: next },
            })
          }
          min={-200}
          max={200}
          step={1}
          precision={0}
          suffix="px"
          disabled={locked}
        />
        <ScrubNumberInput
          label="Shadow Y"
          labelWidthClass="w-[82px]"
          value={shadow.dy}
          onChange={(next) =>
            onUpdateClipText(clip.id, {
              shadow: { ...shadow, dy: next },
            })
          }
          min={-200}
          max={200}
          step={1}
          precision={0}
          suffix="px"
          disabled={locked}
        />
        <ScrubNumberInput
          label="Shadow Blur"
          labelWidthClass="w-[82px]"
          value={shadow.blur}
          onChange={(next) =>
            onUpdateClipText(clip.id, {
              shadow: { ...shadow, blur: next },
            })
          }
          min={0}
          max={100}
          step={0.5}
          precision={1}
          suffix="px"
          disabled={locked}
        />
        <ColorRow
          id={domId("text-shadow-color", clip.id)}
          label="Shadow Color"
          value={shadow.color}
          disabled={locked}
          onChange={(hex) =>
            onUpdateClipText(clip.id, {
              shadow: { ...shadow, color: hex },
            })
          }
        />
      </div>
    </Section>
  );
}

// --- Color Section ---

export interface ColorSectionProps {
  clip: Clip;
  stripType: StripType;
  locked: boolean;
  open: boolean;
  onToggle: () => void;
  sectionRef?: Ref<HTMLElement>;
  onUpdateClip: (clipId: string, patch: Partial<Clip>) => void;
}

export function ColorSection({
  clip,
  stripType,
  locked,
  open,
  onToggle,
  sectionRef,
  onUpdateClip,
}: ColorSectionProps) {
  const saturation =
    typeof clip.saturation === "number" && Number.isFinite(clip.saturation)
      ? clip.saturation
      : 1;
  const multiply =
    typeof clip.multiply === "number" && Number.isFinite(clip.multiply)
      ? clip.multiply
      : 1;

  return (
    <Section
      title="Color"
      open={open}
      onToggle={onToggle}
      sectionRef={sectionRef}
    >
      {stripType === "color" ? (
        <ColorRow
          id={domId("strip-fill-color", clip.id)}
          label="Fill Color"
          labelWidthClass="w-[74px]"
          value={clip.color ?? DEFAULT_COLOR_STRIP_COLOR}
          disabled={locked}
          onChange={(hex) => onUpdateClip(clip.id, { color: hex })}
        />
      ) : null}

      <ScrubNumberInput
        label="Saturation"
        labelWidthClass="w-[74px]"
        value={saturation}
        onChange={(next) =>
          onUpdateClip(clip.id, { saturation: Math.max(0, next) })
        }
        min={0}
        max={3}
        step={0.05}
        precision={2}
        disabled={locked}
      />

      <ScrubNumberInput
        label="Multiply"
        labelWidthClass="w-[74px]"
        value={multiply}
        onChange={(next) =>
          onUpdateClip(clip.id, { multiply: Math.max(0, next) })
        }
        min={0}
        max={4}
        step={0.05}
        precision={2}
        disabled={locked}
      />
    </Section>
  );
}

// --- Video / Source Section ---

export interface VideoSourceSectionProps {
  clip: Clip;
  open: boolean;
  onToggle: () => void;
  sectionRef?: Ref<HTMLElement>;
}

export function VideoSourceSection({
  clip,
  open,
  onToggle,
  sectionRef,
}: VideoSourceSectionProps) {
  const sourcePath = clip.sourcePath?.trim() || "—";
  return (
    <Section
      title="Video"
      open={open}
      onToggle={onToggle}
      sectionRef={sectionRef}
    >
      <div className="space-y-1">
        <span className="block text-[11px] font-medium text-[var(--text-muted)]">
          Source Path
        </span>
        <div
          data-testid="video-source-path"
          title={sourcePath}
          className="truncate rounded-[4px] border border-[var(--border-subtle)] bg-[var(--bg-panel)] px-2 py-1 font-mono text-[11px] text-[var(--text-secondary)]"
        >
          {sourcePath}
        </div>
      </div>
    </Section>
  );
}

// --- Modifiers Section ---

export interface ModifiersSectionProps {
  clip: Clip;
  locked: boolean;
  open: boolean;
  onToggle: () => void;
  sectionRef?: Ref<HTMLElement>;
  onAddModifier: (clipId: string, type: StripModifierType) => void;
  onUpdateModifier: (
    clipId: string,
    modifierId: string,
    patch: Partial<StripModifier>
  ) => void;
  onRemoveModifier: (clipId: string, modifierId: string) => void;
}

export function ModifiersSection({
  clip,
  locked,
  open,
  onToggle,
  sectionRef,
  onAddModifier,
  onUpdateModifier,
  onRemoveModifier,
}: ModifiersSectionProps) {
  const modifiers = clip.modifiers ?? [];

  const addMenuItems: MenuDropdownItem[] = [
    {
      kind: "action",
      label: "Bright/Contrast",
      disabled: locked,
      onSelect: () => onAddModifier(clip.id, "brightness_contrast"),
    },
    {
      kind: "action",
      label: "Blur",
      disabled: locked,
      onSelect: () => onAddModifier(clip.id, "blur"),
    },
  ];

  return (
    <Section
      title="Modifiers"
      hint={modifiers.length > 0 ? String(modifiers.length) : undefined}
      open={open}
      onToggle={onToggle}
      sectionRef={sectionRef}
    >
      <div className="flex items-center justify-between gap-2">
        <MenuDropdown
          label="Add Modifier"
          items={addMenuItems}
          className="rounded-[4px] border border-[var(--border-subtle)] bg-[var(--bg-elevated)]"
        />
      </div>

      {modifiers.length === 0 ? (
        <p className="text-[11px] text-[var(--text-muted)]">
          No modifiers applied.
        </p>
      ) : (
        <div className="space-y-2">
          {modifiers.map((modifier) => {
            const label = MODIFIER_LABELS[modifier.type] ?? modifier.type;
            const controlsDisabled = locked || !modifier.enabled;
            return (
              <div
                key={modifier.id}
                data-testid={`modifier-item-${modifier.id}`}
                className="space-y-1.5 rounded-[4px] border border-[var(--border-subtle)] bg-[var(--bg-panel)] p-2"
              >
                <div className="flex items-center justify-between gap-2">
                  <label className="flex min-w-0 flex-1 cursor-pointer items-center gap-1.5 text-[11px] font-semibold text-[var(--text-primary)]">
                    <input
                      type="checkbox"
                      aria-label={`Enable ${label}`}
                      checked={modifier.enabled}
                      disabled={locked}
                      onChange={(event) =>
                        onUpdateModifier(clip.id, modifier.id, {
                          enabled: event.target.checked,
                        })
                      }
                      className="h-3.5 w-3.5 shrink-0 cursor-pointer accent-[var(--accent-blue)] disabled:cursor-not-allowed"
                    />
                    <span className="truncate">{label}</span>
                  </label>
                  <button
                    type="button"
                    aria-label={`Remove ${label} modifier`}
                    title="Remove modifier"
                    disabled={locked}
                    onClick={() => onRemoveModifier(clip.id, modifier.id)}
                    className="flex h-5 w-5 shrink-0 items-center justify-center rounded-[3px] text-[var(--text-muted)] transition-colors hover:bg-[var(--bg-elevated)] hover:text-[var(--accent-danger)] disabled:cursor-not-allowed disabled:opacity-40"
                  >
                    <Trash2 size={11} aria-hidden="true" />
                  </button>
                </div>

                {modifier.type === "brightness_contrast" ? (
                  <>
                    <ScrubNumberInput
                      label="Brightness"
                      labelWidthClass="w-[74px]"
                      value={modifier.brightness ?? 0}
                      onChange={(next) =>
                        onUpdateModifier(clip.id, modifier.id, {
                          brightness: next,
                        })
                      }
                      min={-1}
                      max={1}
                      step={0.05}
                      precision={2}
                      disabled={controlsDisabled}
                    />
                    <ScrubNumberInput
                      label="Contrast"
                      labelWidthClass="w-[74px]"
                      value={modifier.contrast ?? 0}
                      onChange={(next) =>
                        onUpdateModifier(clip.id, modifier.id, {
                          contrast: next,
                        })
                      }
                      min={-100}
                      max={100}
                      step={1}
                      precision={0}
                      disabled={controlsDisabled}
                    />
                  </>
                ) : (
                  <ScrubNumberInput
                    label="Radius"
                    labelWidthClass="w-[74px]"
                    value={modifier.blur ?? 5}
                    onChange={(next) =>
                      onUpdateModifier(clip.id, modifier.id, { blur: next })
                    }
                    min={0}
                    max={100}
                    step={0.5}
                    precision={1}
                    suffix="px"
                    disabled={controlsDisabled}
                  />
                )}
              </div>
            );
          })}
        </div>
      )}
    </Section>
  );
}
