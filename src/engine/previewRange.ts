import type { ProjectManifest } from "../types/project";

export interface ResolvedPreviewRange {
  start: number;
  end: number;
}

/**
 * Resolve a manifest's `previewRange` frames to seconds on the playback clock.
 *
 * Preview-range frames use the same frame numbering as the transport bar
 * (`time = frame / fps`), clamped to the timeline duration. A disabled range
 * or an empty/inverted range resolves to `null`, meaning the full timeline is
 * played.
 */
export function resolvePreviewRange(
  manifest: Pick<ProjectManifest, "previewRange" | "fps"> | null | undefined,
  duration: number
): ResolvedPreviewRange | null {
  const range = manifest?.previewRange;
  if (!range?.enabled) return null;
  if (!Number.isFinite(duration) || duration <= 0) return null;

  const fps =
    typeof manifest?.fps === "number" &&
    Number.isFinite(manifest.fps) &&
    manifest.fps > 0
      ? manifest.fps
      : 30;
  const startFrame = Number.isFinite(range.start) ? Math.max(0, range.start) : 0;
  const endFrame = Number.isFinite(range.end)
    ? Math.max(startFrame, range.end)
    : startFrame;
  if (endFrame <= startFrame) return null;

  const start = Math.min(duration, Math.max(0, startFrame / fps));
  const end = Math.min(duration, Math.max(start, endFrame / fps));
  if (end <= start) return null;

  return { start, end };
}
