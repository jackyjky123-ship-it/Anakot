import { useEffect } from "react";
import { onAgentChatEvent } from "../lib/tauriBridge";
import { useAgentActivityStore } from "../store/useAgentActivityStore";

/**
 * Keeps the terminal activity feed in sync with every agent chat event.
 *
 * The listener lives at the app-shell level so the process log keeps updating
 * even while the assistant tab is hidden (for example when the user switches
 * to the terminal to watch the agent work).
 */
export function useAgentActivitySync(): void {
  useEffect(() => {
    let cancelled = false;
    let unlisten: (() => void) | null = null;

    const attach = async () => {
      try {
        const stop = await onAgentChatEvent((event) => {
          if (cancelled) return;
          useAgentActivityStore.getState().handleEvent(event);
        });
        if (cancelled) stop();
        else unlisten = stop;
      } catch {
        // Non-Tauri / browser preview: no agent events to subscribe to.
      }
    };

    void attach();

    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, []);
}
