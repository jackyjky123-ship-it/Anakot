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
        className="studio-tab-bar flex shrink-0 items-stretch"
        style={{ height: "var(--panel-header-h)" }}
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
              className="studio-tab flex h-full flex-auto items-center justify-center gap-1 px-2 text-[11px] font-medium whitespace-nowrap"
            >
              <Icon className="h-3 w-3 shrink-0" aria-hidden="true" />
              <span className="leading-none">{tab.label}</span>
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
