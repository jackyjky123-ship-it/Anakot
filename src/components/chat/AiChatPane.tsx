import {
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useRef,
  useState,
  type DragEvent as ReactDragEvent,
} from "react";
import {
  agentSendPrompt,
  agentStop,
  detectAiProviders,
  extractReferenceVideo,
  listAiModels,
  onAgentChatEvent,
  onPtyExit,
  onPtyOutput,
  openFileDialog,
  ptyKill,
  ptyWrite,
  startProviderLogin,
  type UnlistenFn,
} from "../../lib/tauriBridge";
import {
  AI_MODEL_OPTIONS,
  CUSTOM_MODEL_VALUE,
} from "../../lib/aiModels";
import { useEditorStore } from "../../store/useEditorStore";
import { useAgentActivityStore } from "../../store/useAgentActivityStore";
import {
  AI_PROVIDER_IDS,
  type AgentChatEvent,
  type AgentPromptRequest,
  type AiModelInfo,
  type AiProviderId,
  type AiProviderInfo,
} from "../../types/agent";
import type { ReferenceVideoInfo } from "../../types/project";
import { ChatComposer } from "./ChatComposer";
import { ChatHeader } from "./ChatHeader";
import {
  ChatMessageList,
  STARTER_PROMPTS,
  type ChatEntry,
} from "./ChatMessageList";
import {
  ChatSignInModal,
  type SignInModalStatus,
} from "./ChatSignInModal";
import { WorkbenchOpenFileContext } from "./TranscriptRow";
import type { TranscriptToolItem } from "./CodeTranscriptRow";

export { STARTER_PROMPTS };

export interface AiChatPaneProps {
  projectRoot?: string;
  className?: string;
  onOpenSettings?: () => void;
  /** Called when a user clicks an edited file chip in the transcript. */
  onOpenFile?: (filePath: string) => void;
  /** Controlled provider id. */
  providerId?: AiProviderId;
  /** Called whenever the selected provider changes. */
  onProviderChange?: (providerId: AiProviderId) => void;
}

const STORAGE_KEY = "cutcode.aiProviderCustomPaths";
const MODEL_STORAGE_KEY = "cutcode.aiModelSelections";
const VIDEO_EXTENSIONS = ["mp4", "mov", "mkv", "webm", "m4v", "avi"];

const PROVIDER_FALLBACKS: Record<
  AiProviderId,
  { displayName: string; binaryName: string; installHint: string }
> = {
  claude: {
    displayName: "Claude Code",
    binaryName: "claude",
    installHint: "Install Claude Code CLI and ensure `claude` is on PATH.",
  },
  codex: {
    displayName: "Codex",
    binaryName: "codex",
    installHint: "Install OpenAI Codex CLI (`npm i -g @openai/codex`).",
  },
  agy: {
    displayName: "Antigravity",
    binaryName: "agy",
    installHint: "Install Antigravity CLI and ensure `agy` is on PATH.",
  },
  opencode: {
    displayName: "OpenCode",
    binaryName: "opencode",
    installHint: "Install OpenCode CLI and ensure `opencode` is on PATH.",
  },
};

let idSeed = 0;

function nextId(prefix: string): string {
  idSeed += 1;
  const randomPart =
    typeof crypto !== "undefined" && typeof crypto.randomUUID === "function"
      ? crypto.randomUUID()
      : `${Date.now().toString(36)}_${Math.random().toString(36).slice(2, 10)}`;
  return `${prefix}_${randomPart}_${idSeed}`;
}

function toErrorMessage(error: unknown): string {
  if (error instanceof Error) return error.message;
  if (typeof error === "string") return error;
  return "Unknown error";
}

function normalizeCustomPaths(
  paths: Partial<Record<AiProviderId, string>>
): Partial<Record<AiProviderId, string>> {
  const normalized: Partial<Record<AiProviderId, string>> = {};
  for (const id of AI_PROVIDER_IDS) {
    const value = paths[id];
    if (typeof value === "string" && value.trim().length > 0) {
      normalized[id] = value.trim();
    }
  }
  return normalized;
}

function readStoredRecord(key: string): Partial<Record<AiProviderId, string>> {
  try {
    if (typeof window === "undefined" || !window.localStorage) return {};
    const raw = window.localStorage.getItem(key);
    if (!raw) return {};
    const parsed: unknown = JSON.parse(raw);
    if (!parsed || typeof parsed !== "object") return {};
    const record = parsed as Record<string, unknown>;
    const out: Partial<Record<AiProviderId, string>> = {};
    for (const id of AI_PROVIDER_IDS) {
      const value = record[id];
      if (typeof value === "string" && value.trim().length > 0) {
        out[id] = value.trim();
      }
    }
    return out;
  } catch {
    return {};
  }
}

