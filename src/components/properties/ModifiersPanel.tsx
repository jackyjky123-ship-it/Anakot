import { useState } from "react";
import type { Ref } from "react";
import {
  ArrowDown,
  ArrowUp,
  Copy,
  Eye,
  EyeOff,
  Pencil,
  X,
} from "lucide-react";
import {
  STRIP_MODIFIER_TYPES,
  type Clip,
  type ColorRgbTuple,
  type StripModifier,
  type StripModifierType,
} from "../../types/project";
import { MenuDropdown, type MenuDropdownItem } from "../layout/MenuDropdown";
import { ScrubNumberInput } from "./ScrubNumberInput";
import {
  clamp,
  ColorRow,
  domId,
  Section,
} from "./InspectorPrimitives";

export const MODIFIER_LABELS: Record<StripModifierType, string> = {
  brightness_contrast: "Bright/Contrast",
  blur: "Blur",
  color_balance: "Color Balance",
  curves: "Curves",
  hue_correct: "Hue Correct",
  white_balance: "White Balance",
  tone_map: "Tone Map",
  sound_eq: "Sound Equalizer",
};

type CurveChannel = "C" | "R" | "G" | "B";

const CURVE_CHANNELS: readonly CurveChannel[] = ["C", "R", "G", "B"];

const CURVE_CHANNEL_COLOR: Record<CurveChannel, string> = {
  C: "var(--text-primary)",
  R: "var(--accent-danger)",
  G: "var(--accent-success)",
  B: "var(--accent-blue)",
};

const EQ_BAND_LABELS = ["Low", "Mid", "High"] as const;

export interface ModifiersPanelProps {
  clip: Clip;
  locked: boolean;
  selectedCount?: number;
  /** Render wrapped inside a collapsible `Section` (for the Strip tab). */
  asSection?: boolean;
  open?: boolean;
  onToggle?: () => void;
  sectionRef?: Ref<HTMLElement>;
  onAddModifier: (clipId: string, type: StripModifierType) => void;
  onUpdateModifier: (
    clipId: string,
    modifierId: string,
    patch: Partial<StripModifier>
  ) => void;
  onRemoveModifier: (clipId: string, modifierId: string) => void;
  onReorderModifier?: (
    clipId: string,
    fromIndex: number,
    toIndex: number
  ) => void;
  onCopyToSelected?: () => void;
}

function safeTuple(tuple: ColorRgbTuple | undefined): ColorRgbTuple {
  if (Array.isArray(tuple) && tuple.length === 3) {
    return [
      Number.isFinite(tuple[0]) ? tuple[0] : 1,
      Number.isFinite(tuple[1]) ? tuple[1] : 1,
      Number.isFinite(tuple[2]) ? tuple[2] : 1,
    ];
  }
  return [1, 1, 1];
}

function rgbTupleToHex([r, g, b]: ColorRgbTuple): string {
  const toByte = (v: number) =>
    Math.round(clamp(v / 2, 0, 1) * 255)
      .toString(16)
      .padStart(2, "0");
  return `#${toByte(r)}${toByte(g)}${toByte(b)}`;
}

function ColorBalanceWheel({
  title,
  tuple,
  disabled,
  onChange,
}: {
  title: string;
  tuple: ColorRgbTuple;
  disabled: boolean;
  onChange: (next: ColorRgbTuple) => void;
}) {
  const preview = rgbTupleToHex(tuple);
  return (
    <div className="space-y-0.5 rounded-[4px] border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-1.5">
      <div className="flex items-center justify-between gap-1.5">
        <span className="text-[11px] font-semibold uppercase tracking-wide text-[var(--text-muted)]">
          {title}
        </span>
        <span
          aria-hidden="true"
          className="h-3 w-5 rounded-[3px] border border-[var(--border-strong)]"
          style={{ backgroundColor: preview }}
        />
      </div>
      <div className="grid grid-cols-3 gap-1">
        {(["R", "G", "B"] as const).map((channel, idx) => (
          <ScrubNumberInput
            key={channel}
            label={`${title} ${channel}`}
            labelWidthClass="w-[14px]"
            value={tuple[idx]}
            onChange={(next) => {
              const updated: ColorRgbTuple = [...tuple] as ColorRgbTuple;
              updated[idx] = clamp(next, 0, 2);
              onChange(updated);
            }}
            min={0}
            max={2}
            step={0.05}
            precision={2}
            disabled={disabled}
          />
        ))}
      </div>
    </div>
  );
}

