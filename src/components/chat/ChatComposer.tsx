import {
  useEffect,
  useRef,
  type ChangeEvent as ReactChangeEvent,
  type ClipboardEvent as ReactClipboardEvent,
  type KeyboardEvent as ReactKeyboardEvent,
} from "react";
import {
  AlertCircle,
  ArrowUp,
  BoxSelect,
  Clock,
  ImagePlus,
  LayoutTemplate,
  Loader2,
  MousePointer2,
  Paperclip,
  Square,
  X,
} from "lucide-react";
import { convertFileSrc } from "../../lib/tauriBridge";
import {
  CHAT_IMAGE_MAX_COUNT,
  type ChatImageAttachment,
} from "../../types/agent";
import type { ReferenceVideoInfo, SelectedObjectRef } from "../../types/project";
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
  attachedImages?: readonly ChatImageAttachment[];
  imagePreviewUrls?: Readonly<Record<string, string>>;
  uploadingImages?: boolean;
  selectedObject?: SelectedObjectRef | null;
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
  onAddImages?: (files: File[]) => void;
  onRemoveImage?: (imageId: string) => void;
  onClearSelectedObject?: () => void;
  onSend: () => void;
  onStop: () => void;
}

function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return "";
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(0)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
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
  attachedImages = [],
  imagePreviewUrls = {},
  uploadingImages = false,
  selectedObject = null,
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
  onAddImages,
  onRemoveImage,
  onClearSelectedObject,
  onSend,
  onStop,
}: ChatComposerProps) {
  const textareaRef = useRef<HTMLTextAreaElement | null>(null);
  const imageInputRef = useRef<HTMLInputElement | null>(null);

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

  const handlePaste = (event: ReactClipboardEvent<HTMLTextAreaElement>) => {
    if (!onAddImages) return;
    const clipboardData = event.clipboardData;
    if (!clipboardData) return;
    const files: File[] = [];
    if (clipboardData.items && clipboardData.items.length > 0) {
      for (const item of Array.from(clipboardData.items)) {
        if (item.kind === "file" && item.type.startsWith("image/")) {
          const file = item.getAsFile();
          if (file) files.push(file);
        }
      }
    } else if (clipboardData.files && clipboardData.files.length > 0) {
      for (const file of Array.from(clipboardData.files)) {
        if (file.type.startsWith("image/")) {
          files.push(file);
        }
      }
    }
    if (files.length > 0) {
      event.preventDefault();
      onAddImages(files);
    }
  };

  const handleImageInputChange = (
    event: ReactChangeEvent<HTMLInputElement>
  ) => {
    const picked = Array.from(event.target.files ?? []);
    event.target.value = "";
    if (picked.length > 0 && onAddImages) {
      onAddImages(picked);
    }
  };

  const atImageLimit = attachedImages.length >= CHAT_IMAGE_MAX_COUNT;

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
            backgroundColor:
              "color-mix(in srgb, var(--accent-danger) 14%, var(--bg-surface))",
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
            backgroundColor:
              "color-mix(in srgb, var(--accent-danger) 14%, var(--bg-surface))",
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

      {selectedObject ? (
        <div className="mb-2 flex items-center">
          <div
            data-testid="selected-object-chip"
            className="inline-flex max-w-full items-center gap-1.5 rounded-[var(--radius-sm)] border px-2 py-1 text-[11px]"
            style={{
              backgroundColor: "var(--bg-surface)",
              borderColor: "var(--border-crimson)",
              color: "var(--text-primary)",
            }}
            title={
              selectedObject.motionModule
                ? `${selectedObject.name} (${selectedObject.motionModule})`
                : `${selectedObject.name} (${selectedObject.clipId})`
            }
          >
            <BoxSelect
              className="h-3.5 w-3.5 shrink-0"
              style={{ color: "var(--accent-crimson-soft)" }}
              aria-hidden="true"
            />
            <span className="min-w-0 truncate font-medium">
              Object: {selectedObject.name} ·{" "}
              <span className="font-mono text-[10.5px]">
                {selectedObject.clipId}
              </span>{" "}
              ({selectedObject.stripType})
            </span>
            {onClearSelectedObject ? (
              <button
                type="button"
                onClick={onClearSelectedObject}
                aria-label="Clear selected object"
                title="Remove selected object target"
                className="inline-flex h-4 w-4 shrink-0 items-center justify-center rounded-[2px] text-[var(--text-muted)] transition-colors hover:bg-[var(--bg-elevated)] hover:text-[var(--text-primary)]"
              >
                <X className="h-3 w-3" aria-hidden="true" />
              </button>
            ) : null}
          </div>
        </div>
      ) : null}

      {attachedImages.length > 0 ? (
        <div
          data-testid="chat-pending-images"
          className="mb-2 flex flex-wrap items-center gap-1.5"
        >
          {attachedImages.map((img) => {
            const thumbSrc =
              imagePreviewUrls[img.id] ||
              convertFileSrc(img.absolutePath || img.relativePath);
            return (
              <div
                key={img.id}
                data-testid={`pending-image-${img.id}`}
                className="flex max-w-[160px] items-center gap-1.5 rounded-[var(--radius-sm)] border p-1 pr-1.5 text-[10.5px]"
                style={{
                  backgroundColor: "var(--bg-surface)",
                  borderColor: "var(--border-strong)",
                  color: "var(--text-primary)",
                }}
              >
                {thumbSrc ? (
                  <img
                    src={thumbSrc}
                    alt={img.fileName}
                    className="h-7 w-7 shrink-0 rounded-[2px] object-cover"
                    style={{ backgroundColor: "var(--bg-sunken)" }}
                  />
                ) : null}
                <div className="min-w-0 flex-1">
                  <div className="truncate font-medium" title={img.fileName}>
                    {img.fileName}
                  </div>
                  <div
                    className="font-mono text-[9.5px]"
                    style={{ color: "var(--text-muted)" }}
                  >
                    {formatBytes(img.sizeBytes)}
                  </div>
                </div>
                {onRemoveImage ? (
                  <button
                    type="button"
                    onClick={() => onRemoveImage(img.id)}
                    aria-label={`Remove ${img.fileName}`}
                    title={`Remove ${img.fileName}`}
                    className="inline-flex h-4 w-4 shrink-0 items-center justify-center rounded-[2px] text-[var(--text-muted)] transition-colors hover:bg-[var(--bg-elevated)] hover:text-[var(--text-primary)]"
                  >
                    <X className="h-3 w-3" aria-hidden="true" />
                  </button>
                ) : null}
              </div>
            );
          })}
        </div>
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
        className="min-w-0 rounded-[var(--radius-md)] border transition-colors focus-within:border-[var(--accent-crimson)]"
        style={{
          backgroundColor: "var(--bg-sunken)",
          borderColor: "var(--border-subtle)",
        }}
      >
        <div className="px-3 pt-2.5 pb-1.5">
          <textarea
            ref={textareaRef}
            value={prompt}
            onChange={(event) => onPromptChange(event.target.value)}
            onKeyDown={handleKeyDown}
            onPaste={handlePaste}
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
          <div className="flex min-w-0 flex-wrap items-center gap-1.5">
            <input
              ref={imageInputRef}
              type="file"
              multiple
              accept="image/png,image/jpeg,image/webp,image/gif,image/*"
              aria-label="Upload images"
              data-testid="chat-image-input"
              onChange={handleImageInputChange}
              className="hidden"
            />
            <button
              type="button"
              onClick={() => imageInputRef.current?.click()}
              disabled={uploadingImages || atImageLimit || !hasManifest}
              aria-label="Attach images"
              title={
                atImageLimit
                  ? `Maximum ${CHAT_IMAGE_MAX_COUNT} images attached`
                  : `Attach images (up to ${CHAT_IMAGE_MAX_COUNT}, max 10 MB each)`
              }
              className={[
                "inline-flex h-7 items-center gap-1.5 rounded-[var(--radius-sm)] px-2 text-[11px] font-medium transition-all disabled:opacity-50",
                attachedImages.length > 0
                  ? "glass-pill-active"
                  : "glass-pill text-[var(--text-secondary)] hover:text-[var(--text-primary)]",
              ].join(" ")}
            >
              {uploadingImages ? (
                <Loader2
                  className="h-3.5 w-3.5 animate-spin"
                  aria-hidden="true"
                />
              ) : (
                <ImagePlus className="h-3.5 w-3.5" aria-hidden="true" />
              )}
              <span>
                {uploadingImages
                  ? "Uploading…"
                  : attachedImages.length > 0
                    ? `Images (${attachedImages.length}/${CHAT_IMAGE_MAX_COUNT})`
                    : "Image"}
              </span>
            </button>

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
                <Loader2
                  className="h-3.5 w-3.5 animate-spin"
                  aria-hidden="true"
                />
              ) : (
                <Paperclip className="h-3.5 w-3.5" aria-hidden="true" />
              )}
              <span>{referenceVideo ? "Ref attached" : "Ref Video"}</span>
            </button>
          </div>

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
        Enter to send · Shift+Enter newline · Paste/drop images or video
      </p>
    </footer>
  );
}

export default ChatComposer;
