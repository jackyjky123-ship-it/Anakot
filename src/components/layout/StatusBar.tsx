import { useEditorStore } from "../../store/useEditorStore";

export interface StatusBarProps {
  className?: string;
}

const SHORTCUT_HINTS: ReadonlyArray<{ action: string; key: string }> = [
  { action: "Select", key: "V" },
  { action: "Razor", key: "C" },
  { action: "Split", key: "S" },
  { action: "Snap", key: "N" },
  { action: "Shuttle", key: "J/K/L" },
  { action: "Play", key: "Space" },
];

export function StatusBar({ className = "" }: StatusBarProps) {
  const manifest = useEditorStore((state) => state.manifest);
  const width =
    manifest && Number.isFinite(manifest.width) && manifest.width > 0
      ? Math.round(manifest.width)
      : 1920;
  const height =
    manifest && Number.isFinite(manifest.height) && manifest.height > 0
      ? Math.round(manifest.height)
      : 1080;
  const fps =
    manifest && Number.isFinite(manifest.fps) && manifest.fps > 0
      ? manifest.fps
      : 30;

  return (
    <footer
      data-testid="status-bar"
      className={`flex h-6 shrink-0 items-center justify-between gap-3 border-t px-3 ${className}`}
      style={{
        backgroundColor: "rgba(17, 17, 27, 0.85)",
        borderColor: "var(--border-subtle)",
        color: "var(--text-muted)",
      }}
    >
      <div className="flex min-w-0 items-center gap-3 overflow-hidden">
        {SHORTCUT_HINTS.map(({ action, key }) => (
          <span
            key={action}
            className="flex shrink-0 items-center gap-1 text-[10.5px] leading-none"
          >
            <span style={{ color: "var(--text-muted)" }}>{action}</span>
            <kbd
              className="rounded-[4px] border px-1 py-0.5 text-[10px] leading-none"
              style={{
                backgroundColor: "rgba(49, 50, 68, 0.55)",
                color: "var(--text-secondary)",
                borderColor: "var(--border-subtle)",
              }}
            >
              {key}
            </kbd>
          </span>
        ))}
      </div>
      <span
        className="shrink-0 text-[10.5px] leading-none tabular-nums"
        style={{ color: "var(--text-secondary)" }}
      >
        {width}×{height} · {fps} fps
      </span>
    </footer>
  );
}

export default StatusBar;
