import { useState } from "react";
import { ChevronDown, ChevronRight, FileCode2, Wrench } from "lucide-react";

export interface TranscriptToolItem {
  id: string;
  name: string;
  summary?: string;
}

export interface TranscriptFileItem {
  id: string;
  path: string;
}

function ToolRow({ tool }: { tool: TranscriptToolItem }) {
  const [expanded, setExpanded] = useState(false);
  const summary = tool.summary?.trim();
  const hasSummary = Boolean(summary);

  if (!hasSummary) {
    return (
      <div
        data-testid="transcript-tool-row"
        className="flex min-w-0 items-center gap-2 rounded-lg border px-2.5 py-1.5 text-[12px] leading-[1.4]"
        style={{
          backgroundColor: "var(--bg-surface)",
          borderColor: "var(--border-subtle)",
        }}
      >
        <Wrench
          className="h-3.5 w-3.5 shrink-0"
          aria-hidden="true"
          style={{ color: "var(--accent-amber)" }}
        />
        <span
          className="min-w-0 truncate font-semibold"
          style={{ color: "var(--text-primary)" }}
        >
          {tool.name}
        </span>
      </div>
    );
  }

  return (
    <div
      data-testid="transcript-tool-row"
      className="min-w-0 overflow-hidden rounded-lg border"
      style={{
        backgroundColor: "var(--bg-surface)",
        borderColor: "var(--border-subtle)",
      }}
    >
      <button
        type="button"
        aria-expanded={expanded}
        onClick={() => setExpanded((prev) => !prev)}
        title={summary}
        className="flex w-full min-w-0 items-center gap-2 px-2.5 py-1.5 text-left text-[12px] leading-[1.4] transition-colors hover:bg-[var(--bg-elevated)] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-[var(--accent-blue)]"
      >
        <Wrench
          className="h-3.5 w-3.5 shrink-0"
          aria-hidden="true"
          style={{ color: "var(--accent-amber)" }}
        />
        <span
          className="shrink-0 font-semibold"
          style={{ color: "var(--text-primary)" }}
        >
          {tool.name}
        </span>
        <span
          className="min-w-0 flex-1 truncate font-mono text-[11px]"
          style={{ color: "var(--text-secondary)" }}
        >
          {summary}
        </span>
        {expanded ? (
          <ChevronDown
            className="h-3.5 w-3.5 shrink-0"
            aria-hidden="true"
            style={{ color: "var(--text-muted)" }}
          />
        ) : (
          <ChevronRight
            className="h-3.5 w-3.5 shrink-0"
            aria-hidden="true"
            style={{ color: "var(--text-muted)" }}
          />
        )}
      </button>

      {expanded ? (
        <div
          data-testid="transcript-tool-detail"
          className="border-t px-2.5 py-2 font-mono text-[11px] leading-[1.5] whitespace-pre-wrap break-words"
          style={{
            backgroundColor: "var(--bg-sunken)",
            borderColor: "var(--border-subtle)",
            color: "var(--text-secondary)",
          }}
        >
          {summary}
        </div>
      ) : null}
    </div>
  );
}

export function ToolActivityGroup({
  tools,
}: {
  tools: readonly TranscriptToolItem[];
}) {
  if (tools.length === 0) return null;

  return (
    <div aria-label="Tool activity" className="mt-2 min-w-0 space-y-1.5">
      {tools.map((tool) => (
        <ToolRow key={tool.id} tool={tool} />
      ))}
    </div>
  );
}

export function FileChangesGroup({
  files,
  onOpenFile,
}: {
  files: readonly TranscriptFileItem[];
  onOpenFile?: (filePath: string) => void;
}) {
  if (files.length === 0) return null;

  return (
    <div aria-label="File changes" className="mt-2 flex min-w-0 flex-col gap-1.5">
      {files.map((file) => (
        <button
          key={file.id}
          type="button"
          onClick={() => onOpenFile?.(file.path)}
          aria-label={`Edit ${file.path}`}
          title={file.path}
          className="flex w-full min-w-0 items-center gap-2 rounded-lg border px-2.5 py-1.5 text-left text-[12px] leading-[1.4] transition-colors hover:bg-[var(--bg-elevated)] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent-blue)]"
          style={{
            backgroundColor: "var(--bg-surface)",
            borderColor: "var(--border-subtle)",
          }}
        >
          <FileCode2
            className="h-3.5 w-3.5 shrink-0"
            aria-hidden="true"
            style={{ color: "var(--accent-success)" }}
          />
          <span
            className="shrink-0 rounded-full px-1.5 py-0.5 text-[10px] font-semibold leading-none"
            style={{
              backgroundColor:
                "color-mix(in srgb, var(--accent-success) 16%, transparent)",
              color: "var(--accent-success)",
            }}
          >
            Edited
          </span>
          <span
            className="min-w-0 flex-1 truncate font-mono text-[11.5px]"
            style={{ color: "var(--text-primary)" }}
          >
            {file.path}
          </span>
        </button>
      ))}
    </div>
  );
}
