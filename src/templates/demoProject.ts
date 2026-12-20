import {
  DEFAULT_CLIP_TRANSFORM,
  TRACK_KIND_ORDER,
  type Clip,
  type Marker,
  type MotionFileEntry,
  type ProjectManifest,
  type PropValue,
  type TemplateMeta,
  type Track,
  type TrackKind,
} from "../types/project";
import {
  BUILTIN_TEMPLATES,
  getBuiltinTemplate,
  getTemplateDefaultProps,
  type BuiltinTemplate,
} from "./builtinTemplates";

export const DEMO_PROJECT_ID = "proj_cutcode_demo";
export const DEMO_PROJECT_ROOT = "cutcode-studio-demo";
export const DEMO_PROJECT_TIMESTAMP = "2026-12-14T00:00:00Z";

const TRACK_DEFS: ReadonlyArray<{
  id: string;
  kind: TrackKind;
  name: string;
  channel: number;
}> = [
  { id: "track-motion", kind: "motion_gfx", name: "Motion GFX", channel: 4 },
  { id: "track-bcut", kind: "b_cut", name: "B-Cut", channel: 3 },
  { id: "track-acut", kind: "a_cut", name: "A-Cut", channel: 2 },
  { id: "track-voice", kind: "voice", name: "Voice", channel: 1 },
];

function demoPeaks(): number[] {
  return Array.from({ length: 200 }, (_, index) => {
    const envelope =
      0.18 +
      0.38 * Math.abs(Math.sin(index * 0.13)) +
      0.28 * Math.abs(Math.sin(index * 0.31 + 0.7));
    return Number(Math.min(1, envelope).toFixed(3));
  });
}

function templateMeta(template: BuiltinTemplate): TemplateMeta {
  return {
    id: template.id,
    name: template.name,
    description: template.description,
    category: template.category,
    defaultDuration: template.defaultDuration,
    modulePath: template.modulePath,
    source: template.source,
    propSchema: template.propSchema,
    tags: template.tags,
  };
}

function makeClip(
  overrides: Omit<Clip, "transform" | "sourceIn" | "volume"> &
    Partial<Pick<Clip, "transform" | "sourceIn" | "volume">>,
): Clip {
  return {
    transform: DEFAULT_CLIP_TRANSFORM,
    sourceIn: 0,
    volume: 1,
    ...overrides,
  };
}

function motionClip(
  id: string,
  templateId: string,
  timelineStart: number,
  duration: number,
  name: string,
  propOverrides: Record<string, PropValue> = {},
  notes?: string,
): Clip {
  const template = getBuiltinTemplate(templateId);
  const defaults = template
    ? getTemplateDefaultProps(template)
    : ({} as Record<string, PropValue>);
  const clip = makeClip({
    id,
    trackId: "track-motion",
    kind: "motion_gfx",
    stripType: "motion",
    name,
    timelineStart,
    duration,
    motionModule: template?.modulePath ?? `motion/${templateId}.ts`,
    props: { ...defaults, ...propOverrides },
    color: "#38BDF8",
    notes,
  });

  if (templateId === "kinetic-lower-third") {
    clip.keyframes = {
      opacity: [
        { id: `${id}-kf-opacity-in`, time: 0, value: 0, easing: "easeOut" },
        { id: `${id}-kf-opacity-full`, time: 0.35, value: 1, easing: "easeOut" },
        { id: `${id}-kf-opacity-out`, time: duration - 0.4, value: 1, easing: "easeIn" },
        { id: `${id}-kf-opacity-end`, time: duration, value: 0, easing: "easeIn" },
      ],
      x: [
        { id: `${id}-kf-x-in`, time: 0, value: -120, easing: "spring" },
        { id: `${id}-kf-x-rest`, time: 0.5, value: 0, easing: "spring" },
      ],
    };
  } else if (templateId === "metric-counter") {
    clip.keyframes = {
      scale: [
        { id: `${id}-kf-scale-in`, time: 0, value: 0.72, easing: "easeOut" },
        { id: `${id}-kf-scale-rest`, time: 0.45, value: 1, easing: "easeOut" },
      ],
    };
  }

  return clip;
}

/**
 * Instant interactive demo project used on first launch and in browser preview.
 * Deterministic ids and timestamps keep tests stable.
 */
