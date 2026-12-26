import { useEffect, useRef, useState } from "react";
import type {
  KeyboardEvent as ReactKeyboardEvent,
  MouseEvent as ReactMouseEvent,
} from "react";
import { X } from "lucide-react";
import type { Marker } from "../../types/project";

export interface MarkerFlagProps {
  marker: Marker;
  zoom: number;
  active: boolean;
  editing?: boolean;
  onSeek: (time: number) => void;
  onRename?: (id: string, name: string) => void;
  onDelete?: (id: string) => void;
  onEditComplete?: () => void;
}

export function MarkerFlag({
  marker,
  zoom,
  active,
  editing = false,
  onSeek,
  onRename,
  onDelete,
  onEditComplete,
}: MarkerFlagProps) {
  const [isEditing, setIsEditing] = useState(editing);
  const [draft, setDraft] = useState(marker.name);
  const inputRef = useRef<HTMLInputElement | null>(null);

  useEffect(() => {
    if (editing) {
      setDraft(marker.name);
      setIsEditing(true);
    }
  }, [editing, marker.name]);

  useEffect(() => {
    if (!isEditing) return;
    const input = inputRef.current;
    if (input) {
      input.focus();
      input.select();
    }
  }, [isEditing]);

  const commitRename = () => {
    const trimmed = draft.trim();
    if (trimmed.length > 0 && trimmed !== marker.name) {
      onRename?.(marker.id, trimmed);
    }
    setIsEditing(false);
    onEditComplete?.();
  };

  const cancelRename = () => {
    setDraft(marker.name);
    setIsEditing(false);
    onEditComplete?.();
  };

  const handleMouseDown = (event: ReactMouseEvent) => {
    event.stopPropagation();
  };

  const handleClick = (event: ReactMouseEvent) => {
    event.stopPropagation();
    if (isEditing) return;
    onSeek(marker.time);
  };

  const handleDoubleClick = (event: ReactMouseEvent) => {
    event.stopPropagation();
    setDraft(marker.name);
    setIsEditing(true);
  };

  const handleInputKeyDown = (event: ReactKeyboardEvent<HTMLInputElement>) => {
    event.stopPropagation();
    if (event.key === "Enter") {
      event.preventDefault();
      commitRename();
    } else if (event.key === "Escape") {
      event.preventDefault();
      cancelRename();
    }
  };

  const leftPx = marker.time * zoom;
  const accentColor = active ? "var(--accent-amber)" : "var(--accent-blue)";

  return (
    <div
      data-testid={`marker-flag-${marker.id}`}
      data-marker-id={marker.id}
      data-active={active ? "true" : "false"}
      className="group absolute top-0 bottom-0 z-[15] flex flex-col items-start"
      style={{ left: leftPx }}
      onMouseDown={handleMouseDown}
    >
      <div
        aria-hidden="true"
        className="pointer-events-none absolute top-0 bottom-0 left-0 w-px"
        style={{ backgroundColor: accentColor, opacity: active ? 1 : 0.7 }}
      />

      <div
        role="button"
        tabIndex={0}
        aria-label={`Marker ${marker.name}`}
        title={`${marker.name} (${marker.time.toFixed(2)}s)`}
        onClick={handleClick}
        onDoubleClick={handleDoubleClick}
        onKeyDown={(event) => {
          if (isEditing) return;
          if (event.key === "Enter" || event.key === " ") {
            event.preventDefault();
            event.stopPropagation();
            onSeek(marker.time);
          }
        }}
        className="relative flex h-4 max-w-[140px] cursor-pointer items-center gap-1 rounded-r-[3px] border px-1 text-[11px] font-medium leading-none shadow-sm transition-colors"
        style={{
          backgroundColor: active
            ? "color-mix(in srgb, var(--accent-amber) 24%, var(--bg-panel))"
            : "color-mix(in srgb, var(--accent-blue) 20%, var(--bg-panel))",
          borderColor: accentColor,
          color: active ? "var(--accent-amber)" : "var(--text-primary)",
        }}
      >
        <span
          aria-hidden="true"
          className="h-1.5 w-1.5 shrink-0 rotate-45"
          style={{ backgroundColor: accentColor }}
        />

        {isEditing ? (
          <input
            ref={inputRef}
            type="text"
            aria-label={`Rename marker ${marker.name}`}
            data-testid={`marker-rename-input-${marker.id}`}
            value={draft}
            onChange={(event) => setDraft(event.target.value)}
            onBlur={commitRename}
            onKeyDown={handleInputKeyDown}
            onClick={(event) => event.stopPropagation()}
            onMouseDown={(event) => event.stopPropagation()}
            className="h-3.5 w-20 rounded-[2px] border px-1 text-[11px] focus-visible:outline-none"
            style={{
              backgroundColor: "var(--bg-canvas)",
              borderColor: "var(--accent-amber)",
              color: "var(--text-primary)",
            }}
          />
        ) : (
          <span className="truncate">{marker.name}</span>
        )}

        {onDelete && !isEditing ? (
          <button
            type="button"
            aria-label={`Delete marker ${marker.name}`}
            title={`Delete ${marker.name}`}
            data-testid={`marker-delete-${marker.id}`}
            onMouseDown={(event) => event.stopPropagation()}
            onClick={(event) => {
              event.stopPropagation();
              onDelete(marker.id);
            }}
            className="flex h-3 w-3 shrink-0 items-center justify-center rounded-[2px] opacity-0 transition-opacity hover:bg-[var(--bg-elevated)] focus:opacity-100 group-hover:opacity-100"
            style={{ color: "var(--text-secondary)" }}
          >
            <X size={12} aria-hidden="true" />
          </button>
        ) : null}
      </div>
    </div>
  );
}

export default MarkerFlag;
