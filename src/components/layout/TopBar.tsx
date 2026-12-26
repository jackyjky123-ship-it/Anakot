import { useEffect, useMemo, useRef, useState } from "react";
import {
  Download,
  FolderPlus,
  HelpCircle,
  PanelLeft,
  PanelRight,
  Redo2,
  Undo2,
  X,
} from "lucide-react";
import anakotLogo from "../../assets/anakot-logo.png";
import { isTauriRuntime, openFileDialog } from "../../lib/tauriBridge";
import { useEditorStore } from "../../store/useEditorStore";
import { inferMediaKindFromPath } from "../media/MediaBinTab";
import { MenuDropdown, type MenuDropdownItem } from "./MenuDropdown";

export interface TopBarProps {
  onOpenTemplates?: () => void;
  onOpenExport?: () => void;
  onOpenSpeech?: () => void;
  onNewProject?: () => void;
  onOpenProject?: () => void;
  onSaveProject?: () => void;
  onImportMedia?: () => void;
  saving?: boolean;
  statusMessage?: string | null;
  errorMessage?: string | null;
  leftOpen?: boolean;
  rightOpen?: boolean;
  onToggleLeft?: () => void;
  onToggleRight?: () => void;
}

const SHORTCUTS: ReadonlyArray<{ keys: string; description: string }> = [
  { keys: "Space", description: "Play / pause" },
  { keys: "F / Esc", description: "Maximize / exit fullscreen preview" },
  { keys: "J / K / L", description: "Shuttle reverse / pause / forward" },
  { keys: "V / C", description: "Select / razor tool" },
  { keys: "S", description: "Split at playhead" },
  { keys: "Ctrl+D", description: "Duplicate selected clip" },
  { keys: "Del / Shift+Del", description: "Delete / ripple delete" },
  { keys: "N", description: "Toggle magnet snap" },
  { keys: "M", description: "Add marker at playhead" },
  { keys: "Ctrl+Z / Ctrl+Shift+Z", description: "Undo / redo" },
  { keys: "Ctrl+N / O / S", description: "New / open / save project" },
  { keys: "- / + / Shift+Z", description: "Zoom out / in / fit" },
  { keys: "← / →", description: "Step one frame" },
  { keys: "Home / End", description: "Jump to start / end" },
];

const ASPECT_PRESETS: ReadonlyArray<{
  id: "16:9" | "9:16" | "1:1";
  label: string;
  width: number;
  height: number;
}> = [
  { id: "16:9", label: "16:9", width: 1920, height: 1080 },
  { id: "9:16", label: "9:16", width: 1080, height: 1920 },
  { id: "1:1", label: "1:1", width: 1080, height: 1080 },
];

function detectAspect(
  width: number | undefined,
  height: number | undefined
): "16:9" | "9:16" | "1:1" | null {
  if (!width || !height) return null;
  const ratio = width / height;
  if (Math.abs(ratio - 16 / 9) < 0.05) return "16:9";
  if (Math.abs(ratio - 9 / 16) < 0.05) return "9:16";
  if (Math.abs(ratio - 1) < 0.05) return "1:1";
  return null;
}

const iconButtonClass =
  "inline-flex h-6 w-6 items-center justify-center rounded-[var(--radius-sm)] border border-transparent text-[var(--text-secondary)] transition-colors hover:border-[var(--border-subtle)] hover:bg-[var(--bg-surface)] hover:text-[var(--text-primary)] disabled:cursor-not-allowed disabled:opacity-35";

