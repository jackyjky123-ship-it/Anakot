import "@testing-library/jest-dom/vitest";
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  agentSendPrompt,
  agentStop,
  appendAgentHistory,
  convertFileSrc,
  detectAiProviders,
  extractReferenceVideo,
  listAiModels,
  listLearnedSkillProposals,
  onAgentChatEvent,
  onPtyExit,
  onPtyOutput,
  openFileDialog,
  ptyKill,
  ptyWrite,
  readAgentHistory,
  readClipboardImages,
  readProjectPreferences,
  resolveLearnedSkillProposal,
  saveChatAttachment,
  startProviderLogin,
  writeProjectPreferences,
} from "../../../lib/tauriBridge";
import { useEditorStore } from "../../../store/useEditorStore";
import { useAgentActivityStore } from "../../../store/useAgentActivityStore";
import type {
  AgentChatEvent,
  AgentHistoryEntry,
  AgentPromptRequest,
  AiProviderInfo,
  LearnedSkillEntry,
  LearnedSkillProposal,
  PtyExitEvent,
  PtyOutputEvent,
} from "../../../types/agent";
import type {
  ProjectManifest,
  ProjectPreferences,
  ReferenceVideoInfo,
} from "../../../types/project";
import { AiChatPane } from "../AiChatPane";
import { extractDeviceCode, extractUrls } from "../ChatSignInModal";

vi.mock("../../../lib/tauriBridge", () => ({
  detectAiProviders: vi.fn(),
  listAiModels: vi.fn(),
  startProviderLogin: vi.fn(),
  onPtyOutput: vi.fn(),
  onPtyExit: vi.fn(),
  ptyWrite: vi.fn(),
  ptyKill: vi.fn(),
  openFileDialog: vi.fn(),
  extractReferenceVideo: vi.fn(),
  agentSendPrompt: vi.fn(),
  agentStop: vi.fn(),
  onAgentChatEvent: vi.fn(),
  convertFileSrc: vi.fn((path: string) => `asset://${path}`),
  readAgentHistory: vi.fn(),
  appendAgentHistory: vi.fn(),
  saveChatAttachment: vi.fn(),
  readClipboardImages: vi.fn(),
  readProjectPreferences: vi.fn(),
  writeProjectPreferences: vi.fn(),
  listLearnedSkillProposals: vi.fn(),
  resolveLearnedSkillProposal: vi.fn(),
  importMedia: vi.fn(),
}));

const mockedDetectAiProviders = vi.mocked(detectAiProviders);
const mockedListAiModels = vi.mocked(listAiModels);
const mockedStartProviderLogin = vi.mocked(startProviderLogin);
const mockedOnPtyOutput = vi.mocked(onPtyOutput);
const mockedOnPtyExit = vi.mocked(onPtyExit);
const mockedPtyWrite = vi.mocked(ptyWrite);
const mockedPtyKill = vi.mocked(ptyKill);
const mockedOpenFileDialog = vi.mocked(openFileDialog);
const mockedExtractReferenceVideo = vi.mocked(extractReferenceVideo);
const mockedAgentSendPrompt = vi.mocked(agentSendPrompt);
const mockedAgentStop = vi.mocked(agentStop);
const mockedOnAgentChatEvent = vi.mocked(onAgentChatEvent);
const mockedConvertFileSrc = vi.mocked(convertFileSrc);
const mockedReadAgentHistory = vi.mocked(readAgentHistory);
const mockedAppendAgentHistory = vi.mocked(appendAgentHistory);
const mockedSaveChatAttachment = vi.mocked(saveChatAttachment);
const mockedReadClipboardImages = vi.mocked(readClipboardImages);
const mockedReadProjectPreferences = vi.mocked(readProjectPreferences);
const mockedWriteProjectPreferences = vi.mocked(writeProjectPreferences);
const mockedListLearnedSkillProposals = vi.mocked(listLearnedSkillProposals);
const mockedResolveLearnedSkillProposal = vi.mocked(resolveLearnedSkillProposal);

function createProviders(): AiProviderInfo[] {
  return [
    {
      id: "claude",
      displayName: "Claude Code",
      binaryName: "claude",
      available: true,
      resolvedPath: "/usr/local/bin/claude",
      version: "1.2.3",
    },
    {
      id: "codex",
      displayName: "Codex",
      binaryName: "codex",
      available: true,
      resolvedPath: "/usr/bin/codex",
    },
    {
      id: "agy",
      displayName: "Antigravity",
      binaryName: "agy",
      available: false,
      installHint: "Install Antigravity CLI and ensure `agy` is on PATH.",
    },
    {
      id: "opencode",
      displayName: "OpenCode",
      binaryName: "opencode",
      available: false,
      installHint: "Install OpenCode CLI and ensure `opencode` is on PATH.",
    },
  ];
}

function createManifest(): ProjectManifest {
  return {
    version: "1.0.0",
    id: "proj-1",
    name: "Test Project",
    rootDir: "/tmp/proj",
    width: 1920,
    height: 1080,
    fps: 30,
    tracks: [
      {
        id: "track-motion",
        kind: "motion_gfx",
        name: "Motion GFX",
        muted: false,
        hidden: false,
        locked: false,
        order: 0,
      },
    ],
    clips: [
      {
        id: "clip-1",
        trackId: "track-motion",
        kind: "motion_gfx",
        name: "Kinetic Lower Third",
        timelineStart: 0,
        duration: 4,
        sourceIn: 0,
        transform: { x: 0, y: 0, scale: 1, rotation: 0, opacity: 1 },
        volume: 1,
      },
    ],
    templates: [],
    createdAt: "2026-12-17T00:00:00Z",
    updatedAt: "2026-12-17T00:00:00Z",
  };
}

function createReferenceVideo(frameCount = 8): ReferenceVideoInfo {
  return {
    id: "ref_123",
    sourcePath: "/videos/style.mp4",
    fileName: "style.mp4",
    duration: 12.5,
    width: 1920,
    height: 1080,
    fps: 30,
    framePaths: Array.from(
      { length: frameCount },
      (_, index) =>
        `.ai-editor/reference_frames/ref_${String(index + 1).padStart(2, "0")}.jpg`
    ),
  };
}

let chatEventHandler: ((event: AgentChatEvent) => void) | null = null;
let ptyOutputHandler: ((event: PtyOutputEvent) => void) | null = null;
let ptyExitHandler: ((event: PtyExitEvent) => void) | null = null;
let unlistenSpy: ReturnType<typeof vi.fn>;

beforeEach(() => {
  vi.clearAllMocks();
  try {
    const storage = window.localStorage;
    if (storage && typeof storage.clear === "function") storage.clear();
  } catch {
    // jsdom may run without a storage backend in this environment.
  }
  chatEventHandler = null;
  ptyOutputHandler = null;
  ptyExitHandler = null;
  unlistenSpy = vi.fn();
  useAgentActivityStore.getState().reset();

  const manifest = createManifest();
  useEditorStore.getState().reset();
  useEditorStore.getState().loadProject(manifest);
  useEditorStore.setState({
    projectRoot: "/tmp/proj",
    currentTime: 3.25,
    selectedClipIds: ["clip-1"],
  });

  mockedDetectAiProviders.mockResolvedValue(createProviders());
  mockedListAiModels.mockResolvedValue([]);
  mockedReadClipboardImages.mockResolvedValue([]);
  mockedStartProviderLogin.mockResolvedValue(undefined);
  mockedPtyWrite.mockResolvedValue(undefined);
  mockedPtyKill.mockResolvedValue(undefined);
  mockedOnPtyOutput.mockImplementation((handler) => {
    ptyOutputHandler = handler;
    return Promise.resolve(vi.fn());
  });
  mockedOnPtyExit.mockImplementation((handler) => {
    ptyExitHandler = handler;
    return Promise.resolve(vi.fn());
  });
  mockedOpenFileDialog.mockResolvedValue(null);
  mockedExtractReferenceVideo.mockResolvedValue(createReferenceVideo());
  mockedAgentSendPrompt.mockResolvedValue("run-1");
  mockedAgentStop.mockResolvedValue(undefined);
  mockedConvertFileSrc.mockImplementation((path: string) => `asset://${path}`);
  mockedReadAgentHistory.mockResolvedValue([]);
  mockedAppendAgentHistory.mockImplementation(async (_root, entry) => entry);
  mockedSaveChatAttachment.mockImplementation(async (root, fileName) => ({
    id: `att_${fileName}`,
    fileName,
    relativePath: `.ai-editor/attachments/${fileName}`,
    absolutePath: `${root}/.ai-editor/attachments/${fileName}`,
    mimeType: "image/png",
    sizeBytes: 128,
    createdAt: "2026-12-27T00:00:00Z",
  }));
  mockedReadProjectPreferences.mockResolvedValue({
    videoFormat: "16:9",
    voiceoverMode: "tts",
    onboardingCompleted: true,
  });
  mockedWriteProjectPreferences.mockImplementation(async (_root, prefs) => ({
    ...prefs,
    updatedAt: "2026-12-27T00:00:00Z",
  }));
  mockedListLearnedSkillProposals.mockResolvedValue([]);
  mockedResolveLearnedSkillProposal.mockResolvedValue(null);
  mockedOnAgentChatEvent.mockImplementation((handler) => {
    chatEventHandler = handler;
    return Promise.resolve(unlistenSpy as unknown as () => void);
  });
});

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

