import {
  useCallback,
  useEffect,
  useRef,
  useState,
  type KeyboardEvent as ReactKeyboardEvent,
  type ReactNode,
} from "react";
import { FileCode2, Sparkles, Terminal as TerminalIcon } from "lucide-react";
import { useEditorStore } from "../../store/useEditorStore";
import { useAgentActivityStore } from "../../store/useAgentActivityStore";
import type { AiProviderId } from "../../types/agent";
import type { MotionFileEntry } from "../../types/project";
import { WorkbenchOpenFileContext } from "../chat/TranscriptRow";
import { AgentTerminal } from "./AgentTerminal";
import {
  LiveTerminal,
  type TerminalProviderOption,
} from "./LiveTerminal";
import {
  MotionCodeViewer,
  type MotionCompileStatus,
  type MotionFileOpenRequest,
} from "./MotionCodeViewer";

export type WorkbenchTab = "assistant" | "terminal" | "motion";

export interface LeftWorkbenchPanelProps {
  /** Optional assistant panel rendered as the first tab. */
  assistant?: ReactNode;
  /** Project directory. Falls back to `useEditorStore` when omitted. */
  projectRoot?: string;
  /** Controlled motion file list; when omitted MotionCodeViewer loads from disk. */
  motionFiles?: MotionFileEntry[];
  onMotionFilesChange?: (files: MotionFileEntry[]) => void;
  onSaveMotionFile?: (entry: MotionFileEntry) => void;
  /** Optional active provider label shown in the panel header. */
  activeProviderName?: string;
  /** Selected provider id for the PTY terminal (`null` = plain shell). */
  providerId?: AiProviderId | null;
  providers?: readonly TerminalProviderOption[];
  onProviderChange?: (providerId: AiProviderId | null) => void;
  /** External AI activity flag; combined with the live PTY running state. */
  aiActive?: boolean;
  /** Initial tab, defaults to "terminal" (or "assistant" when provided). */
  defaultTab?: WorkbenchTab;
  /** Optional external request to switch to the Code tab and open a relative path. */
  openFileRequest?: MotionFileOpenRequest | null;
  /** Called whenever a transcript file chip requests opening a file path. */
  onOpenFile?: (filePath: string) => void;
  className?: string;
}

