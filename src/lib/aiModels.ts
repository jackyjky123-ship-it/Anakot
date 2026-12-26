import type { AiProviderId } from "../types/agent";

/** Human-readable provider labels shared by the chat, terminal, and logs. */
export const AI_PROVIDER_LABELS: Record<AiProviderId, string> = {
  claude: "Claude Code",
  codex: "Codex",
  agy: "Antigravity",
  opencode: "OpenCode",
};

export interface AiModelOption {
  /** CLI model id passed to the provider; empty string means CLI default. */
  id: string;
  label: string;
  hint?: string;
}

/**
 * Suggested model ids per provider. An empty id keeps the provider CLI's own
 * default. Users can always choose "Custom model…" to pass any model id the
 * installed CLI supports.
 */
export const AI_MODEL_OPTIONS: Record<AiProviderId, readonly AiModelOption[]> = {
  claude: [
    { id: "", label: "CLI default", hint: "Use Claude Code's configured default" },
    { id: "sonnet", label: "Claude Sonnet", hint: "Latest Claude Sonnet alias" },
    { id: "opus", label: "Claude Opus", hint: "Latest Claude Opus alias" },
    { id: "fable", label: "Claude Fable", hint: "Latest Claude Fable alias" },
    { id: "haiku", label: "Claude Haiku", hint: "Fastest Claude Haiku alias" },
  ],
  codex: [
    { id: "", label: "CLI default", hint: "Use Codex's configured default" },
    { id: "gpt-5.3-codex", label: "GPT-5.3 Codex", hint: "Codex-optimized GPT-5.3" },
    {
      id: "gpt-5.3-codex-spark",
      label: "GPT-5.3 Codex Spark",
      hint: "Fast Codex-optimized GPT-5.3",
    },
    { id: "gpt-5.4", label: "GPT-5.4", hint: "OpenAI GPT-5.4" },
    { id: "gpt-5.4-pro", label: "GPT-5.4 Pro", hint: "OpenAI GPT-5.4 Pro" },
  ],
  agy: [
    { id: "", label: "CLI default", hint: "Use Antigravity's configured default" },
    {
      id: "gemini-4-neon-high",
      label: "Gemini 4 Neon (High)",
      hint: "Google Gemini 4 Neon (High)",
    },
    {
      id: "gemini-helium-high",
      label: "Gemini Helium (High)",
      hint: "Google Gemini Helium (High)",
    },
    {
      id: "claude-sonnet-5-5-high",
      label: "Claude Sonnet 5.5 (High)",
      hint: "Anthropic Claude Sonnet 5.5 (High)",
    },
    {
      id: "claude-opus-5-5-high",
      label: "Claude Opus 5.5 (High)",
      hint: "Anthropic Claude Opus 5.5 (High)",
    },
  ],
  opencode: [
    { id: "", label: "CLI default", hint: "Use OpenCode's configured default" },
    {
      id: "anthropic/claude-sonnet-4-5",
      label: "Claude Sonnet 4.5",
      hint: "Anthropic via OpenCode",
    },
    {
      id: "anthropic/claude-opus-4-1",
      label: "Claude Opus 4.1",
      hint: "Anthropic via OpenCode",
    },
    { id: "openai/gpt-5", label: "GPT-5", hint: "OpenAI via OpenCode" },
    {
      id: "google/gemini-3-pro",
      label: "Gemini 3 Pro",
      hint: "Google via OpenCode",
    },
  ],
};

export const CUSTOM_MODEL_VALUE = "__custom__";

export function isKnownAiModel(
  providerId: AiProviderId,
  modelId: string | undefined
): boolean {
  const id = (modelId ?? "").trim();
  if (!id) return true;
  return AI_MODEL_OPTIONS[providerId].some((option) => option.id === id);
}

export function aiModelLabel(
  providerId: AiProviderId,
  modelId: string | undefined
): string {
  const id = (modelId ?? "").trim();
  if (!id) return "CLI default";
  const option = AI_MODEL_OPTIONS[providerId].find((item) => item.id === id);
  return option?.label ?? id;
}
