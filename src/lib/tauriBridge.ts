import {
  convertFileSrc as tauriConvertFileSrc,
  invoke as tauriInvoke,
} from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { open as dialogOpen, save as dialogSave } from "@tauri-apps/plugin-dialog";
import {
  mkdir as fsMkdir,
  remove as fsRemove,
  writeFile as fsWriteFile,
} from "@tauri-apps/plugin-fs";
import type {
  AgentChatEvent,
  AgentHistoryEntry,
  AgentPromptRequest,
  AiModelInfo,
  AiProviderId,
  AiProviderInfo,
  ChatImageAttachment,
  ClipboardImagePayload,
  LearnedSkillEntry,
  LearnedSkillProposal,
  PtyExitEvent,
  PtyOutputEvent,
} from "../types/agent";
import {
  CHAT_IMAGE_EXTENSIONS,
  CHAT_IMAGE_MAX_BYTES,
} from "../types/agent";
import { AI_MODEL_OPTIONS } from "./aiModels";
import {
  IPC_COMMANDS,
  IPC_EVENTS,
  type IpcEventName,
  type IpcEventPayloads,
} from "../types/ipc";
import type {
  ExportProgress,
  ExportRequest,
  MediaMetadata,
  MotionFileEntry,
  ProjectManifest,
  ProjectPreferences,
  ReferenceVideoInfo,
  TrackKind,
} from "../types/project";
import type {
  TtsApiKeyStatus,
  TtsQuotaStatus,
  TtsSynthesizeRequest,
  TtsSynthesizeResponse,
} from "../types/tts";

export type { UnlistenFn };

export interface DialogFilter {
  name: string;
  extensions: string[];
}

export interface OpenDialogOptions {
  title?: string;
  defaultPath?: string;
  directory?: boolean;
  multiple?: boolean;
  filters?: DialogFilter[];
}

export interface SaveDialogOptions {
  title?: string;
  defaultPath?: string;
  filters?: DialogFilter[];
}

declare global {
  interface Window {
    __TAURI_INTERNALS__?: unknown;
  }
}

export function isTauriRuntime(): boolean {
  if (typeof window === "undefined") return false;
  const internals = window.__TAURI_INTERNALS__ as
    | { invoke?: unknown }
    | undefined;
  return typeof internals?.invoke === "function";
}

export function convertFileSrc(filePath: string): string {
  if (!filePath) return "";
  if (
    filePath.startsWith("http://") ||
    filePath.startsWith("https://") ||
    filePath.startsWith("blob:") ||
    filePath.startsWith("data:") ||
    filePath.startsWith("asset:")
  ) {
    return filePath;
  }
  const internals =
    typeof window !== "undefined"
      ? (window.__TAURI_INTERNALS__ as { convertFileSrc?: unknown } | undefined)
      : undefined;
  if (typeof internals?.convertFileSrc === "function") {
    return tauriConvertFileSrc(filePath);
  }
  return filePath;
}

function createDefaultManifest(rootDir: string, name: string): ProjectManifest {
  const now = new Date().toISOString();
  return {
    version: "1.0.0",
    id: `proj_${Date.now()}`,
    name,
    rootDir,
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
      {
        id: "track-bcut",
        kind: "b_cut",
        name: "B-Cut",
        muted: false,
        hidden: false,
        locked: false,
        order: 1,
      },
      {
        id: "track-acut",
        kind: "a_cut",
        name: "A-Cut",
        muted: false,
        hidden: false,
        locked: false,
        order: 2,
      },
      {
        id: "track-voice",
        kind: "voice",
        name: "Voice",
        muted: false,
        hidden: false,
        locked: false,
        order: 3,
      },
    ],
    clips: [],
    templates: [],
    createdAt: now,
    updatedAt: now,
  };
}

