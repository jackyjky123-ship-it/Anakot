import {
  useEffect,
  useMemo,
  type KeyboardEvent as ReactKeyboardEvent,
} from "react";
import { SlidersHorizontal, Sparkles, Terminal } from "lucide-react";
import {
  useEditorStore,
  type RightPanelTab,
} from "../../store/useEditorStore";
import type { AiProviderId } from "../../types/agent";
import type { MotionFileEntry } from "../../types/project";
import {
  PropertiesInspector,
  type TransformFocusRequest,
} from "../properties/PropertiesInspector";
import { LeftWorkbenchPanel } from "../terminal/LeftWorkbenchPanel";
import type { TerminalProviderOption } from "../terminal/LiveTerminal";
import { AiChatPane } from "./AiChatPane";

const DEFAULT_PROVIDERS: readonly TerminalProviderOption[] = [
  { id: "claude", displayName: "Claude Code" },
  { id: "codex", displayName: "Codex" },
  { id: "agy", displayName: "Antigravity" },
  { id: "opencode", displayName: "OpenCode" },
];

export interface RightStudioPanelProps {
  projectRoot?: string;
  motionFiles?: MotionFileEntry[];
  onMotionFilesChange?: (files: MotionFileEntry[]) => void;
  onSaveMotionFile?: (entry: MotionFileEntry) => void;
  providerId?: AiProviderId | null;
  onProviderChange?: (providerId: AiProviderId | null) => void;
  focusRequest?: TransformFocusRequest | null;
  defaultTab?: RightPanelTab;
  className?: string;
}

const STUDIO_TABS: ReadonlyArray<{
  id: RightPanelTab;
  label: string;
  icon: typeof Sparkles;
}> = [
  { id: "chat", label: "AI Chat", icon: Sparkles },
  { id: "inspector", label: "Inspector", icon: SlidersHorizontal },
  { id: "advanced", label: "Advanced", icon: Terminal },
];

/**
 * Right Studio Panel — clean 3-tab glass panel:
 *   [AI Chat]   — Modular AI Co-Editor
 *   [Inspector] — Clean contextual properties for the selected clip (or Project Settings)
 *   [Advanced]  — Opt-in Live Terminal (Agent / Shell) & Motion Code viewer
 */
