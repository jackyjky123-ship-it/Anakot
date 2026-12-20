import "@testing-library/jest-dom/vitest";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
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
});