export function TopBar({
  onOpenTemplates,
  onOpenExport,
  onOpenSpeech,
  onNewProject,
  onOpenProject,
  onSaveProject,
  onImportMedia,
  saving = false,
  statusMessage,
  errorMessage,
  leftOpen = true,
  rightOpen = true,
  onToggleLeft,
  onToggleRight,
}: TopBarProps) {
  const manifest = useEditorStore((state) => state.manifest);
  const undo = useEditorStore((state) => state.undo);
  const redo = useEditorStore((state) => state.redo);
  const updateSceneSettings = useEditorStore(
    (state) => state.updateSceneSettings
  );
  const importMediaToBin = useEditorStore((state) => state.importMediaToBin);
  const addBinAssetToTimeline = useEditorStore(
    (state) => state.addBinAssetToTimeline
  );
  const canUndo = useEditorStore((state) => state.history.past.length > 0);
  const canRedo = useEditorStore((state) => state.history.future.length > 0);

  const [shortcutsOpen, setShortcutsOpen] = useState(false);
  const [editingName, setEditingName] = useState(false);
  const [nameDraft, setNameDraft] = useState("");
  const shortcutsRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    if (!shortcutsOpen) return;
    const handleKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.preventDefault();
        event.stopPropagation();
        setShortcutsOpen(false);
      }
    };
    const handleMouseDown = (event: MouseEvent) => {
      if (
        shortcutsRef.current &&
        event.target instanceof Node &&
        !shortcutsRef.current.contains(event.target)
      ) {
        setShortcutsOpen(false);
      }
    };
    document.addEventListener("keydown", handleKeyDown);
    document.addEventListener("mousedown", handleMouseDown);
    return () => {
      document.removeEventListener("keydown", handleKeyDown);
      document.removeEventListener("mousedown", handleMouseDown);
    };
  }, [shortcutsOpen]);

  const projectName = manifest?.name ?? "Untitled Project";
  const currentAspect = detectAspect(manifest?.width, manifest?.height);
  const desktop = isTauriRuntime();

  const commitName = () => {
    setEditingName(false);
    const trimmed = nameDraft.trim();
    if (trimmed && trimmed !== projectName) {
      updateSceneSettings({ name: trimmed });
    }
  };

  const handleDefaultImport = async () => {
    if (onImportMedia) {
      onImportMedia();
      return;
    }
    const picked = await openFileDialog({
      title: "Import media",
      multiple: true,
      filters: [
        {
          name: "Media",
          extensions: [
            "mp4",
            "mov",
            "mkv",
            "webm",
            "png",
            "jpg",
            "jpeg",
            "webp",
            "wav",
            "mp3",
            "m4a",
          ],
        },
      ],
    });
    const paths = Array.isArray(picked) ? picked : picked ? [picked] : [];
    for (const filePath of paths) {
      if (typeof filePath !== "string" || !filePath) continue;
      const asset = await importMediaToBin(
        filePath,
        inferMediaKindFromPath(filePath)
      );
      if (asset) addBinAssetToTimeline(asset);
    }
  };

  const fileMenuItems = useMemo<MenuDropdownItem[]>(
    () => [
      {
        kind: "action",
        label: "New Project",
        ariaLabel: "New project",
        shortcut: "Ctrl+N",
        disabled: !onNewProject,
        onSelect: () => onNewProject?.(),
      },
      {
        kind: "action",
        label: "Open Project",
        ariaLabel: "Open project",
        shortcut: "Ctrl+O",
        disabled: !onOpenProject,
        onSelect: () => onOpenProject?.(),
      },
      {
        kind: "action",
        label: saving ? "Saving…" : "Save Project",
        ariaLabel: "Save project",
        shortcut: "Ctrl+S",
        disabled: !onSaveProject || saving,
        onSelect: () => onSaveProject?.(),
      },
      { kind: "separator" },
      ...(onOpenSpeech
        ? [
            {
              kind: "action" as const,
              label: "Generate Speech (TTS)",
              ariaLabel: "Generate Speech (TTS)",
              onSelect: () => onOpenSpeech(),
            },
          ]
        : []),
      ...(onOpenTemplates
        ? [
            {
              kind: "action" as const,
              label: "Template Library",
              ariaLabel: "Template Library",
              onSelect: () => onOpenTemplates(),
            },
          ]
        : []),
      { kind: "separator" },
      {
        kind: "action",
        label: "Keyboard Shortcuts",
        onSelect: () => setShortcutsOpen((value) => !value),
      },
    ],
    [
      onNewProject,
      onOpenProject,
      onOpenSpeech,
      onOpenTemplates,
      onSaveProject,
      saving,
    ]
  );

  return (
    <header
      data-testid="top-bar"
      className="glass-header relative z-30 flex h-[var(--topbar-h)] shrink-0 items-center justify-between gap-2 px-2.5"
    >
      {/* Left: Brand, editable project name, File dropdown, Import CTA */}
      <div className="flex min-w-0 items-center gap-1.5">
        <div className="flex shrink-0 items-center gap-1.5 pr-0.5">
          <img
            src={anakotLogo}
            alt="anakot logo"
            data-testid="brand-logo"
            className="h-5 w-5 shrink-0 object-contain"
            draggable={false}
          />
          <span
            className="text-[12.5px] font-semibold tracking-tight"
            style={{ color: "var(--text-primary)" }}
          >
            anakot
          </span>
          <span
            role="img"
            aria-label={desktop ? "Desktop runtime" : "Browser preview"}
            title={desktop ? "Desktop runtime" : "Browser preview"}
            className="h-1.5 w-1.5 shrink-0 rounded-full"
            data-testid="runtime-badge"
            style={{
              backgroundColor: desktop
                ? "var(--accent-success)"
                : "var(--text-muted)",
            }}
          />
        </div>

        <span
          aria-hidden="true"
          className="h-3.5 w-px shrink-0"
          style={{ backgroundColor: "var(--border-subtle)" }}
        />

        {editingName ? (
          <input
            type="text"
            aria-label="Project name"
            autoFocus
            value={nameDraft}
            onChange={(e) => setNameDraft(e.target.value)}
            onBlur={commitName}
            onKeyDown={(e) => {
              if (e.key === "Enter") {
                e.preventDefault();
                commitName();
              } else if (e.key === "Escape") {
                e.preventDefault();
                setEditingName(false);
              }
            }}
            className="h-6 w-44 rounded-[var(--radius-sm)] border px-2 text-xs font-medium outline-none"
            style={{
              backgroundColor: "var(--bg-sunken)",
              borderColor: "var(--accent-crimson)",
              color: "var(--text-primary)",
            }}
          />
        ) : (
          <button
            type="button"
            data-testid="topbar-project-name"
            title="Click to rename project"
            onClick={() => {
              setNameDraft(projectName);
              setEditingName(true);
            }}
            className="max-w-[190px] truncate rounded-[var(--radius-sm)] px-1.5 py-0.5 text-xs font-medium transition-colors hover:bg-[var(--bg-surface)]"
            style={{ color: "var(--text-primary)" }}
          >
            {projectName}
          </button>
        )}

        <MenuDropdown label="File" items={fileMenuItems} />

        <button
          type="button"
          onClick={() => void handleDefaultImport()}
          disabled={!manifest}
          className="glass-pill inline-flex h-6 shrink-0 items-center gap-1.5 rounded-[var(--radius-sm)] px-2 text-[11.5px] font-medium text-[var(--text-primary)] disabled:opacity-40"
          title="Import video, audio, or image media"
        >
          <FolderPlus
            className="h-3.5 w-3.5"
            style={{ color: "var(--text-secondary)" }}
            aria-hidden="true"
          />
          <span className="hidden sm:inline">Import</span>
        </button>
      </div>

      {/* Center: Undo / Redo + Aspect Ratio Switcher */}
      <div className="flex shrink-0 items-center gap-2">
        <div className="flex items-center gap-0.5">
          <button
            type="button"
            aria-label="Undo"
            title="Undo (Ctrl+Z)"
            onClick={() => undo()}
            disabled={!canUndo}
            className={iconButtonClass}
          >
            <Undo2 className="h-3.5 w-3.5" aria-hidden="true" />
          </button>
          <button
            type="button"
            aria-label="Redo"
            title="Redo (Ctrl+Shift+Z)"
            onClick={() => redo()}
            disabled={!canRedo}
            className={iconButtonClass}
          >
            <Redo2 className="h-3.5 w-3.5" aria-hidden="true" />
          </button>
        </div>

        <span
          aria-hidden="true"
          className="hidden h-3.5 w-px md:inline-block"
          style={{ backgroundColor: "var(--border-subtle)" }}
        />

        <div
          role="group"
          aria-label="Project aspect ratio"
          className="hidden items-center gap-0.5 rounded-[var(--radius-sm)] border p-0.5 md:flex"
          style={{
            backgroundColor: "var(--bg-sunken)",
            borderColor: "var(--border-subtle)",
          }}
        >
          {ASPECT_PRESETS.map((preset) => {
            const active = currentAspect === preset.id;
            return (
              <button
                key={preset.id}
                type="button"
                aria-pressed={active}
                disabled={!manifest}
                title={`Set project canvas to ${preset.width}×${preset.height} (${preset.label})`}
                onClick={() =>
                  updateSceneSettings({
                    width: preset.width,
                    height: preset.height,
                  })
                }
                className={[
                  "h-5 rounded-[2px] px-2 font-mono text-[10.5px] font-medium tabular-nums transition-colors disabled:opacity-40",
                  active
                    ? "bg-[var(--bg-surface1)] text-[var(--text-primary)]"
                    : "text-[var(--text-muted)] hover:text-[var(--text-primary)]",
                ].join(" ")}
              >
                {preset.label}
              </button>
            );
          })}
        </div>
      </div>

      {/* Right: Panel toggles, Shortcuts, Export CTA */}
      <div className="flex shrink-0 items-center gap-1">
        {onToggleLeft ? (
          <button
            type="button"
            aria-label="Toggle assets rail"
            aria-pressed={leftOpen}
            title={leftOpen ? "Hide left assets rail" : "Show left assets rail"}
            onClick={onToggleLeft}
            className={[
              iconButtonClass,
              leftOpen
                ? "bg-[var(--bg-surface)] text-[var(--text-primary)]"
                : "",
            ].join(" ")}
          >
            <PanelLeft className="h-3.5 w-3.5" aria-hidden="true" />
          </button>
        ) : null}

        {onToggleRight ? (
          <button
            type="button"
            aria-label="Toggle studio panel"
            aria-pressed={rightOpen}
            title={
              rightOpen ? "Hide right studio panel" : "Show right studio panel"
            }
            onClick={onToggleRight}
            className={[
              iconButtonClass,
              rightOpen
                ? "bg-[var(--bg-surface)] text-[var(--text-primary)]"
                : "",
            ].join(" ")}
          >
            <PanelRight className="h-3.5 w-3.5" aria-hidden="true" />
          </button>
        ) : null}

        <button
          type="button"
          aria-label="Keyboard shortcuts"
          title="Keyboard shortcuts"
          aria-expanded={shortcutsOpen}
          onClick={() => setShortcutsOpen((value) => !value)}
          className={iconButtonClass}
        >
          <HelpCircle className="h-3.5 w-3.5" aria-hidden="true" />
        </button>

        <button
          type="button"
          onClick={() => onOpenExport?.()}
          disabled={!onOpenExport}
          className="glass-cta ml-1 inline-flex h-6 items-center gap-1.5 rounded-[var(--radius-sm)] px-2.5 text-[11.5px] font-semibold disabled:cursor-not-allowed disabled:opacity-45"
          title="Export MP4 video"
        >
          <Download className="h-3 w-3" aria-hidden="true" />
          Export
        </button>
      </div>

      {shortcutsOpen ? (
        <div
          ref={shortcutsRef}
          role="dialog"
          aria-label="Keyboard shortcuts"
          className="glass-popover absolute right-3 top-full z-50 mt-1.5 w-[340px] rounded-[var(--radius-md)] p-3"
        >
          <div className="mb-2 flex items-center justify-between gap-2">
            <h2 className="m-0 text-xs font-semibold">Keyboard Shortcuts</h2>
            <button
              type="button"
              onClick={() => setShortcutsOpen(false)}
              aria-label="Close shortcuts"
              className="flex h-6 w-6 items-center justify-center rounded-[var(--radius-sm)] hover:bg-[var(--bg-surface)]"
              style={{ color: "var(--text-muted)" }}
            >
              <X className="h-3.5 w-3.5" aria-hidden="true" />
            </button>
          </div>
          <div className="grid grid-cols-[126px_1fr] gap-x-2 gap-y-1.5">
            {SHORTCUTS.map((shortcut) => (
              <div key={shortcut.keys} className="contents">
                <kbd
                  className="w-fit rounded-[var(--radius-sm)] border px-1.5 py-0.5 text-[10px] leading-none"
                  style={{
                    backgroundColor: "var(--bg-sunken)",
                    borderColor: "var(--border-subtle)",
                    color: "var(--accent-crimson-soft)",
                  }}
                >
                  {shortcut.keys}
                </kbd>
                <span
                  className="text-[11px] leading-4"
                  style={{ color: "var(--text-secondary)" }}
                >
                  {shortcut.description}
                </span>
              </div>
            ))}
          </div>
        </div>
      ) : null}

      {(statusMessage || errorMessage) && (
        <div
          role="status"
          data-testid="topbar-status"
          className="glass-popover pointer-events-none absolute left-1/2 top-full z-40 mt-1.5 -translate-x-1/2 rounded-[var(--radius-md)] px-3 py-1.5 text-[11px]"
          style={{
            borderColor: errorMessage
              ? "var(--accent-crimson)"
              : "var(--border-strong)",
            color: errorMessage
              ? "var(--accent-crimson-soft)"
              : "var(--text-primary)",
          }}
        >
          {errorMessage || statusMessage}
        </div>
      )}
    </header>
  );
}

export default TopBar;
