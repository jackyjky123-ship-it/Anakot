import { create } from "zustand";
import type { AgentChatEvent, AiProviderId } from "../types/agent";
import { AI_PROVIDER_LABELS } from "../lib/aiModels";

export type AgentActivityLineKind =
  | "prompt"
  | "started"
  | "assistant"
  | "tool"
  | "file"
  | "completed"
  | "error"
  | "stopped"
  | "info";

export interface AgentActivityLine {
  id: string;
  runId: string;
  providerId: AiProviderId;
  kind: AgentActivityLineKind;
  text: string;
  detail?: string;
  timestamp: string;
  /** True while assistant text is still streaming into this line. */
  streaming?: boolean;
}

export interface AgentRunMeta {
  runId: string;
  providerId: AiProviderId;
  prompt: string;
  startedAt: string;
}

export interface AgentActivityState {
  runs: Record<string, AgentRunMeta>;
  activeRunIds: string[];
  finishedRunIds: string[];
  lines: AgentActivityLine[];
  lastRunId: string | null;
  /** Increments whenever a new prompt starts, used to focus the terminal. */
  runNonce: number;
  beginRun: (input: {
    runId: string;
    providerId: AiProviderId;
    prompt: string;
  }) => void;
  handleEvent: (event: AgentChatEvent) => void;
  remapRunId: (from: string, to: string) => void;
  failRun: (runId: string, providerId: AiProviderId, message: string) => void;
  markStopped: (runId: string, message?: string) => void;
  clear: () => void;
  reset: () => void;
}

const MAX_ACTIVITY_LINES = 800;

let lineSeed = 0;

function nextLineId(prefix: string): string {
  lineSeed += 1;
  return `${prefix}_${Date.now().toString(36)}_${lineSeed}`;
}

function capLines(lines: AgentActivityLine[]): AgentActivityLine[] {
  if (lines.length <= MAX_ACTIVITY_LINES) return lines;
  return lines.slice(lines.length - MAX_ACTIVITY_LINES);
}

function providerLabel(providerId: AiProviderId): string {
  return AI_PROVIDER_LABELS[providerId] ?? providerId;
}

function withActive(activeRunIds: string[], runId: string): string[] {
  return activeRunIds.includes(runId)
    ? activeRunIds
    : [...activeRunIds, runId];
}

function withoutActive(activeRunIds: string[], runId: string): string[] {
  return activeRunIds.filter((id) => id !== runId);
}

function stopStreaming(
  lines: AgentActivityLine[],
  runId: string
): AgentActivityLine[] {
  let changed = false;
  const next = lines.map((line) => {
    if (line.runId !== runId || !line.streaming) return line;
    changed = true;
    return { ...line, streaming: false };
  });
  return changed ? next : lines;
}

function initialData() {
  return {
    runs: {} as Record<string, AgentRunMeta>,
    activeRunIds: [] as string[],
    finishedRunIds: [] as string[],
    lines: [] as AgentActivityLine[],
    lastRunId: null as string | null,
    runNonce: 0,
  };
}

