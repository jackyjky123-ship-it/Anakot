import { useMemo, useState, type DragEvent as ReactDragEvent } from "react";
import {
  Film,
  FolderPlus,
  Image as ImageIcon,
  Music,
  Plus,
  Search,
  Trash2,
  Upload,
} from "lucide-react";
import { stripTypeOf } from "../../engine/sequencer";
import { openFileDialog, type DialogFilter } from "../../lib/tauriBridge";
import {
  useEditorStore,
  type MediaBinAsset,
} from "../../store/useEditorStore";

export const MEDIA_DRAG_MIME = "application/x-anakot-media";

const MEDIA_FILTERS: DialogFilter[] = [
  {
    name: "Media Files",
    extensions: [
      "mp4",
      "mov",
      "mkv",
      "webm",
      "avi",
      "m4v",
      "png",
      "jpg",
      "jpeg",
      "webp",
      "gif",
      "wav",
      "mp3",
      "aac",
      "flac",
      "ogg",
      "m4a",
    ],
  },
];

const AUDIO_EXTS = new Set(["wav", "mp3", "aac", "flac", "ogg", "m4a"]);
const IMAGE_EXTS = new Set(["png", "jpg", "jpeg", "webp", "gif", "bmp", "svg"]);

export function inferMediaKindFromPath(
  path: string
): "video" | "image" | "sound" {
  const ext = path.split(".").pop()?.toLowerCase() ?? "";
  if (AUDIO_EXTS.has(ext)) return "sound";
  if (IMAGE_EXTS.has(ext)) return "image";
  return "video";
}

function formatDuration(seconds: number): string {
  if (!Number.isFinite(seconds) || seconds <= 0) return "0:00";
  const total = Math.round(seconds);
  const m = Math.floor(total / 60);
  const s = total % 60;
  return `${m}:${String(s).padStart(2, "0")}`;
}

export interface MediaBinTabProps {
  onNotify?: (message: string, isError?: boolean) => void;
}

