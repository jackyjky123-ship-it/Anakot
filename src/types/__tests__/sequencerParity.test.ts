import { existsSync, readFileSync } from "node:fs";
import { resolve } from "node:path";
import { describe, expect, it } from "vitest";
import { normalizeManifest } from "../../engine/normalizeManifest";
import {
  SINGLE_INPUT_EFFECT_TYPES,
  TWO_INPUT_EFFECT_TYPES,
  evaluateFrame,
} from "../../engine/sequencer";
import { createDemoManifest } from "../../templates/demoProject";
import {
  BLEND_MODES,
  EFFECT_STRIP_TYPES,
  STRIP_COLOR_TAGS,
  STRIP_FILTERS,
  STRIP_MODIFIER_TYPES,
  STRIP_TYPES,
  TEXT_ALIGNS,
  TEXT_VALIGNS,
  WIPE_TRANSITIONS,
} from "../project";

function snakeToPascal(wire: string): string {
  return wire
    .split("_")
    .filter((segment) => segment.length > 0)
    .map((segment) => segment[0].toUpperCase() + segment.slice(1))
    .join("");
}

function extractRustEnumVariants(source: string, enumName: string): string[] {
  const pattern = new RegExp(`pub enum ${enumName}\\s*\\{([\\s\\S]*?)\\}`, "m");
  const match = source.match(pattern);
  if (!match) {
    throw new Error(`Could not find Rust enum \`pub enum ${enumName}\` in models/project.rs`);
  }
  const body = match[1];
  const variants: string[] = [];
  for (const rawLine of body.split(/\r?\n/)) {
    const trimmed = rawLine.trim();
    if (!trimmed || trimmed.startsWith("//") || trimmed.startsWith("#[")) {
      continue;
    }
    const nameMatch = trimmed.match(/^([A-Z][A-Za-z0-9_]*)\s*,?/);
    if (nameMatch) {
      variants.push(nameMatch[1]);
    }
  }
  return variants;
}

function readRepoFile(relativePath: string): string | null {
  const fullPath = resolve(process.cwd(), relativePath);
  if (!existsSync(fullPath)) return null;
  return readFileSync(fullPath, "utf8");
}

describe("Sequencer TS ↔ Rust parity", () => {
  it("matches every TS enum wire list 1-to-1 with Rust src-tauri/src/models/project.rs", () => {
    const rustModels = readRepoFile("src-tauri/src/models/project.rs");
    expect(
      rustModels,
      "Expected src-tauri/src/models/project.rs to be readable from repo root"
    ).not.toBeNull();
    const source = rustModels as string;

    const pairs: ReadonlyArray<{
      enumName: string;
      wireValues: readonly string[];
    }> = [
      { enumName: "StripType", wireValues: STRIP_TYPES },
      { enumName: "EffectStripType", wireValues: EFFECT_STRIP_TYPES },
      { enumName: "BlendMode", wireValues: BLEND_MODES },
      { enumName: "StripModifierType", wireValues: STRIP_MODIFIER_TYPES },
      { enumName: "StripFilter", wireValues: STRIP_FILTERS },
      { enumName: "StripColorTag", wireValues: STRIP_COLOR_TAGS },
      { enumName: "WipeTransition", wireValues: WIPE_TRANSITIONS },
      { enumName: "TextAlign", wireValues: TEXT_ALIGNS },
      { enumName: "TextValign", wireValues: TEXT_VALIGNS },
    ];

    for (const { enumName, wireValues } of pairs) {
      const rustVariants = extractRustEnumVariants(source, enumName);
      const expectedVariants = wireValues.map(snakeToPascal);
      expect(rustVariants, `Rust enum ${enumName} must match TS wire values`).toEqual(
        expectedVariants
      );
    }
  });

  it("handles every StripType, EffectStripType, BlendMode, StripModifierType, StripFilter, and WipeTransition in the FFmpeg export graph builder", () => {
    const filterGraph = readRepoFile("src-tauri/src/export/filter_graph.rs");
    const ffmpeg = readRepoFile("src-tauri/src/export/ffmpeg.rs");
    expect(
      filterGraph,
      "Expected src-tauri/src/export/filter_graph.rs to be readable from repo root"
    ).not.toBeNull();
    expect(
      ffmpeg,
      "Expected src-tauri/src/export/ffmpeg.rs to be readable from repo root"
    ).not.toBeNull();

    const exportSource = `${filterGraph}\n${ffmpeg}`;

    for (const stripType of STRIP_TYPES) {
      const symbol = `StripType::${snakeToPascal(stripType)}`;
      expect(exportSource, `Export builder missing ${symbol}`).toContain(symbol);
    }

    for (const effectType of EFFECT_STRIP_TYPES) {
      const symbol = `EffectStripType::${snakeToPascal(effectType)}`;
      expect(exportSource, `Export builder missing ${symbol}`).toContain(symbol);
    }

    for (const blendMode of BLEND_MODES) {
      const symbol = `BlendMode::${snakeToPascal(blendMode)}`;
      expect(exportSource, `Export builder missing ${symbol}`).toContain(symbol);
    }

    for (const modifierType of STRIP_MODIFIER_TYPES) {
      const symbol = `StripModifierType::${snakeToPascal(modifierType)}`;
      expect(exportSource, `Export builder missing ${symbol}`).toContain(symbol);
    }

    for (const filter of STRIP_FILTERS) {
      const symbol = `StripFilter::${snakeToPascal(filter)}`;
      expect(exportSource, `Export builder missing ${symbol}`).toContain(symbol);
    }

    for (const wipe of WIPE_TRANSITIONS) {
      const symbol = `WipeTransition::${snakeToPascal(wipe)}`;
      expect(exportSource, `Export builder missing ${symbol}`).toContain(symbol);
    }
  });

  it("partitions EFFECT_STRIP_TYPES completely across single-input and two-input sequencer rules", () => {
    const combined = [...SINGLE_INPUT_EFFECT_TYPES, ...TWO_INPUT_EFFECT_TYPES];
    expect(new Set(combined).size).toBe(combined.length);
    expect([...combined].sort()).toEqual([...EFFECT_STRIP_TYPES].sort());
  });

  it("keeps createDemoManifest() canonical under normalizeManifest with valid effect inputs", () => {
    const demo = createDemoManifest();
    expect(normalizeManifest(demo)).toEqual(demo);
    expect(demo.tracks.map((track) => track.channel)).toEqual([4, 3, 2, 1]);
    expect(demo.markers?.length).toBeGreaterThanOrEqual(1);

    const crossfade = demo.clips.find(
      (clip) => clip.id === "clip-demo-crossfade"
    );
    expect(crossfade?.stripType).toBe("effect");
    expect(crossfade?.effect?.type).toBe("crossfade");

    const frame = evaluateFrame(demo, 4.75);
    expect(frame.diagnostics).toEqual([]);
    const crossfadeLayer = frame.channels
      .flatMap((entry) => entry.layers)
      .find((layer) => layer.stripId === "clip-demo-crossfade");
    expect(crossfadeLayer?.kind).toBe("effect");
    expect(crossfadeLayer?.effect?.type).toBe("crossfade");
    expect(crossfadeLayer?.sources?.input1?.stripId).toBe("clip-demo-acut-1");
    expect(crossfadeLayer?.sources?.input2?.stripId).toBe("clip-demo-broll-2");
  });
});
