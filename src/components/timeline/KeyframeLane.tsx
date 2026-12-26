import { useState } from "react";
import { Diamond, X } from "lucide-react";
import type {
  KeyboardEvent as ReactKeyboardEvent,
  MouseEvent as ReactMouseEvent,
} from "react";
import { resolveClipStateAtTime } from "../../engine/keyframes";
import { useEditorStore } from "../../store/useEditorStore";
import type {
  Clip,
  Keyframe,
  KeyframableProperty,
} from "../../types/project";

export const KEYFRAME_LANE_ROW_HEIGHT = 26;

/** List the clip properties that currently have keyframes, in stable order. */
export function getKeyframedProperties(clip: Clip): KeyframableProperty[] {
  if (!clip.keyframes) return [];
  return (Object.keys(clip.keyframes) as KeyframableProperty[]).filter(
    (property) => {
      const frames = clip.keyframes?.[property];
      return Array.isArray(frames) && frames.length > 0;
    }
  );
}

/** Pixel height needed to show every property lane for a clip. */
export function getKeyframeLaneHeight(clip: Clip): number {
  const count = getKeyframedProperties(clip).length;
  return count > 0 ? count * KEYFRAME_LANE_ROW_HEIGHT + 4 : 0;
}

/** Current evaluated value of a keyframable property at a clip-local time. */
export function evaluatePropertyValueAtTime(
  clip: Clip,
  property: KeyframableProperty,
  localTime: number
): number {
  const resolved = resolveClipStateAtTime(clip, localTime);
  switch (property) {
    case "x":
      return resolved.transform.x;
    case "y":
      return resolved.transform.y;
    case "scale":
      return resolved.transform.scale;
    case "rotation":
      return resolved.transform.rotation;
    case "opacity":
      return resolved.transform.opacity;
    case "volume":
      return resolved.volume;
    default: {
      if (property.startsWith("prop.")) {
        const key = property.slice("prop.".length);
        const value = resolved.props[key];
        if (typeof value === "number" && Number.isFinite(value)) return value;
        if (typeof value === "boolean") return value ? 1 : 0;
        if (typeof value === "string") {
          const parsed = Number(value);
          if (Number.isFinite(parsed)) return parsed;
        }
        return 0;
      }
      return 0;
    }
  }
}

export interface KeyframeLaneProps {
  clip: Clip;
  property: KeyframableProperty;
  zoom: number;
  keyframes: Keyframe[];
  disabled?: boolean;
}

