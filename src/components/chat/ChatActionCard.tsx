import { useMemo, useState } from "react";
import {
  ChevronDown,
  ChevronRight,
  Clock,
  FileCode2,
  Wrench,
} from "lucide-react";
import type {
  TranscriptFileItem,
  TranscriptToolItem,
} from "./CodeTranscriptRow";

export interface TimestampChip {
  label: string;
  seconds: number;
}

/**
 * Extract clickable timeline timestamps (e.g. `01:24`, `00:05.5`, `12.5s`)
 * from assistant prose or tool summaries so users can jump straight there.
 */
export function extractTimestampChips(text: string): TimestampChip[] {
  if (!text) return [];
  const found = new Map<number, TimestampChip>();

  // Match MM:SS or MM:SS.d
  const mmssRegex = /\b(\d{1,2}):([0-5]\d(?:\.\d+)?)\b/g;
  let match: RegExpExecArray | null;
  while ((match = mmssRegex.exec(text)) !== null) {
    const mins = Number(match[1]);
    const secs = Number(match[2]);
    if (!Number.isFinite(mins) || !Number.isFinite(secs)) continue;
    const total = Math.round((mins * 60 + secs) * 100) / 100;
    if (!found.has(total)) {
      found.set(total, { label: match[0], seconds: total });
    }
  }

  // Match standalone seconds like `4.5s` or `12s`
  const secRegex = /\b(\d+(?:\.\d+)?)s\b/g;
  while ((match = secRegex.exec(text)) !== null) {
    const secs = Number(match[1]);
    if (!Number.isFinite(secs) || secs > 36000) continue;
    const total = Math.round(secs * 100) / 100;
    if (!found.has(total)) {
      found.set(total, { label: match[0], seconds: total });
    }
  }

  return Array.from(found.values()).slice(0, 6);
}

export interface ChatActionCardProps {
  tools: readonly TranscriptToolItem[];
  files: readonly TranscriptFileItem[];
  sourceText?: string;
  onOpenFile?: (filePath: string) => void;
  onJumpToTime?: (seconds: number) => void;
}

export function ChatActionCard({
  tools,
  files,
  sourceText = "",
  onOpenFile,
  onJumpToTime,
}: ChatActionCardProps) {
  const [expanded, setExpanded] = useState(false);

  const timestamps = useMemo(() => {
    const combined = [
      sourceText,
      ...tools.map((t) => t.summary ?? ""),
    ].join(" ");
    return extractTimestampChips(combined);
  }, [sourceText, tools]);

  const hasActions = tools.length > 0 || files.length > 0;
  if (!hasActions && timestamps.length === 0) return null;

  return (
    <div
      data-testid="chat-action-card"
      className="mt-2 space-y-1.5 rounded-[var(--radius-md)] border p-2"
      style={{
        backgroundColor: "rgba(24, 24, 37, 0.72)",
        borderColor: "var(--border-subtle)",
      }}
    >
      {hasActions ? (
        <div>
          <button
            type="button"
            aria-expanded={expanded}
            onClick={() => setExpanded((prev) => !prev)}
            className="flex w-full items-center gap-1.5 text-left text-[11px] font-semibold transition-colors hover:text-white"
            style={{ color: "var(--text-secondary)" }}
          >
            {expanded ? (
              <ChevronDown className="h-3.5 w-3.5 shrink-0" aria-hidden="true" />
            ) : (
              <ChevronRight className="h-3.5 w-3.5 shrink-0" aria-hidden="true" />
            )}
            <Wrench
              className="h-3 w-3 shrink-0"
              style={{ color: "var(--accent-crimson-soft)" }}
              aria-hidden="true"
            />
            <span className="min-w-0 flex-1 truncate">
              {tools.length > 0
                ? `${tools.length} edit action${tools.length === 1 ? "" : "s"}`
                : "Edited files"}
              {files.length > 0
                ? ` · ${files.length} file${files.length === 1 ? "" : "s"}`
                : ""}
            </span>
          </button>

          {expanded && tools.length > 0 ? (
            <div
              aria-label="Tool activity"
              className="mt-1.5 space-y-1 border-t pt-1.5"
              style={{ borderColor: "var(--border-subtle)" }}
            >
              {tools.map((tool) => (
                <div
                  key={tool.id}
                  data-testid="transcript-tool-row"
                  className="rounded-[var(--radius-sm)] border px-2 py-1 text-[11px]"
                  style={{
                    backgroundColor: "rgba(17, 17, 27, 0.65)",
                    borderColor: "var(--border-subtle)",
                  }}
                >
                  <span
                    className="font-semibold"
                    style={{ color: "var(--text-primary)" }}
                  >
                    {tool.name}
                  </span>
                  {tool.summary ? (
                    <span
                      className="ml-1.5 break-words"
                      style={{ color: "var(--text-muted)" }}
                    >
                      {tool.summary}
                    </span>
                  ) : null}
                </div>
              ))}
            </div>
          ) : null}
        </div>
      ) : null}

      {/* Always-visible clickable file & timestamp jump chips */}
      {files.length > 0 || timestamps.length > 0 ? (
        <div className="flex flex-wrap items-center gap-1">
          {files.map((file) => (
            <button
              key={file.id}
              type="button"
              onClick={() => onOpenFile?.(file.path)}
              aria-label={`Edit ${file.path}`}
              title={`Open ${file.path}`}
              className="glass-pill inline-flex max-w-full items-center gap-1 rounded-full px-2 py-0.5 text-[10.5px] font-medium"
              style={{ color: "var(--accent-success)" }}
            >
              <FileCode2 className="h-3 w-3 shrink-0" aria-hidden="true" />
              <span className="truncate">{file.path}</span>
            </button>
          ))}

          {timestamps.map((chip) => (
            <button
              key={`${chip.label}-${chip.seconds}`}
              type="button"
              onClick={() => onJumpToTime?.(chip.seconds)}
              aria-label={`Jump playhead to ${chip.label}`}
              title={`Jump playhead to ${chip.label}`}
              className="glass-pill inline-flex items-center gap-1 rounded-full px-2 py-0.5 text-[10.5px] font-semibold tabular-nums"
              style={{ color: "var(--accent-crimson-soft)" }}
            >
              <Clock className="h-3 w-3 shrink-0" aria-hidden="true" />
              <span>{chip.label}</span>
            </button>
          ))}
        </div>
      ) : null}
    </div>
  );
}

export default ChatActionCard;
