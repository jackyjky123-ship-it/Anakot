import { useMemo, useState, type FormEvent } from "react";
import {
  CheckCircle2,
  CornerDownLeft,
  ExternalLink,
  Loader2,
  LogIn,
  Send,
  X,
  XCircle,
} from "lucide-react";

export type SignInModalStatus = "running" | "succeeded" | "failed";

export interface ChatSignInModalProps {
  open: boolean;
  providerName: string;
  status: SignInModalStatus;
  output: string;
  errorMessage?: string | null;
  onSubmitInput: (data: string) => void;
  onCancel: () => void;
  onClose: () => void;
}

const ANSI_REGEX =
  // eslint-disable-next-line no-control-regex
  /\u001b(?:\][^\u0007\u001b]*(?:\u0007|\u001b\\)|\[[0-9;?]*[ -/]*[@-~])/g;

export function stripAnsi(text: string): string {
  return text.replace(ANSI_REGEX, "").replace(/\r\n/g, "\n").replace(/\r/g, "\n");
}

export function extractUrls(text: string): string[] {
  const matches = text.match(/https?:\/\/[^\s"'<>)\]]+/g) ?? [];
  const unique = new Set<string>();
  for (const raw of matches) {
    const cleaned = raw.replace(/[.,;:!?]+$/, "");
    if (cleaned) unique.add(cleaned);
  }
  return Array.from(unique);
}

export function ChatSignInModal({
  open,
  providerName,
  status,
  output,
  errorMessage,
  onSubmitInput,
  onCancel,
  onClose,
}: ChatSignInModalProps) {
  const [inputValue, setInputValue] = useState("");

  const cleanOutput = useMemo(() => stripAnsi(output), [output]);
  const urls = useMemo(() => extractUrls(cleanOutput), [cleanOutput]);

  if (!open) return null;

  const isRunning = status === "running";

  const handleSubmit = (event: FormEvent) => {
    event.preventDefault();
    if (!isRunning) return;
    onSubmitInput(`${inputValue}\n`);
    setInputValue("");
  };

  return (
    <div
      data-testid="signin-modal-backdrop"
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/70 p-4 backdrop-blur-sm"
      onMouseDown={(event) => {
        if (event.target === event.currentTarget) {
          if (isRunning) onCancel();
          else onClose();
        }
      }}
    >
      <div
        role="dialog"
        aria-modal="true"
        aria-label={`Sign in to ${providerName}`}
        data-testid="chat-signin-modal"
        className="glass-popover flex max-h-[82vh] w-full max-w-lg flex-col overflow-hidden rounded-[var(--radius-lg)] text-[var(--text-primary)]"
      >
        <header
          className="glass-header flex items-center justify-between gap-2 px-4 py-3"
          style={{ borderColor: "var(--border-subtle)" }}
        >
          <div className="flex min-w-0 items-center gap-2">
            <div
              className="flex h-7 w-7 shrink-0 items-center justify-center rounded-[var(--radius-sm)] border"
              style={{
                backgroundColor: "rgba(225, 29, 72, 0.18)",
                borderColor: "var(--border-crimson)",
                color: "var(--accent-crimson-soft)",
              }}
            >
              <LogIn className="h-3.5 w-3.5" aria-hidden="true" />
            </div>
            <div className="min-w-0">
              <h2 className="m-0 truncate text-xs font-semibold">
                Sign in to {providerName}
              </h2>
              <p
                className="m-0 flex items-center gap-1 text-[10.5px]"
                style={{
                  color:
                    status === "succeeded"
                      ? "var(--accent-success)"
                      : status === "failed"
                        ? "var(--accent-crimson-soft)"
                        : "var(--text-muted)",
                }}
              >
                {status === "running" ? (
                  <>
                    <Loader2
                      className="h-3 w-3 animate-spin"
                      aria-hidden="true"
                    />
                    <span>Waiting for CLI authentication…</span>
                  </>
                ) : status === "succeeded" ? (
                  <>
                    <CheckCircle2 className="h-3 w-3" aria-hidden="true" />
                    <span>Signed in — provider &amp; models refreshed</span>
                  </>
                ) : (
                  <>
                    <XCircle className="h-3 w-3" aria-hidden="true" />
                    <span>{errorMessage || "Sign-in did not complete"}</span>
                  </>
                )}
              </p>
            </div>
          </div>

          <button
            type="button"
            aria-label="Close sign-in dialog"
            onClick={isRunning ? onCancel : onClose}
            className="glass-pill flex h-7 w-7 shrink-0 items-center justify-center rounded-[var(--radius-sm)] text-[var(--text-secondary)] hover:text-white"
          >
            <X className="h-3.5 w-3.5" aria-hidden="true" />
          </button>
        </header>

        <div className="min-h-0 flex-1 space-y-3 overflow-y-auto p-4">
          {urls.length > 0 ? (
            <div className="space-y-1.5">
              <span
                className="block text-[11px] font-semibold"
                style={{ color: "var(--text-secondary)" }}
              >
                Open sign-in link in browser
              </span>
              {urls.map((url) => (
                <a
                  key={url}
                  href={url}
                  target="_blank"
                  rel="noopener noreferrer"
                  className="glass-cta flex items-center justify-between gap-2 rounded-[var(--radius-md)] px-3 py-2 text-xs font-semibold no-underline"
                >
                  <span className="min-w-0 truncate">{url}</span>
                  <ExternalLink className="h-3.5 w-3.5 shrink-0" aria-hidden="true" />
                </a>
              ))}
            </div>
          ) : null}

          <div className="space-y-1">
            <span
              className="block text-[11px] font-semibold"
              style={{ color: "var(--text-secondary)" }}
            >
              CLI Output
            </span>
            <pre
              data-testid="signin-pty-output"
              className="m-0 max-h-52 min-h-[96px] overflow-auto rounded-[var(--radius-md)] border p-2.5 text-[11px] leading-relaxed whitespace-pre-wrap break-words"
              style={{
                backgroundColor: "rgba(17, 17, 27, 0.85)",
                borderColor: "var(--border-subtle)",
                color: "var(--text-primary)",
              }}
            >
              {cleanOutput.trim() || "Starting CLI login session…"}
            </pre>
          </div>

          {isRunning ? (
            <form onSubmit={handleSubmit} className="space-y-2">
              <label
                htmlFor="signin-pty-input"
                className="block text-[11px] font-medium"
                style={{ color: "var(--text-secondary)" }}
              >
                Paste authorization code or respond to CLI prompt
              </label>
              <div className="flex items-center gap-1.5">
                <input
                  id="signin-pty-input"
                  type="text"
                  aria-label="Sign-in code or input"
                  value={inputValue}
                  onChange={(e) => setInputValue(e.target.value)}
                  placeholder="Paste code or press Enter…"
                  className="h-8 min-w-0 flex-1 rounded-[var(--radius-sm)] border px-2.5 text-xs outline-none focus:border-[var(--accent-crimson)]"
                  style={{
                    backgroundColor: "rgba(17, 17, 27, 0.80)",
                    borderColor: "var(--border-subtle)",
                    color: "var(--text-primary)",
                  }}
                />
                <button
                  type="submit"
                  className="glass-cta inline-flex h-8 shrink-0 items-center gap-1 rounded-[var(--radius-sm)] px-3 text-xs font-semibold"
                >
                  <Send className="h-3 w-3" aria-hidden="true" />
                  Submit
                </button>
                <button
                  type="button"
                  title="Send Enter key"
                  onClick={() => onSubmitInput("\n")}
                  className="glass-pill inline-flex h-8 shrink-0 items-center gap-1 rounded-[var(--radius-sm)] px-2 text-[11px] font-medium text-[var(--text-secondary)] hover:text-white"
                >
                  <CornerDownLeft className="h-3 w-3" aria-hidden="true" />
                  Enter
                </button>
              </div>
            </form>
          ) : null}
        </div>

        <footer
          className="glass-header flex items-center justify-end gap-2 border-t px-4 py-2.5"
          style={{ borderColor: "var(--border-subtle)" }}
        >
          {isRunning ? (
            <button
              type="button"
              onClick={onCancel}
              className="glass-pill h-7 rounded-[var(--radius-sm)] px-3 text-xs font-semibold text-[var(--accent-crimson-soft)] hover:text-white"
            >
              Cancel Sign-In
            </button>
          ) : (
            <button
              type="button"
              onClick={onClose}
              className="glass-cta h-7 rounded-[var(--radius-sm)] px-3.5 text-xs font-semibold"
            >
              Done
            </button>
          )}
        </footer>
      </div>
    </div>
  );
}

export default ChatSignInModal;
