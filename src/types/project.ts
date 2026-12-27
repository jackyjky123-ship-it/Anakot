/**
 * Track kind.
 *
 * The four legacy kinds (`motion_gfx`, `b_cut`, `a_cut`, `voice`) keep their
 * original colors and top-to-bottom order. Generic `"channel"` tracks use
 * neutral Blender strip grey (`--bg-elevated` fill / `--text-secondary`).
 */
export type TrackKind = "motion_gfx" | "b_cut" | "a_cut" | "voice" | "channel";

/** Default legacy track kinds in top-to-bottom UI order. */
export const TRACK_KIND_ORDER: readonly Exclude<TrackKind, "channel">[] = [
  "motion_gfx",
  "b_cut",
  "a_cut",
  "voice",
] as const;

export const DEFAULT_TRACK_KINDS: readonly TrackKind[] = TRACK_KIND_ORDER;

export const STRIP_TYPES = [
  "movie",
  "image",
  "sound",
  "text",
  "color",
  "adjustment",
  "effect",
  "motion",
  "meta",
] as const;
export type StripType = (typeof STRIP_TYPES)[number];

export const EFFECT_STRIP_TYPES = [
  "crossfade",
  "gamma_cross",
  "wipe",
  "add",
  "subtract",
  "multiply",
  "alpha_over",
  "alpha_under",
  "color_mix",
  "glow",
  "gaussian_blur",
  "speed",
] as const;
export type EffectStripType = (typeof EFFECT_STRIP_TYPES)[number];

export const BLEND_MODES = [
  "normal",
  "alpha_over",
  "add",
  "multiply",
  "screen",
  "overlay",
  "darken",
  "lighten",
  "soft_light",
  "hard_light",
  "difference",
  "exclusion",
  "color_dodge",
  "color_burn",
] as const;
export type BlendMode = (typeof BLEND_MODES)[number];

export const STRIP_MODIFIER_TYPES = [
  "brightness_contrast",
  "blur",
  "color_balance",
  "curves",
  "hue_correct",
  "white_balance",
  "tone_map",
  "sound_eq",
] as const;
export type StripModifierType = (typeof STRIP_MODIFIER_TYPES)[number];

export const STRIP_FILTERS = ["nearest", "bilinear", "bicubic"] as const;
export type StripFilter = (typeof STRIP_FILTERS)[number];

export const STRIP_COLOR_TAGS = [
  "none",
  "red",
  "orange",
  "yellow",
  "green",
  "teal",
  "blue",
  "indigo",
  "purple",
  "pink",
] as const;
export type StripColorTag = (typeof STRIP_COLOR_TAGS)[number];
export const COLOR_TAG_VALUES = STRIP_COLOR_TAGS;

export const WIPE_TRANSITIONS = ["single", "double", "iris", "clock"] as const;
export type WipeTransition = (typeof WIPE_TRANSITIONS)[number];

export const TEXT_ALIGNS = ["left", "center", "right"] as const;
export type TextAlign = (typeof TEXT_ALIGNS)[number];

export const TEXT_VALIGNS = ["top", "middle", "bottom"] as const;
export type TextValign = (typeof TEXT_VALIGNS)[number];

export interface StripEffect {
  type: EffectStripType;
  power?: number;
  angle?: number;
  transition?: WipeTransition;
  blur?: number;
  speed?: number;
  input1?: string;
  input2?: string;
}

export interface TextOutline {
  width: number;
  color: string;
}

export interface TextShadow {
  dx: number;
  dy: number;
  blur: number;
  color: string;
}

export interface TextStripData {
  text: string;
  size: number;
  color: string;
  align: TextAlign;
  valign?: TextValign;
  wrapWidth?: number;
  outline?: TextOutline;
  shadow?: TextShadow;
  fontFamily?: string;
  bold?: boolean;
  italic?: boolean;
  boxEnabled?: boolean;
  boxColor?: string;
  boxMargin?: number;
}

export type TextStripProps = TextStripData;

export type ColorRgbTuple = [number, number, number];

export interface StripModifier {
  id: string;
  type: StripModifierType;
  enabled: boolean;
  name?: string;
  maskInfluence?: number;
  brightness?: number;
  contrast?: number;
  blur?: number;
  lift?: ColorRgbTuple;
  gamma?: ColorRgbTuple;
  gain?: ColorRgbTuple;
  hueShift?: number;
  satShift?: number;
  valShift?: number;
  whiteColor?: string;
  toneKey?: number;
  eqBands?: number[];
}

export interface StripCrop {
  left: number;
  right: number;
  top: number;
  bottom: number;
}

