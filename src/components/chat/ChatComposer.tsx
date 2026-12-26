import {
  useEffect,
  useRef,
  type KeyboardEvent as ReactKeyboardEvent,
} from "react";
import {
  AlertCircle,
  ArrowUp,
  Clock,
  LayoutTemplate,
  Loader2,
  MousePointer2,
  Paperclip,
  Square,
} from "lucide-react";
import type { ReferenceVideoInfo } from "../../types/project";
import { ReferenceVideoChip } from "./ReferenceVideoChip";

export interface ChatComposerProps {
  prompt: string;
  providerDisplayName: string;
  hasManifest: boolean;
  currentTime: number;
  includePlayheadContext: boolean;
  includeSelectedClipContext: boolean;
  includeTemplatesContext: boolean;
  referenceVideo: ReferenceVideoInfo | null;
  projectRoot?: string;
  extracting: boolean;
  isRunning: boolean;
  stopping: boolean;
  canSend: boolean;
  composerError: string | null;
  attachmentError: string | null;
  focusNonce?: number;
  onPromptChange: (value: string) => void;
  onTogglePlayhead: () => void;
  onToggleSelectedClip: () => void;
  onToggleTemplates: () => void;
  onAttachReference: () => void;
  onRemoveReference: () => void;
  onSend: () => void;
  onStop: () => void;
}

