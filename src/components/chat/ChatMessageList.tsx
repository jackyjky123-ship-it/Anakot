import { useEffect, useRef, useState } from "react";
import {
  AlertCircle,
  ArrowUpRight,
  BoxSelect,
  Check,
  CheckCircle2,
  Copy,
  Film,
  Loader2,
  RotateCcw,
  Sparkles,
} from "lucide-react";
import { aiModelLabel } from "../../lib/aiModels";
import { convertFileSrc } from "../../lib/tauriBridge";
import type {
  AgentQuestion,
  AgentQuestionOption,
  AiProviderId,
  AiProviderInfo,
  ChatImageAttachment,
  LearnedSkillEntry,
  LearnedSkillProposal,
} from "../../types/agent";
import type { ReferenceVideoInfo, SelectedObjectRef } from "../../types/project";
import { ChatActionCard } from "./ChatActionCard";
import { ChatQuestionCard } from "./ChatQuestionCard";
import { LearnedSkillCard } from "./LearnedSkillCard";
import type {
  TranscriptFileItem,
  TranscriptToolItem,
} from "./CodeTranscriptRow";

export type ChatEntryStatus = "streaming" | "completed" | "error" | "stopped";

export interface ChatEntry {
  id: string;
  kind: "user" | "assistant" | "system";
  runId?: string;
  providerId?: AiProviderId;
  model?: string;
  content: string;
  timestamp: string;
  referenceVideo?: ReferenceVideoInfo;
  referenceVideoName?: string;
  images?: ChatImageAttachment[];
  selectedObject?: SelectedObjectRef;
  status?: ChatEntryStatus;
  errorText?: string;
  tools?: TranscriptToolItem[];
  filePaths?: TranscriptFileItem[];
  questions?: AgentQuestion[];
  retryPrompt?: string;
}

export interface LearnedSkillCardItem {
  proposal: LearnedSkillProposal;
  busy?: boolean;
  error?: string | null;
  resolvedState?: "saved" | "discarded" | null;
  savedEntry?: LearnedSkillEntry | null;
}

export const STARTER_PROMPTS: readonly string[] = [
  "Tighten pacing & cut dead air under the playhead",
  "Generate voiceover with Charon & sync captions",
  "Add a hook title & readable captions in safe zones",
  "Match the style and pacing of my reference video",
  "Drop a lower third & marker at the playhead",
];

const PROVIDER_FALLBACK_LABELS: Record<AiProviderId, string> = {
  claude: "Claude Code",
  codex: "Codex",
  agy: "Antigravity",
  opencode: "OpenCode",
};

function labelForProvider(
  providerId: AiProviderId | undefined,
  providers: readonly AiProviderInfo[]
): string {
  if (!providerId) return "AI Co-Editor";
  return (
    providers.find((p) => p.id === providerId)?.displayName ??
    PROVIDER_FALLBACK_LABELS[providerId]
  );
}

async function copyTextToClipboard(text: string): Promise<boolean> {
  if (!text) return false;
  try {
    if (
      typeof navigator !== "undefined" &&
      navigator.clipboard &&
      typeof navigator.clipboard.writeText === "function"
    ) {
      await navigator.clipboard.writeText(text);
      return true;
    }
  } catch {
    // Fall through to legacy execCommand copy fallback
  }
  if (typeof document === "undefined") return false;
  try {
    const textarea = document.createElement("textarea");
    textarea.value = text;
    textarea.setAttribute("readonly", "");
    textarea.style.position = "fixed";
    textarea.style.opacity = "0";
    textarea.style.pointerEvents = "none";
    document.body.appendChild(textarea);
    textarea.select();
    const ok =
      typeof document.execCommand === "function"
        ? document.execCommand("copy")
        : false;
    document.body.removeChild(textarea);
    return ok;
  } catch {
    return false;
  }
}

const FENCED_QUESTION_REGEX =
  /```(?:cutcode-question|anakot-question)[ \t]*\r?\n([\s\S]*?)```/gi;

function normalizeQuestionOption(raw: unknown): AgentQuestionOption | null {
  if (typeof raw === "string") {
    const label = raw.trim();
    return label ? { label } : null;
  }
  if (!raw || typeof raw !== "object") return null;
  const record = raw as Record<string, unknown>;
  const label = typeof record.label === "string" ? record.label.trim() : "";
  if (!label) return null;
  const description =
    typeof record.description === "string" && record.description.trim()
      ? record.description.trim()
      : undefined;
  const recommended =
    typeof record.recommended === "boolean" ? record.recommended : undefined;
  return {
    label,
    ...(description ? { description } : {}),
    ...(recommended !== undefined ? { recommended } : {}),
  };
}

