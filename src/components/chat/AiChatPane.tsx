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
  appendAgentHistory,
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
  resolveLearnedSkillProposal,
  saveChatAttachment,
  startProviderLogin,
  type UnlistenFn,
} from "../../lib/tauriBridge";
import {
  AI_MODEL_OPTIONS,
  CUSTOM_MODEL_VALUE,
} from "../../lib/aiModels";
import { useEditorStore } from "../../store/useEditorStore";
import { useAgentActivityStore } from "../../store/useAgentActivityStore";
import { isDemoManifest } from "../../templates/demoProject";
import {
  AI_PROVIDER_IDS,
  CHAT_IMAGE_EXTENSIONS,
  CHAT_IMAGE_MAX_BYTES,
  CHAT_IMAGE_MAX_COUNT,
  type AgentChatEvent,
  type AgentHistoryEntry,
  type AgentPromptRequest,
  type AiModelInfo,
  type AiProviderId,
  type AiProviderInfo,
  type ChatImageAttachment,
} from "../../types/agent";
import type { ReferenceVideoInfo } from "../../types/project";
import { ChatComposer } from "./ChatComposer";
import { ChatHeader } from "./ChatHeader";
import {
  ChatMessageList,
  STARTER_PROMPTS,
  type ChatEntry,
  type LearnedSkillCardItem,
} from "./ChatMessageList";
import {
  ChatSignInModal,
  type SignInModalStatus,
} from "./ChatSignInModal";
import { OnboardingPreferencesModal } from "./OnboardingPreferencesModal";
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
  /**
   * When false, the host shell (e.g. AppShell) renders OnboardingPreferencesModal
   * globally so duplicate modals are avoided. Defaults to true for standalone usage.
   */
  renderOnboardingModal?: boolean;
}

const STORAGE_KEY = "cutcode.aiProviderCustomPaths";
const MODEL_STORAGE_KEY = "cutcode.aiModelSelections";
const VIDEO_EXTENSIONS = ["mp4", "mov", "mkv", "webm", "m4v", "avi"];
const ALLOWED_IMAGE_EXT_SET = new Set<string>(CHAT_IMAGE_EXTENSIONS);

function getFileExtension(name: string): string {
  const base = name.split(/[\\/]/).pop() ?? name;
  const idx = base.lastIndexOf(".");
  if (idx <= 0 || idx === base.length - 1) return "";
  return base.slice(idx + 1).toLowerCase();
}

function extensionFromMime(mime: string): string | null {
  switch (mime.toLowerCase()) {
    case "image/png":
      return "png";
    case "image/jpeg":
    case "image/jpg":
      return "jpg";
    case "image/webp":
      return "webp";
    case "image/gif":
      return "gif";
    default:
      return null;
  }
}

function isDroppedImageFile(file: File): boolean {
  if (typeof file.type === "string" && file.type.startsWith("image/")) {
    return true;
  }
  return ALLOWED_IMAGE_EXT_SET.has(getFileExtension(file.name));
}

function normalizeImageFileName(file: File): { fileName: string; ext: string } {
  const rawName = (file.name || "").split(/[\\/]/).pop()?.trim() || "";
  const existingExt = getFileExtension(rawName);
  if (existingExt) {
    return { fileName: rawName, ext: existingExt };
  }
  const mimeExt = extensionFromMime(file.type || "");
  if (mimeExt) {
    const stem = rawName || `pasted-image-${Date.now()}`;
    return { fileName: `${stem}.${mimeExt}`, ext: mimeExt };
  }
  return { fileName: rawName || "image", ext: "" };
}

function readFileAsDataUrl(file: File): Promise<string> {
  return new Promise<string>((resolve, reject) => {
    if (typeof FileReader === "undefined") {
      reject(new Error("FileReader is unavailable in this environment."));
      return;
    }
    const reader = new FileReader();
    reader.onload = () => {
      if (typeof reader.result === "string") {
        resolve(reader.result);
      } else {
        reject(new Error(`Could not read "${file.name}".`));
      }
    };
    reader.onerror = () => {
      reject(reader.error ?? new Error(`Could not read "${file.name}".`));
    };
    reader.readAsDataURL(file);
  });
}

