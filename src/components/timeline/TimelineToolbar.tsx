import {
  Copy,
  Flag,
  Magnet,
  Maximize2,
  Minus,
  MousePointer2,
  Plus,
  Scissors,
  SplitSquareHorizontal,
  Trash2,
} from "lucide-react";
import {
  MAX_ZOOM,
  MIN_ZOOM,
  useEditorStore,
} from "../../store/useEditorStore";
import type { StripColorTag } from "../../types/project";
import { SnapPopover } from "./SnapPopover";

export const COLOR_TAG_META: Record<
  StripColorTag,
  { label: string; colorVar: string }
> = {
  none: { label: "None", colorVar: "var(--border-strong)" },
  red: { label: "Red", colorVar: "var(--accent-crimson)" },
  orange: { label: "Orange", colorVar: "var(--track-bcut)" },
  yellow: { label: "Yellow", colorVar: "var(--accent-warning)" },
  green: { label: "Green", colorVar: "var(--accent-success)" },
  teal: { label: "Teal", colorVar: "#94E2D5" },
  blue: { label: "Blue", colorVar: "var(--track-motion)" },
  indigo: { label: "Indigo", colorVar: "#B4BEFE" },
  purple: { label: "Purple", colorVar: "var(--track-voice)" },
  pink: { label: "Pink", colorVar: "var(--accent-crimson-soft)" },
};

export interface TimelineToolbarProps {
  onOpenSpeech?: () => void;
  onOpenTemplates?: () => void;
  onRequestRenameMarker?: (markerId: string) => void;
  viewportWidth?: number;
  className?: string;
}

const toolButtonBase =
  "inline-flex h-7 items-center gap-1 rounded-[var(--radius-sm)] px-2 text-[11px] font-medium transition-all disabled:cursor-not-allowed disabled:opacity-40";

