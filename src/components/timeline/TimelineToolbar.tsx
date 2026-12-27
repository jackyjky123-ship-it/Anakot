import {
  BoxSelect,
  Copy,
  Flag,
  Magnet,
  Maximize2,
  Minus,
  MousePointer2,
  Plus,
  Scissors,
  Search,
  SlidersHorizontal,
  SplitSquareHorizontal,
  Trash2,
  X,
} from "lucide-react";
import {
  MAX_ZOOM,
  MIN_ZOOM,
  useEditorStore,
} from "../../store/useEditorStore";
import type { StripColorTag } from "../../types/project";
import { formatTimecode } from "../preview/TransportBar";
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
  teal: { label: "Teal", colorVar: "#5da08c" },
  blue: { label: "Blue", colorVar: "var(--track-motion)" },
  indigo: { label: "Indigo", colorVar: "#818cf8" },
  purple: { label: "Purple", colorVar: "var(--track-voice)" },
  pink: { label: "Pink", colorVar: "var(--accent-crimson-soft)" },
};

export interface TimelineToolbarProps {
  onOpenSpeech?: () => void;
  onOpenTemplates?: () => void;
  onRequestRenameMarker?: (markerId: string) => void;
  viewportWidth?: number;
  trackFilter?: string;
  onTrackFilterChange?: (next: string) => void;
  showModes?: boolean;
  onToggleModes?: () => void;
  className?: string;
}

const toolButtonBase =
  "inline-flex h-6 items-center gap-1 rounded-[var(--radius-sm)] border px-2 text-[11px] font-medium transition-colors disabled:cursor-not-allowed disabled:opacity-35";

const flatToolIdle =
  "border-transparent text-[var(--text-secondary)] hover:border-[var(--border-subtle)] hover:bg-[var(--bg-surface)] hover:text-[var(--text-primary)]";

