import { useState, type KeyboardEvent as ReactKeyboardEvent } from "react";
import { Film, LayoutTemplate, Mic, Type } from "lucide-react";
import { MediaBinTab } from "./MediaBinTab";
import { TextPresetsTab } from "./TextPresetsTab";
import { TemplatesTab } from "./TemplatesTab";
import { VoiceTab } from "./VoiceTab";

export type AssetsTabId = "media" | "text" | "templates" | "voice";

export interface LeftAssetsRailProps {
  onOpenSpeech: () => void;
  onNotify?: (message: string, isError?: boolean) => void;
  defaultTab?: AssetsTabId;
  className?: string;
}

const TABS: ReadonlyArray<{
  id: AssetsTabId;
  label: string;
  icon: typeof Film;
}> = [
  { id: "media", label: "Media", icon: Film },
  { id: "text", label: "Text", icon: Type },
  { id: "templates", label: "Templates", icon: LayoutTemplate },
  { id: "voice", label: "Voice", icon: Mic },
];

export function LeftAssetsRail({
  onOpenSpeech,
  onNotify,
  defaultTab = "media",
  className = "",
}: LeftAssetsRailProps) {
  const [activeTab, setActiveTab] = useState<AssetsTabId>(defaultTab);

  const handleTabKeyDown = (event: ReactKeyboardEvent<HTMLDivElement>) => {
    const tabs = Array.from(
      event.currentTarget.querySelectorAll<HTMLButtonElement>('[role="tab"]')
    );
    const currentIndex = tabs.indexOf(
      document.activeElement as HTMLButtonElement
    );
    if (currentIndex < 0) return;

    let nextIndex = currentIndex;
    if (event.key === "ArrowRight") nextIndex = (currentIndex + 1) % tabs.length;
    else if (event.key === "ArrowLeft")
      nextIndex = (currentIndex - 1 + tabs.length) % tabs.length;
    else if (event.key === "Home") nextIndex = 0;
    else if (event.key === "End") nextIndex = tabs.length - 1;
    else return;

    event.preventDefault();
    tabs[nextIndex]?.focus();
    tabs[nextIndex]?.click();
  };

  return (
    <div
      data-testid="left-assets-rail"
      className={`flex h-full min-h-0 flex-col overflow-hidden ${className}`}
    >
      <div
        role="tablist"
        aria-label="Asset browser"
        onKeyDown={handleTabKeyDown}
        className="glass-header grid shrink-0 grid-cols-4 gap-1 p-1.5"
      >
        {TABS.map((tab) => {
          const Icon = tab.icon;
          const active = activeTab === tab.id;
          return (
            <button
              key={tab.id}
              type="button"
              role="tab"
              id={`assets-tab-${tab.id}`}
              aria-selected={active}
              aria-controls={`assets-panel-${tab.id}`}
              tabIndex={active ? 0 : -1}
              onClick={() => setActiveTab(tab.id)}
              className={[
                "flex h-7 flex-col items-center justify-center gap-0.5 rounded-[var(--radius-sm)] px-1 text-[10px] font-semibold transition-all",
                active
                  ? "glass-pill-active"
                  : "text-[var(--text-secondary)] hover:bg-[var(--bg-surface)] hover:text-[var(--text-primary)]",
              ].join(" ")}
            >
              <Icon className="h-3.5 w-3.5 shrink-0" aria-hidden="true" />
              <span className="truncate leading-none">{tab.label}</span>
            </button>
          );
        })}
      </div>

      <div
        role="tabpanel"
        id={`assets-panel-${activeTab}`}
        aria-labelledby={`assets-tab-${activeTab}`}
        className="min-h-0 flex-1 overflow-hidden"
      >
        {activeTab === "media" ? <MediaBinTab onNotify={onNotify} /> : null}
        {activeTab === "text" ? <TextPresetsTab onNotify={onNotify} /> : null}
        {activeTab === "templates" ? (
          <TemplatesTab onNotify={onNotify} />
        ) : null}
        {activeTab === "voice" ? (
          <VoiceTab onOpenSpeech={onOpenSpeech} />
        ) : null}
      </div>
    </div>
  );
}

export default LeftAssetsRail;