describe("AiChatPane", () => {
  it("switches between detected providers and sends the selected provider id", async () => {
    const user = userEvent.setup();
    render(<AiChatPane />);

    await waitFor(() => {
      expect(mockedDetectAiProviders).toHaveBeenCalledWith({});
    });

    const modelSelector = await screen.findByRole("combobox", {
      name: /AI provider/i,
    });
    await waitFor(() => {
      expect(modelSelector).toHaveTextContent("Claude Code");
      expect(modelSelector).toHaveTextContent("Available");
    });

    await user.click(modelSelector);
    const claudeOption = screen.getByRole("option", {
      name: /Claude Code \(available\)/i,
    });
    const codexOption = screen.getByRole("option", {
      name: /Codex \(available\)/i,
    });
    const antigravityOption = screen.getByRole("option", {
      name: /Antigravity \(unavailable\)/i,
    });

    expect(claudeOption).toHaveAttribute("aria-selected", "true");
    expect(codexOption).toHaveAttribute(
      "title",
      expect.stringContaining("/usr/bin/codex")
    );
    expect(antigravityOption).toHaveAttribute(
      "title",
      expect.stringContaining("Install Antigravity CLI")
    );

    await user.click(codexOption);
    expect(screen.queryByRole("listbox")).not.toBeInTheDocument();
    expect(modelSelector).toHaveTextContent("Codex");
    expect(modelSelector).toHaveAttribute("aria-expanded", "false");

    const modelSelect = screen.getByRole("combobox", { name: /AI model/i });
    await user.click(modelSelect);
    await user.click(screen.getByRole("option", { name: /^GPT-5\.3 Codex$/i }));

    await user.type(screen.getByLabelText("Prompt"), "Trim the intro");
    await user.click(screen.getByRole("button", { name: /send prompt/i }));

    await waitFor(() => {
      expect(mockedAgentSendPrompt).toHaveBeenCalledTimes(1);
    });

    const request = mockedAgentSendPrompt.mock.calls[0][0] as AgentPromptRequest;
    expect(request.providerId).toBe("codex");
    expect(request.model).toBe("gpt-5.3-codex");
    expect(request.prompt).toBe("Trim the intro");
    expect(request.projectRoot).toBe("/tmp/proj");
    expect(request.runId).toBeTruthy();
  });

  it("prefers authenticated providers by default and surfaces login-required hints", async () => {
    const user = userEvent.setup();
    const providers = createProviders();
    providers[0] = {
      ...providers[0],
      authenticated: false,
      authHint:
        "Claude Code is installed but not logged in. Run `claude` and complete `/login`.",
    };
    providers[1] = {
      ...providers[1],
      available: false,
      resolvedPath: undefined,
      installHint: "Install OpenAI Codex CLI (`npm i -g @openai/codex`).",
    };
    providers[2] = {
      id: "agy",
      displayName: "Antigravity",
      binaryName: "agy",
      available: true,
      authenticated: true,
      resolvedPath: "/usr/bin/agy",
    };
    mockedDetectAiProviders.mockResolvedValue(providers);

    render(<AiChatPane />);

    const modelSelector = await screen.findByRole("combobox", {
      name: /AI provider/i,
    });
    await waitFor(() => {
      expect(modelSelector).toHaveTextContent("Antigravity");
      expect(modelSelector).toHaveTextContent("Available");
    });

    await user.click(modelSelector);
    const antigravityOption = screen.getByRole("option", {
      name: /Antigravity \(available\)/i,
    });
    const claudeOption = screen.getByRole("option", {
      name: /Claude Code \(login required\)/i,
    });
    expect(antigravityOption).toHaveAttribute("aria-selected", "true");
    expect(claudeOption).toHaveAttribute(
      "title",
      expect.stringContaining("not logged in")
    );

    await user.click(claudeOption);
    expect(modelSelector).toHaveTextContent("Claude Code");
    expect(modelSelector).toHaveTextContent("Login required");
    expect(screen.getByRole("note")).toHaveTextContent(
      "Claude Code is installed but not logged in"
    );
  });

  it("supports keyboard selection and Escape in the model selector", async () => {
    const user = userEvent.setup();
    render(<AiChatPane />);

    const modelSelector = await screen.findByRole("combobox", {
      name: /AI provider/i,
    });
    await waitFor(() => expect(modelSelector).toHaveTextContent("Claude Code"));

    modelSelector.focus();
    await user.keyboard("{ArrowDown}");
    expect(modelSelector).toHaveAttribute("aria-expanded", "true");
    await user.keyboard("{ArrowDown}");
    await user.keyboard("{Enter}");

    expect(modelSelector).toHaveAttribute("aria-expanded", "false");
    expect(modelSelector).toHaveTextContent("Codex");

    await user.keyboard("{ArrowDown}");
    expect(modelSelector).toHaveAttribute("aria-expanded", "true");
    await user.keyboard("{Escape}");
    expect(modelSelector).toHaveAttribute("aria-expanded", "false");
  });

  it("passes a custom model id to the provider request", async () => {
    const user = userEvent.setup();
    render(<AiChatPane />);

    const provider = await screen.findByRole("combobox", {
      name: /AI provider/i,
    });
    await waitFor(() => expect(provider).toHaveTextContent("Claude Code"));

    await user.click(screen.getByRole("combobox", { name: /AI model/i }));
    await user.click(screen.getByRole("option", { name: /Custom model/i }));
    await user.type(
      screen.getByLabelText("Custom model id"),
      "claude-opus-4-1-20250805"
    );
    await user.type(screen.getByLabelText("Prompt"), "Grade the scene");
    await user.click(screen.getByRole("button", { name: /send prompt/i }));

    await waitFor(() => {
      expect(mockedAgentSendPrompt).toHaveBeenCalledTimes(1);
    });
    const request = mockedAgentSendPrompt.mock.calls[0][0] as AgentPromptRequest;
    expect(request.providerId).toBe("claude");
    expect(request.model).toBe("claude-opus-4-1-20250805");
  });

  it("attaches a reference video, renders 8 storyboard thumbnails, and removes it", async () => {
    const user = userEvent.setup();
    const reference = createReferenceVideo(8);
    mockedOpenFileDialog.mockResolvedValueOnce("/videos/style.mp4");
    mockedExtractReferenceVideo.mockResolvedValueOnce(reference);

    render(<AiChatPane />);

    await user.click(
      screen.getByRole("button", { name: /attach reference video/i })
    );

    await waitFor(() => {
      expect(mockedExtractReferenceVideo).toHaveBeenCalledWith(
        "/tmp/proj",
        "/videos/style.mp4"
      );
    });

    expect(await screen.findByText("style.mp4")).toBeInTheDocument();
    expect(screen.getByText("12.5s")).toBeInTheDocument();
    expect(screen.getByText("1920×1080")).toBeInTheDocument();
    expect(screen.getByText("30 fps")).toBeInTheDocument();

    const thumbnails = await screen.findAllByRole("img");
    expect(thumbnails).toHaveLength(8);
    const sources = thumbnails.map((thumbnail) =>
      thumbnail.getAttribute("src")
    );
    expect(sources[0]).toBe(
      "asset:///tmp/proj/.ai-editor/reference_frames/ref_01.jpg"
    );
    expect(sources[7]).toBe(
      "asset:///tmp/proj/.ai-editor/reference_frames/ref_08.jpg"
    );

    await user.click(
      screen.getByRole("button", { name: /remove reference video/i })
    );

    expect(screen.queryByText("style.mp4")).not.toBeInTheDocument();
    expect(screen.queryAllByRole("img")).toHaveLength(0);
  });

  it("accepts a dropped reference video and handles empty frame paths", async () => {
    mockedExtractReferenceVideo.mockResolvedValueOnce(createReferenceVideo(0));
    const { container } = render(<AiChatPane />);

    const file = new File(["video"], "dropped.mp4", { type: "video/mp4" });
    Object.defineProperty(file, "path", { value: "/videos/dropped.mp4" });
    const dataTransfer = {
      files: [file],
      getData: () => "",
      dropEffect: "copy",
    };

    fireEvent.drop(container.firstChild as Element, { dataTransfer });

    await waitFor(() => {
      expect(mockedExtractReferenceVideo).toHaveBeenCalledWith(
        "/tmp/proj",
        "/videos/dropped.mp4"
      );
    });

    expect(
      await screen.findByText("No storyboard frames extracted yet.")
    ).toBeInTheDocument();
    expect(screen.queryAllByRole("img")).toHaveLength(0);
  });

  it("sends manifest, playhead, selection, context flags, reference video, project root, provider and custom binary path", async () => {
    const user = userEvent.setup();
    const reference = createReferenceVideo(8);
    mockedOpenFileDialog.mockResolvedValueOnce("/videos/style.mp4");
    mockedExtractReferenceVideo.mockResolvedValueOnce(reference);

    render(<AiChatPane />);

    await waitFor(() => {
      expect(mockedDetectAiProviders).toHaveBeenCalledWith({});
    });

    // Configure a custom Codex binary path and redetect.
    await user.click(screen.getByRole("button", { name: /provider settings/i }));
    const codexPathInput = screen.getByLabelText(
      "Custom binary path for Codex"
    );
    await user.type(codexPathInput, "/opt/bin/codex");
    await user.click(screen.getByRole("button", { name: /save & redetect/i }));

    await waitFor(() => {
      expect(mockedDetectAiProviders).toHaveBeenLastCalledWith({
        codex: "/opt/bin/codex",
      });
    });

    await user.click(screen.getByRole("combobox", { name: /AI provider/i }));
    await user.click(
      screen.getByRole("option", { name: /Codex \(available\)/i })
    );

    // Attach a reference video.
    await user.click(
      screen.getByRole("button", { name: /attach reference video/i })
    );
    await screen.findByText("style.mp4");

    // Toggle context pills: Playhead off, Selected Clip on, Templates off.
    const playheadPill = screen.getByRole("button", { name: "Playhead" });
    const selectedClipPill = screen.getByRole("button", {
      name: "Selected Clip",
    });
    const templatesPill = screen.getByRole("button", { name: "Templates" });
    expect(playheadPill).toHaveAttribute("aria-pressed", "true");
    expect(selectedClipPill).toHaveAttribute("aria-pressed", "true");
    expect(templatesPill).toHaveAttribute("aria-pressed", "true");

    await user.click(playheadPill);
    await user.click(templatesPill);
    expect(playheadPill).toHaveAttribute("aria-pressed", "false");
    expect(selectedClipPill).toHaveAttribute("aria-pressed", "true");
    expect(templatesPill).toHaveAttribute("aria-pressed", "false");

    // Starter prompt chip populates the composer.
    await user.click(
      screen.getByRole("button", {
        name: "Tighten pacing & cut dead air under the playhead",
      })
    );
    const textarea = screen.getByLabelText("Prompt") as HTMLTextAreaElement;
    expect(textarea.value).toBe(
      "Tighten pacing & cut dead air under the playhead"
    );

    await user.click(screen.getByRole("button", { name: /send prompt/i }));

    await waitFor(() => {
      expect(mockedAgentSendPrompt).toHaveBeenCalledTimes(1);
    });

    const request = mockedAgentSendPrompt.mock.calls[0][0] as AgentPromptRequest;
    expect(request.providerId).toBe("codex");
    expect(request.projectRoot).toBe("/tmp/proj");
    expect(request.prompt).toBe(
      "Tighten pacing & cut dead air under the playhead"
    );
    expect(request.manifest).toEqual(useEditorStore.getState().manifest);
    expect(request.playheadTime).toBe(3.25);
    expect(request.selectedClipIds).toEqual(["clip-1"]);
    expect(request.includePlayheadContext).toBe(false);
    expect(request.includeSelectedClipContext).toBe(true);
    expect(request.includeTemplatesContext).toBe(false);
    expect(request.referenceVideo).toEqual(reference);
    expect(request.customBinaryPath).toBe("/opt/bin/codex");
    expect(typeof request.runId).toBe("string");
    expect(request.runId?.length).toBeGreaterThan(0);

    expect(textarea.value).toBe("");
  });

  it("streams transcript events for the active run, ignores other runs, and stops the run", async () => {
    const user = userEvent.setup();
    const { unmount } = render(<AiChatPane />);

    await waitFor(() => {
      expect(mockedOnAgentChatEvent).toHaveBeenCalledTimes(1);
    });
    expect(chatEventHandler).not.toBeNull();

    await user.type(screen.getByLabelText("Prompt"), "Make it pop");
    await user.click(screen.getByRole("button", { name: /send prompt/i }));

    await waitFor(() => {
      expect(mockedAgentSendPrompt).toHaveBeenCalledTimes(1);
    });
    await act(async () => {
      await Promise.resolve();
    });

    const stopButton = await screen.findByRole("button", {
      name: /stop agent run/i,
    });

    const timestamp = "2026-12-17T00:00:00Z";

    // Events from an unrelated run id must be ignored.
    act(() => {
      chatEventHandler?.({
        runId: "other-run",
        providerId: "claude",
        kind: "delta",
        text: "LEAKED FROM ANOTHER RUN",
        timestamp,
      });
    });
    await act(async () => {
      await Promise.resolve();
    });
    expect(
      screen.queryByText(/LEAKED FROM ANOTHER RUN/)
    ).not.toBeInTheDocument();

    // Streamed events for run-1 update the transcript.
    act(() => {
      chatEventHandler?.({
        runId: "run-1",
        providerId: "codex",
        kind: "started",
        timestamp,
      });
      chatEventHandler?.({
        runId: "run-1",
        providerId: "codex",
        kind: "delta",
        text: "Applying ",
        timestamp,
      });
      chatEventHandler?.({
        runId: "run-1",
        providerId: "codex",
        kind: "delta",
        text: "lower third.",
        timestamp,
      });
      chatEventHandler?.({
        runId: "run-1",
        providerId: "codex",
        kind: "tool_use",
        toolName: "Edit",
        timestamp,
      });
      chatEventHandler?.({
        runId: "run-1",
        providerId: "codex",
        kind: "file_changed",
        filePath: "motion/lower-third.ts",
        timestamp,
      });
    });

    expect(await screen.findByText("Applying lower third.")).toBeInTheDocument();
    expect(screen.getByTestId("chat-action-card")).toHaveTextContent(
      /1 edit action/i
    );
    expect(screen.getByText("motion/lower-third.ts")).toBeInTheDocument();

    await user.click(stopButton);

    expect(mockedAgentStop).toHaveBeenCalledWith("run-1");
    expect(await screen.findByText(/stopped/i)).toBeInTheDocument();
    await waitFor(() => {
      expect(
        screen.queryByRole("button", { name: /stop agent run/i })
      ).not.toBeInTheDocument();
    });

    unmount();
    expect(unlistenSpy).toHaveBeenCalledTimes(1);
  });

  it("renders starter prompts, live model picker, guided sign-in, and interactive question cards", async () => {
    const user = userEvent.setup();
    const providers = createProviders();
    providers[0] = {
      ...providers[0],
      authenticated: false,
      authHint: "Sign in to Claude Code",
    };
    mockedDetectAiProviders.mockResolvedValueOnce(providers);
    mockedListAiModels.mockResolvedValue([
      { id: "live-model-1", label: "Live Model 1", recommended: true },
    ]);

    render(<AiChatPane />);

    expect(
      screen.getByRole("button", {
        name: "Tighten pacing & cut dead air under the playhead",
      })
    ).toBeInTheDocument();
    expect(
      screen.getByText(/Enter to send · Shift\+Enter newline/i)
    ).toBeInTheDocument();

    // Live model discovered via listAiModels appears in custom studio model dropdown
    await waitFor(() => {
      expect(mockedListAiModels).toHaveBeenCalled();
    });
    await user.click(screen.getByRole("combobox", { name: /AI model/i }));
    await waitFor(() => {
      expect(
        screen.getByRole("option", { name: /Live Model 1/i })
      ).toBeInTheDocument();
    });
    await user.keyboard("{Escape}");

    // Switch to Claude (unauthenticated) to launch guided interactive Sign-In modal
    await user.click(screen.getByRole("combobox", { name: /AI provider/i }));
    await user.click(
      screen.getByRole("option", { name: /Claude Code \(login required\)/i })
    );

    // 1. Test Cancel Sign-In invokes ptyKill on an active login session
    await user.click(
      screen.getByRole("button", { name: /Sign in to Claude Code/i })
    );
    await waitFor(() => {
      expect(mockedStartProviderLogin).toHaveBeenCalledTimes(1);
    });
    const firstLogin = mockedStartProviderLogin.mock.calls[0][0];
    expect(screen.getByTestId("chat-signin-modal")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Cancel Sign-In" }));
    expect(mockedPtyKill).toHaveBeenCalledWith(firstLogin.sessionId);
    expect(screen.queryByTestId("chat-signin-modal")).not.toBeInTheDocument();

    // 2. Test full interactive sign-in: OAuth URL link, ptyWrite code submit, and pty-exit refresh
    await user.click(
      screen.getByRole("button", { name: /Sign in to Claude Code/i })
    );
    await waitFor(() => {
      expect(mockedStartProviderLogin).toHaveBeenCalledTimes(2);
    });
    const loginReq = mockedStartProviderLogin.mock.calls[1][0];
    expect(screen.getByTestId("chat-signin-modal")).toBeInTheDocument();

    act(() => {
      ptyOutputHandler?.({
        sessionId: loginReq.sessionId,
        data: "Visit https://auth.example.com/oauth to sign in\r\nEnter code: ",
      });
    });
    expect(
      screen.getByRole("link", { name: /https:\/\/auth\.example\.com\/oauth/i })
    ).toBeInTheDocument();

    await user.type(screen.getByLabelText(/Sign-in code or input/i), "ABC-123");
    await user.click(screen.getByRole("button", { name: "Submit" }));
    expect(mockedPtyWrite).toHaveBeenCalledWith(loginReq.sessionId, "ABC-123\n");

    // On pty-exit, modal completes and automatically re-runs detection + live models
    mockedDetectAiProviders.mockClear();
    mockedListAiModels.mockClear();
    act(() => {
      ptyExitHandler?.({ sessionId: loginReq.sessionId, exitCode: 0 });
    });
    await waitFor(() => {
      expect(mockedDetectAiProviders).toHaveBeenCalled();
      expect(mockedListAiModels).toHaveBeenCalled();
    });
    expect(screen.getByText(/Signed in/i)).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Done" }));
    expect(screen.queryByTestId("chat-signin-modal")).not.toBeInTheDocument();
  });

  it("shows OpenCode 1-click provider chooser and forwards keyboard arrows/Enter directly to the CLI terminal", async () => {
    const user = userEvent.setup();
    const providers = createProviders().map((p) =>
      p.id === "opencode"
        ? {
            ...p,
            available: true,
            authenticated: false,
            authHint: "Sign in to OpenCode",
            resolvedPath: "/usr/local/bin/opencode",
            version: "1.0.0",
          }
        : { ...p, available: false }
    );
    mockedDetectAiProviders.mockResolvedValueOnce(providers);

    render(<AiChatPane />);

    const signInBtn = await screen.findByRole("button", {
      name: /Sign in to OpenCode/i,
    });
    await user.click(signInBtn);

    // Shows curated 1-click provider picker before spawning CLI
    expect(screen.getByTestId("opencode-target-picker")).toBeInTheDocument();
    expect(mockedStartProviderLogin).not.toHaveBeenCalled();

    // Pick Anthropic -> spawns `opencode auth login anthropic` directly
    await user.click(screen.getByRole("button", { name: /Anthropic/i }));
    await waitFor(() => {
      expect(mockedStartProviderLogin).toHaveBeenCalledTimes(1);
    });
    const loginReq = mockedStartProviderLogin.mock.calls[0][0];
    expect(loginReq.providerId).toBe("opencode");
    expect(loginReq.target).toBe("anthropic");

    // Focus interactive terminal output and press ArrowDown + Enter directly
    const terminalEl = screen.getByTestId("signin-pty-output");
    terminalEl.focus();
    await user.keyboard("{ArrowDown}{Enter}");
    expect(mockedPtyWrite).toHaveBeenCalledWith(loginReq.sessionId, "\u001b[B");
    expect(mockedPtyWrite).toHaveBeenCalledWith(loginReq.sessionId, "\r");
  });

  it("parses fenced cutcode-question / anakot-question JSON blocks into interactive ChatQuestionCard and strips raw JSON", async () => {
    const user = userEvent.setup();
    render(<AiChatPane />);

    await waitFor(() => {
      expect(mockedOnAgentChatEvent).toHaveBeenCalledTimes(1);
    });

    await user.type(screen.getByLabelText("Prompt"), "Style my intro");
    await user.click(screen.getByRole("button", { name: /send prompt/i }));
    await waitFor(() => {
      expect(mockedAgentSendPrompt).toHaveBeenCalledTimes(1);
    });

    const fencedReply = [
      "I can build this two ways:",
      "```anakot-question",
      JSON.stringify({
        questions: [
          {
            id: "style",
            header: "Intro Style",
            question: "Which pacing do you prefer?",
            options: [
              { label: "Fast Hook", recommended: true },
              { label: "Cinematic Slow" },
            ],
          },
        ],
      }),
      "```",
    ].join("\n");

    act(() => {
      chatEventHandler?.({
        runId: "run-1",
        providerId: "claude",
        kind: "delta",
        text: fencedReply,
        timestamp: "2026-12-26T00:00:00Z",
      });
      chatEventHandler?.({
        runId: "run-1",
        providerId: "claude",
        kind: "completed",
        timestamp: "2026-12-26T00:00:01Z",
      });
    });

    expect(screen.getByText("I can build this two ways:")).toBeInTheDocument();
    expect(screen.queryByText(/anakot-question/)).not.toBeInTheDocument();
    expect(screen.getByTestId("chat-question-card")).toBeInTheDocument();
    expect(screen.getByText("Which pacing do you prefer?")).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: /Fast Hook/i }));
    await waitFor(() => {
      expect(mockedAgentSendPrompt).toHaveBeenCalledTimes(2);
    });
    expect(
      (mockedAgentSendPrompt.mock.calls[1][0] as AgentPromptRequest).prompt
    ).toBe("Fast Hook");
  });

  it("renders user bubbles, streaming status, collapsible edit action card, clickable file/timestamp chips, and question cards", async () => {
    const user = userEvent.setup();
    const onOpenFile = vi.fn();
    render(<AiChatPane onOpenFile={onOpenFile} />);

    await waitFor(() => {
      expect(mockedOnAgentChatEvent).toHaveBeenCalledTimes(1);
    });

    const promptTextarea = screen.getByLabelText("Prompt");
    await user.type(
      promptTextarea,
      "Crossfade the two clips under the playhead"
    );
    await user.click(screen.getByRole("button", { name: /send prompt/i }));

    await waitFor(() => {
      expect(mockedAgentSendPrompt).toHaveBeenCalledTimes(1);
    });

    const userRow = screen.getByTestId("transcript-user-row");
    expect(userRow).toHaveClass("justify-end");
    expect(userRow).toHaveTextContent(
      "Crossfade the two clips under the playhead"
    );

    const timestamp = "2026-12-20T00:00:00Z";
    act(() => {
      chatEventHandler?.({
        runId: "run-1",
        providerId: "claude",
        kind: "started",
        timestamp,
      });
    });

    const statusBadge = await screen.findByRole("status");
    expect(statusBadge).toHaveTextContent("Working…");
    expect(screen.getByText("Thinking…")).toBeInTheDocument();

    act(() => {
      chatEventHandler?.({
        runId: "run-1",
        providerId: "claude",
        kind: "tool_use",
        toolName: "Write",
        text: "project.json — adding crossfade effect strip on channel 3",
        timestamp,
      });
      chatEventHandler?.({
        runId: "run-1",
        providerId: "claude",
        kind: "file_changed",
        filePath: "motion/title-card.ts",
        timestamp,
      });
      chatEventHandler?.({
        runId: "run-1",
        providerId: "claude",
        kind: "delta",
        text: "Added a 1.0s crossfade strip at 00:04.",
        timestamp,
      });
      chatEventHandler?.({
        runId: "run-1",
        providerId: "claude",
        kind: "question",
        questions: [
          {
            id: "q1",
            question: "Which caption style?",
            options: [
              { label: "Bold Pop", recommended: true },
              { label: "Minimal Subtitles" },
            ],
          },
        ],
        timestamp,
      });
      chatEventHandler?.({
        runId: "run-1",
        providerId: "claude",
        kind: "completed",
        timestamp,
      });
    });

    expect(
      await screen.findByText("Added a 1.0s crossfade strip at 00:04.")
    ).toBeInTheDocument();
    expect(screen.queryByRole("status")).not.toBeInTheDocument();

    // Expand collapsible edit action card to inspect tool activity
    const toggleBtn = screen.getByRole("button", { name: /1 edit action/i });
    expect(toggleBtn).toHaveAttribute("aria-expanded", "false");
    await user.click(toggleBtn);
    expect(toggleBtn).toHaveAttribute("aria-expanded", "true");
    expect(screen.getByTestId("transcript-tool-row")).toHaveTextContent(
      "project.json — adding crossfade effect strip on channel 3"
    );

    // Clicking file chip invokes onOpenFile
    const fileButton = screen.getByRole("button", {
      name: /Edit motion\/title-card\.ts/i,
    });
    await user.click(fileButton);
    expect(onOpenFile).toHaveBeenCalledWith("motion/title-card.ts");

    // Clicking timestamp chip seeks playhead to 4s
    const timeChip = screen.getByRole("button", {
      name: "Jump playhead to 00:04",
    });
    await user.click(timeChip);
    expect(useEditorStore.getState().currentTime).toBeCloseTo(4);

    // Interactive question card renders and submits answer on click
    expect(screen.getByTestId("chat-question-card")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: /Bold Pop/i }));
    await waitFor(() => {
      expect(mockedAgentSendPrompt).toHaveBeenCalledTimes(2);
    });
  });

  it("keeps multiple consecutive runs isolated and renders assistant error status cleanly", async () => {
    const user = userEvent.setup();
    mockedAgentSendPrompt
      .mockResolvedValueOnce("run-1")
      .mockResolvedValueOnce("run-2");

    render(<AiChatPane />);

    await waitFor(() => {
      expect(mockedOnAgentChatEvent).toHaveBeenCalledTimes(1);
    });

    const timestamp = "2026-12-20T00:01:00Z";

    // Run 1 completes cleanly.
    await user.type(screen.getByLabelText("Prompt"), "First edit");
    await user.click(screen.getByRole("button", { name: /send prompt/i }));
    await waitFor(() => {
      expect(mockedAgentSendPrompt).toHaveBeenCalledTimes(1);
    });

    act(() => {
      chatEventHandler?.({
        runId: "run-1",
        providerId: "claude",
        kind: "delta",
        text: "First response.",
        timestamp,
      });
      chatEventHandler?.({
        runId: "run-1",
        providerId: "claude",
        kind: "completed",
        timestamp,
      });
    });

    expect(await screen.findByText("First response.")).toBeInTheDocument();

    // Run 2 fails with an error event.
    await user.type(screen.getByLabelText("Prompt"), "Second edit");
    await user.click(screen.getByRole("button", { name: /send prompt/i }));
    await waitFor(() => {
      expect(mockedAgentSendPrompt).toHaveBeenCalledTimes(2);
    });

    act(() => {
      chatEventHandler?.({
        runId: "run-2",
        providerId: "claude",
        kind: "error",
        text: "Manifest write failed",
        timestamp,
      });
    });

    expect(await screen.findByText("Manifest write failed")).toBeInTheDocument();
    expect(screen.getByText("First response.")).toBeInTheDocument();
    expect(screen.getAllByTestId("transcript-user-row")).toHaveLength(2);
    expect(screen.getAllByTestId("transcript-assistant-row")).toHaveLength(2);
    expect(screen.getByRole("alert")).toHaveTextContent(
      "Manifest write failed"
    );
  });

  it("shows an error and restores the prompt when agentSendPrompt rejects", async () => {
    const user = userEvent.setup();
    mockedAgentSendPrompt.mockRejectedValueOnce(new Error("CLI not found"));

    render(<AiChatPane />);

    const textarea = screen.getByLabelText("Prompt") as HTMLTextAreaElement;
    await user.type(textarea, "Add captions");
    await user.click(screen.getByRole("button", { name: /send prompt/i }));

    await waitFor(() => {
      expect(
        screen.getAllByText(/Could not start agent: CLI not found/i).length
      ).toBeGreaterThan(0);
    });
    expect(textarea.value).toBe("Add captions");
  });

  it("renders the AI voiceover starter prompt chip in the empty state and populates the composer", async () => {
    const user = userEvent.setup();
    render(<AiChatPane />);

    const chip = await screen.findByRole("button", {
      name: "Generate voiceover with Charon & sync captions",
    });
    expect(chip).toBeInTheDocument();

    await user.click(chip);
    const textarea = screen.getByLabelText("Prompt") as HTMLTextAreaElement;
    expect(textarea.value).toBe(
      "Generate voiceover with Charon & sync captions"
    );
  });

  it("extracts wrapped OAuth URLs and device codes, supports CLI quick keys, safe backdrop, retry, and re-sign-in", async () => {
    // 1. Unit check: wrapped OAuth URLs and device codes are extracted cleanly.
    const wrappedOutput = [
      "Open the link below:",
      "https://auth.example.com/oauth/authorize?client_id=anakot&redirect_uri=http://localhost:8080",
      "  &state=xyz_987&scope=read+write",
      "Enter one-time code: WXYZ-4829",
    ].join("\n");
    expect(extractUrls(wrappedOutput)).toEqual([
      "https://auth.example.com/oauth/authorize?client_id=anakot&redirect_uri=http://localhost:8080&state=xyz_987&scope=read+write",
    ]);
    expect(extractDeviceCode(wrappedOutput)).toBe("WXYZ-4829");

    const user = userEvent.setup();
    render(<AiChatPane />);

    await waitFor(() => {
      expect(mockedDetectAiProviders).toHaveBeenCalled();
    });

    // 2. Even when Claude Code is already authenticated, user can launch Re-sign In from Provider Settings.
    await user.click(screen.getByRole("button", { name: /provider settings/i }));
    await user.click(screen.getByRole("button", { name: /re-sign in/i }));

    await waitFor(() => {
      expect(mockedStartProviderLogin).toHaveBeenCalledTimes(1);
    });
    const loginSession = mockedStartProviderLogin.mock.calls[0][0].sessionId;
    expect(screen.getByTestId("chat-signin-modal")).toBeInTheDocument();

    // 3. Clicking backdrop while running must NOT accidentally kill the active OAuth session.
    fireEvent.mouseDown(screen.getByTestId("signin-modal-backdrop"));
    expect(screen.getByTestId("chat-signin-modal")).toBeInTheDocument();
    expect(mockedPtyKill).not.toHaveBeenCalled();

    // 4. Stream wrapped URL + device code -> both action cards render clearly.
    act(() => {
      ptyOutputHandler?.({
        sessionId: loginSession,
        data: wrappedOutput,
      });
    });
    expect(screen.getByTestId("signin-browser-action")).toBeInTheDocument();
    expect(screen.getByTestId("signin-device-code")).toHaveTextContent(
      "WXYZ-4829"
    );

    // 5. CLI menu quick keys send exact PTY sequences.
    await user.click(screen.getByRole("button", { name: "Send Up arrow" }));
    await user.click(screen.getByRole("button", { name: "Send Down arrow" }));
    await user.click(screen.getByRole("button", { name: "Yes" }));
    expect(mockedPtyWrite).toHaveBeenCalledWith(loginSession, "\u001b[A");
    expect(mockedPtyWrite).toHaveBeenCalledWith(loginSession, "\u001b[B");
    expect(mockedPtyWrite).toHaveBeenCalledWith(loginSession, "y\n");

    // 6. On failure, modal offers Try Again which starts a fresh login session.
    act(() => {
      ptyExitHandler?.({ sessionId: loginSession, exitCode: 1 });
    });
    expect(
      await screen.findByText(/Sign-in exited with code 1/i)
    ).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: /try again/i }));
    await waitFor(() => {
      expect(mockedStartProviderLogin).toHaveBeenCalledTimes(2);
    });
  });

  it("attaches images via picker/drop, validates size/type/count, renders thumbnails, and copies messages", async () => {
    const user = userEvent.setup();
    const writeTextSpy = vi.fn(async () => {});
    Object.defineProperty(navigator, "clipboard", {
      value: { writeText: writeTextSpy },
      configurable: true,
    });

    const { container } = render(<AiChatPane />);
    await waitFor(() => {
      expect(mockedDetectAiProviders).toHaveBeenCalled();
    });

    // Rejects unsupported file format BEFORE calling saveChatAttachment
    const imageInput = screen.getByTestId("chat-image-input") as HTMLInputElement;
    const badFile = new File(["hello"], "doc.txt", { type: "text/plain" });
    fireEvent.change(imageInput, { target: { files: [badFile] } });
    expect(await screen.findByRole("alert")).toHaveTextContent(
      /Unsupported image format/i
    );
    expect(mockedSaveChatAttachment).not.toHaveBeenCalled();

    // Rejects >10MB file BEFORE calling saveChatAttachment
    const hugeFile = new File(["x"], "huge.png", { type: "image/png" });
    Object.defineProperty(hugeFile, "size", { value: 11 * 1024 * 1024 });
    fireEvent.change(imageInput, { target: { files: [hugeFile] } });
    expect(await screen.findByRole("alert")).toHaveTextContent(/10 MB/i);
    expect(mockedSaveChatAttachment).not.toHaveBeenCalled();

    // Accepts valid image via file picker and another via drop
    const validImg1 = new File([new Uint8Array([137, 80, 78, 71])], "frame1.png", {
      type: "image/png",
    });
    fireEvent.change(imageInput, { target: { files: [validImg1] } });
    await waitFor(() => {
      expect(mockedSaveChatAttachment).toHaveBeenCalledTimes(1);
    });
    expect(await screen.findByTestId("chat-pending-images")).toHaveTextContent(
      "frame1.png"
    );

    const validImg2 = new File([new Uint8Array([137, 80, 78, 71])], "frame2.webp", {
      type: "image/webp",
    });
    fireEvent.drop(container.firstChild as Element, {
      dataTransfer: {
        files: [validImg2],
        getData: () => "",
        dropEffect: "copy",
      },
    });
    await waitFor(() => {
      expect(mockedSaveChatAttachment).toHaveBeenCalledTimes(2);
    });

    // Send prompt with attached images
    await user.type(screen.getByLabelText("Prompt"), "Match these screenshots");
    await user.click(screen.getByRole("button", { name: /send prompt/i }));

    await waitFor(() => {
      expect(mockedAgentSendPrompt).toHaveBeenCalledTimes(1);
    });
    const req = mockedAgentSendPrompt.mock.calls[0][0] as AgentPromptRequest;
    expect(req.images).toHaveLength(2);
    expect(req.images?.[0].fileName).toBe("frame1.png");

    // User bubble renders thumbnails
    expect(screen.getByTestId("chat-message-images")).toBeInTheDocument();

    // Assistant completes -> both user & assistant messages have Copy button
    act(() => {
      chatEventHandler?.({
        runId: "run-1",
        providerId: "claude",
        kind: "delta",
        text: "Matched screenshot palette.",
        timestamp: "2026-12-27T00:00:01Z",
      });
      chatEventHandler?.({
        runId: "run-1",
        providerId: "claude",
        kind: "completed",
        timestamp: "2026-12-27T00:00:02Z",
      });
    });

    const copyButtons = await screen.findAllByRole("button", {
      name: /copy message/i,
    });
    expect(copyButtons).toHaveLength(2);
    await user.click(copyButtons[1]);
    expect(writeTextSpy).toHaveBeenCalledWith("Matched screenshot palette.");
    expect(await screen.findByText("Copied")).toBeInTheDocument();
  });

  it("hydrates shared history, persists user before dispatch and assistant on terminal event, and keeps transcript across provider switches", async () => {
    const user = userEvent.setup();
    const initialHistory: AgentHistoryEntry[] = [
      {
        id: "hist-u1",
        role: "user",
        content: "Earlier user request",
        providerId: "claude",
        timestamp: "2026-12-27T00:00:00Z",
      },
      {
        id: "hist-a1",
        role: "assistant",
        content: "Earlier Claude reply",
        providerId: "claude",
        model: "sonnet",
        status: "completed",
        timestamp: "2026-12-27T00:00:05Z",
      },
    ];
    mockedReadAgentHistory.mockResolvedValueOnce(initialHistory);

    const callOrder: string[] = [];
    mockedAppendAgentHistory.mockImplementation(async (_root, entry) => {
      callOrder.push(`append:${entry.role}`);
      return entry;
    });
    mockedAgentSendPrompt.mockImplementation(async () => {
      callOrder.push("sendPrompt");
      return "run-shared";
    });

    render(<AiChatPane />);

    expect(await screen.findByText("Earlier user request")).toBeInTheDocument();
    expect(screen.getByText("Earlier Claude reply")).toBeInTheDocument();
    expect(screen.getByTestId("assistant-model-badge")).toHaveTextContent(
      "Claude Sonnet"
    );

    // Switch provider to Codex -> shared transcript remains visible!
    await user.click(screen.getByRole("combobox", { name: /AI provider/i }));
    await user.click(
      screen.getByRole("option", { name: /Codex \(available\)/i })
    );
    expect(screen.getByText("Earlier Claude reply")).toBeInTheDocument();

    await user.type(screen.getByLabelText("Prompt"), "Continue with captions");
    await user.click(screen.getByRole("button", { name: /send prompt/i }));

    await waitFor(() => {
      expect(mockedAgentSendPrompt).toHaveBeenCalledTimes(1);
    });
    expect(callOrder).toEqual(["append:user", "sendPrompt"]);

    act(() => {
      chatEventHandler?.({
        runId: "run-shared",
        providerId: "codex",
        kind: "delta",
        text: "Added captions on top.",
        timestamp: "2026-12-27T00:01:00Z",
      });
      chatEventHandler?.({
        runId: "run-shared",
        providerId: "codex",
        kind: "completed",
        timestamp: "2026-12-27T00:01:01Z",
      });
    });

    await waitFor(() => {
      expect(callOrder).toEqual(["append:user", "sendPrompt", "append:assistant"]);
    });
    expect(mockedAppendAgentHistory.mock.calls[1][1]).toMatchObject({
      role: "assistant",
      providerId: "codex",
      status: "completed",
      content: "Added captions on top.",
    });
  });

  it("displays selectedObject chip in composer, passes it in payload, and allows removing it", async () => {
    const user = userEvent.setup();
    useEditorStore.getState().setSelectedObject({
      clipId: "clip-1",
      name: "Kinetic Lower Third",
      stripType: "motion",
      trackId: "track-motion",
      trackName: "Motion GFX",
    });

    render(<AiChatPane />);

    const chip = await screen.findByTestId("selected-object-chip");
    expect(chip).toHaveTextContent(
      "Object: Kinetic Lower Third · clip-1 (motion)"
    );

    await user.type(screen.getByLabelText("Prompt"), "Make this larger");
    await user.click(screen.getByRole("button", { name: /send prompt/i }));

    await waitFor(() => {
      expect(mockedAgentSendPrompt).toHaveBeenCalledTimes(1);
    });
    const req = mockedAgentSendPrompt.mock.calls[0][0] as AgentPromptRequest;
    expect(req.selectedObject).toMatchObject({
      clipId: "clip-1",
      name: "Kinetic Lower Third",
      stripType: "motion",
    });

    await user.click(
      screen.getByRole("button", { name: /clear selected object/i })
    );
    expect(
      screen.queryByTestId("selected-object-chip")
    ).not.toBeInTheDocument();
  });

  it("renders explicit empty-completion, error with Retry, stopped states, and ignores late events after terminal state", async () => {
    const user = userEvent.setup();
    mockedAgentSendPrompt
      .mockResolvedValueOnce("run-empty")
      .mockResolvedValueOnce("run-err")
      .mockResolvedValueOnce("run-retry");

    render(<AiChatPane />);
    await waitFor(() => expect(mockedOnAgentChatEvent).toHaveBeenCalled());

    // 1. Empty completion shows explicit fallback message
    await user.type(screen.getByLabelText("Prompt"), "Check timeline");
    await user.click(screen.getByRole("button", { name: /send prompt/i }));
    await waitFor(() => expect(mockedAgentSendPrompt).toHaveBeenCalledTimes(1));

    act(() => {
      chatEventHandler?.({
        runId: "run-empty",
        providerId: "claude",
        kind: "completed",
        timestamp: "2026-12-27T00:00:00Z",
      });
    });
    expect(
      await screen.findByText("Completed — no response text returned.")
    ).toBeInTheDocument();
    expect(screen.getByTestId("assistant-status-completed")).toHaveTextContent(
      "Completed"
    );

    // 2. Error ignores late delta/completed events and supports Retry
    await user.type(screen.getByLabelText("Prompt"), "Build intro");
    await user.click(screen.getByRole("button", { name: /send prompt/i }));
    await waitFor(() => expect(mockedAgentSendPrompt).toHaveBeenCalledTimes(2));

    act(() => {
      chatEventHandler?.({
        runId: "run-err",
        providerId: "claude",
        kind: "error",
        text: "Provider timed out",
        timestamp: "2026-12-27T00:00:05Z",
      });
      // Late events after error MUST be ignored!
      chatEventHandler?.({
        runId: "run-err",
        providerId: "claude",
        kind: "delta",
        text: "LATE_IGNORED_DELTA",
        timestamp: "2026-12-27T00:00:06Z",
      });
      chatEventHandler?.({
        runId: "run-err",
        providerId: "claude",
        kind: "completed",
        timestamp: "2026-12-27T00:00:07Z",
      });
    });

    expect(await screen.findByText("Provider timed out")).toBeInTheDocument();
    expect(screen.queryByText(/LATE_IGNORED_DELTA/)).not.toBeInTheDocument();
    expect(screen.getByTestId("assistant-status-error")).toHaveTextContent(
      "Error"
    );

    await user.click(screen.getByRole("button", { name: /retry/i }));
    await waitFor(() => expect(mockedAgentSendPrompt).toHaveBeenCalledTimes(3));
    expect(
      (mockedAgentSendPrompt.mock.calls[2][0] as AgentPromptRequest).prompt
    ).toBe("Build intro");
  });

  it("intercepts first chat send when onboarding is incomplete, keeps incomplete on dismiss, and saves prefs + canvas preset + dispatches queued prompt on Save", async () => {
    const user = userEvent.setup();
    const incompletePrefs: ProjectPreferences = {
      videoFormat: null,
      voiceoverMode: null,
      onboardingCompleted: false,
    };
    mockedReadProjectPreferences.mockResolvedValue(incompletePrefs);

    render(<AiChatPane />);
    await waitFor(() => expect(mockedReadProjectPreferences).toHaveBeenCalled());

    await user.type(screen.getByLabelText("Prompt"), "Create a vertical hook");
    await user.click(screen.getByRole("button", { name: /send prompt/i }));

    // Onboarding modal opens and prompt is NOT dispatched yet
    expect(
      await screen.findByTestId("onboarding-preferences-modal")
    ).toBeInTheDocument();
    expect(mockedAgentSendPrompt).not.toHaveBeenCalled();

    // Dismissing does NOT save or mark onboarding complete
    await user.click(screen.getByRole("button", { name: "Later" }));
    expect(
      screen.queryByTestId("onboarding-preferences-modal")
    ).not.toBeInTheDocument();
    expect(mockedWriteProjectPreferences).not.toHaveBeenCalled();

    // Sending again opens the modal again
    await user.click(screen.getByRole("button", { name: /send prompt/i }));
    expect(
      await screen.findByTestId("onboarding-preferences-modal")
    ).toBeInTheDocument();

    // Choose 9:16 + User Voiceover and Save
    await user.click(screen.getByTestId("onboarding-format-9-16"));
    await user.click(screen.getByTestId("onboarding-voice-user"));
    await user.click(screen.getByTestId("onboarding-save-btn"));

    await waitFor(() => {
      expect(mockedWriteProjectPreferences).toHaveBeenCalledWith(
        "/tmp/proj",
        expect.objectContaining({
          videoFormat: "9:16",
          voiceoverMode: "user",
          onboardingCompleted: true,
        })
      );
    });

    // Canvas preset updated to 1080x1920 and queued prompt dispatched automatically!
    expect(useEditorStore.getState().manifest?.width).toBe(1080);
    expect(useEditorStore.getState().manifest?.height).toBe(1920);
    await waitFor(() => {
      expect(mockedAgentSendPrompt).toHaveBeenCalledTimes(1);
    });
    expect(
      (mockedAgentSendPrompt.mock.calls[0][0] as AgentPromptRequest).prompt
    ).toBe("Create a vertical hook");
  });

  it("shows learned skill proposal cards after completed run and calls resolveLearnedSkillProposal on Save / Discard", async () => {
    const user = userEvent.setup();
    const proposals: LearnedSkillProposal[] = [
      {
        id: "prop-1",
        runId: "run-1",
        title: "Viral Hook Lower Third",
        summary: "Reusable punchy 2.5s intro banner with bounce easing.",
        kind: "both",
        aspectRatios: ["9:16"],
        tags: ["hook", "captions"],
      },
      {
        id: "prop-2",
        runId: "run-1",
        title: "Quick Cut Pacing",
        summary: "Tight silence trim workflow.",
        kind: "workflow",
      },
    ];
    mockedListLearnedSkillProposals.mockResolvedValueOnce(proposals);
    const savedEntry: LearnedSkillEntry = {
      id: "prop-1",
      slug: "viral-hook-lower-third",
      title: "Viral Hook Lower Third",
      summary: "Reusable punchy 2.5s intro banner with bounce easing.",
      kind: "both",
      skillPath: ".ai-editor/skills/learned/viral-hook-lower-third.md",
      createdAt: "2026-12-27T00:00:00Z",
    };
    mockedResolveLearnedSkillProposal
      .mockResolvedValueOnce(savedEntry)
      .mockResolvedValueOnce(null);

    render(<AiChatPane />);
    await waitFor(() => expect(mockedOnAgentChatEvent).toHaveBeenCalled());

    await user.type(screen.getByLabelText("Prompt"), "Build viral hook");
    await user.click(screen.getByRole("button", { name: /send prompt/i }));
    await waitFor(() => expect(mockedAgentSendPrompt).toHaveBeenCalledTimes(1));

    act(() => {
      chatEventHandler?.({
        runId: "run-1",
        providerId: "claude",
        kind: "delta",
        text: "Built the hook banner.",
        timestamp: "2026-12-27T00:00:00Z",
      });
      chatEventHandler?.({
        runId: "run-1",
        providerId: "claude",
        kind: "completed",
        timestamp: "2026-12-27T00:00:01Z",
      });
    });

    expect(
      await screen.findByTestId("learned-skill-card-prop-1")
    ).toBeInTheDocument();
    expect(screen.getByText("Viral Hook Lower Third")).toBeInTheDocument();
    expect(
      screen.getByTestId("learned-skill-card-prop-2")
    ).toBeInTheDocument();

    // Save proposal 1
    await user.click(
      screen.getByRole("button", {
        name: /Save learned skill Viral Hook Lower Third/i,
      })
    );
    await waitFor(() => {
      expect(mockedResolveLearnedSkillProposal).toHaveBeenCalledWith(
        "/tmp/proj",
        "prop-1",
        true
      );
    });
    expect(
      await screen.findByTestId("learned-skill-saved-prop-1")
    ).toHaveTextContent("Saved to learned skills");

    // Discard proposal 2
    await user.click(
      screen.getByRole("button", {
        name: /Discard learned skill Quick Cut Pacing/i,
      })
    );
    await waitFor(() => {
      expect(mockedResolveLearnedSkillProposal).toHaveBeenCalledWith(
        "/tmp/proj",
        "prop-2",
        false
      );
    });
    expect(
      await screen.findByTestId("learned-skill-discarded-prop-2")
    ).toHaveTextContent("Discarded proposal.");
  });

  it("isolates in-flight runs, image uploads, and skill proposals on project switch and persists terminal turns to the originating projectRoot", async () => {
    const user = userEvent.setup();
    let resolveStaleImage!: (att: {
      id: string;
      fileName: string;
      relativePath: string;
      absolutePath: string;
      mimeType: string;
      sizeBytes: number;
      createdAt: string;
    }) => void;
    mockedSaveChatAttachment.mockImplementationOnce(
      () =>
        new Promise((resolve) => {
          resolveStaleImage = resolve;
        })
    );
    mockedListLearnedSkillProposals.mockResolvedValue([
      {
        id: "prop-stale-a",
        runId: "run-proj-a",
        title: "Stale Project A Skill",
        summary: "Must not leak into Project B",
        kind: "workflow",
      },
    ]);
    mockedAgentSendPrompt.mockResolvedValueOnce("run-proj-a");

    render(<AiChatPane />);
    await waitFor(() => expect(mockedOnAgentChatEvent).toHaveBeenCalled());

    // Start run in Project A (/tmp/proj)
    await user.type(screen.getByLabelText("Prompt"), "Edit Project A");
    await user.click(screen.getByRole("button", { name: /send prompt/i }));
    await waitFor(() => expect(mockedAgentSendPrompt).toHaveBeenCalledTimes(1));

    // Also kick off an image upload in Project A that stays pending across the switch
    const imageInput = screen.getByTestId("chat-image-input") as HTMLInputElement;
    const staleImg = new File([new Uint8Array([137, 80, 78, 71])], "stale.png", {
      type: "image/png",
    });
    fireEvent.change(imageInput, { target: { files: [staleImg] } });
    await waitFor(() => expect(mockedSaveChatAttachment).toHaveBeenCalledTimes(1));

    // Switch to Project B (/tmp/proj-b) while run-proj-a and stale image upload are in flight
    const manifestB: ProjectManifest = {
      ...createManifest(),
      id: "proj-2",
      name: "Project B",
      rootDir: "/tmp/proj-b",
    };
    act(() => {
      useEditorStore.getState().loadProject(manifestB);
    });

    // Project B UI resets cleanly (no Stop button, no Project A messages)
    await waitFor(() => {
      expect(screen.queryByText("Edit Project A")).not.toBeInTheDocument();
      expect(
        screen.queryByRole("button", { name: /stop agent run/i })
      ).not.toBeInTheDocument();
    });

    // Project A's in-flight run emits delta + completed AFTER switching to Project B
    act(() => {
      chatEventHandler?.({
        runId: "run-proj-a",
        providerId: "claude",
        kind: "delta",
        text: "Finished Project A edit",
        timestamp: "2026-12-27T01:00:00Z",
      });
      chatEventHandler?.({
        runId: "run-proj-a",
        providerId: "claude",
        kind: "completed",
        timestamp: "2026-12-27T01:00:01Z",
      });
    });

    // Resolve Project A's stale image upload AFTER switching to Project B
    act(() => {
      resolveStaleImage({
        id: "att-stale-a",
        fileName: "stale.png",
        relativePath: ".ai-editor/attachments/stale.png",
        absolutePath: "/tmp/proj/.ai-editor/attachments/stale.png",
        mimeType: "image/png",
        sizeBytes: 64,
        createdAt: "2026-12-27T01:00:01Z",
      });
    });

    await waitFor(() => {
      // Terminal turn MUST be persisted to Project A (/tmp/proj), NEVER Project B (/tmp/proj-b)!
      const assistantAppendCalls = mockedAppendAgentHistory.mock.calls.filter(
        ([, entry]) => entry.role === "assistant" && entry.runId === "run-proj-a"
      );
      expect(assistantAppendCalls).toHaveLength(1);
      expect(assistantAppendCalls[0][0]).toBe("/tmp/proj");
      expect(assistantAppendCalls[0][1].content).toBe("Finished Project A edit");
    });

    // Nothing from Project A leaked into Project B's UI or history
    expect(
      screen.queryByText("Finished Project A edit")
    ).not.toBeInTheDocument();
    expect(
      screen.queryByText("Stale Project A Skill")
    ).not.toBeInTheDocument();
    expect(screen.queryByTestId("chat-pending-images")).not.toBeInTheDocument();
    expect(
      mockedAppendAgentHistory.mock.calls.some(([root]) => root === "/tmp/proj-b")
    ).toBe(false);
  });

  it("prevents concurrent double-submit while loadProjectPreferences is still pending", async () => {
    const user = userEvent.setup();
    let resolvePrefs!: (prefs: ProjectPreferences) => void;
    mockedReadProjectPreferences.mockImplementation(
      () =>
        new Promise<ProjectPreferences>((resolve) => {
          resolvePrefs = resolve;
        })
    );

    render(<AiChatPane />);

    const textarea = screen.getByLabelText("Prompt");
    await user.type(textarea, "Quick double submit");
    const sendBtn = screen.getByRole("button", { name: /send prompt/i });

    // Trigger two rapid clicks synchronously before readProjectPreferences resolves
    fireEvent.click(sendBtn);
    fireEvent.click(sendBtn);

    act(() => {
      resolvePrefs({
        videoFormat: "16:9",
        voiceoverMode: "tts",
        onboardingCompleted: true,
      });
    });

    await waitFor(() => {
      expect(mockedAgentSendPrompt).toHaveBeenCalledTimes(1);
    });
    expect(screen.getAllByTestId("transcript-user-row")).toHaveLength(1);
  });

  it("attaches pasted images when clipboardData.items has non-image entries and image is in clipboardData.files", async () => {
    render(<AiChatPane />);

    const textarea = screen.getByLabelText("Prompt");
    const pngBytes = new Uint8Array([137, 80, 78, 71, 13, 10, 26, 10]);
    const imageFile = new File([pngBytes], "copied.png", { type: "image/png" });

    fireEvent.paste(textarea, {
      clipboardData: {
        items: [{ kind: "string", type: "text/html", getAsFile: () => null }],
        files: [imageFile],
        getData: (type: string) =>
          type === "text/html" ? "<img src='https://example.com/a.png'>" : "",
      },
    });

    await waitFor(() => {
      expect(mockedSaveChatAttachment).toHaveBeenCalledWith(
        "/tmp/proj",
        "copied.png",
        expect.any(String)
      );
    });
    expect(await screen.findByTestId("chat-pending-images")).toHaveTextContent(
      "copied.png"
    );
  });

  it("falls back to native readClipboardImages when WebKitGTK paste event has empty clipboardData", async () => {
    const tinyPngBase64 =
      "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";
    mockedReadClipboardImages.mockResolvedValueOnce([
      {
        fileName: "pasted-image.png",
        mimeType: "image/png",
        dataBase64: tinyPngBase64,
      },
    ]);

    render(<AiChatPane />);

    const textarea = screen.getByLabelText("Prompt");
    fireEvent.paste(textarea, {
      clipboardData: {
        items: [],
        files: [],
        getData: () => "",
      },
    });

    await waitFor(() => {
      expect(mockedReadClipboardImages).toHaveBeenCalledTimes(1);
      expect(mockedSaveChatAttachment).toHaveBeenCalledWith(
        "/tmp/proj",
        "pasted-image.png",
        expect.any(String)
      );
    });
    expect(await screen.findByTestId("chat-pending-images")).toHaveTextContent(
      "pasted-image.png"
    );
  });

  it("falls back to native readClipboardImages on Ctrl+V when WebKitGTK does not fire paste for image-only clipboards", async () => {
    const tinyPngBase64 =
      "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";
    mockedReadClipboardImages.mockResolvedValueOnce([
      {
        fileName: "screenshot.png",
        mimeType: "image/png",
        dataBase64: tinyPngBase64,
      },
    ]);

    render(<AiChatPane />);

    const textarea = screen.getByLabelText("Prompt");
    fireEvent.keyDown(textarea, { key: "v", ctrlKey: true });

    await waitFor(() => {
      expect(mockedReadClipboardImages).toHaveBeenCalledTimes(1);
      expect(mockedSaveChatAttachment).toHaveBeenCalledWith(
        "/tmp/proj",
        "screenshot.png",
        expect.any(String)
      );
    });
    expect(await screen.findByTestId("chat-pending-images")).toHaveTextContent(
      "screenshot.png"
    );
  });

  it("does not invoke native image clipboard fallback when pasting normal plain text", async () => {
    render(<AiChatPane />);

    const textarea = screen.getByLabelText("Prompt");
    fireEvent.keyDown(textarea, { key: "v", ctrlKey: true });
    fireEvent.paste(textarea, {
      clipboardData: {
        items: [{ kind: "string", type: "text/plain", getAsFile: () => null }],
        files: [],
        getData: (type: string) =>
          type === "text/plain" ? "Add a kinetic title at 2s" : "",
      },
    });

    await new Promise((resolve) => setTimeout(resolve, 90));
    expect(mockedReadClipboardImages).not.toHaveBeenCalled();
    expect(mockedSaveChatAttachment).not.toHaveBeenCalled();
  });

  it("extracts inline data:image URLs pasted via text/html clipboard payloads", async () => {
    const tinyPngBase64 =
      "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";
    render(<AiChatPane />);

    const textarea = screen.getByLabelText("Prompt");
    fireEvent.paste(textarea, {
      clipboardData: {
        items: [{ kind: "string", type: "text/html", getAsFile: () => null }],
        files: [],
        getData: (type: string) =>
          type === "text/html"
            ? `<img src="data:image/png;base64,${tinyPngBase64}" />`
            : "",
      },
    });

    await waitFor(() => {
      expect(mockedSaveChatAttachment).toHaveBeenCalledWith(
        "/tmp/proj",
        expect.stringMatching(/^pasted-image-.*\.png$/),
        expect.any(String)
      );
    });
  });
});
