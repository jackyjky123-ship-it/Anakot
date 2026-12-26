import "@testing-library/jest-dom/vitest";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import {
  STRIP_MODIFIER_TYPES,
  type Clip,
  type ProjectManifest,
  type StripModifier,
} from "../../../types/project";
import { useEditorStore } from "../../../store/useEditorStore";
import { ModifiersPanel } from "../ModifiersPanel";
import { PropertiesInspector } from "../PropertiesInspector";

const NOW = "2026-01-01T00:00:00.000Z";

function makeClip(overrides: Partial<Clip> = {}): Clip {
  return {
    id: "clip-a",
    trackId: "track-ch1",
    kind: "channel",
    stripType: "movie",
    name: "Clip A",
    timelineStart: 0,
    duration: 4,
    sourceIn: 0,
    sourcePath: "/media/a.mp4",
    transform: { x: 0, y: 0, scale: 1, rotation: 0, opacity: 1 },
    volume: 1,
    ...overrides,
  };
}

function makeManifest(clips: Clip[]): ProjectManifest {
  return {
    version: "1.0.0",
    id: "proj-modifiers",
    name: "Modifiers Project",
    rootDir: "/tmp/modifiers-project",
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
    clips,
    templates: [],
    createdAt: NOW,
    updatedAt: NOW,
  };
}

const ALL_MODIFIERS: StripModifier[] = [
  {
    id: "mod-bc",
    type: "brightness_contrast",
    enabled: true,
    brightness: 0.1,
    contrast: 5,
  },
  { id: "mod-blur", type: "blur", enabled: true, blur: 4 },
  {
    id: "mod-balance",
    type: "color_balance",
    enabled: true,
    lift: [1, 1, 1],
    gamma: [1, 1, 1],
    gain: [1, 1, 1],
  },
  {
    id: "mod-curves",
    type: "curves",
    enabled: true,
    lift: [1, 1, 1],
    gamma: [1, 1, 1],
    gain: [1, 1, 1],
  },
  {
    id: "mod-hue",
    type: "hue_correct",
    enabled: true,
    hueShift: 0,
    satShift: 0,
    valShift: 0,
  },
  {
    id: "mod-wb",
    type: "white_balance",
    enabled: true,
    whiteColor: "#FFFFFF",
  },
  { id: "mod-tone", type: "tone_map", enabled: true, toneKey: 0.18 },
  { id: "mod-eq", type: "sound_eq", enabled: true, eqBands: [0, 0, 0] },
];

beforeEach(() => {
  useEditorStore.getState().reset();
});

afterEach(() => {
  cleanup();
});