function normalizeQuestionItem(
  raw: unknown,
  fallbackIndex: number
): AgentQuestion | null {
  if (!raw || typeof raw !== "object") return null;
  const record = raw as Record<string, unknown>;
  const question =
    typeof record.question === "string" ? record.question.trim() : "";
  if (!question) return null;
  const rawOptions = Array.isArray(record.options) ? record.options : [];
  const options = rawOptions
    .map(normalizeQuestionOption)
    .filter((item): item is AgentQuestionOption => item !== null);
  if (options.length === 0) return null;

  const id =
    typeof record.id === "string" && record.id.trim()
      ? record.id.trim()
      : `q_${fallbackIndex + 1}`;
  const header =
    typeof record.header === "string" && record.header.trim()
      ? record.header.trim()
      : undefined;
  const multiSelect = Boolean(
    record.multiSelect ?? record.multi_select ?? record.is_multi_select
  );
  return {
    id,
    question,
    options,
    ...(header ? { header } : {}),
    ...(multiSelect ? { multiSelect: true } : {}),
  };
}

/**
 * Parse fenced `cutcode-question` / `anakot-question` JSON blocks from
 * assistant prose, returning stripped display text and structured questions.
 */
export function parseFencedQuestions(content: string): {
  cleanContent: string;
  questions: AgentQuestion[];
} {
  if (!content) return { cleanContent: "", questions: [] };
  const questions: AgentQuestion[] = [];
  let stripped = content.replace(FENCED_QUESTION_REGEX, (full, body: string) => {
    try {
      const parsed: unknown = JSON.parse(body.trim());
      let items: unknown[] = [];
      if (Array.isArray(parsed)) {
        items = parsed;
      } else if (parsed && typeof parsed === "object") {
        const record = parsed as Record<string, unknown>;
        if (Array.isArray(record.questions)) {
          items = record.questions;
        } else {
          items = [record];
        }
      }
      const normalized = items
        .map((item, idx) =>
          normalizeQuestionItem(item, questions.length + idx)
        )
        .filter((item): item is AgentQuestion => item !== null);
      if (normalized.length === 0) return full;
      questions.push(...normalized);
      return "";
    } catch {
      // Leave incomplete / streaming or invalid JSON untouched until valid.
      return full;
    }
  });
  if (questions.length > 0) {
    stripped = stripped.replace(/\n{3,}/g, "\n\n").trim();
  }
  return { cleanContent: stripped, questions };
}

export interface ChatMessageListProps {
  entries: readonly ChatEntry[];
  providers: readonly AiProviderInfo[];
  imagePreviewUrls?: Readonly<Record<string, string>>;
  skillProposals?: readonly LearnedSkillCardItem[];
  onStarterPrompt: (prompt: string) => void;
  onOpenFile?: (filePath: string) => void;
  onJumpToTime?: (seconds: number) => void;
  onAnswerQuestion?: (answer: string) => void;
  onRetry?: (prompt: string) => void;
  onSaveSkillProposal?: (proposalId: string) => void;
  onDiscardSkillProposal?: (proposalId: string) => void;
}

