import { useState } from "react";
import { RefreshCw } from "lucide-react";
import { ScrubNumberInput } from "./ScrubNumberInput";
import {
  clamp,
  Section,
  SelectRow,
  ToggleRow,
} from "./InspectorPrimitives";

type ProxyStorage = "per_strip" | "project";
type TimecodeIndex = "none" | "record_run" | "record_run_no_gaps";
type ProxyResolutionKey = "25" | "50" | "75" | "100";

const PROXY_RESOLUTIONS: readonly ProxyResolutionKey[] = [
  "25",
  "50",
  "75",
  "100",
];

const TIMECODE_OPTIONS = [
  { value: "none", label: "None" },
  { value: "record_run", label: "Record Run" },
  { value: "record_run_no_gaps", label: "Record Run No Gaps" },
] as const;

export interface ProxyCacheTabProps {
  clipName?: string;
}

export function ProxyCacheTab({ clipName }: ProxyCacheTabProps) {
  const [proxyOpen, setProxyOpen] = useState(true);
  const [cacheOpen, setCacheOpen] = useState(true);

  const [storage, setStorage] = useState<ProxyStorage>("per_strip");
  const [resolutions, setResolutions] = useState<
    Record<ProxyResolutionKey, boolean>
  >({
    "25": true,
    "50": false,
    "75": false,
    "100": false,
  });
  const [quality, setQuality] = useState(90);
  const [overwrite, setOverwrite] = useState(false);
  const [timecode, setTimecode] = useState<TimecodeIndex>("record_run");

  const [useDiskCache, setUseDiskCache] = useState(false);
  const [cacheRaw, setCacheRaw] = useState(true);
  const [cachePreprocessed, setCachePreprocessed] = useState(false);
  const [cacheComposite, setCacheComposite] = useState(false);
  const [cacheFinal, setCacheFinal] = useState(true);
  const [rebuildNotice, setRebuildNotice] = useState<string | null>(null);

  const toggleRes = (res: ProxyResolutionKey) => {
    setResolutions((prev) => ({ ...prev, [res]: !prev[res] }));
  };

  return (
    <div data-testid="proxy-cache-tab" className="space-y-1.5">
      <Section
        title="Strip Proxy & Timecode"
        hint={clipName}
        open={proxyOpen}
        onToggle={() => setProxyOpen((prev) => !prev)}
      >
        <div className="flex min-w-0 items-center gap-2">
          <span className="w-[82px] shrink-0 text-right text-[11px] font-medium text-[var(--text-secondary)]">
            Storage
          </span>
          <div
            role="group"
            aria-label="Proxy storage"
            className="grid min-w-0 flex-1 grid-cols-2 gap-1"
          >
            {(
              [
                { value: "per_strip", label: "Per Strip" },
                { value: "project", label: "Project" },
              ] as const
            ).map((option) => {
              const active = storage === option.value;
              return (
                <button
                  key={option.value}
                  type="button"
                  aria-pressed={active}
                  onClick={() => setStorage(option.value)}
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

        <div className="flex min-w-0 items-start gap-2 pt-0.5">
          <span className="w-[82px] shrink-0 pt-0.5 text-right text-[11px] font-medium text-[var(--text-secondary)]">
            Resolution
          </span>
          <div
            role="group"
            aria-label="Proxy resolutions"
            className="grid min-w-0 flex-1 grid-cols-2 gap-1"
          >
            {PROXY_RESOLUTIONS.map((res) => (
              <label
                key={res}
                className="flex cursor-pointer items-center gap-1.5 rounded-[4px] border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-2 py-1 text-[11px] text-[var(--text-primary)]"
              >
                <input
                  type="checkbox"
                  aria-label={`Proxy ${res}%`}
                  checked={resolutions[res]}
                  onChange={() => toggleRes(res)}
                  className="h-3 w-3 shrink-0 accent-[var(--accent-blue)]"
                />
                <span className="font-mono text-[11px]">{res}%</span>
              </label>
            ))}
          </div>
        </div>

        <ScrubNumberInput
          label="Quality"
          labelWidthClass="w-[82px]"
          value={quality}
          onChange={(next) => setQuality(clamp(Math.round(next), 1, 100))}
          min={1}
          max={100}
          step={1}
          precision={0}
          suffix="%"
        />

        <ToggleRow
          id="proxy-overwrite"
          label="Overwrite"
          checked={overwrite}
          onChange={setOverwrite}
        />

        <SelectRow
          id="proxy-timecode"
          label="Timecode"
          value={timecode}
          options={TIMECODE_OPTIONS}
          onChange={(value) => setTimecode(value as TimecodeIndex)}
        />

        <div className="pt-1">
          <button
            type="button"
            onClick={() => {
              const selectedRes = PROXY_RESOLUTIONS.filter(
                (key) => resolutions[key]
              );
              setRebuildNotice(
                selectedRes.length > 0
                  ? `Queued ${selectedRes.map((r) => `${r}%`).join(", ")} proxy build (${quality}% JPEG)`
                  : "Select at least one proxy resolution"
              );
            }}
            className="flex h-7 w-full items-center justify-center gap-1.5 rounded-[4px] border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-2 text-[11px] font-medium text-[var(--text-primary)] transition-colors hover:border-[var(--accent-blue)] hover:bg-[var(--bg-surface)]"
          >
            <RefreshCw size={12} aria-hidden="true" />
            <span>Rebuild Proxy and Timecode</span>
          </button>
          {rebuildNotice ? (
            <p
              role="status"
              className="mt-1 text-[11px] text-[var(--text-muted)]"
            >
              {rebuildNotice}
            </p>
          ) : null}
        </div>
      </Section>

      <Section
        title="Cache Settings"
        open={cacheOpen}
        onToggle={() => setCacheOpen((prev) => !prev)}
      >
        <ToggleRow
          id="cache-disk"
          label="Use Disk Cache"
          checked={useDiskCache}
          onChange={setUseDiskCache}
        />
        <div className="space-y-1 border-t border-[var(--border-subtle)] pt-1.5">
          <span className="block text-[11px] font-semibold uppercase tracking-wide text-[var(--text-muted)]">
            Cache Layers
          </span>
          <ToggleRow
            id="cache-raw"
            label="Raw"
            checked={cacheRaw}
            onChange={setCacheRaw}
          />
          <ToggleRow
            id="cache-preprocessed"
            label="Preprocessed"
            checked={cachePreprocessed}
            onChange={setCachePreprocessed}
          />
          <ToggleRow
            id="cache-composite"
            label="Composite"
            checked={cacheComposite}
            onChange={setCacheComposite}
          />
          <ToggleRow
            id="cache-final"
            label="Final"
            checked={cacheFinal}
            onChange={setCacheFinal}
          />
        </div>
      </Section>
    </div>
  );
}

export default ProxyCacheTab;
