import { useEffect, useRef, useState } from "react";
import {
  AlertCircle,
  Loader2,
  Mic,
  Monitor,
  Smartphone,
  Sparkles,
  Volume2,
  X,
} from "lucide-react";
import type { VideoFormat, VoiceoverMode } from "../../types/project";

export interface OnboardingPreferencesModalProps {
  open: boolean;
  initialVideoFormat?: VideoFormat | null;
  initialVoiceoverMode?: VoiceoverMode | null;
  triggerSource?: "footage" | "chat" | null;
  onSave: (prefs: {
    videoFormat: VideoFormat;
    voiceoverMode: VoiceoverMode;
  }) => void | Promise<void>;
  onDismiss: () => void;
}

export function OnboardingPreferencesModal({
  open,
  initialVideoFormat,
  initialVoiceoverMode,
  triggerSource,
  onSave,
  onDismiss,
}: OnboardingPreferencesModalProps) {
  const [videoFormat, setVideoFormat] = useState<VideoFormat>(
    initialVideoFormat ?? "16:9"
  );
  const [voiceoverMode, setVoiceoverMode] = useState<VoiceoverMode>(
    initialVoiceoverMode ?? "tts"
  );
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const format16x9Ref = useRef<HTMLButtonElement | null>(null);
  const format9x16Ref = useRef<HTMLButtonElement | null>(null);

  useEffect(() => {
    if (!open) return;
    const nextFormat = initialVideoFormat ?? "16:9";
    setVideoFormat(nextFormat);
    setVoiceoverMode(initialVoiceoverMode ?? "tts");
    setSaving(false);
    setError(null);
    const target =
      nextFormat === "9:16" ? format9x16Ref.current : format16x9Ref.current;
    target?.focus();
  }, [open, initialVideoFormat, initialVoiceoverMode]);

  useEffect(() => {
    if (!open || typeof window === "undefined") return;
    const handleKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape" && !saving) {
        event.preventDefault();
        event.stopPropagation();
        onDismiss();
      }
    };
    window.addEventListener("keydown", handleKeyDown);
    return () => window.removeEventListener("keydown", handleKeyDown);
  }, [open, saving, onDismiss]);

  if (!open) return null;

  const handleConfirm = async () => {
    if (saving) return;
    setSaving(true);
    setError(null);
    try {
      await onSave({ videoFormat, voiceoverMode });
    } catch (err) {
      setError(
        err instanceof Error
          ? err.message
          : typeof err === "string"
            ? err
            : "Could not save project preferences."
      );
      setSaving(false);
    }
  };

  return (
    <div
      data-testid="onboarding-preferences-backdrop"
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/75 p-4"
      onMouseDown={(event) => {
        if (event.target === event.currentTarget && !saving) {
          onDismiss();
        }
      }}
    >
      <div
        role="dialog"
        aria-modal="true"
        aria-label="Project Setup Preferences"
        data-testid="onboarding-preferences-modal"
        className="glass-popover flex w-full max-w-md flex-col overflow-hidden rounded-[var(--radius-md)]"
        style={{
          backgroundColor: "var(--bg-panel)",
          color: "var(--text-primary)",
        }}
      >
        <div
          className="flex items-center justify-between border-b px-4 py-3"
          style={{
            backgroundColor: "var(--bg-header)",
            borderColor: "var(--border-subtle)",
          }}
        >
          <div className="flex items-center gap-2">
            <Sparkles
              className="h-4 w-4"
              style={{ color: "var(--accent-crimson-soft)" }}
              aria-hidden="true"
            />
            <h2 className="m-0 text-[13.5px] font-semibold tracking-tight">
              Set up this project
            </h2>
          </div>
          <button
            type="button"
            onClick={onDismiss}
            disabled={saving}
            aria-label="Dismiss project setup"
            title="Dismiss (will ask again next time)"
            className="inline-flex h-7 w-7 items-center justify-center rounded-[var(--radius-sm)] border border-[var(--border-subtle)] bg-[var(--bg-surface)] text-[var(--text-secondary)] transition-colors hover:border-[var(--border-strong)] hover:bg-[var(--bg-elevated)] hover:text-[var(--text-primary)] disabled:opacity-50"
          >
            <X className="h-3.5 w-3.5" aria-hidden="true" />
          </button>
        </div>

        <div className="flex flex-col gap-4 p-4 text-xs">
          <p
            className="m-0 text-[12px] leading-relaxed"
            style={{ color: "var(--text-secondary)" }}
          >
            {triggerSource === "chat"
              ? "Choose your video format and voiceover preference before the AI co-editor starts working on this project."
              : "Choose your target video format and voiceover mode so the canvas and AI co-editor match your workflow."}
          </p>

          {/* 1. Video format */}
          <fieldset className="m-0 flex flex-col gap-2 border-0 p-0">
            <legend
              id="onboarding-format-label"
              className="mb-1 text-[11.5px] font-semibold"
              style={{ color: "var(--text-primary)" }}
            >
              1. Video format
            </legend>
            <div
              role="radiogroup"
              aria-labelledby="onboarding-format-label"
              className="grid grid-cols-2 gap-2"
            >
              <button
                ref={format16x9Ref}
                type="button"
                role="radio"
                aria-checked={videoFormat === "16:9"}
                data-testid="onboarding-format-16-9"
                onClick={() => setVideoFormat("16:9")}
                disabled={saving}
                className={[
                  "flex flex-col items-start gap-1 rounded-[var(--radius-md)] border p-3 text-left transition-colors",
                  videoFormat === "16:9"
                    ? "glass-pill-active"
                    : "glass-pill text-[var(--text-secondary)] hover:text-[var(--text-primary)]",
                ].join(" ")}
              >
                <div className="flex items-center gap-1.5 font-semibold text-[var(--text-primary)]">
                  <Monitor className="h-3.5 w-3.5" aria-hidden="true" />
                  <span>16:9 Landscape</span>
                </div>
                <span
                  className="font-mono text-[10.5px]"
                  style={{ color: "var(--text-muted)" }}
                >
                  1920 × 1080 · YouTube &amp; Desktop
                </span>
              </button>

              <button
                ref={format9x16Ref}
                type="button"
                role="radio"
                aria-checked={videoFormat === "9:16"}
                data-testid="onboarding-format-9-16"
                onClick={() => setVideoFormat("9:16")}
                disabled={saving}
                className={[
                  "flex flex-col items-start gap-1 rounded-[var(--radius-md)] border p-3 text-left transition-colors",
                  videoFormat === "9:16"
                    ? "glass-pill-active"
                    : "glass-pill text-[var(--text-secondary)] hover:text-[var(--text-primary)]",
                ].join(" ")}
              >
                <div className="flex items-center gap-1.5 font-semibold text-[var(--text-primary)]">
                  <Smartphone className="h-3.5 w-3.5" aria-hidden="true" />
                  <span>9:16 Vertical</span>
                </div>
                <span
                  className="font-mono text-[10.5px]"
                  style={{ color: "var(--text-muted)" }}
                >
                  1080 × 1920 · Shorts &amp; Reels
                </span>
              </button>
            </div>
          </fieldset>

          {/* 2. Voiceover preference */}
          <fieldset className="m-0 flex flex-col gap-2 border-0 p-0">
            <legend
              id="onboarding-voice-label"
              className="mb-1 text-[11.5px] font-semibold"
              style={{ color: "var(--text-primary)" }}
            >
              2. Voiceover mode
            </legend>
            <div
              role="radiogroup"
              aria-labelledby="onboarding-voice-label"
              className="grid grid-cols-2 gap-2"
            >
              <button
                type="button"
                role="radio"
                aria-checked={voiceoverMode === "tts"}
                data-testid="onboarding-voice-tts"
                onClick={() => setVoiceoverMode("tts")}
                disabled={saving}
                className={[
                  "flex flex-col items-start gap-1 rounded-[var(--radius-md)] border p-3 text-left transition-colors",
                  voiceoverMode === "tts"
                    ? "glass-pill-active"
                    : "glass-pill text-[var(--text-secondary)] hover:text-[var(--text-primary)]",
                ].join(" ")}
              >
                <div className="flex items-center gap-1.5 font-semibold text-[var(--text-primary)]">
                  <Volume2 className="h-3.5 w-3.5" aria-hidden="true" />
                  <span>Generated TTS</span>
                </div>
                <span
                  className="text-[10.5px]"
                  style={{ color: "var(--text-muted)" }}
                >
                  AI generates narration with Gemini TTS
                </span>
              </button>

              <button
                type="button"
                role="radio"
                aria-checked={voiceoverMode === "user"}
                data-testid="onboarding-voice-user"
                onClick={() => setVoiceoverMode("user")}
                disabled={saving}
                className={[
                  "flex flex-col items-start gap-1 rounded-[var(--radius-md)] border p-3 text-left transition-colors",
                  voiceoverMode === "user"
                    ? "glass-pill-active"
                    : "glass-pill text-[var(--text-secondary)] hover:text-[var(--text-primary)]",
                ].join(" ")}
              >
                <div className="flex items-center gap-1.5 font-semibold text-[var(--text-primary)]">
                  <Mic className="h-3.5 w-3.5" aria-hidden="true" />
                  <span>User Voiceover</span>
                </div>
                <span
                  className="text-[10.5px]"
                  style={{ color: "var(--text-muted)" }}
                >
                  I will record or import my own voice
                </span>
              </button>
            </div>
          </fieldset>

          {error ? (
            <div
              role="alert"
              className="flex items-start gap-2 rounded-[var(--radius-sm)] border px-2.5 py-2 text-xs"
              style={{
                borderColor: "var(--accent-danger)",
                backgroundColor:
                  "color-mix(in srgb, var(--accent-danger) 12%, var(--bg-surface))",
                color: "var(--text-primary)",
              }}
            >
              <AlertCircle
                className="mt-0.5 h-3.5 w-3.5 shrink-0"
                style={{ color: "var(--accent-danger)" }}
                aria-hidden="true"
              />
              <span className="min-w-0 break-words">{error}</span>
            </div>
          ) : null}
        </div>

        <div
          className="flex items-center justify-end gap-2 border-t px-4 py-3"
          style={{ borderColor: "var(--border-subtle)" }}
        >
          <button
            type="button"
            onClick={onDismiss}
            disabled={saving}
            className="glass-pill rounded-[var(--radius-sm)] px-3 py-1.5 text-xs font-medium text-[var(--text-secondary)] hover:text-[var(--text-primary)] disabled:opacity-50"
          >
            Later
          </button>
          <button
            type="button"
            onClick={() => void handleConfirm()}
            disabled={saving}
            data-testid="onboarding-save-btn"
            className="glass-cta inline-flex items-center gap-1.5 rounded-[var(--radius-sm)] px-3.5 py-1.5 text-xs font-semibold disabled:opacity-55"
          >
            {saving ? (
              <Loader2 className="h-3.5 w-3.5 animate-spin" aria-hidden="true" />
            ) : null}
            {saving ? "Saving…" : "Save Preferences"}
          </button>
        </div>
      </div>
    </div>
  );
}

export default OnboardingPreferencesModal;
