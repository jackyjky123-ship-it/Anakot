import "@testing-library/jest-dom/vitest";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import {
  cleanup,
  fireEvent,
  render,
  screen,
  within,
} from "@testing-library/react";
import type { ProjectManifest } from "../../../types/project";
import { useEditorStore } from "../../../store/useEditorStore";
import { PropertiesInspector } from "../PropertiesInspector";

const NOW = "2026-01-01T00:00:00.000Z";

function makeManifest(): ProjectManifest {
  return {
    version: "1.0.0",
    id: "proj-vse-panels",
    name: "VSE Panels",
    rootDir: "/tmp/vse-panels",
    width: 1920,
    height: 1080,
    fps: 30,
    tracks: [
      {
        id: "track-ch1",
        kind: "channel",
        name: "Channel 1",
        muted: false,
        hidden: false,
        locked: false,
        order: 0,
        channel: 1,
      },
    ],
    clips: [
      {
        id: "clip-movie",
        trackId: "track-ch1",
        kind: "channel",
        stripType: "movie",
        name: "Demo",
        timelineStart: 0,
        duration: 4,
        sourceIn: 0,
        sourcePath: "/tmp/demo.mp4",
        transform: { x: 0, y: 0, scale: 1, rotation: 0, opacity: 1 },
        volume: 1,
      },
    ],
    markers: [{ id: "m1", name: "Start", time: 0 }],
    templates: [],
    createdAt: NOW,
    updatedAt: NOW,
  };
}

beforeEach(() => {
  useEditorStore.getState().reset();
});

afterEach(() => {
  cleanup();
});

describe("Scene / Output global category", () => {
  it("edits scene format, frame range, preview range, and color management without a selected clip", () => {
    useEditorStore.getState().loadProject(makeManifest());
    const { container } = render(
      <PropertiesInspector activeCategory="scene" />
    );

    expect(screen.getByText(/no clip selected/i)).toBeInTheDocument();
    expect(screen.getAllByTestId("sequencer-summary")).toHaveLength(1);
    expect(screen.getByText("Scene / Output")).toBeInTheDocument();

    // Resolution preset
    fireEvent.click(screen.getByRole("button", { name: "3840×2160" }));
    expect(useEditorStore.getState().manifest).toMatchObject({
      width: 3840,
      height: 2160,
    });

    // Manual resolution
    fireEvent.change(screen.getByLabelText("Resolution X"), {
      target: { value: "1280" },
    });
    fireEvent.change(screen.getByLabelText("Resolution Y"), {
      target: { value: "720" },
    });
    expect(useEditorStore.getState().manifest).toMatchObject({
      width: 1280,
      height: 720,
    });

    // Frame rate preset
    fireEvent.click(screen.getByRole("button", { name: "24 fps" }));
    expect(useEditorStore.getState().manifest?.fps).toBe(24);

    // Frame range
    fireEvent.change(screen.getByLabelText("Start Frame"), {
      target: { value: "10" },
    });
    fireEvent.change(screen.getByLabelText("End Frame"), {
      target: { value: "240" },
    });
    expect(useEditorStore.getState().manifest).toMatchObject({
      startFrame: 10,
      endFrame: 240,
    });

    // Preview range enable and edit
    const previewToggle = screen.getByLabelText("Preview Range");
    expect(previewToggle).not.toBeChecked();
    fireEvent.click(previewToggle);
    expect(useEditorStore.getState().manifest?.previewRange).toEqual({
      enabled: true,
      start: 10,
      end: 240,
    });

    fireEvent.change(screen.getByLabelText("Preview Start"), {
      target: { value: "20" },
    });
    fireEvent.change(screen.getByLabelText("Preview End"), {
      target: { value: "200" },
    });
    expect(useEditorStore.getState().manifest?.previewRange).toEqual({
      enabled: true,
      start: 20,
      end: 200,
    });

    fireEvent.click(screen.getByLabelText("Preview Range"));
    expect(useEditorStore.getState().manifest?.previewRange).toBeUndefined();

    // Color management
    fireEvent.change(screen.getByLabelText("View Transform"), {
      target: { value: "agx" },
    });
    expect(useEditorStore.getState().manifest?.colorManagement).toEqual({
      viewTransform: "agx",
      exposure: 0,
      gamma: 1,
    });

    fireEvent.change(screen.getByLabelText("Exposure"), {
      target: { value: "1.5" },
    });
    fireEvent.change(screen.getByLabelText("Gamma"), {
      target: { value: "2.2" },
    });
    expect(useEditorStore.getState().manifest?.colorManagement).toEqual({
      viewTransform: "agx",
      exposure: 1.5,
      gamma: 2.2,
    });

    expect(
      container.querySelectorAll('[data-testid="sequencer-summary"]')
    ).toHaveLength(1);
  });

  it("shows exactly one Scene / Output panel for a selected clip when scene category is active", () => {
    useEditorStore.getState().loadProject(makeManifest());
    useEditorStore.getState().selectClip("clip-movie");
    render(<PropertiesInspector activeCategory="scene" />);

    expect(screen.getAllByTestId("sequencer-summary")).toHaveLength(1);
    expect(screen.queryByRole("button", { name: "Transform" })).not.toBeInTheDocument();
    expect(screen.getByLabelText("Resolution X")).toBeInTheDocument();
  });
});