export function ChatComposer({
  prompt,
  providerDisplayName,
  hasManifest,
  currentTime,
  includePlayheadContext,
  includeSelectedClipContext,
  includeTemplatesContext,
  referenceVideo,
  projectRoot,
  extracting,
  isRunning,
  stopping,
  canSend,
  composerError,
  attachmentError,
  focusNonce = 0,
  onPromptChange,
  onTogglePlayhead,
  onToggleSelectedClip,
  onToggleTemplates,
  onAttachReference,
  onRemoveReference,
  onSend,
  onStop,
}: ChatComposerProps) {
  const textareaRef = useRef<HTMLTextAreaElement | null>(null);

  useEffect(() => {
    if (focusNonce > 0) {
      textareaRef.current?.focus();
    }
  }, [focusNonce]);

  // Auto-grow textarea cleanly up to 140px.
  useEffect(() => {
    const el = textareaRef.current;
    if (!el) return;
    el.style.height = "auto";
    el.style.height = `${Math.min(140, Math.max(44, el.scrollHeight))}px`;
  }, [prompt]);

  const handleKeyDown = (event: ReactKeyboardEvent<HTMLTextAreaElement>) => {
    if (event.key === "Enter" && !event.shiftKey) {
      event.preventDefault();
      if (canSend) onSend();
    }
  };

  return (
    <footer
      data-testid="chat-composer"
      className="shrink-0 px-2.5 pt-1.5 pb-2.5"
    >
      {composerError ? (
        <div
          role="alert"
          className="mb-2 flex items-start gap-2 rounded-[var(--radius-md)] border px-3 py-2 text-xs"
          style={{
            borderColor: "var(--border-crimson)",
            backgroundColor: "rgba(159, 18, 57, 0.16)",
            color: "var(--accent-crimson-soft)",
          }}
        >
          <AlertCircle
            className="mt-0.5 h-3.5 w-3.5 shrink-0"
            aria-hidden="true"
          />
          <span className="min-w-0 break-words">{composerError}</span>
        </div>
      ) : null}

      {attachmentError ? (
        <p
          role="alert"
          className="mb-2 rounded-[var(--radius-md)] border px-3 py-1.5 text-xs break-words"
          style={{
            borderColor: "var(--border-crimson)",
            backgroundColor: "rgba(159, 18, 57, 0.16)",
            color: "var(--accent-crimson-soft)",
          }}
        >
          {attachmentError}
        </p>
      ) : null}

      {!hasManifest ? (
        <p
          className="mb-2 px-1 text-[11px]"
          style={{ color: "var(--text-muted)" }}
        >
          Open or create a project before sending prompts to an agent.
        </p>
      ) : null}

      {referenceVideo ? (
        <div className="mb-2">
          <ReferenceVideoChip
            video={referenceVideo}
            projectRoot={projectRoot}
            onRemove={onRemoveReference}
          />
        </div>
      ) : null}

      <div
        className="min-w-0 rounded-[14px] border transition-colors focus-within:border-[var(--accent-crimson)]"
        style={{
          backgroundColor: "rgba(17, 17, 27, 0.78)",
          borderColor: "var(--border-subtle)",
          boxShadow: "inset 0 1px 0 rgba(205, 214, 244, 0.06)",
        }}
      >
        <div className="px-3 pt-2.5 pb-1.5">
          <textarea
            ref={textareaRef}
            value={prompt}
            onChange={(event) => onPromptChange(event.target.value)}
            onKeyDown={handleKeyDown}
            rows={2}
            aria-label="Prompt"
            placeholder={`Ask ${providerDisplayName} to edit your video…`}
            className="block max-h-[140px] w-full min-w-0 resize-none bg-transparent text-[12.5px] leading-[1.5] outline-none placeholder:text-[var(--text-muted)]"
            style={{ color: "var(--text-primary)" }}
          />
        </div>

        {/* Context toggles */}
        <div className="flex flex-wrap items-center gap-1 px-2.5 pb-2">
          <button
            type="button"
            aria-pressed={includePlayheadContext}
            onClick={onTogglePlayhead}
            title={`Include current playhead time (${currentTime.toFixed(2)}s)`}
            className={[
              "inline-flex h-6 items-center gap-1 rounded-full px-2 text-[10.5px] font-medium transition-all",
              includePlayheadContext
                ? "glass-pill-active"
                : "glass-pill text-[var(--text-muted)]",
            ].join(" ")}
          >
            <Clock className="h-3 w-3 shrink-0" aria-hidden="true" />
            Playhead
          </button>

          <button
            type="button"
            aria-pressed={includeSelectedClipContext}
            onClick={onToggleSelectedClip}
            title="Include selected clips in the agent prompt"
            className={[
              "inline-flex h-6 items-center gap-1 rounded-full px-2 text-[10.5px] font-medium transition-all",
              includeSelectedClipContext
                ? "glass-pill-active"
                : "glass-pill text-[var(--text-muted)]",
            ].join(" ")}
          >
            <MousePointer2 className="h-3 w-3 shrink-0" aria-hidden="true" />
            Selected Clip
          </button>

          <button
            type="button"
            aria-pressed={includeTemplatesContext}
            onClick={onToggleTemplates}
            title="Include template catalog in the agent prompt"
            className={[
              "inline-flex h-6 items-center gap-1 rounded-full px-2 text-[10.5px] font-medium transition-all",
              includeTemplatesContext
                ? "glass-pill-active"
                : "glass-pill text-[var(--text-muted)]",
            ].join(" ")}
          >
            <LayoutTemplate className="h-3 w-3 shrink-0" aria-hidden="true" />
            Templates
          </button>
        </div>

        {/* Bottom action row */}
        <div
          className="flex min-w-0 items-center justify-between gap-2 border-t px-2.5 py-1.5"
          style={{ borderColor: "var(--border-subtle)" }}
        >
          <button
            type="button"
            onClick={onAttachReference}
            disabled={extracting}
            aria-label="Attach Reference Video"
            title="Attach a reference video to match style, motion, and pacing"
            className={[
              "inline-flex h-7 items-center gap-1.5 rounded-[var(--radius-sm)] px-2 text-[11px] font-medium transition-all disabled:opacity-50",
              referenceVideo
                ? "glass-pill-active"
                : "glass-pill text-[var(--text-secondary)] hover:text-[var(--text-primary)]",
            ].join(" ")}
          >
            {extracting ? (
              <Loader2 className="h-3.5 w-3.5 animate-spin" aria-hidden="true" />
            ) : (
              <Paperclip className="h-3.5 w-3.5" aria-hidden="true" />
            )}
            <span>{referenceVideo ? "Ref attached" : "Ref Video"}</span>
          </button>

          <div className="flex shrink-0 items-center gap-1.5">
            {isRunning ? (
              <button
                type="button"
                onClick={onStop}
                disabled={stopping}
                aria-label="Stop agent run"
                className="glass-pill inline-flex h-7 items-center gap-1 rounded-full border-[var(--border-crimson)] px-2.5 text-[11px] font-semibold text-[var(--accent-crimson-soft)] hover:text-white disabled:opacity-50"
              >
                <Square
                  className="h-3 w-3 shrink-0 fill-current"
                  aria-hidden="true"
                />
                {stopping ? "Stopping…" : "Stop"}
              </button>
            ) : null}

            <button
              type="button"
              onClick={onSend}
              disabled={!canSend}
              aria-label="Send prompt"
              title="Send prompt (Enter)"
              className={[
                "inline-flex h-7 w-7 shrink-0 items-center justify-center rounded-full transition-all disabled:cursor-not-allowed disabled:opacity-40",
                canSend
                  ? "glass-cta"
                  : "bg-[var(--bg-surface)] text-[var(--text-muted)]",
              ].join(" ")}
            >
              <ArrowUp className="h-3.5 w-3.5 stroke-[2.5]" aria-hidden="true" />
            </button>
          </div>
        </div>
      </div>

      <p
        className="mt-1.5 mb-0 truncate px-1 text-center text-[10.5px]"
        style={{ color: "var(--text-muted)" }}
      >
        Enter to send · Shift+Enter newline · Drop video for reference
      </p>
    </footer>
  );
}

export default ChatComposer;
