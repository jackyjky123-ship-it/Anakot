import { useEffect, useMemo, useRef, useState } from "react";
import {
  Blend,
  Clock,
  Database,
  Eye,
  Film,
  Layers,
  LayoutTemplate,
  Monitor,
  Move,
  Palette,
  SlidersHorizontal,
  Type,
  Volume2,
  Wand2,
  Wrench,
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
  group: "core" | "strip" | "global";
}

export const PROPERTY_CATEGORIES: ReadonlyArray<CategoryDef> = [
  // Strip-core properties
  { id: "transform", label: "Transform", icon: Move, group: "core" },
  { id: "compositing", label: "Compositing", icon: Layers, group: "core" },
  { id: "timing", label: "Timing", icon: Clock, group: "core" },
  { id: "color", label: "Color", icon: Palette, group: "core" },
  { id: "modifiers", label: "Modifiers", icon: Wand2, group: "core" },
  // Strip-type-specific properties
  { id: "effect", label: "Effect Strip", icon: Blend, group: "strip" },
  { id: "text", label: "Text", icon: Type, group: "strip" },
  { id: "source", label: "Video", icon: Film, group: "strip" },
  { id: "template", label: "Template", icon: LayoutTemplate, group: "strip" },
  { id: "audio", label: "Audio", icon: Volume2, group: "strip" },
  // Scene / editor-wide settings
  { id: "scene", label: "Scene / Output", icon: Monitor, group: "global" },
  { id: "view", label: "View", icon: Eye, group: "global" },
  { id: "tool", label: "Tool", icon: Wrench, group: "global" },
  { id: "proxy", label: "Proxy / Cache", icon: Database, group: "global" },
];

const CORE_CATEGORIES = PROPERTY_CATEGORIES.filter(
  (category) => category.group === "core"
);
const STRIP_CATEGORIES = PROPERTY_CATEGORIES.filter(
  (category) => category.group === "strip"
);
const GLOBAL_CATEGORIES = PROPERTY_CATEGORIES.filter(
  (category) => category.group === "global"
);
const GLOBAL_CATEGORY_IDS = new Set<PropertiesCategory>(
  GLOBAL_CATEGORIES.map((category) => category.id)
);

/** The category the rail opens on when a strip is first selected. */
function primaryCategoryFor(clip: Clip | null): PropertiesCategory {
  if (!clip) return "scene";
  const match = PROPERTY_CATEGORIES.find(
    (category) =>
      category.group !== "global" &&
      isCategoryApplicable(category.id, clip)
  );
  return match?.id ?? "scene";
}

function isCategoryApplicable(
  category: PropertiesCategory,
  clip: Clip | null
): boolean {
  if (
    category === "scene" ||
    category === "view" ||
    category === "tool" ||
    category === "proxy"
  ) {
    return true;
  }
  if (!clip) return false;
  const stripType = stripTypeOf(clip);
  const visual = isVisualStrip(clip);
  switch (category) {
    case "transform":
    case "compositing":
    case "color":
      return visual;
    case "modifiers":
      return visual || stripType === "sound";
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
  // Bumped on every rail click so clicking the already-active icon re-expands
  // and re-scrolls its section instead of silently doing nothing.
  const [categoryNonce, setCategoryNonce] = useState(0);
  const manifest = useEditorStore((state) => state.manifest);
  const selectedClipIds = useEditorStore((state) => state.selectedClipIds);

  const selectedClip = useMemo<Clip | null>(() => {
    if (!manifest || selectedClipIds.length !== 1) return null;
    const id = selectedClipIds[0];
    return manifest.clips.find((clip) => clip.id === id) ?? null;
  }, [manifest, selectedClipIds]);

  // Keep the rail in sync with the selection. Selecting a different strip (or
  // clearing the selection) moves the rail to that strip's primary category, and
  // a category that no longer applies can never stay highlighted.
  const syncedClipId = useRef<string | null | undefined>(undefined);
  useEffect(() => {
    const clipId = selectedClip?.id ?? null;
    if (syncedClipId.current === clipId) return;
    syncedClipId.current = clipId;
    setActiveCategory((current) => {
      const keepCurrent =
        clipId !== null &&
        !GLOBAL_CATEGORY_IDS.has(current) &&
        isCategoryApplicable(current, selectedClip);
      return keepCurrent ? current : primaryCategoryFor(selectedClip);
    });
  }, [selectedClip]);

  const selectCategory = (category: PropertiesCategory) => {
    setActiveCategory(category);
    setCategoryNonce((value) => value + 1);
  };

  const renderCategoryButton = (category: CategoryDef) => {
    const Icon = category.icon;
    const applicable = isCategoryApplicable(category.id, selectedClip);
    const active = applicable && activeCategory === category.id;
    return (
      <button
        key={category.id}
        type="button"
        aria-label={category.label}
        aria-pressed={active}
        aria-disabled={!applicable}
        disabled={!applicable}
        data-applicable={applicable ? "true" : "false"}
        title={
          applicable
            ? category.label
            : `${category.label} — not available for this strip`
        }
        onClick={() => selectCategory(category.id)}
        className={[
          "relative flex h-[var(--control-md)] w-[var(--control-md)] shrink-0 items-center justify-center rounded-[4px] transition-colors focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-[var(--accent-blue)]",
          active
            ? "bg-[var(--accent-blue)] text-white"
            : "text-[var(--text-secondary)] hover:bg-[var(--bg-elevated)] hover:text-[var(--text-primary)]",
          !applicable
            ? "cursor-not-allowed opacity-35 hover:bg-transparent hover:text-[var(--text-secondary)]"
            : "",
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
          className="flex w-8 shrink-0 flex-col items-center gap-0.5 overflow-y-auto border-r py-1.5"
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
          <span
            role="separator"
            aria-orientation="horizontal"
            data-testid="property-categories-global-divider"
            className="my-1 h-px w-4 shrink-0"
            style={{ backgroundColor: "var(--border-subtle)" }}
          />
          {GLOBAL_CATEGORIES.map(renderCategoryButton)}
        </div>

        <div className="min-h-0 min-w-0 flex-1 overflow-hidden">
          <PropertiesInspector
            hidePanelTitle
            activeCategory={activeCategory}
            categoryRequestNonce={categoryNonce}
            focusRequest={focusRequest}
            className="h-full"
          />
        </div>
      </div>
    </div>
  );
}

export default RightStudioPanel;