describe("ModifiersPanel", () => {
  it("lists all 8 modifier types in the Add Modifier menu and adds the chosen type", () => {
    const onAddModifier = vi.fn();
    render(
      <ModifiersPanel
        clip={makeClip()}
        locked={false}
        onAddModifier={onAddModifier}
        onUpdateModifier={vi.fn()}
        onRemoveModifier={vi.fn()}
      />
    );

    fireEvent.click(screen.getByRole("button", { name: "Add Modifier" }));
    const menuItems = screen
      .getAllByRole("menuitem")
      .map((item) => item.textContent?.trim());
    expect(menuItems).toEqual([
      "Bright/Contrast",
      "Blur",
      "Color Balance",
      "Curves",
      "Hue Correct",
      "White Balance",
      "Tone Map",
      "Sound Equalizer",
    ]);

    fireEvent.click(screen.getByRole("menuitem", { name: "Sound Equalizer" }));
    expect(onAddModifier).toHaveBeenCalledWith("clip-a", "sound_eq");
    expect(STRIP_MODIFIER_TYPES).toHaveLength(8);
  });

  it("renders controls for all 8 modifiers, updates them, renames, reorders, removes, and copies", () => {
    const onUpdateModifier = vi.fn();
    const onRemoveModifier = vi.fn();
    const onReorderModifier = vi.fn();
    const onCopyToSelected = vi.fn();
    const clip = makeClip({ modifiers: ALL_MODIFIERS });

    render(
      <ModifiersPanel
        clip={clip}
        locked={false}
        selectedCount={2}
        onAddModifier={vi.fn()}
        onUpdateModifier={onUpdateModifier}
        onRemoveModifier={onRemoveModifier}
        onReorderModifier={onReorderModifier}
        onCopyToSelected={onCopyToSelected}
      />
    );

    expect(screen.getAllByLabelText("Mask Influence")).toHaveLength(8);

    fireEvent.change(screen.getByLabelText("Brightness"), {
      target: { value: "0.4" },
    });
    expect(onUpdateModifier).toHaveBeenCalledWith("clip-a", "mod-bc", {
      brightness: 0.4,
    });

    fireEvent.change(screen.getByLabelText("Radius"), {
      target: { value: "12" },
    });
    expect(onUpdateModifier).toHaveBeenCalledWith("clip-a", "mod-blur", {
      blur: 12,
    });

    fireEvent.change(screen.getByLabelText("Lift R"), {
      target: { value: "1.2" },
    });
    expect(onUpdateModifier).toHaveBeenCalledWith("clip-a", "mod-balance", {
      lift: [1.2, 1, 1],
    });

    fireEvent.change(screen.getByLabelText("Black"), {
      target: { value: "0.5" },
    });
    expect(onUpdateModifier).toHaveBeenCalledWith("clip-a", "mod-curves", {
      lift: [0.5, 0.5, 0.5],
    });

    fireEvent.change(screen.getByLabelText("Hue"), {
      target: { value: "30" },
    });
    expect(onUpdateModifier).toHaveBeenCalledWith("clip-a", "mod-hue", {
      hueShift: 30,
    });

    fireEvent.change(screen.getByLabelText("White Color"), {
      target: { value: "#ff0000" },
    });
    expect(onUpdateModifier).toHaveBeenCalledWith("clip-a", "mod-wb", {
      whiteColor: "#ff0000",
    });

    fireEvent.change(screen.getByLabelText("Key"), {
      target: { value: "0.3" },
    });
    expect(onUpdateModifier).toHaveBeenCalledWith("clip-a", "mod-tone", {
      toneKey: 0.3,
    });

    fireEvent.change(screen.getByLabelText("Low Band"), {
      target: { value: "3" },
    });
    expect(onUpdateModifier).toHaveBeenCalledWith("clip-a", "mod-eq", {
      eqBands: [3, 0, 0],
    });

    // Rename
    fireEvent.click(
      screen.getByRole("button", { name: "Rename Bright/Contrast" })
    );
    const nameInput = screen.getByLabelText("Modifier name (Bright/Contrast)");
    fireEvent.change(nameInput, { target: { value: "Hero Grade" } });
    fireEvent.keyDown(nameInput, { key: "Enter" });
    expect(onUpdateModifier).toHaveBeenCalledWith("clip-a", "mod-bc", {
      name: "Hero Grade",
    });

    // Reorder, remove, copy
    fireEvent.click(screen.getByRole("button", { name: "Move Blur up" }));
    expect(onReorderModifier).toHaveBeenCalledWith("clip-a", 1, 0);

    fireEvent.click(
      screen.getByRole("button", { name: "Remove Blur modifier" })
    );
    expect(onRemoveModifier).toHaveBeenCalledWith("clip-a", "mod-blur");

    fireEvent.click(
      screen.getByRole("button", { name: "Copy to Selected Strips" })
    );
    expect(onCopyToSelected).toHaveBeenCalledTimes(1);
  }, 15000);

  it("wires reorder and copy-to-selected through the editor store from the inspector", () => {
    const source = makeClip({
      id: "clip-a",
      name: "Source",
      modifiers: [
        {
          id: "mod-bc",
          type: "brightness_contrast",
          enabled: true,
          brightness: 0.2,
        },
        { id: "mod-blur", type: "blur", enabled: true, blur: 8 },
      ],
    });
    const target = makeClip({ id: "clip-b", name: "Target" });
    useEditorStore.getState().loadProject(makeManifest([source, target]));
    useEditorStore.getState().selectClip(["clip-b", "clip-a"]);

    render(<PropertiesInspector />);

    expect(screen.getByText(/multiple clips selected/i)).toBeInTheDocument();
    expect(
      screen.getByRole("button", { name: "Copy to Selected Strips" })
    ).toBeEnabled();

    fireEvent.click(screen.getByRole("button", { name: "Move Blur up" }));
    let storedSource = useEditorStore
      .getState()
      .manifest?.clips.find((clip) => clip.id === "clip-a");
    expect(storedSource?.modifiers?.map((modifier) => modifier.id)).toEqual([
      "mod-blur",
      "mod-bc",
    ]);

    fireEvent.click(
      screen.getByRole("button", { name: "Copy to Selected Strips" })
    );
    const storedTarget = useEditorStore
      .getState()
      .manifest?.clips.find((clip) => clip.id === "clip-b");
    expect(storedTarget?.modifiers).toHaveLength(2);
    expect(storedTarget?.modifiers?.map((modifier) => modifier.type)).toEqual([
      "blur",
      "brightness_contrast",
    ]);
    expect(storedTarget?.modifiers?.[0].id).not.toBe("mod-blur");

    fireEvent.click(
      screen.getByRole("button", { name: "Remove Blur modifier" })
    );
    storedSource = useEditorStore
      .getState()
      .manifest?.clips.find((clip) => clip.id === "clip-a");
    expect(storedSource?.modifiers?.map((modifier) => modifier.id)).toEqual([
      "mod-bc",
    ]);
  });
});
