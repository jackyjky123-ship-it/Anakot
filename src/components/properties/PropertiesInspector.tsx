import { useEffect, useRef, useState } from "react";
import type { ChangeEvent, ReactNode } from "react";
import {
  ChevronLeft,
  ChevronRight,
  Diamond,
  FileCode2,
  SlidersHorizontal,
} from "lucide-react";
import {
  EASING_TYPES,
  type Clip,
  type ClipTransform,
  type EasingType,
  type Keyframe,
  type KeyframableProperty,
  type ProjectManifest,
  type PropSchemaField,
  type PropValue,
  type TemplateMeta,
} from "../../types/project";
import { findKeyframeAtTime } from "../../engine/keyframes";
import { isVisualStrip, stripTypeOf } from "../../engine/sequencer";
import { isClipLocked } from "../../engine/timelineOps";
import { BUILTIN_TEMPLATES } from "../../templates/builtinTemplates";
import { useEditorStore } from "../../store/useEditorStore";
import { ScrubNumberInput } from "./ScrubNumberInput";
import {
  clamp,
  decimalsForStep,
  domId,
  normalizeHexColor,
  Section,
} from "./InspectorPrimitives";
import { StripHeaderCard } from "./StripHeaderCard";
import {
  ColorSection,
  CompositingSection,
  EffectStripSection,
  TextStripSection,
  TimeSection,
  TransformSection,
  VideoSourceSection,
  type KeyframedScrubOptions,
} from "./StripSections";
import { ModifiersPanel } from "./ModifiersPanel";
import { SceneOutputSection } from "./SceneOutputSection";

export type PropertiesCategory =
  | "transform"
  | "compositing"
  | "timing"
  | "effect"
  | "text"
  | "color"
  | "source"
  | "modifiers"
  | "template"
  | "audio"
  | "scene";

export type PropertiesSectionId =
  | "transform"
  | "compositing"
  | "timing"
  | "effect"
  | "text"
  | "color"
  | "source"
  | "modifiers"
  | "audio"
  | "template"
  | "scene";

export interface TransformFocusRequest {
  field: "x" | "rotation" | "scale";
  nonce: number;
}

export interface PropertiesInspectorProps {
  /** Override the selected clip (useful for tests and external control). */
  clipId?: string;
  /** Hide the top "Properties" title bar when hosted inside a titled panel. */
  hidePanelTitle?: boolean;
  /** Optional single-category filter (defaults to showing all relevant sections). */
  activeCategory?: PropertiesCategory;
  /** Bumped when re-focusing a section. */
  categoryRequestNonce?: number;
  /** Requests expanding Transform and focusing the matching field. */
  focusRequest?: TransformFocusRequest | null;
  className?: string;
}

const CATEGORY_SECTION: Record<PropertiesCategory, PropertiesSectionId> = {
  transform: "transform",
  compositing: "compositing",
  timing: "timing",
  effect: "effect",
  text: "text",
  color: "color",
  source: "source",
  modifiers: "modifiers",
  template: "template",
  audio: "audio",
  scene: "scene",
};

const GLOBAL_CATEGORIES: ReadonlySet<PropertiesCategory> = new Set(["scene"]);

function isGlobalCategory(
  category: PropertiesCategory | undefined
): category is "scene" {
  return Boolean(category && GLOBAL_CATEGORIES.has(category));
}

const EASING_LABELS: Record<EasingType, string> = {
  linear: "Linear",
  easeIn: "Ease In",
  easeOut: "Ease Out",
  easeInOut: "Ease In/Out",
  spring: "Spring",
};

const KEYFRAME_TIME_TOLERANCE = 0.05;
const TIME_EPSILON = 1e-4;

function defaultOpenSectionsForClip(
  clip: Clip | null
): Record<PropertiesSectionId, boolean> {
  const stripType = clip ? stripTypeOf(clip) : null;
  return {
    transform: true,
    compositing: true,
    timing: true,
    effect: stripType === "effect",
    text: stripType === "text",
    color: true,
    source: stripType === "movie" || stripType === "image",
    modifiers: true,
    audio: true,
    template: true,
    scene: true,
  };
}

function emptySectionRefs(): Record<PropertiesSectionId, HTMLElement | null> {
  return {
    transform: null,
    compositing: null,
    timing: null,
    effect: null,
    text: null,
    color: null,
    source: null,
    modifiers: null,
    audio: null,
    template: null,
    scene: null,
  };
}

