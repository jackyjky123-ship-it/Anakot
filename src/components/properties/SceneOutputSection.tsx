import { useState } from "react";
import {
  type ColorManagementSettings,
  type ColorViewTransform,
  type ProjectManifest,
} from "../../types/project";
import { useEditorStore } from "../../store/useEditorStore";
import { ScrubNumberInput } from "./ScrubNumberInput";
import {
  clamp,
  domId,
  ReadOnlyRow,
  Section,
  SelectRow,
  ToggleRow,
} from "./InspectorPrimitives";

export interface SceneOutputSectionProps {
  manifest: ProjectManifest;
  open?: boolean;
  onToggle?: () => void;
}

interface ResolutionPreset {
  label: string;
  width: number;
  height: number;
}

const RESOLUTION_PRESETS: readonly ResolutionPreset[] = [
  { label: "1920×1080", width: 1920, height: 1080 },
  { label: "1080×1920", width: 1080, height: 1920 },
  { label: "1080×1080", width: 1080, height: 1080 },
  { label: "3840×2160", width: 3840, height: 2160 },
];

const FPS_PRESETS: readonly number[] = [24, 25, 30, 60];

const VIEW_TRANSFORM_OPTIONS: readonly {
  value: ColorViewTransform;
  label: string;
}[] = [
  { value: "standard", label: "Standard" },
  { value: "agx", label: "AgX" },
  { value: "filmic", label: "Filmic" },
];

const DEFAULT_COLOR_MANAGEMENT: ColorManagementSettings = {
  viewTransform: "standard",
  exposure: 0,
  gamma: 1,
};

