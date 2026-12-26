import { createContext } from "react";
import { AlertCircle, Film, Loader2, Sparkles } from "lucide-react";
import type { AiProviderId, AiProviderInfo } from "../../types/agent";
import type { ReferenceVideoInfo } from "../../types/project";
import {
  FileChangesGroup,
  ToolActivityGroup,
  type TranscriptFileItem,
  type TranscriptToolItem,
} from "./CodeTranscriptRow";

export type { TranscriptFileItem, TranscriptToolItem };

export type RunStatus = "streaming" | "completed" | "error" | "stopped";

export interface TranscriptEntry {
  id: string;
  kind: "user" | "assistant" | "system";
  runId?: string;
  providerId?: AiProviderId;
  content: string;
  timestamp: string;
  referenceVideo?: ReferenceVideoInfo;
  status?: RunStatus;
  errorText?: string;
  tools?: TranscriptToolItem[];
  toolNames?: TranscriptToolItem[];
  filePaths?: TranscriptFileItem[];
}

export interface TranscriptRowProps {
  entry: TranscriptEntry;
  providers: readonly AiProviderInfo[];
  onOpenFile?: (filePath: string) => void;
}

/**
 * Allows `LeftWorkbenchPanel` to provide a file-open handler to `AiChatPane`
 * without introducing a circular dependency on terminal modules.
 */
export const WorkbenchOpenFileContext = createContext<
  ((filePath: string) => void) | undefined
>(undefined);

const PROVIDER_DISPLAY_FALLBACKS: Record<AiProviderId, string> = {
  claude: "Claude Code",
  codex: "Codex",
  agy: "Antigravity",
  opencode: "OpenCode",
};

function providerLabelFor(
  providerId: AiProviderId | undefined,
  providers: readonly AiProviderInfo[]
): string {
  if (!providerId) return "Assistant";
  const found = providers.find((provider) => provider.id === providerId);
  return found?.displayName ?? PROVIDER_DISPLAY_FALLBACKS[providerId];
}