function historyEntryToChatEntry(
  raw: unknown,
  usedIds: Set<string>,
  fallbackIndex: number
): ChatEntry | null {
  if (!raw || typeof raw !== "object") return null;
  const item = raw as Partial<AgentHistoryEntry>;
  const role =
    item.role === "user" || item.role === "assistant" || item.role === "system"
      ? item.role
      : null;
  if (!role) return null;
  const baseId =
    typeof item.id === "string" && item.id.trim().length > 0
      ? item.id.trim()
      : `hist_${fallbackIndex}`;
  let uniqueId = baseId;
  let suffix = 1;
  while (usedIds.has(uniqueId)) {
    suffix += 1;
    uniqueId = `${baseId}_${suffix}`;
  }
  usedIds.add(uniqueId);

  const status =
    item.status === "completed" ||
    item.status === "error" ||
    item.status === "stopped"
      ? item.status
      : role === "assistant"
        ? "completed"
        : undefined;

  return {
    id: uniqueId,
    kind: role,
    ...(typeof item.runId === "string" && item.runId ? { runId: item.runId } : {}),
    ...(item.providerId ? { providerId: item.providerId } : {}),
    ...(typeof item.model === "string" && item.model.trim()
      ? { model: item.model.trim() }
      : {}),
    content: typeof item.content === "string" ? item.content : "",
    timestamp:
      typeof item.timestamp === "string" && item.timestamp
        ? item.timestamp
        : new Date().toISOString(),
    ...(status ? { status } : {}),
    ...(typeof item.error === "string" && item.error.trim()
      ? { errorText: item.error.trim() }
      : {}),
    ...(Array.isArray(item.images) && item.images.length > 0
      ? { images: item.images }
      : {}),
    ...(item.selectedObject ? { selectedObject: item.selectedObject } : {}),
    ...(typeof item.referenceVideoName === "string" && item.referenceVideoName
      ? { referenceVideoName: item.referenceVideoName }
      : {}),
  };
}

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
  renderOnboardingModal = true,
}: AiChatPaneProps) {
  const contextOpenFile = useContext(WorkbenchOpenFileContext);
  const requestOpenCodeFile = useEditorStore((s) => s.requestOpenCodeFile);
  const handleOpenFile =
    onOpenFile ?? contextOpenFile ?? ((path: string) => requestOpenCodeFile(path));

  const manifest = useEditorStore((s) => s.manifest);
  const storeProjectRoot = useEditorStore((s) => s.projectRoot);
  const currentTime = useEditorStore((s) => s.currentTime);
  const selectedClipIds = useEditorStore((s) => s.selectedClipIds);
  const selectedObject = useEditorStore((s) => s.selectedObject);
  const clearSelectedObject = useEditorStore((s) => s.clearSelectedObject);
  const setCurrentTime = useEditorStore((s) => s.setCurrentTime);
  const pendingAiPrompt = useEditorStore((s) => s.pendingAiPrompt);
  const clearPendingAiPrompt = useEditorStore((s) => s.clearPendingAiPrompt);
  const projectPreferences = useEditorStore((s) => s.projectPreferences);
  const projectPreferencesLoaded = useEditorStore(
    (s) => s.projectPreferencesLoaded
  );
  const projectPreferencesRoot = useEditorStore(
    (s) => s.projectPreferencesRoot
  );
  const onboardingModalOpen = useEditorStore((s) => s.onboardingModalOpen);
  const onboardingTriggerSource = useEditorStore(
    (s) => s.onboardingTriggerSource
  );
  const loadProjectPreferences = useEditorStore(
    (s) => s.loadProjectPreferences
  );
  const saveProjectPreferences = useEditorStore(
    (s) => s.saveProjectPreferences
  );
  const requestOnboarding = useEditorStore((s) => s.requestOnboarding);
  const closeOnboardingModal = useEditorStore((s) => s.closeOnboardingModal);

  const effectiveProjectRoot =
    projectRoot ?? (storeProjectRoot || manifest?.rootDir || "");
  const isRealProject =
    Boolean(effectiveProjectRoot.trim()) && !isDemoManifest(manifest);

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

  // --- Reference video & image attachments ---
  const [referenceVideo, setReferenceVideo] =
    useState<ReferenceVideoInfo | null>(null);
  const [attachedImages, setAttachedImages] = useState<ChatImageAttachment[]>(
    []
  );
  const [imagePreviewUrls, setImagePreviewUrls] = useState<
    Record<string, string>
  >({});
  const [uploadingImages, setUploadingImages] = useState(false);
  const [extracting, setExtracting] = useState(false);
  const [attachmentError, setAttachmentError] = useState<string | null>(null);
  const [isDraggingMedia, setIsDraggingMedia] = useState(false);
  const readingClipboardImageRef = useRef(false);

  const handleAddImageFiles = async (files: File[]) => {
    if (files.length === 0) return;
    const originRoot = effectiveProjectRootRef.current.trim();
    setAttachmentError(null);

    const remaining = CHAT_IMAGE_MAX_COUNT - attachedImages.length;
    if (remaining <= 0) {
      setAttachmentError(
        `Up to ${CHAT_IMAGE_MAX_COUNT} images can be attached per prompt.`
      );
      return;
    }

    const errors: string[] = [];
    let filesToProcess = files;
    if (files.length > remaining) {
      errors.push(
        `Up to ${CHAT_IMAGE_MAX_COUNT} images per prompt are allowed; extra files were skipped.`
      );
      filesToProcess = files.slice(0, remaining);
    }

    setUploadingImages(true);
    const added: ChatImageAttachment[] = [];
    const previews: Record<string, string> = {};

    try {
      for (const file of filesToProcess) {
        if (!mountedRef.current || effectiveProjectRootRef.current.trim() !== originRoot) {
          return;
        }
        const { fileName, ext } = normalizeImageFileName(file);
        if (!ALLOWED_IMAGE_EXT_SET.has(ext)) {
          errors.push(
            `Unsupported image format "${fileName}". Allowed: ${CHAT_IMAGE_EXTENSIONS.join(", ")}.`
          );
          continue;
        }
        if (file.size <= 0) {
          errors.push(`"${fileName}" is empty.`);
          continue;
        }
        if (file.size > CHAT_IMAGE_MAX_BYTES) {
          errors.push(`"${fileName}" exceeds the 10 MB image size limit.`);
          continue;
        }
        try {
          const dataUrl = await readFileAsDataUrl(file);
          if (!mountedRef.current || effectiveProjectRootRef.current.trim() !== originRoot) {
            return;
          }
          const commaIndex = dataUrl.indexOf(",");
          const base64 =
            commaIndex >= 0 ? dataUrl.slice(commaIndex + 1) : dataUrl;
          if (typeof saveChatAttachment !== "function") {
            throw new Error("Image attachment service is unavailable.");
          }
          const saved = await saveChatAttachment(originRoot, fileName, base64);
          if (!mountedRef.current || effectiveProjectRootRef.current.trim() !== originRoot) {
            return;
          }
          added.push(saved);
          previews[saved.id] = dataUrl;
        } catch (err) {
          errors.push(
            `Could not attach "${fileName}": ${toErrorMessage(err)}`
          );
        }
      }

      if (!mountedRef.current || effectiveProjectRootRef.current.trim() !== originRoot) {
        return;
      }
      if (added.length > 0) {
        setAttachedImages((prev) =>
          [...prev, ...added].slice(0, CHAT_IMAGE_MAX_COUNT)
        );
        setImagePreviewUrls((prev) => ({ ...prev, ...previews }));
      }
      if (errors.length > 0) {
        setAttachmentError(errors.join(" "));
      }
    } finally {
      if (mountedRef.current && effectiveProjectRootRef.current.trim() === originRoot) {
        setUploadingImages(false);
      }
    }
  };

  const handleRemoveImage = (imageId: string) => {
    setAttachedImages((prev) => prev.filter((img) => img.id !== imageId));
    setAttachmentError(null);
  };

  const handlePasteClipboardFallback = async (): Promise<boolean> => {
    if (readingClipboardImageRef.current) return false;
    readingClipboardImageRef.current = true;
    try {
      // 1. Native desktop clipboard (fixes Linux WebKitGTK `<textarea>` paste
      // where clipboard images & copied file URIs are hidden from DOM events).
      if (typeof readClipboardImages === "function") {
        try {
          const payloads = await readClipboardImages();
          if (Array.isArray(payloads) && payloads.length > 0) {
            const files: File[] = [];
            for (const item of payloads) {
              if (!item || typeof item.dataBase64 !== "string" || !item.dataBase64) {
                continue;
              }
              const binary = atob(item.dataBase64);
              const bytes = new Uint8Array(binary.length);
              for (let i = 0; i < binary.length; i += 1) {
                bytes[i] = binary.charCodeAt(i);
              }
              files.push(
                new File([bytes], item.fileName || "pasted-image.png", {
                  type: item.mimeType || "image/png",
                })
              );
            }
            if (files.length > 0) {
              await handleAddImageFiles(files);
              return true;
            }
          }
        } catch {
          // Fall through to browser Async Clipboard API below.
        }
      }

      // 2. Browser Async Clipboard API fallback (non-Tauri or WebView with read()).
      if (
        typeof navigator !== "undefined" &&
        navigator.clipboard &&
        typeof navigator.clipboard.read === "function"
      ) {
        try {
          const clipboardItems = await navigator.clipboard.read();
          const files: File[] = [];
          for (const item of clipboardItems) {
            const imageType = item.types.find((t) =>
              t.toLowerCase().startsWith("image/")
            );
            if (!imageType) continue;
            const blob = await item.getType(imageType);
            const ext = extensionFromMime(imageType) ?? "png";
            files.push(
              new File([blob], `pasted-image-${Date.now()}-${files.length}.${ext}`, {
                type: imageType,
              })
            );
            if (files.length >= CHAT_IMAGE_MAX_COUNT) break;
          }
          if (files.length > 0) {
            await handleAddImageFiles(files);
            return true;
          }
        } catch {
          // Clipboard read permission denied or unsupported — ignore silently.
        }
      }

      return false;
    } finally {
      readingClipboardImageRef.current = false;
    }
  };

  const handleReferencePath = async (path: string) => {
    const originRoot = effectiveProjectRootRef.current.trim();
    setAttachmentError(null);
    setExtracting(true);
    try {
      const info = await extractReferenceVideo(originRoot, path);
      if (!mountedRef.current || effectiveProjectRootRef.current.trim() !== originRoot) {
        return;
      }
      setReferenceVideo(info);
    } catch (error) {
      if (!mountedRef.current || effectiveProjectRootRef.current.trim() !== originRoot) {
        return;
      }
      setAttachmentError(
        `Could not extract reference video: ${toErrorMessage(error)}`
      );
    } finally {
      if (mountedRef.current && effectiveProjectRootRef.current.trim() === originRoot) {
        setExtracting(false);
      }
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
    if (!isDraggingMedia) setIsDraggingMedia(true);
  };

  const handleDragLeave = (event: ReactDragEvent<HTMLDivElement>) => {
    event.preventDefault();
    const related = event.relatedTarget as Node | null;
    if (!related || !event.currentTarget.contains(related)) {
      setIsDraggingMedia(false);
    }
  };

  const handleDrop = (event: ReactDragEvent<HTMLDivElement>) => {
    event.preventDefault();
    setIsDraggingMedia(false);
    const droppedFiles = Array.from(event.dataTransfer?.files ?? []);
    const imageFiles = droppedFiles.filter(isDroppedImageFile);
    if (imageFiles.length > 0) {
      void handleAddImageFiles(imageFiles);
      return;
    }
    const droppedPath = extractDroppedPath(event.dataTransfer);
    if (!droppedPath) {
      setAttachmentError(
        "Could not read a file from the drop. Use Image or Ref Video instead."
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

  // --- Transcript, shared history, learned skill cards & run lifecycle ---
  const [entries, setEntries] = useState<ChatEntry[]>([]);
  const [skillProposals, setSkillProposals] = useState<LearnedSkillCardItem[]>(
    []
  );
  const [sending, setSending] = useState(false);
  const [activeRunId, setActiveRunId] = useState<string | null>(null);
  const [stopping, setStopping] = useState(false);
  const [composerError, setComposerError] = useState<string | null>(null);
  const [waitingForOnboarding, setWaitingForOnboarding] = useState(false);

  const pendingOnboardingPromptRef = useRef<string | null>(null);
  const effectiveProjectRootRef = useRef(effectiveProjectRoot);
  effectiveProjectRootRef.current = effectiveProjectRoot;
  const isRealProjectRef = useRef(isRealProject);
  isRealProjectRef.current = isRealProject;

  const dispatchingRef = useRef(false);
  const activeRunIdRef = useRef<string | null>(null);
  const activeRunProviderRef = useRef<AiProviderId>("claude");
  const runPromptsRef = useRef<Map<string, string>>(new Map());
  const runMetaRef = useRef<
    Map<
      string,
      {
        prompt: string;
        providerId: AiProviderId;
        model?: string;
        content: string;
        assistantEntryId?: string;
        projectRoot: string;
        isRealProject: boolean;
      }
    >
  >(new Map());
  const allowedRunIdsRef = useRef<Set<string>>(new Set());
  const finishedRunIdsRef = useRef<Set<string>>(new Set());
  const stoppedRunIdsRef = useRef<Set<string>>(new Set());
  const persistedAssistantRunsRef = useRef<Set<string>>(new Set());

  // Hydrate shared conversation history and project preferences when the active project changes.
  // Detaches active UI run state while preserving runMetaRef/allowedRunIdsRef so any
  // background run still persists its terminal turn to its originating projectRoot.
  useEffect(() => {
    let cancelled = false;
    activeRunIdRef.current = null;
    dispatchingRef.current = false;
    pendingOnboardingPromptRef.current = null;
    setActiveRunId(null);
    setSending(false);
    setStopping(false);
    setUploadingImages(false);
    setExtracting(false);
    setWaitingForOnboarding(false);
    setEntries([]);
    setSkillProposals([]);
    setAttachedImages([]);
    setImagePreviewUrls({});
    setReferenceVideo(null);
    setAttachmentError(null);
    setComposerError(null);

    if (!isRealProject) return;

    void loadProjectPreferences(effectiveProjectRoot);

    if (typeof readAgentHistory !== "function") return;
    void readAgentHistory(effectiveProjectRoot)
      .then((history) => {
        if (
          cancelled ||
          !mountedRef.current ||
          effectiveProjectRootRef.current.trim() !== effectiveProjectRoot.trim()
        ) {
          return;
        }
        if (!Array.isArray(history)) return;
        const usedIds = new Set<string>();
        const hydrated = history
          .map((item, idx) => historyEntryToChatEntry(item, usedIds, idx))
          .filter((item): item is ChatEntry => item !== null);
        setEntries(hydrated);
      })
      .catch(() => {
        // Corrupt or missing history degrades cleanly to an empty transcript.
      });

    return () => {
      cancelled = true;
    };
  }, [effectiveProjectRoot, isRealProject, manifest?.id, loadProjectPreferences]);

  const persistAssistantTurn = useCallback(
    (
      runId: string,
      status: "completed" | "error" | "stopped",
      options?: {
        providerId?: AiProviderId;
        model?: string;
        content?: string;
        errorText?: string;
        entryId?: string;
        timestamp?: string;
        projectRoot?: string;
        isRealProject?: boolean;
      }
    ) => {
      if (persistedAssistantRunsRef.current.has(runId)) return;
      persistedAssistantRunsRef.current.add(runId);

      const meta = runMetaRef.current.get(runId);
      // Always persist to the run's originating projectRoot, never to a newly switched project.
      const root = (options?.projectRoot ?? meta?.projectRoot ?? "").trim();
      const shouldPersist =
        options?.isRealProject ?? meta?.isRealProject ?? false;
      if (
        !root ||
        !shouldPersist ||
        typeof appendAgentHistory !== "function"
      ) {
        return;
      }
      const historyEntry: AgentHistoryEntry = {
        id: options?.entryId ?? meta?.assistantEntryId ?? nextId("assistant"),
        runId,
        role: "assistant",
        content: options?.content ?? meta?.content ?? "",
        providerId: options?.providerId ?? meta?.providerId,
        ...((options?.model ?? meta?.model)
          ? { model: options?.model ?? meta?.model }
          : {}),
        status,
        ...(options?.errorText ? { error: options.errorText } : {}),
        timestamp: options?.timestamp || new Date().toISOString(),
      };
      void Promise.resolve(appendAgentHistory(root, historyEntry)).catch(
        () => {}
      );
    },
    []
  );

  const refreshLearnedSkillProposals = useCallback(
    async (originRoot?: string) => {
      const root = (originRoot ?? effectiveProjectRootRef.current).trim();
      if (
        !root ||
        effectiveProjectRootRef.current.trim() !== root ||
        !isRealProjectRef.current ||
        typeof listLearnedSkillProposals !== "function"
      ) {
        return;
      }
      try {
        const list = await listLearnedSkillProposals(root);
        if (
          !mountedRef.current ||
          effectiveProjectRootRef.current.trim() !== root ||
          !Array.isArray(list) ||
          list.length === 0
        ) {
          return;
        }
        setSkillProposals((prev) => {
          const existingById = new Map(
            prev.map((item) => [item.proposal.id, item])
          );
          const next = [...prev];
          for (const proposal of list) {
            if (!proposal || typeof proposal.id !== "string" || !proposal.id) {
              continue;
            }
            if (!existingById.has(proposal.id)) {
              next.push({ proposal });
            }
          }
          return next;
        });
      } catch {
        // Non-blocking: failure to check proposals never interrupts chat.
      }
    },
    []
  );

  const handleResolveSkillProposal = async (
    proposalId: string,
    accept: boolean
  ) => {
    const root = effectiveProjectRootRef.current.trim();
    if (!root || typeof resolveLearnedSkillProposal !== "function") return;
    setSkillProposals((prev) =>
      prev.map((item) =>
        item.proposal.id === proposalId
          ? { ...item, busy: true, error: null }
          : item
      )
    );
    try {
      const savedEntry = await resolveLearnedSkillProposal(
        root,
        proposalId,
        accept
      );
      if (!mountedRef.current || effectiveProjectRootRef.current.trim() !== root) {
        return;
      }
      setSkillProposals((prev) =>
        prev.map((item) =>
          item.proposal.id === proposalId
            ? {
                ...item,
                busy: false,
                error: null,
                resolvedState: accept ? "saved" : "discarded",
                savedEntry: accept ? savedEntry : null,
              }
            : item
        )
      );
    } catch (err) {
      if (!mountedRef.current || effectiveProjectRootRef.current.trim() !== root) {
        return;
      }
      setSkillProposals((prev) =>
        prev.map((item) =>
          item.proposal.id === proposalId
            ? { ...item, busy: false, error: toErrorMessage(err) }
            : item
        )
      );
    }
  };

  const handleChatEvent = useCallback(
    (event: AgentChatEvent) => {
      if (!allowedRunIdsRef.current.has(event.runId)) return;
      // Ignore any late events after a run has reached a terminal state.
      if (finishedRunIdsRef.current.has(event.runId)) return;

      const meta = runMetaRef.current.get(event.runId);
      const isCurrentProject =
        !meta || meta.projectRoot === effectiveProjectRootRef.current.trim();

      const updateAssistant = (updater: (entry: ChatEntry) => ChatEntry) => {
        if (!isCurrentProject) return;
        setEntries((previous) => {
          const index = previous.findIndex(
            (entry) => entry.kind === "assistant" && entry.runId === event.runId
          );
          if (index >= 0) {
            const next = [...previous];
            next[index] = updater(next[index]);
            return next;
          }
          const assistantId = meta?.assistantEntryId ?? nextId("assistant");
          if (meta && !meta.assistantEntryId) {
            meta.assistantEntryId = assistantId;
          }
          const base: ChatEntry = {
            id: assistantId,
            kind: "assistant",
            runId: event.runId,
            providerId: event.providerId ?? meta?.providerId,
            ...(meta?.model ? { model: meta.model } : {}),
            content: "",
            timestamp: event.timestamp || new Date().toISOString(),
            status: "streaming",
            tools: [],
            filePaths: [],
            retryPrompt:
              meta?.prompt ?? runPromptsRef.current.get(event.runId),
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
          if (meta) {
            meta.content += event.text ?? "";
          }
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
        case "completed": {
          const finalContent =
            event.text && (!meta || meta.content.length === 0)
              ? event.text
              : (meta?.content ?? "");
          if (meta) meta.content = finalContent;
          updateAssistant((entry) => ({
            ...entry,
            content:
              event.text && entry.content.length === 0
                ? event.text
                : entry.content,
            status: "completed",
          }));
          finish();
          persistAssistantTurn(event.runId, "completed", {
            providerId: event.providerId ?? meta?.providerId,
            model: meta?.model,
            content: finalContent,
            timestamp: event.timestamp,
            projectRoot: meta?.projectRoot,
            isRealProject: meta?.isRealProject,
          });
          if (isCurrentProject) {
            void refreshLearnedSkillProposals(meta?.projectRoot);
          }
          break;
        }
        case "error": {
          const errorText =
            event.text && event.text.trim().length > 0
              ? event.text.trim()
              : "Agent run failed.";
          updateAssistant((entry) => ({
            ...entry,
            status: "error",
            errorText,
          }));
          finish();
          persistAssistantTurn(event.runId, "error", {
            providerId: event.providerId ?? meta?.providerId,
            model: meta?.model,
            content: meta?.content ?? "",
            errorText,
            timestamp: event.timestamp,
            projectRoot: meta?.projectRoot,
            isRealProject: meta?.isRealProject,
          });
          break;
        }
        case "stopped":
          updateAssistant((entry) => ({ ...entry, status: "stopped" }));
          finish();
          persistAssistantTurn(event.runId, "stopped", {
            providerId: event.providerId ?? meta?.providerId,
            model: meta?.model,
            content: meta?.content ?? "",
            timestamp: event.timestamp,
            projectRoot: meta?.projectRoot,
            isRealProject: meta?.isRealProject,
          });
          break;
      }
    },
    [persistAssistantTurn, refreshLearnedSkillProposals]
  );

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
  const canSend =
    prompt.trim().length > 0 &&
    manifest !== null &&
    !isRunning &&
    !uploadingImages;

  const dispatchPrompt = useCallback(
    async (
      rawText: string,
      opts?: { skipOnboardingCheck?: boolean }
    ) => {
      const text = rawText.trim();
      const latestManifest = useEditorStore.getState().manifest;
      if (
        dispatchingRef.current ||
        activeRunIdRef.current !== null ||
        !text ||
        !latestManifest ||
        isRunning
      ) {
        return;
      }

      dispatchingRef.current = true;
      const originRoot = effectiveProjectRoot.trim();
      const originIsReal = isRealProject;

      try {
        // Intercept first chat send on real projects when onboarding is incomplete.
        if (!opts?.skipOnboardingCheck && originIsReal) {
          const prefs =
            projectPreferencesLoaded &&
            projectPreferencesRoot === effectiveProjectRoot
              ? projectPreferences
              : await loadProjectPreferences(effectiveProjectRoot);
          if (
            !mountedRef.current ||
            effectiveProjectRootRef.current.trim() !== originRoot
          ) {
            return;
          }
          if (prefs && !prefs.onboardingCompleted) {
            pendingOnboardingPromptRef.current = text;
            setWaitingForOnboarding(true);
            requestOnboarding("chat");
            return;
          }
        }

        const runId = nextId("run");
        const targetProvider = selectedProviderId;
        const modelToSend = selectedModelId.trim() || undefined;
        const referenceSnapshot = referenceVideo ?? undefined;
        const imagesSnapshot = [...attachedImages];
        const selectedObjectSnapshot = selectedObject ?? undefined;
        const customPath = customPaths[targetProvider]?.trim() || undefined;
        const userTimestamp = new Date().toISOString();
        const userEntryId = nextId("user");
        const assistantEntryId = nextId("assistant");

        const request: AgentPromptRequest = {
          runId,
          providerId: targetProvider,
          projectRoot: originRoot,
          prompt: text,
          manifest: latestManifest,
          playheadTime: currentTime,
          selectedClipIds: [...selectedClipIds],
          includePlayheadContext,
          includeSelectedClipContext,
          includeTemplatesContext,
          ...(referenceSnapshot ? { referenceVideo: referenceSnapshot } : {}),
          ...(imagesSnapshot.length > 0 ? { images: imagesSnapshot } : {}),
          ...(selectedObjectSnapshot
            ? { selectedObject: selectedObjectSnapshot }
            : {}),
          ...(customPath ? { customBinaryPath: customPath } : {}),
          ...(modelToSend ? { model: modelToSend } : {}),
        };

        setComposerError(null);
        setPrompt("");
        setAttachedImages([]);
        runPromptsRef.current.set(runId, text);
        runMetaRef.current.set(runId, {
          prompt: text,
          providerId: targetProvider,
          model: modelToSend,
          content: "",
          assistantEntryId,
          projectRoot: originRoot,
          isRealProject: originIsReal,
        });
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
            id: userEntryId,
            kind: "user",
            runId,
            providerId: targetProvider,
            ...(modelToSend ? { model: modelToSend } : {}),
            content: text,
            timestamp: userTimestamp,
            referenceVideo: referenceSnapshot,
            ...(imagesSnapshot.length > 0 ? { images: imagesSnapshot } : {}),
            ...(selectedObjectSnapshot
              ? { selectedObject: selectedObjectSnapshot }
              : {}),
          },
        ]);

        // Persist user turn BEFORE dispatching so Rust's CONVERSATION.md sees it.
        if (originIsReal && typeof appendAgentHistory === "function") {
          const userHistoryEntry: AgentHistoryEntry = {
            id: userEntryId,
            runId,
            role: "user",
            content: text,
            providerId: targetProvider,
            ...(modelToSend ? { model: modelToSend } : {}),
            ...(imagesSnapshot.length > 0 ? { images: imagesSnapshot } : {}),
            ...(selectedObjectSnapshot
              ? { selectedObject: selectedObjectSnapshot }
              : {}),
            ...(referenceSnapshot
              ? { referenceVideoName: referenceSnapshot.fileName }
              : {}),
            timestamp: userTimestamp,
          };
          try {
            await appendAgentHistory(originRoot, userHistoryEntry);
          } catch {
            // History write failure should not block dispatching the prompt.
          }
          if (
            !mountedRef.current ||
            effectiveProjectRootRef.current.trim() !== originRoot
          ) {
            return;
          }
        }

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
            const existingMeta = runMetaRef.current.get(runId);
            if (existingMeta) {
              runMetaRef.current.set(responseRunId, existingMeta);
            }
            useAgentActivityStore.getState().remapRunId(runId, responseRunId);
          }

          const stillOnOriginProject =
            effectiveProjectRootRef.current.trim() === originRoot;
          if (!stillOnOriginProject) {
            return;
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
          const errorText = `Could not start agent: ${message}`;
          const errTimestamp = new Date().toISOString();
          useAgentActivityStore
            .getState()
            .failRun(runId, targetProvider, message);
          finishedRunIdsRef.current.add(runId);
          persistAssistantTurn(runId, "error", {
            entryId: assistantEntryId,
            providerId: targetProvider,
            model: modelToSend,
            content: "",
            errorText,
            timestamp: errTimestamp,
            projectRoot: originRoot,
            isRealProject: originIsReal,
          });
          if (effectiveProjectRootRef.current.trim() !== originRoot) {
            return;
          }
          setComposerError(errorText);
          setEntries((previous) => [
            ...previous,
            {
              id: assistantEntryId,
              kind: "assistant",
              runId,
              providerId: targetProvider,
              ...(modelToSend ? { model: modelToSend } : {}),
              content: "",
              timestamp: errTimestamp,
              status: "error",
              errorText,
              retryPrompt: text,
              tools: [],
              filePaths: [],
            },
          ]);
          if (activeRunIdRef.current === runId) {
            activeRunIdRef.current = null;
            setActiveRunId(null);
          }
          setSending(false);
          setPrompt((current) => (current.trim().length > 0 ? current : text));
        }
      } finally {
        dispatchingRef.current = false;
      }
    },
    [
      attachedImages,
      currentTime,
      customPaths,
      effectiveProjectRoot,
      includePlayheadContext,
      includeSelectedClipContext,
      includeTemplatesContext,
      isRealProject,
      isRunning,
      loadProjectPreferences,
      persistAssistantTurn,
      projectPreferences,
      projectPreferencesLoaded,
      projectPreferencesRoot,
      referenceVideo,
      requestOnboarding,
      selectedClipIds,
      selectedModelId,
      selectedObject,
      selectedProviderId,
    ]
  );

  // Resume queued prompt automatically after onboarding preferences are saved.
  useEffect(() => {
    if (!waitingForOnboarding) return;
    if (projectPreferences?.onboardingCompleted) {
      const queued = pendingOnboardingPromptRef.current;
      pendingOnboardingPromptRef.current = null;
      setWaitingForOnboarding(false);
      if (queued) {
        void dispatchPrompt(queued, { skipOnboardingCheck: true });
      }
    } else if (!onboardingModalOpen) {
      // User dismissed onboarding without saving; keep draft prompt in composer.
      pendingOnboardingPromptRef.current = null;
      setWaitingForOnboarding(false);
    }
  }, [
    waitingForOnboarding,
    projectPreferences?.onboardingCompleted,
    onboardingModalOpen,
    dispatchPrompt,
  ]);

  const handleStop = async () => {
    const runId = activeRunIdRef.current ?? activeRunId;
    if (!runId || stopping) return;
    const originRoot = effectiveProjectRootRef.current.trim();
    setStopping(true);
    stoppedRunIdsRef.current.add(runId);
    try {
      await agentStop(runId);
    } catch (error) {
      if (mountedRef.current && effectiveProjectRootRef.current.trim() === originRoot) {
        setComposerError(`Failed to stop agent: ${toErrorMessage(error)}`);
      }
    } finally {
      finishedRunIdsRef.current.add(runId);
      useAgentActivityStore.getState().markStopped(runId);
      const meta = runMetaRef.current.get(runId);
      const stopTimestamp = new Date().toISOString();
      const stillOnOrigin =
        effectiveProjectRootRef.current.trim() ===
        (meta?.projectRoot ?? originRoot);
      if (mountedRef.current && stillOnOrigin) {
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
              id: meta?.assistantEntryId ?? nextId("assistant"),
              kind: "assistant",
              runId,
              providerId: meta?.providerId ?? activeRunProviderRef.current,
              ...(meta?.model ? { model: meta.model } : {}),
              content: meta?.content ?? "",
              timestamp: stopTimestamp,
              status: "stopped",
              tools: [],
              filePaths: [],
            },
          ];
        });
      }
      persistAssistantTurn(runId, "stopped", {
        providerId: meta?.providerId ?? activeRunProviderRef.current,
        model: meta?.model,
        content: meta?.content ?? "",
        timestamp: stopTimestamp,
        projectRoot: meta?.projectRoot ?? originRoot,
        isRealProject: meta?.isRealProject ?? isRealProjectRef.current,
      });
      if (activeRunIdRef.current === runId) {
        activeRunIdRef.current = null;
        setActiveRunId(null);
      }
      if (mountedRef.current && stillOnOrigin) {
        setSending(false);
        setStopping(false);
      }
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
      {isDraggingMedia ? (
        <div
          className="pointer-events-none absolute inset-2 z-30 flex items-center justify-center rounded-[var(--radius-md)] border-2 border-dashed p-4 text-center"
          style={{
            borderColor: "var(--accent-crimson-hover)",
            backgroundColor:
              "color-mix(in srgb, var(--accent-crimson-dark) 26%, var(--bg-crust))",
            color: "var(--text-primary)",
          }}
        >
          <span className="text-xs font-semibold">
            Drop images to attach or video for reference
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
        imagePreviewUrls={imagePreviewUrls}
        skillProposals={skillProposals}
        onStarterPrompt={(starter) => {
          setPrompt(starter);
          setFocusNonce((n) => n + 1);
        }}
        onOpenFile={handleOpenFile}
        onJumpToTime={(secs) => setCurrentTime(secs)}
        onAnswerQuestion={(answer) => void dispatchPrompt(answer)}
        onRetry={(retryText) => void dispatchPrompt(retryText)}
        onSaveSkillProposal={(id) => void handleResolveSkillProposal(id, true)}
        onDiscardSkillProposal={(id) =>
          void handleResolveSkillProposal(id, false)
        }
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
        attachedImages={attachedImages}
        imagePreviewUrls={imagePreviewUrls}
        uploadingImages={uploadingImages}
        selectedObject={selectedObject}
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
        onAddImages={(files) => void handleAddImageFiles(files)}
        onPasteClipboardFallback={handlePasteClipboardFallback}
        onRemoveImage={handleRemoveImage}
        onClearSelectedObject={clearSelectedObject}
        onSend={() => void dispatchPrompt(prompt)}
        onStop={() => void handleStop()}
      />

      {renderOnboardingModal ? (
        <OnboardingPreferencesModal
          open={onboardingModalOpen}
          initialVideoFormat={projectPreferences?.videoFormat}
          initialVoiceoverMode={projectPreferences?.voiceoverMode}
          triggerSource={onboardingTriggerSource}
          onSave={async (prefs) => {
            await saveProjectPreferences(prefs);
          }}
          onDismiss={closeOnboardingModal}
        />
      ) : null}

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