function writeStoredRecord(
  key: string,
  record: Partial<Record<AiProviderId, string>>
): void {
  try {
    if (typeof window === "undefined" || !window.localStorage) return;
    window.localStorage.setItem(key, JSON.stringify(record));
  } catch {
    // best-effort persistence
  }
}

function fallbackModelsFor(providerId: AiProviderId): AiModelInfo[] {
  return AI_MODEL_OPTIONS[providerId]
    .filter((o) => o.id.trim().length > 0)
    .map((o, idx) => ({
      id: o.id,
      label: o.label,
      ...(o.hint ? { hint: o.hint } : {}),
      recommended: idx === 0,
    }));
}

function extractDroppedPath(dataTransfer: DataTransfer | null): string | null {
  if (!dataTransfer) return null;
  const files = dataTransfer.files;
  if (files && files.length > 0) {
    const file = files[0] as File & { path?: string };
    if (typeof file.path === "string" && file.path.trim().length > 0) {
      return file.path;
    }
    if (
      typeof file.name === "string" &&
      (file.name.startsWith("/") || /^[A-Za-z]:[\\/]/.test(file.name))
    ) {
      return file.name;
    }
  }
  try {
    const text =
      dataTransfer.getData("text/plain") ||
      dataTransfer.getData("text/uri-list");
    if (typeof text === "string" && text.trim().length > 0) {
      const line = text
        .split(/\r?\n/)
        .map((c) => c.trim())
        .find((c) => c.length > 0);
      if (line) return line;
    }
  } catch {
    // ignore synthetic drag events without getData
  }
  return null;
}

