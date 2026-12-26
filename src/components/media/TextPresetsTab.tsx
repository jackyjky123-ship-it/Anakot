import { Plus, Type } from "lucide-react";
import {
  useEditorStore,
  type TextPresetKind,
} from "../../store/useEditorStore";

export interface TextPresetsTabProps {
  onNotify?: (message: string) => void;
}

const TEXT_PRESETS: ReadonlyArray<{
  id: TextPresetKind;
  name: string;
  description: string;
  sample: string;
  previewClass: string;
  duration: string;
}> = [
  {
    id: "heading",
    name: "Heading",
    description: "Bold centered hero title for openings & chapter cards.",
    sample: "BIG TITLE",
    previewClass: "text-base font-extrabold tracking-tight text-white",
    duration: "4.0s",
  },
  {
    id: "caption",
    name: "Caption / Subtitle",
    description: "High-contrast bottom-third caption inside safe margins.",
    sample: "Clean readable subtitle",
    previewClass:
      "rounded bg-[#11111B]/90 px-2 py-0.5 text-[11px] font-bold text-white",
    duration: "3.5s",
  },
  {
    id: "lower_third",
    name: "Lower Third",
    description: "Left-aligned speaker name & role badge.",
    sample: "Alex Chen — Director",
    previewClass:
      "border-l-2 border-[#E11D48] bg-[#181825]/90 px-2 py-0.5 text-[11px] font-semibold text-[#CDD6F4]",
    duration: "4.5s",
  },
  {
    id: "callout",
    name: "Callout",
    description: "Crimson-accented highlight label for key metrics & points.",
    sample: "KEY TAKEAWAY",
    previewClass:
      "rounded border border-[#E11D48]/60 bg-[#9F1239]/30 px-2 py-0.5 text-[11px] font-bold text-[#F38BA8]",
    duration: "3.0s",
  },
];

export function TextPresetsTab({ onNotify }: TextPresetsTabProps) {
  const manifest = useEditorStore((s) => s.manifest);
  const currentTime = useEditorStore((s) => s.currentTime);
  const addTextPreset = useEditorStore((s) => s.addTextPreset);
  const setRightPanelTab = useEditorStore((s) => s.setRightPanelTab);

  const handleAddPreset = (preset: TextPresetKind, label: string) => {
    const clip = addTextPreset(preset);
    if (clip) {
      setRightPanelTab("inspector", { openPanel: true });
      onNotify?.(`Added ${label} text clip at ${currentTime.toFixed(1)}s`);
    }
  };

  return (
    <div
      data-testid="text-presets-tab"
      className="flex h-full min-h-0 flex-col overflow-y-auto p-2.5"
    >
      <div className="mb-2.5 flex items-center justify-between">
        <span
          className="text-[11px] font-semibold"
          style={{ color: "var(--text-secondary)" }}
        >
          Text Presets
        </span>
        <span
          className="text-[11px] tabular-nums"
          style={{ color: "var(--text-muted)" }}
        >
          @ {currentTime.toFixed(1)}s
        </span>
      </div>

      <div className="space-y-2">
        {TEXT_PRESETS.map((preset) => (
          <div
            key={preset.id}
            data-testid={`text-preset-${preset.id}`}
            className="glass-pill flex flex-col gap-2 rounded-[var(--radius-md)] p-2.5"
          >
            <div
              className="flex h-14 items-center justify-center rounded-[var(--radius-sm)] border px-2"
              style={{
                backgroundColor: "rgba(17, 17, 27, 0.78)",
                borderColor: "var(--border-subtle)",
              }}
            >
              <span className={preset.previewClass}>{preset.sample}</span>
            </div>

            <div className="flex items-start justify-between gap-2">
              <div className="min-w-0">
                <div className="flex items-center gap-1.5">
                  <Type
                    className="h-3.5 w-3.5 shrink-0"
                    style={{ color: "var(--accent-crimson-soft)" }}
                    aria-hidden="true"
                  />
                  <span
                    className="truncate text-xs font-semibold"
                    style={{ color: "var(--text-primary)" }}
                  >
                    {preset.name}
                  </span>
                  <span
                    className="text-[10px] tabular-nums"
                    style={{ color: "var(--text-muted)" }}
                  >
                    {preset.duration}
                  </span>
                </div>
                <p
                  className="mt-0.5 mb-0 text-[11px] leading-snug"
                  style={{ color: "var(--text-muted)" }}
                >
                  {preset.description}
                </p>
              </div>
              <button
                type="button"
                disabled={!manifest}
                aria-label={`Add ${preset.name}`}
                onClick={() => handleAddPreset(preset.id, preset.name)}
                className="glass-cta inline-flex h-7 shrink-0 items-center gap-1 rounded-[var(--radius-sm)] px-2 text-[11px] font-semibold disabled:opacity-40"
              >
                <Plus className="h-3 w-3" aria-hidden="true" />
                Add
              </button>
            </div>
          </div>
        ))}
      </div>
    </div>
  );
}

export default TextPresetsTab;