function CurvesModifierControls({
  modifier,
  disabled,
  onUpdate,
}: {
  modifier: StripModifier;
  disabled: boolean;
  onUpdate: (patch: Partial<StripModifier>) => void;
}) {
  const [channel, setChannel] = useState<CurveChannel>("C");
  const lift = safeTuple(modifier.lift);
  const gamma = safeTuple(modifier.gamma);
  const gain = safeTuple(modifier.gain);

  const channelIdx = channel === "R" ? 0 : channel === "G" ? 1 : channel === "B" ? 2 : 0;

  const currentBlack =
    channel === "C" ? (lift[0] + lift[1] + lift[2]) / 3 : lift[channelIdx];
  const currentMid =
    channel === "C" ? (gamma[0] + gamma[1] + gamma[2]) / 3 : gamma[channelIdx];
  const currentWhite =
    channel === "C" ? (gain[0] + gain[1] + gain[2]) / 3 : gain[channelIdx];

  const updateCurvePoint = (
    which: "lift" | "gamma" | "gain",
    nextValue: number
  ) => {
    const safe = clamp(nextValue, 0, 2);
    const source = which === "lift" ? lift : which === "gamma" ? gamma : gain;
    const nextTuple: ColorRgbTuple =
      channel === "C"
        ? [safe, safe, safe]
        : ([
            channelIdx === 0 ? safe : source[0],
            channelIdx === 1 ? safe : source[1],
            channelIdx === 2 ? safe : source[2],
          ] as ColorRgbTuple);
    onUpdate({ [which]: nextTuple });
  };

  // Map [0..2] control values to SVG curve points in 100x48 viewport
  const y0 = clamp(44 - (currentBlack - 1) * 20, 4, 44);
  const yMid = clamp(24 - (currentMid - 1) * 20, 4, 44);
  const y1 = clamp(4 + (1 - currentWhite) * 20, 4, 44);

  return (
    <div className="space-y-1.5">
      <div
        role="group"
        aria-label="Curves channel"
        className="grid grid-cols-4 gap-1"
      >
        {CURVE_CHANNELS.map((ch) => {
          const active = channel === ch;
          return (
            <button
              key={ch}
              type="button"
              aria-label={`Curve channel ${ch}`}
              aria-pressed={active}
              disabled={disabled}
              onClick={() => setChannel(ch)}
              className={[
                "h-5 rounded-[3px] border text-[11px] font-semibold transition-colors disabled:cursor-not-allowed disabled:opacity-50",
                active
                  ? "border-[var(--accent-blue)] bg-[var(--accent-blue)] text-white"
                  : "border-[var(--border-subtle)] bg-[var(--bg-elevated)] text-[var(--text-secondary)] hover:text-[var(--text-primary)]",
              ].join(" ")}
            >
              {ch}
            </button>
          );
        })}
      </div>

      <svg
        viewBox="0 0 100 48"
        aria-hidden="true"
        className="h-12 w-full rounded-[4px] border border-[var(--border-subtle)] bg-[var(--bg-sunken)]"
      >
        <line
          x1="0"
          y1="44"
          x2="100"
          y2="4"
          stroke="var(--border-strong)"
          strokeDasharray="2 2"
          strokeWidth="0.8"
        />
        <path
          d={`M 0 ${y0} Q 50 ${yMid} 100 ${y1}`}
          fill="none"
          stroke={CURVE_CHANNEL_COLOR[channel]}
          strokeWidth="1.6"
        />
      </svg>

      <ScrubNumberInput
        label="Black"
        labelWidthClass="w-[74px]"
        value={currentBlack}
        onChange={(next) => updateCurvePoint("lift", next)}
        min={0}
        max={2}
        step={0.05}
        precision={2}
        disabled={disabled}
      />
      <ScrubNumberInput
        label="Midtones"
        labelWidthClass="w-[74px]"
        value={currentMid}
        onChange={(next) => updateCurvePoint("gamma", next)}
        min={0}
        max={2}
        step={0.05}
        precision={2}
        disabled={disabled}
      />
      <ScrubNumberInput
        label="White"
        labelWidthClass="w-[74px]"
        value={currentWhite}
        onChange={(next) => updateCurvePoint("gain", next)}
        min={0}
        max={2}
        step={0.05}
        precision={2}
        disabled={disabled}
      />
    </div>
  );
}