export interface Marker {
  id: string;
  name: string;
  time: number;
  color?: string;
}

export const TOOL_MODES = [
  "select",
  "cursor",
  "move",
  "rotate",
  "scale",
  "transform",
  "split",
  "blade",
  "box_select",
] as const;
export type ToolMode = (typeof TOOL_MODES)[number];

export type OverlapMode = "expand" | "shuffle" | "overwrite";
export type FadeMode =
  | "in_out"
  | "in"
  | "out"
  | "from_playhead"
  | "to_playhead"
  | "clear";
export type WaveformDisplayMode = "strip" | "on" | "off";
export type PreviewDisplayMode =
  | "image"
  | "luma_waveform"
  | "vectorscope"
  | "histogram"
  | "rgb_parade";
export type PreviewChannelView = "color_alpha" | "color" | "alpha";
export type PlaybackSyncMode = "av_sync" | "drop_frames" | "every_frame";
export type WorkspaceId = "video_editing" | "rendering" | "motion";
export type ColorViewTransform = "standard" | "agx" | "filmic";

export interface PreviewRange {
  enabled: boolean;
  start: number;
  end: number;
}

export interface ColorManagementSettings {
  viewTransform: ColorViewTransform;
  exposure: number;
  gamma: number;
}

export interface SequencerOverlays {
  showGrid: boolean;
  showThumbnails: boolean;
  showWaveforms: WaveformDisplayMode;
  halfWaveforms: boolean;
  showOffsets: boolean;
  showFcurves: boolean;
  showStripName: boolean;
  showStripSource: boolean;
  showStripDuration: boolean;
  showColorTags: boolean;
  showSeconds: boolean;
}

export interface PreviewOverlays {
  enabled: boolean;
  safeAreas: boolean;
  outline: boolean;
  metadata: boolean;
  cursor: boolean;
  annotations: boolean;
}

export interface Cursor2D {
  x: number;
  y: number;
}

export interface SelectedHandle {
  clipId: string;
  side: "left" | "right";
}

export type SelectGroupedCriterion =
  | "type"
  | "color_tag"
  | "channel"
  | "connected"
  | "effect"
  | "overlap";

export type EasingType =
  | "linear"
  | "easeIn"
  | "easeOut"
  | "easeInOut"
  | "spring";

export const EASING_TYPES: readonly EasingType[] = [
  "linear",
  "easeIn",
  "easeOut",
  "easeInOut",
  "spring",
] as const;

export type KeyframableProperty =
  | "x"
  | "y"
  | "scale"
  | "rotation"
  | "opacity"
  | "volume"
  | `prop.${string}`;

export type PropValue = string | number | boolean;

export type PropFieldType = "text" | "color" | "number" | "boolean" | "select";

export interface Keyframe {
  id: string;
  time: number;
  value: number;
  easing: EasingType;
}

/**
 * Spatial transform and compositing opacity for a strip.
 * `opacity` is reused as Blender's `blend_alpha` — do not add a second opacity field.
 */
export interface ClipTransform {
  x: number;
  y: number;
  scale: number;
  scaleX?: number;
  scaleY?: number;
  rotation: number;
  opacity: number;
  originX?: number;
  originY?: number;
}

export type Transform = ClipTransform;

export const DEFAULT_CLIP_TRANSFORM: ClipTransform = {
  x: 0,
  y: 0,
  scale: 1,
  rotation: 0,
  opacity: 1,
};

export interface PropSchemaField {
  key: string;
  label: string;
  type: PropFieldType;
  defaultValue: PropValue;
  min?: number;
  max?: number;
  step?: number;
  options?: string[];
  keyframable?: boolean;
}

export interface TemplateMeta {
  id: string;
  name: string;
  description: string;
  category?: string;
  defaultDuration: number;
  modulePath?: string;
  source?: string;
  propSchema: PropSchemaField[];
  tags?: string[];
  /** Recommended aspect ratios for this template, e.g. `["16:9", "9:16"]`. */
  aspectRatios?: string[];
  /** Optional preview thumbnail path (relative to the project or a data URL). */
  previewThumbnail?: string;
}