export function AiChatPane({
  projectRoot,
  className,
  onOpenSettings,
  onOpenFile,
  providerId,
  onProviderChange,
}: AiChatPaneProps) {
  const contextOpenFile = useContext(WorkbenchOpenFileContext);
  const requestOpenCodeFile = useEditorStore((s) => s.requestOpenCodeFile);
  const handleOpenFile =
    onOpenFile ?? contextOpenFile ?? ((path: string) => requestOpenCodeFile(path));

  const manifest = useEditorStore((s) => s.manifest);
  const storeProjectRoot = useEditorStore((s) => s.projectRoot);
  const currentTime = useEditorStore((s) => s.currentTime);
  const selectedClipIds = useEditorStore((s) => s.selectedClipIds);
  const setCurrentTime = useEditorStore((s) => s.setCurrentTime);
  const pendingAiPrompt = useEditorStore((s) => s.pendingAiPrompt);
  const clearPendingAiPrompt = useEditorStore((s) => s.clearPendingAiPrompt);

  const effectiveProjectRoot =
    projectRoot ?? (storeProjectRoot || manifest?.rootDir || "");

  const mountedRef = useRef(true);
  useEffect(() => {
    mountedRef.current = true;
    return () => {
      mountedRef.current = false;
    };
  }, []);

  // --- Providers & custom binary paths ---
  const [providers, setProviders] = useState<AiProviderInfo[]>([]);
  const [detecting, setDetecting] = useState(true);
  const [providerError, setProviderError] = useState<string | null>(null);
  const [internalProviderId, setInternalProviderId] =
    useState<AiProviderId>("claude");
  const selectedProviderId = providerId ?? internalProviderId;
  const providerTouchedRef = useRef(false);
  const onProviderChangeRef = useRef(onProviderChange);
  onProviderChangeRef.current = onProviderChange;

  const commitProviderId = useCallback(
    (nextId: AiProviderId, markTouched: boolean) => {
      setInternalProviderId(nextId);
      if (markTouched) {
        providerTouchedRef.current = true;
        onProviderChangeRef.current?.(nextId);
      }
    },
    []
  );

  const [customPaths, setCustomPaths] = useState<
    Partial<Record<AiProviderId, string>>
  >(() => readStoredRecord(STORAGE_KEY));
  const customPathsRef = useRef(customPaths);
  customPathsRef.current = customPaths;

  const runDetection = useCallback(
    async (paths: Partial<Record<AiProviderId, string>>) => {
      setDetecting(true);
      try {
        const list = await detectAiProviders(normalizeCustomPaths(paths));
        if (!mountedRef.current) return;
        setProviders(list);
        setProviderError(null);
        if (!providerTouchedRef.current) {
          const firstReady = list.find(
            (p) => p.available && p.authenticated !== false
          );
          const fallback = list.find((p) => p.available);
          const preferred = firstReady ?? fallback;
          if (preferred) commitProviderId(preferred.id, false);
        }
      } catch (error) {
        if (!mountedRef.current) return;
        setProviderError(`Provider detection failed: ${toErrorMessage(error)}`);
      } finally {
        if (mountedRef.current) setDetecting(false);
      }
    },
    [commitProviderId]
  );

  useEffect(() => {
    void runDetection(customPathsRef.current);
  }, [runDetection]);

  const providerItems = useMemo<AiProviderInfo[]>(
    () =>
      AI_PROVIDER_IDS.map((id) => {
        const detected = providers.find((p) => p.id === id);
        if (detected) return detected;
        const meta = PROVIDER_FALLBACKS[id];
        return {
          id,
          displayName: meta.displayName,
          binaryName: meta.binaryName,
          available: false,
          installHint: meta.installHint,
        };
      }),
    [providers]
  );

  const selectedProvider =
    providerItems.find((p) => p.id === selectedProviderId) ?? providerItems[0];

  // --- Live models per provider ---
  const [liveModels, setLiveModels] = useState<
    Partial<Record<AiProviderId, AiModelInfo[]>>
  >({});
  const [loadingModels, setLoadingModels] = useState(false);
  const modelFetchSeqRef = useRef(0);
  const [modelSelections, setModelSelections] = useState<
    Partial<Record<AiProviderId, string>>
  >(() => readStoredRecord(MODEL_STORAGE_KEY));
  const [customModelProviders, setCustomModelProviders] = useState<
    Partial<Record<AiProviderId, boolean>>
  >({});

  useEffect(() => {
    writeStoredRecord(MODEL_STORAGE_KEY, modelSelections);
  }, [modelSelections]);

  const fetchModels = useCallback(
    async (targetProvider: AiProviderId, forceRefresh = false) => {
      if (typeof listAiModels !== "function") return;
      const seq = ++modelFetchSeqRef.current;
      setLoadingModels(true);
      try {
        const list = await listAiModels(
          targetProvider,
          customPathsRef.current[targetProvider],
          forceRefresh
        );
        if (!mountedRef.current || seq !== modelFetchSeqRef.current) return;
        if (Array.isArray(list) && list.length > 0) {
          setLiveModels((prev) => ({ ...prev, [targetProvider]: list }));
        }
      } catch {
        // Fallback options stay active.
      } finally {
        if (mountedRef.current && seq === modelFetchSeqRef.current) {
          setLoadingModels(false);
        }
      }
    },
    []
  );

  useEffect(() => {
    void fetchModels(selectedProviderId);
  }, [selectedProviderId, fetchModels]);

  const activeModels = useMemo<AiModelInfo[]>(() => {
    const discovered = liveModels[selectedProviderId];
    return discovered && discovered.length > 0
      ? discovered
      : fallbackModelsFor(selectedProviderId);
  }, [liveModels, selectedProviderId]);

  const selectedModelId = modelSelections[selectedProviderId] ?? "";
  const isKnown =
    !selectedModelId || activeModels.some((m) => m.id === selectedModelId);
  const customModelActive =
    customModelProviders[selectedProviderId] ?? !isKnown;

  const handleSelectModel = (value: string) => {
    if (value === CUSTOM_MODEL_VALUE) {
      setCustomModelProviders((prev) => ({
        ...prev,
        [selectedProviderId]: true,
      }));
      setModelSelections((prev) => ({ ...prev, [selectedProviderId]: "" }));
      return;
    }
    setCustomModelProviders((prev) => ({
      ...prev,
      [selectedProviderId]: false,
    }));
    setModelSelections((prev) => ({ ...prev, [selectedProviderId]: value }));
  };

  const setRightPanelTab = useEditorStore((s) => s.setRightPanelTab);
  // --- Guided provider sign-in (interactive PTY modal) ---
  const [signingIn, setSigningIn] = useState(false);
  const [signInNotice, setSignInNotice] = useState<string | null>(null);
  const [signInModal, setSignInModal] = useState<{
    open: boolean;
    sessionId: string;
    providerId: AiProviderId;
    providerName: string;
    selectedTarget?: string | null;
    status: SignInModalStatus;
    output: string;
    errorMessage?: string | null;
  } | null>(null);
  const loginUnlistenersRef = useRef<UnlistenFn[]>([]);
  const loginSessionIdRef = useRef<string | null>(null);

  const cleanupLoginListeners = useCallback(() => {
    for (const fn of loginUnlistenersRef.current) {
      try {
        fn();
      } catch {
        // ignore
      }
    }
    loginUnlistenersRef.current = [];
  }, []);

  useEffect(() => {
    return () => {
      cleanupLoginListeners();
      if (loginSessionIdRef.current && typeof ptyKill === "function") {
        void Promise.resolve(ptyKill(loginSessionIdRef.current)).catch(
          () => {}
        );
        loginSessionIdRef.current = null;
      }
    };
  }, [cleanupLoginListeners]);

  const launchLoginSession = async (
    targetProviderId: AiProviderId,
    targetProviderName: string,
    target?: string
  ) => {
    if (typeof startProviderLogin !== "function") return;
    const prevSid = loginSessionIdRef.current;
    if (prevSid && typeof ptyKill === "function") {
      void Promise.resolve(ptyKill(prevSid)).catch(() => {});
    }
    cleanupLoginListeners();
    const sessionId = nextId("login");
    loginSessionIdRef.current = sessionId;

    setSigningIn(true);
    setSignInNotice(null);
    setProviderError(null);
    setSignInModal({
      open: true,
      sessionId,
      providerId: targetProviderId,
      providerName: targetProviderName,
      selectedTarget: target ?? null,
      status: "running",
      output: "",
      errorMessage: null,
    });

    try {
      if (typeof onPtyOutput === "function") {
        const unlistenOut = await onPtyOutput((event) => {
          if (
            !mountedRef.current ||
            event.sessionId !== loginSessionIdRef.current
          ) {
            return;
          }
          setSignInModal((prev) =>
            prev && prev.sessionId === sessionId
              ? { ...prev, output: prev.output + event.data }
              : prev
          );
        });
        if (typeof unlistenOut === "function") {
          loginUnlistenersRef.current.push(unlistenOut);
        }
      }

      if (typeof onPtyExit === "function") {
        const unlistenExit = await onPtyExit((event) => {
          if (
            !mountedRef.current ||
            event.sessionId !== loginSessionIdRef.current
          ) {
            return;
          }
          cleanupLoginListeners();
          loginSessionIdRef.current = null;
          setSigningIn(false);
          const succeeded =
            event.exitCode === undefined || event.exitCode === 0;
          setSignInModal((prev) =>
            prev && prev.sessionId === sessionId
              ? {
                  ...prev,
                  status: succeeded ? "succeeded" : "failed",
                  errorMessage: succeeded
                    ? null
                    : `Sign-in exited with code ${event.exitCode}`,
                }
              : prev
          );
          if (succeeded) {
            setSignInNotice(
              `${targetProviderName} sign-in completed. Refreshing provider status and models…`
            );
          }
          void runDetection(customPathsRef.current);
          void fetchModels(targetProviderId, true);
        });
        if (typeof unlistenExit === "function") {
          loginUnlistenersRef.current.push(unlistenExit);
        }
      }

      await startProviderLogin({
        sessionId,
        providerId: targetProviderId,
        customBinaryPath: customPathsRef.current[targetProviderId],
        target,
      });
    } catch (error) {
      cleanupLoginListeners();
      loginSessionIdRef.current = null;
      if (!mountedRef.current) return;
      const msg = toErrorMessage(error);
      setSigningIn(false);
      setProviderError(`Sign-in failed: ${msg}`);
      setSignInModal((prev) =>
        prev && prev.sessionId === sessionId
          ? { ...prev, status: "failed", errorMessage: msg }
          : prev
      );
    }
  };

  const handleSignIn = async () => {
    if (signingIn || typeof startProviderLogin !== "function") return;
    if (selectedProviderId === "opencode") {
      setSignInNotice(null);
      setProviderError(null);
      setSignInModal({
        open: true,
        sessionId: "",
        providerId: selectedProviderId,
        providerName: selectedProvider.displayName,
        selectedTarget: null,
        status: "choose_target",
        output: "",
        errorMessage: null,
      });
      return;
    }
    await launchLoginSession(selectedProviderId, selectedProvider.displayName);
  };

  const handleSignInInput = (data: string) => {
    const sid = loginSessionIdRef.current;
    if (!sid || typeof ptyWrite !== "function") return;
    void Promise.resolve(ptyWrite(sid, data)).catch((err) => {
      if (!mountedRef.current) return;
      setSignInModal((prev) =>
        prev
          ? { ...prev, errorMessage: `Failed to send input: ${toErrorMessage(err)}` }
          : prev
      );
    });
  };

  const handleSignInCancel = () => {
    const sid = loginSessionIdRef.current;
    cleanupLoginListeners();
    loginSessionIdRef.current = null;
    setSigningIn(false);
    setSignInModal(null);
    if (sid && typeof ptyKill === "function") {
      void Promise.resolve(ptyKill(sid)).catch(() => {});
    }
  };

  const handleSignInClose = () => {
    setSignInModal(null);
  };

  // --- Reference video ---
  const [referenceVideo, setReferenceVideo] =
    useState<ReferenceVideoInfo | null>(null);
  const [extracting, setExtracting] = useState(false);
  const [attachmentError, setAttachmentError] = useState<string | null>(null);
  const [isDraggingVideo, setIsDraggingVideo] = useState(false);

  const handleReferencePath = async (path: string) => {
    setAttachmentError(null);
    setExtracting(true);
    try {
      const info = await extractReferenceVideo(effectiveProjectRoot, path);
      if (!mountedRef.current) return;
      setReferenceVideo(info);
    } catch (error) {
      if (!mountedRef.current) return;
      setAttachmentError(
        `Could not extract reference video: ${toErrorMessage(error)}`
      );
    } finally {
      if (mountedRef.current) setExtracting(false);
    }
  };

  const handleAttachClick = async () => {
    setAttachmentError(null);
    try {
      const picked = await openFileDialog({
        title: "Attach reference video",
        multiple: false,
        filters: [{ name: "Video", extensions: VIDEO_EXTENSIONS }],
      });
      if (!mountedRef.current) return;
      const path = Array.isArray(picked) ? picked[0] : picked;
      if (!path) return;
      await handleReferencePath(path);
    } catch (error) {
      if (!mountedRef.current) return;
      setAttachmentError(
        `Could not open file dialog: ${toErrorMessage(error)}`
      );
    }
  };

  const handleDragOver = (event: ReactDragEvent<HTMLDivElement>) => {
    event.preventDefault();
    event.dataTransfer.dropEffect = "copy";
    if (!isDraggingVideo) setIsDraggingVideo(true);
  };

  const handleDragLeave = (event: ReactDragEvent<HTMLDivElement>) => {
    event.preventDefault();
    const related = event.relatedTarget as Node | null;
    if (!related || !event.currentTarget.contains(related)) {
      setIsDraggingVideo(false);
    }
  };

  const handleDrop = (event: ReactDragEvent<HTMLDivElement>) => {
    event.preventDefault();
    setIsDraggingVideo(false);
    const droppedPath = extractDroppedPath(event.dataTransfer);
    if (!droppedPath) {
      setAttachmentError(
        "Could not read a file path from the drop. Use Ref Video instead."
      );
      return;
    }
    void handleReferencePath(droppedPath);
  };

  // --- Context toggles & composer state ---
  const [includePlayheadContext, setIncludePlayheadContext] = useState(true);
  const [includeSelectedClipContext, setIncludeSelectedClipContext] =
    useState(true);
  const [includeTemplatesContext, setIncludeTemplatesContext] = useState(true);
  const [prompt, setPrompt] = useState("");
  const [focusNonce, setFocusNonce] = useState(0);

  // Pre-fill prompt when requested from Templates tab ("Ask AI to customize").
  useEffect(() => {
    if (!pendingAiPrompt) return;
    setPrompt(pendingAiPrompt.text);
    setFocusNonce((n) => n + 1);
    clearPendingAiPrompt();
  }, [pendingAiPrompt, clearPendingAiPrompt]);

  // --- Transcript & run lifecycle ---
  const [entries, setEntries] = useState<ChatEntry[]>([]);
  const [sending, setSending] = useState(false);
  const [activeRunId, setActiveRunId] = useState<string | null>(null);
  const [stopping, setStopping] = useState(false);
  const [composerError, setComposerError] = useState<string | null>(null);

  const activeRunIdRef = useRef<string | null>(null);
  const activeRunProviderRef = useRef<AiProviderId>("claude");
  const runPromptsRef = useRef<Map<string, string>>(new Map());
  const allowedRunIdsRef = useRef<Set<string>>(new Set());
  const finishedRunIdsRef = useRef<Set<string>>(new Set());
  const stoppedRunIdsRef = useRef<Set<string>>(new Set());

  const handleChatEvent = useCallback((event: AgentChatEvent) => {
    if (!allowedRunIdsRef.current.has(event.runId)) return;

    const updateAssistant = (updater: (entry: ChatEntry) => ChatEntry) => {
      setEntries((previous) => {
        const index = previous.findIndex(
          (entry) => entry.kind === "assistant" && entry.runId === event.runId
        );
        if (index >= 0) {
          const next = [...previous];
          next[index] = updater(next[index]);
          return next;
        }
        const base: ChatEntry = {
          id: nextId("assistant"),
          kind: "assistant",
          runId: event.runId,
          providerId: event.providerId,
          content: "",
          timestamp: event.timestamp || new Date().toISOString(),
          status: "streaming",
          tools: [],
          filePaths: [],
          retryPrompt: runPromptsRef.current.get(event.runId),
        };
        return [...previous, updater(base)];
      });
    };

    const finish = () => {
      finishedRunIdsRef.current.add(event.runId);
      if (activeRunIdRef.current === event.runId) {
        activeRunIdRef.current = null;
        setActiveRunId(null);
        setSending(false);
        setStopping(false);
      }
    };

    switch (event.kind) {
      case "started":
        updateAssistant((entry) => ({ ...entry, status: "streaming" }));
        break;
      case "delta":
        updateAssistant((entry) => ({
          ...entry,
          content: entry.content + (event.text ?? ""),
          status: "streaming",
        }));
        break;
      case "tool_use":
        updateAssistant((entry) => {
          const summary =
            typeof event.text === "string" && event.text.trim().length > 0
              ? event.text.trim()
              : undefined;
          const nextTool: TranscriptToolItem = {
            id: nextId("tool"),
            name: event.toolName ?? "Tool",
            ...(summary ? { summary } : {}),
          };
          return { ...entry, tools: [...(entry.tools ?? []), nextTool] };
        });
        break;
      case "file_changed":
        updateAssistant((entry) => ({
          ...entry,
          filePaths: [
            ...(entry.filePaths ?? []),
            { id: nextId("file"), path: event.filePath ?? "Unknown file" },
          ],
        }));
        break;
      case "question":
        if (event.questions && event.questions.length > 0) {
          updateAssistant((entry) => ({
            ...entry,
            questions: event.questions,
          }));
        }
        break;
      case "completed":
        updateAssistant((entry) => ({
          ...entry,
          content:
            event.text && entry.content.length === 0
              ? event.text
              : entry.content,
          status: "completed",
        }));
        finish();
        break;
      case "error":
        updateAssistant((entry) => ({
          ...entry,
          status: "error",
          errorText:
            event.text && event.text.trim().length > 0
              ? event.text
              : "Agent run failed.",
        }));
        finish();
        break;
      case "stopped":
        updateAssistant((entry) => ({ ...entry, status: "stopped" }));
        finish();
        break;
    }
  }, []);

  const handleChatEventRef = useRef(handleChatEvent);
  handleChatEventRef.current = handleChatEvent;

  useEffect(() => {
    let disposed = false;
    let unlisten: UnlistenFn | undefined;
    const subscription = onAgentChatEvent((event) => {
      if (!disposed) handleChatEventRef.current(event);
    });
    Promise.resolve(subscription)
      .then((fn) => {
        if (typeof fn !== "function") return;
        if (disposed) fn();
        else unlisten = fn;
      })
      .catch(() => {
        // non-Tauri preview
      });
    return () => {
      disposed = true;
      if (unlisten) unlisten();
    };
  }, []);

  const isRunning = sending || activeRunId !== null;
  const canSend = prompt.trim().length > 0 && manifest !== null && !isRunning;

  const dispatchPrompt = async (rawText: string) => {
    const text = rawText.trim();
    if (!text || !manifest || isRunning) return;

    const runId = nextId("run");
    const targetProvider = selectedProviderId;
    const referenceSnapshot = referenceVideo ?? undefined;
    const customPath = customPaths[targetProvider]?.trim() || undefined;
    const request: AgentPromptRequest = {
      runId,
      providerId: targetProvider,
      projectRoot: effectiveProjectRoot,
      prompt: text,
      manifest,
      playheadTime: currentTime,
      selectedClipIds: [...selectedClipIds],
      includePlayheadContext,
      includeSelectedClipContext,
      includeTemplatesContext,
      ...(referenceSnapshot ? { referenceVideo: referenceSnapshot } : {}),
      ...(customPath ? { customBinaryPath: customPath } : {}),
      ...(selectedModelId.trim() ? { model: selectedModelId.trim() } : {}),
    };

    setComposerError(null);
    setPrompt("");
    runPromptsRef.current.set(runId, text);
    allowedRunIdsRef.current.add(runId);
    activeRunProviderRef.current = targetProvider;
    activeRunIdRef.current = runId;
    setActiveRunId(runId);
    setSending(true);
    useAgentActivityStore
      .getState()
      .beginRun({ runId, providerId: targetProvider, prompt: text });

    setEntries((previous) => [
      ...previous,
      {
        id: nextId("user"),
        kind: "user",
        runId,
        providerId: targetProvider,
        content: text,
        timestamp: new Date().toISOString(),
        referenceVideo: referenceSnapshot,
      },
    ]);

    try {
      const resolvedRunId = await agentSendPrompt(request);
      if (!mountedRef.current) return;
      const responseRunId =
        typeof resolvedRunId === "string" && resolvedRunId.trim().length > 0
          ? resolvedRunId
          : runId;
      runPromptsRef.current.set(responseRunId, text);
      allowedRunIdsRef.current.add(responseRunId);
      if (responseRunId !== runId) {
        useAgentActivityStore.getState().remapRunId(runId, responseRunId);
      }

      if (stoppedRunIdsRef.current.has(runId)) {
        stoppedRunIdsRef.current.add(responseRunId);
        finishedRunIdsRef.current.add(responseRunId);
      } else if (!finishedRunIdsRef.current.has(responseRunId)) {
        activeRunIdRef.current = responseRunId;
        setActiveRunId(responseRunId);
      } else if (
        activeRunIdRef.current === runId ||
        activeRunIdRef.current === responseRunId
      ) {
        activeRunIdRef.current = null;
        setActiveRunId(null);
      }
      setSending(false);
    } catch (error) {
      if (!mountedRef.current) return;
      const message = toErrorMessage(error);
      useAgentActivityStore.getState().failRun(runId, targetProvider, message);
      setComposerError(`Could not start agent: ${message}`);
      setEntries((previous) => [
        ...previous,
        {
          id: nextId("system"),
          kind: "system",
          runId,
          providerId: targetProvider,
          content: `Could not start agent: ${message}`,
          timestamp: new Date().toISOString(),
          status: "error",
        },
      ]);
      finishedRunIdsRef.current.add(runId);
      if (activeRunIdRef.current === runId) {
        activeRunIdRef.current = null;
        setActiveRunId(null);
      }
      setSending(false);
      setPrompt((current) => (current.trim().length > 0 ? current : text));
    }
  };

  const handleStop = async () => {
    const runId = activeRunIdRef.current ?? activeRunId;
    if (!runId || stopping) return;
    setStopping(true);
    stoppedRunIdsRef.current.add(runId);
    try {
      await agentStop(runId);
    } catch (error) {
      if (mountedRef.current) {
        setComposerError(`Failed to stop agent: ${toErrorMessage(error)}`);
      }
    } finally {
      finishedRunIdsRef.current.add(runId);
      useAgentActivityStore.getState().markStopped(runId);
      if (mountedRef.current) {
        setEntries((previous) => {
          const index = previous.findIndex(
            (entry) => entry.kind === "assistant" && entry.runId === runId
          );
          if (index >= 0) {
            const next = [...previous];
            next[index] = { ...next[index], status: "stopped" };
            return next;
          }
          return [
            ...previous,
            {
              id: nextId("assistant"),
              kind: "assistant",
              runId,
              providerId: activeRunProviderRef.current,
              content: "",
              timestamp: new Date().toISOString(),
              status: "stopped",
              tools: [],
              filePaths: [],
            },
          ];
        });
      }
      if (activeRunIdRef.current === runId) {
        activeRunIdRef.current = null;
        setActiveRunId(null);
      }
      setSending(false);
      if (mountedRef.current) setStopping(false);
    }
  };

  return (
    <div
      data-testid="ai-chat-pane"
      className={`relative flex h-full min-h-0 flex-col ${className ?? ""}`}
      style={{ color: "var(--text-primary)" }}
      onDragOver={handleDragOver}
      onDragLeave={handleDragLeave}
      onDrop={handleDrop}
    >
      {isDraggingVideo ? (
        <div
          className="pointer-events-none absolute inset-2 z-30 flex items-center justify-center rounded-[var(--radius-md)] border-2 border-dashed p-4 text-center"
          style={{
            borderColor: "var(--accent-crimson-hover)",
            backgroundColor: "rgba(159, 18, 57, 0.22)",
            color: "#FFFFFF",
          }}
        >
          <span className="text-xs font-semibold">
            Drop video to use as reference
          </span>
        </div>
      ) : null}

      <ChatHeader
        providers={providerItems}
        selectedProvider={selectedProvider}
        detecting={detecting}
        providerError={providerError}
        models={activeModels}
        loadingModels={loadingModels}
        selectedModelId={selectedModelId}
        customModelActive={customModelActive}
        customPaths={customPaths}
        signingIn={signingIn}
        signInNotice={signInNotice}
        onSelectProvider={(id) => commitProviderId(id, true)}
        onRefreshProviders={() => void runDetection(customPathsRef.current)}
        onSelectModel={handleSelectModel}
        onCustomModelChange={(val) =>
          setModelSelections((prev) => ({
            ...prev,
            [selectedProviderId]: val,
          }))
        }
        onRefreshModels={() => void fetchModels(selectedProviderId, true)}
        onSignIn={() => void handleSignIn()}
        onSaveCustomPaths={(paths) => {
          const normalized = normalizeCustomPaths(paths);
          setCustomPaths(normalized);
          customPathsRef.current = normalized;
          writeStoredRecord(STORAGE_KEY, normalized);
          void runDetection(normalized);
          void fetchModels(selectedProviderId, true);
        }}
        onOpenSettings={onOpenSettings}
      />

      <ChatMessageList
        entries={entries}
        providers={providerItems}
        onStarterPrompt={(starter) => {
          setPrompt(starter);
          setFocusNonce((n) => n + 1);
        }}
        onOpenFile={handleOpenFile}
        onJumpToTime={(secs) => setCurrentTime(secs)}
        onAnswerQuestion={(answer) => void dispatchPrompt(answer)}
        onRetry={(retryText) => void dispatchPrompt(retryText)}
      />

      <ChatComposer
        prompt={prompt}
        providerDisplayName={selectedProvider.displayName}
        hasManifest={manifest !== null}
        currentTime={currentTime}
        includePlayheadContext={includePlayheadContext}
        includeSelectedClipContext={includeSelectedClipContext}
        includeTemplatesContext={includeTemplatesContext}
        referenceVideo={referenceVideo}
        projectRoot={effectiveProjectRoot || undefined}
        extracting={extracting}
        isRunning={isRunning}
        stopping={stopping}
        canSend={canSend}
        composerError={composerError}
        attachmentError={attachmentError}
        focusNonce={focusNonce}
        onPromptChange={setPrompt}
        onTogglePlayhead={() => setIncludePlayheadContext((v) => !v)}
        onToggleSelectedClip={() => setIncludeSelectedClipContext((v) => !v)}
        onToggleTemplates={() => setIncludeTemplatesContext((v) => !v)}
        onAttachReference={() => void handleAttachClick()}
        onRemoveReference={() => setReferenceVideo(null)}
        onSend={() => void dispatchPrompt(prompt)}
        onStop={() => void handleStop()}
      />

      {signInModal ? (
        <ChatSignInModal
          open={signInModal.open}
          providerId={signInModal.providerId}
          providerName={signInModal.providerName}
          selectedTarget={signInModal.selectedTarget}
          status={signInModal.status}
          output={signInModal.output}
          errorMessage={signInModal.errorMessage}
          onStartWithTarget={(target) =>
            void launchLoginSession(
              signInModal.providerId,
              signInModal.providerName,
              target
            )
          }
          onBackToTargets={() => {
            const sid = loginSessionIdRef.current;
            cleanupLoginListeners();
            loginSessionIdRef.current = null;
            setSigningIn(false);
            if (sid && typeof ptyKill === "function") {
              void Promise.resolve(ptyKill(sid)).catch(() => {});
            }
            setSignInModal((prev) =>
              prev
                ? {
                    ...prev,
                    sessionId: "",
                    selectedTarget: null,
                    status: "choose_target",
                    output: "",
                    errorMessage: null,
                  }
                : null
            );
          }}
          onSubmitInput={handleSignInInput}
          onOpenTerminal={() => {
            handleSignInCancel();
            setRightPanelTab("advanced");
          }}
          onRetry={() =>
            void launchLoginSession(
              signInModal.providerId,
              signInModal.providerName,
              signInModal.selectedTarget ?? undefined
            )
          }
          onCancel={handleSignInCancel}
          onClose={handleSignInClose}
        />
      ) : null}
    </div>
  );
}

export default AiChatPane;
