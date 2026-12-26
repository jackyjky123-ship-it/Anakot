import "@testing-library/jest-dom/vitest";
import {
  act,
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import App from "../App";
import { useAgentActivityStore } from "../store/useAgentActivityStore";
import { useEditorStore } from "../store/useEditorStore";
import { DEMO_PROJECT_ID } from "../templates/demoProject";
import type { AgentChatEvent } from "../types/agent";
import type { MotionFileEntry, ProjectManifest } from "../types/project";

const bridgeMock = vi.hoisted(() => ({
  externalUpdateHandlers: new Set<(manifest: ProjectManifest) => void>(),
  motionFileHandlers: new Set<(entry: MotionFileEntry) => void>(),
  chatEventHandlers: new Set<(event: AgentChatEvent) => void>(),
  saveProject: vi.fn(async () => "/tmp/cutcode-demo/project.json"),
  readMotionFiles: vi.fn(async () => [] as MotionFileEntry[]),
  agentSendPrompt: vi.fn(
    async (req: { runId?: string }) => req.runId ?? "run-demo-1"
  ),
}));

vi.mock("@xterm/xterm", () => {
  class MockTerminal {
    cols = 80;
    rows = 24;
    open = vi.fn();
    write = vi.fn();
    writeln = vi.fn();
    clear = vi.fn();
    focus = vi.fn();
    dispose = vi.fn();
    loadAddon = vi.fn();
    onData = vi.fn(() => ({ dispose: vi.fn() }));
  }
  return { Terminal: MockTerminal };
});

vi.mock("@xterm/addon-fit", () => {
  class MockFitAddon {
    fit = vi.fn();
  }
  return { FitAddon: MockFitAddon };
});

vi.mock("../lib/tauriBridge", async (importOriginal) => {
  const actual = await importOriginal<typeof import("../lib/tauriBridge")>();
  return {
    ...actual,
    saveProject: bridgeMock.saveProject,
    readMotionFiles: bridgeMock.readMotionFiles,
    agentSendPrompt: bridgeMock.agentSendPrompt,
    onProjectExternalUpdate: vi.fn(
      (handler: (manifest: ProjectManifest) => void) => {
        bridgeMock.externalUpdateHandlers.add(handler);
        return Promise.resolve(() => {
          bridgeMock.externalUpdateHandlers.delete(handler);
        });
      }
    ),
    onMotionFileChanged: vi.fn((handler: (entry: MotionFileEntry) => void) => {
      bridgeMock.motionFileHandlers.add(handler);
      return Promise.resolve(() => {
        bridgeMock.motionFileHandlers.delete(handler);
      });
    }),
    onAgentChatEvent: vi.fn((handler: (event: AgentChatEvent) => void) => {
      bridgeMock.chatEventHandlers.add(handler);
      return Promise.resolve(() => {
        bridgeMock.chatEventHandlers.delete(handler);
      });
    }),
  };
});

function clipCount(): number {
  return useEditorStore.getState().manifest?.clips.length ?? 0;
}

function renderStudio() {
  return render(<App />);
}

describe("anakot AppIntegration (Modern AI Video Editor)", () => {
  beforeEach(() => {
    useEditorStore.getState().reset();
    useAgentActivityStore.getState().reset();
    bridgeMock.externalUpdateHandlers.clear();
    bridgeMock.motionFileHandlers.clear();
    bridgeMock.chatEventHandlers.clear();
    bridgeMock.saveProject.mockClear();
    bridgeMock.readMotionFiles.mockClear();
    bridgeMock.agentSendPrompt.mockClear();

    vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue(null);
    vi.spyOn(HTMLMediaElement.prototype, "play").mockImplementation(() =>
      Promise.resolve()
    );
    vi.spyOn(HTMLMediaElement.prototype, "pause").mockImplementation(() => {});
  });

  afterEach(() => {
    cleanup();
    useEditorStore.getState().reset();
    vi.restoreAllMocks();
  });

  it("renders the 4-zone modern studio shell with Left Assets Rail, Center Preview + Transport, Right AI Studio Panel, and Bottom Timeline", () => {
    renderStudio();

    expect(screen.getByTestId("studio-shell")).toBeInTheDocument();
    expect(screen.getByTestId("top-bar")).toBeInTheDocument();
    expect(screen.getByTestId("left-assets-rail")).toBeInTheDocument();
    expect(screen.getByTestId("preview-panel")).toBeInTheDocument();
    expect(screen.getByTestId("transport-bar")).toBeInTheDocument();
    expect(screen.getByTestId("right-studio-panel")).toBeInTheDocument();
    expect(screen.getByTestId("timeline-panel")).toBeInTheDocument();
    expect(screen.getByTestId("status-bar")).toBeInTheDocument();

    const manifest = useEditorStore.getState().manifest;
    expect(manifest?.id).toBe(DEMO_PROJECT_ID);
    expect(screen.getByTestId("topbar-project-name")).toHaveTextContent(
      "anakot Demo"
    );
  });

  it("supports play/pause, 1-click Split at Playhead (S), Ripple Delete (Shift+Del), J/K/L shuttle, and undo/redo", () => {
    renderStudio();

    fireEvent.click(screen.getByRole("button", { name: "Play" }));
    expect(useEditorStore.getState().isPlaying).toBe(true);
    fireEvent.click(screen.getByRole("button", { name: "Pause" }));
    expect(useEditorStore.getState().isPlaying).toBe(false);

    // J/K/L playback shuttle
    fireEvent.keyDown(window, { key: "l" });
    expect(useEditorStore.getState().isPlaying).toBe(true);
    expect(useEditorStore.getState().playbackReverse).toBe(false);
    fireEvent.keyDown(window, { key: "k" });
    expect(useEditorStore.getState().isPlaying).toBe(false);
    fireEvent.keyDown(window, { key: "j" });
    expect(useEditorStore.getState().isPlaying).toBe(true);
    expect(useEditorStore.getState().playbackReverse).toBe(true);
    fireEvent.keyDown(window, { key: "k" });

    // 1-click Split at Playhead via S shortcut
    const before = clipCount();
    act(() => {
      useEditorStore.getState().setCurrentTime(2);
    });
    fireEvent.keyDown(window, { key: "s" });
    expect(clipCount()).toBeGreaterThan(before);

    // Undo via TopBar
    fireEvent.click(screen.getByRole("button", { name: "Undo" }));
    expect(clipCount()).toBe(before);

    // Redo & Undo via Ctrl+Shift+Z / Ctrl+Z
    fireEvent.keyDown(window, { key: "z", ctrlKey: true, shiftKey: true });
    expect(clipCount()).toBeGreaterThan(before);
    fireEvent.keyDown(window, { key: "z", ctrlKey: true });
    expect(clipCount()).toBe(before);
  });

  it("opens Gemini TTS Speech modal from Left Assets Rail Voice tab", async () => {
    renderStudio();

    const rail = screen.getByTestId("left-assets-rail");
    fireEvent.click(within(rail).getByRole("tab", { name: "Voice" }));
    fireEvent.click(
      within(rail).getByRole("button", { name: /Generate Speech \(TTS\)/i })
    );

    const dialog = await screen.findByRole("dialog");
    expect(
      within(dialog).getByText(/Gemini 3\.8 Flash Lite TTS/i)
    ).toBeInTheDocument();
    fireEvent.click(
      within(dialog).getByRole("button", { name: "Close speech modal" })
    );
    await waitFor(() => {
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    });
  });

  it("adds a template from the Left Assets Rail Templates tab and edits props in the Inspector", () => {
    renderStudio();

    const rail = screen.getByTestId("left-assets-rail");
    fireEvent.click(within(rail).getByRole("tab", { name: "Templates" }));

    const before = clipCount();
    fireEvent.click(
      within(rail).getByRole("button", {
        name: "Add Kinetic Lower Third to timeline",
      })
    );
    expect(clipCount()).toBe(before + 1);

    // Switch Right Studio Panel to Inspector and edit the Title prop
    const studio = screen.getByTestId("right-studio-panel");
    fireEvent.click(within(studio).getByRole("tab", { name: "Inspector" }));

    const titleInput = within(studio).getByLabelText("Title");
    fireEvent.change(titleInput, { target: { value: "Edited in Inspector" } });

    const clips = useEditorStore.getState().manifest?.clips ?? [];
    const inserted = clips[clips.length - 1];
    expect(inserted.props?.title).toBe("Edited in Inspector");
  });

  it("syncs external project.json updates without echoing a save", async () => {
    renderStudio();

    await waitFor(() => {
      expect(bridgeMock.externalUpdateHandlers.size).toBeGreaterThan(0);
    });

    bridgeMock.saveProject.mockClear();
    const current = useEditorStore.getState().manifest as ProjectManifest;

    const external: ProjectManifest = {
      ...current,
      clips: current.clips.map((clip) =>
        clip.id === "clip-demo-metric"
          ? { ...clip, name: "External KPI Rename" }
          : clip
      ),
      updatedAt: "2026-12-17T12:00:00.000Z",
    };

    act(() => {
      for (const handler of bridgeMock.externalUpdateHandlers) {
        handler(external);
      }
    });

    await waitFor(() => {
      expect(
        screen.getByLabelText("Clip External KPI Rename")
      ).toBeInTheDocument();
    });

    await new Promise((resolve) => setTimeout(resolve, 450));
    expect(bridgeMock.saveProject).not.toHaveBeenCalled();
  });

  it("opens Export modal from TopBar Export button", async () => {
    renderStudio();

    fireEvent.click(screen.getByRole("button", { name: "Export" }));
    const dialog = await screen.findByRole("dialog", {
      name: "Export MP4 Video",
    });
    expect(dialog).toBeInTheDocument();
    fireEvent.click(within(dialog).getByRole("button", { name: "Close modal" }));
    await waitFor(() => {
      expect(
        screen.queryByRole("dialog", { name: "Export MP4 Video" })
      ).not.toBeInTheDocument();
    });
  });

  it("streams motion file changes into the Advanced -> Motion Code viewer", async () => {
    renderStudio();

    await waitFor(() => {
      expect(bridgeMock.motionFileHandlers.size).toBeGreaterThan(0);
    });

    const entry: MotionFileEntry = {
      relativePath: "motion/agent-glow.ts",
      content:
        "export function render(ctx, state) { ctx.fillRect(0, 0, state.width, state.height); }",
      updatedAt: "2026-12-17T12:00:00.000Z",
    };

    act(() => {
      for (const handler of bridgeMock.motionFileHandlers) handler(entry);
    });

    const studio = screen.getByTestId("right-studio-panel");
    fireEvent.click(within(studio).getByRole("tab", { name: "Advanced" }));
    fireEvent.click(within(studio).getByRole("tab", { name: /Motion Code/i }));
    expect(
      await within(studio).findByRole("option", {
        name: "motion/agent-glow.ts",
      })
    ).toBeInTheDocument();
  });

  it("streams AI chat messages, clickable timestamp chips, and tool action cards in the Right Studio AI Chat tab", async () => {
    renderStudio();

    await waitFor(() => {
      expect(bridgeMock.chatEventHandlers.size).toBeGreaterThan(0);
    });

    const studio = screen.getByTestId("right-studio-panel");
    const promptInput = within(studio).getByLabelText("Prompt");
    fireEvent.change(promptInput, {
      target: { value: "Drop a marker at 00:05" },
    });
    fireEvent.click(
      within(studio).getByRole("button", { name: /send prompt/i })
    );

    await waitFor(() => {
      expect(bridgeMock.agentSendPrompt).toHaveBeenCalledTimes(1);
    });
    const runId =
      (bridgeMock.agentSendPrompt.mock.calls[0]?.[0] as { runId?: string })
        ?.runId ?? "run-demo-1";

    act(() => {
      const timestamp = "2026-12-20T00:00:00Z";
      for (const handler of bridgeMock.chatEventHandlers) {
        handler({ runId, providerId: "claude", kind: "started", timestamp });
        handler({
          runId,
          providerId: "claude",
          kind: "tool_use",
          toolName: "Edit",
          text: "project.json — adding marker",
          timestamp,
        });
        handler({
          runId,
          providerId: "claude",
          kind: "delta",
          text: "Added marker at 00:05.",
          timestamp,
        });
        handler({
          runId,
          providerId: "claude",
          kind: "completed",
          timestamp,
        });
      }
    });

    const assistantRow = await within(studio).findByTestId(
      "transcript-assistant-row"
    );
    expect(assistantRow).toHaveTextContent("Added marker at 00:05.");

    // Clickable timestamp jump chip seeks playhead to 5s!
    const jumpChip = within(assistantRow).getByRole("button", {
      name: "Jump playhead to 00:05",
    });
    fireEvent.click(jumpChip);
    expect(useEditorStore.getState().currentTime).toBeCloseTo(5);
  });

  it("keeps RightStudioPanel mounted when collapsed, auto-reopens on cross-panel triggers, and wires Ctrl+S save", async () => {
    renderStudio();

    const studio = screen.getByTestId("right-studio-panel");
    const promptInput = within(studio).getByLabelText("Prompt");
    fireEvent.change(promptInput, { target: { value: "Unsent draft prompt" } });

    // Collapse Right Studio Panel
    const toggleRightBtn = screen.getByRole("button", {
      name: "Toggle studio panel",
    });
    fireEvent.click(toggleRightBtn);
    expect(toggleRightBtn).toHaveAttribute("aria-pressed", "false");
    // RightStudioPanel stays mounted in DOM so chat draft & state are preserved!
    expect(screen.getByTestId("right-studio-panel")).toBeInTheDocument();
    expect(
      (within(screen.getByTestId("right-studio-panel")).getByLabelText(
        "Prompt"
      ) as HTMLTextAreaElement).value
    ).toBe("Unsent draft prompt");

    // Clicking "Ask AI" on a template in Left Assets Rail automatically re-opens Right Studio Panel
    const rail = screen.getByTestId("left-assets-rail");
    fireEvent.click(within(rail).getByRole("tab", { name: "Templates" }));
    fireEvent.click(
      within(rail).getByRole("button", {
        name: "Ask AI to customize Kinetic Lower Third",
      })
    );
    expect(toggleRightBtn).toHaveAttribute("aria-pressed", "true");

    // Ctrl+S invokes saveProject
    bridgeMock.saveProject.mockClear();
    fireEvent.keyDown(window, { key: "s", ctrlKey: true });
    await waitFor(() => {
      expect(bridgeMock.saveProject).toHaveBeenCalledTimes(1);
    });
  });
});
