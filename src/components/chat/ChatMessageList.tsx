import { useEffect, useRef } from "react";
import {
  AlertCircle,
  ArrowUpRight,
  Film,
  Loader2,
  RotateCcw,
  Sparkles,
} from "lucide-react";
import type {
  AgentQuestion,
  AiProviderId,
  AiProviderInfo,
} from "../../types/agent";
import type { ReferenceVideoInfo } from "../../types/project";
import { ChatActionCard } from "./ChatActionCard";
import { ChatQuestionCard } from "./ChatQuestionCard";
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
  content: string;
  timestamp: string;
  referenceVideo?: ReferenceVideoInfo;
  status?: ChatEntryStatus;
  errorText?: string;
  tools?: TranscriptToolItem[];
  filePaths?: TranscriptFileItem[];
  questions?: AgentQuestion[];
  retryPrompt?: string;
}

export const STARTER_PROMPTS: readonly string[] = [
  "Tighten pacing & cut dead air under the playhead",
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

export interface ChatMessageListProps {
  entries: readonly ChatEntry[];
  providers: readonly AiProviderInfo[];
  onStarterPrompt: (prompt: string) => void;
  onOpenFile?: (filePath: string) => void;
  onJumpToTime?: (seconds: number) => void;
  onAnswerQuestion?: (answer: string) => void;
  onRetry?: (prompt: string) => void;
}

export function ChatMessageList({
  entries,
  providers,
  onStarterPrompt,
  onOpenFile,
  onJumpToTime,
  onAnswerQuestion,
  onRetry,
}: ChatMessageListProps) {
  const endRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    const target = endRef.current;
    if (target && typeof target.scrollIntoView === "function") {
      target.scrollIntoView({ block: "end" });
    }
  }, [entries]);

  return (
    <div
      role="log"
      aria-label="Chat transcript"
      aria-live="polite"
      className="min-h-0 min-w-0 flex-1 overflow-y-auto overflow-x-hidden px-3 py-3 text-[12.5px] leading-[1.6]"
    >
      {entries.length === 0 ? (
        <div className="flex min-h-full flex-col items-center justify-center gap-4 py-4">
          <div className="flex flex-col items-center text-center">
            <div
              aria-hidden="true"
              className="mb-2.5 flex h-10 w-10 items-center justify-center rounded-2xl border"
              style={{
                background:
                  "linear-gradient(135deg, rgba(225, 29, 72, 0.25) 0%, rgba(136, 19, 55, 0.35) 100%)",
                borderColor: "var(--border-crimson)",
                color: "var(--accent-crimson-soft)",
                boxShadow: "0 0 22px rgba(225, 29, 72, 0.25)",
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
                    backgroundColor: "rgba(159, 18, 57, 0.16)",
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
              return (
                <div
                  key={entry.id}
                  data-testid="transcript-user-row"
                  className="flex min-w-0 justify-end"
                >
                  <div
                    className="ml-auto max-w-[88%] min-w-0 rounded-2xl rounded-br-[6px] border px-3 py-2"
                    style={{
                      background:
                        "linear-gradient(135deg, rgba(159, 18, 57, 0.36) 0%, rgba(49, 50, 68, 0.72) 100%)",
                      borderColor: "rgba(244, 63, 94, 0.35)",
                    }}
                  >
                    {entry.referenceVideo ? (
                      <div className="mb-1.5 flex min-w-0 items-center">
                        <span
                          className="inline-flex max-w-full items-center gap-1.5 rounded-full border px-2 py-0.5 text-[10.5px] font-medium"
                          style={{
                            backgroundColor: "rgba(17, 17, 27, 0.65)",
                            borderColor: "var(--border-subtle)",
                            color: "var(--accent-crimson-soft)",
                          }}
                          title={entry.referenceVideo.sourcePath}
                        >
                          <Film
                            className="h-3 w-3 shrink-0"
                            aria-hidden="true"
                          />
                          <span className="truncate">
                            {entry.referenceVideo.fileName}
                          </span>
                        </span>
                      </div>
                    ) : null}
                    <p
                      className="m-0 whitespace-pre-wrap break-words text-[12.5px] leading-[1.55]"
                      style={{ color: "#FFFFFF" }}
                    >
                      {entry.content}
                    </p>
                  </div>
                </div>
              );
            }

            const status: ChatEntryStatus = entry.status ?? "streaming";
            const isStreaming = status === "streaming";
            const fallbackText =
              status === "streaming"
                ? "Thinking…"
                : status === "stopped"
                  ? "Run stopped."
                  : "";
            const bodyText = entry.content || fallbackText;
            const showingFallback = !entry.content && Boolean(fallbackText);
            const tools = entry.tools ?? [];
            const files = entry.filePaths ?? [];

            return (
              <div
                key={entry.id}
                data-testid="transcript-assistant-row"
                className="min-w-0"
              >
                <div className="mb-1 flex min-w-0 items-center gap-1.5">
                  <span
                    aria-hidden="true"
                    className="flex h-5 w-5 shrink-0 items-center justify-center rounded-full"
                    style={{
                      backgroundColor: "rgba(225, 29, 72, 0.18)",
                      color: "var(--accent-crimson-soft)",
                    }}
                  >
                    <Sparkles className="h-3 w-3" aria-hidden="true" />
                  </span>
                  <span
                    className="min-w-0 truncate text-[11.5px] font-semibold"
                    style={{ color: "var(--text-secondary)" }}
                  >
                    {labelForProvider(entry.providerId, providers)}
                  </span>

                  {isStreaming ? (
                    <span
                      role="status"
                      className="inline-flex shrink-0 items-center gap-1 rounded-full px-2 py-0.5 text-[10.5px] font-semibold leading-none"
                      style={{
                        backgroundColor: "rgba(225, 29, 72, 0.18)",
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

                  {status === "stopped" ? (
                    <span
                      className="inline-flex shrink-0 items-center rounded-full px-2 py-0.5 text-[10.5px] font-medium leading-none"
                      style={{
                        backgroundColor: "rgba(49, 50, 68, 0.65)",
                        color: "var(--text-muted)",
                      }}
                    >
                      Stopped
                    </span>
                  ) : null}

                  {status === "error" ? (
                    <span
                      className="inline-flex shrink-0 items-center rounded-full px-2 py-0.5 text-[10.5px] font-semibold leading-none"
                      style={{
                        backgroundColor: "rgba(225, 29, 72, 0.22)",
                        color: "var(--accent-crimson-soft)",
                      }}
                    >
                      Error
                    </span>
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
                  sourceText={entry.content}
                  onOpenFile={onOpenFile}
                  onJumpToTime={onJumpToTime}
                />

                {entry.questions && entry.questions.length > 0 && onAnswerQuestion ? (
                  <ChatQuestionCard
                    questions={entry.questions}
                    onSubmitAnswer={onAnswerQuestion}
                  />
                ) : null}

                {status === "error" && entry.errorText ? (
                  <div
                    role="alert"
                    className="mt-2 space-y-2 rounded-[var(--radius-md)] border px-3 py-2 text-xs"
                    style={{
                      borderColor: "var(--border-crimson)",
                      backgroundColor: "rgba(159, 18, 57, 0.16)",
                      color: "var(--accent-crimson-soft)",
                    }}
                  >
                    <div className="flex items-start gap-2">
                      <AlertCircle
                        className="mt-0.5 h-3.5 w-3.5 shrink-0"
                        aria-hidden="true"
                      />
                      <span className="min-w-0 flex-1 whitespace-pre-wrap break-words">
                        {entry.errorText}
                      </span>
                    </div>
                    {entry.retryPrompt && onRetry ? (
                      <button
                        type="button"
                        onClick={() => onRetry(entry.retryPrompt!)}
                        className="glass-pill inline-flex h-6 items-center gap-1 rounded-[var(--radius-sm)] px-2 text-[11px] font-semibold text-white"
                      >
                        <RotateCcw className="h-3 w-3" aria-hidden="true" />
                        Retry
                      </button>
                    ) : null}
                  </div>
                ) : null}
              </div>
            );
          })}
          <div ref={endRef} />
        </div>
      )}
    </div>
  );
}

export default ChatMessageList;