export function ModifiersPanel({
  clip,
  locked,
  selectedCount = 1,
  asSection = false,
  open = true,
  onToggle = () => {},
  sectionRef,
  onAddModifier,
  onUpdateModifier,
  onRemoveModifier,
  onReorderModifier,
  onCopyToSelected,
}: ModifiersPanelProps) {
  const modifiers = clip.modifiers ?? [];
  const [renamingId, setRenamingId] = useState<string | null>(null);
  const [renameDraft, setRenameDraft] = useState("");

  const startRename = (modifier: StripModifier, label: string) => {
    setRenamingId(modifier.id);
    setRenameDraft(modifier.name ?? label);
  };

  const commitRename = (modifier: StripModifier) => {
    const trimmed = renameDraft.trim();
    onUpdateModifier(clip.id, modifier.id, {
      name: trimmed.length > 0 ? trimmed : undefined,
    });
    setRenamingId(null);
  };

  const addMenuItems: MenuDropdownItem[] = STRIP_MODIFIER_TYPES.map((type) => ({
    kind: "action",
    label: MODIFIER_LABELS[type],
    disabled: locked,
    onSelect: () => onAddModifier(clip.id, type),
  }));

  const canCopy =
    !locked &&
    modifiers.length > 0 &&
    selectedCount > 1 &&
    Boolean(onCopyToSelected);

  const renderModifierControls = (
    modifier: StripModifier,
    controlsDisabled: boolean
  ) => {
    switch (modifier.type) {
      case "brightness_contrast":
        return (
          <>
            <ScrubNumberInput
              label="Brightness"
              labelWidthClass="w-[74px]"
              value={modifier.brightness ?? 0}
              onChange={(next) =>
                onUpdateModifier(clip.id, modifier.id, { brightness: next })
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
                onUpdateModifier(clip.id, modifier.id, { contrast: next })
              }
              min={-100}
              max={100}
              step={1}
              precision={0}
              disabled={controlsDisabled}
            />
          </>
        );

      case "blur":
        return (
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
        );

      case "color_balance":
        return (
          <div className="space-y-1.5">
            <ColorBalanceWheel
              title="Lift"
              tuple={safeTuple(modifier.lift)}
              disabled={controlsDisabled}
              onChange={(next) =>
                onUpdateModifier(clip.id, modifier.id, { lift: next })
              }
            />
            <ColorBalanceWheel
              title="Gamma"
              tuple={safeTuple(modifier.gamma)}
              disabled={controlsDisabled}
              onChange={(next) =>
                onUpdateModifier(clip.id, modifier.id, { gamma: next })
              }
            />
            <ColorBalanceWheel
              title="Gain"
              tuple={safeTuple(modifier.gain)}
              disabled={controlsDisabled}
              onChange={(next) =>
                onUpdateModifier(clip.id, modifier.id, { gain: next })
              }
            />
          </div>
        );

      case "curves":
        return (
          <CurvesModifierControls
            modifier={modifier}
            disabled={controlsDisabled}
            onUpdate={(patch) =>
              onUpdateModifier(clip.id, modifier.id, patch)
            }
          />
        );

      case "hue_correct":
        return (
          <>
            <ScrubNumberInput
              label="Hue"
              labelWidthClass="w-[74px]"
              value={modifier.hueShift ?? 0}
              onChange={(next) =>
                onUpdateModifier(clip.id, modifier.id, { hueShift: next })
              }
              min={-180}
              max={180}
              step={1}
              precision={0}
              suffix="°"
              disabled={controlsDisabled}
            />
            <ScrubNumberInput
              label="Saturation"
              labelWidthClass="w-[74px]"
              value={modifier.satShift ?? 0}
              onChange={(next) =>
                onUpdateModifier(clip.id, modifier.id, { satShift: next })
              }
              min={-1}
              max={2}
              step={0.05}
              precision={2}
              disabled={controlsDisabled}
            />
            <ScrubNumberInput
              label="Value"
              labelWidthClass="w-[74px]"
              value={modifier.valShift ?? 0}
              onChange={(next) =>
                onUpdateModifier(clip.id, modifier.id, { valShift: next })
              }
              min={-1}
              max={2}
              step={0.05}
              precision={2}
              disabled={controlsDisabled}
            />
          </>
        );

      case "white_balance":
        return (
          <ColorRow
            id={domId("mod-wb", clip.id, modifier.id)}
            label="White Color"
            labelWidthClass="w-[74px]"
            value={modifier.whiteColor ?? "#FFFFFF"}
            disabled={controlsDisabled}
            onChange={(hex) =>
              onUpdateModifier(clip.id, modifier.id, { whiteColor: hex })
            }
          />
        );

      case "tone_map":
        return (
          <ScrubNumberInput
            label="Key"
            labelWidthClass="w-[74px]"
            value={modifier.toneKey ?? 0.18}
            onChange={(next) =>
              onUpdateModifier(clip.id, modifier.id, { toneKey: next })
            }
            min={0.01}
            max={1}
            step={0.01}
            precision={2}
            disabled={controlsDisabled}
          />
        );

      case "sound_eq": {
        const bands = Array.isArray(modifier.eqBands)
          ? [...modifier.eqBands]
          : [0, 0, 0];
        while (bands.length < 3) bands.push(0);
        return (
          <div className="space-y-1">
            {EQ_BAND_LABELS.map((bandLabel, bandIdx) => (
              <ScrubNumberInput
                key={bandLabel}
                label={`${bandLabel} Band`}
                labelWidthClass="w-[74px]"
                value={bands[bandIdx] ?? 0}
                onChange={(next) => {
                  const nextBands = [...bands];
                  nextBands[bandIdx] = clamp(next, -12, 12);
                  onUpdateModifier(clip.id, modifier.id, {
                    eqBands: nextBands,
                  });
                }}
                min={-12}
                max={12}
                step={0.5}
                precision={1}
                suffix="dB"
                disabled={controlsDisabled}
              />
            ))}
          </div>
        );
      }
    }
  };

  const body = (
    <div className="space-y-2" data-testid="modifiers-panel">
      <div className="flex flex-wrap items-center justify-between gap-1.5">
        <MenuDropdown
          label="Add Modifier"
          items={addMenuItems}
          className="rounded-[4px] border border-[var(--border-subtle)] bg-[var(--bg-elevated)]"
        />

        {onCopyToSelected ? (
          <button
            type="button"
            disabled={!canCopy}
            title={
              selectedCount < 2
                ? "Select 2 or more strips to copy modifiers"
                : "Copy modifiers from active strip to all selected strips"
            }
            onClick={onCopyToSelected}
            className="inline-flex h-6 items-center gap-1 rounded-[4px] border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-2 text-[11px] font-medium text-[var(--text-secondary)] transition-colors hover:border-[var(--border-strong)] hover:text-[var(--text-primary)] disabled:cursor-not-allowed disabled:opacity-40"
          >
            <Copy size={12} aria-hidden="true" />
            <span>Copy to Selected Strips</span>
          </button>
        ) : null}
      </div>

      {modifiers.length === 0 ? (
        <p className="text-[11px] text-[var(--text-muted)]">
          No modifiers applied.
        </p>
      ) : (
        <div className="space-y-2">
          {modifiers.map((modifier, index) => {
            const label = MODIFIER_LABELS[modifier.type] ?? modifier.type;
            const controlsDisabled = locked || !modifier.enabled;
            return (
              <div
                key={modifier.id}
                data-testid={`modifier-item-${modifier.id}`}
                className="space-y-1.5 rounded-[4px] border border-[var(--border-subtle)] bg-[var(--bg-panel)] p-2"
              >
                <div className="flex items-center justify-between gap-1">
                  <div className="flex min-w-0 flex-1 items-center gap-1.5 text-[11px] font-semibold text-[var(--text-primary)]">
                    <label className="flex shrink-0 cursor-pointer items-center">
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
                        className="sr-only"
                      />
                      <span
                        aria-hidden="true"
                        className={
                          modifier.enabled
                            ? "text-[var(--accent-blue)]"
                            : "text-[var(--text-muted)]"
                        }
                      >
                        {modifier.enabled ? (
                          <Eye size={12} aria-hidden="true" />
                        ) : (
                          <EyeOff size={12} aria-hidden="true" />
                        )}
                      </span>
                    </label>
                    {renamingId === modifier.id ? (
                      <input
                        type="text"
                        autoFocus
                        aria-label={`Modifier name (${label})`}
                        value={renameDraft}
                        disabled={locked}
                        onChange={(event) => setRenameDraft(event.target.value)}
                        onBlur={() => {
                          if (renamingId === modifier.id) {
                            commitRename(modifier);
                          }
                        }}
                        onKeyDown={(event) => {
                          if (event.key === "Enter") {
                            event.preventDefault();
                            commitRename(modifier);
                          } else if (event.key === "Escape") {
                            event.preventDefault();
                            setRenamingId(null);
                          }
                        }}
                        className="h-5 min-w-0 flex-1 rounded-[3px] border border-[var(--accent-blue)] bg-[var(--bg-surface)] px-1 text-[11px] text-[var(--text-primary)] outline-none"
                      />
                    ) : (
                      <button
                        type="button"
                        disabled={locked}
                        aria-label={`Rename ${label}`}
                        title="Click to rename modifier"
                        onClick={() => startRename(modifier, label)}
                        className={[
                          "flex min-w-0 items-center gap-1 rounded-[3px] px-0.5 text-left text-[11px] font-semibold transition-colors hover:bg-[var(--bg-elevated)] disabled:cursor-not-allowed disabled:opacity-60",
                          modifier.enabled
                            ? "text-[var(--text-primary)]"
                            : "text-[var(--text-muted)] line-through",
                        ].join(" ")}
                      >
                        <span className="truncate">
                          {modifier.name || label}
                        </span>
                        <Pencil
                          size={12}
                          aria-hidden="true"
                          className="shrink-0 text-[var(--text-muted)]"
                        />
                      </button>
                    )}
                  </div>

                  <div className="flex shrink-0 items-center gap-0.5">
                    {onReorderModifier ? (
                      <>
                        <button
                          type="button"
                          aria-label={`Move ${label} up`}
                          title="Move modifier up"
                          disabled={locked || index === 0}
                          onClick={() =>
                            onReorderModifier(clip.id, index, index - 1)
                          }
                          className="flex h-[var(--control-sm)] w-[var(--control-sm)] items-center justify-center rounded-[3px] text-[var(--text-muted)] transition-colors hover:bg-[var(--bg-elevated)] hover:text-[var(--text-primary)] disabled:cursor-not-allowed disabled:opacity-30"
                        >
                          <ArrowUp size={12} aria-hidden="true" />
                        </button>
                        <button
                          type="button"
                          aria-label={`Move ${label} down`}
                          title="Move modifier down"
                          disabled={locked || index === modifiers.length - 1}
                          onClick={() =>
                            onReorderModifier(clip.id, index, index + 1)
                          }
                          className="flex h-[var(--control-sm)] w-[var(--control-sm)] items-center justify-center rounded-[3px] text-[var(--text-muted)] transition-colors hover:bg-[var(--bg-elevated)] hover:text-[var(--text-primary)] disabled:cursor-not-allowed disabled:opacity-30"
                        >
                          <ArrowDown size={12} aria-hidden="true" />
                        </button>
                      </>
                    ) : null}

                    <button
                      type="button"
                      aria-label={`Remove ${label} modifier`}
                      title="Remove modifier"
                      disabled={locked}
                      onClick={() => onRemoveModifier(clip.id, modifier.id)}
                      className="flex h-[var(--control-sm)] w-[var(--control-sm)] items-center justify-center rounded-[3px] text-[var(--text-muted)] transition-colors hover:bg-[var(--bg-elevated)] hover:text-[var(--accent-danger)] disabled:cursor-not-allowed disabled:opacity-40"
                    >
                      <X size={12} aria-hidden="true" />
                    </button>
                  </div>
                </div>

                <ScrubNumberInput
                  label="Mask Influence"
                  labelWidthClass="w-[74px]"
                  value={modifier.maskInfluence ?? 1}
                  onChange={(next) =>
                    onUpdateModifier(clip.id, modifier.id, {
                      maskInfluence: clamp(next, 0, 1),
                    })
                  }
                  min={0}
                  max={1}
                  step={0.05}
                  precision={2}
                  disabled={controlsDisabled}
                />

                {renderModifierControls(modifier, controlsDisabled)}
              </div>
            );
          })}
        </div>
      )}
    </div>
  );

  if (asSection) {
    return (
      <Section
        title="Modifiers"
        hint={modifiers.length > 0 ? String(modifiers.length) : undefined}
        open={open}
        onToggle={onToggle}
        sectionRef={sectionRef}
      >
        {body}
      </Section>
    );
  }

  return body;
}

export default ModifiersPanel;