export function LeftWorkbenchPanel({
  assistant,
  projectRoot,
  motionFiles,
  onMotionFilesChange,
  onSaveMotionFile,
  activeProviderName,
  providerId,
  providers,
  onProviderChange,
  aiActive = false,
  defaultTab = "terminal",
  openFileRequest,
  onOpenFile,
  className = "",
}: LeftWorkbenchPanelProps) {
  const storeProjectRoot = useEditorStore((state) => state.projectRoot);
  const resolvedProjectRoot =
    projectRoot !== undefined ? projectRoot : (storeProjectRoot ?? "");
  const hasAssistant = assistant !== undefined && assistant !== null;
  const resolvedDefaultTab: WorkbenchTab =
    defaultTab === "assistant" && !hasAssistant ? "terminal" : defaultTab;
  const [activeTab, setActiveTab] = useState<WorkbenchTab>(resolvedDefaultTab);
  const [terminalSession, setTerminalSession] = useState<"agent" | "shell">(
    () => (useAgentActivityStore.getState().runNonce > 0 ? "agent" : "shell")
  );
  const [uncontrolledFiles, setUncontrolledFiles] = useState<MotionFileEntry[]>(
    () => motionFiles ?? [],
  );
  const [terminalRunning, setTerminalRunning] = useState(false);
  const [compileStatus, setCompileStatus] =
    useState<MotionCompileStatus | null>(null);
  const [requestedFile, setRequestedFile] =
    useState<MotionFileOpenRequest | null>(null);
  const openFileNonceRef = useRef(0);
  const onOpenFileRef = useRef(onOpenFile);

  useEffect(() => {
    onOpenFileRef.current = onOpenFile;
  }, [onOpenFile]);

  const handleOpenFile = useCallback((filePath: string) => {
    openFileNonceRef.current += 1;
    setActiveTab("motion");
    setRequestedFile({ path: filePath, nonce: openFileNonceRef.current });
    onOpenFileRef.current?.(filePath);
  }, []);

  const handledExternalOpenNonceRef = useRef<number | null>(null);
  useEffect(() => {
    if (!openFileRequest) return;
    if (handledExternalOpenNonceRef.current === openFileRequest.nonce) return;
    handledExternalOpenNonceRef.current = openFileRequest.nonce;
    handleOpenFile(openFileRequest.path);
  }, [openFileRequest, handleOpenFile]);

  const agentRunNonce = useAgentActivityStore((state) => state.runNonce);
  const agentRunning = useAgentActivityStore(
    (state) => state.activeRunIds.length > 0
  );
  const handledRunNonceRef = useRef(agentRunNonce);

  // When the assistant starts a new run, bring the terminal forward so the
  // user can watch tool calls and file edits live.
  useEffect(() => {
    if (agentRunNonce === handledRunNonceRef.current) return;
    handledRunNonceRef.current = agentRunNonce;
    setActiveTab("terminal");
    setTerminalSession("agent");
  }, [agentRunNonce]);

  const files = motionFiles ?? uncontrolledFiles;
  const isControlled = motionFiles !== undefined;

  const handleFilesChange = useCallback(
    (next: MotionFileEntry[]) => {
      if (!isControlled) setUncontrolledFiles(next);
      onMotionFilesChange?.(next);
    },
    [isControlled, onMotionFilesChange],
  );

  const handleRunningChange = useCallback((running: boolean) => {
    setTerminalRunning(running);
  }, []);

  const isLive = aiActive || agentRunning || terminalRunning;
  const compileOk = compileStatus?.ok === true;

  const handleTabKeyDown = (event: ReactKeyboardEvent<HTMLDivElement>) => {
    const tablist = event.currentTarget;
    const tabs = Array.from(
      tablist.querySelectorAll<HTMLButtonElement>('[role="tab"]')
    );
    if (tabs.length === 0) return;
    const currentIndex = tabs.indexOf(document.activeElement as HTMLButtonElement);
    if (currentIndex < 0) return;

    let nextIndex = currentIndex;
    if (event.key === "ArrowRight") nextIndex = (currentIndex + 1) % tabs.length;
    else if (event.key === "ArrowLeft")
      nextIndex = (currentIndex - 1 + tabs.length) % tabs.length;
    else if (event.key === "Home") nextIndex = 0;
    else if (event.key === "End") nextIndex = tabs.length - 1;
    else return;

    event.preventDefault();
    const next = tabs[nextIndex];
    next?.focus();
    next?.click();
  };

  const tabClassName = (active: boolean) =>
    [
      "flex h-6 min-w-0 flex-1 basis-0 items-center justify-center gap-0.5 whitespace-nowrap rounded-[4px] px-1 text-[11px] font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent-blue)] focus-visible:ring-offset-1 focus-visible:ring-offset-[var(--bg-surface)]",
      active
        ? "bg-[var(--accent-blue)] text-white"
        : "bg-transparent text-[var(--text-secondary)] hover:bg-[var(--bg-elevated)] hover:text-[var(--text-primary)]",
    ].join(" ");

  return (
    <aside
      className={`flex h-full min-h-0 min-w-0 flex-col overflow-hidden ${className}`}
      data-testid="left-workbench-panel"
      style={{
        backgroundColor: "var(--bg-panel)",
      }}
    >
      <div
        role="tablist"
        aria-label="Left workbench"
        onKeyDown={handleTabKeyDown}
        className="flex shrink-0 items-center gap-1 border-b px-1.5"
        style={{
          height: "var(--panel-header-h)",
          borderColor: "var(--border-subtle)",
          backgroundColor: "var(--bg-surface)",
        }}
      >
        {hasAssistant ? (
          <button
            type="button"
            role="tab"
            id="workbench-tab-assistant"
            aria-label="Assistant"
            aria-selected={activeTab === "assistant"}
            aria-controls="workbench-panel-assistant"
            tabIndex={activeTab === "assistant" ? 0 : -1}
            title="Assistant"
            onClick={() => setActiveTab("assistant")}
            className={tabClassName(activeTab === "assistant")}
          >
            <Sparkles className="h-3.5 w-3.5 shrink-0" aria-hidden="true" />
            <span className="min-w-0 truncate">Assistant</span>
          </button>
        ) : null}

        <button
          type="button"
          role="tab"
          id="workbench-tab-terminal"
          aria-label="Live Terminal"
          aria-selected={activeTab === "terminal"}
          aria-controls="workbench-panel-terminal"
          tabIndex={activeTab === "terminal" ? 0 : -1}
          title="Terminal"
          onClick={() => setActiveTab("terminal")}
          className={tabClassName(activeTab === "terminal")}
        >
          <TerminalIcon className="h-3.5 w-3.5 shrink-0" aria-hidden="true" />
          <span className="min-w-0 truncate">Terminal</span>
          <span
            data-testid="terminal-live-indicator"
            aria-label={isLive ? "AI terminal active" : "AI terminal idle"}
            title={isLive ? "AI terminal active" : "AI terminal idle"}
            className={`h-1.5 w-1.5 shrink-0 rounded-full ${isLive ? "animate-pulse" : ""}`}
            style={{
              backgroundColor: isLive
                ? "var(--accent-success)"
                : "var(--text-muted)",
            }}
          />
        </button>

        <button
          type="button"
          role="tab"
          id="workbench-tab-motion"
          aria-label="Motion Code"
          aria-selected={activeTab === "motion"}
          aria-controls="workbench-panel-motion"
          tabIndex={activeTab === "motion" ? 0 : -1}
          title="Motion Code"
          onClick={() => setActiveTab("motion")}
          className={tabClassName(activeTab === "motion")}
        >
          <FileCode2 className="h-3.5 w-3.5 shrink-0" aria-hidden="true" />
          <span className="min-w-0 truncate">Code</span>
          <span
            data-testid="motion-file-count"
            aria-label={`${files.length} motion files`}
            className={[
              "shrink-0 rounded-[3px] px-0.5 py-0.5 font-mono text-[11px] leading-none tabular-nums",
              activeTab === "motion"
                ? "bg-[var(--bg-canvas)]/40 text-white"
                : "bg-[var(--bg-canvas)] text-[var(--text-secondary)]",
            ].join(" ")}
          >
            {files.length}
          </span>
          {compileStatus ? (
            <span
              data-testid="motion-tab-compile-badge"
              className="shrink-0 rounded-[3px] px-0.5 py-0.5 text-[11px] font-semibold leading-none"
              style={{
                color: compileOk
                  ? "var(--accent-success)"
                  : "var(--accent-danger)",
                backgroundColor:
                  activeTab === "motion"
                    ? "color-mix(in srgb, var(--bg-canvas) 75%, transparent)"
                    : "var(--bg-canvas)",
              }}
            >
              {compileOk ? "OK" : "Error"}
            </span>
          ) : null}
        </button>
      </div>

      <div className="relative min-h-0 flex-1">
        {hasAssistant ? (
          <div
            role="tabpanel"
            id="workbench-panel-assistant"
            aria-labelledby="workbench-tab-assistant"
            data-testid="assistant-tabpanel"
            hidden={activeTab !== "assistant"}
            className="absolute inset-0 min-h-0"
            style={{
              display: activeTab === "assistant" ? "flex" : "none",
              flexDirection: "column",
            }}
          >
            <WorkbenchOpenFileContext.Provider value={handleOpenFile}>
              {assistant}
            </WorkbenchOpenFileContext.Provider>
          </div>
        ) : null}

        <div
          role="tabpanel"
          id="workbench-panel-terminal"
          aria-labelledby="workbench-tab-terminal"
          data-testid="terminal-tabpanel"
          hidden={activeTab !== "terminal"}
          className="absolute inset-0 min-h-0"
          style={{
            display: activeTab === "terminal" ? "flex" : "none",
            flexDirection: "column",
          }}
        >
          <div
            role="tablist"
            aria-label="Terminal sessions"
            className="flex shrink-0 items-center gap-1 border-b px-1.5 py-1"
            style={{
              borderColor: "var(--border-subtle)",
              backgroundColor: "var(--bg-surface)",
            }}
          >
            <button
              type="button"
              role="tab"
              id="terminal-session-tab-agent"
              aria-label="Agent Process"
              aria-selected={terminalSession === "agent"}
              aria-controls="terminal-session-agent"
              tabIndex={terminalSession === "agent" ? 0 : -1}
              title="Live agent process, tool calls, and edited files"
              onClick={() => setTerminalSession("agent")}
              className={[
                "flex h-6 min-w-0 flex-1 basis-0 items-center justify-center gap-1 whitespace-nowrap rounded-[4px] px-1.5 text-[11px] font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent-blue)]",
                terminalSession === "agent"
                  ? "bg-[var(--bg-elevated)] text-[var(--text-primary)]"
                  : "text-[var(--text-secondary)] hover:bg-[var(--bg-elevated)] hover:text-[var(--text-primary)]",
              ].join(" ")}
            >
              <Sparkles className="h-3 w-3 shrink-0" aria-hidden="true" />
              <span className="truncate">Agent</span>
              {agentRunning ? (
                <span
                  data-testid="agent-terminal-running-dot"
                  className="h-1.5 w-1.5 shrink-0 animate-pulse rounded-full"
                  style={{ backgroundColor: "var(--accent-success)" }}
                  aria-hidden="true"
                />
              ) : null}
            </button>
            <button
              type="button"
              role="tab"
              id="terminal-session-tab-shell"
              aria-label="Shell"
              aria-selected={terminalSession === "shell"}
              aria-controls="terminal-session-shell"
              tabIndex={terminalSession === "shell" ? 0 : -1}
              title="Interactive CLI / system shell"
              onClick={() => setTerminalSession("shell")}
              className={[
                "flex h-6 min-w-0 flex-1 basis-0 items-center justify-center gap-1 whitespace-nowrap rounded-[4px] px-1.5 text-[11px] font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent-blue)]",
                terminalSession === "shell"
                  ? "bg-[var(--bg-elevated)] text-[var(--text-primary)]"
                  : "text-[var(--text-secondary)] hover:bg-[var(--bg-elevated)] hover:text-[var(--text-primary)]",
              ].join(" ")}
            >
              <TerminalIcon className="h-3 w-3 shrink-0" aria-hidden="true" />
              <span className="truncate">Shell</span>
            </button>
          </div>

          <div className="relative min-h-0 flex-1">
            <div
              role="tabpanel"
              id="terminal-session-agent"
              aria-labelledby="terminal-session-tab-agent"
              data-testid="terminal-session-agent"
              hidden={terminalSession !== "agent"}
              className="absolute inset-0 min-h-0"
              style={{
                display: terminalSession === "agent" ? "flex" : "none",
                flexDirection: "column",
              }}
            >
              <AgentTerminal
                visible={activeTab === "terminal" && terminalSession === "agent"}
              />
            </div>

            <div
              role="tabpanel"
              id="terminal-session-shell"
              aria-labelledby="terminal-session-tab-shell"
              data-testid="terminal-session-shell"
              hidden={terminalSession !== "shell"}
              className="absolute inset-0 min-h-0"
              style={{
                display: terminalSession === "shell" ? "flex" : "none",
                flexDirection: "column",
              }}
            >
              <LiveTerminal
                projectRoot={resolvedProjectRoot}
                providerId={providerId}
                providers={providers}
                onProviderChange={onProviderChange}
                activeProviderName={activeProviderName}
                onRunningChange={handleRunningChange}
                visible={
                  activeTab === "terminal" && terminalSession === "shell"
                }
              />
            </div>
          </div>
        </div>

        <div
          role="tabpanel"
          id="workbench-panel-motion"
          aria-labelledby="workbench-tab-motion"
          data-testid="motion-tabpanel"
          hidden={activeTab !== "motion"}
          className="absolute inset-0 min-h-0"
          style={{
            display: activeTab === "motion" ? "flex" : "none",
            flexDirection: "column",
          }}
        >
          <MotionCodeViewer
            projectRoot={resolvedProjectRoot}
            motionFiles={motionFiles}
            onMotionFilesChange={handleFilesChange}
            onSaveMotionFile={onSaveMotionFile}
            onCompileStatusChange={setCompileStatus}
            requestedFile={requestedFile}
          />
        </div>
      </div>
    </aside>
  );
}

export default LeftWorkbenchPanel;
