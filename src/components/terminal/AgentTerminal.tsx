import { useEffect, useMemo, useRef } from "react";
import { Eraser, FileCode2, Loader2, TerminalSquare } from "lucide-react";
import { AI_PROVIDER_LABELS } from "../../lib/aiModels";
import {
  useAgentActivityStore,
  type AgentActivityLine,
  type AgentActivityLineKind,
} from "../../store/useAgentActivityStore";

const LINE_LABELS: Record<AgentActivityLineKind, string> = {
  prompt: "you",
  started: "run",
  assistant: "agent",
  tool: "tool",
  file: "edit",
  completed: "done",
  error: "error",
  stopped: "stop",
  info: "info",
};

const LINE_COLORS: Record<AgentActivityLineKind, string> = {
  prompt: "var(--accent-blue)",
  started: "var(--accent-amber)",
  assistant: "var(--text-primary)",
  tool: "var(--track-voice)",
  file: "var(--accent-success)",
  completed: "var(--accent-success)",
  error: "var(--accent-danger)",
  stopped: "var(--text-muted)",
  info: "var(--text-secondary)",
};

function formatTime(timestamp: string): string {
  const date = new Date(timestamp);
  if (Number.isNaN(date.getTime())) return "--:--:--";
  try {
    return date.toLocaleTimeString([], {
      hour12: false,
      hour: "2-digit",
      minute: "2-digit",
      second: "2-digit",
    });
  } catch {
    return date.toISOString().slice(11, 19);
  }
}

function ActivityLine({ line }: { line: AgentActivityLine }) {
  const color = LINE_COLORS[line.kind];
  const label = LINE_LABELS[line.kind];
  const isFile = line.kind === "file";
  const isStreamingText = line.kind === "assistant";

  return (
    <div
      data-testid={`agent-activity-${line.kind}`}
      data-run-id={line.runId}
      className="grid grid-cols-[52px_46px_minmax(0,1fr)] gap-x-1.5 px-2 py-[3px] font-mono text-[11px] leading-[1.55]"
    >
      <span
        className="select-none text-right tabular-nums"
        style={{ color: "var(--text-muted)" }}
      >
        {formatTime(line.timestamp)}
      </span>
      <span
        className="select-none font-semibold"
        style={{ color }}
        aria-label={`${label} output`}
      >
        {label}
      </span>
      <span className="min-w-0">
        <span
          className={[
            "whitespace-pre-wrap break-words",
            isFile ? "font-semibold" : "",
          ].join(" ")}
          style={{ color: isStreamingText ? "var(--text-primary)" : color }}
        >
          {isFile ? (
            <span className="inline-flex max-w-full items-start gap-1">
              <FileCode2
                className="mt-[2px] h-3 w-3 shrink-0"
                aria-hidden="true"
              />
              <span className="break-all">{line.text}</span>
            </span>
          ) : (
            line.text
          )}
        </span>
        {line.streaming ? (
          <span
            className="ml-0.5 inline-block h-3 w-1.5 animate-pulse align-middle"
            style={{ backgroundColor: "var(--accent-blue)" }}
            aria-hidden="true"
          />
        ) : null}
        {line.detail ? (
          <span
            className="mt-0.5 block whitespace-pre-wrap break-words text-[10px] leading-snug"
            style={{ color: "var(--text-muted)" }}
          >
            {line.detail}
          </span>
        ) : null}
      </span>
    </div>
  );
}

export interface AgentTerminalProps {
  /** Avoids scrolling while the panel is hidden behind another tab. */
  visible?: boolean;
  className?: string;
}

/**
 * Live, human-readable terminal feed for agent runs.
 *
 * Unlike the interactive shell, this view is driven by structured
 * `agent:chat-event` messages: process start, assistant text, tool calls,
 * edited files, completion, errors, and stops.
 */