export function ChatMessageList({
  entries,
  providers,
  imagePreviewUrls = {},
  skillProposals = [],
  onStarterPrompt,
  onOpenFile,
  onJumpToTime,
  onAnswerQuestion,
  onRetry,
  onSaveSkillProposal,
  onDiscardSkillProposal,
}: ChatMessageListProps) {
  const endRef = useRef<HTMLDivElement | null>(null);
  const [copiedId, setCopiedId] = useState<string | null>(null);
  const copyTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);

  useEffect(() => {
    const target = endRef.current;
    if (target && typeof target.scrollIntoView === "function") {
      target.scrollIntoView({ block: "end" });
    }
  }, [entries, skillProposals]);

  useEffect(() => {
    return () => {
      if (copyTimerRef.current) clearTimeout(copyTimerRef.current);
    };
  }, []);

  const handleCopy = async (entryId: string, text: string) => {
    const ok = await copyTextToClipboard(text);
    if (!ok) return;
    if (copyTimerRef.current) clearTimeout(copyTimerRef.current);
    setCopiedId(entryId);
    copyTimerRef.current = setTimeout(() => {
      setCopiedId((current) => (current === entryId ? null : current));
    }, 1800);
  };

  // Match learned skill proposals to assistant rows by runId; unmatched
  // pending proposals appear at the end of the transcript.
  const assistantRunIds = new Set(
    entries
      .filter((entry) => entry.kind === "assistant" && entry.runId)
      .map((entry) => entry.runId as string)
  );
  const proposalsByRunId = new Map<string, LearnedSkillCardItem[]>();
  const trailingProposals: LearnedSkillCardItem[] = [];
  for (const item of skillProposals) {
    const rid = item.proposal.runId;
    if (rid && assistantRunIds.has(rid)) {
      const list = proposalsByRunId.get(rid) ?? [];
      list.push(item);
      proposalsByRunId.set(rid, list);
    } else {
      trailingProposals.push(item);
    }
  }

  return (
    <div
      role="log"
      aria-label="Chat transcript"
      aria-live="polite"
      className="min-h-0 min-w-0 flex-1 overflow-y-auto overflow-x-hidden px-3 py-3 text-[12.5px] leading-[1.6]"
    >
      {entries.length === 0 && skillProposals.length === 0 ? (
        <div className="flex min-h-full flex-col items-center justify-center gap-4 py-4">
          <div className="flex flex-col items-center text-center">
            <div
              aria-hidden="true"
              className="mb-2.5 flex h-10 w-10 items-center justify-center rounded-2xl border"
              style={{
                background:
                  "linear-gradient(135deg, color-mix(in srgb, var(--accent-crimson) 25%, transparent) 0%, color-mix(in srgb, var(--accent-crimson-deep) 40%, transparent) 100%)",
                borderColor: "var(--border-crimson)",
                color: "var(--accent-crimson-soft)",
              }}
            >
              <Sparkles className="h-5 w-5" aria-hidden="true" />
            </div>
            <h2
              className="m-0 text-sm font-semibold tracking-tight"
              style={{ color: "var(--text-primary)" }}
            >
              Describe your edit
            </h2>
            <p
              className="mt-1 mb-0 max-w-[260px] text-xs leading-relaxed"
              style={{ color: "var(--text-muted)" }}
            >
              Cut pauses, add captions &amp; titles, build motion graphics, or
              match a reference video.
            </p>
          </div>

          <div className="flex w-full min-w-0 flex-col gap-1.5">
            {STARTER_PROMPTS.map((starter) => (
              <button
                key={starter}
                type="button"
                onClick={() => onStarterPrompt(starter)}
                title="Use starter prompt"
                className="glass-pill group flex w-full min-w-0 items-center justify-between gap-2 rounded-[var(--radius-md)] px-3 py-2 text-left text-xs leading-snug text-[var(--text-primary)]"
              >
                <span className="min-w-0 flex-1 break-words">{starter}</span>
                <ArrowUpRight
                  className="h-3.5 w-3.5 shrink-0 opacity-50 transition-opacity group-hover:opacity-100"
                  aria-hidden="true"
                  style={{ color: "var(--accent-crimson-soft)" }}
                />
              </button>
            ))}
          </div>
        </div>
      ) : (
        <div className="min-w-0 space-y-3.5">
          {entries.map((entry) => {
            if (entry.kind === "system") {
              return (
                <div
                  key={entry.id}
                  role="alert"
                  data-testid="transcript-system-row"
                  className="flex min-w-0 items-start gap-2 rounded-[var(--radius-md)] border px-3 py-2 text-xs"
                  style={{
                    backgroundColor:
                      "color-mix(in srgb, var(--accent-danger) 14%, var(--bg-surface))",
                    borderColor: "var(--border-crimson)",
                    color: "var(--text-primary)",
                  }}
                >
                  <AlertCircle
                    className="mt-0.5 h-4 w-4 shrink-0"
                    aria-hidden="true"
                    style={{ color: "var(--accent-crimson-soft)" }}
                  />
                  <span className="min-w-0 flex-1 whitespace-pre-wrap break-words">
                    {entry.content}
                  </span>
                </div>
              );
            }

            if (entry.kind === "user") {
              const refName =
                entry.referenceVideo?.fileName ?? entry.referenceVideoName;
              const isCopied = copiedId === entry.id;
              return (
                <div
                  key={entry.id}
                  data-testid="transcript-user-row"
                  className="group flex min-w-0 justify-end"
                >
                  <div
                    className="ml-auto max-w-[88%] min-w-0 rounded-[var(--radius-md)] border px-3 py-2"
                    style={{
                      backgroundColor: "var(--bg-surface)",
                      borderColor: "var(--border-crimson)",
                    }}
                  >
                    {entry.selectedObject ? (
                      <div className="mb-1.5 flex min-w-0 items-center">
                        <span
                          className="inline-flex max-w-full items-center gap-1 rounded-[var(--radius-sm)] border px-1.5 py-0.5 text-[10.5px] font-medium"
                          style={{
                            backgroundColor: "var(--bg-sunken)",
                            borderColor: "var(--border-subtle)",
                            color: "var(--accent-crimson-soft)",
                          }}
                        >
                          <BoxSelect
                            className="h-3 w-3 shrink-0"
                            aria-hidden="true"
                          />
                          <span className="truncate">
                            Object: {entry.selectedObject.name} ·{" "}
                            {entry.selectedObject.clipId}
                          </span>
                        </span>
                      </div>
                    ) : null}

                    {refName ? (
                      <div className="mb-1.5 flex min-w-0 items-center">
                        <span
                          className="inline-flex max-w-full items-center gap-1.5 rounded-[var(--radius-sm)] border px-2 py-0.5 text-[10.5px] font-medium"
                          style={{
                            backgroundColor: "var(--bg-sunken)",
                            borderColor: "var(--border-subtle)",
                            color: "var(--accent-crimson-soft)",
                          }}
                          title={entry.referenceVideo?.sourcePath ?? refName}
                        >
                          <Film
                            className="h-3 w-3 shrink-0"
                            aria-hidden="true"
                          />
                          <span className="truncate">{refName}</span>
                        </span>
                      </div>
                    ) : null}

                    {entry.images && entry.images.length > 0 ? (
                      <div
                        data-testid="chat-message-images"
                        className="mb-1.5 flex flex-wrap gap-1.5"
                      >
                        {entry.images.map((img) => {
                          const src =
                            imagePreviewUrls[img.id] ||
                            convertFileSrc(
                              img.absolutePath || img.relativePath
                            );
                          return (
                            <div
                              key={img.id}
                              className="overflow-hidden rounded-[var(--radius-sm)] border"
                              style={{
                                borderColor: "var(--border-subtle)",
                                backgroundColor: "var(--bg-sunken)",
                              }}
                              title={img.fileName}
                            >
                              <img
                                src={src}
                                alt={img.fileName}
                                className="h-14 w-14 object-cover"
                              />
                            </div>
                          );
                        })}
                      </div>
                    ) : null}

                    <p
                      className="m-0 whitespace-pre-wrap break-words text-[12.5px] leading-[1.55]"
                      style={{ color: "var(--text-primary)" }}
                    >
                      {entry.content}
                    </p>

                    <div className="mt-1 flex justify-end">
                      <button
                        type="button"
                        onClick={() => void handleCopy(entry.id, entry.content)}
                        aria-label={isCopied ? "Copied message" : "Copy message"}
                        title={isCopied ? "Copied" : "Copy message"}
                        data-copied={isCopied ? "true" : "false"}
                        className="inline-flex h-5 items-center gap-1 rounded-[var(--radius-sm)] px-1.5 text-[10px] text-[var(--text-muted)] opacity-60 transition-opacity hover:bg-[var(--bg-elevated)] hover:text-[var(--text-primary)] group-hover:opacity-100 focus-visible:opacity-100"
                      >
                        {isCopied ? (
                          <>
                            <Check
                              className="h-3 w-3"
                              style={{ color: "var(--accent-success)" }}
                              aria-hidden="true"
                            />
                            <span style={{ color: "var(--accent-success)" }}>
                              Copied
                            </span>
                          </>
                        ) : (
                          <Copy className="h-3 w-3" aria-hidden="true" />
                        )}
                      </button>
                    </div>
                  </div>
                </div>
              );
            }

            const status: ChatEntryStatus = entry.status ?? "streaming";
            const isStreaming = status === "streaming";
            const parsedFenced = parseFencedQuestions(entry.content);
            const displayContent = parsedFenced.cleanContent;
            const mergedQuestions: AgentQuestion[] = [
              ...(entry.questions ?? []),
              ...parsedFenced.questions,
            ];
            const fallbackText =
              status === "streaming"
                ? "Thinking…"
                : status === "completed" && mergedQuestions.length === 0
                  ? "Completed — no response text returned."
                  : "";
            const bodyText =
              displayContent ||
              (mergedQuestions.length === 0 ? fallbackText : "");
            const showingFallback =
              !displayContent &&
              mergedQuestions.length === 0 &&
              Boolean(fallbackText);
            const tools = entry.tools ?? [];
            const files = entry.filePaths ?? [];
            const providerLabel = labelForProvider(entry.providerId, providers);
            const modelDisplay =
              entry.model && entry.providerId
                ? aiModelLabel(entry.providerId, entry.model)
                : entry.model || null;
            const copyPayload =
              displayContent || entry.content || entry.errorText || "";
            const isCopied = copiedId === entry.id;
            const runSkillProposals = entry.runId
              ? (proposalsByRunId.get(entry.runId) ?? [])
              : [];

            return (
              <div
                key={entry.id}
                data-testid="transcript-assistant-row"
                className="group min-w-0"
              >
                <div className="mb-1 flex min-w-0 items-center justify-between gap-1.5">
                  <div className="flex min-w-0 flex-wrap items-center gap-1.5">
                    <span
                      aria-hidden="true"
                      className="flex h-5 w-5 shrink-0 items-center justify-center rounded-full"
                      style={{
                        backgroundColor:
                          "color-mix(in srgb, var(--accent-crimson) 18%, transparent)",
                        color: "var(--accent-crimson-soft)",
                      }}
                    >
                      <Sparkles className="h-3 w-3" aria-hidden="true" />
                    </span>
                    <span
                      data-testid="assistant-provider-badge"
                      className="min-w-0 truncate text-[11.5px] font-semibold"
                      style={{ color: "var(--text-secondary)" }}
                    >
                      {providerLabel}
                    </span>

                    {modelDisplay ? (
                      <span
                        data-testid="assistant-model-badge"
                        className="max-w-[140px] truncate rounded-[var(--radius-sm)] border px-1.5 py-0.5 font-mono text-[10px] leading-none"
                        style={{
                          backgroundColor: "var(--bg-surface)",
                          borderColor: "var(--border-subtle)",
                          color: "var(--text-muted)",
                        }}
                        title={entry.model}
                      >
                        {modelDisplay}
                      </span>
                    ) : null}

                    {isStreaming ? (
                      <span
                        role="status"
                        className="inline-flex shrink-0 items-center gap-1 rounded-full px-2 py-0.5 text-[10.5px] font-semibold leading-none"
                        style={{
                          backgroundColor:
                            "color-mix(in srgb, var(--accent-crimson) 18%, transparent)",
                          color: "var(--accent-crimson-soft)",
                        }}
                      >
                        <Loader2
                          className="h-3 w-3 animate-spin"
                          aria-hidden="true"
                        />
                        Working…
                      </span>
                    ) : null}

                    {status === "completed" ? (
                      <span
                        data-testid="assistant-status-completed"
                        className="inline-flex shrink-0 items-center gap-1 rounded-[var(--radius-sm)] px-1.5 py-0.5 text-[10px] font-medium leading-none"
                        style={{
                          backgroundColor:
                            "color-mix(in srgb, var(--accent-success) 14%, transparent)",
                          color: "var(--accent-success)",
                        }}
                      >
                        <CheckCircle2 className="h-2.5 w-2.5" aria-hidden="true" />
                        Completed
                      </span>
                    ) : null}

                    {status === "stopped" ? (
                      <span
                        data-testid="assistant-status-stopped"
                        className="inline-flex shrink-0 items-center rounded-[var(--radius-sm)] px-2 py-0.5 text-[10.5px] font-medium leading-none"
                        style={{
                          backgroundColor: "var(--bg-surface)",
                          color: "var(--text-muted)",
                        }}
                      >
                        Stopped by user
                      </span>
                    ) : null}

                    {status === "error" ? (
                      <span
                        data-testid="assistant-status-error"
                        className="inline-flex shrink-0 items-center rounded-full px-2 py-0.5 text-[10.5px] font-semibold leading-none"
                        style={{
                          backgroundColor:
                            "color-mix(in srgb, var(--accent-danger) 20%, transparent)",
                          color: "var(--accent-crimson-soft)",
                        }}
                      >
                        Error
                      </span>
                    ) : null}
                  </div>

                  {copyPayload ? (
                    <button
                      type="button"
                      onClick={() => void handleCopy(entry.id, copyPayload)}
                      aria-label={isCopied ? "Copied message" : "Copy message"}
                      title={isCopied ? "Copied" : "Copy message"}
                      data-copied={isCopied ? "true" : "false"}
                      className="inline-flex h-5 shrink-0 items-center gap-1 rounded-[var(--radius-sm)] px-1.5 text-[10px] text-[var(--text-muted)] opacity-60 transition-opacity hover:bg-[var(--bg-surface)] hover:text-[var(--text-primary)] group-hover:opacity-100 focus-visible:opacity-100"
                    >
                      {isCopied ? (
                        <>
                          <Check
                            className="h-3 w-3"
                            style={{ color: "var(--accent-success)" }}
                            aria-hidden="true"
                          />
                          <span style={{ color: "var(--accent-success)" }}>
                            Copied
                          </span>
                        </>
                      ) : (
                        <Copy className="h-3 w-3" aria-hidden="true" />
                      )}
                    </button>
                  ) : null}
                </div>

                {bodyText ? (
                  <p
                    className="m-0 whitespace-pre-wrap break-words text-[12.5px] leading-[1.6]"
                    style={{
                      color: showingFallback
                        ? "var(--text-muted)"
                        : "var(--text-primary)",
                    }}
                  >
                    {bodyText}
                  </p>
                ) : null}

                <ChatActionCard
                  tools={tools}
                  files={files}
                  sourceText={displayContent}
                  onOpenFile={onOpenFile}
                  onJumpToTime={onJumpToTime}
                />

                {mergedQuestions.length > 0 && onAnswerQuestion ? (
                  <ChatQuestionCard
                    questions={mergedQuestions}
                    onSubmitAnswer={onAnswerQuestion}
                  />
                ) : null}

                {status === "error" ? (
                  <div
                    role="alert"
                    className="mt-2 space-y-2 rounded-[var(--radius-md)] border px-3 py-2 text-xs"
                    style={{
                      borderColor: "var(--accent-danger)",
                      backgroundColor:
                        "color-mix(in srgb, var(--accent-danger) 14%, var(--bg-surface))",
                      color: "var(--text-primary)",
                    }}
                  >
                    <div className="flex items-start gap-2">
                      <AlertCircle
                        className="mt-0.5 h-3.5 w-3.5 shrink-0"
                        style={{ color: "var(--accent-danger)" }}
                        aria-hidden="true"
                      />
                      <div className="min-w-0 flex-1">
                        <div
                          className="text-[11.5px] font-semibold"
                          style={{ color: "var(--accent-crimson-soft)" }}
                        >
                          {providerLabel} run failed
                        </div>
                        <div className="mt-0.5 whitespace-pre-wrap break-words">
                          {entry.errorText || "Agent run failed."}
                        </div>
                      </div>
                    </div>
                    {entry.retryPrompt && onRetry ? (
                      <button
                        type="button"
                        onClick={() => onRetry(entry.retryPrompt!)}
                        className="glass-pill inline-flex h-6 items-center gap-1 rounded-[var(--radius-sm)] px-2 text-[11px] font-semibold text-[var(--text-primary)]"
                      >
                        <RotateCcw className="h-3 w-3" aria-hidden="true" />
                        Retry
                      </button>
                    ) : null}
                  </div>
                ) : null}

                {runSkillProposals.map((item) => (
                  <LearnedSkillCard
                    key={item.proposal.id}
                    proposal={item.proposal}
                    busy={item.busy}
                    error={item.error}
                    resolvedState={item.resolvedState}
                    savedEntry={item.savedEntry}
                    onSave={(id) => onSaveSkillProposal?.(id)}
                    onDiscard={(id) => onDiscardSkillProposal?.(id)}
                  />
                ))}
              </div>
            );
          })}

          {trailingProposals.map((item) => (
            <LearnedSkillCard
              key={item.proposal.id}
              proposal={item.proposal}
              busy={item.busy}
              error={item.error}
              resolvedState={item.resolvedState}
              savedEntry={item.savedEntry}
              onSave={(id) => onSaveSkillProposal?.(id)}
              onDiscard={(id) => onDiscardSkillProposal?.(id)}
            />
          ))}
          <div ref={endRef} />
        </div>
      )}
    </div>
  );
}

export default ChatMessageList;