export function createDemoManifest(
  name = "anakot Demo",
  rootDir = DEMO_PROJECT_ROOT,
): ProjectManifest {
  const tracks: Track[] = TRACK_DEFS.map((def, order) => ({
    id: def.id,
    kind: def.kind,
    name: def.name,
    muted: false,
    hidden: false,
    locked: false,
    order,
    channel: def.channel,
  }));

  const clips: Clip[] = [
    motionClip(
      "clip-demo-lower-third",
      "kinetic-lower-third",
      0.5,
      4,
      "Lower Third — anakot",
      {
        title: "anakot",
        subtitle: "Prompt-to-edit video workflow",
        accentColor: "#38BDF8",
      },
      "Demo motion graphics clip; edit props in the inspector.",
    ),
    makeClip({
      id: "clip-demo-crossfade",
      trackId: "track-motion",
      kind: "motion_gfx",
      stripType: "effect",
      name: "Crossfade — A-Roll to Screen",
      timelineStart: 4.5,
      duration: 0.5,
      effect: {
        type: "crossfade",
        input1: "clip-demo-acut-1",
        input2: "clip-demo-broll-2",
      },
      notes: "Demo two-input crossfade transition bridging Channel 2 and Channel 3.",
    }),
    motionClip(
      "clip-demo-metric",
      "metric-counter",
      5.2,
      3.2,
      "KPI Counter — Edits Automated",
      {
        label: "Edits Automated",
        targetValue: 128,
        suffix: "",
        trend: "+42% this week",
        accentColor: "#38BDF8",
      },
    ),
    motionClip(
      "clip-demo-title",
      "title-reveal",
      9.2,
      2.6,
      "Title Reveal — Ship Faster",
      {
        title: "Ship Faster",
        subtitle: "From prompt to final cut",
        accentColor: "#38BDF8",
      },
    ),
    makeClip({
      id: "clip-demo-broll-1",
      trackId: "track-bcut",
      kind: "b_cut",
      stripType: "movie",
      name: "Studio Wide",
      timelineStart: 0,
      duration: 4,
      sourcePath: "assets/b-cut/studio-wide.mp4",
      sourceIn: 0,
      sourceDuration: 8,
      color: "#FB923C",
    }),
    makeClip({
      id: "clip-demo-broll-2",
      trackId: "track-bcut",
      kind: "b_cut",
      stripType: "movie",
      name: "Screen Capture",
      timelineStart: 4.5,
      duration: 4.5,
      sourcePath: "assets/b-cut/screen-capture.mp4",
      sourceIn: 1,
      sourceDuration: 12,
      color: "#FB923C",
    }),
    makeClip({
      id: "clip-demo-outro-text",
      trackId: "track-bcut",
      kind: "b_cut",
      stripType: "text",
      name: "Outro Caption",
      timelineStart: 9.2,
      duration: 2.6,
      transform: { ...DEFAULT_CLIP_TRANSFORM, y: 380, opacity: 0.9 },
      text: {
        text: "Built with Blender-style VSE channels",
        size: 28,
        color: "#E6E6E6",
        align: "center",
        valign: "bottom",
      },
      notes: "Demo native text strip; edit text, alignment, and style in the inspector.",
    }),
    makeClip({
      id: "clip-demo-acut-1",
      trackId: "track-acut",
      kind: "a_cut",
      stripType: "movie",
      name: "Host A-Roll",
      timelineStart: 0,
      duration: 5,
      sourcePath: "assets/a-cut/host-a-roll.mp4",
      sourceIn: 0,
      sourceDuration: 5,
      volume: 1,
      color: "#34D399",
    }),
    makeClip({
      id: "clip-demo-acut-2",
      trackId: "track-acut",
      kind: "a_cut",
      stripType: "movie",
      name: "Host A-Roll B",
      timelineStart: 5,
      duration: 7,
      sourcePath: "assets/a-cut/host-a-roll-b.mp4",
      sourceIn: 0.5,
      sourceDuration: 7,
      volume: 0.9,
      color: "#34D399",
    }),
    makeClip({
      id: "clip-demo-voice",
      trackId: "track-voice",
      kind: "voice",
      stripType: "sound",
      name: "Demo Voiceover",
      timelineStart: 0.4,
      duration: 11,
      sourcePath: "assets/voice/demo-voiceover.wav",
      sourceIn: 0,
      sourceDuration: 11,
      volume: 1,
      waveformPeaks: demoPeaks(),
      color: "#A78BFA",
      notes: "Demo narration with Gemini 3.8 TTS (pre-baked waveform).",
    }),
  ];

  const markers: Marker[] = [
    { id: "marker-demo-hook", name: "Hook", time: 3.2 },
    { id: "marker-demo-beat", name: "Beat", time: 5.0 },
  ];

  return {
    version: "1.0.0",
    id: DEMO_PROJECT_ID,
    name,
    rootDir,
    width: 1920,
    height: 1080,
    fps: 30,
    tracks,
    clips,
    templates: BUILTIN_TEMPLATES.map(templateMeta),
    markers,
    createdAt: DEMO_PROJECT_TIMESTAMP,
    updatedAt: DEMO_PROJECT_TIMESTAMP,
  };
}

/** Demo motion modules backed by the built-in templates. */
export function createDemoMotionFiles(): MotionFileEntry[] {
  return BUILTIN_TEMPLATES.map((template) => ({
    relativePath: template.modulePath,
    content: template.source,
    updatedAt: DEMO_PROJECT_TIMESTAMP,
  }));
}

/** Map of `motion/<id>.ts` -> TypeScript source for every built-in template. */
export function getBuiltinMotionSources(): Record<string, string> {
  const sources: Record<string, string> = {};
  for (const template of BUILTIN_TEMPLATES) {
    sources[template.modulePath] = template.source;
  }
  return sources;
}

export function isDemoManifest(manifest: ProjectManifest | null | undefined): boolean {
  return Boolean(manifest && (manifest.id === DEMO_PROJECT_ID || manifest.rootDir === DEMO_PROJECT_ROOT));
}

export const DEMO_TRACK_ORDER = TRACK_KIND_ORDER;
