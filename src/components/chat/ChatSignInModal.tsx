import {
  useEffect,
  useMemo,
  useRef,
  useState,
  type FormEvent,
  type KeyboardEvent as ReactKeyboardEvent,
} from "react";
import {
  ArrowDown,
  ArrowLeft,
  ArrowUp,
  Check,
  CheckCircle2,
  ChevronDown,
  ChevronRight,
  ClipboardPaste,
  Copy,
  CornerDownLeft,
  ExternalLink,
  Eye,
  EyeOff,
  KeyRound,
  Keyboard,
  Loader2,
  LogIn,
  RotateCcw,
  Search,
  Send,
  Terminal,
  X,
  XCircle,
} from "lucide-react";
import type { AiProviderId } from "../../types/agent";

export type SignInModalStatus =
  | "choose_target"
  | "running"
  | "succeeded"
  | "failed";

export interface ChatSignInModalProps {
  open: boolean;
  providerId?: AiProviderId;
  providerName: string;
  selectedTarget?: string | null;
  status: SignInModalStatus;
  output: string;
  errorMessage?: string | null;
  onStartWithTarget?: (target?: string) => void;
  onBackToTargets?: () => void;
  onSubmitInput: (data: string) => void;
  onOpenTerminal?: () => void;
  onRetry?: () => void;
  onCancel: () => void;
  onClose: () => void;
}

interface OpenCodeTargetOption {
  id: string;
  name: string;
  subtitle: string;
  badge: string;
}

const OPENCODE_TARGETS: readonly OpenCodeTargetOption[] = [
  {
    id: "anthropic",
    name: "Anthropic",
    subtitle: "Claude Sonnet, Opus & Haiku",
    badge: "Popular",
  },
  {
    id: "openai",
    name: "OpenAI",
    subtitle: "GPT-5 & Codex models",
    badge: "Popular",
  },
  {
    id: "google",
    name: "Google Gemini",
    subtitle: "Gemini Pro & Flash models",
    badge: "API / OAuth",
  },
  {
    id: "openrouter",
    name: "OpenRouter",
    subtitle: "100+ models with one API key",
    badge: "Gateway",
  },
  {
    id: "github-copilot",
    name: "GitHub Copilot",
    subtitle: "Sign in with GitHub OAuth",
    badge: "OAuth",
  },
  {
    id: "deepseek",
    name: "DeepSeek",
    subtitle: "DeepSeek Chat & Reasoner",
    badge: "API Key",
  },
  {
    id: "groq",
    name: "Groq",
    subtitle: "Ultra-fast Llama & Qwen inference",
    badge: "API Key",
  },
  {
    id: "xai",
    name: "xAI",
    subtitle: "Grok models",
    badge: "API Key",
  },
];

const ANSI_REGEX =
  // eslint-disable-next-line no-control-regex
  /\u001b(?:\][^\u0007\u001b]*(?:\u0007|\u001b\\)|\[[0-9;?]*[ -/]*[@-~]|[()][A-Z0-9])/g;

export function stripAnsi(text: string): string {
  return text
    .replace(ANSI_REGEX, "")
    .replace(/\r\n/g, "\n")
    .replace(/\r/g, "\n");
}

/**
 * Extract unique HTTP(S) URLs from PTY output, rejoining URLs that wrapped
 * across terminal lines (common with long OAuth authorization URLs).
 */
