import { useCallback, useEffect, useRef, useState } from "react";
import {
  AudioLines,
  CheckCircle2,
  KeyRound,
  Loader2,
  Mic,
  Play,
  ShieldCheck,
  Sparkles,
} from "lucide-react";
import { stripTypeOf } from "../../engine/sequencer";
import { ttsGetApiKeyStatus } from "../../lib/tauriBridge";
import { useEditorStore } from "../../store/useEditorStore";
import type { TtsApiKeyStatus } from "../../types/tts";

export const TTS_KEY_UPDATED_EVENT = "anakot:tts-key-updated";

export const AI_VOICEOVER_STARTER_PROMPT =
  "Generate a natural voiceover using Charon for my script and place it on the Voice track";

export interface VoiceTabProps {
  onOpenSpeech: () => void;
}

export function VoiceTab({ onOpenSpeech }: VoiceTabProps) {
  const manifest = useEditorStore((s) => s.manifest);
  const selectClip = useEditorStore((s) => s.selectClip);
  const setCurrentTime = useEditorStore((s) => s.setCurrentTime);
  const requestAiPrompt = useEditorStore((s) => s.requestAiPrompt);

  const [keyStatus, setKeyStatus] = useState<TtsApiKeyStatus | null>(null);
  const [checkingKey, setCheckingKey] = useState(true);
  const [keyCheckError, setKeyCheckError] = useState<string | null>(null);
  const requestSeqRef = useRef(0);
  const mountedRef = useRef(true);

  const refreshKeyStatus = useCallback(async () => {
    const seq = ++requestSeqRef.current;
    setCheckingKey(true);
    setKeyCheckError(null);
    try {
      const status = await ttsGetApiKeyStatus();
      if (!mountedRef.current || seq !== requestSeqRef.current) return;
      setKeyStatus({
        configured: Boolean(status?.configured),
        source: status?.source ?? "none",
      });
    } catch {
      if (!mountedRef.current || seq !== requestSeqRef.current) return;
      setKeyStatus(null);
      setKeyCheckError("Could not check Gemini TTS key status.");
    } finally {
      if (mountedRef.current && seq === requestSeqRef.current) {
        setCheckingKey(false);
      }
    }
  }, []);

  useEffect(() => {
    mountedRef.current = true;
    void refreshKeyStatus();

    const handleRefresh = () => {
      void refreshKeyStatus();
    };
    window.addEventListener("focus", handleRefresh);
    window.addEventListener(TTS_KEY_UPDATED_EVENT, handleRefresh);
    return () => {
      mountedRef.current = false;
      window.removeEventListener("focus", handleRefresh);
      window.removeEventListener(TTS_KEY_UPDATED_EVENT, handleRefresh);
    };
  }, [refreshKeyStatus]);

  const voiceClips = (manifest?.clips ?? []).filter(
    (clip) => stripTypeOf(clip) === "sound" || clip.kind === "voice"
  );

  const isConfigured = keyStatus?.configured === true;

  return (
    <div
      data-testid="voice-tab"
      className="flex h-full min-h-0 flex-col gap-3 overflow-y-auto p-2.5"
    >
      <div
        className="rounded-[var(--radius-md)] border p-3"
        style={{
          backgroundColor: "rgba(24, 24, 37, 0.72)",
          borderColor: "var(--border-subtle)",
        }}
      >
        <div className="flex items-center gap-2">
          <div
            className="flex h-8 w-8 shrink-0 items-center justify-center rounded-[var(--radius-sm)] border"
            style={{
              backgroundColor: "rgba(225, 29, 72, 0.16)",
              borderColor: "rgba(244, 63, 94, 0.40)",
              color: "var(--accent-crimson-soft)",
            }}
          >
            <Mic className="h-4 w-4" aria-hidden="true" />
          </div>
          <div className="min-w-0">
            <h3
              className="m-0 text-xs font-semibold"
              style={{ color: "var(--text-primary)" }}
            >
              AI Voiceover (Gemini TTS)
            </h3>
            <p
              className="mt-0.5 mb-0 text-[11px]"
              style={{ color: "var(--text-muted)" }}
            >
              Synthesize speech directly onto your Voice track.
            </p>
          </div>
        </div>

        <div
          data-testid="voice-tab-key-status"
          className="mt-3 rounded-[var(--radius-md)] border px-2.5 py-2"
          style={
            isConfigured
              ? {
                  backgroundColor: "rgba(166, 227, 161, 0.09)",
                  borderColor: "rgba(166, 227, 161, 0.32)",
                }
              : keyCheckError
                ? {
                    backgroundColor: "rgba(225, 29, 72, 0.10)",
                    borderColor: "rgba(244, 63, 94, 0.34)",
                  }
                : {
                    backgroundColor: "rgba(249, 226, 175, 0.08)",
                    borderColor: "rgba(249, 226, 175, 0.28)",
                  }
          }
        >
          {checkingKey && keyStatus === null ? (
            <div
              className="flex items-center gap-1.5 text-[11px]"
              style={{ color: "var(--text-secondary)" }}
            >
              <Loader2 className="h-3.5 w-3.5 shrink-0 animate-spin" aria-hidden="true" />
              <span>Checking Gemini TTS key status…</span>
            </div>
          ) : keyCheckError ? (
            <div role="alert" className="flex items-center justify-between gap-2 text-[11px]">
              <span style={{ color: "var(--accent-crimson-soft)" }}>
                {keyCheckError}
              </span>
              <button
                type="button"
                onClick={() => void refreshKeyStatus()}
                className="shrink-0 underline"
                style={{ color: "var(--text-primary)" }}
              >
                Retry
              </button>
            </div>
          ) : isConfigured ? (
            <div className="space-y-1">
              <div
                className="flex items-center gap-1.5 text-[11px] font-semibold"
                style={{ color: "var(--accent-success)" }}
              >
                <CheckCircle2 className="h-3.5 w-3.5 shrink-0" aria-hidden="true" />
                <span>Gemini TTS Ready — shared with AI Assistant</span>
              </div>
              <p
                className="m-0 flex items-start gap-1.5 text-[10px] leading-snug"
                style={{ color: "var(--text-secondary)" }}
              >
                <ShieldCheck
                  className="mt-0.5 h-3 w-3 shrink-0"
                  style={{ color: "var(--accent-success)" }}
                  aria-hidden="true"
                />
                <span>
                  Your API key stays encrypted/local and is never exposed to AI
                  prompts.
                </span>
              </p>
            </div>
          ) : (
            <div className="flex items-start gap-1.5 text-[11px] leading-snug">
              <KeyRound
                className="mt-0.5 h-3.5 w-3.5 shrink-0"
                style={{ color: "var(--accent-amber)" }}
                aria-hidden="true"
              />
              <span style={{ color: "var(--text-primary)" }}>
                Add your Gemini API key in Speech Settings to enable manual &amp;
                AI voiceovers.
              </span>
            </div>
          )}
        </div>

        <div className="mt-3 flex flex-col gap-2">
          <button
            type="button"
            onClick={onOpenSpeech}
            disabled={!manifest}
            className="glass-cta flex h-8 w-full items-center justify-center gap-1.5 rounded-[var(--radius-md)] px-3 text-xs font-semibold disabled:opacity-40"
          >
            <AudioLines className="h-3.5 w-3.5" aria-hidden="true" />
            Generate Speech (TTS)
          </button>

          <button
            type="button"
            onClick={() => requestAiPrompt(AI_VOICEOVER_STARTER_PROMPT)}
            disabled={!manifest}
            className="glass-pill flex h-8 w-full items-center justify-center gap-1.5 rounded-[var(--radius-md)] px-3 text-xs font-medium disabled:opacity-40"
            style={{
              borderColor: "rgba(244, 63, 94, 0.34)",
              color: "var(--text-primary)",
            }}
          >
            <Sparkles
              className="h-3.5 w-3.5 shrink-0"
              style={{ color: "var(--accent-crimson-soft)" }}
              aria-hidden="true"
            />
            Ask AI to Generate Voiceover
          </button>
        </div>
      </div>

      <div className="space-y-1.5">
        <div className="flex items-center justify-between px-0.5">
          <span
            className="text-[11px] font-semibold"
            style={{ color: "var(--text-secondary)" }}
          >
            Voice Clips on Timeline
          </span>
          <span
            className="text-[11px] tabular-nums"
            style={{ color: "var(--text-muted)" }}
          >
            {voiceClips.length}
          </span>
        </div>

        {voiceClips.length === 0 ? (
          <p
            className="rounded-[var(--radius-md)] border border-dashed px-3 py-5 text-center text-[11px]"
            style={{
              borderColor: "var(--border-subtle)",
              color: "var(--text-muted)",
            }}
          >
            No audio or voice clips on the timeline yet.
          </p>
        ) : (
          voiceClips.map((clip) => (
            <button
              key={clip.id}
              type="button"
              onClick={() => {
                selectClip(clip.id);
                setCurrentTime(clip.timelineStart);
              }}
              className="glass-pill flex w-full items-center justify-between gap-2 rounded-[var(--radius-md)] px-2.5 py-2 text-left"
            >
              <div className="min-w-0">
                <p
                  className="m-0 truncate text-xs font-medium"
                  style={{ color: "var(--text-primary)" }}
                >
                  {clip.name}
                </p>
                <p
                  className="mt-0.5 mb-0 text-[10px] tabular-nums"
                  style={{ color: "var(--text-muted)" }}
                >
                  {clip.timelineStart.toFixed(1)}s · {clip.duration.toFixed(1)}s
                </p>
              </div>
              <Play
                className="h-3.5 w-3.5 shrink-0"
                style={{ color: "var(--track-voice)" }}
                aria-hidden="true"
              />
            </button>
          ))
        )}
      </div>
    </div>
  );
}

export default VoiceTab;