export const useAgentActivityStore = create<AgentActivityState>()((set, get) => ({
  ...initialData(),

  beginRun: ({ runId, providerId, prompt }) => {
    const state = get();
    const timestamp = new Date().toISOString();
    const trimmedPrompt = prompt.trim();
    const knownRun = state.runs[runId];
    const lines = knownRun
      ? state.lines
      : capLines([
          ...state.lines,
          {
            id: nextLineId("prompt"),
            runId,
            providerId,
            kind: "prompt",
            text: trimmedPrompt || "(empty prompt)",
            timestamp,
          },
        ]);

    set({
      runs: knownRun
        ? state.runs
        : {
            ...state.runs,
            [runId]: {
              runId,
              providerId,
              prompt: trimmedPrompt,
              startedAt: timestamp,
            },
          },
      activeRunIds: withActive(state.activeRunIds, runId),
      lines,
      lastRunId: runId,
      runNonce: knownRun ? state.runNonce : state.runNonce + 1,
    });
  },

  handleEvent: (event) => {
    const state = get();
    const runId = event.runId;
    if (state.finishedRunIds.includes(runId)) {
      return;
    }
    const providerId = event.providerId;
    const timestamp = event.timestamp || new Date().toISOString();
    const text = (event.text ?? "").trim();
    const runs = state.runs[runId]
      ? state.runs
      : {
          ...state.runs,
          [runId]: {
            runId,
            providerId,
            prompt: "",
            startedAt: timestamp,
          },
        };

    let activeRunIds = withActive(state.activeRunIds, runId);
    let finishedRunIds = state.finishedRunIds;
    let lines = state.lines;

    const push = (
      kind: AgentActivityLineKind,
      lineText: string,
      detail?: string,
      streaming = false
    ) => {
      lines = capLines([
        ...lines,
        {
          id: nextLineId(kind),
          runId,
          providerId,
          kind,
          text: lineText,
          detail,
          timestamp,
          ...(streaming ? { streaming: true } : {}),
        },
      ]);
    };

    switch (event.kind) {
      case "started": {
        const detail =
          text && text.toLowerCase() !== "session started" ? text : undefined;
        push(
          "started",
          `Process started · ${providerLabel(providerId)}`,
          detail
        );
        break;
      }
      case "delta": {
        const delta = event.text ?? "";
        if (!delta) return;
        const last = lines[lines.length - 1];
        if (
          last &&
          last.runId === runId &&
          last.kind === "assistant" &&
          last.streaming
        ) {
          lines = [
            ...lines.slice(0, -1),
            { ...last, text: last.text + delta, timestamp },
          ];
        } else {
          push("assistant", delta, undefined, true);
        }
        break;
      }
      case "tool_use": {
        const toolName = event.toolName?.trim() || "tool";
        const detail = text && text !== toolName ? text : event.filePath;
        push("tool", toolName, detail);
        break;
      }
      case "file_changed": {
        const path = event.filePath?.trim() || text || "Unknown file";
        const detail = event.toolName ? `via ${event.toolName}` : undefined;
        push("file", path, detail);
        break;
      }
      case "completed": {
        lines = stopStreaming(lines, runId);
        push("completed", text || "Completed");
        activeRunIds = withoutActive(activeRunIds, runId);
        finishedRunIds = withActive(finishedRunIds, runId);
        break;
      }
      case "error": {
        lines = stopStreaming(lines, runId);
        push("error", text || "Agent run failed");
        activeRunIds = withoutActive(activeRunIds, runId);
        finishedRunIds = withActive(finishedRunIds, runId);
        break;
      }
      case "stopped": {
        lines = stopStreaming(lines, runId);
        push("stopped", text || "Stopped by user");
        activeRunIds = withoutActive(activeRunIds, runId);
        finishedRunIds = withActive(finishedRunIds, runId);
        break;
      }
      default:
        return;
    }

    set({
      runs,
      activeRunIds,
      finishedRunIds,
      lines: capLines(lines),
      lastRunId: runId,
    });
  },

  remapRunId: (from, to) => {
    if (!from || !to || from === to) return;
    const state = get();
    const fromRun = state.runs[from];
    if (!fromRun) return;
    const { [from]: _removed, ...remainingRuns } = state.runs;
    set({
      runs: {
        ...remainingRuns,
        [to]: { ...fromRun, runId: to },
      },
      activeRunIds: state.activeRunIds.map((id) => (id === from ? to : id)),
      finishedRunIds: state.finishedRunIds.map((id) => (id === from ? to : id)),
      lines: state.lines.map((line) =>
        line.runId === from ? { ...line, runId: to } : line
      ),
      lastRunId: state.lastRunId === from ? to : state.lastRunId,
    });
  },

  failRun: (runId, providerId, message) => {
    const state = get();
    const timestamp = new Date().toISOString();
    const trimmed = message.trim() || "Could not start agent";
    const last = state.lines[state.lines.length - 1];
    if (
      state.finishedRunIds.includes(runId) ||
      (last &&
        last.runId === runId &&
        (last.kind === "error" || last.kind === "stopped"))
    ) {
      set({
        activeRunIds: withoutActive(state.activeRunIds, runId),
        finishedRunIds: withActive(state.finishedRunIds, runId),
        lines: stopStreaming(state.lines, runId),
      });
      return;
    }
    set({
      runs: state.runs[runId]
        ? state.runs
        : {
            ...state.runs,
            [runId]: {
              runId,
              providerId,
              prompt: "",
              startedAt: timestamp,
            },
          },
      activeRunIds: withoutActive(state.activeRunIds, runId),
      finishedRunIds: withActive(state.finishedRunIds, runId),
      lines: capLines([
        ...stopStreaming(state.lines, runId),
        {
          id: nextLineId("error"),
          runId,
          providerId,
          kind: "error",
          text: trimmed,
          timestamp,
        },
      ]),
      lastRunId: runId,
    });
  },

  markStopped: (runId, message = "Stopped by user") => {
    const state = get();
    const last = state.lines[state.lines.length - 1];
    if (
      state.finishedRunIds.includes(runId) ||
      (last && last.runId === runId && last.kind === "stopped")
    ) {
      set({
        activeRunIds: withoutActive(state.activeRunIds, runId),
        finishedRunIds: withActive(state.finishedRunIds, runId),
        lines: stopStreaming(state.lines, runId),
      });
      return;
    }
    const run = state.runs[runId];
    if (!run) {
      set({
        activeRunIds: withoutActive(state.activeRunIds, runId),
        finishedRunIds: withActive(state.finishedRunIds, runId),
      });
      return;
    }
    set({
      activeRunIds: withoutActive(state.activeRunIds, runId),
      finishedRunIds: withActive(state.finishedRunIds, runId),
      lines: capLines([
        ...stopStreaming(state.lines, runId),
        {
          id: nextLineId("stopped"),
          runId,
          providerId: run.providerId,
          kind: "stopped",
          text: message,
          timestamp: new Date().toISOString(),
        },
      ]),
    });
  },

  clear: () => {
    set({ lines: [], lastRunId: null });
  },

  reset: () => {
    set(initialData());
  },
}));