export interface Clip {
  id: string;
  trackId: string;
  kind: TrackKind;
  name: string;
  timelineStart: number;
  duration: number;
  sourcePath?: string;
  sourceIn: number;
  sourceDuration?: number;
  motionModule?: string;
  props?: Record<string, PropValue>;
  transform: ClipTransform;
  volume: number;
  muted?: boolean;
  fadeIn?: number;
  fadeOut?: number;
  waveformPeaks?: number[];
  keyframes?: Partial<Record<KeyframableProperty, Keyframe[]>>;
  /**
   * Optional strip accent color. For `"color"` strips this field is reused as
   * the solid fill color (do not introduce a separate `backgroundColor` field).
   * Text strip color lives in `text.color`.
   */
  color?: string;
  notes?: string;
  /** Inferred when absent: motion_gfx -> "motion", voice -> "sound", image ext -> "image", else "movie". */
  stripType?: StripType;
  /** Defaults to `"normal"`. */
  blendMode?: BlendMode;
  locked?: boolean;
  /** Defaults to `"none"`. */
  colorTag?: StripColorTag;
  effect?: StripEffect;
  text?: TextStripData;
  modifiers?: StripModifier[];
  /** Defaults to `"bilinear"`. */
  filter?: StripFilter;
  flipX?: boolean;
  flipY?: boolean;
  crop?: StripCrop;
  /** Defaults to `1`. */
  saturation?: number;
  /** Defaults to `1`. */
  multiply?: number;
  /** Nested strips inside a `"meta"` container strip (timings relative to meta start). */
  metaClips?: Clip[];
  /** Shared group identifier for connected strips (e.g. linked Movie + Sound). */
  connectedGroupId?: string;
  /** Play video/image strip frames in reverse order. */
  reverseFrames?: boolean;
  /** Stereo audio panning in `[-1, 1]` (or Blender `[-2, 2]`). */
  pan?: number;
  /** Per-strip audio waveform visibility flag. */
  showWaveform?: boolean;
  /** Sub-frame audio offset in seconds. */
  soundOffset?: number;
  /** Frozen lead-in hold frames/seconds before media start. */
  holdStart?: number;
  /** Frozen tail hold frames/seconds after media end. */
  holdEnd?: number;
  /** Optional width override for `"color"` strips (px). */
  colorWidth?: number;
  /** Optional height override for `"color"` strips (px). */
  colorHeight?: number;
  /** Multiply alpha channel alongside RGB when `multiply` is applied. */
  multiplyAlpha?: boolean;
  /** Video strobe step (hold every N frames, `>= 1`). */
  strobe?: number;
}

export interface Track {
  id: string;
  kind: TrackKind;
  name: string;
  muted: boolean;
  hidden: boolean;
  locked: boolean;
  order: number;
  /** 1-based sequencer channel; higher composites on top. Derived from `order` when absent. */
  channel?: number;
}

export interface ProjectManifest {
  version: string;
  id: string;
  name: string;
  rootDir: string;
  width: number;
  height: number;
  fps: number;
  tracks: Track[];
  clips: Clip[];
  templates: TemplateMeta[];
  markers?: Marker[];
  startFrame?: number;
  endFrame?: number;
  previewRange?: PreviewRange;
  colorManagement?: ColorManagementSettings;
  createdAt: string;
  updatedAt: string;
}

export interface MotionFileEntry {
  relativePath: string;
  content: string;
  updatedAt?: string;
}

export interface MediaMetadata {
  assetPath: string;
  relativePath: string;
  fileName: string;
  kind: TrackKind;
  duration: number;
  width?: number;
  height?: number;
  fps?: number;
  videoCodec?: string;
  audioCodec?: string;
  hasAudio: boolean;
  hasVideo: boolean;
  waveformPeaks?: number[];
}

export interface ReferenceVideoInfo {
  id: string;
  sourcePath: string;
  fileName: string;
  duration: number;
  width: number;
  height: number;
  fps: number;
  framePaths: string[];
}

export interface ExportRequest {
  projectRoot: string;
  manifest: ProjectManifest;
  outputPath: string;
  overlayDir?: string;
  includeMotionOverlays: boolean;
  crf?: number;
}

export type ExportStatus = "preparing" | "encoding" | "completed" | "failed";

export interface ExportProgress {
  percent: number;
  currentTimeSec: number;
  totalDurationSec: number;
  status: ExportStatus;
  message?: string;
  outputPath?: string;
}

export const VIDEO_FORMATS = ["16:9", "9:16"] as const;
export type VideoFormat = (typeof VIDEO_FORMATS)[number];

export const VOICEOVER_MODES = ["tts", "user"] as const;
export type VoiceoverMode = (typeof VOICEOVER_MODES)[number];

export interface ProjectPreferences {
  videoFormat: VideoFormat | null;
  voiceoverMode: VoiceoverMode | null;
  onboardingCompleted: boolean;
  updatedAt?: string;
}

export interface SelectedObjectRef {
  clipId: string;
  name: string;
  stripType: StripType;
  trackId: string;
  trackName?: string;
  motionModule?: string;
}
