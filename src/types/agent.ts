import type {
  ProjectManifest,
  ReferenceVideoInfo,
  SelectedObjectRef,
  TemplateMeta,
} from "./project";

export type { SelectedObjectRef };

export const CHAT_IMAGE_MAX_COUNT = 4;
export const CHAT_IMAGE_MAX_BYTES = 10 * 1024 * 1024;
export const CHAT_IMAGE_EXTENSIONS = [
  "png",
  "jpg",
  "jpeg",
  "webp",
  "gif",
] as const;

export interface ChatImageAttachment {
  id: string;
  fileName: string;
  relativePath: string;
  absolutePath: string;
  mimeType: string;
  sizeBytes: number;
  createdAt: string;
}

export interface ClipboardImagePayload {
  fileName: string;
  mimeType: string;
  dataBase64: string;
}

export type AgentHistoryRole = "user" | "assistant" | "system";
export type AgentHistoryStatus = "completed" | "error" | "stopped";

export interface AgentHistoryEntry {
  id: string;
  runId?: string;
  role: AgentHistoryRole;
  content: string;
  providerId?: AiProviderId;
  model?: string;
  status?: AgentHistoryStatus;
  error?: string;
  images?: ChatImageAttachment[];
  selectedObject?: SelectedObjectRef;
  referenceVideoName?: string;
  timestamp: string;
}

export const LEARNED_SKILL_KINDS = ["workflow", "template", "both"] as const;
export type LearnedSkillKind = (typeof LEARNED_SKILL_KINDS)[number];

export interface LearnedSkillProposal {
  id: string;
  runId?: string;
  slug?: string;
  title: string;
  summary: string;
  kind: LearnedSkillKind;
  category?: string;
  tags?: string[];
  aspectRatios?: string[];
  defaultDuration?: number;
  workflowMarkdown?: string;
  templateMeta?: TemplateMeta;
  motionModuleSource?: string;
  createdAt?: string;
  proposalPath?: string;
}

export interface LearnedSkillEntry {
  id: string;
  slug: string;
  title: string;
  summary: string;
  kind: LearnedSkillKind;
  category?: string;
  tags?: string[];
  aspectRatios?: string[];
  defaultDuration?: number;
  skillPath: string;
  templateMetaPath?: string;
  motionModulePath?: string;
  createdAt: string;
}

export type AiProviderId = "claude" | "codex" | "agy" | "opencode";

export const AI_PROVIDER_IDS: readonly AiProviderId[] = [
  "claude",
  "codex",
  "agy",
  "opencode",
] as const;

export interface AiProviderInfo {
  id: AiProviderId;
  displayName: string;
  binaryName: string;
  resolvedPath?: string;
  available: boolean;
  version?: string;
  installHint?: string;
  authenticated?: boolean;
  authHint?: string;
}

export interface AiModelInfo {
  id: string;
  label: string;
  hint?: string;
  recommended?: boolean;
}

export interface AgentQuestionOption {
  label: string;
  description?: string;
  recommended?: boolean;
}

export interface AgentQuestion {
  id: string;
  header?: string;
  question: string;
  multiSelect?: boolean;
  options: AgentQuestionOption[];
}

export interface AgentPromptRequest {
  runId?: string;
  providerId: AiProviderId;
  projectRoot: string;
  prompt: string;
  manifest: ProjectManifest;
  playheadTime: number;
  selectedClipIds: string[];
  includePlayheadContext: boolean;
  includeSelectedClipContext: boolean;
  includeTemplatesContext: boolean;
  referenceVideo?: ReferenceVideoInfo;
  customBinaryPath?: string;
  /** Provider-specific model id; omitted or empty uses the CLI default. */
  model?: string;
  ptySessionId?: string;
  images?: ChatImageAttachment[];
  selectedObject?: SelectedObjectRef;
}

export type AgentChatEventKind =
  | "started"
  | "delta"
  | "tool_use"
  | "file_changed"
  | "question"
  | "completed"
  | "error"
  | "stopped";

export interface AgentChatEvent {
  runId: string;
  providerId: AiProviderId;
  kind: AgentChatEventKind;
  text?: string;
  toolName?: string;
  filePath?: string;
  questions?: AgentQuestion[];
  timestamp: string;
}

export interface PtyOutputEvent {
  sessionId: string;
  data: string;
}

export interface PtyExitEvent {
  sessionId: string;
  exitCode?: number;
  signal?: string;
}

export interface AgentToolActivity {
  toolName: string;
  filePath?: string;
  summary?: string;
}

export interface AgentChatMessage {
  id: string;
  runId?: string;
  role: "user" | "assistant" | "system";
  providerId?: AiProviderId;
  model?: string;
  content: string;
  toolActivities?: AgentToolActivity[];
  referenceVideo?: ReferenceVideoInfo;
  images?: ChatImageAttachment[];
  selectedObject?: SelectedObjectRef;
  status?: "streaming" | "completed" | "error" | "stopped";
  timestamp: string;
}
