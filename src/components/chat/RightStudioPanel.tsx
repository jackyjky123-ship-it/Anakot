import { useMemo, useState } from "react";
import {
  Clock,
  Film,
  Layers,
  LayoutTemplate,
  Move,
  Palette,
  SlidersHorizontal,
  Sparkles,
  Type,
  Volume2,
  Wand2,
} from "lucide-react";
import { isVisualStrip, stripTypeOf } from "../../engine/sequencer";
import { useEditorStore } from "../../store/useEditorStore";
import type { Clip } from "../../types/project";
import {
  PropertiesInspector,
  type PropertiesCategory,
  type TransformFocusRequest,
} from "../properties/PropertiesInspector";

export interface RightStudioPanelProps {
  className?: string;
  focusRequest?: TransformFocusRequest | null;
}

interface CategoryDef {
  id: PropertiesCategory;
  label: string;
  icon: typeof Move;
  group: "core" | "strip";
}

export const PROPERTY_CATEGORIES: ReadonlyArray<CategoryDef> = [
  // Strip-core properties
  { id: "transform", label: "Transform", icon: Move, group: "core" },
  { id: "compositing", label: "Compositing", icon: Layers, group: "core" },
  { id: "timing", label: "Timing", icon: Clock, group: "core" },
  { id: "color", label: "Color", icon: Palette, group: "core" },
  { id: "modifiers", label: "Modifiers", icon: Wand2, group: "core" },
  // Strip-type-specific properties
  { id: "effect", label: "Effect Strip", icon: Sparkles, group: "strip" },
  { id: "text", label: "Text", icon: Type, group: "strip" },
  { id: "source", label: "Video", icon: Film, group: "strip" },
  { id: "template", label: "Template", icon: LayoutTemplate, group: "strip" },
  { id: "audio", label: "Audio", icon: Volume2, group: "strip" },
];

const CORE_CATEGORIES = PROPERTY_CATEGORIES.filter(
  (category) => category.group === "core"
);
const STRIP_CATEGORIES = PROPERTY_CATEGORIES.filter(
  (category) => category.group === "strip"
);

function isCategoryApplicable(
  category: PropertiesCategory,
  clip: Clip | null
): boolean {
  if (!clip) return false;
  const stripType = stripTypeOf(clip);
  const visual = isVisualStrip(clip);
  switch (category) {
    case "transform":
    case "compositing":
    case "color":
    case "modifiers":
      return visual;
    case "timing":
      return true;
    case "effect":
      return stripType === "effect" && Boolean(clip.effect);
    case "text":
      return stripType === "text";
    case "source":
      return stripType === "movie" || stripType === "image";
    case "template":
      return stripType === "motion" || Boolean(clip.motionModule);
    case "audio":
      return (
        stripType === "sound" || stripType === "movie" || clip.kind === "voice"
      );
  }
}

/**
 * Right studio column: full-height properties & keyframes inspector with a
 * context-aware Blender-style vertical category icon rail.
 */
export function RightStudioPanel({
  className = "",
  focusRequest = null,
}: RightStudioPanelProps) {
  const [activeCategory, setActiveCategory] =
    useState<PropertiesCategory>("transform");
  const manifest = useEditorStore((state) => state.manifest);
  const selectedClipIds = useEditorStore((state) => state.selectedClipIds);

  const selectedClip = useMemo<Clip | null>(() => {
    if (!manifest || selectedClipIds.length !== 1) return null;
    const id = selectedClipIds[0];
    return manifest.clips.find((clip) => clip.id === id) ?? null;
  }, [manifest, selectedClipIds]);

  const renderCategoryButton = (category: CategoryDef) => {
    const Icon = category.icon;
    const active = activeCategory === category.id;
    const applicable = isCategoryApplicable(category.id, selectedClip);
    return (
      <button
        key={category.id}
        type="button"
        aria-label={category.label}
        aria-pressed={active}
        data-applicable={applicable ? "true" : "false"}
        title={category.label}
        onClick={() => setActiveCategory(category.id)}
        className={[
          "relative flex h-7 w-7 shrink-0 items-center justify-center rounded-[4px] transition-colors focus:outline-none",
          active
            ? "bg-[var(--accent-blue)] text-[var(--text-primary)]"
            : "text-[var(--text-secondary)] hover:bg-[var(--bg-elevated)] hover:text-[var(--text-primary)]",
          !applicable && !active ? "opacity-40" : "",
        ].join(" ")}
      >
        {active ? (
          <span
            aria-hidden="true"
            className="absolute left-0 top-1/2 h-4 w-[2px] -translate-y-1/2 rounded-r bg-[var(--text-primary)] opacity-80"
          />
        ) : null}
        <Icon className="h-3.5 w-3.5" aria-hidden="true" />
      </button>
    );
  };

  return (
    <div
      data-testid="right-studio-panel"
      className={`flex h-full min-h-0 flex-col ${className}`}
      style={{ backgroundColor: "var(--bg-panel)" }}
    >
      <div
        className="flex shrink-0 items-center gap-2 border-b px-2.5 text-xs font-semibold"
        style={{
          height: "var(--panel-header-h)",
          backgroundColor: "var(--bg-surface)",
          borderColor: "var(--border-subtle)",
          color: "var(--text-primary)",
        }}
      >
        <SlidersHorizontal
          className="h-3.5 w-3.5 shrink-0"
          style={{ color: "var(--accent-blue)" }}
          aria-hidden="true"
        />
        <span>Properties</span>
      </div>

      <div className="flex min-h-0 flex-1">
        <div
          role="toolbar"
          aria-label="Property categories"
          aria-orientation="vertical"
          className="flex w-[30px] shrink-0 flex-col items-center gap-0.5 overflow-y-auto border-r py-1.5"
          style={{
            backgroundColor: "var(--bg-sunken)",
            borderColor: "var(--border-subtle)",
          }}
        >
          {CORE_CATEGORIES.map(renderCategoryButton)}
          <span
            role="separator"
            aria-orientation="horizontal"
            data-testid="property-categories-divider"
            className="my-1 h-px w-4 shrink-0"
            style={{ backgroundColor: "var(--border-subtle)" }}
          />
          {STRIP_CATEGORIES.map(renderCategoryButton)}
        </div>

        <div className="min-h-0 min-w-0 flex-1 overflow-hidden">
          <PropertiesInspector
            hidePanelTitle
            activeCategory={activeCategory}
            focusRequest={focusRequest}
            className="h-full"
          />
        </div>
      </div>
    </div>
  );
}

export default RightStudioPanel;
