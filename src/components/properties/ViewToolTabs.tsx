import { useState } from "react";
import {
  TOOL_MODES,
  type OverlapMode,
  type ToolMode,
  type WaveformDisplayMode,
} from "../../types/project";
import { useEditorStore } from "../../store/useEditorStore";
import { Section, SelectRow, ToggleRow } from "./InspectorPrimitives";

const WAVEFORM_OPTIONS: readonly {
  value: WaveformDisplayMode;
  label: string;
}[] = [
  { value: "strip", label: "Use Strip Option" },
  { value: "on", label: "Waveforms On" },
  { value: "off", label: "Waveforms Off" },
];

const OVERLAP_OPTIONS: readonly { value: OverlapMode; label: string }[] = [
  { value: "expand", label: "Expand" },
  { value: "shuffle", label: "Shuffle" },
  { value: "overwrite", label: "Overwrite" },
];

const TOOL_LABELS: Record<ToolMode, string> = {
  select: "Select",
  box_select: "Box Select",
  cursor: "2D Cursor",
  move: "Move",
  rotate: "Rotate",
  scale: "Scale",
  transform: "Transform",
  blade: "Blade",
  split: "Split",
};

export function ViewTab() {
  const [seqOpen, setSeqOpen] = useState(true);
  const [previewOpen, setPreviewOpen] = useState(true);

  const sequencerOverlays = useEditorStore((state) => state.sequencerOverlays);
  const setSequencerOverlay = useEditorStore(
    (state) => state.setSequencerOverlay
  );
  const previewOverlays = useEditorStore((state) => state.previewOverlays);
  const setPreviewOverlay = useEditorStore((state) => state.setPreviewOverlay);

  return (
    <div data-testid="view-tab" className="space-y-1.5">
      <Section
        title="Sequencer Overlays"
        open={seqOpen}
        onToggle={() => setSeqOpen((prev) => !prev)}
      >
        <ToggleRow
          id="view-show-seconds"
          label="Show Seconds"
          checked={sequencerOverlays.showSeconds}
          onChange={(checked) => setSequencerOverlay("showSeconds", checked)}
        />
        <SelectRow
          id="view-waveforms"
          label="Waveforms"
          value={sequencerOverlays.showWaveforms}
          options={WAVEFORM_OPTIONS}
          onChange={(value) =>
            setSequencerOverlay("showWaveforms", value as WaveformDisplayMode)
          }
        />
        <ToggleRow
          id="view-half-waveforms"
          label="Half Waveforms"
          checked={sequencerOverlays.halfWaveforms}
          onChange={(checked) => setSequencerOverlay("halfWaveforms", checked)}
        />
        <ToggleRow
          id="view-thumbnails"
          label="Thumbnails"
          checked={sequencerOverlays.showThumbnails}
          onChange={(checked) => setSequencerOverlay("showThumbnails", checked)}
        />
        <ToggleRow
          id="view-fcurves"
          label="F-Curves"
          checked={sequencerOverlays.showFcurves}
          onChange={(checked) => setSequencerOverlay("showFcurves", checked)}
        />
        <ToggleRow
          id="view-offsets"
          label="Offsets"
          checked={sequencerOverlays.showOffsets}
          onChange={(checked) => setSequencerOverlay("showOffsets", checked)}
        />
        <ToggleRow
          id="view-grid"
          label="Grid"
          checked={sequencerOverlays.showGrid}
          onChange={(checked) => setSequencerOverlay("showGrid", checked)}
        />
        <ToggleRow
          id="view-color-tags"
          label="Color Tags"
          checked={sequencerOverlays.showColorTags}
          onChange={(checked) => setSequencerOverlay("showColorTags", checked)}
        />
        <div className="space-y-1 border-t border-[var(--border-subtle)] pt-1.5">
          <span className="block text-[11px] font-semibold uppercase tracking-wide text-[var(--text-muted)]">
            Strip Labels
          </span>
          <ToggleRow
            id="view-strip-name"
            label="Strip Name"
            checked={sequencerOverlays.showStripName}
            onChange={(checked) =>
              setSequencerOverlay("showStripName", checked)
            }
          />
          <ToggleRow
            id="view-strip-source"
            label="Strip Source"
            checked={sequencerOverlays.showStripSource}
            onChange={(checked) =>
              setSequencerOverlay("showStripSource", checked)
            }
          />
          <ToggleRow
            id="view-strip-duration"
            label="Duration"
            checked={sequencerOverlays.showStripDuration}
            onChange={(checked) =>
              setSequencerOverlay("showStripDuration", checked)
            }
          />
        </div>
      </Section>

      <Section
        title="Preview Overlays"
        open={previewOpen}
        onToggle={() => setPreviewOpen((prev) => !prev)}
      >
        <ToggleRow
          id="preview-overlays-enabled"
          label="Show Overlays"
          checked={previewOverlays.enabled}
          onChange={(checked) => setPreviewOverlay("enabled", checked)}
        />
        <ToggleRow
          id="preview-safe-areas"
          label="Safe Areas"
          checked={previewOverlays.safeAreas}
          disabled={!previewOverlays.enabled}
          onChange={(checked) => setPreviewOverlay("safeAreas", checked)}
        />
        <ToggleRow
          id="preview-outline"
          label="Outline"
          checked={previewOverlays.outline}
          disabled={!previewOverlays.enabled}
          onChange={(checked) => setPreviewOverlay("outline", checked)}
        />
        <ToggleRow
          id="preview-metadata"
          label="Metadata"
          checked={previewOverlays.metadata}
          disabled={!previewOverlays.enabled}
          onChange={(checked) => setPreviewOverlay("metadata", checked)}
        />
        <ToggleRow
          id="preview-cursor"
          label="2D Cursor"
          checked={previewOverlays.cursor}
          disabled={!previewOverlays.enabled}
          onChange={(checked) => setPreviewOverlay("cursor", checked)}
        />
        <ToggleRow
          id="preview-annotations"
          label="Annotations"
          checked={previewOverlays.annotations}
          disabled={!previewOverlays.enabled}
          onChange={(checked) => setPreviewOverlay("annotations", checked)}
        />
      </Section>
    </div>
  );
}

