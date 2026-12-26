import { AudioLines, Mic, Play } from "lucide-react";
import { stripTypeOf } from "../../engine/sequencer";
import { useEditorStore } from "../../store/useEditorStore";

export interface VoiceTabProps {
  onOpenSpeech: () => void;
}

export function VoiceTab({ onOpenSpeech }: VoiceTabProps) {
  const manifest = useEditorStore((s) => s.manifest);
  const selectClip = useEditorStore((s) => s.selectClip);
  const setCurrentTime = useEditorStore((s) => s.setCurrentTime);

  const voiceClips = (manifest?.clips ?? []).filter(
    (clip) => stripTypeOf(clip) === "sound" || clip.kind === "voice"
  );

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

        <button
          type="button"
          onClick={onOpenSpeech}
          disabled={!manifest}
          className="glass-cta mt-3 flex h-8 w-full items-center justify-center gap-1.5 rounded-[var(--radius-md)] px-3 text-xs font-semibold disabled:opacity-40"
        >
          <AudioLines className="h-3.5 w-3.5" aria-hidden="true" />
          Generate Speech (TTS)
        </button>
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