export function RightStudioPanel({
  projectRoot,
  motionFiles,
  onMotionFilesChange,
  onSaveMotionFile,
  providerId,
  onProviderChange,
  focusRequest = null,
  defaultTab,
  className = "",
}: RightStudioPanelProps) {
  const rightPanelTab = useEditorStore((s) => s.rightPanelTab);
  const setRightPanelTab = useEditorStore((s) => s.setRightPanelTab);
  const pendingOpenCodeFile = useEditorStore((s) => s.pendingOpenCodeFile);
  const selectedClipIds = useEditorStore((s) => s.selectedClipIds);

  useEffect(() => {
    if (defaultTab) {
      setRightPanelTab(defaultTab);
    }
  }, [defaultTab, setRightPanelTab]);

  useEffect(() => {
    if (focusRequest) {
      setRightPanelTab("inspector");
    }
  }, [focusRequest, setRightPanelTab]);

  const activeProviderName = useMemo(() => {
    if (!providerId) return "Shell";
    return (
      DEFAULT_PROVIDERS.find((p) => p.id === providerId)?.displayName ??
      providerId
    );
  }, [providerId]);

  const handleTabKeyDown = (event: ReactKeyboardEvent<HTMLDivElement>) => {
    const tabs = Array.from(
      event.currentTarget.querySelectorAll<HTMLButtonElement>('[role="tab"]')
    );
    const currentIndex = tabs.indexOf(
      document.activeElement as HTMLButtonElement
    );
    if (currentIndex < 0) return;

    let nextIndex = currentIndex;
    if (event.key === "ArrowRight") nextIndex = (currentIndex + 1) % tabs.length;
    else if (event.key === "ArrowLeft")
      nextIndex = (currentIndex - 1 + tabs.length) % tabs.length;
    else if (event.key === "Home") nextIndex = 0;
    else if (event.key === "End") nextIndex = tabs.length - 1;
    else return;

    event.preventDefault();
    tabs[nextIndex]?.focus();
    tabs[nextIndex]?.click();
  };

  return (
    <div
      data-testid="right-studio-panel"
      className={`flex h-full min-h-0 flex-col overflow-hidden ${className}`}
    >
      {/* Top 3-tab bar: AI Chat | Inspector | Advanced */}
      <div
        role="tablist"
        aria-label="Studio panel"
        onKeyDown={handleTabKeyDown}
        className="glass-header grid shrink-0 grid-cols-3 gap-1 p-1.5"
      >
        {STUDIO_TABS.map((tab) => {
          const Icon = tab.icon;
          const active = rightPanelTab === tab.id;
          return (
            <button
              key={tab.id}
              type="button"
              role="tab"
              id={`studio-tab-${tab.id}`}
              aria-selected={active}
              aria-controls={`studio-panel-${tab.id}`}
              tabIndex={active ? 0 : -1}
              onClick={() => setRightPanelTab(tab.id)}
              className={[
                "inline-flex h-7 items-center justify-center gap-1.5 rounded-[var(--radius-sm)] px-2 text-[11px] font-semibold transition-all",
                active
                  ? "glass-pill-active"
                  : "text-[var(--text-secondary)] hover:bg-[var(--bg-surface)] hover:text-[var(--text-primary)]",
              ].join(" ")}
            >
              <Icon className="h-3.5 w-3.5 shrink-0" aria-hidden="true" />
              <span className="truncate">{tab.label}</span>
              {tab.id === "inspector" && selectedClipIds.length > 0 ? (
                <span
                  aria-hidden="true"
                  className="h-1.5 w-1.5 shrink-0 rounded-full"
                  style={{ backgroundColor: "var(--accent-crimson-soft)" }}
                />
              ) : null}
            </button>
          );
        })}
      </div>

      {/* Tab panels (kept mounted so chat stream & PTY stay alive across tab switches) */}
      <div className="relative min-h-0 flex-1 overflow-hidden">
        <div
          role="tabpanel"
          id="studio-panel-chat"
          aria-labelledby="studio-tab-chat"
          data-testid="studio-tabpanel-chat"
          hidden={rightPanelTab !== "chat"}
          className="absolute inset-0 min-h-0"
          style={{
            display: rightPanelTab === "chat" ? "flex" : "none",
            flexDirection: "column",
          }}
        >
          <AiChatPane
            projectRoot={projectRoot}
            providerId={providerId ?? undefined}
            onProviderChange={(next) => onProviderChange?.(next)}
          />
        </div>

        <div
          role="tabpanel"
          id="studio-panel-inspector"
          aria-labelledby="studio-tab-inspector"
          data-testid="studio-tabpanel-inspector"
          hidden={rightPanelTab !== "inspector"}
          className="absolute inset-0 min-h-0"
          style={{
            display: rightPanelTab === "inspector" ? "flex" : "none",
            flexDirection: "column",
          }}
        >
          <PropertiesInspector
            hidePanelTitle
            focusRequest={focusRequest}
            className="h-full"
          />
        </div>

        <div
          role="tabpanel"
          id="studio-panel-advanced"
          aria-labelledby="studio-tab-advanced"
          data-testid="studio-tabpanel-advanced"
          hidden={rightPanelTab !== "advanced"}
          className="absolute inset-0 min-h-0"
          style={{
            display: rightPanelTab === "advanced" ? "flex" : "none",
            flexDirection: "column",
          }}
        >
          <LeftWorkbenchPanel
            projectRoot={projectRoot}
            motionFiles={motionFiles}
            onMotionFilesChange={onMotionFilesChange}
            onSaveMotionFile={onSaveMotionFile}
            providers={DEFAULT_PROVIDERS}
            providerId={providerId}
            onProviderChange={onProviderChange}
            activeProviderName={activeProviderName}
            defaultTab="terminal"
            openFileRequest={pendingOpenCodeFile}
            className="h-full"
          />
        </div>
      </div>
    </div>
  );
}

export default RightStudioPanel;