export function TimelineToolbar({
  viewportWidth = 1000,
  className,
}: TimelineToolbarProps) {
  const manifest = useEditorStore((s) => s.manifest);
  const selectedClipIds = useEditorStore((s) => s.selectedClipIds);
  const toolMode = useEditorStore((s) => s.toolMode);
  const setToolMode = useEditorStore((s) => s.setToolMode);
  const magnetEnabled = useEditorStore((s) => s.magnetEnabled);
  const toggleMagnet = useEditorStore((s) => s.toggleMagnet);
  const zoom = useEditorStore((s) => s.zoom);
  const setZoom = useEditorStore((s) => s.setZoom);
  const zoomIn = useEditorStore((s) => s.zoomIn);
  const zoomOut = useEditorStore((s) => s.zoomOut);
  const zoomFit = useEditorStore((s) => s.zoomFit);
  const splitAtPlayhead = useEditorStore((s) => s.splitAtPlayhead);
  const duplicateSelected = useEditorStore((s) => s.duplicateSelected);
  const deleteSelected = useEditorStore((s) => s.deleteSelected);
  const rippleDeleteSelected = useEditorStore((s) => s.rippleDeleteSelected);
  const addMarker = useEditorStore((s) => s.addMarker);

  const hasSelection = selectedClipIds.length > 0;
  const isSelectTool = toolMode === "select";
  const isRazorTool = toolMode === "split" || toolMode === "blade";

  return (
    <div
      data-testid="timeline-toolbar"
      role="toolbar"
      aria-label="Timeline tools"
      className={`glass-header flex shrink-0 flex-wrap items-center justify-between gap-2 px-2.5 py-1.5 ${
        className ?? ""
      }`}
    >
      {/* Left: Tool modes & core NLE clip actions */}
      <div className="flex flex-wrap items-center gap-1">
        {/* Select / Razor mode toggle */}
        <div
          role="group"
          aria-label="Edit tool"
          className="flex items-center gap-0.5 rounded-[var(--radius-sm)] border p-0.5"
          style={{
            backgroundColor: "rgba(17, 17, 27, 0.55)",
            borderColor: "var(--border-subtle)",
          }}
        >
          <button
            type="button"
            aria-label="Select tool"
            aria-pressed={isSelectTool}
            title="Select & Trim tool (V)"
            onClick={() => setToolMode("select")}
            className={[
              "inline-flex h-6 items-center gap-1 rounded-[4px] px-2 text-[11px] font-semibold transition-all",
              isSelectTool
                ? "glass-pill-active"
                : "text-[var(--text-secondary)] hover:text-[var(--text-primary)]",
            ].join(" ")}
          >
            <MousePointer2 className="h-3 w-3" aria-hidden="true" />
            <span>Select</span>
          </button>
          <button
            type="button"
            aria-label="Razor tool"
            aria-pressed={isRazorTool}
            title="Razor / Blade tool (C)"
            onClick={() => setToolMode("split")}
            className={[
              "inline-flex h-6 items-center gap-1 rounded-[4px] px-2 text-[11px] font-semibold transition-all",
              isRazorTool
                ? "glass-pill-active"
                : "text-[var(--text-secondary)] hover:text-[var(--text-primary)]",
            ].join(" ")}
          >
            <Scissors className="h-3 w-3" aria-hidden="true" />
            <span>Razor</span>
          </button>
        </div>

        <span
          aria-hidden="true"
          className="mx-0.5 h-4 w-px"
          style={{ backgroundColor: "var(--border-subtle)" }}
        />

        {/* 1-click Split at Playhead */}
        <button
          type="button"
          disabled={!manifest}
          aria-label="Split at Playhead"
          title="Split clip(s) at playhead (S)"
          onClick={() => splitAtPlayhead()}
          className={`${toolButtonBase} glass-pill text-[var(--text-primary)]`}
        >
          <SplitSquareHorizontal
            className="h-3.5 w-3.5"
            style={{ color: "var(--accent-crimson-soft)" }}
            aria-hidden="true"
          />
          <span>Split</span>
        </button>

        {/* Duplicate */}
        <button
          type="button"
          disabled={!manifest || !hasSelection}
          aria-label="Duplicate"
          title="Duplicate selected clips (Ctrl+D)"
          onClick={() => duplicateSelected()}
          className={`${toolButtonBase} glass-pill text-[var(--text-secondary)] hover:text-[var(--text-primary)]`}
        >
          <Copy className="h-3.5 w-3.5" aria-hidden="true" />
          <span className="hidden lg:inline">Duplicate</span>
        </button>

        {/* Delete */}
        <button
          type="button"
          disabled={!manifest || !hasSelection}
          aria-label="Delete"
          title="Delete selected clips (Del)"
          onClick={() => deleteSelected()}
          className={`${toolButtonBase} glass-pill text-[var(--text-secondary)] hover:text-[var(--text-primary)]`}
        >
          <Trash2 className="h-3.5 w-3.5" aria-hidden="true" />
          <span className="hidden xl:inline">Delete</span>
        </button>

        {/* Ripple Delete */}
        <button
          type="button"
          disabled={!manifest || !hasSelection}
          aria-label="Ripple Delete"
          title="Ripple delete selected clips and close gap (Shift+Del)"
          onClick={() => rippleDeleteSelected()}
          className={`${toolButtonBase} glass-pill text-[var(--accent-crimson-soft)] hover:text-white`}
        >
          <Trash2 className="h-3.5 w-3.5" aria-hidden="true" />
          <span>Ripple Del</span>
        </button>

        <span
          aria-hidden="true"
          className="mx-0.5 h-4 w-px"
          style={{ backgroundColor: "var(--border-subtle)" }}
        />

        {/* Magnet Snap + Snap Popover */}
        <div className="flex items-center gap-0.5">
          <button
            type="button"
            aria-label="Magnet snap"
            aria-pressed={magnetEnabled}
            title={
              magnetEnabled
                ? "Disable magnetic snapping (N)"
                : "Enable magnetic snapping (N)"
            }
            onClick={() => toggleMagnet()}
            className={[
              toolButtonBase,
              magnetEnabled
                ? "glass-pill-active"
                : "glass-pill text-[var(--text-secondary)] hover:text-[var(--text-primary)]",
            ].join(" ")}
          >
            <Magnet className="h-3.5 w-3.5" aria-hidden="true" />
            <span className="hidden md:inline">Snap</span>
          </button>
          <SnapPopover />
        </div>

        {/* Add Marker */}
        <button
          type="button"
          disabled={!manifest}
          aria-label="Add Marker"
          title="Add marker at playhead (M)"
          onClick={() => addMarker()}
          className={`${toolButtonBase} glass-pill text-[var(--text-secondary)] hover:text-[var(--text-primary)]`}
        >
          <Flag className="h-3.5 w-3.5" aria-hidden="true" />
          <span className="hidden md:inline">Marker</span>
        </button>
      </div>

      {/* Right: Timeline Zoom Slider + Fit */}
      <div className="flex shrink-0 items-center gap-1.5">
        <button
          type="button"
          aria-label="Zoom out"
          title="Zoom out (-)"
          onClick={() => zoomOut()}
          className="glass-pill flex h-6 w-6 items-center justify-center rounded-[var(--radius-sm)] text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
        >
          <Minus className="h-3 w-3" aria-hidden="true" />
        </button>
        <input
          type="range"
          min={MIN_ZOOM}
          max={MAX_ZOOM}
          step={2}
          value={Math.round(zoom)}
          aria-label="Timeline zoom"
          title={`Timeline zoom: ${Math.round(zoom)} px/s`}
          onChange={(e) => setZoom(Number(e.target.value))}
          className="h-1 w-24 cursor-pointer"
          style={{ accentColor: "var(--accent-crimson)" }}
        />
        <button
          type="button"
          aria-label="Zoom in"
          title="Zoom in (+)"
          onClick={() => zoomIn()}
          className="glass-pill flex h-6 w-6 items-center justify-center rounded-[var(--radius-sm)] text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
        >
          <Plus className="h-3 w-3" aria-hidden="true" />
        </button>
        <button
          type="button"
          aria-label="Fit timeline"
          title="Fit entire timeline (Shift+Z)"
          onClick={() => zoomFit(viewportWidth)}
          className="glass-pill inline-flex h-6 items-center gap-1 rounded-[var(--radius-sm)] px-2 text-[11px] font-medium text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
        >
          <Maximize2 className="h-3 w-3" aria-hidden="true" />
          <span>Fit</span>
        </button>
      </div>
    </div>
  );
}

export default TimelineToolbar;
