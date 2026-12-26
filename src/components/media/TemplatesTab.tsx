import { useMemo, useState } from "react";
import { Clock, Plus, Search, Sparkles } from "lucide-react";
import { normalizeManifest } from "../../engine/normalizeManifest";
import { addChannelToManifest, generateId } from "../../engine/timelineOps";
import { useEditorStore } from "../../store/useEditorStore";
import {
  BUILTIN_TEMPLATES,
  getTemplateDefaultProps,
  type BuiltinTemplate,
} from "../../templates/builtinTemplates";
import {
  DEFAULT_CLIP_TRANSFORM,
  type Clip,
  type TemplateMeta,
  type Track,
} from "../../types/project";

export interface TemplatesTabProps {
  onNotify?: (message: string) => void;
}

function toTemplateMeta(template: BuiltinTemplate): TemplateMeta {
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

export function TemplatesTab({ onNotify }: TemplatesTabProps) {
  const manifest = useEditorStore((s) => s.manifest);
  const currentTime = useEditorStore((s) => s.currentTime);
  const commit = useEditorStore((s) => s.commit);
  const selectClip = useEditorStore((s) => s.selectClip);
  const requestAiPrompt = useEditorStore((s) => s.requestAiPrompt);

  const [query, setQuery] = useState("");
  const [selectedCategory, setSelectedCategory] = useState<string>("All");

  // Combine built-in templates + any custom project templates from manifest.
  const allTemplates = useMemo<TemplateMeta[]>(() => {
    const byId = new Map<string, TemplateMeta>();
    for (const builtin of BUILTIN_TEMPLATES) {
      byId.set(builtin.id, builtin);
    }
    for (const custom of manifest?.templates ?? []) {
      if (!byId.has(custom.id)) byId.set(custom.id, custom);
    }
    return Array.from(byId.values());
  }, [manifest?.templates]);

  const categories = useMemo(() => {
    const set = new Set<string>(["All"]);
    for (const tpl of allTemplates) {
      if (tpl.category) set.add(tpl.category);
    }
    return Array.from(set);
  }, [allTemplates]);

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    return allTemplates.filter((tpl) => {
      if (selectedCategory !== "All" && tpl.category !== selectedCategory) {
        return false;
      }
      if (!q) return true;
      const haystack = [
        tpl.name,
        tpl.description,
        tpl.category ?? "",
        ...(tpl.tags ?? []),
      ]
        .join(" ")
        .toLowerCase();
      return haystack.includes(q);
    });
  }, [allTemplates, query, selectedCategory]);

  const handleInsertTemplate = (template: TemplateMeta) => {
    const state = useEditorStore.getState();
    const active = state.manifest;
    if (!active) return;

    const clipId = generateId("clip");
    const start = Math.max(
      0,
      Number.isFinite(state.currentTime) ? state.currentTime : 0
    );

    const builtinMatch = BUILTIN_TEMPLATES.find((b) => b.id === template.id);
    const defaultProps = builtinMatch
      ? getTemplateDefaultProps(builtinMatch)
      : Object.fromEntries(
          template.propSchema.map((field) => [field.key, field.defaultValue])
        );
    const meta = builtinMatch ? toTemplateMeta(builtinMatch) : template;

    let createdNewChannel = false;
    commit((current) => {
      // Respect track.locked: prefer an unlocked motion_gfx track; otherwise
      // allocate a fresh unlocked channel cleanly via addChannelToManifest.
      let working = current;
      let targetTrack: Track | undefined = working.tracks.find(
        (t) => t.kind === "motion_gfx" && !t.locked
      );
      if (!targetTrack) {
        const added = addChannelToManifest(working);
        const motionCount = working.tracks.filter(
          (t) => t.kind === "motion_gfx" || t.name.startsWith("Motion")
        ).length;
        const trackName =
          motionCount === 0 ? "Motion GFX" : `Motion GFX ${motionCount + 1}`;
        targetTrack = {
          ...added.track,
          kind: "motion_gfx",
          name: trackName,
        };
        working = {
          ...added.manifest,
          tracks: added.manifest.tracks.map((t) =>
            t.id === added.track.id ? targetTrack! : t
          ),
        };
        createdNewChannel = true;
      }

      const clip: Clip = {
        id: clipId,
        trackId: targetTrack.id,
        kind: "motion_gfx",
        stripType: "motion",
        name: template.name,
        timelineStart: start,
        duration: template.defaultDuration || 4,
        sourceIn: 0,
        motionModule: template.modulePath ?? `motion/${template.id}.ts`,
        props: defaultProps,
        transform: { ...DEFAULT_CLIP_TRANSFORM },
        volume: 1,
        color: "#89B4FA",
      };

      return normalizeManifest({
        ...working,
        clips: [...working.clips, clip],
        templates: working.templates.some((t) => t.id === meta.id)
          ? working.templates
          : [...working.templates, meta],
        updatedAt: new Date().toISOString(),
      });
    });

    selectClip(clipId);
    onNotify?.(
      createdNewChannel
        ? `Added “${template.name}” on a new unlocked Motion GFX track`
        : `Added “${template.name}” to Motion GFX`
    );
  };

  const handleAskAi = (template: TemplateMeta) => {
    requestAiPrompt(
      `Add and customize the "${template.name}" template at ${currentTime.toFixed(1)}s to match my project's pacing and colors.`
    );
  };

  return (
    <div
      data-testid="templates-tab"
      className="flex h-full min-h-0 flex-col"
    >
      <div
        className="shrink-0 space-y-2 border-b p-2.5"
        style={{ borderColor: "var(--border-subtle)" }}
      >
        <div
          className="flex items-center gap-1.5 rounded-[var(--radius-md)] border px-2"
          style={{
            backgroundColor: "rgba(17, 17, 27, 0.55)",
            borderColor: "var(--border-subtle)",
          }}
        >
          <Search
            className="h-3.5 w-3.5 shrink-0"
            style={{ color: "var(--text-muted)" }}
            aria-hidden="true"
          />
          <input
            type="search"
            aria-label="Search motion templates"
            placeholder="Search templates…"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            className="h-7 w-full bg-transparent text-xs outline-none placeholder:text-[var(--text-muted)]"
            style={{ color: "var(--text-primary)" }}
          />
        </div>

        <div className="flex flex-wrap gap-1">
          {categories.map((cat) => {
            const active = selectedCategory === cat;
            return (
              <button
                key={cat}
                type="button"
                aria-pressed={active}
                onClick={() => setSelectedCategory(cat)}
                className={[
                  "rounded-full px-2 py-0.5 text-[10px] font-medium transition-colors",
                  active
                    ? "glass-pill-active"
                    : "glass-pill text-[var(--text-secondary)]",
                ].join(" ")}
              >
                {cat}
              </button>
            );
          })}
        </div>
      </div>

      <div className="min-h-0 flex-1 space-y-2 overflow-y-auto p-2.5">
        {filtered.length === 0 ? (
          <p
            className="py-8 text-center text-xs"
            style={{ color: "var(--text-muted)" }}
          >
            No templates match “{query}”.
          </p>
        ) : (
          filtered.map((tpl) => (
            <article
              key={tpl.id}
              data-testid={`rail-template-${tpl.id}`}
              className="glass-pill flex flex-col gap-2 rounded-[var(--radius-md)] p-2.5"
            >
              <div className="flex items-start justify-between gap-2">
                <div className="min-w-0">
                  <h3
                    className="m-0 truncate text-xs font-semibold"
                    style={{ color: "var(--text-primary)" }}
                  >
                    {tpl.name}
                  </h3>
                  <p
                    className="mt-0.5 mb-0 text-[11px] leading-snug"
                    style={{ color: "var(--text-muted)" }}
                  >
                    {tpl.description}
                  </p>
                </div>
              </div>

              <div
                className="flex flex-wrap items-center gap-1.5 text-[10px]"
                style={{ color: "var(--text-muted)" }}
              >
                {tpl.category ? (
                  <span
                    className="rounded px-1.5 py-0.5 font-medium"
                    style={{
                      backgroundColor: "rgba(17, 17, 27, 0.65)",
                      color: "var(--track-motion)",
                    }}
                  >
                    {tpl.category}
                  </span>
                ) : null}
                <span className="inline-flex items-center gap-0.5 tabular-nums">
                  <Clock className="h-3 w-3" aria-hidden="true" />
                  {tpl.defaultDuration}s
                </span>
                {(tpl.tags ?? []).slice(0, 2).map((tag) => (
                  <span
                    key={tag}
                    className="rounded px-1 py-0.5"
                    style={{ backgroundColor: "rgba(17, 17, 27, 0.55)" }}
                  >
                    #{tag}
                  </span>
                ))}
              </div>

              <div className="flex items-center gap-1.5 pt-0.5">
                <button
                  type="button"
                  disabled={!manifest}
                  aria-label={`Add ${tpl.name} to timeline`}
                  onClick={() => handleInsertTemplate(tpl)}
                  className="glass-cta inline-flex h-7 flex-1 items-center justify-center gap-1 rounded-[var(--radius-sm)] px-2 text-[11px] font-semibold disabled:opacity-40"
                >
                  <Plus className="h-3 w-3" aria-hidden="true" />
                  Add
                </button>
                <button
                  type="button"
                  disabled={!manifest}
                  aria-label={`Ask AI to customize ${tpl.name}`}
                  onClick={() => handleAskAi(tpl)}
                  className="glass-pill inline-flex h-7 items-center gap-1 rounded-[var(--radius-sm)] px-2 text-[11px] font-medium text-[var(--accent-crimson-soft)] hover:text-white disabled:opacity-40"
                >
                  <Sparkles className="h-3 w-3" aria-hidden="true" />
                  Ask AI
                </button>
              </div>
            </article>
          ))
        )}
      </div>
    </div>
  );
}

export default TemplatesTab;