export function TimelineToolbar({
  viewportWidth = 1000,
  trackFilter,
  onTrackFilterChange,
  showModes = false,
  onToggleModes,
  className,
}: TimelineToolbarProps) {
  const manifest = useEditorStore((s) => s.manifest);
  const currentTime = useEditorStore((s) => s.currentTime);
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
  const isBoxSelectTool = toolMode === "box_select";
  const fps =
    manifest && Number.isFinite(manifest.fps) && manifest.fps > 0
      ? manifest.fps
      : 30;
  const currentFrame = Math.max(0, Math.floor(currentTime * fps + 1e-6));

  return (
    <div
      data-testid="timeline-toolbar"
      role="toolbar"
      aria-label="Timeline tools"
      className={`glass-header flex shrink-0 flex-wrap items-center justify-between gap-2 px-2 py-1 ${
        className ?? ""
      }`}
    >
      {/* Left: Authoritative Timecode + Tool modes & core NLE actions */}
      <div className="flex flex-wrap items-center gap-1">
        <div
          className="mr-0.5 flex items-baseline gap-1.5 rounded-[var(--radius-sm)] border px-2 py-0.5"
          style={{
            backgroundColor: "var(--bg-sunken)",
            borderColor: "var(--border-subtle)",
          }}
        >
          <span
            data-testid="timeline-timecode"
            className="font-mono text-[12px] font-semibold tabular-nums"
            style={{ color: "var(--accent-crimson-soft)" }}
          >
            {formatTimecode(currentTime, fps)}
          </span>
          <span
            className="hidden font-mono text-[10px] tabular-nums xl:inline"
            style={{ color: "var(--text-muted)" }}
          >
            {String(currentFrame).padStart(4, "0")}f · {fps}fps
          </span>
        </div>

        <span
          aria-hidden="true"
          className="mx-0.5 h-3.5 w-px"
          style={{ backgroundColor: "var(--border-subtle)" }}
        />

        {/* Select / Razor mode toggle */}
        <div
          role="group"
          aria-label="Edit tool"
          className="flex items-center gap-0.5 rounded-[var(--radius-sm)] border p-0.5"
          style={{
            backgroundColor: "var(--bg-sunken)",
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
              "inline-flex h-5 items-center gap-1 rounded-[2px] px-1.5 text-[10.5px] font-medium transition-colors",
              isSelectTool
                ? "glass-pill-active"
                : "text-[var(--text-muted)] hover:text-[var(--text-primary)]",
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
              "inline-flex h-5 items-center gap-1 rounded-[2px] px-1.5 text-[10.5px] font-medium transition-colors",
              isRazorTool
                ? "glass-pill-active"
                : "text-[var(--text-muted)] hover:text-[var(--text-primary)]",
            ].join(" ")}
          >
            <Scissors className="h-3 w-3" aria-hidden="true" />
            <span>Razor</span>
          </button>
          <button
            type="button"
            aria-label="Select Object tool"
            aria-pressed={isBoxSelectTool}
            title="Select Object marquee tool (O)"
            onClick={() => setToolMode("box_select")}
            className={[
              "inline-flex h-5 items-center gap-1 rounded-[2px] px-1.5 text-[10.5px] font-medium transition-colors",
              isBoxSelectTool
                ? "glass-pill-active"
                : "text-[var(--text-muted)] hover:text-[var(--text-primary)]",
            ].join(" ")}
          >
            <BoxSelect className="h-3 w-3" aria-hidden="true" />
            <span>Select Object</span>
          </button>
        </div>

        <span
          aria-hidden="true"
          className="mx-0.5 h-3.5 w-px"
          style={{ backgroundColor: "var(--border-subtle)" }}
        />

        {/* 1-click Split at Playhead */}
        <button
          type="button"
          disabled={!manifest}
          aria-label="Split at Playhead"
          title="Split clip(s) at playhead (S)"
          onClick={() => splitAtPlayhead()}
          className={`${toolButtonBase} ${flatToolIdle} text-[var(--text-primary)]`}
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
          className={`${toolButtonBase} ${flatToolIdle}`}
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
          className={`${toolButtonBase} ${flatToolIdle}`}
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
          className={`${toolButtonBase} border-transparent text-[var(--accent-crimson-soft)] hover:border-[var(--border-crimson)] hover:bg-[rgba(217,38,75,0.12)] hover:text-white`}
        >
          <Trash2 className="h-3.5 w-3.5" aria-hidden="true" />
          <span>Ripple Del</span>
        </button>

        <span
          aria-hidden="true"
          className="mx-0.5 h-3.5 w-px"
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
              magnetEnabled ? "glass-pill-active" : flatToolIdle,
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
          className={`${toolButtonBase} ${flatToolIdle}`}
        >
          <Flag className="h-3.5 w-3.5" aria-hidden="true" />
          <span className="hidden md:inline">Marker</span>
        </button>
      </div>

      {/* Right: Track Filter + Modes Toggle + Timeline Zoom */}
      <div className="flex shrink-0 items-center gap-1.5">
        {onTrackFilterChange ? (
          <div className="relative hidden items-center md:flex">
            <Search
              className="pointer-events-none absolute left-1.5 h-3 w-3"
              style={{ color: "var(--text-muted)" }}
              aria-hidden="true"
            />
            <input
              type="text"
              value={trackFilter ?? ""}
              onChange={(e) => onTrackFilterChange(e.target.value)}
              aria-label="Filter tracks"
              placeholder="Filter tracks…"
              className="h-6 w-36 rounded-[var(--radius-sm)] border pl-6 pr-5 text-[11px] outline-none transition-colors focus:border-[var(--accent-crimson)]"
              style={{
                backgroundColor: "var(--bg-sunken)",
                borderColor: "var(--border-subtle)",
                color: "var(--text-primary)",
              }}
            />
            {trackFilter ? (
              <button
                type="button"
                aria-label="Clear track filter"
                onClick={() => onTrackFilterChange("")}
                className="absolute right-1 flex h-4 w-4 items-center justify-center rounded-[2px] text-[var(--text-muted)] hover:text-[var(--text-primary)]"
              >
                <X className="h-2.5 w-2.5" aria-hidden="true" />
              </button>
            ) : null}
          </div>
        ) : null}

        {onToggleModes ? (
          <button
            type="button"
            aria-label="Toggle track modes column"
            aria-pressed={showModes}
            title={
              showModes
                ? "Hide inline track Modes column"
                : "Show inline track Modes column"
            }
            onClick={onToggleModes}
            className={[
              toolButtonBase,
              showModes ? "glass-pill-active" : flatToolIdle,
            ].join(" ")}
          >
            <SlidersHorizontal className="h-3 w-3" aria-hidden="true" />
            <span className="hidden sm:inline">Modes</span>
          </button>
        ) : null}

        <div className="flex items-center gap-1">
          <button
            type="button"
            aria-label="Zoom out"
            title="Zoom out (-)"
            onClick={() => zoomOut()}
            className="flex h-6 w-6 items-center justify-center rounded-[var(--radius-sm)] border border-transparent text-[var(--text-secondary)] transition-colors hover:border-[var(--border-subtle)] hover:bg-[var(--bg-surface)] hover:text-[var(--text-primary)]"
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
            className="studio-slider w-20"
          />
          <button
            type="button"
            aria-label="Zoom in"
            title="Zoom in (+)"
            onClick={() => zoomIn()}
            className="flex h-6 w-6 items-center justify-center rounded-[var(--radius-sm)] border border-transparent text-[var(--text-secondary)] transition-colors hover:border-[var(--border-subtle)] hover:bg-[var(--bg-surface)] hover:text-[var(--text-primary)]"
          >
            <Plus className="h-3 w-3" aria-hidden="true" />
          </button>
          <button
            type="button"
            aria-label="Fit timeline"
            title="Fit entire timeline (Shift+Z)"
            onClick={() => zoomFit(viewportWidth)}
            className="glass-pill inline-flex h-6 items-center gap-1 rounded-[var(--radius-sm)] px-1.5 text-[10.5px] font-medium text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
          >
            <Maximize2 className="h-3 w-3" aria-hidden="true" />
            <span>Fit</span>
          </button>
        </div>
      </div>
    </div>
  );
}

export default TimelineToolbar;