export function SceneOutputSection({
  manifest,
  open: controlledOpen,
  onToggle: controlledToggle,
}: SceneOutputSectionProps) {
  const [internalOpen, setInternalOpen] = useState(true);
  const [colorMgmtOpen, setColorMgmtOpen] = useState(true);

  const duration = useEditorStore((state) => state.duration);
  const updateSceneSettings = useEditorStore(
    (state) => state.updateSceneSettings
  );
  const setPreviewRange = useEditorStore((state) => state.setPreviewRange);
  const clearPreviewRange = useEditorStore((state) => state.clearPreviewRange);

  const isOpen = controlledOpen ?? internalOpen;
  const handleToggle =
    controlledToggle ?? (() => setInternalOpen((prev) => !prev));

  const fps =
    Number.isFinite(manifest.fps) && manifest.fps > 0 ? manifest.fps : 30;
  const startFrame = manifest.startFrame ?? 1;
  const derivedEndFrame = Math.max(
    startFrame,
    Math.round(Math.max(duration, 10) * fps)
  );
  const endFrame = manifest.endFrame ?? derivedEndFrame;

  const previewRange = manifest.previewRange;
  const previewEnabled = Boolean(previewRange?.enabled);
  const previewStart = previewRange?.start ?? startFrame;
  const previewEnd = previewRange?.end ?? endFrame;

  const colorManagement: ColorManagementSettings = {
    ...DEFAULT_COLOR_MANAGEMENT,
    ...(manifest.colorManagement ?? {}),
  };

  const markerCount = manifest.markers?.length ?? 0;

  const updateColorMgmt = (patch: Partial<ColorManagementSettings>) => {
    updateSceneSettings({
      colorManagement: {
        ...colorManagement,
        ...patch,
      },
    });
  };

  return (
    <div data-testid="sequencer-summary" className="space-y-1.5">
      <Section
        title="Scene / Output"
        hint={`${manifest.width}×${manifest.height} · ${fps} fps`}
        open={isOpen}
        onToggle={handleToggle}
      >
        <div className="space-y-1">
          <span className="block text-[11px] font-semibold uppercase tracking-wide text-[var(--text-muted)]">
            Format
          </span>

          <div
            role="group"
            aria-label="Resolution presets"
            className="grid grid-cols-2 gap-1"
          >
            {RESOLUTION_PRESETS.map((preset) => {
              const active =
                manifest.width === preset.width &&
                manifest.height === preset.height;
              return (
                <button
                  key={preset.label}
                  type="button"
                  aria-pressed={active}
                  onClick={() =>
                    updateSceneSettings({
                      width: preset.width,
                      height: preset.height,
                    })
                  }
                  className={[
                    "h-[22px] rounded-[4px] border font-mono text-[11px] font-medium transition-colors",
                    active
                      ? "border-[var(--accent-blue)] bg-[var(--accent-blue)] text-white"
                      : "border-[var(--border-subtle)] bg-[var(--bg-elevated)] text-[var(--text-secondary)] hover:text-[var(--text-primary)]",
                  ].join(" ")}
                >
                  {preset.label}
                </button>
              );
            })}
          </div>

          <ScrubNumberInput
            id={domId("scene-res-x", manifest.id)}
            label="Resolution X"
            labelWidthClass="w-[82px]"
            value={manifest.width}
            onChange={(next) =>
              updateSceneSettings({ width: Math.max(64, Math.round(next)) })
            }
            min={64}
            max={7680}
            step={2}
            precision={0}
            suffix="px"
          />

          <ScrubNumberInput
            id={domId("scene-res-y", manifest.id)}
            label="Resolution Y"
            labelWidthClass="w-[82px]"
            value={manifest.height}
            onChange={(next) =>
              updateSceneSettings({ height: Math.max(64, Math.round(next)) })
            }
            min={64}
            max={7680}
            step={2}
            precision={0}
            suffix="px"
          />

          <div className="flex min-w-0 items-center gap-2">
            <span className="w-[82px] shrink-0 text-right text-[11px] font-medium text-[var(--text-secondary)]">
              Frame Rate
            </span>
            <div
              role="group"
              aria-label="Frame rate presets"
              className="grid min-w-0 flex-1 grid-cols-4 gap-1"
            >
              {FPS_PRESETS.map((rate) => {
                const active = Math.abs(fps - rate) < 1e-3;
                return (
                  <button
                    key={rate}
                    type="button"
                    aria-label={`${rate} fps`}
                    aria-pressed={active}
                    onClick={() => updateSceneSettings({ fps: rate })}
                    className={[
                      "h-[22px] rounded-[4px] border font-mono text-[11px] font-medium transition-colors",
                      active
                        ? "border-[var(--accent-blue)] bg-[var(--accent-blue)] text-white"
                        : "border-[var(--border-subtle)] bg-[var(--bg-elevated)] text-[var(--text-secondary)] hover:text-[var(--text-primary)]",
                    ].join(" ")}
                  >
                    {rate}
                  </button>
                );
              })}
            </div>
          </div>
        </div>

        <div className="space-y-1 border-t border-[var(--border-subtle)] pt-1.5">
          <span className="block text-[11px] font-semibold uppercase tracking-wide text-[var(--text-muted)]">
            Frame Range
          </span>
          <ScrubNumberInput
            id={domId("scene-start-frame", manifest.id)}
            label="Start Frame"
            labelWidthClass="w-[82px]"
            value={startFrame}
            onChange={(next) =>
              updateSceneSettings({
                startFrame: Math.max(0, Math.floor(next)),
                // Pin the currently displayed end frame so the visible range
                // stays stable once the user starts editing it.
                endFrame: Math.max(
                  Math.max(0, Math.floor(next)),
                  endFrame
                ),
              })
            }
            min={0}
            max={Math.max(0, endFrame)}
            step={1}
            precision={0}
          />
          <ScrubNumberInput
            id={domId("scene-end-frame", manifest.id)}
            label="End Frame"
            labelWidthClass="w-[82px]"
            value={endFrame}
            onChange={(next) =>
              updateSceneSettings({
                endFrame: Math.max(startFrame, Math.floor(next)),
              })
            }
            min={startFrame}
            max={1000000}
            step={1}
            precision={0}
          />
        </div>

        <div className="space-y-1 border-t border-[var(--border-subtle)] pt-1.5">
          <span className="block text-[11px] font-semibold uppercase tracking-wide text-[var(--text-muted)]">
            Preview Range
          </span>
          <ToggleRow
            id={domId("scene-preview-range", manifest.id)}
            label="Preview Range"
            checked={previewEnabled}
            onChange={(checked) => {
              if (checked) {
                setPreviewRange(previewStart, Math.max(previewStart, previewEnd), true);
              } else {
                clearPreviewRange();
              }
            }}
          />
          {previewEnabled ? (
            <>
              <ScrubNumberInput
                id={domId("scene-preview-start", manifest.id)}
                label="Preview Start"
                labelWidthClass="w-[82px]"
                value={previewStart}
                onChange={(next) =>
                  setPreviewRange(
                    Math.max(0, Math.floor(next)),
                    Math.max(Math.floor(next), previewEnd),
                    true
                  )
                }
                min={0}
                step={1}
                precision={0}
              />
              <ScrubNumberInput
                id={domId("scene-preview-end", manifest.id)}
                label="Preview End"
                labelWidthClass="w-[82px]"
                value={previewEnd}
                onChange={(next) =>
                  setPreviewRange(
                    previewStart,
                    Math.max(previewStart, Math.floor(next)),
                    true
                  )
                }
                min={previewStart}
                step={1}
                precision={0}
              />
            </>
          ) : null}
        </div>

        <div className="space-y-1 border-t border-[var(--border-subtle)] pt-1.5">
          <span className="block text-[11px] font-semibold uppercase tracking-wide text-[var(--text-muted)]">
            Summary
          </span>
          <ReadOnlyRow
            label="Resolution"
            value={`${manifest.width}×${manifest.height} px`}
          />
          <ReadOnlyRow label="Frame Rate" value={`${fps} fps`} />
          <ReadOnlyRow
            label="Channels"
            value={String(manifest.tracks.length)}
          />
          <ReadOnlyRow label="Strips" value={String(manifest.clips.length)} />
          <ReadOnlyRow label="Markers" value={String(markerCount)} />
        </div>
      </Section>

      <Section
        title="Color Management"
        hint={colorManagement.viewTransform.toUpperCase()}
        open={colorMgmtOpen}
        onToggle={() => setColorMgmtOpen((prev) => !prev)}
      >
        <SelectRow
          id={domId("scene-view-transform", manifest.id)}
          label="View Transform"
          value={colorManagement.viewTransform}
          options={VIEW_TRANSFORM_OPTIONS}
          onChange={(value) =>
            updateColorMgmt({ viewTransform: value as ColorViewTransform })
          }
        />
        <ScrubNumberInput
          id={domId("scene-exposure", manifest.id)}
          label="Exposure"
          labelWidthClass="w-[82px]"
          value={colorManagement.exposure}
          onChange={(next) =>
            updateColorMgmt({ exposure: clamp(next, -10, 10) })
          }
          min={-10}
          max={10}
          step={0.1}
          precision={2}
        />
        <ScrubNumberInput
          id={domId("scene-gamma", manifest.id)}
          label="Gamma"
          labelWidthClass="w-[82px]"
          value={colorManagement.gamma}
          onChange={(next) =>
            updateColorMgmt({ gamma: clamp(next, 0.1, 5) })
          }
          min={0.1}
          max={5}
          step={0.05}
          precision={2}
        />
      </Section>
    </div>
  );
}

export default SceneOutputSection;