export function AgentTerminal({
  visible = true,
  className = "",
}: AgentTerminalProps) {
  const lines = useAgentActivityStore((state) => state.lines);
  const activeRunIds = useAgentActivityStore((state) => state.activeRunIds);
  const runs = useAgentActivityStore((state) => state.runs);
  const lastRunId = useAgentActivityStore((state) => state.lastRunId);
  const clear = useAgentActivityStore((state) => state.clear);

  const endRef = useRef<HTMLDivElement | null>(null);
  const running = activeRunIds.length > 0;
  const lastRun = lastRunId ? runs[lastRunId] : undefined;
  const fileCount = useMemo(
    () => lines.filter((line) => line.kind === "file").length,
    [lines]
  );

  useEffect(() => {
    if (!visible) return;
    const target = endRef.current;
    if (target && typeof target.scrollIntoView === "function") {
      target.scrollIntoView({ block: "end" });
    }
  }, [lines, visible]);

  return (
    <div
      className={`flex h-full min-h-0 min-w-0 flex-1 flex-col ${className}`}
      data-testid="agent-terminal"
      style={{ backgroundColor: "var(--bg-panel)" }}
    >
      <div
        className="flex shrink-0 items-center justify-between gap-2 border-b px-2.5 py-2"
        style={{
          borderColor: "var(--border-subtle)",
          backgroundColor: "var(--bg-panel)",
        }}
      >
        <div className="flex min-w-0 items-center gap-1.5">
          <span
            className={`h-1.5 w-1.5 shrink-0 rounded-full ${running ? "animate-pulse" : ""}`}
            style={{
              backgroundColor: running
                ? "var(--accent-success)"
                : "var(--text-muted)",
            }}
            aria-hidden="true"
          />
          <span
            className="truncate text-[11px] font-semibold"
            style={{ color: "var(--text-primary)" }}
          >
            Agent Process
          </span>
          <span
            data-testid="agent-terminal-status"
            className="shrink-0 rounded-[3px] px-1.5 py-0.5 text-[10px] font-semibold leading-none"
            style={{
              color: running
                ? "var(--accent-success)"
                : "var(--text-secondary)",
              backgroundColor: "var(--bg-surface)",
            }}
          >
            {running ? "Running" : "Idle"}
          </span>
        </div>

        <div className="flex shrink-0 items-center gap-1">
          {fileCount > 0 ? (
            <span
              data-testid="agent-file-count"
              className="rounded-[3px] px-1.5 py-0.5 font-mono text-[9px] font-semibold leading-none tabular-nums"
              style={{
                backgroundColor: "var(--bg-elevated)",
                color: "var(--accent-success)",
              }}
              title={`${fileCount} file${fileCount === 1 ? "" : "s"} edited`}
            >
              {fileCount} file{fileCount === 1 ? "" : "s"}
            </span>
          ) : null}
          <button
            type="button"
            onClick={clear}
            title="Clear agent process output"
            aria-label="Clear agent process output"
            className="flex h-6 items-center gap-1 rounded-[4px] border px-1.5 text-[10px] font-medium transition-colors hover:bg-[var(--bg-elevated)] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent-blue)]"
            style={{
              backgroundColor: "var(--bg-elevated)",
              borderColor: "var(--border-subtle)",
              color: "var(--text-secondary)",
            }}
          >
            <Eraser className="h-3 w-3" aria-hidden="true" />
            Clear
          </button>
        </div>
      </div>

      {lastRun ? (
        <div
          className="flex shrink-0 items-center gap-1.5 border-b px-2.5 py-1.5 text-[10px]"
          style={{
            borderColor: "var(--border-subtle)",
            backgroundColor: "var(--bg-surface)",
            color: "var(--text-secondary)",
          }}
        >
          <span
            className="shrink-0 font-semibold"
            style={{ color: "var(--track-motion)" }}
          >
            {AI_PROVIDER_LABELS[lastRun.providerId] ?? lastRun.providerId}
          </span>
          <span className="truncate" title={lastRun.prompt || lastRun.runId}>
            {lastRun.prompt || lastRun.runId}
          </span>
          {running ? (
            <Loader2
              className="h-3 w-3 shrink-0 animate-spin"
              aria-hidden="true"
              style={{ color: "var(--accent-amber)" }}
            />
          ) : null}
        </div>
      ) : null}

      <div
        role="log"
        aria-label="Agent process output"
        aria-live="polite"
        data-testid="agent-terminal-output"
        className="min-h-0 flex-1 overflow-y-auto py-1"
        style={{ backgroundColor: "var(--bg-sunken)" }}
      >
        {lines.length === 0 ? (
          <div
            className="flex h-full min-h-[140px] flex-col items-center justify-center gap-1.5 px-5 text-center"
            style={{ color: "var(--text-muted)" }}
          >
            <TerminalSquare
              className="h-5 w-5"
              aria-hidden="true"
              style={{ color: "var(--accent-blue)" }}
            />
            <p className="text-[12px] font-semibold">
              No agent activity yet
            </p>
            <p className="text-[11px] leading-relaxed">
              Send a prompt from Assistant. Tool calls, commands, edited files,
              and the agent&apos;s output will stream here live.
            </p>
          </div>
        ) : (
          <>
            {lines.map((line) => (
              <ActivityLine key={line.id} line={line} />
            ))}
            <div ref={endRef} />
          </>
        )}
      </div>
    </div>
  );
}

export default AgentTerminal;