function matchesTemplate(clip: Clip, meta: TemplateMeta): boolean {
  const modulePath = clip.motionModule?.trim();
  if (modulePath) {
    if (meta.modulePath) {
      if (
        modulePath === meta.modulePath ||
        modulePath.endsWith(meta.modulePath) ||
        meta.modulePath.endsWith(modulePath)
      ) {
        return true;
      }
    }
    if (modulePath === meta.id || modulePath === `${meta.id}.ts`) {
      return true;
    }
    if (meta.id && modulePath.includes(meta.id)) {
      return true;
    }
  }
  if (clip.name && meta.name && clip.name === meta.name) {
    return true;
  }
  return false;
}

function resolveTemplate(
  clip: Clip,
  templates: TemplateMeta[] | undefined
): TemplateMeta | undefined {
  if (templates && templates.length > 0) {
    const fromManifest = templates.find((meta) =>
      matchesTemplate(clip, meta)
    );
    if (fromManifest) return fromManifest;
  }
  return BUILTIN_TEMPLATES.find((meta) => matchesTemplate(clip, meta));
}

export function PropertiesInspector({
  clipId,
  hidePanelTitle = false,
  activeCategory,
  categoryRequestNonce = 0,
  focusRequest,
  className,
}: PropertiesInspectorProps) {
  const manifest = useEditorStore((state) => state.manifest);
  const selectedClipIds = useEditorStore((state) => state.selectedClipIds);
  const storeActiveClipId = useEditorStore((state) => state.activeClipId);
  const currentTime = useEditorStore((state) => state.currentTime);
  const selectedKeyframe = useEditorStore((state) => state.selectedKeyframe);

  const updateClip = useEditorStore((state) => state.updateClip);
  const updateClipTransform = useEditorStore(
    (state) => state.updateClipTransform
  );
  const updateClipProp = useEditorStore((state) => state.updateClipProp);
  const moveClip = useEditorStore((state) => state.moveClip);
  const moveClipToChannel = useEditorStore((state) => state.moveClipToChannel);
  const updateClipEffect = useEditorStore((state) => state.updateClipEffect);
  const updateClipText = useEditorStore((state) => state.updateClipText);
  const setClipBlend = useEditorStore((state) => state.setClipBlend);
  const addClipModifier = useEditorStore((state) => state.addClipModifier);
  const updateClipModifier = useEditorStore(
    (state) => state.updateClipModifier
  );
  const removeClipModifier = useEditorStore(
    (state) => state.removeClipModifier
  );
  const reorderClipModifier = useEditorStore(
    (state) => state.reorderClipModifier
  );
  const copyModifiersToSelected = useEditorStore(
    (state) => state.copyModifiersToSelected
  );
  const setClipColorTag = useEditorStore((state) => state.setClipColorTag);
  const setClipLocked = useEditorStore((state) => state.setClipLocked);
  const addKeyframeForProperty = useEditorStore(
    (state) => state.addKeyframeForProperty
  );
  const removeKeyframe = useEditorStore((state) => state.removeKeyframe);
  const setCurrentTime = useEditorStore((state) => state.setCurrentTime);
  const selectKeyframe = useEditorStore((state) => state.selectKeyframe);
  const requestOpenCodeFile = useEditorStore(
    (state) => state.requestOpenCodeFile
  );

  const multiSelectTargetId =
    selectedClipIds.length > 1
      ? storeActiveClipId && selectedClipIds.includes(storeActiveClipId)
        ? storeActiveClipId
        : selectedClipIds[selectedClipIds.length - 1]
      : null;
  const targetId =
    clipId ??
    (selectedClipIds.length === 1
      ? selectedClipIds[0]
      : multiSelectTargetId);
  const clip =
    targetId && manifest
      ? manifest.clips.find((candidate) => candidate.id === targetId) ?? null
      : null;

  const activeClipId = clip?.id ?? null;
  const isMultiSelect = !clipId && selectedClipIds.length > 1;
  const selectedCount = Math.max(1, selectedClipIds.length);
  const requestedGlobalCategory = isGlobalCategory(activeCategory)
    ? activeCategory
    : null;
  const activeSectionId = activeCategory
    ? CATEGORY_SECTION[activeCategory]
    : null;
  const showCategorySection = (sectionId: PropertiesSectionId): boolean =>
    activeSectionId === null ||
    requestedGlobalCategory !== null ||
    activeSectionId === sectionId;

  const [openSections, setOpenSections] = useState<
    Record<PropertiesSectionId, boolean>
  >(() => defaultOpenSectionsForClip(clip));
  const [pendingFocus, setPendingFocus] = useState<
    TransformFocusRequest["field"] | null
  >(null);
  const sectionRefs = useRef<Record<PropertiesSectionId, HTMLElement | null>>(
    emptySectionRefs()
  );
  const prevClipIdRef = useRef<string | null>(activeClipId);

  useEffect(() => {
    if (prevClipIdRef.current !== activeClipId) {
      prevClipIdRef.current = activeClipId;
      setOpenSections(defaultOpenSectionsForClip(clip));
    }
  }, [activeClipId, clip]);

  useEffect(() => {
    if (selectedKeyframe && selectedKeyframe.clipId !== activeClipId) {
      selectKeyframe(null);
    }
  }, [activeClipId, selectedKeyframe, selectKeyframe]);

  const focusNonce = focusRequest?.nonce ?? null;
  const focusField = focusRequest?.field ?? null;
  useEffect(() => {
    if (focusNonce === null || !focusField) return;
    setOpenSections((prev) =>
      prev.transform ? prev : { ...prev, transform: true }
    );
    setPendingFocus(focusField);
  }, [focusNonce, focusField]);

  useEffect(() => {
    if (!pendingFocus || !openSections.transform || !clip) return;
    const input = document.getElementById(
      `property-field-${pendingFocus}`
    ) as HTMLInputElement | null;
    if (input) {
      input.focus();
      setPendingFocus(null);
    }
  }, [pendingFocus, openSections.transform, clip]);

  useEffect(() => {
    if (!activeCategory) return;
    const sectionId = CATEGORY_SECTION[activeCategory];
    const node = sectionRefs.current[sectionId];
    if (!node) return;
    setOpenSections((prev) =>
      prev[sectionId] ? prev : { ...prev, [sectionId]: true }
    );
    if (typeof node.scrollIntoView === "function") {
      node.scrollIntoView({ behavior: "smooth", block: "start" });
    }
  }, [activeCategory, activeClipId, categoryRequestNonce]);

  const toggleSection = (sectionId: PropertiesSectionId) => {
    setOpenSections((prev) => ({
      ...prev,
      [sectionId]: !prev[sectionId],
    }));
  };

  const renderGlobalCategoryPanel = (
    _category: "scene",
    activeManifest: ProjectManifest | null
  ): ReactNode =>
    activeManifest ? (
      <SceneOutputSection
        manifest={activeManifest}
        open={openSections.scene}
        onToggle={() => toggleSection("scene")}
      />
    ) : null;

  if (!clip || !manifest) {
    let emptyMessage: string;
    if (!clipId && selectedClipIds.length > 1) {
      emptyMessage =
        "Multiple clips selected — select a single clip to inspect its properties.";
    } else if (!clipId && (!manifest || selectedClipIds.length === 0)) {
      emptyMessage =
        "No clip selected — select a clip on the timeline to inspect its properties.";
    } else {
      emptyMessage = "Selected clip was not found in the project.";
    }

    const globalCategory =
      requestedGlobalCategory ?? (manifest ? "scene" : null);

    return (
      <aside
        aria-label="Properties inspector"
        className={[
          "flex h-full min-h-0 flex-col bg-[var(--bg-panel)] text-[var(--text-primary)]",
          className ?? "",
        ].join(" ")}
      >
        {!hidePanelTitle ? (
          <header
            className="flex shrink-0 items-center gap-2 border-b border-[var(--border-subtle)] px-3"
            style={{ height: "var(--panel-header-h)" }}
          >
            <SlidersHorizontal
              size={14}
              aria-hidden="true"
              className="text-[var(--accent-amber)]"
            />
            <h2 className="text-xs font-semibold text-[var(--text-primary)]">
              Inspector
            </h2>
          </header>
        ) : null}
        <div className="flex min-h-0 flex-1 flex-col gap-3 overflow-y-auto p-2.5">
          <div className="flex flex-col items-center justify-center rounded-[5px] border border-[var(--border-subtle)] bg-[var(--bg-sunken)] px-4 py-5 text-center">
            <p
              role="status"
              className="max-w-[230px] text-[12px] leading-relaxed text-[var(--text-muted)]"
            >
              {emptyMessage}
            </p>
          </div>
          {globalCategory ? (
            <div
              ref={(node) => {
                sectionRefs.current[CATEGORY_SECTION[globalCategory]] = node;
              }}
            >
              {renderGlobalCategoryPanel(globalCategory, manifest)}
            </div>
          ) : null}
        </div>
      </aside>
    );
  }

  const stripType = stripTypeOf(clip);
  const visual = isVisualStrip(clip);
  const locked = isClipLocked(manifest, clip);
  const trackLocked = Boolean(
    manifest.tracks.find((track) => track.id === clip.trackId)?.locked
  );
  const localTime = clamp(
    currentTime - clip.timelineStart,
    0,
    Math.max(0, clip.duration)
  );
  const template = resolveTemplate(clip, manifest.templates);
  const showAudio =
    stripType === "sound" || stripType === "movie" || clip.kind === "voice";
  const showSource = stripType === "movie" || stripType === "image";
  const showEffect = stripType === "effect" && Boolean(clip.effect);
  const showText = stripType === "text";
  const showModifiers = visual || stripType === "sound";

  // Which sections actually have a panel for this strip; used to explain an
  // empty tab instead of silently showing a blank inspector.
  const sectionAvailability: Record<PropertiesSectionId, boolean> = {
    transform: visual,
    compositing: visual,
    color: visual,
    timing: true,
    effect: showEffect,
    text: showText,
    template: Boolean(
      (template && template.propSchema.length > 0) || clip.motionModule
    ),
    source: showSource,
    modifiers: showModifiers,
    audio: showAudio,
    scene: true,
  };
  const activeCategoryHasSection =
    activeSectionId === null || sectionAvailability[activeSectionId];

  const clipVolume =
    typeof clip.volume === "number" && Number.isFinite(clip.volume)
      ? clip.volume
      : 1;

  const updateTransform = (key: keyof ClipTransform, value: number): void => {
    updateClipTransform(clip.id, {
      [key]: value,
    } as Partial<ClipTransform>);
  };

  const keyframeControls = (
    property: KeyframableProperty,
    label: string,
    value: number
  ): { inline: ReactNode; detail: ReactNode } => {
    const frames = clip.keyframes?.[property] ?? [];
    const sortedFrames = [...frames].sort((a, b) => a.time - b.time);
    const atTime = findKeyframeAtTime(
      frames,
      localTime,
      KEYFRAME_TIME_TOLERANCE
    );
    const selectedForProperty =
      selectedKeyframe &&
      selectedKeyframe.clipId === clip.id &&
      selectedKeyframe.property === property
        ? sortedFrames.find((kf) => kf.id === selectedKeyframe.keyframeId)
        : undefined;
    const easingTarget = selectedForProperty ?? atTime;
    const previous = [...sortedFrames]
      .reverse()
      .find((kf) => kf.time < localTime - TIME_EPSILON);
    const next = sortedFrames.find((kf) => kf.time > localTime + TIME_EPSILON);

    const handleToggle = () => {
      if (locked) return;
      if (atTime) {
        removeKeyframe(clip.id, property, atTime.id);
        return;
      }
      const safeValue = Number.isFinite(value) ? value : 0;
      const created = addKeyframeForProperty(clip.id, property, {
        time: localTime,
        value: safeValue,
        easing: "linear",
      });
      if (created) {
        selectKeyframe(clip.id, property, created.id);
      }
    };

    const jumpTo = (kf: Keyframe) => {
      selectKeyframe(clip.id, property, kf.id);
      setCurrentTime(clip.timelineStart + kf.time);
    };

    const handleEasingChange = (event: ChangeEvent<HTMLSelectElement>) => {
      if (locked || !easingTarget) return;
      const easing = event.target.value as EasingType;
      addKeyframeForProperty(clip.id, property, {
        id: easingTarget.id,
        time: easingTarget.time,
        value: easingTarget.value,
        easing,
      });
      selectKeyframe(clip.id, property, easingTarget.id);
    };

    const hasFrames = sortedFrames.length > 0;
    const inline = (
      <button
        type="button"
        aria-label={`${label} keyframe`}
        aria-pressed={Boolean(atTime)}
        data-testid={`keyframe-toggle-${property}`}
        disabled={locked}
        title={
          atTime
            ? "Remove keyframe at playhead"
            : hasFrames
              ? "Add keyframe at playhead (property is keyed)"
              : "Add keyframe at playhead"
        }
        onClick={handleToggle}
        className={[
          "flex h-6 w-6 shrink-0 items-center justify-center rounded-[4px] text-[12px] leading-none transition-colors disabled:cursor-not-allowed disabled:opacity-40",
          "focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-[var(--accent-amber)]",
          atTime
            ? "bg-[var(--accent-amber)]/15 text-[var(--accent-amber)]"
            : hasFrames
              ? "text-[var(--accent-amber)] hover:bg-[var(--bg-elevated)]"
              : "text-[var(--text-muted)] hover:bg-[var(--bg-elevated)] hover:text-[var(--accent-amber)]",
        ].join(" ")}
      >
        <Diamond
          size={12}
          aria-hidden="true"
          fill={atTime ? "var(--accent-amber)" : "none"}
        />
      </button>
    );

    const detail = hasFrames ? (
      <div className="space-y-1 rounded-[4px] border border-[var(--border-subtle)] bg-[var(--bg-panel)] px-1.5 py-1">
        <div className="flex items-center gap-1">
          <button
            type="button"
            aria-label={`Previous ${label} keyframe`}
            title="Previous keyframe"
            disabled={!previous}
            onClick={() => previous && jumpTo(previous)}
            className="flex h-[var(--control-sm)] w-[var(--control-sm)] shrink-0 items-center justify-center rounded-[3px] text-[var(--text-secondary)] transition-colors hover:bg-[var(--bg-elevated)] hover:text-[var(--text-primary)] disabled:cursor-not-allowed disabled:opacity-30"
          >
            <ChevronLeft size={12} aria-hidden="true" />
          </button>
          <button
            type="button"
            aria-label={`Next ${label} keyframe`}
            title="Next keyframe"
            disabled={!next}
            onClick={() => next && jumpTo(next)}
            className="flex h-[var(--control-sm)] w-[var(--control-sm)] shrink-0 items-center justify-center rounded-[3px] text-[var(--text-secondary)] transition-colors hover:bg-[var(--bg-elevated)] hover:text-[var(--text-primary)] disabled:cursor-not-allowed disabled:opacity-30"
          >
            <ChevronRight size={12} aria-hidden="true" />
          </button>
          <span
            data-testid={`keyframe-count-${property}`}
            aria-label={`${frames.length} keyframes`}
            title={`${frames.length} keyframe${frames.length === 1 ? "" : "s"}`}
            className="w-4 shrink-0 text-center font-mono text-[11px] tabular-nums text-[var(--text-muted)]"
          >
            {frames.length}
          </span>
          <select
            aria-label={`${label} easing`}
            title="Keyframe easing"
            value={easingTarget?.easing ?? "linear"}
            disabled={locked || !easingTarget}
            onChange={handleEasingChange}
            className="h-5 min-w-0 flex-1 rounded-[3px] border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-1 text-[11px] text-[var(--text-secondary)] outline-none focus:border-[var(--accent-blue)] disabled:cursor-not-allowed disabled:opacity-40"
          >
            {EASING_TYPES.map((easing) => (
              <option key={easing} value={easing}>
                {EASING_LABELS[easing]}
              </option>
            ))}
          </select>
        </div>
        <div className="flex flex-wrap items-center gap-1">
          {sortedFrames.map((kf) => {
            const isSelected =
              selectedKeyframe?.clipId === clip.id &&
              selectedKeyframe.property === property &&
              selectedKeyframe.keyframeId === kf.id;
            return (
              <button
                key={kf.id}
                type="button"
                aria-label={`${label} keyframe at ${kf.time.toFixed(2)}s`}
                aria-pressed={isSelected}
                title={`${kf.value} @ ${kf.time.toFixed(2)}s — ${EASING_LABELS[kf.easing]}`}
                onClick={() => selectKeyframe(clip.id, property, kf.id)}
                className={[
                  "flex min-h-[var(--control-sm)] items-center gap-1 rounded-[3px] border px-1.5 font-mono text-[11px] tabular-nums transition-colors",
                  isSelected
                    ? "border-[var(--accent-amber)] bg-[var(--accent-amber)]/15 text-[var(--accent-amber)]"
                    : "border-[var(--border-subtle)] bg-[var(--bg-surface)] text-[var(--text-secondary)] hover:border-[var(--border-strong)] hover:text-[var(--text-primary)]",
                ].join(" ")}
              >
                <Diamond
                  size={12}
                  aria-hidden="true"
                  fill="currentColor"
                  className="shrink-0"
                />
                {kf.time.toFixed(2)}s
              </button>
            );
          })}
        </div>
      </div>
    ) : null;

    return { inline, detail };
  };

  const renderScrubWithKeyframes = (
    property: KeyframableProperty,
    label: string,
    value: number,
    onChange: (next: number) => void,
    options: KeyframedScrubOptions = {}
  ): ReactNode => {
    const controls = keyframeControls(property, label, value);
    return (
      <div key={`${clip.id}-${property}`} className="space-y-1">
        <div className="flex items-center gap-1.5">
          <div className="min-w-0 flex-1">
            <ScrubNumberInput
              id={options.id}
              label={label}
              value={value}
              onChange={onChange}
              min={options.min}
              max={options.max}
              step={options.step}
              precision={options.precision}
              suffix={options.suffix}
              disabled={options.disabled ?? locked}
              labelWidthClass={options.labelWidthClass}
            />
          </div>
          {controls.inline}
        </div>
        {controls.detail}
      </div>
    );
  };

  const renderTemplateField = (field: PropSchemaField): ReactNode => {
    const rawValue: PropValue =
      clip.props?.[field.key] !== undefined
        ? (clip.props[field.key] as PropValue)
        : field.defaultValue;
    const fieldId = domId("prop", clip.id, field.key);
    const currentNumber =
      typeof rawValue === "number"
        ? rawValue
        : typeof rawValue === "string" && rawValue.trim() !== ""
          ? Number(rawValue)
          : 0;
    const safeNumber = Number.isFinite(currentNumber) ? currentNumber : 0;

    switch (field.type) {
      case "text":
        return (
          <div key={field.key} className="flex items-center gap-2">
            <label
              htmlFor={fieldId}
              className="w-[76px] shrink-0 truncate text-xs font-medium text-[var(--text-secondary)]"
            >
              {field.label}
            </label>
            <input
              id={fieldId}
              type="text"
              value={String(rawValue)}
              disabled={locked}
              onChange={(event) =>
                updateClipProp(clip.id, field.key, event.target.value)
              }
              className="min-w-0 flex-1 rounded-[var(--radius-md)] border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2 py-1 text-xs text-[var(--text-primary)] outline-none transition-colors focus:border-[var(--accent-amber)] disabled:cursor-not-allowed disabled:opacity-50"
            />
          </div>
        );

      case "color":
        return (
          <div key={field.key} className="flex items-center justify-between gap-2">
            <label
              htmlFor={fieldId}
              className="w-[76px] shrink-0 truncate text-xs font-medium text-[var(--text-secondary)]"
            >
              {field.label}
            </label>
            <div className="flex shrink-0 items-center gap-1.5">
              <span className="font-mono text-[11px] text-[var(--text-muted)]">
                {String(rawValue)}
              </span>
              <input
                id={fieldId}
                type="color"
                value={normalizeHexColor(String(rawValue))}
                disabled={locked}
                onChange={(event) =>
                  updateClipProp(clip.id, field.key, event.target.value)
                }
                className="h-6 w-8 cursor-pointer rounded-[var(--radius-sm)] border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-0.5 outline-none focus:border-[var(--accent-amber)] disabled:cursor-not-allowed disabled:opacity-50"
              />
            </div>
          </div>
        );

      case "number": {
        const onChange = (next: number) =>
          updateClipProp(clip.id, field.key, next);
        const options = {
          min: field.min,
          max: field.max,
          step: field.step ?? 1,
          precision: decimalsForStep(field.step),
          disabled: locked,
        };
        if (field.keyframable) {
          return renderScrubWithKeyframes(
            `prop.${field.key}` as KeyframableProperty,
            field.label,
            safeNumber,
            onChange,
            options
          );
        }
        return (
          <div key={field.key}>
            <ScrubNumberInput
              label={field.label}
              value={safeNumber}
              onChange={onChange}
              {...options}
            />
          </div>
        );
      }

      case "boolean":
        return (
          <label
            key={field.key}
            htmlFor={fieldId}
            className="flex cursor-pointer items-center justify-between gap-2 text-xs font-medium text-[var(--text-secondary)]"
          >
            <span className="min-w-0 truncate">{field.label}</span>
            <input
              id={fieldId}
              type="checkbox"
              checked={Boolean(rawValue)}
              disabled={locked}
              onChange={(event) =>
                updateClipProp(clip.id, field.key, event.target.checked)
              }
              className="h-3.5 w-3.5 shrink-0 cursor-pointer accent-[var(--accent-amber)] disabled:cursor-not-allowed"
            />
          </label>
        );

      case "select": {
        const options = Array.isArray(field.options) ? [...field.options] : [];
        const currentText = String(rawValue);
        if (!options.includes(currentText)) options.unshift(currentText);
        return (
          <div key={field.key} className="flex items-center gap-2">
            <label
              htmlFor={fieldId}
              className="w-[76px] shrink-0 truncate text-xs font-medium text-[var(--text-secondary)]"
            >
              {field.label}
            </label>
            <select
              id={fieldId}
              value={currentText}
              disabled={locked}
              onChange={(event) =>
                updateClipProp(clip.id, field.key, event.target.value)
              }
              className="min-w-0 flex-1 rounded-[var(--radius-md)] border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-1.5 py-1 text-xs text-[var(--text-primary)] outline-none focus:border-[var(--accent-amber)] disabled:cursor-not-allowed disabled:opacity-50"
            >
              {options.map((option) => (
                <option key={option} value={option}>
                  {option}
                </option>
              ))}
            </select>
          </div>
        );
      }

      default:
        return null;
    }
  };

  return (
    <aside
      aria-label="Properties inspector"
      className={[
        "flex h-full min-h-0 flex-col bg-[var(--bg-panel)] text-[var(--text-primary)]",
        className ?? "",
      ].join(" ")}
    >
      <StripHeaderCard
        clip={clip}
        stripType={stripType}
        localTime={localTime}
        locked={locked}
        trackLocked={trackLocked}
        hidePanelTitle={hidePanelTitle}
        onRename={(name) => updateClip(clip.id, { name })}
        onToggleMute={() => updateClip(clip.id, { muted: !clip.muted })}
        onToggleLock={() => setClipLocked(clip.id, !clip.locked)}
        onSelectColorTag={(tag) => setClipColorTag(clip.id, tag)}
      />

      <div className="min-h-0 flex-1 space-y-1.5 overflow-y-auto p-1.5">
        {isMultiSelect ? (
          <div
            role="status"
            className="rounded-[5px] border border-[var(--accent-blue)]/40 bg-[var(--accent-blue)]/10 px-2 py-1.5 text-[11px] leading-relaxed text-[var(--text-secondary)]"
          >
            Multiple clips selected — editing the active clip&apos;s properties.
            Use Copy to Selected Strips to share modifiers.
          </div>
        ) : null}

        {requestedGlobalCategory ? (
          <div
            ref={(node) => {
              sectionRefs.current[CATEGORY_SECTION[requestedGlobalCategory]] =
                node;
            }}
          >
            {renderGlobalCategoryPanel(requestedGlobalCategory, manifest)}
          </div>
        ) : (
          <>
        {visual && showCategorySection("compositing") ? (
          <CompositingSection
            clip={clip}
            locked={locked}
            open={openSections.compositing}
            onToggle={() => toggleSection("compositing")}
            sectionRef={(node) => {
              sectionRefs.current.compositing = node;
            }}
            renderScrubWithKeyframes={renderScrubWithKeyframes}
            onSetClipBlend={setClipBlend}
          />
        ) : null}

        {visual && showCategorySection("transform") ? (
          <TransformSection
            clip={clip}
            locked={locked}
            open={openSections.transform}
            onToggle={() => toggleSection("transform")}
            sectionRef={(node) => {
              sectionRefs.current.transform = node;
            }}
            renderScrubWithKeyframes={renderScrubWithKeyframes}
            onUpdateTransform={updateTransform}
            onUpdateClip={updateClip}
          />
        ) : null}

        {showEffect && showCategorySection("effect") ? (
          <EffectStripSection
            clip={clip}
            manifest={manifest}
            locked={locked}
            open={openSections.effect}
            onToggle={() => toggleSection("effect")}
            sectionRef={(node) => {
              sectionRefs.current.effect = node;
            }}
            onUpdateClipEffect={updateClipEffect}
          />
        ) : null}

        {showText && showCategorySection("text") ? (
          <TextStripSection
            clip={clip}
            manifest={manifest}
            locked={locked}
            open={openSections.text}
            onToggle={() => toggleSection("text")}
            sectionRef={(node) => {
              sectionRefs.current.text = node;
            }}
            onUpdateClipText={updateClipText}
          />
        ) : null}

        {((template && template.propSchema.length > 0) || clip.motionModule) &&
        showCategorySection("template") ? (
          <Section
            title="Template properties"
            hint={template?.name ?? clip.motionModule}
            open={openSections.template}
            onToggle={() => toggleSection("template")}
            sectionRef={(node) => {
              sectionRefs.current.template = node;
            }}
          >
            {template
              ? template.propSchema.map((field) => renderTemplateField(field))
              : null}
            {clip.motionModule ? (
              <div className="pt-1">
                <button
                  type="button"
                  onClick={() => requestOpenCodeFile(clip.motionModule!)}
                  className="glass-pill inline-flex h-7 w-full items-center justify-center gap-1.5 rounded-[var(--radius-sm)] px-2.5 text-[11px] font-semibold text-[var(--accent-crimson-soft)] hover:text-white"
                >
                  <FileCode2 className="h-3.5 w-3.5" aria-hidden="true" />
                  View Code ({clip.motionModule.split("/").pop()})
                </button>
              </div>
            ) : null}
          </Section>
        ) : null}

        {visual && showCategorySection("color") ? (
          <ColorSection
            clip={clip}
            stripType={stripType}
            locked={locked}
            open={openSections.color}
            onToggle={() => toggleSection("color")}
            sectionRef={(node) => {
              sectionRefs.current.color = node;
            }}
            onUpdateClip={updateClip}
          />
        ) : null}

        {showCategorySection("timing") ? (
          <TimeSection
            clip={clip}
            manifest={manifest}
            currentTime={currentTime}
            locked={locked}
            open={openSections.timing}
            onToggle={() => toggleSection("timing")}
            sectionRef={(node) => {
              sectionRefs.current.timing = node;
            }}
            onMoveClip={moveClip}
            onUpdateClip={updateClip}
            onMoveClipToChannel={moveClipToChannel}
          />
        ) : null}

        {showSource && showCategorySection("source") ? (
          <VideoSourceSection
            clip={clip}
            open={openSections.source}
            onToggle={() => toggleSection("source")}
            sectionRef={(node) => {
              sectionRefs.current.source = node;
            }}
          />
        ) : null}

        {showModifiers && showCategorySection("modifiers") ? (
          <ModifiersPanel
            clip={clip}
            locked={locked}
            selectedCount={selectedCount}
            asSection
            open={openSections.modifiers}
            onToggle={() => toggleSection("modifiers")}
            sectionRef={(node) => {
              sectionRefs.current.modifiers = node;
            }}
            onAddModifier={addClipModifier}
            onUpdateModifier={updateClipModifier}
            onRemoveModifier={removeClipModifier}
            onReorderModifier={reorderClipModifier}
            onCopyToSelected={() => copyModifiersToSelected(clip.id)}
          />
        ) : null}

        {showAudio && showCategorySection("audio") ? (
          <Section
            title="Audio"
            open={openSections.audio}
            onToggle={() => toggleSection("audio")}
            sectionRef={(node) => {
              sectionRefs.current.audio = node;
            }}
          >
            {renderScrubWithKeyframes(
              "volume",
              "Volume",
              clipVolume,
              (next) =>
                updateClip(clip.id, {
                  volume: clamp(next, 0, 1),
                }),
              { min: 0, max: 1, step: 0.01, precision: 2, disabled: locked }
            )}
            <ScrubNumberInput
              label="Fade In"
              value={clip.fadeIn ?? 0}
              onChange={(next) =>
                updateClip(clip.id, {
                  fadeIn: clamp(next, 0, clip.duration),
                })
              }
              min={0}
              max={clip.duration}
              step={0.05}
              precision={2}
              suffix="s"
              disabled={locked}
            />
            <ScrubNumberInput
              label="Fade Out"
              value={clip.fadeOut ?? 0}
              onChange={(next) =>
                updateClip(clip.id, {
                  fadeOut: clamp(next, 0, clip.duration),
                })
              }
              min={0}
              max={clip.duration}
              step={0.05}
              precision={2}
              suffix="s"
              disabled={locked}
            />
            <ScrubNumberInput
              label="Pan"
              value={clip.pan ?? 0}
              onChange={(next) =>
                updateClip(clip.id, {
                  pan: clamp(next, -1, 1),
                })
              }
              min={-1}
              max={1}
              step={0.05}
              precision={2}
              disabled={locked}
            />
            <label
              htmlFor={domId("mute", clip.id)}
              className="flex cursor-pointer items-center justify-between gap-2 pt-0.5 text-xs font-medium text-[var(--text-secondary)]"
            >
              <span>Mute</span>
              <input
                id={domId("mute", clip.id)}
                type="checkbox"
                checked={Boolean(clip.muted)}
                disabled={locked}
                onChange={(event) =>
                  updateClip(clip.id, { muted: event.target.checked })
                }
                className="h-3.5 w-3.5 cursor-pointer accent-[var(--accent-amber)] disabled:cursor-not-allowed"
              />
            </label>
          </Section>
        ) : null}

        {activeSectionId &&
        !requestedGlobalCategory &&
        !activeCategoryHasSection ? (
          <div
            role="status"
            className="rounded-[5px] border border-[var(--border-subtle)] bg-[var(--bg-sunken)] px-3 py-2 text-[11px] leading-relaxed text-[var(--text-muted)]"
          >
            No properties in this category for the selected strip.
          </div>
        ) : null}
          </>
        )}
      </div>
    </aside>
  );
}

export default PropertiesInspector;
