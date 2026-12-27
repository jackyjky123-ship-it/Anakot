import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { OnboardingPreferencesModal } from "../chat/OnboardingPreferencesModal";
import { RightStudioPanel } from "../chat/RightStudioPanel";
import { LeftAssetsRail } from "../media/LeftAssetsRail";
import { ExportModal } from "../preview/ExportModal";
import { PreviewPanel } from "../preview/PreviewPanel";
import type { TransformFocusRequest } from "../properties/PropertiesInspector";
import { TemplateLibraryDrawer } from "../templates/TemplateLibraryDrawer";
import { TimelinePanel } from "../timeline/TimelinePanel";
import { SpeechModal } from "../tts/SpeechModal";
import { PanelResizer } from "./PanelResizer";
import { StatusBar } from "./StatusBar";
import { TopBar } from "./TopBar";
import {
  cleanupExportOverlayDir,
  createExportOverlayDir,
  createProject,
  openFileDialog,
  openProject,
  saveProject,
  writeOverlayFrameFile,
} from "../../lib/tauriBridge";
import { useAgentActivitySync } from "../../hooks/useAgentActivitySync";
import { useKeyboardShortcuts } from "../../hooks/useKeyboardShortcuts";
import { useProjectSync } from "../../hooks/useProjectSync";
import { useEditorStore } from "../../store/useEditorStore";
import {
  createDemoManifest,
  getBuiltinMotionSources,
  isDemoManifest,
} from "../../templates/demoProject";
import type { AiProviderId } from "../../types/agent";
import type { MotionFileEntry } from "../../types/project";

const LAYOUT_STORAGE_KEY = "cutcode.layout.v2";

const DEFAULT_LEFT = 280;
const MIN_LEFT = 220;
const MAX_LEFT = 440;

const DEFAULT_RIGHT = 360;
const MIN_RIGHT = 290;
const MAX_RIGHT = 560;

const DEFAULT_BOTTOM = 290;
const MIN_BOTTOM = 190;
const MAX_BOTTOM = 540;

interface SavedLayout {
  leftWidth: number;
  rightWidth: number;
  bottomHeight: number;
  leftOpen: boolean;
  rightOpen: boolean;
}

function clamp(value: number, min: number, max: number): number {
  return Math.min(max, Math.max(min, value));
}

function readInitialLayout(): SavedLayout {
  const defaultRightOpen =
    typeof window !== "undefined" && typeof window.innerWidth === "number"
      ? window.innerWidth >= 1024
      : true;
  const fallback: SavedLayout = {
    leftWidth: DEFAULT_LEFT,
    rightWidth: DEFAULT_RIGHT,
    bottomHeight: DEFAULT_BOTTOM,
    leftOpen: true,
    rightOpen: defaultRightOpen,
  };
  try {
    if (typeof window === "undefined" || !window.localStorage) return fallback;
    const raw = window.localStorage.getItem(LAYOUT_STORAGE_KEY);
    if (!raw) return fallback;
    const parsed = JSON.parse(raw) as Partial<SavedLayout>;
    if (!parsed || typeof parsed !== "object") return fallback;
    return {
      leftWidth:
        typeof parsed.leftWidth === "number" && Number.isFinite(parsed.leftWidth)
          ? clamp(parsed.leftWidth, MIN_LEFT, MAX_LEFT)
          : fallback.leftWidth,
      rightWidth:
        typeof parsed.rightWidth === "number" && Number.isFinite(parsed.rightWidth)
          ? clamp(parsed.rightWidth, MIN_RIGHT, MAX_RIGHT)
          : fallback.rightWidth,
      bottomHeight:
        typeof parsed.bottomHeight === "number" &&
        Number.isFinite(parsed.bottomHeight)
          ? clamp(parsed.bottomHeight, MIN_BOTTOM, MAX_BOTTOM)
          : fallback.bottomHeight,
      leftOpen:
        typeof parsed.leftOpen === "boolean"
          ? parsed.leftOpen
          : fallback.leftOpen,
      rightOpen:
        typeof parsed.rightOpen === "boolean"
          ? parsed.rightOpen
          : fallback.rightOpen,
    };
  } catch {
    return fallback;
  }
}

/**
 * Modern 4-zone Anakot Studio Shell:
 *   TopBar (40px)
 *   Left Assets Rail (Media / Text / Templates / Voice)
 *   Center Preview Stage + centered TransportBar
 *   Right Studio Panel (AI Chat / Inspector / Advanced)
 *   Bottom Multi-Track Timeline
 */
