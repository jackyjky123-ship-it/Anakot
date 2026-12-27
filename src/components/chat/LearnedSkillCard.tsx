import {
  AlertCircle,
  BookmarkPlus,
  CheckCircle2,
  Loader2,
  Trash2,
} from "lucide-react";
import type {
  LearnedSkillEntry,
  LearnedSkillProposal,
} from "../../types/agent";

export interface LearnedSkillCardProps {
  proposal: LearnedSkillProposal;
  busy?: boolean;
  error?: string | null;
  resolvedState?: "saved" | "discarded" | null;
  savedEntry?: LearnedSkillEntry | null;
  onSave: (proposalId: string) => void;
  onDiscard: (proposalId: string) => void;
}

const KIND_LABELS: Record<LearnedSkillProposal["kind"], string> = {
  workflow: "Workflow",
  template: "Template",
  both: "Skill + Template",
};

export function LearnedSkillCard({
  proposal,
  busy = false,
  error = null,
  resolvedState = null,
  savedEntry = null,
  onSave,
  onDiscard,
}: LearnedSkillCardProps) {
  return (
    <section
      data-testid={`learned-skill-card-${proposal.id}`}
      aria-label={`Learned skill proposal: ${proposal.title}`}
      className="mt-2 rounded-[var(--radius-md)] border p-2.5 text-xs"
      style={{
        backgroundColor: "var(--bg-surface)",
        borderColor:
          resolvedState === "saved"
            ? "var(--accent-success)"
            : "var(--border-strong)",
      }}
    >
      <div className="flex items-start justify-between gap-2">
        <div className="flex min-w-0 items-center gap-1.5">
          <BookmarkPlus
            className="h-3.5 w-3.5 shrink-0"
            style={{ color: "var(--accent-amber)" }}
            aria-hidden="true"
          />
          <span
            className="text-[11px] font-semibold"
            style={{ color: "var(--text-secondary)" }}
          >
            Save this workflow as a reusable skill/template?
          </span>
        </div>
        <span
          className="shrink-0 rounded-[var(--radius-sm)] border px-1.5 py-0.5 font-mono text-[10px]"
          style={{
            backgroundColor: "var(--bg-sunken)",
            borderColor: "var(--border-subtle)",
            color: "var(--text-secondary)",
          }}
        >
          {KIND_LABELS[proposal.kind] ?? proposal.kind}
        </span>
      </div>

      <div className="mt-1.5 min-w-0">
        <p
          className="m-0 text-[12px] font-semibold break-words"
          style={{ color: "var(--text-primary)" }}
        >
          {proposal.title}
        </p>
        {proposal.summary ? (
          <p
            className="mt-0.5 mb-0 text-[11.5px] leading-relaxed break-words"
            style={{ color: "var(--text-secondary)" }}
          >
            {proposal.summary}
          </p>
        ) : null}
      </div>

      {(proposal.tags && proposal.tags.length > 0) ||
      (proposal.aspectRatios && proposal.aspectRatios.length > 0) ? (
        <div className="mt-2 flex flex-wrap gap-1">
          {proposal.aspectRatios?.map((ratio) => (
            <span
              key={`ratio-${ratio}`}
              className="rounded-[var(--radius-sm)] px-1.5 py-0.5 font-mono text-[10px]"
              style={{
                backgroundColor: "var(--bg-sunken)",
                color: "var(--accent-amber)",
              }}
            >
              {ratio}
            </span>
          ))}
          {proposal.tags?.slice(0, 5).map((tag) => (
            <span
              key={`tag-${tag}`}
              className="rounded-[var(--radius-sm)] px-1.5 py-0.5 text-[10px]"
              style={{
                backgroundColor: "var(--bg-sunken)",
                color: "var(--text-muted)",
              }}
            >
              #{tag}
            </span>
          ))}
        </div>
      ) : null}

      {error ? (
        <div
          role="alert"
          className="mt-2 flex items-start gap-1.5 rounded-[var(--radius-sm)] border px-2 py-1.5 text-[11px]"
          style={{
            borderColor: "var(--accent-danger)",
            backgroundColor:
              "color-mix(in srgb, var(--accent-danger) 12%, var(--bg-sunken))",
            color: "var(--text-primary)",
          }}
        >
          <AlertCircle
            className="mt-0.5 h-3 w-3 shrink-0"
            style={{ color: "var(--accent-danger)" }}
            aria-hidden="true"
          />
          <span className="min-w-0 break-words">{error}</span>
        </div>
      ) : null}

      {resolvedState === "saved" ? (
        <div
          data-testid={`learned-skill-saved-${proposal.id}`}
          className="mt-2 flex items-center gap-1.5 text-[11px] font-medium"
          style={{ color: "var(--accent-success)" }}
        >
          <CheckCircle2 className="h-3.5 w-3.5 shrink-0" aria-hidden="true" />
          <span className="min-w-0 truncate">
            Saved to learned skills
            {savedEntry?.skillPath ? ` (${savedEntry.skillPath})` : ""}
          </span>
        </div>
      ) : resolvedState === "discarded" ? (
        <div
          data-testid={`learned-skill-discarded-${proposal.id}`}
          className="mt-2 text-[11px]"
          style={{ color: "var(--text-muted)" }}
        >
          Discarded proposal.
        </div>
      ) : (
        <div className="mt-2.5 flex items-center justify-end gap-1.5">
          <button
            type="button"
            disabled={busy}
            onClick={() => onDiscard(proposal.id)}
            aria-label={`Discard learned skill ${proposal.title}`}
            className="glass-pill inline-flex h-6 items-center gap-1 rounded-[var(--radius-sm)] px-2 text-[11px] font-medium text-[var(--text-secondary)] hover:text-[var(--text-primary)] disabled:opacity-50"
          >
            <Trash2 className="h-3 w-3" aria-hidden="true" />
            Discard
          </button>
          <button
            type="button"
            disabled={busy}
            onClick={() => onSave(proposal.id)}
            aria-label={`Save learned skill ${proposal.title}`}
            className="glass-cta inline-flex h-6 items-center gap-1 rounded-[var(--radius-sm)] px-2.5 text-[11px] font-semibold disabled:opacity-50"
          >
            {busy ? (
              <Loader2 className="h-3 w-3 animate-spin" aria-hidden="true" />
            ) : (
              <BookmarkPlus className="h-3 w-3" aria-hidden="true" />
            )}
            {busy ? "Saving…" : "Save"}
          </button>
        </div>
      )}
    </section>
  );
}

export default LearnedSkillCard;
