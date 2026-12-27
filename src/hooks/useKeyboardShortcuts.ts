import { useEffect } from "react";
import { useEditorStore } from "../store/useEditorStore";

export interface UseKeyboardShortcutsOptions {
  enabled?: boolean;
  onNewProject?: () => void;
  onOpenProject?: () => void;
  onSaveProject?: () => void;
}

/** True when keyboard input should go to a focused form field instead of the NLE. */
export function isEditableTarget(target: EventTarget | null): boolean {
  if (!target || typeof target !== "object") return false;
  const element = target as HTMLElement;
  if (typeof element.tagName !== "string") return false;
  const tag = element.tagName.toUpperCase();
  if (tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT") return true;
  if (element.isContentEditable) return true;
  return Boolean(
    typeof element.closest === "function" &&
      element.closest(
        "[contenteditable='true'], [contenteditable=''], [contenteditable='plaintext-only']",
      ),
  );
}

/**
 * Global NLE keyboard shortcuts (single source of truth for the studio).
 *
 * - Space: play/pause
 * - J / K / L: shuttle reverse / pause / forward
 * - V / C / O: select / razor / select object marquee tools
 * - S: split at playhead
 * - Ctrl/Cmd+D: duplicate selected clips
 * - Ctrl/Cmd+A: select all clips
 * - Ctrl/Cmd+X, V, C: cut / paste / copy
 * - Escape: clear clip selection (when not already handled by drag/modal)
 * - Delete/Backspace: remove selected keyframe or clips
 * - Shift+Delete / Shift+Backspace: ripple delete selected clips
 * - N: toggle magnet snapping
 * - Shift+K: toggle keyframe lane
 * - M: add marker at playhead
 * - - / + / Shift+Z: zoom out / in / fit
 * - Ctrl/Cmd+Z / Ctrl/Cmd+Shift+Z / Ctrl+Y: undo / redo
 * - Arrow left/right: step one frame; Home/End: jump to start/end
 */
export function useKeyboardShortcuts(
  options: UseKeyboardShortcutsOptions = {},
): void {
  const { enabled = true, onNewProject, onOpenProject, onSaveProject } = options;

  useEffect(() => {
    if (!enabled || typeof window === "undefined") return;

    const handler = (event: KeyboardEvent) => {
      if (event.defaultPrevented) return;
      if (isEditableTarget(event.target)) return;
      if (event.altKey) return;

      const store = useEditorStore.getState();

      const key = event.key;
      const lower = key.toLowerCase();
      const mod = event.metaKey || event.ctrlKey;

      const consume = () => {
        event.preventDefault();
        event.stopPropagation();
      };

      if (mod) {
        if (lower === "n" && !event.shiftKey && onNewProject) {
          consume();
          onNewProject();
          return;
        }
        if (lower === "o" && !event.shiftKey && onOpenProject) {
          consume();
          onOpenProject();
          return;
        }
        if (lower === "s" && !event.shiftKey && onSaveProject) {
          consume();
          onSaveProject();
          return;
        }
        if (!store.manifest) return;
        if (lower === "z") {
          consume();
          if (event.shiftKey) store.redo();
          else store.undo();
          return;
        }
        if (lower === "y") {
          consume();
          store.redo();
          return;
        }
        if (lower === "a" && !event.shiftKey) {
          consume();
          store.selectAllClips();
          return;
        }
        if (lower === "d") {
          consume();
          store.duplicateSelected();
          return;
        }
        if (lower === "x") {
          consume();
          store.cutSelected();
          return;
        }
        if (lower === "v") {
          consume();
          store.pasteClipboard();
          return;
        }
        if (lower === "c") {
          consume();
          store.copySelected();
          return;
        }
        return;
      }

      if (!store.manifest) return;

      if (key === "Escape") {
        if (store.selectedClipIds.length > 0) {
          consume();
          store.clearSelection();
        }
        return;
      }

      if (key === " ") {
        consume();
        store.togglePlayback();
        return;
      }

      if (key === "Delete" || key === "Backspace") {
        consume();
        if (event.shiftKey) {
          store.rippleDeleteSelected();
        } else if (store.selectedKeyframe) {
          store.removeSelectedKeyframe();
        } else {
          store.deleteSelected();
        }
        return;
      }

      if (lower === "j" && !event.shiftKey) {
        consume();
        store.shuttleReverse();
        return;
      }
      if (lower === "k" && !event.shiftKey) {
        consume();
        store.shuttlePause();
        return;
      }
      if (lower === "k" && event.shiftKey) {
        consume();
        store.toggleKeyframes();
        return;
      }
      if (lower === "l" && !event.shiftKey) {
        consume();
        store.shuttleForward();
        return;
      }
      if (lower === "s" && !event.shiftKey) {
        consume();
        store.splitAtPlayhead();
        return;
      }
      if (lower === "v") {
        consume();
        store.setToolMode("select");
        return;
      }
      if (lower === "c") {
        consume();
        store.setToolMode("split");
        return;
      }
      if (lower === "o" && !event.shiftKey) {
        consume();
        store.setToolMode("box_select");
        return;
      }
      if (lower === "n") {
        consume();
        store.toggleMagnet();
        return;
      }
      if (lower === "m" && !event.shiftKey) {
        consume();
        store.addMarker();
        return;
      }
      if (lower === "z" && event.shiftKey) {
        consume();
        store.zoomFit();
        return;
      }
      if (key === "-" || key === "_") {
        consume();
        store.zoomOut();
        return;
      }
      if (key === "+" || key === "=") {
        consume();
        store.zoomIn();
        return;
      }
      if (key === "ArrowLeft" || key === "ArrowRight") {
        consume();
        const fps = store.manifest.fps > 0 ? store.manifest.fps : 30;
        const direction = key === "ArrowLeft" ? -1 : 1;
        store.setCurrentTime(store.currentTime + direction / fps);
        return;
      }
      if (key === "Home") {
        consume();
        store.setCurrentTime(0);
        return;
      }
      if (key === "End") {
        consume();
        store.setCurrentTime(store.duration);
      }
    };

    window.addEventListener("keydown", handler);
    return () => window.removeEventListener("keydown", handler);
  }, [enabled, onNewProject, onOpenProject, onSaveProject]);
}