export function KeyframeLane({
  clip,
  property,
  zoom,
  keyframes,
  disabled = false,
}: KeyframeLaneProps) {
  const selectedKeyframe = useEditorStore((s) => s.selectedKeyframe);
  const selectKeyframe = useEditorStore((s) => s.selectKeyframe);
  const addKeyframeForProperty = useEditorStore(
    (s) => s.addKeyframeForProperty
  );
  const retimeKeyframe = useEditorStore((s) => s.retimeKeyframe);
  const removeSelectedKeyframe = useEditorStore(
    (s) => s.removeSelectedKeyframe
  );

  const [dragPreview, setDragPreview] = useState<{
    id: string;
    time: number;
  } | null>(null);

  const safeZoom = Number.isFinite(zoom) && zoom > 0 ? zoom : 60;
  const selectedId =
    selectedKeyframe &&
    selectedKeyframe.clipId === clip.id &&
    selectedKeyframe.property === property
      ? selectedKeyframe.keyframeId
      : null;

  const handleDiamondMouseDown = (
    keyframe: Keyframe,
    e: ReactMouseEvent<HTMLButtonElement>
  ) => {
    if (disabled || e.button !== 0) return;
    e.stopPropagation();
    e.preventDefault();
    selectKeyframe(clip.id, property, keyframe.id);

    const startX = e.clientX;
    const originalTime = keyframe.time;
    let finalTime = originalTime;
    let moved = false;

    setDragPreview({ id: keyframe.id, time: originalTime });

    const handleMove = (ev: MouseEvent) => {
      const delta = (ev.clientX - startX) / safeZoom;
      const next = Math.min(
        clip.duration,
        Math.max(0, originalTime + delta)
      );
      if (Math.abs(next - originalTime) > 1e-9) moved = true;
      finalTime = next;
      setDragPreview({ id: keyframe.id, time: next });
    };
    const handleUp = () => {
      window.removeEventListener("mousemove", handleMove);
      window.removeEventListener("mouseup", handleUp);
      setDragPreview(null);
      if (moved && Math.abs(finalTime - originalTime) > 1e-9) {
        retimeKeyframe(clip.id, property, keyframe.id, finalTime);
      }
    };

    window.addEventListener("mousemove", handleMove);
    window.addEventListener("mouseup", handleUp);
  };

  const handleLaneDoubleClick = (e: ReactMouseEvent<HTMLDivElement>) => {
    if (disabled) return;
    e.stopPropagation();
    e.preventDefault();
    const rect = e.currentTarget.getBoundingClientRect();
    const localTime = Math.min(
      clip.duration,
      Math.max(0, (e.clientX - rect.left) / safeZoom)
    );
    const value = evaluatePropertyValueAtTime(clip, property, localTime);
    const created = addKeyframeForProperty(clip.id, property, {
      time: localTime,
      value,
      easing: "linear",
    });
    if (created) {
      selectKeyframe(clip.id, property, created.id);
    }
  };

  const handleKeyDown = (e: ReactKeyboardEvent<HTMLDivElement>) => {
    if (e.key !== "Delete" && e.key !== "Backspace") return;
    if (disabled) return;
    const selected = useEditorStore.getState().selectedKeyframe;
    if (
      selected &&
      selected.clipId === clip.id &&
      selected.property === property
    ) {
      e.preventDefault();
      e.stopPropagation();
      removeSelectedKeyframe();
    }
  };

  return (
    <div
      className="relative select-none"
      data-property={property}
      style={{
        height: KEYFRAME_LANE_ROW_HEIGHT,
        backgroundColor: "var(--bg-canvas)",
        borderTop: "1px solid var(--border-subtle)",
      }}
      onKeyDown={handleKeyDown}
    >
      <div
        className="pointer-events-none absolute left-1.5 top-0 z-10 flex items-center gap-1 text-[10px] font-medium leading-[12px]"
        style={{ color: "var(--text-muted)", height: 12 }}
      >
        <span className="truncate capitalize">
          {property.startsWith("prop.") ? property.slice(5) : property}
        </span>
        <span
          className="font-mono tabular-nums"
          style={{ color: "var(--text-secondary)" }}
        >
          {keyframes.length}
        </span>
      </div>

      {selectedId && !disabled && (
        <button
          type="button"
          aria-label={`Delete selected keyframe ${property}`}
          title="Delete selected keyframe (Del)"
          className="absolute right-0.5 top-0 z-20 flex h-4 w-4 items-center justify-center rounded-[2px] text-[10px] leading-none transition-colors hover:bg-[var(--bg-elevated)] hover:text-[var(--text-primary)]"
          style={{ color: "var(--text-muted)" }}
          onMouseDown={(e) => e.stopPropagation()}
          onClick={(e) => {
            e.stopPropagation();
            removeSelectedKeyframe();
          }}
        >
          <X size={11} aria-hidden="true" />
        </button>
      )}

      <div
        role="group"
        tabIndex={0}
        aria-label={`Keyframe lane ${property}`}
        data-testid={`keyframe-lane-${clip.id}-${property}`}
        className="absolute bottom-0 left-0 right-0 top-[11px] cursor-copy focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-inset focus-visible:ring-[var(--accent-crimson)]"
        style={{
          backgroundImage:
            "linear-gradient(to right, rgba(255, 255, 255, 0.03) 1px, transparent 1px)",
          backgroundSize: `${Math.max(8, safeZoom)}px 100%`,
        }}
        onMouseDown={(e) => e.stopPropagation()}
        onClick={(e) => e.stopPropagation()}
        onDoubleClick={handleLaneDoubleClick}
      >
        <div
          className="pointer-events-none absolute left-0 right-0 top-1/2 h-px"
          style={{ backgroundColor: "var(--border-subtle)" }}
        />

        {keyframes.map((keyframe) => {
          const time =
            dragPreview && dragPreview.id === keyframe.id
              ? dragPreview.time
              : keyframe.time;
          const isSelected = selectedId === keyframe.id;
          return (
            <button
              key={keyframe.id}
              type="button"
              data-keyframe-id={keyframe.id}
              data-property={property}
              data-testid={`keyframe-${clip.id}-${keyframe.id}`}
              aria-label={`Keyframe ${property} ${keyframe.id}`}
              aria-pressed={isSelected}
              title={`${property} @ ${keyframe.time.toFixed(
                2
              )}s = ${keyframe.value}`}
              disabled={disabled}
              onMouseDown={(e) => handleDiamondMouseDown(keyframe, e)}
              onClick={(e) => {
                e.stopPropagation();
                if (!disabled) selectKeyframe(clip.id, property, keyframe.id);
              }}
              className="group absolute top-1/2 z-10 flex h-5 w-5 -translate-x-1/2 -translate-y-1/2 items-center justify-center rounded-[2px] leading-none focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-[var(--accent-crimson)]"
              style={{
                left: time * safeZoom,
                color: isSelected
                  ? "var(--accent-crimson)"
                  : "var(--accent-amber)",
              }}
            >
              <span
                aria-hidden="true"
                className="flex h-3.5 w-3.5 items-center justify-center rounded-[2px] transition-transform group-hover:scale-125"
              >
                <Diamond
                  size={10}
                  aria-hidden="true"
                  fill={isSelected ? "var(--accent-crimson)" : "var(--accent-amber)"}
                />
              </span>
            </button>
          );
        })}
      </div>
    </div>
  );
}

export default KeyframeLane;