function defaultMockProviders(): AiProviderInfo[] {
  return [
    {
      id: "claude",
      displayName: "Claude Code",
      binaryName: "claude",
      available: false,
      installHint: "Install Claude Code CLI and ensure `claude` is on PATH.",
    },
    {
      id: "codex",
      displayName: "Codex",
      binaryName: "codex",
      available: false,
      installHint: "Install OpenAI Codex CLI (`npm i -g @openai/codex`).",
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

async function subscribeEvent<E extends IpcEventName>(
  eventName: E,
  handler: (payload: IpcEventPayloads[E]) => void
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) {
    return () => {};
  }
  return listen<IpcEventPayloads[E]>(eventName, (event) => {
    handler(event.payload);
  });
}

// --- Dialog & File Helpers ---

export async function openFileDialog(
  options?: OpenDialogOptions
): Promise<string | string[] | null> {
  if (!isTauriRuntime()) {
    return null;
  }
  return dialogOpen(options);
}

export async function saveFileDialog(
  options?: SaveDialogOptions
): Promise<string | null> {
  if (!isTauriRuntime()) {
    return null;
  }
  return dialogSave(options);
}

// --- Project & Watcher IPC Commands ---

export async function createProject(
  rootDir: string,
  name: string
): Promise<ProjectManifest> {
  if (!isTauriRuntime()) {
    return createDefaultManifest(rootDir, name);
  }
  return tauriInvoke<ProjectManifest>(IPC_COMMANDS.CREATE_PROJECT, {
    rootDir,
    name,
  });
}

export async function openProject(rootDir: string): Promise<ProjectManifest> {
  if (!isTauriRuntime()) {
    return createDefaultManifest(rootDir, "Browser Preview Project");
  }
  return tauriInvoke<ProjectManifest>(IPC_COMMANDS.OPEN_PROJECT, { rootDir });
}

export async function saveProject(manifest: ProjectManifest): Promise<string> {
  if (!isTauriRuntime()) {
    return "browser-preview-noop";
  }
  return tauriInvoke<string>(IPC_COMMANDS.SAVE_PROJECT, { manifest });
}

export async function readMotionFiles(
  rootDir: string
): Promise<MotionFileEntry[]> {
  if (!isTauriRuntime()) {
    return [];
  }
  return tauriInvoke<MotionFileEntry[]>(IPC_COMMANDS.READ_MOTION_FILES, {
    rootDir,
  });
}

export async function writeMotionFile(
  rootDir: string,
  relativePath: string,
  content: string
): Promise<void> {
  if (!isTauriRuntime()) {
    return;
  }
  return tauriInvoke<void>(IPC_COMMANDS.WRITE_MOTION_FILE, {
    rootDir,
    relativePath,
    content,
  });
}

// --- Media & Export IPC Commands ---

export async function importMedia(
  projectRoot: string,
  sourcePath: string,
  targetKind: TrackKind
): Promise<MediaMetadata> {
  if (!isTauriRuntime()) {
    const fileName = sourcePath.split(/[\\/]/).pop() || "media.mp4";
    return {
      assetPath: sourcePath,
      relativePath: `assets/${targetKind}/${fileName}`,
      fileName,
      kind: targetKind,
      duration: 5.0,
      width: targetKind === "voice" ? undefined : 1920,
      height: targetKind === "voice" ? undefined : 1080,
      fps: targetKind === "voice" ? undefined : 30,
      hasAudio: true,
      hasVideo: targetKind !== "voice",
      waveformPeaks:
        targetKind === "voice"
          ? Array.from({ length: 200 }, (_, i) =>
              Number((0.25 + 0.55 * Math.abs(Math.sin(i * 0.25))).toFixed(3))
            )
          : undefined,
    };
  }
  return tauriInvoke<MediaMetadata>(IPC_COMMANDS.IMPORT_MEDIA, {
    projectRoot,
    sourcePath,
    targetKind,
  });
}

export async function extractReferenceVideo(
  projectRoot: string,
  videoPath: string
): Promise<ReferenceVideoInfo> {
  if (!isTauriRuntime()) {
    const fileName = videoPath.split(/[\\/]/).pop() || "reference.mp4";
    return {
      id: `ref_${Date.now()}`,
      sourcePath: videoPath,
      fileName,
      duration: 8.0,
      width: 1920,
      height: 1080,
      fps: 30,
      framePaths: [],
    };
  }
  return tauriInvoke<ReferenceVideoInfo>(IPC_COMMANDS.EXTRACT_REFERENCE_VIDEO, {
    projectRoot,
    videoPath,
  });
}

export async function exportVideo(request: ExportRequest): Promise<string> {
  if (!isTauriRuntime()) {
    return request.outputPath;
  }
  return tauriInvoke<string>(IPC_COMMANDS.EXPORT_VIDEO, { request });
}

function sanitizeOverlayRunId(runId?: string): string {
  const cleaned = (runId ?? "")
    .trim()
    .replace(/[^a-zA-Z0-9_-]+/g, "_")
    .replace(/^_+|_+$/g, "");
  if (cleaned.length > 0) {
    return cleaned.slice(0, 64);
  }
  return `run_${Date.now()}_${Math.random().toString(36).slice(2, 8)}`;
}

function decodeBase64Bytes(input: string): Uint8Array {
  const trimmed = input.trim();
  const commaIdx = trimmed.indexOf(",");
  const raw =
    trimmed.startsWith("data:") && commaIdx >= 0
      ? trimmed.slice(commaIdx + 1)
      : trimmed;
  const cleaned = raw.replace(/\s+/g, "");
  const binary = atob(cleaned);
  const bytes = new Uint8Array(binary.length);
  for (let i = 0; i < binary.length; i += 1) {
    bytes[i] = binary.charCodeAt(i);
  }
  return bytes;
}

/**
 * Create a unique project-scoped overlay directory under
 * `<projectRoot>/.ai-editor/export_overlays/<runId>`.
 */
export async function createExportOverlayDir(
  projectRoot: string,
  runId?: string
): Promise<string> {
  const trimmedRoot = projectRoot.trim().replace(/[\\/]+$/, "");
  if (!trimmedRoot) {
    throw new Error("Project root is required to create an overlay directory.");
  }
  const safeRunId = sanitizeOverlayRunId(runId);
  const overlayDir = `${trimmedRoot}/.ai-editor/export_overlays/${safeRunId}`;
  if (isTauriRuntime()) {
    await fsMkdir(overlayDir, { recursive: true });
  }
  return overlayDir;
}

/**
 * Write a rendered PNG motion overlay frame to disk (accepts raw PNG bytes
 * from `canvas.toBlob` or a base64 / data-URL string).
 */
export async function writeOverlayFrameFile(
  filePath: string,
  data: Uint8Array | string
): Promise<void> {
  const trimmed = filePath.trim();
  if (!trimmed) {
    throw new Error("Overlay frame file path cannot be empty.");
  }
  const normalized = trimmed.replace(/\\/g, "/");
  if (normalized.split("/").includes("..")) {
    throw new Error("Overlay frame path must not contain parent traversal.");
  }
  if (!isTauriRuntime()) {
    return;
  }
  const bytes = typeof data === "string" ? decodeBase64Bytes(data) : data;
  await fsWriteFile(trimmed, bytes);
}

/**
 * Safely remove a temporary export overlay directory created under
 * `.ai-editor/export_overlays/<runId>`. No-ops if missing or outside the
 * export overlays directory.
 */
export async function cleanupExportOverlayDir(
  overlayDir: string
): Promise<void> {
  const trimmed = overlayDir.trim().replace(/[\\/]+$/, "");
  if (!trimmed) return;
  const normalized = trimmed.replace(/\\/g, "/");
  const segments = normalized.split("/");
  if (segments.includes("..")) return;
  const marker = "/.ai-editor/export_overlays/";
  const markerIdx = normalized.lastIndexOf(marker);
  if (markerIdx < 0) return;
  const leaf = normalized.slice(markerIdx + marker.length);
  if (!leaf || leaf.includes("/")) return;
  if (!isTauriRuntime()) {
    return;
  }
  try {
    await fsRemove(trimmed, { recursive: true });
  } catch {
    // Ignore cleanup errors (e.g. directory already removed).
  }
}

// --- AI Desktop Agent & PTY IPC Commands ---

export async function detectAiProviders(
  customPaths?: Partial<Record<AiProviderId, string>> | Record<string, string>
): Promise<AiProviderInfo[]> {
  if (!isTauriRuntime()) {
    return defaultMockProviders();
  }
  const normalizedPaths = customPaths
    ? Object.fromEntries(
        Object.entries(customPaths).filter(
          (entry): entry is [string, string] =>
            typeof entry[1] === "string" && entry[1].trim().length > 0
        )
      )
    : null;
  return tauriInvoke<AiProviderInfo[]>(IPC_COMMANDS.DETECT_AI_PROVIDERS, {
    customPaths:
      normalizedPaths && Object.keys(normalizedPaths).length > 0
        ? normalizedPaths
        : null,
  });
}

export async function listAiModels(
  providerId: AiProviderId,
  customBinaryPath?: string,
  forceRefresh?: boolean
): Promise<AiModelInfo[]> {
  if (!isTauriRuntime()) {
    return AI_MODEL_OPTIONS[providerId]
      .filter((option) => option.id.trim().length > 0)
      .map((option, index) => ({
        id: option.id,
        label: option.label,
        ...(option.hint ? { hint: option.hint } : {}),
        recommended: index === 0,
      }));
  }
  const trimmedPath = customBinaryPath?.trim();
  return tauriInvoke<AiModelInfo[]>(IPC_COMMANDS.LIST_AI_MODELS, {
    providerId,
    customBinaryPath: trimmedPath ? trimmedPath : null,
    forceRefresh: forceRefresh === true ? true : null,
  });
}

export interface ProviderLoginRequest {
  sessionId: string;
  providerId: AiProviderId;
  customBinaryPath?: string;
  target?: string;
}

/** Starts the provider's guided account sign-in inside a hidden PTY. */
export async function startProviderLogin(
  request: ProviderLoginRequest
): Promise<void> {
  if (!isTauriRuntime()) {
    return;
  }
  const customBinaryPath = request.customBinaryPath?.trim();
  const target = request.target?.trim();
  return tauriInvoke<void>(IPC_COMMANDS.AGENT_PROVIDER_LOGIN, {
    sessionId: request.sessionId,
    providerId: request.providerId,
    customBinaryPath: customBinaryPath ? customBinaryPath : null,
    target: target ? target : null,
  });
}

export async function ptySpawn(
  sessionId: string,
  cwd: string,
  providerId: AiProviderId | null | undefined,
  cols: number,
  rows: number
): Promise<void> {
  if (!isTauriRuntime()) {
    return;
  }
  return tauriInvoke<void>(IPC_COMMANDS.PTY_SPAWN, {
    sessionId,
    cwd,
    providerId: providerId ?? null,
    cols,
    rows,
  });
}

export async function ptyWrite(sessionId: string, data: string): Promise<void> {
  if (!isTauriRuntime()) {
    return;
  }
  return tauriInvoke<void>(IPC_COMMANDS.PTY_WRITE, { sessionId, data });
}

export async function ptyResize(
  sessionId: string,
  cols: number,
  rows: number
): Promise<void> {
  if (!isTauriRuntime()) {
    return;
  }
  return tauriInvoke<void>(IPC_COMMANDS.PTY_RESIZE, { sessionId, cols, rows });
}

export async function ptyKill(sessionId: string): Promise<void> {
  if (!isTauriRuntime()) {
    return;
  }
  return tauriInvoke<void>(IPC_COMMANDS.PTY_KILL, { sessionId });
}

export async function agentSendPrompt(
  request: AgentPromptRequest
): Promise<string> {
  if (!isTauriRuntime()) {
    return request.runId ?? `mock_run_${Date.now()}`;
  }
  return tauriInvoke<string>(IPC_COMMANDS.AGENT_SEND_PROMPT, { request });
}

export async function agentStop(runId: string): Promise<void> {
  if (!isTauriRuntime()) {
    return;
  }
  return tauriInvoke<void>(IPC_COMMANDS.AGENT_STOP, { runId });
}

// --- Shared AI History, Attachments, Preferences & Learned Skills ---

export async function readAgentHistory(
  rootDir: string
): Promise<AgentHistoryEntry[]> {
  if (!isTauriRuntime()) {
    return [];
  }
  return tauriInvoke<AgentHistoryEntry[]>(IPC_COMMANDS.READ_AGENT_HISTORY, {
    rootDir,
  });
}

export async function appendAgentHistory(
  rootDir: string,
  entry: AgentHistoryEntry
): Promise<AgentHistoryEntry> {
  if (!isTauriRuntime()) {
    return {
      ...entry,
      id: entry.id || `msg_${Date.now()}`,
      timestamp: entry.timestamp || new Date().toISOString(),
    };
  }
  return tauriInvoke<AgentHistoryEntry>(IPC_COMMANDS.APPEND_AGENT_HISTORY, {
    rootDir,
    entry,
  });
}

function guessImageMime(ext: string): string {
  switch (ext) {
    case "png":
      return "image/png";
    case "jpg":
    case "jpeg":
      return "image/jpeg";
    case "webp":
      return "image/webp";
    case "gif":
      return "image/gif";
    default:
      return "application/octet-stream";
  }
}

export async function saveChatAttachment(
  rootDir: string,
  fileName: string,
  dataBase64: string
): Promise<ChatImageAttachment> {
  if (!isTauriRuntime()) {
    const safeName = fileName.split(/[\\/]/).pop()?.trim() || "image.png";
    const ext = safeName.split(".").pop()?.toLowerCase() ?? "";
    if (
      !(CHAT_IMAGE_EXTENSIONS as readonly string[]).includes(ext)
    ) {
      throw new Error(
        `Unsupported image format ".${ext}". Allowed: png, jpg, jpeg, webp, gif.`
      );
    }
    const bytes = decodeBase64Bytes(dataBase64);
    if (bytes.byteLength === 0) {
      throw new Error("Image attachment is empty.");
    }
    if (bytes.byteLength > CHAT_IMAGE_MAX_BYTES) {
      throw new Error("Image attachment exceeds the 10 MB limit.");
    }
    const id = `att_${Date.now()}_${Math.random().toString(36).slice(2, 8)}`;
    const relativePath = `.ai-editor/attachments/${id}.${ext}`;
    const trimmedRoot = rootDir.trim().replace(/[\\/]+$/, "");
    return {
      id,
      fileName: safeName,
      relativePath,
      absolutePath: trimmedRoot ? `${trimmedRoot}/${relativePath}` : relativePath,
      mimeType: guessImageMime(ext),
      sizeBytes: bytes.byteLength,
      createdAt: new Date().toISOString(),
    };
  }
  return tauriInvoke<ChatImageAttachment>(IPC_COMMANDS.SAVE_CHAT_ATTACHMENT, {
    rootDir,
    fileName,
    dataBase64,
  });
}

export async function readClipboardImages(): Promise<ClipboardImagePayload[]> {
  if (!isTauriRuntime()) {
    return [];
  }
  return tauriInvoke<ClipboardImagePayload[]>(
    IPC_COMMANDS.READ_CLIPBOARD_IMAGES
  );
}

export async function readProjectPreferences(
  rootDir: string
): Promise<ProjectPreferences> {
  if (!isTauriRuntime()) {
    return {
      videoFormat: null,
      voiceoverMode: null,
      onboardingCompleted: false,
    };
  }
  return tauriInvoke<ProjectPreferences>(
    IPC_COMMANDS.READ_PROJECT_PREFERENCES,
    { rootDir }
  );
}

export async function writeProjectPreferences(
  rootDir: string,
  preferences: ProjectPreferences
): Promise<ProjectPreferences> {
  if (!isTauriRuntime()) {
    return {
      ...preferences,
      updatedAt: preferences.updatedAt ?? new Date().toISOString(),
    };
  }
  return tauriInvoke<ProjectPreferences>(
    IPC_COMMANDS.WRITE_PROJECT_PREFERENCES,
    { rootDir, preferences }
  );
}

export async function listLearnedSkillProposals(
  rootDir: string
): Promise<LearnedSkillProposal[]> {
  if (!isTauriRuntime()) {
    return [];
  }
  return tauriInvoke<LearnedSkillProposal[]>(
    IPC_COMMANDS.LIST_LEARNED_SKILL_PROPOSALS,
    { rootDir }
  );
}

export async function resolveLearnedSkillProposal(
  rootDir: string,
  proposalId: string,
  accept: boolean
): Promise<LearnedSkillEntry | null> {
  if (!isTauriRuntime()) {
    return null;
  }
  return tauriInvoke<LearnedSkillEntry | null>(
    IPC_COMMANDS.RESOLVE_LEARNED_SKILL_PROPOSAL,
    { rootDir, proposalId, accept }
  );
}

// --- Gemini 3.8 TTS IPC Commands ---

export async function ttsSynthesize(
  request: TtsSynthesizeRequest
): Promise<TtsSynthesizeResponse> {
  if (!isTauriRuntime()) {
    return {
      audioPath: "",
      relativePath: "assets/voice/mock_tts.wav",
      durationSec: 2.0,
      waveformPeaks: Array.from({ length: 200 }, (_, i) =>
        Number((0.2 + 0.6 * Math.abs(Math.sin(i * 0.2))).toFixed(3))
      ),
      cached: false,
      chunksCount: 1,
      model: request.model,
      voice: request.voice,
    };
  }
  return tauriInvoke<TtsSynthesizeResponse>(IPC_COMMANDS.TTS_SYNTHESIZE, {
    request,
  });
}

export async function ttsGetQuota(
  projectRoot?: string
): Promise<TtsQuotaStatus> {
  if (!isTauriRuntime()) {
    return {
      date: new Date().toISOString().slice(0, 10),
      requestsToday: 0,
      cacheHitsToday: 0,
      estimatedLimit: 100,
    };
  }
  return tauriInvoke<TtsQuotaStatus>(IPC_COMMANDS.TTS_GET_QUOTA, {
    projectRoot: projectRoot ?? null,
  });
}

export async function ttsSaveApiKey(apiKey: string): Promise<TtsApiKeyStatus> {
  if (!isTauriRuntime()) {
    const trimmed = apiKey.trim();
    return {
      configured: trimmed.length > 0,
      source: trimmed.length > 0 ? "secrets_file" : "none",
      maskedKey:
        trimmed.length > 6
          ? `${trimmed.slice(0, 4)}...${trimmed.slice(-4)}`
          : undefined,
    };
  }
  return tauriInvoke<TtsApiKeyStatus>(IPC_COMMANDS.TTS_SAVE_API_KEY, {
    apiKey,
  });
}

export async function ttsGetApiKeyStatus(): Promise<TtsApiKeyStatus> {
  if (!isTauriRuntime()) {
    return {
      configured: false,
      source: "none",
    };
  }
  return tauriInvoke<TtsApiKeyStatus>(IPC_COMMANDS.TTS_GET_API_KEY_STATUS);
}

// --- Event Subscription Helpers ---

export function onProjectExternalUpdate(
  handler: (payload: ProjectManifest) => void
): Promise<UnlistenFn> {
  return subscribeEvent(IPC_EVENTS.PROJECT_EXTERNAL_UPDATE, handler);
}

export function onMotionFileChanged(
  handler: (payload: MotionFileEntry) => void
): Promise<UnlistenFn> {
  return subscribeEvent(IPC_EVENTS.MOTION_FILE_CHANGED, handler);
}

export function onExportProgress(
  handler: (payload: ExportProgress) => void
): Promise<UnlistenFn> {
  return subscribeEvent(IPC_EVENTS.EXPORT_PROGRESS, handler);
}

export function onPtyOutput(
  handler: (payload: PtyOutputEvent) => void
): Promise<UnlistenFn> {
  return subscribeEvent(IPC_EVENTS.AGENT_PTY_OUTPUT, handler);
}

export function onPtyExit(
  handler: (payload: PtyExitEvent) => void
): Promise<UnlistenFn> {
  return subscribeEvent(IPC_EVENTS.AGENT_PTY_EXIT, handler);
}

export function onAgentChatEvent(
  handler: (payload: AgentChatEvent) => void
): Promise<UnlistenFn> {
  return subscribeEvent(IPC_EVENTS.AGENT_CHAT_EVENT, handler);
}

export const tauriBridge = {
  isTauriRuntime,
  convertFileSrc,
  openFileDialog,
  saveFileDialog,
  createProject,
  openProject,
  saveProject,
  readMotionFiles,
  writeMotionFile,
  importMedia,
  extractReferenceVideo,
  exportVideo,
  createExportOverlayDir,
  writeOverlayFrameFile,
  cleanupExportOverlayDir,
  detectAiProviders,
  listAiModels,
  startProviderLogin,
  ptySpawn,
  ptyWrite,
  ptyResize,
  ptyKill,
  agentSendPrompt,
  agentStop,
  readAgentHistory,
  appendAgentHistory,
  saveChatAttachment,
  readClipboardImages,
  readProjectPreferences,
  writeProjectPreferences,
  listLearnedSkillProposals,
  resolveLearnedSkillProposal,
  ttsSynthesize,
  ttsGetQuota,
  ttsSaveApiKey,
  ttsGetApiKeyStatus,
  onProjectExternalUpdate,
  onMotionFileChanged,
  onExportProgress,
  onPtyOutput,
  onPtyExit,
  onAgentChatEvent,
} as const;