describe("View and Tool categories", () => {
  it("renders ViewTab and toggles sequencer and preview overlays without a clip", () => {
    useEditorStore.getState().loadProject(makeManifest());
    render(<PropertiesInspector activeCategory="view" />);

    expect(screen.getByTestId("view-tab")).toBeInTheDocument();
    expect(screen.getByText(/no clip selected/i)).toBeInTheDocument();

    const showSeconds = screen.getByLabelText("Show Seconds");
    expect(showSeconds).toBeChecked();
    fireEvent.click(showSeconds);
    expect(useEditorStore.getState().sequencerOverlays.showSeconds).toBe(false);

    fireEvent.change(screen.getByLabelText("Waveforms"), {
      target: { value: "off" },
    });
    expect(useEditorStore.getState().sequencerOverlays.showWaveforms).toBe(
      "off"
    );

    fireEvent.click(screen.getByLabelText("Half Waveforms"));
    expect(useEditorStore.getState().sequencerOverlays.halfWaveforms).toBe(
      true
    );

    fireEvent.click(screen.getByLabelText("Strip Source"));
    expect(useEditorStore.getState().sequencerOverlays.showStripSource).toBe(
      true
    );

    fireEvent.click(screen.getByLabelText("Safe Areas"));
    expect(useEditorStore.getState().previewOverlays.safeAreas).toBe(true);

    fireEvent.click(screen.getByLabelText("Show Overlays"));
    expect(useEditorStore.getState().previewOverlays.enabled).toBe(false);
    expect(screen.getByLabelText("Safe Areas")).toBeDisabled();
  });

  it("renders ToolTab and edits active tool, overlap mode, snapping, and auto keying", () => {
    useEditorStore.getState().loadProject(makeManifest());
    render(<PropertiesInspector activeCategory="tool" />);

    expect(screen.getByTestId("tool-tab")).toBeInTheDocument();

    fireEvent.change(screen.getByLabelText("Tool"), {
      target: { value: "blade" },
    });
    expect(useEditorStore.getState().toolMode).toBe("blade");

    fireEvent.click(screen.getByRole("button", { name: "Overwrite" }));
    expect(useEditorStore.getState().overlapMode).toBe("overwrite");

    const snapEnabled = screen.getByLabelText("Snap Enabled");
    expect(snapEnabled).toBeChecked();
    fireEvent.click(snapEnabled);
    expect(useEditorStore.getState().magnetEnabled).toBe(false);

    fireEvent.click(screen.getByLabelText("Markers"));
    expect(useEditorStore.getState().snapSettings.snapToMarkers).toBe(false);

    fireEvent.click(screen.getByLabelText("Ignore Sound"));
    expect(useEditorStore.getState().snapSettings.ignoreSound).toBe(true);

    fireEvent.click(screen.getByLabelText("Auto Keying"));
    expect(useEditorStore.getState().autoKeying).toBe(true);
  });
});

describe("Proxy / Cache category", () => {
  it("renders ProxyCacheTab, updates local controls, and reports rebuild notices", () => {
    useEditorStore.getState().loadProject(makeManifest());
    render(<PropertiesInspector activeCategory="proxy" />);

    const tab = screen.getByTestId("proxy-cache-tab");
    expect(tab).toBeInTheDocument();
    expect(screen.getByText(/no clip selected/i)).toBeInTheDocument();

    const res25 = screen.getByLabelText("Proxy 25%");
    const res50 = screen.getByLabelText("Proxy 50%");
    expect(res25).toBeChecked();
    expect(res50).not.toBeChecked();
    fireEvent.click(res50);
    expect(res50).toBeChecked();

    fireEvent.change(screen.getByLabelText("Quality"), {
      target: { value: "80" },
    });
    fireEvent.click(screen.getByLabelText("Overwrite"));
    expect(screen.getByLabelText("Overwrite")).toBeChecked();

    fireEvent.click(screen.getByRole("button", { name: "Project" }));
    expect(screen.getByRole("button", { name: "Project" })).toHaveAttribute(
      "aria-pressed",
      "true"
    );

    fireEvent.change(screen.getByLabelText("Timecode"), {
      target: { value: "record_run_no_gaps" },
    });
    expect(screen.getByLabelText("Timecode")).toHaveValue(
      "record_run_no_gaps"
    );

    fireEvent.click(
      screen.getByRole("button", { name: "Rebuild Proxy and Timecode" })
    );
    expect(within(tab).getByRole("status")).toHaveTextContent(
      "Queued 25%, 50% proxy build (80% JPEG)"
    );

    fireEvent.click(res25);
    fireEvent.click(res50);
    fireEvent.click(
      screen.getByRole("button", { name: "Rebuild Proxy and Timecode" })
    );
    expect(within(tab).getByRole("status")).toHaveTextContent(
      "Select at least one proxy resolution"
    );

    fireEvent.click(screen.getByLabelText("Use Disk Cache"));
    expect(screen.getByLabelText("Use Disk Cache")).toBeChecked();
    expect(screen.getByLabelText("Raw")).toBeChecked();
    fireEvent.click(screen.getByLabelText("Raw"));
    expect(screen.getByLabelText("Raw")).not.toBeChecked();
  });
});