export function ToolTab() {
  const [toolOpen, setToolOpen] = useState(true);
  const [snapOpen, setSnapOpen] = useState(true);
  const [keyingOpen, setKeyingOpen] = useState(true);

  const toolMode = useEditorStore((state) => state.toolMode);
  const setToolMode = useEditorStore((state) => state.setToolMode);
  const overlapMode = useEditorStore((state) => state.overlapMode);
  const setOverlapMode = useEditorStore((state) => state.setOverlapMode);
  const magnetEnabled = useEditorStore((state) => state.magnetEnabled);
  const toggleMagnet = useEditorStore((state) => state.toggleMagnet);
  const snapSettings = useEditorStore((state) => state.snapSettings);
  const setSnapSetting = useEditorStore((state) => state.setSnapSetting);
  const autoKeying = useEditorStore((state) => state.autoKeying);
  const setAutoKeying = useEditorStore((state) => state.setAutoKeying);

  const toolOptions = TOOL_MODES.map((mode) => ({
    value: mode,
    label: TOOL_LABELS[mode],
  }));

  return (
    <div data-testid="tool-tab" className="space-y-1.5">
      <Section
        title="Active Tool"
        hint={TOOL_LABELS[toolMode]}
        open={toolOpen}
        onToggle={() => setToolOpen((prev) => !prev)}
      >
        <SelectRow
          id="tool-active-mode"
          label="Tool"
          value={toolMode}
          options={toolOptions}
          onChange={(value) => setToolMode(value as ToolMode)}
        />

        <div className="flex min-w-0 items-center gap-2">
          <span className="w-[82px] shrink-0 text-right text-[11px] font-medium text-[var(--text-secondary)]">
            Overlap Mode
          </span>
          <div
            role="group"
            aria-label="Overlap mode"
            className="grid min-w-0 flex-1 grid-cols-3 gap-1"
          >
            {OVERLAP_OPTIONS.map((option) => {
              const active = overlapMode === option.value;
              return (
                <button
                  key={option.value}
                  type="button"
                  aria-pressed={active}
                  onClick={() => setOverlapMode(option.value)}
                  className={[
                    "h-[22px] rounded-[4px] border text-[11px] font-medium transition-colors",
                    active
                      ? "border-[var(--accent-blue)] bg-[var(--accent-blue)] text-white"
                      : "border-[var(--border-subtle)] bg-[var(--bg-elevated)] text-[var(--text-secondary)] hover:text-[var(--text-primary)]",
                  ].join(" ")}
                >
                  {option.label}
                </button>
              );
            })}
          </div>
        </div>
      </Section>

      <Section
        title="Snapping"
        hint={magnetEnabled ? "On" : "Off"}
        open={snapOpen}
        onToggle={() => setSnapOpen((prev) => !prev)}
      >
        <ToggleRow
          id="tool-snap-enabled"
          label="Snap Enabled"
          checked={magnetEnabled}
          onChange={(checked) => toggleMagnet(checked)}
        />
        <ToggleRow
          id="tool-snap-markers"
          label="Markers"
          checked={snapSettings.snapToMarkers}
          onChange={(checked) => setSnapSetting("snapToMarkers", checked)}
        />
        <ToggleRow
          id="tool-snap-playhead"
          label="Current Frame"
          checked={snapSettings.snapToCurrentFrame}
          onChange={(checked) => setSnapSetting("snapToCurrentFrame", checked)}
        />
        <ToggleRow
          id="tool-snap-frame-range"
          label="Frame Range"
          checked={snapSettings.snapToFrameRange}
          onChange={(checked) => setSnapSetting("snapToFrameRange", checked)}
        />
        <ToggleRow
          id="tool-snap-all-channels"
          label="All Channels"
          checked={snapSettings.allChannels}
          onChange={(checked) => setSnapSetting("allChannels", checked)}
        />
        <ToggleRow
          id="tool-snap-ignore-muted"
          label="Ignore Muted"
          checked={snapSettings.ignoreMuted}
          onChange={(checked) => setSnapSetting("ignoreMuted", checked)}
        />
        <ToggleRow
          id="tool-snap-ignore-sound"
          label="Ignore Sound"
          checked={snapSettings.ignoreSound}
          onChange={(checked) => setSnapSetting("ignoreSound", checked)}
        />
      </Section>

      <Section
        title="Keying"
        hint={autoKeying ? "Auto" : "Manual"}
        open={keyingOpen}
        onToggle={() => setKeyingOpen((prev) => !prev)}
      >
        <ToggleRow
          id="tool-auto-keying"
          label="Auto Keying"
          checked={autoKeying}
          onChange={setAutoKeying}
        />
      </Section>
    </div>
  );
}
