import "@testing-library/jest-dom/vitest";
import { Profiler } from "react";
import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { useEditorStore } from "../../../store/useEditorStore";
import type { Marker } from "../../../types/project";
import { TimeRuler } from "../TimeRuler";

describe("TimeRuler markers", () => {
  afterEach(() => cleanup());

  const markers: Marker[] = [
    { id: "m-1", name: "Intro", time: 2 },
    { id: "m-2", name: "Beat Drop", time: 5.5 },
  ];

  it("positions marker flags at time * zoom and highlights markers near playhead", () => {
    render(
      <TimeRuler
        zoom={60}
        duration={10}
        currentTime={2.1}
        markers={markers}
        onSeek={vi.fn()}
      />
    );

    const flag1 = screen.getByTestId("marker-flag-m-1");
    const flag2 = screen.getByTestId("marker-flag-m-2");
    expect(flag1).toHaveStyle({ left: "120px" });
    expect(flag2).toHaveStyle({ left: "330px" });
    expect(flag1).toHaveAttribute("data-active", "true");
    expect(flag2).toHaveAttribute("data-active", "false");
  });

  it("seeks on click, renames inline on double-click, and calls delete handler", () => {
    const onSeek = vi.fn();
    const onMarkerSeek = vi.fn();
    const onMarkerRename = vi.fn();
    const onMarkerDelete = vi.fn();

    render(
      <TimeRuler
        zoom={60}
        duration={10}
        currentTime={0}
        markers={markers}
        onSeek={onSeek}
        onMarkerSeek={onMarkerSeek}
        onMarkerRename={onMarkerRename}
        onMarkerDelete={onMarkerDelete}
      />
    );

    // Click marker seeks
    const markerButton = screen.getByRole("button", { name: "Marker Beat Drop" });
    fireEvent.click(markerButton);
    expect(onMarkerSeek).toHaveBeenCalledWith(5.5);

    // Double-click marker renames inline
    fireEvent.doubleClick(markerButton);
    const input = screen.getByTestId("marker-rename-input-m-2");
    fireEvent.change(input, { target: { value: "Chorus" } });
    fireEvent.keyDown(input, { key: "Enter" });
    expect(onMarkerRename).toHaveBeenCalledWith("m-2", "Chorus");

    // Delete button calls handler
    const deleteBtn = screen.getByTestId("marker-delete-m-1");
    fireEvent.click(deleteBtn);
    expect(onMarkerDelete).toHaveBeenCalledWith("m-1");
  });

  it("renders interactive Work Area bar and updates/clears preview range", () => {
    const onPreviewRangeChange = vi.fn();
    const onPreviewRangeClear = vi.fn();

    render(
      <TimeRuler
        zoom={60}
        duration={10}
        contentDuration={8}
        currentTime={0}
        fps={30}
        previewRange={{ enabled: true, start: 30, end: 180 }}
        onSeek={vi.fn()}
        onPreviewRangeChange={onPreviewRangeChange}
        onPreviewRangeClear={onPreviewRangeClear}
      />
    );

    const span = screen.getByTestId("work-area-span");
    expect(span).toHaveAttribute("data-enabled", "true");
    expect(span).toHaveStyle({ left: "60px", width: "300px" });

    // Double-click clears active work area
    fireEvent.doubleClick(screen.getByTestId("work-area-bar"));
    expect(onPreviewRangeClear).toHaveBeenCalledTimes(1);

    // Drag start handle updates range
    const startHandle = screen.getByTestId("work-area-start");
    fireEvent.mouseDown(startHandle, { button: 0, clientX: 120 });
    fireEvent.mouseUp(window);
    expect(onPreviewRangeChange).toHaveBeenCalledWith(60, 180, true);
  });

  it("renders Remotion-style frame numbers on major ticks and updates playhead transiently without re-rendering", () => {
    useEditorStore.getState().reset();
    let rulerRenders = 0;
    render(
      <Profiler
        id="time-ruler"
        onRender={() => {
          rulerRenders += 1;
        }}
      >
        <TimeRuler zoom={60} duration={10} fps={30} onSeek={vi.fn()} />
      </Profiler>
    );

    expect(screen.getByTestId("ruler-frame-0")).toHaveTextContent("0f");
    expect(screen.getByTestId("ruler-frame-30")).toHaveTextContent("30f");

    rulerRenders = 0;
    act(() => {
      useEditorStore.setState({ duration: 10 });
      useEditorStore.getState().setCurrentTime(2.0);
    });
    expect(rulerRenders).toBe(0);
    expect(screen.getByTestId("playhead-handle")).toHaveTextContent("00:02+00");
    expect(screen.getByTestId("ruler-playhead")).toHaveStyle({
      transform: "translate3d(120px, 0, 0)",
    });
  });
});