export function AppShell() {
  useState(() => {
    if (!useEditorStore.getState().manifest) {
      useEditorStore.getState().loadProject(createDemoManifest());
    }
    return true;
  });

  const manifest = useEditorStore((state) => state.manifest);
  const projectRoot = useEditorStore((state) => state.projectRoot);
  const loadProject = useEditorStore((state) => state.loadProject);
  const rightPanelOpenNonce = useEditorStore(
    (state) => state.rightPanelOpenNonce
  );
  const projectPreferences = useEditorStore(
    (state) => state.projectPreferences
  );
  const onboardingModalOpen = useEditorStore(
    (state) => state.onboardingModalOpen
  );
  const onboardingTriggerSource = useEditorStore(
    (state) => state.onboardingTriggerSource
  );
  const loadProjectPreferences = useEditorStore(
    (state) => state.loadProjectPreferences
  );
  const saveProjectPreferences = useEditorStore(
    (state) => state.saveProjectPreferences
  );
  const closeOnboardingModal = useEditorStore(
    (state) => state.closeOnboardingModal
  );

  useEffect(() => {
    if (!manifest || isDemoManifest(manifest) || !projectRoot.trim()) return;
    void loadProjectPreferences(projectRoot);
  }, [manifest?.id, projectRoot, loadProjectPreferences, manifest]);

  useAgentActivitySync();
  const sync = useProjectSync();
  const { motionFiles: syncedMotionFiles, refreshMotionFiles } = sync;

  const [localMotionFiles, setLocalMotionFiles] = useState<
    MotionFileEntry[] | null
  >(null);

  useEffect(() => {
    setLocalMotionFiles(null);
  }, [manifest?.id, projectRoot]);

  useEffect(() => {
    setLocalMotionFiles(syncedMotionFiles);
  }, [syncedMotionFiles]);

  const motionFiles = localMotionFiles ?? syncedMotionFiles;

  const motionSources = useMemo(() => {
    const sources: Record<string, string> = { ...getBuiltinMotionSources() };
    for (const file of motionFiles) {
      sources[file.relativePath] = file.content;
    }
    return sources;
  }, [motionFiles]);

  const [templatesOpen, setTemplatesOpen] = useState(false);
  const [speechOpen, setSpeechOpen] = useState(false);
  const [exportOpen, setExportOpen] = useState(false);
  const [focusRequest, setFocusRequest] =
    useState<TransformFocusRequest | null>(null);
  const [providerId, setProviderId] = useState<AiProviderId | null>(null);
  const [saving, setSaving] = useState(false);
  const [statusMessage, setStatusMessage] = useState<string | null>(null);
  const [errorMessage, setErrorMessage] = useState<string | null>(null);

  const statusTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);

  const notify = useCallback((message: string, isError = false) => {
    if (statusTimerRef.current) clearTimeout(statusTimerRef.current);
    if (isError) {
      setErrorMessage(message);
      setStatusMessage(null);
    } else {
      setStatusMessage(message);
      setErrorMessage(null);
    }
    statusTimerRef.current = setTimeout(() => {
      setStatusMessage(null);
      setErrorMessage(null);
    }, 3200);
  }, []);

  useEffect(
    () => () => {
      if (statusTimerRef.current) clearTimeout(statusTimerRef.current);
    },
    []
  );

  const [initialLayout] = useState<SavedLayout>(() => readInitialLayout());
  const [leftWidth, setLeftWidth] = useState(initialLayout.leftWidth);
  const [rightWidth, setRightWidth] = useState(initialLayout.rightWidth);
  const [bottomHeight, setBottomHeight] = useState(initialLayout.bottomHeight);
  const [leftOpen, setLeftOpen] = useState(initialLayout.leftOpen);
  const [rightOpen, setRightOpen] = useState(initialLayout.rightOpen);
  const [focusedPane, setFocusedPane] = useState<
    "assets" | "preview" | "studio" | "timeline"
  >("preview");
  const lastRightOpenNonceRef = useRef(rightPanelOpenNonce);

  // Auto-open the Right Studio Panel whenever cross-panel triggers fire
  // (e.g. Ask AI on a template, View Code, or adding a Text preset).
  useEffect(() => {
    if (rightPanelOpenNonce === lastRightOpenNonceRef.current) return;
    lastRightOpenNonceRef.current = rightPanelOpenNonce;
    setRightOpen(true);
  }, [rightPanelOpenNonce]);

  useEffect(() => {
    try {
      if (typeof window === "undefined" || !window.localStorage) return;
      const payload: SavedLayout = {
        leftWidth,
        rightWidth,
        bottomHeight,
        leftOpen,
        rightOpen,
      };
      window.localStorage.setItem(LAYOUT_STORAGE_KEY, JSON.stringify(payload));
    } catch {
      // best-effort persistence
    }
  }, [leftWidth, rightWidth, bottomHeight, leftOpen, rightOpen]);

  const handleNewProject = useCallback(async () => {
    try {
      const selected = await openFileDialog({
        title: "Choose an empty folder for the new project",
        directory: true,
        multiple: false,
      });
      if (typeof selected !== "string" || !selected) {
        notify("Project creation needs a folder selected in the desktop app.");
        return;
      }
      const baseName =
        selected.split(/[\\/]/).filter(Boolean).pop() ?? "Untitled Project";
      let name = baseName;
      if (typeof window !== "undefined" && typeof window.prompt === "function") {
        const prompted = window.prompt("Project name", baseName);
        if (prompted === null) return;
        if (prompted.trim()) name = prompted.trim();
      }
      const created = await createProject(selected, name);
      loadProject(created);
      notify(`Created project “${created.name}”`);
    } catch (error) {
      notify(error instanceof Error ? error.message : String(error), true);
    }
  }, [loadProject, notify]);

  const handleOpenProject = useCallback(async () => {
    try {
      const selected = await openFileDialog({
        title: "Open an anakot project folder",
        directory: true,
        multiple: false,
      });
      if (typeof selected !== "string" || !selected) {
        notify("Project opening needs a folder selected in the desktop app.");
        return;
      }
      const opened = await openProject(selected);
      loadProject(opened);
      notify(`Opened project “${opened.name}”`);
    } catch (error) {
      notify(error instanceof Error ? error.message : String(error), true);
    }
  }, [loadProject, notify]);

  const handleSaveProject = useCallback(async () => {
    const active = useEditorStore.getState().manifest;
    if (!active) return;
    setSaving(true);
    try {
      const path = await saveProject(active);
      if (path === "browser-preview-noop") {
        notify("Saved in browser preview (no disk write)");
      } else {
        notify(`Saved ${active.name}`);
      }
      if (isDemoManifest(active)) {
        notify("Demo project is in-memory — use New/Open to persist to disk");
      }
    } catch (error) {
      notify(error instanceof Error ? error.message : String(error), true);
    } finally {
      setSaving(false);
    }
  }, [notify]);

  useKeyboardShortcuts({
    enabled: true,
    onNewProject: () => void handleNewProject(),
    onOpenProject: () => void handleOpenProject(),
    onSaveProject: () => void handleSaveProject(),
  });

  return (
    <div
      data-testid="studio-shell"
      className="studio-backdrop flex h-screen w-screen flex-col overflow-hidden"
      style={{ color: "var(--text-primary)" }}
    >
      <TopBar
        onOpenTemplates={() => setTemplatesOpen(true)}
        onOpenExport={() => setExportOpen(true)}
        onOpenSpeech={() => setSpeechOpen(true)}
        onNewProject={() => void handleNewProject()}
        onOpenProject={() => void handleOpenProject()}
        onSaveProject={() => void handleSaveProject()}
        saving={saving}
        statusMessage={statusMessage ?? (sync.syncError ? null : undefined)}
        errorMessage={errorMessage ?? sync.syncError}
        leftOpen={leftOpen}
        rightOpen={rightOpen}
        onToggleLeft={() => setLeftOpen((prev) => !prev)}
        onToggleRight={() => setRightOpen((prev) => !prev)}
      />

      {/* Flush docked 4-zone studio workspace */}
      <div className="flex min-h-0 flex-1 flex-col bg-[var(--border-seam)]">
        <div className="flex min-h-0 flex-1">
          {leftOpen ? (
            <>
              <aside
                aria-label="Assets Rail"
                data-focused={focusedPane === "assets" ? "true" : "false"}
                onMouseDownCapture={() => setFocusedPane("assets")}
                onFocusCapture={() => setFocusedPane("assets")}
                className={`studio-pane flex min-h-0 min-w-0 shrink-0 flex-col overflow-hidden ${
                  focusedPane === "assets" ? "studio-pane-focused" : ""
                }`}
                style={{ width: leftWidth }}
              >
                <LeftAssetsRail
                  onOpenSpeech={() => setSpeechOpen(true)}
                  onNotify={notify}
                />
              </aside>

              <PanelResizer
                orientation="vertical"
                label="Resize assets rail"
                value={leftWidth}
                min={MIN_LEFT}
                max={MAX_LEFT}
                defaultValue={DEFAULT_LEFT}
                onChange={setLeftWidth}
              />
            </>
          ) : null}

          <main
            aria-label="Center preview"
            data-focused={focusedPane === "preview" ? "true" : "false"}
            onMouseDownCapture={() => setFocusedPane("preview")}
            onFocusCapture={() => setFocusedPane("preview")}
            className={`studio-pane flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden ${
              focusedPane === "preview" ? "studio-pane-focused" : ""
            }`}
          >
            <PreviewPanel
              projectRoot={projectRoot}
              motionSources={motionSources}
              onOpenExport={() => setExportOpen(true)}
              onFocusTransformField={(field) =>
                setFocusRequest((previous) => ({
                  field,
                  nonce: (previous?.nonce ?? 0) + 1,
                }))
              }
              className="h-full"
            />
          </main>

          {rightOpen ? (
            <PanelResizer
              orientation="vertical"
              label="Resize studio panel"
              value={rightWidth}
              min={MIN_RIGHT}
              max={MAX_RIGHT}
              defaultValue={DEFAULT_RIGHT}
              invert
              onChange={setRightWidth}
            />
          ) : null}

          {/* Keep RightStudioPanel mounted when collapsed so active AI chat
              transcripts, streaming runs, and live PTY sessions survive toggling. */}
          <aside
            aria-label="AI Studio Panel"
            aria-hidden={!rightOpen}
            hidden={!rightOpen}
            data-focused={focusedPane === "studio" ? "true" : "false"}
            onMouseDownCapture={() => setFocusedPane("studio")}
            onFocusCapture={() => setFocusedPane("studio")}
            className={`studio-pane min-h-0 min-w-0 shrink-0 flex-col overflow-hidden ${
              rightOpen ? "flex" : "hidden"
            } ${focusedPane === "studio" ? "studio-pane-focused" : ""}`}
            style={{ width: rightWidth }}
          >
            <RightStudioPanel
              projectRoot={projectRoot}
              motionFiles={motionFiles}
              onMotionFilesChange={(files) => setLocalMotionFiles(files)}
              onSaveMotionFile={(entry) => {
                void refreshMotionFiles();
                notify(`Saved ${entry.relativePath}`);
              }}
              providerId={providerId}
              onProviderChange={setProviderId}
              focusRequest={focusRequest}
              renderOnboardingModal={false}
            />
          </aside>
        </div>

        <PanelResizer
          orientation="horizontal"
          label="Resize timeline"
          value={bottomHeight}
          min={MIN_BOTTOM}
          max={MAX_BOTTOM}
          defaultValue={DEFAULT_BOTTOM}
          invert
          onChange={setBottomHeight}
        />

        <section
          aria-label="Timeline"
          data-focused={focusedPane === "timeline" ? "true" : "false"}
          onMouseDownCapture={() => setFocusedPane("timeline")}
          onFocusCapture={() => setFocusedPane("timeline")}
          className={`studio-pane flex min-h-0 shrink-0 flex-col overflow-hidden ${
            focusedPane === "timeline" ? "studio-pane-focused" : ""
          }`}
          style={{ height: bottomHeight }}
        >
          <TimelinePanel
            onOpenSpeech={() => setSpeechOpen(true)}
            onOpenTemplates={() => setTemplatesOpen(true)}
          />
        </section>
      </div>

      <StatusBar />

      <TemplateLibraryDrawer
        open={templatesOpen}
        onClose={() => setTemplatesOpen(false)}
        onInserted={(template) => {
          notify(`Inserted “${template.name}” at playhead`);
        }}
      />

      <ExportModal
        open={exportOpen}
        onClose={() => setExportOpen(false)}
        projectRoot={projectRoot}
        motionSources={motionSources}
        createOverlayDir={createExportOverlayDir}
        writeOverlayFrame={writeOverlayFrameFile}
        cleanupOverlayDir={cleanupExportOverlayDir}
        onExported={(outputPath) => notify(`Exported ${outputPath}`)}
      />

      <OnboardingPreferencesModal
        open={onboardingModalOpen}
        initialVideoFormat={projectPreferences?.videoFormat}
        initialVoiceoverMode={projectPreferences?.voiceoverMode}
        triggerSource={onboardingTriggerSource}
        onSave={async (prefs) => {
          await saveProjectPreferences(prefs);
          notify(
            `Project set to ${prefs.videoFormat} with ${
              prefs.voiceoverMode === "tts"
                ? "Generated TTS"
                : "User Voiceover"
            }`
          );
        }}
        onDismiss={closeOnboardingModal}
      />

      <SpeechModal
        open={speechOpen}
        onClose={() => setSpeechOpen(false)}
        onGenerated={(response) => {
          notify(
            `Added ${response.durationSec.toFixed(1)}s of speech to the Voice track`
          );
          void refreshMotionFiles();
        }}
      />
    </div>
  );
}

export default AppShell;
