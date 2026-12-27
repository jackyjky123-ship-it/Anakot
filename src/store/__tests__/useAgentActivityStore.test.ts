import { beforeEach, describe, expect, it } from "vitest";
import { useAgentActivityStore } from "../useAgentActivityStore";

const timestamp = "2026-12-19T10:00:00.000Z";

describe("useAgentActivityStore", () => {
  beforeEach(() => {
    useAgentActivityStore.getState().reset();
  });

  it("records prompt, streamed text, tool calls, and file edits for a run", () => {
    const store = useAgentActivityStore.getState();
    store.beginRun({
      runId: "run-1",
      providerId: "claude",
      prompt: "Add a lower third",
    });
    store.handleEvent({
      runId: "run-1",
      providerId: "claude",
      kind: "started",
      timestamp,
    });
    store.handleEvent({
      runId: "run-1",
      providerId: "claude",
      kind: "delta",
      text: "Writing ",
      timestamp,
    });
    store.handleEvent({
      runId: "run-1",
      providerId: "claude",
      kind: "delta",
      text: "motion code.",
      timestamp,
    });
    store.handleEvent({
      runId: "run-1",
      providerId: "claude",
      kind: "tool_use",
      toolName: "Write",
      filePath: "motion/lower_third.ts",
      timestamp,
    });
    store.handleEvent({
      runId: "run-1",
      providerId: "claude",
      kind: "file_changed",
      toolName: "Write",
      filePath: "motion/lower_third.ts",
      timestamp,
    });
    store.handleEvent({
      runId: "run-1",
      providerId: "claude",
      kind: "completed",
      text: "Completed",
      timestamp,
    });

    const state = useAgentActivityStore.getState();
    expect(state.lines.map((line) => line.kind)).toEqual([
      "prompt",
      "started",
      "assistant",
      "tool",
      "file",
      "completed",
    ]);
    expect(
      state.lines.find((line) => line.kind === "assistant")?.text
    ).toBe("Writing motion code.");
    expect(state.lines.find((line) => line.kind === "tool")).toMatchObject({
      text: "Write",
      detail: "motion/lower_third.ts",
    });
    expect(state.lines.find((line) => line.kind === "file")).toMatchObject({
      text: "motion/lower_third.ts",
      detail: "via Write",
    });
    expect(state.activeRunIds).toEqual([]);
    expect(state.lastRunId).toBe("run-1");
  });

  it("remaps client run ids to backend run ids and handles failures and stops", () => {
    const store = useAgentActivityStore.getState();
    store.beginRun({
      runId: "client-run",
      providerId: "codex",
      prompt: "Trim the intro",
    });
    store.remapRunId("client-run", "run-1");

    expect(useAgentActivityStore.getState().runs["client-run"]).toBeUndefined();
    expect(useAgentActivityStore.getState().runs["run-1"]).toBeDefined();
    expect(useAgentActivityStore.getState().lines[0].runId).toBe("run-1");
    expect(useAgentActivityStore.getState().lastRunId).toBe("run-1");

    store.handleEvent({
      runId: "run-1",
      providerId: "codex",
      kind: "started",
      timestamp,
    });
    store.markStopped("run-1");
    let state = useAgentActivityStore.getState();
    expect(state.activeRunIds).toEqual([]);
    expect(state.lines[state.lines.length - 1].kind).toBe("stopped");

    store.beginRun({
      runId: "run-2",
      providerId: "codex",
      prompt: "Failed task",
    });
    store.failRun("run-2", "codex", "CLI not found");
    state = useAgentActivityStore.getState();
    expect(state.activeRunIds).toEqual([]);
    expect(state.lines[state.lines.length - 1]).toMatchObject({
      kind: "error",
      text: "CLI not found",
    });

    store.clear();
    expect(useAgentActivityStore.getState().lines).toEqual([]);
  });

  it("ignores late events after a run reaches a terminal state", () => {
    const store = useAgentActivityStore.getState();
    store.beginRun({
      runId: "run-term",
      providerId: "claude",
      prompt: "Apply fade",
    });
    store.handleEvent({
      runId: "run-term",
      providerId: "claude",
      kind: "error",
      text: "CLI crashed",
      timestamp,
    });
    const lineCountAfterError = useAgentActivityStore.getState().lines.length;
    expect(useAgentActivityStore.getState().activeRunIds).toEqual([]);

    // Late delta & completed events must not reopen or append to the run.
    store.handleEvent({
      runId: "run-term",
      providerId: "claude",
      kind: "delta",
      text: "Late output",
      timestamp,
    });
    store.handleEvent({
      runId: "run-term",
      providerId: "claude",
      kind: "completed",
      text: "Late completed",
      timestamp,
    });
    expect(useAgentActivityStore.getState().activeRunIds).toEqual([]);
    expect(useAgentActivityStore.getState().lines).toHaveLength(
      lineCountAfterError
    );
  });
});