export function MediaBinTab({ onNotify }: MediaBinTabProps) {
  const manifest = useEditorStore((s) => s.manifest);
  const mediaBin = useEditorStore((s) => s.mediaBin);
  const importMediaToBin = useEditorStore((s) => s.importMediaToBin);
  const addBinAssetToTimeline = useEditorStore((s) => s.addBinAssetToTimeline);
  const removeBinAsset = useEditorStore((s) => s.removeBinAsset);

  const [query, setQuery] = useState("");
  const [filterKind, setFilterKind] = useState<
    "all" | "video" | "image" | "sound"
  >("all");
  const [importing, setImporting] = useState(false);
  const [importError, setImportError] = useState<string | null>(null);
  const [dragOver, setDragOver] = useState(false);

  // Merge explicitly imported bin items with unique media sources already in the manifest.
  const allAssets = useMemo<Array<MediaBinAsset & { fromTimeline?: boolean }>>(() => {
    const map = new Map<string, MediaBinAsset & { fromTimeline?: boolean }>();
    for (const item of mediaBin) {
      map.set(item.sourcePath, item);
    }
    if (manifest) {
      for (const clip of manifest.clips) {
        const st = stripTypeOf(clip);
        if (st !== "movie" && st !== "image" && st !== "sound") continue;
        const key = clip.sourcePath || `clip-src:${clip.id}`;
        if (map.has(key)) continue;
        map.set(key, {
          id: `clip-asset-${clip.id}`,
          name: clip.name,
          sourcePath: clip.sourcePath ?? "",
          mediaKind:
            st === "sound" ? "sound" : st === "image" ? "image" : "video",
          duration: clip.sourceDuration ?? clip.duration,
          waveformPeaks: clip.waveformPeaks,
          addedAt: manifest.createdAt,
          fromTimeline: true,
        });
      }
    }
    return Array.from(map.values());
  }, [mediaBin, manifest]);

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    return allAssets.filter((asset) => {
      if (filterKind !== "all" && asset.mediaKind !== filterKind) return false;
      if (!q) return true;
      return asset.name.toLowerCase().includes(q);
    });
  }, [allAssets, filterKind, query]);

  const handleImportFiles = async (paths: string[]) => {
    if (paths.length === 0) return;
    setImporting(true);
    setImportError(null);
    let added = 0;
    let firstError: string | null = null;
    try {
      for (const filePath of paths) {
        const kind = inferMediaKindFromPath(filePath);
        const asset = await importMediaToBin(filePath, kind);
        if (asset) {
          added += 1;
        } else if (!firstError) {
          firstError =
            useEditorStore.getState().lastImportError ??
            `Failed to import ${filePath.split(/[\\/]/).pop() || filePath}`;
        }
      }
      if (firstError) {
        setImportError(firstError);
        onNotify?.(firstError, true);
      } else if (added > 0) {
        onNotify?.(
          `Imported ${added} media file${added === 1 ? "" : "s"} to Media Bin`
        );
      }
      if (added > 0) {
        void useEditorStore.getState().maybeTriggerFootageOnboarding();
      }
    } catch (error) {
      const msg =
        error instanceof Error ? error.message : "Failed to import media";
      setImportError(msg);
      onNotify?.(msg, true);
    } finally {
      setImporting(false);
    }
  };

  const handlePickMedia = async () => {
    const picked = await openFileDialog({
      title: "Import video, image, or audio media",
      multiple: true,
      filters: MEDIA_FILTERS,
    });
    const paths = Array.isArray(picked) ? picked : picked ? [picked] : [];
    await handleImportFiles(
      paths.filter((p): p is string => typeof p === "string" && p.length > 0)
    );
  };

  const handleDropFiles = (event: ReactDragEvent<HTMLDivElement>) => {
    event.preventDefault();
    setDragOver(false);
    const files = Array.from(event.dataTransfer.files ?? []);
    const paths: string[] = [];
    for (const file of files) {
      const f = file as File & { path?: string };
      const p = f.path || f.name;
      if (p) paths.push(p);
    }
    if (paths.length > 0) {
      void handleImportFiles(paths);
    }
  };

  const handleInsertAtPlayhead = (asset: MediaBinAsset) => {
    const clip = addBinAssetToTimeline(asset);
    if (clip) {
      onNotify?.(`Added “${asset.name}” at playhead`);
    }
  };

  const handleDragStart = (
    event: ReactDragEvent<HTMLElement>,
    asset: MediaBinAsset
  ) => {
    event.dataTransfer.effectAllowed = "copy";
    event.dataTransfer.setData(MEDIA_DRAG_MIME, JSON.stringify(asset));
    event.dataTransfer.setData("text/plain", asset.name);
  };

  return (
    <div
      data-testid="media-bin-tab"
      className="flex h-full min-h-0 flex-col"
      onDragOver={(e) => {
        if (e.dataTransfer.types.includes("Files")) {
          e.preventDefault();
          e.dataTransfer.dropEffect = "copy";
          if (!dragOver) setDragOver(true);
        }
      }}
      onDragLeave={(e) => {
        if (!e.currentTarget.contains(e.relatedTarget as Node | null)) {
          setDragOver(false);
        }
      }}
      onDrop={handleDropFiles}
    >
      <div
        className="shrink-0 space-y-2 border-b p-2.5"
        style={{ borderColor: "var(--border-subtle)" }}
      >
        <button
          type="button"
          onClick={() => void handlePickMedia()}
          disabled={importing || !manifest}
          className="glass-pill flex h-7 w-full items-center justify-center gap-1.5 rounded-[var(--radius-sm)] px-2.5 text-[11.5px] font-medium text-[var(--text-primary)] disabled:opacity-50"
        >
          <FolderPlus
            className="h-3.5 w-3.5"
            style={{ color: "var(--accent-crimson-soft)" }}
            aria-hidden="true"
          />
          {importing ? "Importing…" : "Import Media"}
        </button>

        {importError ? (
          <p
            role="alert"
            className="m-0 rounded-[var(--radius-sm)] border px-2 py-1 text-[11px] break-words"
            style={{
              backgroundColor: "rgba(159, 18, 57, 0.16)",
              borderColor: "var(--border-crimson)",
              color: "var(--accent-crimson-soft)",
            }}
          >
            {importError}
          </p>
        ) : null}

        <div
          className="flex items-center gap-1.5 rounded-[var(--radius-md)] border px-2"
          style={{
            backgroundColor: "var(--bg-sunken)",
            borderColor: "var(--border-subtle)",
          }}
        >
          <Search
            className="h-3.5 w-3.5 shrink-0"
            style={{ color: "var(--text-muted)" }}
            aria-hidden="true"
          />
          <input
            type="search"
            aria-label="Search media bin"
            placeholder="Filter media…"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            className="h-7 w-full bg-transparent text-xs outline-none placeholder:text-[var(--text-muted)]"
            style={{ color: "var(--text-primary)" }}
          />
        </div>

        <div
          role="group"
          aria-label="Filter media type"
          className="grid grid-cols-4 gap-1"
        >
          {(
            [
              ["all", "All"],
              ["video", "Video"],
              ["image", "Image"],
              ["sound", "Audio"],
            ] as const
          ).map(([id, label]) => {
            const active = filterKind === id;
            return (
              <button
                key={id}
                type="button"
                aria-pressed={active}
                onClick={() => setFilterKind(id)}
                className={[
                  "h-6 rounded-[var(--radius-sm)] text-[11px] font-medium transition-colors",
                  active
                    ? "glass-pill-active"
                    : "glass-pill text-[var(--text-secondary)]",
                ].join(" ")}
              >
                {label}
              </button>
            );
          })}
        </div>
      </div>

      <div className="relative min-h-0 flex-1 overflow-y-auto p-2.5">
        {dragOver ? (
          <div
            className="pointer-events-none absolute inset-2 z-20 flex flex-col items-center justify-center gap-2 rounded-[var(--radius-md)] border-2 border-dashed"
            style={{
              borderColor: "var(--accent-crimson-hover)",
              backgroundColor: "rgba(159, 18, 57, 0.20)",
              color: "#FFFFFF",
            }}
          >
            <Upload className="h-5 w-5" aria-hidden="true" />
            <span className="text-xs font-semibold">
              Drop files to import
            </span>
          </div>
        ) : null}

        {filtered.length === 0 ? (
          <div
            className="flex flex-col items-center justify-center rounded-[var(--radius-md)] border border-dashed px-4 py-8 text-center"
            style={{
              borderColor: "var(--border-strong)",
              backgroundColor: "var(--bg-header)",
            }}
          >
            <Film
              className="mb-2 h-6 w-6"
              style={{ color: "var(--accent-crimson-soft)" }}
              aria-hidden="true"
            />
            <p
              className="m-0 text-xs font-medium"
              style={{ color: "var(--text-primary)" }}
            >
              {allAssets.length === 0
                ? "Your Media Bin is empty"
                : "No matching media"}
            </p>
            <p
              className="mt-1 mb-0 text-[11px] leading-relaxed"
              style={{ color: "var(--text-muted)" }}
            >
              Import clips or drop files here, then drag them onto the timeline.
            </p>
          </div>
        ) : (
          <div className="space-y-1.5">
            {filtered.map((asset) => {
              const Icon =
                asset.mediaKind === "sound"
                  ? Music
                  : asset.mediaKind === "image"
                    ? ImageIcon
                    : Film;
              const badgeColor =
                asset.mediaKind === "sound"
                  ? "var(--track-voice)"
                  : asset.mediaKind === "image"
                    ? "var(--track-acut)"
                    : "var(--track-bcut)";
              const typeLabel =
                asset.mediaKind === "sound"
                  ? "AUDIO"
                  : asset.mediaKind === "image"
                    ? "IMAGE"
                    : "VIDEO";
              return (
                <article
                  key={asset.id}
                  data-testid={`media-asset-${asset.id}`}
                  draggable
                  onDragStart={(e) => handleDragStart(e, asset)}
                  className="glass-pill group flex items-center gap-2 rounded-[var(--radius-md)] p-2"
                >
                  <div
                    className="flex h-9 w-9 shrink-0 items-center justify-center rounded-[var(--radius-sm)] border"
                    style={{
                      backgroundColor: "rgba(17, 17, 27, 0.70)",
                      borderColor: "var(--border-subtle)",
                      color: badgeColor,
                    }}
                  >
                    <Icon className="h-4 w-4" aria-hidden="true" />
                  </div>

                  <div className="min-w-0 flex-1">
                    <p
                      className="m-0 truncate text-xs font-semibold"
                      title={asset.sourcePath || asset.name}
                      style={{ color: "var(--text-primary)" }}
                    >
                      {asset.name}
                    </p>
                    <div
                      className="mt-0.5 flex items-center gap-1.5 text-[10px] tabular-nums"
                      style={{ color: "var(--text-muted)" }}
                    >
                      <span
                        className="rounded px-1 py-0.5 font-semibold leading-none"
                        style={{
                          backgroundColor: "rgba(17, 17, 27, 0.65)",
                          color: badgeColor,
                        }}
                      >
                        {typeLabel}
                      </span>
                      <span>{formatDuration(asset.duration)}</span>
                      {asset.width && asset.height ? (
                        <span>
                          {asset.width}×{asset.height}
                        </span>
                      ) : null}
                    </div>
                  </div>

                  <div className="flex shrink-0 items-center gap-1">
                    <button
                      type="button"
                      aria-label={`Insert ${asset.name} at playhead`}
                      title="Insert at playhead (or drag onto a track)"
                      onClick={() => handleInsertAtPlayhead(asset)}
                      className="glass-pill flex h-7 w-7 items-center justify-center rounded-[var(--radius-sm)] text-[var(--accent-crimson-soft)] hover:text-white"
                    >
                      <Plus className="h-3.5 w-3.5" aria-hidden="true" />
                    </button>
                    {!asset.fromTimeline ? (
                      <button
                        type="button"
                        aria-label={`Remove ${asset.name} from bin`}
                        title="Remove from bin"
                        onClick={() => removeBinAsset(asset.id)}
                        className="flex h-7 w-7 items-center justify-center rounded-[var(--radius-sm)] text-[var(--text-muted)] opacity-0 transition-opacity hover:bg-[var(--bg-elevated)] hover:text-[var(--accent-danger)] group-hover:opacity-100 focus-visible:opacity-100"
                      >
                        <Trash2 className="h-3.5 w-3.5" aria-hidden="true" />
                      </button>
                    ) : null}
                  </div>
                </article>
              );
            })}
          </div>
        )}
      </div>
    </div>
  );
}

export default MediaBinTab;
