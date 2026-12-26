import { useState } from "react";
import { Check, HelpCircle, Send } from "lucide-react";
import type { AgentQuestion } from "../../types/agent";

export interface ChatQuestionCardProps {
  questions: readonly AgentQuestion[];
  answered?: boolean;
  onSubmitAnswer: (answerText: string) => void;
}

export function ChatQuestionCard({
  questions,
  answered = false,
  onSubmitAnswer,
}: ChatQuestionCardProps) {
  const [selections, setSelections] = useState<Record<string, string[]>>({});
  const [submitted, setSubmitted] = useState(answered);

  if (questions.length === 0) return null;

  const toggleOption = (q: AgentQuestion, label: string) => {
    if (submitted) return;
    if (!q.multiSelect && questions.length === 1) {
      setSelections({ [q.id]: [label] });
      setSubmitted(true);
      onSubmitAnswer(label);
      return;
    }
    setSelections((prev) => {
      const current = prev[q.id] ?? [];
      if (q.multiSelect) {
        const next = current.includes(label)
          ? current.filter((item) => item !== label)
          : [...current, label];
        return { ...prev, [q.id]: next };
      }
      return { ...prev, [q.id]: [label] };
    });
  };

  const hasAnySelection = questions.some(
    (q) => (selections[q.id]?.length ?? 0) > 0
  );

  const handleConfirm = () => {
    if (submitted || !hasAnySelection) return;
    const summary = questions
      .map((q) => {
        const picked = selections[q.id] ?? [];
        if (picked.length === 0) return null;
        return questions.length === 1
          ? picked.join(", ")
          : `${q.header ?? q.question}: ${picked.join(", ")}`;
      })
      .filter(Boolean)
      .join("\n");
    if (!summary) return;
    setSubmitted(true);
    onSubmitAnswer(summary);
  };

  const needsConfirmButton =
    questions.length > 1 || questions.some((q) => q.multiSelect);

  return (
    <div
      data-testid="chat-question-card"
      className="mt-2 space-y-2.5 rounded-[var(--radius-md)] border p-2.5"
      style={{
        backgroundColor: "rgba(24, 24, 37, 0.80)",
        borderColor: "var(--border-crimson)",
      }}
    >
      {questions.map((q) => {
        const picked = selections[q.id] ?? [];
        return (
          <div key={q.id} className="space-y-1.5">
            <div className="flex items-start gap-1.5">
              <HelpCircle
                className="mt-0.5 h-3.5 w-3.5 shrink-0"
                style={{ color: "var(--accent-crimson-soft)" }}
                aria-hidden="true"
              />
              <div className="min-w-0">
                {q.header ? (
                  <span
                    className="block text-[10px] font-semibold uppercase tracking-wide"
                    style={{ color: "var(--accent-crimson-soft)" }}
                  >
                    {q.header}
                  </span>
                ) : null}
                <p
                  className="m-0 text-xs font-semibold"
                  style={{ color: "var(--text-primary)" }}
                >
                  {q.question}
                </p>
              </div>
            </div>

            <div className="space-y-1">
              {q.options.map((opt) => {
                const isSelected = picked.includes(opt.label);
                return (
                  <button
                    key={opt.label}
                    type="button"
                    disabled={submitted}
                    aria-pressed={isSelected}
                    onClick={() => toggleOption(q, opt.label)}
                    className={[
                      "flex w-full items-start gap-2 rounded-[var(--radius-sm)] px-2.5 py-1.5 text-left text-xs transition-all disabled:opacity-60",
                      isSelected
                        ? "glass-pill-active"
                        : "glass-pill text-[var(--text-primary)]",
                    ].join(" ")}
                  >
                    <span className="mt-0.5 flex h-3.5 w-3.5 shrink-0 items-center justify-center rounded-full border border-current">
                      {isSelected ? (
                        <Check className="h-2.5 w-2.5" aria-hidden="true" />
                      ) : null}
                    </span>
                    <span className="min-w-0 flex-1">
                      <span className="flex items-center gap-1.5 font-medium">
                        <span>{opt.label}</span>
                        {opt.recommended ? (
                          <span
                            className="rounded px-1 py-0.5 text-[9.5px] font-semibold leading-none"
                            style={{
                              backgroundColor: "rgba(225, 29, 72, 0.25)",
                              color: "var(--accent-crimson-soft)",
                            }}
                          >
                            Recommended
                          </span>
                        ) : null}
                      </span>
                      {opt.description ? (
                        <span
                          className="mt-0.5 block text-[11px]"
                          style={{ color: "var(--text-muted)" }}
                        >
                          {opt.description}
                        </span>
                      ) : null}
                    </span>
                  </button>
                );
              })}
            </div>
          </div>
        );
      })}

      {needsConfirmButton && !submitted ? (
        <button
          type="button"
          disabled={!hasAnySelection}
          onClick={handleConfirm}
          className="glass-cta inline-flex h-7 w-full items-center justify-center gap-1.5 rounded-[var(--radius-sm)] px-3 text-xs font-semibold disabled:opacity-40"
        >
          <Send className="h-3 w-3" aria-hidden="true" />
          Confirm choice
        </button>
      ) : null}
    </div>
  );
}

export default ChatQuestionCard;