export function extractUrls(text: string): string[] {
  const lines = text.split("\n");
  const stitched: string[] = [];

  for (const rawLine of lines) {
    const trimmed = rawLine.trim();
    const prev = stitched[stitched.length - 1];
    if (
      prev &&
      /https?:\/\/\S+$/.test(prev) &&
      trimmed.length > 0 &&
      !/^https?:\/\//i.test(trimmed) &&
      /^[A-Za-z0-9\-._~:/?#[\]@!$&'()*+,;=%]+$/.test(trimmed) &&
      (/[=?&%/_-]/.test(trimmed) || prev.length >= 60)
    ) {
      stitched[stitched.length - 1] = prev + trimmed;
    } else {
      stitched.push(rawLine);
    }
  }

  const joined = stitched.join("\n");
  const matches = joined.match(/https?:\/\/[^\s"'<>)\]]+/g) ?? [];
  const unique = new Set<string>();
  for (const raw of matches) {
    const cleaned = raw.replace(/[.,;:!?]+$/, "");
    if (cleaned) unique.add(cleaned);
  }
  return Array.from(unique);
}

/**
 * Extract an OAuth / device verification code from CLI output (e.g. "ABCD-1234"
 * or "Enter code: WXYZ-9876") while ignoring common false positives.
 */
export function extractDeviceCode(text: string): string | null {
  const labeledMatch = text.match(
    /(?:one-time|verification|device|user)?\s*code\s*(?:is|:)\s*[`"'*]?\s*([A-Z0-9]{3,6}-[A-Z0-9]{3,6}|[A-Z0-9]{6,10})\b/i
  );
  if (labeledMatch?.[1]) {
    return labeledMatch[1].toUpperCase();
  }

  for (const line of text.split("\n")) {
    const trimmed = line.trim();
    if (/^[A-Z0-9]{4}-[A-Z0-9]{4}$/.test(trimmed) && /[A-Z]/.test(trimmed)) {
      return trimmed;
    }
  }
  return null;
}

type SignInPromptKind = "oauth" | "api_key" | "menu" | "waiting";

function detectSignInPromptKind(
  cleanOutput: string,
  urls: string[],
  deviceCode: string | null
): SignInPromptKind {
  if (urls.length > 0 || deviceCode) return "oauth";
  const tail = cleanOutput.slice(-600);
  if (
    /\b(api[\s_-]?key|access[\s_-]?token|secret[\s_-]?key|enter your .*key|paste your .*key)\b/i.test(
      tail
    )
  ) {
    return "api_key";
  }
  if (
    /(↑\/↓|to select|select provider|choose|○\s+\S|●\s+\S|❯\s+\S)/i.test(tail)
  ) {
    return "menu";
  }
  return "waiting";
}

function copyText(text: string): Promise<boolean> {
  if (
    typeof navigator !== "undefined" &&
    navigator.clipboard &&
    typeof navigator.clipboard.writeText === "function"
  ) {
    return navigator.clipboard
      .writeText(text)
      .then(() => true)
      .catch(() => false);
  }
  return Promise.resolve(false);
}

export function ChatSignInModal({
  open,
  providerId,
  providerName,
  selectedTarget,
  status,
  output,
  errorMessage,
  onStartWithTarget,
  onBackToTargets,
  onSubmitInput,
  onOpenTerminal,
  onRetry,
  onCancel,
  onClose,
}: ChatSignInModalProps) {
  const [inputValue, setInputValue] = useState("");
  const [maskInput, setMaskInput] = useState(false);
  const [targetFilter, setTargetFilter] = useState("");
  const [copiedKey, setCopiedKey] = useState<string | null>(null);
  const [showLog, setShowLog] = useState(false);
  const [terminalFocused, setTerminalFocused] = useState(false);
  const [pasteError, setPasteError] = useState<string | null>(null);
  const logRef = useRef<HTMLPreElement | null>(null);
  const copiedTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);

  const cleanOutput = useMemo(() => stripAnsi(output), [output]);
  const urls = useMemo(() => extractUrls(cleanOutput), [cleanOutput]);
  const deviceCode = useMemo(
    () => extractDeviceCode(cleanOutput),
    [cleanOutput]
  );

  const isChoosing = status === "choose_target";
  const isRunning = status === "running";
  const promptKind = useMemo(
    () => detectSignInPromptKind(cleanOutput, urls, deviceCode),
    [cleanOutput, urls, deviceCode]
  );

  // Automatically mask input when CLI explicitly prompts for an API key.
  useEffect(() => {
    if (promptKind === "api_key") {
      setMaskInput(true);
    } else if (promptKind === "oauth" || promptKind === "menu") {
      setMaskInput(false);
    }
  }, [promptKind]);

  const hasActionableAuth = urls.length > 0 || Boolean(deviceCode);
  const logExpanded =
    showLog ||
    status === "failed" ||
    (isRunning && (!hasActionableAuth || promptKind === "menu"));

  useEffect(() => {
    if (!logExpanded || !logRef.current) return;
    logRef.current.scrollTop = logRef.current.scrollHeight;
  }, [cleanOutput, logExpanded]);

  useEffect(() => {
    if (!open) return;
    const handleKey = (event: KeyboardEvent) => {
      if (event.key === "Escape" && !isRunning) {
        onClose();
      }
    };
    document.addEventListener("keydown", handleKey);
    return () => document.removeEventListener("keydown", handleKey);
  }, [open, isRunning, onClose]);

  useEffect(
    () => () => {
      if (copiedTimerRef.current) clearTimeout(copiedTimerRef.current);
    },
    []
  );

  const filteredTargets = useMemo(() => {
    const q = targetFilter.trim().toLowerCase();
    if (!q) return OPENCODE_TARGETS;
    return OPENCODE_TARGETS.filter(
      (t) =>
        t.name.toLowerCase().includes(q) ||
        t.id.toLowerCase().includes(q) ||
        t.subtitle.toLowerCase().includes(q)
    );
  }, [targetFilter]);

  if (!open) return null;

  const triggerCopy = async (key: string, text: string) => {
    const ok = await copyText(text);
    if (!ok) return;
    setCopiedKey(key);
    if (copiedTimerRef.current) clearTimeout(copiedTimerRef.current);
    copiedTimerRef.current = setTimeout(() => setCopiedKey(null), 1800);
  };

  const handlePaste = async () => {
    setPasteError(null);
    if (
      typeof navigator === "undefined" ||
      !navigator.clipboard ||
      typeof navigator.clipboard.readText !== "function"
    ) {
      setPasteError("Clipboard paste unavailable; press Ctrl+V instead.");
      return;
    }
    try {
      const text = (await navigator.clipboard.readText()).trim();
      if (text) setInputValue(text);
    } catch {
      setPasteError("Could not read clipboard; press Ctrl+V in the field.");
    }
  };

  const handleSubmit = (event: FormEvent) => {
    event.preventDefault();
    if (!isRunning) return;
    onSubmitInput(`${inputValue}\n`);
    setInputValue("");
  };

  const handleTerminalKeyDown = (
    event: ReactKeyboardEvent<HTMLPreElement>
  ) => {
    if (!isRunning) return;
    if (event.ctrlKey && event.key.toLowerCase() === "c") {
      event.preventDefault();
      event.stopPropagation();
      onSubmitInput("\u0003");
      return;
    }
    if (event.metaKey || event.ctrlKey || event.altKey) return;

    const map: Record<string, string> = {
      ArrowUp: "\u001b[A",
      ArrowDown: "\u001b[B",
      ArrowRight: "\u001b[C",
      ArrowLeft: "\u001b[D",
      Enter: "\r",
      Backspace: "\x7f",
      Tab: "\t",
      Escape: "\u001b",
    };

    const mapped = map[event.key];
    if (mapped) {
      event.preventDefault();
      event.stopPropagation();
      onSubmitInput(mapped);
      return;
    }

    if (event.key.length === 1) {
      event.preventDefault();
      event.stopPropagation();
      onSubmitInput(event.key);
    }
  };

  const primaryUrl = urls[0] ?? null;
  const extraUrls = urls.slice(1);

  const stepState = {
    start: isChoosing
      ? "active"
      : cleanOutput.trim().length > 0 || !isRunning
        ? "done"
        : "active",
    authorize:
      status === "succeeded"
        ? "done"
        : status === "failed"
          ? "error"
          : isChoosing
            ? "pending"
            : cleanOutput.trim().length > 0
              ? "active"
              : "pending",
    connected:
      status === "succeeded"
        ? "done"
        : status === "failed"
          ? "error"
          : "pending",
  } as const;

  const steps: ReadonlyArray<{
    id: string;
    label: string;
    state: "pending" | "active" | "done" | "error";
  }> = [
    {
      id: "start",
      label: providerId === "opencode" ? "1. Choose" : "1. Start CLI",
      state: stepState.start,
    },
    { id: "authorize", label: "2. Authorize", state: stepState.authorize },
    { id: "connected", label: "3. Connected", state: stepState.connected },
  ];

  const subtitleText = isChoosing
    ? "Pick the AI provider you want OpenCode to connect with."
    : isRunning
      ? promptKind === "oauth"
        ? "Complete sign-in in your browser, then return here."
        : promptKind === "api_key"
          ? "Paste your API key below to finish connecting."
          : promptKind === "menu"
            ? "Click the interactive terminal below and use ↑/↓ + Enter (or type to filter)."
            : selectedTarget
              ? `Connecting OpenCode to ${selectedTarget}…`
              : "Waiting for CLI sign-in prompt…"
      : status === "succeeded"
        ? "Account connected — refreshing models…"
        : "Sign-in did not complete.";

  const customTargetQuery = targetFilter.trim();

  return (
    <div
      data-testid="signin-modal-backdrop"
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/75 p-4"
      onMouseDown={(event) => {
        if (event.target === event.currentTarget && !isRunning) {
          onClose();
        }
      }}
    >
      <div
        role="dialog"
        aria-modal="true"
        aria-label={`Sign in to ${providerName}`}
        data-testid="chat-signin-modal"
        className="glass-popover flex max-h-[88vh] w-full max-w-[540px] flex-col overflow-hidden rounded-[var(--radius-md)] text-[var(--text-primary)]"
        style={{ backgroundColor: "var(--bg-panel)" }}
      >
        {/* Header */}
        <header
          className="flex items-center justify-between gap-2 border-b px-4 py-3"
          style={{
            backgroundColor: "var(--bg-header)",
            borderColor: "var(--border-subtle)",
          }}
        >
          <div className="flex min-w-0 items-center gap-2.5">
            <div
              className="flex h-7 w-7 shrink-0 items-center justify-center rounded-[var(--radius-sm)] border"
              style={{
                backgroundColor:
                  status === "succeeded"
                    ? "rgba(88, 185, 137, 0.14)"
                    : status === "failed"
                      ? "rgba(217, 38, 75, 0.16)"
                      : "var(--bg-surface)",
                borderColor:
                  status === "succeeded"
                    ? "rgba(88, 185, 137, 0.4)"
                    : status === "failed"
                      ? "var(--border-crimson)"
                      : "var(--border-strong)",
                color:
                  status === "succeeded"
                    ? "var(--accent-success)"
                    : status === "failed"
                      ? "var(--accent-crimson-soft)"
                      : "var(--accent-crimson-soft)",
              }}
            >
              {status === "succeeded" ? (
                <CheckCircle2 className="h-4 w-4" aria-hidden="true" />
              ) : status === "failed" ? (
                <XCircle className="h-4 w-4" aria-hidden="true" />
              ) : (
                <LogIn className="h-4 w-4" aria-hidden="true" />
              )}
            </div>
            <div className="min-w-0">
              <h2 className="m-0 truncate text-[13px] font-semibold">
                Sign in to {providerName}
                {selectedTarget ? (
                  <span
                    className="ml-1.5 font-mono text-[11px] font-normal"
                    style={{ color: "var(--text-muted)" }}
                  >
                    / {selectedTarget}
                  </span>
                ) : null}
              </h2>
              <p
                className="m-0 flex items-center gap-1.5 text-[11px]"
                style={{ color: "var(--text-muted)" }}
              >
                {isRunning ? (
                  <Loader2
                    className="h-3 w-3 shrink-0 animate-spin"
                    aria-hidden="true"
                  />
                ) : null}
                <span className="truncate">{subtitleText}</span>
              </p>
            </div>
          </div>

          <button
            type="button"
            onClick={isRunning ? onCancel : onClose}
            aria-label={isRunning ? "Cancel sign-in" : "Close sign-in modal"}
            className="flex h-6 w-6 shrink-0 items-center justify-center rounded-[var(--radius-sm)] text-[var(--text-muted)] transition-colors hover:bg-[var(--bg-surface1)] hover:text-[var(--text-primary)]"
          >
            <X className="h-3.5 w-3.5" aria-hidden="true" />
          </button>
        </header>

        {/* Clean 3-step studio progress bar */}
        <div
          className="grid grid-cols-3 border-b"
          style={{
            backgroundColor: "var(--bg-sunken)",
            borderColor: "var(--border-subtle)",
          }}
        >
          {steps.map((step) => {
            const isDone = step.state === "done";
            const isActive = step.state === "active";
            const isError = step.state === "error";
            return (
              <div
                key={step.id}
                className="flex items-center justify-center gap-1.5 border-r px-2.5 py-2 text-[11px] font-medium last:border-r-0"
                style={{
                  borderColor: "var(--border-subtle)",
                  color: isDone
                    ? "var(--accent-success)"
                    : isError
                      ? "var(--accent-crimson-soft)"
                      : isActive
                        ? "var(--text-primary)"
                        : "var(--text-muted)",
                  boxShadow: isActive
                    ? "inset 0 -2px 0 0 var(--accent-crimson)"
                    : undefined,
                }}
              >
                {isDone ? (
                  <CheckCircle2 className="h-3 w-3 shrink-0" aria-hidden="true" />
                ) : isError ? (
                  <XCircle className="h-3 w-3 shrink-0" aria-hidden="true" />
                ) : isActive && isRunning ? (
                  <Loader2
                    className="h-3 w-3 shrink-0 animate-spin"
                    style={{ color: "var(--accent-crimson-soft)" }}
                    aria-hidden="true"
                  />
                ) : null}
                <span className="truncate">{step.label}</span>
              </div>
            );
          })}
        </div>

        {/* Body */}
        <div className="min-h-0 flex-1 space-y-3 overflow-y-auto p-4">
          {/* OpenCode 1-Click Provider Picker (skips ugly CLI TUI list!) */}
          {isChoosing ? (
            <div data-testid="opencode-target-picker" className="space-y-3">
              <div className="relative flex items-center">
                <Search
                  className="pointer-events-none absolute left-2.5 h-3.5 w-3.5"
                  style={{ color: "var(--text-muted)" }}
                  aria-hidden="true"
                />
                <input
                  type="text"
                  autoFocus
                  aria-label="Filter OpenCode providers"
                  value={targetFilter}
                  onChange={(e) => setTargetFilter(e.target.value)}
                  onKeyDown={(e) => {
                    if (e.key === "Enter" && customTargetQuery) {
                      e.preventDefault();
                      const exact =
                        filteredTargets[0]?.id ?? customTargetQuery;
                      onStartWithTarget?.(exact);
                    }
                  }}
                  placeholder="Search provider (e.g. anthropic, openai, google, openrouter)…"
                  className="h-8 w-full rounded-[var(--radius-sm)] border pl-8 pr-2.5 text-xs outline-none transition-colors focus:border-[var(--accent-crimson)]"
                  style={{
                    backgroundColor: "var(--bg-sunken)",
                    borderColor: "var(--border-subtle)",
                    color: "var(--text-primary)",
                  }}
                />
              </div>

              <div className="grid grid-cols-2 gap-1.5">
                {filteredTargets.map((target) => (
                  <button
                    key={target.id}
                    type="button"
                    onClick={() => onStartWithTarget?.(target.id)}
                    className="group flex flex-col gap-0.5 rounded-[var(--radius-sm)] border p-2.5 text-left transition-colors hover:border-[var(--accent-crimson)] hover:bg-[var(--bg-surface1)]"
                    style={{
                      backgroundColor: "var(--bg-surface)",
                      borderColor: "var(--border-subtle)",
                    }}
                  >
                    <div className="flex items-center justify-between gap-1.5">
                      <span
                        className="truncate text-xs font-semibold"
                        style={{ color: "var(--text-primary)" }}
                      >
                        {target.name}
                      </span>
                      <span
                        className="shrink-0 rounded-[2px] border px-1 py-0.5 text-[9.5px] font-medium leading-none"
                        style={{
                          backgroundColor: "var(--bg-sunken)",
                          borderColor: "var(--border-subtle)",
                          color: "var(--text-muted)",
                        }}
                      >
                        {target.badge}
                      </span>
                    </div>
                    <span
                      className="truncate text-[10.5px]"
                      style={{ color: "var(--text-muted)" }}
                    >
                      {target.subtitle}
                    </span>
                  </button>
                ))}
              </div>

              {customTargetQuery &&
              !filteredTargets.some((t) => t.id === customTargetQuery) ? (
                <button
                  type="button"
                  onClick={() => onStartWithTarget?.(customTargetQuery)}
                  className="glass-cta flex h-8 w-full items-center justify-center gap-1.5 rounded-[var(--radius-sm)] px-3 text-xs font-semibold"
                >
                  <LogIn className="h-3.5 w-3.5" aria-hidden="true" />
                  Connect custom provider “{customTargetQuery}”
                </button>
              ) : null}

              <div className="flex items-center justify-between border-t pt-2.5 text-[11px]" style={{ borderColor: "var(--border-subtle)" }}>
                <span style={{ color: "var(--text-muted)" }}>
                  Need a different provider from OpenCode?
                </span>
                <button
                  type="button"
                  onClick={() => onStartWithTarget?.(undefined)}
                  className="font-medium text-[var(--text-secondary)] underline underline-offset-2 hover:text-[var(--text-primary)]"
                >
                  Browse full CLI list
                </button>
              </div>
            </div>
          ) : null}

          {/* Success banner */}
          {status === "succeeded" ? (
            <div
              className="flex items-start gap-2.5 rounded-[var(--radius-sm)] border p-3"
              style={{
                backgroundColor: "rgba(88, 185, 137, 0.10)",
                borderColor: "rgba(88, 185, 137, 0.35)",
              }}
            >
              <CheckCircle2
                className="mt-0.5 h-4 w-4 shrink-0"
                style={{ color: "var(--accent-success)" }}
                aria-hidden="true"
              />
              <div className="min-w-0 space-y-0.5">
                <p
                  className="m-0 text-xs font-semibold"
                  style={{ color: "var(--text-primary)" }}
                >
                  Signed in to {providerName}
                </p>
                <p
                  className="m-0 text-[11px]"
                  style={{ color: "var(--text-secondary)" }}
                >
                  Provider credentials were verified and live models are being
                  refreshed automatically.
                </p>
              </div>
            </div>
          ) : null}

          {/* Failure banner */}
          {status === "failed" ? (
            <div
              role="alert"
              className="flex items-start gap-2.5 rounded-[var(--radius-sm)] border p-3"
              style={{
                backgroundColor: "rgba(217, 38, 75, 0.12)",
                borderColor: "var(--border-crimson)",
              }}
            >
              <XCircle
                className="mt-0.5 h-4 w-4 shrink-0"
                style={{ color: "var(--accent-crimson-soft)" }}
                aria-hidden="true"
              />
              <div className="min-w-0 space-y-0.5">
                <p
                  className="m-0 text-xs font-semibold"
                  style={{ color: "var(--text-primary)" }}
                >
                  Sign-in failed
                </p>
                <p
                  className="m-0 text-[11px] break-words"
                  style={{ color: "var(--accent-crimson-soft)" }}
                >
                  {errorMessage ||
                    "The CLI login process exited before authentication finished."}
                </p>
              </div>
            </div>
          ) : null}

          {/* Primary OAuth Browser Sign-In Link Card */}
          {primaryUrl ? (
            <div
              className="space-y-2 rounded-[var(--radius-sm)] border p-3"
              style={{
                backgroundColor: "var(--bg-sunken)",
                borderColor: "var(--border-strong)",
              }}
            >
              <div className="flex items-center justify-between gap-2">
                <span
                  className="text-[11px] font-semibold"
                  style={{ color: "var(--text-primary)" }}
                >
                  Browser authorization
                </span>
                <button
                  type="button"
                  onClick={() => void triggerCopy("url", primaryUrl)}
                  aria-label="Copy sign-in link"
                  className="glass-pill inline-flex h-6 items-center gap-1 rounded-[var(--radius-sm)] px-2 text-[10.5px] font-medium text-[var(--text-secondary)] hover:text-white"
                >
                  {copiedKey === "url" ? (
                    <>
                      <Check
                        className="h-3 w-3"
                        style={{ color: "var(--accent-success)" }}
                        aria-hidden="true"
                      />
                      Copied
                    </>
                  ) : (
                    <>
                      <Copy className="h-3 w-3" aria-hidden="true" />
                      Copy link
                    </>
                  )}
                </button>
              </div>

              <a
                href={primaryUrl}
                target="_blank"
                rel="noopener noreferrer"
                data-testid="signin-browser-action"
                className="glass-cta flex h-8 w-full items-center justify-center gap-1.5 rounded-[var(--radius-sm)] px-3 text-xs font-semibold no-underline"
              >
                <ExternalLink className="h-3.5 w-3.5" aria-hidden="true" />
                Open Sign-In Page in Browser
              </a>

              <a
                href={primaryUrl}
                target="_blank"
                rel="noopener noreferrer"
                className="block truncate font-mono text-[10.5px] underline decoration-dotted underline-offset-2"
                style={{ color: "var(--text-secondary)" }}
                title={primaryUrl}
              >
                {primaryUrl}
              </a>

              {extraUrls.length > 0 ? (
                <div className="space-y-1 pt-1">
                  {extraUrls.map((url) => (
                    <a
                      key={url}
                      href={url}
                      target="_blank"
                      rel="noopener noreferrer"
                      className="block truncate font-mono text-[10.5px] underline decoration-dotted"
                      style={{ color: "var(--text-muted)" }}
                      title={url}
                    >
                      {url}
                    </a>
                  ))}
                </div>
              ) : null}
            </div>
          ) : null}

          {/* Device / One-Time Verification Code Card */}
          {deviceCode ? (
            <div
              className="flex items-center justify-between gap-3 rounded-[var(--radius-sm)] border p-3"
              style={{
                backgroundColor: "var(--bg-sunken)",
                borderColor: "var(--border-crimson)",
              }}
            >
              <div className="min-w-0 space-y-0.5">
                <span
                  className="flex items-center gap-1 text-[10.5px] font-medium"
                  style={{ color: "var(--text-muted)" }}
                >
                  <KeyRound className="h-3 w-3" aria-hidden="true" />
                  Verification code
                </span>
                <div
                  data-testid="signin-device-code"
                  className="font-mono text-lg font-bold tracking-[0.16em] tabular-nums"
                  style={{ color: "var(--text-primary)" }}
                >
                  {deviceCode}
                </div>
              </div>

              <button
                type="button"
                onClick={() => void triggerCopy("code", deviceCode)}
                aria-label="Copy verification code"
                className="glass-pill inline-flex h-8 shrink-0 items-center gap-1.5 rounded-[var(--radius-sm)] px-2.5 text-xs font-medium text-[var(--text-primary)]"
              >
                {copiedKey === "code" ? (
                  <>
                    <Check
                      className="h-3.5 w-3.5"
                      style={{ color: "var(--accent-success)" }}
                      aria-hidden="true"
                    />
                    Copied
                  </>
                ) : (
                  <>
                    <Copy className="h-3.5 w-3.5" aria-hidden="true" />
                    Copy code
                  </>
                )}
              </button>
            </div>
          ) : null}

          {/* Interactive CLI Output (supports direct keyboard ↑/↓/Enter/typing when focused!) */}
          {!isChoosing ? (
            <div className="space-y-1.5">
              <div className="flex items-center justify-between gap-2">
                <button
                  type="button"
                  aria-expanded={logExpanded}
                  onClick={() => setShowLog((prev) => !prev)}
                  className="inline-flex items-center gap-1.5 rounded-[var(--radius-sm)] py-0.5 text-[11px] font-semibold text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                >
                  {logExpanded ? (
                    <ChevronDown className="h-3.5 w-3.5" aria-hidden="true" />
                  ) : (
                    <ChevronRight className="h-3.5 w-3.5" aria-hidden="true" />
                  )}
                  <Terminal className="h-3 w-3" aria-hidden="true" />
                  <span>
                    {promptKind === "menu"
                      ? "Interactive CLI Menu"
                      : "CLI Output"}
                  </span>
                </button>

                <div className="flex items-center gap-2">
                  {isRunning && logExpanded ? (
                    <span
                      className="inline-flex items-center gap-1 rounded-[2px] border px-1.5 py-0.5 text-[10px]"
                      style={{
                        backgroundColor: terminalFocused
                          ? "rgba(217, 38, 75, 0.14)"
                          : "var(--bg-sunken)",
                        borderColor: terminalFocused
                          ? "var(--border-crimson)"
                          : "var(--border-subtle)",
                        color: terminalFocused
                          ? "var(--accent-crimson-soft)"
                          : "var(--text-muted)",
                      }}
                    >
                      <Keyboard className="h-2.5 w-2.5" aria-hidden="true" />
                      {terminalFocused
                        ? "Keyboard active (↑/↓/Enter)"
                        : "Click box to type directly"}
                    </span>
                  ) : null}

                  {cleanOutput.trim().length > 0 ? (
                    <button
                      type="button"
                      onClick={() =>
                        void triggerCopy("log", cleanOutput.trim())
                      }
                      className="inline-flex items-center gap-1 rounded-[var(--radius-sm)] px-1.5 py-0.5 text-[10.5px] font-medium text-[var(--text-muted)] hover:text-[var(--text-primary)]"
                    >
                      {copiedKey === "log" ? (
                        <>
                          <Check
                            className="h-3 w-3"
                            style={{ color: "var(--accent-success)" }}
                            aria-hidden="true"
                          />
                          Copied
                        </>
                      ) : (
                        <>
                          <Copy className="h-3 w-3" aria-hidden="true" />
                          Copy
                        </>
                      )}
                    </button>
                  ) : null}
                </div>
              </div>

              {logExpanded ? (
                <pre
                  ref={logRef}
                  tabIndex={isRunning ? 0 : -1}
                  onFocus={() => setTerminalFocused(true)}
                  onBlur={() => setTerminalFocused(false)}
                  onKeyDown={handleTerminalKeyDown}
                  data-testid="signin-pty-output"
                  aria-label="Interactive CLI terminal output"
                  className="m-0 max-h-48 min-h-[96px] overflow-auto rounded-[var(--radius-sm)] border p-2.5 font-mono text-[11px] leading-relaxed whitespace-pre-wrap break-words outline-none transition-colors focus:border-[var(--accent-crimson)]"
                  style={{
                    backgroundColor: "var(--bg-sunken)",
                    borderColor: terminalFocused
                      ? "var(--accent-crimson)"
                      : "var(--border-subtle)",
                    color: "var(--text-primary)",
                  }}
                >
                  {cleanOutput.trim() || "Starting CLI login session…"}
                </pre>
              ) : null}
            </div>
          ) : null}

          {/* Context-aware Input Form (API Key / Auth Code / Reply) */}
          {isRunning ? (
            <form onSubmit={handleSubmit} className="space-y-2">
              <div className="flex items-center justify-between gap-2">
                <label
                  htmlFor="signin-pty-input"
                  className="text-[11px] font-semibold"
                  style={{ color: "var(--text-secondary)" }}
                >
                  {promptKind === "api_key"
                    ? "Paste your API key"
                    : promptKind === "oauth"
                      ? "Paste authorization code or callback URL (if prompted)"
                      : "Send response or paste code"}
                </label>
                <div className="flex items-center gap-1">
                  <button
                    type="button"
                    onClick={() => setMaskInput((v) => !v)}
                    aria-label={maskInput ? "Show input" : "Hide input"}
                    title={maskInput ? "Show value" : "Mask sensitive key"}
                    className="glass-pill inline-flex h-6 w-6 items-center justify-center rounded-[var(--radius-sm)] text-[var(--text-secondary)] hover:text-white"
                  >
                    {maskInput ? (
                      <EyeOff className="h-3 w-3" aria-hidden="true" />
                    ) : (
                      <Eye className="h-3 w-3" aria-hidden="true" />
                    )}
                  </button>
                  <button
                    type="button"
                    onClick={() => void handlePaste()}
                    aria-label="Paste from clipboard"
                    className="glass-pill inline-flex h-6 items-center gap-1 rounded-[var(--radius-sm)] px-2 text-[10.5px] font-medium text-[var(--text-secondary)] hover:text-white"
                  >
                    <ClipboardPaste className="h-3 w-3" aria-hidden="true" />
                    Paste
                  </button>
                </div>
              </div>

              <div className="flex items-center gap-1.5">
                <input
                  id="signin-pty-input"
                  type={maskInput ? "password" : "text"}
                  aria-label="Sign-in code or input"
                  value={inputValue}
                  onChange={(e) => setInputValue(e.target.value)}
                  placeholder={
                    promptKind === "api_key"
                      ? "sk-… (paste API key and press Enter)"
                      : promptKind === "oauth"
                        ? "Paste auth code or callback URL…"
                        : "Type response or paste code…"
                  }
                  className="h-8 min-w-0 flex-1 rounded-[var(--radius-sm)] border px-2.5 font-mono text-xs outline-none focus:border-[var(--accent-crimson)]"
                  style={{
                    backgroundColor: "var(--bg-sunken)",
                    borderColor: "var(--border-strong)",
                    color: "var(--text-primary)",
                  }}
                />
                <button
                  type="submit"
                  className="glass-cta inline-flex h-8 shrink-0 items-center gap-1.5 rounded-[var(--radius-sm)] px-3 text-xs font-semibold"
                >
                  <Send className="h-3 w-3" aria-hidden="true" />
                  Submit
                </button>
              </div>

              {pasteError ? (
                <p
                  className="m-0 text-[10.5px]"
                  style={{ color: "var(--accent-warning)" }}
                >
                  {pasteError}
                </p>
              ) : null}

              {/* Compact quick navigation keys for interactive CLI prompts */}
              <div
                className="flex flex-wrap items-center gap-1 pt-0.5"
                role="group"
                aria-label="CLI menu quick keys"
              >
                <span
                  className="mr-0.5 text-[10.5px]"
                  style={{ color: "var(--text-muted)" }}
                >
                  Quick keys:
                </span>
                <button
                  type="button"
                  title="Send Up arrow"
                  aria-label="Send Up arrow"
                  onClick={() => onSubmitInput("\u001b[A")}
                  className="glass-pill inline-flex h-6 items-center gap-1 rounded-[var(--radius-sm)] px-2 text-[10.5px] font-medium text-[var(--text-secondary)] hover:text-white"
                >
                  <ArrowUp className="h-3 w-3" aria-hidden="true" />
                  Up
                </button>
                <button
                  type="button"
                  title="Send Down arrow"
                  aria-label="Send Down arrow"
                  onClick={() => onSubmitInput("\u001b[B")}
                  className="glass-pill inline-flex h-6 items-center gap-1 rounded-[var(--radius-sm)] px-2 text-[10.5px] font-medium text-[var(--text-secondary)] hover:text-white"
                >
                  <ArrowDown className="h-3 w-3" aria-hidden="true" />
                  Down
                </button>
                <button
                  type="button"
                  title="Send Enter key"
                  onClick={() => onSubmitInput("\r")}
                  className="glass-pill inline-flex h-6 items-center gap-1 rounded-[var(--radius-sm)] px-2 text-[10.5px] font-medium text-[var(--text-secondary)] hover:text-white"
                >
                  <CornerDownLeft className="h-3 w-3" aria-hidden="true" />
                  Enter
                </button>
                <button
                  type="button"
                  title="Confirm Yes"
                  onClick={() => onSubmitInput("y\n")}
                  className="glass-pill inline-flex h-6 items-center rounded-[var(--radius-sm)] px-2 text-[10.5px] font-medium text-[var(--text-secondary)] hover:text-white"
                >
                  Yes
                </button>
                <button
                  type="button"
                  title="Confirm No"
                  onClick={() => onSubmitInput("n\n")}
                  className="glass-pill inline-flex h-6 items-center rounded-[var(--radius-sm)] px-2 text-[10.5px] font-medium text-[var(--text-secondary)] hover:text-white"
                >
                  No
                </button>
              </div>
            </form>
          ) : null}
        </div>

        {/* Footer */}
        <footer
          className="flex items-center justify-between gap-2 border-t px-4 py-2.5"
          style={{
            backgroundColor: "var(--bg-header)",
            borderColor: "var(--border-subtle)",
          }}
        >
          <div className="flex min-w-0 items-center gap-2">
            {providerId === "opencode" && !isChoosing && onBackToTargets ? (
              <button
                type="button"
                onClick={onBackToTargets}
                className="inline-flex items-center gap-1 text-[11px] font-medium text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
              >
                <ArrowLeft className="h-3 w-3" aria-hidden="true" />
                Change provider
              </button>
            ) : onOpenTerminal ? (
              <button
                type="button"
                onClick={onOpenTerminal}
                className="inline-flex items-center gap-1 text-[11px] font-medium text-[var(--text-muted)] hover:text-[var(--text-primary)]"
              >
                <Terminal className="h-3 w-3" aria-hidden="true" />
                Open in Terminal
              </button>
            ) : (
              <span
                className="min-w-0 truncate text-[10.5px]"
                style={{ color: "var(--text-muted)" }}
              >
                {isRunning
                  ? "Runs locally via your installed CLI"
                  : status === "succeeded"
                    ? "Credentials stored by provider CLI"
                    : "Credentials stay local on your machine"}
              </span>
            )}
          </div>

          <div className="flex shrink-0 items-center gap-2">
            {isChoosing ? (
              <button
                type="button"
                onClick={onClose}
                className="glass-pill h-7 rounded-[var(--radius-sm)] px-3 text-xs font-medium text-[var(--text-secondary)] hover:text-white"
              >
                Cancel
              </button>
            ) : isRunning ? (
              <button
                type="button"
                onClick={onCancel}
                className="glass-pill h-7 rounded-[var(--radius-sm)] px-3 text-xs font-semibold text-[var(--accent-crimson-soft)] hover:text-white"
              >
                Cancel Sign-In
              </button>
            ) : status === "failed" ? (
              <>
                <button
                  type="button"
                  onClick={onClose}
                  className="glass-pill h-7 rounded-[var(--radius-sm)] px-3 text-xs font-medium text-[var(--text-secondary)] hover:text-white"
                >
                  Done
                </button>
                {onRetry ? (
                  <button
                    type="button"
                    onClick={onRetry}
                    className="glass-cta inline-flex h-7 items-center gap-1.5 rounded-[var(--radius-sm)] px-3 text-xs font-semibold"
                  >
                    <RotateCcw className="h-3 w-3" aria-hidden="true" />
                    Try Again
                  </button>
                ) : null}
              </>
            ) : (
              <button
                type="button"
                onClick={onClose}
                className="glass-cta h-7 rounded-[var(--radius-sm)] px-3.5 text-xs font-semibold"
              >
                Done
              </button>
            )}
          </div>
        </footer>
      </div>
    </div>
  );
}

export default ChatSignInModal;
