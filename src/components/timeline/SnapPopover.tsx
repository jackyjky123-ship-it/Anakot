import { useEffect, useRef, useState } from "react";
import { ChevronDown } from "lucide-react";
import {
  useEditorStore,
  type SnapSettings,
} from "../../store/useEditorStore";

export interface SnapPopoverProps {
  className?: string;
}

const SNAP_OPTIONS: ReadonlyArray<{
  key: keyof SnapSettings;
  label: string;
}> = [
  { key: "snapToMarkers", label: "Snap to Markers" },
  { key: "snapToCurrentFrame", label: "Snap to Current Frame" },
  { key: "ignoreMuted", label: "Ignore Muted Strips" },
];

export function SnapPopover({ className = "" }: SnapPopoverProps) {
  const [open, setOpen] = useState(false);
  const snapSettings = useEditorStore((s) => s.snapSettings);
  const setSnapSetting = useEditorStore((s) => s.setSnapSetting);
  const containerRef = useRef<HTMLDivElement | null>(null);
  const triggerRef = useRef<HTMLButtonElement | null>(null);

  useEffect(() => {
    if (!open) return;

    const handleMouseDown = (event: MouseEvent) => {
      const container = containerRef.current;
      if (
        container &&
        event.target instanceof Node &&
        container.contains(event.target)
      ) {
        return;
      }
      setOpen(false);
    };

    const handleKeyDown = (event: KeyboardEvent) => {
      event.stopPropagation();
      if (event.key === "Escape") {
        event.preventDefault();
        setOpen(false);
        triggerRef.current?.focus();
      }
    };

    document.addEventListener("mousedown", handleMouseDown);
    document.addEventListener("keydown", handleKeyDown);
    return () => {
      document.removeEventListener("mousedown", handleMouseDown);
      document.removeEventListener("keydown", handleKeyDown);
    };
  }, [open]);

  return (
    <div ref={containerRef} className={`relative ${className}`}>
      <button
        ref={triggerRef}
        type="button"
        aria-label="Snap settings"
        title="Snapping options"
        aria-haspopup="dialog"
        aria-expanded={open}
        data-testid="snap-popover-trigger"
        onClick={() => setOpen((value) => !value)}
        className={[
          "inline-flex h-[var(--control-sm)] w-[var(--control-sm)] shrink-0 items-center justify-center rounded-[4px] border transition-colors hover:bg-[var(--bg-elevated)] hover:text-[var(--text-primary)]",
          open
            ? "border-[var(--border-strong)] bg-[var(--bg-elevated)] text-[var(--text-primary)]"
            : "border-[var(--border-subtle)] bg-[var(--bg-panel)] text-[var(--text-secondary)]",
        ].join(" ")}
      >
        <ChevronDown className="h-3 w-3" aria-hidden="true" />
      </button>

      {open ? (
        <div
          role="dialog"
          aria-label="Snapping options"
          data-testid="snap-popover"
          className="absolute right-0 top-full z-50 mt-1 w-52 rounded-[6px] border p-2 shadow-xl"
          style={{
            backgroundColor: "var(--bg-panel)",
            borderColor: "var(--border-strong)",
          }}
        >
          <div
            className="mb-1.5 px-1 text-[11px] font-semibold uppercase tracking-wide"
            style={{ color: "var(--text-muted)" }}
          >
            Snapping
          </div>
          <div className="flex flex-col gap-1">
            {SNAP_OPTIONS.map((option) => (
              <label
                key={option.key}
                className="flex cursor-pointer items-center gap-2 rounded-[4px] px-1.5 py-1 text-xs transition-colors hover:bg-[var(--bg-elevated)]"
                style={{ color: "var(--text-secondary)" }}
              >
                <input
                  type="checkbox"
                  checked={snapSettings[option.key]}
                  onChange={(event) =>
                    setSnapSetting(option.key, event.target.checked)
                  }
                  className="h-3.5 w-3.5 rounded accent-[var(--accent-blue)]"
                />
                <span className="truncate">{option.label}</span>
              </label>
            ))}
          </div>
        </div>
      ) : null}
    </div>
  );
}

export default SnapPopover;
