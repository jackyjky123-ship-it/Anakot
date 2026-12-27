import { useEditorStore } from "../store/useEditorStore";

export type CurrentTimeListener = (time: number, prevTime: number) => void;

/**
 * Return the current playback timestamp directly from the editor store
 * without creating a React render subscription.
 */
export function getCurrentTime(): number {
  return useEditorStore.getState().currentTime;
}

/**
 * Subscribe transiently to `currentTime` updates in `useEditorStore`.
 * Invokes `listener(time, prevTime)` only when `currentTime` actually changes,
 * enabling 60fps DOM playhead/timecode updates with zero React re-renders.
 */
export function subscribeCurrentTime(
  listener: CurrentTimeListener
): () => void {
  let lastTime = useEditorStore.getState().currentTime;
  return useEditorStore.subscribe((state) => {
    const nextTime = state.currentTime;
    if (Object.is(nextTime, lastTime)) return;
    const prevTime = lastTime;
    lastTime = nextTime;
    listener(nextTime, prevTime);
  });
}