export function TranscriptRow({
  entry,
  providers,
  onOpenFile,
}: TranscriptRowProps) {
  if (entry.kind === "system") {
    return (
      <div
        role="alert"
        data-testid="transcript-system-row"
        className="flex min-w-0 items-start gap-2 rounded-[6px] border px-3 py-2 text-[13px] leading-[1.5]"
        style={{
          backgroundColor:
            "color-mix(in srgb, var(--accent-danger) 10%, var(--bg-sunken))",
          borderColor:
            "color-mix(in srgb, var(--accent-danger) 40%, var(--border-subtle))",
          color: "var(--text-primary)",
        }}
      >
        <AlertCircle
          className="mt-0.5 h-4 w-4 shrink-0"
          aria-hidden="true"
          style={{ color: "var(--accent-danger)" }}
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
        data-testid="transcript-user-row"
        className="flex min-w-0 justify-end"
      >
        <div
          className="ml-auto max-w-[88%] min-w-0 rounded-2xl rounded-br-[6px] border px-3 py-2 shadow-sm"
          style={{
            backgroundColor: "var(--bg-surface)",
            borderColor: "var(--border-subtle)",
          }}
        >
          {entry.referenceVideo ? (
            <div className="mb-1.5 flex min-w-0 items-center">
              <span
                className="inline-flex max-w-full items-center gap-1.5 rounded-full border px-2 py-0.5 text-[11px] font-medium"
                style={{
                  backgroundColor: "var(--bg-elevated)",
                  borderColor: "var(--border-subtle)",
                  color: "var(--text-secondary)",
                }}
                title={entry.referenceVideo.sourcePath}
              >
                <Film
                  className="h-3 w-3 shrink-0"
                  aria-hidden="true"
                  style={{ color: "var(--accent-amber)" }}
                />
                <span className="truncate">{entry.referenceVideo.fileName}</span>
              </span>
            </div>
          ) : null}
          <p
            className="m-0 whitespace-pre-wrap break-words text-[13px] leading-[1.55]"
            style={{ color: "var(--text-primary)" }}
          >
            {entry.content}
          </p>
        </div>
      </div>
    );
  }

  const status: RunStatus = entry.status ?? "streaming";
  const isStreaming = status === "streaming";

  const fallbackContent =
    status === "streaming"
      ? "Thinking…"
      : status === "stopped"
        ? "Run stopped."
        : "";
  const bodyText = entry.content || fallbackContent;
  const showingFallback = !entry.content && Boolean(fallbackContent);

  const tools = entry.tools ?? entry.toolNames ?? [];
  const files = entry.filePaths ?? [];

  return (
    <div data-testid="transcript-assistant-row" className="min-w-0">
      <div className="mb-1 flex min-w-0 items-center gap-1.5">
        <span
          aria-hidden="true"
          className="flex h-5 w-5 shrink-0 items-center justify-center rounded-full"
          style={{
            backgroundColor:
              "color-mix(in srgb, var(--accent-amber) 14%, transparent)",
            color: "var(--accent-amber)",
          }}
        >
          <Sparkles className="h-3 w-3" aria-hidden="true" />
        </span>
        <span
          className="min-w-0 truncate text-[12px] font-medium"
          style={{ color: "var(--text-secondary)" }}
        >
          {providerLabelFor(entry.providerId, providers)}
        </span>

        {isStreaming ? (
          <span
            role="status"
            className="inline-flex shrink-0 items-center gap-1 rounded-full px-2 py-0.5 text-[11px] font-medium leading-none"
            style={{
              backgroundColor:
                "color-mix(in srgb, var(--accent-amber) 14%, transparent)",
              color: "var(--accent-amber)",
            }}
          >
            <Loader2 className="h-3 w-3 animate-spin" aria-hidden="true" />
            Working…
          </span>
        ) : null}

        {status === "stopped" ? (
          <span
            className="inline-flex shrink-0 items-center rounded-full px-2 py-0.5 text-[11px] font-medium leading-none"
            style={{
              backgroundColor: "var(--bg-surface)",
              color: "var(--text-muted)",
            }}
          >
            Stopped
          </span>
        ) : null}

        {status === "error" ? (
          <span
            className="inline-flex shrink-0 items-center rounded-full px-2 py-0.5 text-[11px] font-medium leading-none"
            style={{
              backgroundColor:
                "color-mix(in srgb, var(--accent-danger) 14%, transparent)",
              color: "var(--accent-danger)",
            }}
          >
            Error
          </span>
        ) : null}
      </div>

      {bodyText ? (
        <p
          className="m-0 whitespace-pre-wrap break-words text-[13px] leading-[1.6]"
          style={{
            color: showingFallback
              ? "var(--text-muted)"
              : "var(--text-primary)",
          }}
        >
          {bodyText}
        </p>
      ) : null}

      <ToolActivityGroup tools={tools} />

      <FileChangesGroup files={files} onOpenFile={onOpenFile} />

      {status === "error" && entry.errorText ? (
        <div
          role="alert"
          className="mt-2 flex items-start gap-2 rounded-[6px] border px-3 py-2 text-[12px] leading-[1.5] whitespace-pre-wrap break-words"
          style={{
            borderColor:
              "color-mix(in srgb, var(--accent-danger) 40%, var(--border-subtle))",
            backgroundColor:
              "color-mix(in srgb, var(--accent-danger) 10%, var(--bg-sunken))",
            color: "var(--accent-danger)",
          }}
        >
          <AlertCircle
            className="mt-0.5 h-3.5 w-3.5 shrink-0"
            aria-hidden="true"
          />
          <span className="min-w-0 flex-1">{entry.errorText}</span>
        </div>
      ) : null}
    </div>
  );
}

export default TranscriptRow;
