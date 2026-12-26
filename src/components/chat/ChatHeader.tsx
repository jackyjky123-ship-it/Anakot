import {
  useEffect,
  useRef,
  useState,
  type KeyboardEvent as ReactKeyboardEvent,
} from "react";
import {
  Check,
  ChevronDown,
  Copy,
  Info,
  Loader2,
  LogIn,
  RefreshCw,
  Settings,
  X,
} from "lucide-react";
import { CUSTOM_MODEL_VALUE } from "../../lib/aiModels";
import type {
  AiModelInfo,
  AiProviderId,
  AiProviderInfo,
} from "../../types/agent";

export interface ProviderStatus {
  label: string;
  ariaLabel: string;
  tone: string;
  detail: string;
}

export function getProviderStatus(provider: AiProviderInfo): ProviderStatus {
  if (!provider.available) {
    return {
      label: "Unavailable",
      ariaLabel: "unavailable",
      tone: "var(--text-muted)",
      detail:
        provider.installHint ??
        `Install ${provider.binaryName} and ensure it is on PATH.`,
    };
  }
  if (provider.authenticated === false) {
    return {
      label: "Login required",
      ariaLabel: "login required",
      tone: "var(--accent-warning)",
      detail:
        provider.authHint ??
        `${provider.displayName} is installed but not logged in.`,
    };
  }
  return {
    label: "Available",
    ariaLabel: "available",
    tone: "var(--accent-success)",
    detail: `Detected${
      provider.resolvedPath
        ? `: ${provider.resolvedPath}`
        : provider.version
          ? ` (v${provider.version})`
          : ""
    }`,
  };
}

function providerSubtitle(provider: AiProviderInfo): string {
  if (!provider.available) return `Not installed · ${provider.binaryName}`;
  if (provider.authenticated === false) {
    return `Sign in required · ${provider.binaryName}`;
  }
  return [
    provider.binaryName,
    provider.version ? `v${provider.version}` : provider.resolvedPath,
  ]
    .filter(Boolean)
    .join(" · ");
}

export interface ChatHeaderProps {
  providers: readonly AiProviderInfo[];
  selectedProvider: AiProviderInfo;
  detecting: boolean;
  providerError: string | null;
  models: readonly AiModelInfo[];
  loadingModels: boolean;
  selectedModelId: string;
  customModelActive: boolean;
  customPaths: Partial<Record<AiProviderId, string>>;
  signingIn: boolean;
  signInNotice: string | null;
  onSelectProvider: (id: AiProviderId) => void;
  onRefreshProviders: () => void;
  onSelectModel: (value: string) => void;
  onCustomModelChange: (value: string) => void;
  onRefreshModels: () => void;
  onSignIn: () => void;
  onSaveCustomPaths: (paths: Partial<Record<AiProviderId, string>>) => void;
  onOpenSettings?: () => void;
}

function extractInstallCommand(detail: string): string | null {
  const match = detail.match(/`([^`]+)`/);
  return match?.[1]?.trim() || null;
}

export function ChatHeader({
  providers,
  selectedProvider,
  detecting,
  providerError,
  models,
  loadingModels,
  selectedModelId,
  customModelActive,
  customPaths,
  signingIn,
  signInNotice,
  onSelectProvider,
  onRefreshProviders,
  onSelectModel,
  onCustomModelChange,
  onRefreshModels,
  onSignIn,
  onSaveCustomPaths,
  onOpenSettings,
}: ChatHeaderProps) {
  const [providerMenuOpen, setProviderMenuOpen] = useState(false);
  const [activeIndex, setActiveIndex] = useState(0);
  const [modelMenuOpen, setModelMenuOpen] = useState(false);
  const [modelActiveIndex, setModelActiveIndex] = useState(0);
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [copiedInstallCmd, setCopiedInstallCmd] = useState(false);
  const [draftPaths, setDraftPaths] =
    useState<Partial<Record<AiProviderId, string>>>(customPaths);

  const menuRef = useRef<HTMLDivElement | null>(null);
  const triggerRef = useRef<HTMLButtonElement | null>(null);
  const modelMenuRef = useRef<HTMLDivElement | null>(null);
  const modelTriggerRef = useRef<HTMLButtonElement | null>(null);
  const settingsRef = useRef<HTMLDivElement | null>(null);
  const settingsBtnRef = useRef<HTMLButtonElement | null>(null);
  const copyTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);

  useEffect(
    () => () => {
      if (copyTimerRef.current) clearTimeout(copyTimerRef.current);
    },
    []
  );

  const selectedStatus = getProviderStatus(selectedProvider);
  const needsLogin =
    !detecting &&
    selectedProvider.available &&
    selectedProvider.authenticated === false;
  const isUnavailable = !detecting && !selectedProvider.available;
  const installCommand = isUnavailable
    ? extractInstallCommand(selectedStatus.detail)
    : null;

  const handleCopyInstallCmd = () => {
    if (
      !installCommand ||
      typeof navigator === "undefined" ||
      !navigator.clipboard ||
      typeof navigator.clipboard.writeText !== "function"
    ) {
      return;
    }
    void navigator.clipboard
      .writeText(installCommand)
      .then(() => {
        setCopiedInstallCmd(true);
        if (copyTimerRef.current) clearTimeout(copyTimerRef.current);
        copyTimerRef.current = setTimeout(() => setCopiedInstallCmd(false), 1800);
      })
      .catch(() => {});
  };

  const modelSelectValue = customModelActive
    ? CUSTOM_MODEL_VALUE
    : selectedModelId;

  const modelOptions = [
    {
      value: "",
      label: "CLI default",
      detail: "Use the CLI's configured default model",
      recommended: false,
      isCustom: false,
    },
    ...models.map((model) => ({
      value: model.id,
      label: model.label,
      detail: model.id !== model.label ? model.id : undefined,
      recommended: Boolean(model.recommended),
      isCustom: false,
    })),
    {
      value: CUSTOM_MODEL_VALUE,
      label: "Custom model…",
      detail: "Enter any model identifier manually",
      recommended: false,
      isCustom: true,
    },
  ];

  const selectedModelOption =
    modelOptions.find((opt) => opt.value === modelSelectValue) ??
    modelOptions[0];

  useEffect(() => {
    if (!providerMenuOpen && !modelMenuOpen && !settingsOpen) return;
    const handlePointerDown = (event: PointerEvent) => {
      const target = event.target as Node | null;
      if (!target) return;
      if (
        providerMenuOpen &&
        menuRef.current &&
        !menuRef.current.contains(target)
      ) {
        setProviderMenuOpen(false);
      }
      if (
        modelMenuOpen &&
        modelMenuRef.current &&
        !modelMenuRef.current.contains(target)
      ) {
        setModelMenuOpen(false);
      }
      if (
        settingsOpen &&
        settingsRef.current &&
        !settingsRef.current.contains(target) &&
        !settingsBtnRef.current?.contains(target)
      ) {
        setSettingsOpen(false);
      }
    };
    const handleKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        setProviderMenuOpen(false);
        setModelMenuOpen(false);
        setSettingsOpen(false);
      }
    };
    document.addEventListener("pointerdown", handlePointerDown);
    document.addEventListener("keydown", handleKey);
    return () => {
      document.removeEventListener("pointerdown", handlePointerDown);
      document.removeEventListener("keydown", handleKey);
    };
  }, [providerMenuOpen, modelMenuOpen, settingsOpen]);

  const openMenu = () => {
    const idx = providers.findIndex((p) => p.id === selectedProvider.id);
    setActiveIndex(idx >= 0 ? idx : 0);
    setModelMenuOpen(false);
    setSettingsOpen(false);
    setProviderMenuOpen(true);
  };

  const openModelMenu = () => {
    const idx = modelOptions.findIndex((opt) => opt.value === modelSelectValue);
    setModelActiveIndex(idx >= 0 ? idx : 0);
    setProviderMenuOpen(false);
    setSettingsOpen(false);
    setModelMenuOpen(true);
  };

  const commitModel = (value: string) => {
    onSelectModel(value);
    setModelMenuOpen(false);
    modelTriggerRef.current?.focus();
  };

  const handleModelTriggerKeyDown = (
    event: ReactKeyboardEvent<HTMLButtonElement>
  ) => {
    const count = modelOptions.length;
    if (!modelMenuOpen) {
      if (
        event.key === "ArrowDown" ||
        event.key === "ArrowUp" ||
        event.key === "Enter" ||
        event.key === " "
      ) {
        event.preventDefault();
        openModelMenu();
      }
      return;
    }
    switch (event.key) {
      case "ArrowDown":
        event.preventDefault();
        setModelActiveIndex((i) => (count ? (i + 1) % count : 0));
        break;
      case "ArrowUp":
        event.preventDefault();
        setModelActiveIndex((i) => (count ? (i - 1 + count) % count : 0));
        break;
      case "Home":
        event.preventDefault();
        setModelActiveIndex(0);
        break;
      case "End":
        event.preventDefault();
        setModelActiveIndex(Math.max(0, count - 1));
        break;
      case "Enter":
      case " ": {
        event.preventDefault();
        const highlighted = modelOptions[modelActiveIndex];
        if (highlighted) commitModel(highlighted.value);
        break;
      }
      case "Escape":
      case "Tab":
        event.preventDefault();
        setModelMenuOpen(false);
        break;
      default:
        break;
    }
  };

  const commitProvider = (id: AiProviderId) => {
    onSelectProvider(id);
    setProviderMenuOpen(false);
    triggerRef.current?.focus();
  };

  const handleTriggerKeyDown = (
    event: ReactKeyboardEvent<HTMLButtonElement>
  ) => {
    const count = providers.length;
    if (!providerMenuOpen) {
      if (
        event.key === "ArrowDown" ||
        event.key === "ArrowUp" ||
        event.key === "Enter" ||
        event.key === " "
      ) {
        event.preventDefault();
        openMenu();
      }
      return;
    }
    switch (event.key) {
      case "ArrowDown":
        event.preventDefault();
        setActiveIndex((i) => (count ? (i + 1) % count : 0));
        break;
      case "ArrowUp":
        event.preventDefault();
        setActiveIndex((i) => (count ? (i - 1 + count) % count : 0));
        break;
      case "Home":
        event.preventDefault();
        setActiveIndex(0);
        break;
      case "End":
        event.preventDefault();
        setActiveIndex(Math.max(0, count - 1));
        break;
      case "Enter":
      case " ": {
        event.preventDefault();
        const highlighted = providers[activeIndex];
        if (highlighted) commitProvider(highlighted.id);
        break;
      }
      case "Escape":
      case "Tab":
        event.preventDefault();
        setProviderMenuOpen(false);
        break;
      default:
        break;
    }
  };

  return (
    <div
      data-testid="chat-header"
      className="glass-header relative z-20 flex shrink-0 flex-col gap-1.5 px-2.5 py-2"
    >
      {/* Row 1: Provider combobox + refresh + settings */}
      <div className="flex min-w-0 items-center gap-1.5">
        <div ref={menuRef} className="relative min-w-0 flex-1">
          <button
            ref={triggerRef}
            type="button"
            role="combobox"
            aria-label="AI provider"
            aria-haspopup="listbox"
            aria-expanded={providerMenuOpen}
            aria-controls={providerMenuOpen ? "ai-provider-listbox" : undefined}
            aria-activedescendant={
              providerMenuOpen
                ? `ai-provider-option-${
                    providers[activeIndex]?.id ?? selectedProvider.id
                  }`
                : undefined
            }
            aria-busy={detecting}
            title={`Selected provider: ${selectedProvider.displayName}${
              !detecting ? ` · ${providerSubtitle(selectedProvider)}` : ""
            }`}
            onClick={() => {
              if (providerMenuOpen) setProviderMenuOpen(false);
              else openMenu();
            }}
            onKeyDown={handleTriggerKeyDown}
            className={[
              "glass-pill flex h-7 w-full min-w-0 items-center gap-1.5 rounded-[var(--radius-sm)] px-2 text-left",
              providerMenuOpen ? "border-[var(--accent-crimson)]" : "",
            ].join(" ")}
          >
            <span
              className="h-1.5 w-1.5 shrink-0 rounded-full"
              style={{
                backgroundColor: detecting
                  ? "var(--text-muted)"
                  : selectedStatus.tone,
              }}
              aria-hidden="true"
            />
            <span
              className="min-w-0 flex-1 truncate text-xs font-semibold"
              style={{ color: "var(--text-primary)" }}
            >
              {detecting ? "Detecting…" : selectedProvider.displayName}
            </span>
            {!detecting ? (
              <span
                className="shrink-0 rounded-[2px] border px-1.5 py-0.5 text-[10px] font-medium leading-none"
                style={{
                  backgroundColor: "var(--bg-sunken)",
                  borderColor: "var(--border-subtle)",
                  color: selectedStatus.tone,
                }}
              >
                {selectedStatus.label}
              </span>
            ) : null}
            <ChevronDown
              className={`h-3.5 w-3.5 shrink-0 transition-transform ${
                providerMenuOpen ? "rotate-180" : ""
              }`}
              aria-hidden="true"
              style={{ color: "var(--text-muted)" }}
            />
          </button>

          {providerMenuOpen ? (
            <ul
              id="ai-provider-listbox"
              role="listbox"
              aria-label="AI providers"
              className="glass-popover absolute left-0 right-0 top-full z-40 mt-1 max-h-72 overflow-y-auto rounded-[var(--radius-md)] p-1"
            >
              {providers.map((provider, index) => {
                const status = getProviderStatus(provider);
                const selected = provider.id === selectedProvider.id;
                const highlighted = index === activeIndex;
                const detail =
                  provider.available && provider.authenticated !== false
                    ? providerSubtitle(provider)
                    : status.detail;
                return (
                  <li
                    key={provider.id}
                    id={`ai-provider-option-${provider.id}`}
                    role="option"
                    aria-selected={selected}
                    aria-label={`${provider.displayName} (${status.ariaLabel})`}
                    title={status.detail}
                    onMouseEnter={() => setActiveIndex(index)}
                    onMouseDown={(e) => e.preventDefault()}
                    onClick={() => commitProvider(provider.id)}
                    className={[
                      "flex cursor-pointer flex-col gap-0.5 rounded-[var(--radius-sm)] px-2 py-1.5 text-left transition-colors",
                      highlighted
                        ? "bg-[var(--bg-surface1)]"
                        : selected
                          ? "bg-[var(--bg-surface)]"
                          : "bg-transparent",
                    ].join(" ")}
                  >
                    <span className="flex min-w-0 items-center gap-1.5">
                      <span
                        className="h-1.5 w-1.5 shrink-0 rounded-full"
                        style={{ backgroundColor: status.tone }}
                        aria-hidden="true"
                      />
                      <span
                        className="min-w-0 flex-1 truncate text-xs font-semibold"
                        style={{ color: "var(--text-primary)" }}
                      >
                        {provider.displayName}
                      </span>
                      <span
                        className="shrink-0 rounded-[2px] border px-1.5 py-0.5 text-[10px] font-medium leading-none"
                        style={{
                          backgroundColor: "var(--bg-sunken)",
                          borderColor: "var(--border-subtle)",
                          color: status.tone,
                        }}
                      >
                        {status.label}
                      </span>
                      <span className="flex h-3.5 w-3.5 shrink-0 items-center justify-center">
                        {selected ? (
                          <Check
                            className="h-3 w-3"
                            aria-hidden="true"
                            style={{ color: "var(--accent-crimson-hover)" }}
                          />
                        ) : null}
                      </span>
                    </span>
                    <span
                      className="block truncate pl-3 text-[10.5px] leading-tight"
                      style={{ color: "var(--text-muted)" }}
                    >
                      {detail}
                    </span>
                  </li>
                );
              })}
            </ul>
          ) : null}
        </div>

        <button
          type="button"
          onClick={onRefreshProviders}
          aria-label="Refresh AI provider detection"
          title="Refresh providers"
          className="glass-pill flex h-7 w-7 shrink-0 items-center justify-center rounded-[var(--radius-sm)] text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
        >
          <RefreshCw
            className={`h-3.5 w-3.5 ${detecting ? "animate-spin" : ""}`}
            aria-hidden="true"
          />
        </button>

        <button
          ref={settingsBtnRef}
          type="button"
          onClick={() => {
            setProviderMenuOpen(false);
            setModelMenuOpen(false);
            setSettingsOpen((open) => {
              if (!open) setDraftPaths(customPaths);
              return !open;
            });
          }}
          aria-label="Provider settings"
          title="Custom binary paths"
          aria-expanded={settingsOpen}
          aria-haspopup="dialog"
          className="glass-pill flex h-7 w-7 shrink-0 items-center justify-center rounded-[var(--radius-sm)] text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
        >
          <Settings className="h-3.5 w-3.5" aria-hidden="true" />
        </button>
      </div>

      {/* Row 2: Custom Studio Model combobox + Refresh models */}
      <div className="flex min-w-0 items-center gap-1.5">
        <div ref={modelMenuRef} className="relative min-w-0 flex-1">
          <button
            ref={modelTriggerRef}
            id="ai-model-select"
            type="button"
            role="combobox"
            aria-label="AI model"
            aria-haspopup="listbox"
            aria-expanded={modelMenuOpen}
            aria-controls={modelMenuOpen ? "ai-model-listbox" : undefined}
            aria-activedescendant={
              modelMenuOpen
                ? `ai-model-option-${modelActiveIndex}`
                : undefined
            }
            disabled={detecting}
            onClick={() => {
              if (modelMenuOpen) setModelMenuOpen(false);
              else openModelMenu();
            }}
            onKeyDown={handleModelTriggerKeyDown}
            className={[
              "flex h-7 w-full min-w-0 items-center gap-1.5 rounded-[var(--radius-sm)] border px-2 text-left transition-colors disabled:cursor-not-allowed disabled:opacity-45",
              modelMenuOpen
                ? "border-[var(--accent-crimson)]"
                : "border-[var(--border-subtle)] hover:border-[var(--border-strong)]",
            ].join(" ")}
            style={{
              backgroundColor: "var(--bg-sunken)",
              color: "var(--text-primary)",
            }}
          >
            <span className="min-w-0 flex-1 truncate text-[11.5px] font-medium">
              {selectedModelOption.label}
            </span>
            {selectedModelOption.recommended ? (
              <span
                className="shrink-0 rounded-[2px] border px-1 py-0.5 text-[9.5px] font-semibold uppercase tracking-wide leading-none"
                style={{
                  backgroundColor: "rgba(217, 38, 75, 0.14)",
                  borderColor: "var(--border-crimson)",
                  color: "var(--accent-crimson-soft)",
                }}
              >
                Rec
              </span>
            ) : null}
            <ChevronDown
              className={`h-3.5 w-3.5 shrink-0 transition-transform ${
                modelMenuOpen ? "rotate-180" : ""
              }`}
              aria-hidden="true"
              style={{ color: "var(--text-muted)" }}
            />
          </button>

          {modelMenuOpen ? (
            <ul
              id="ai-model-listbox"
              role="listbox"
              aria-label="AI models"
              className="glass-popover absolute left-0 right-0 top-full z-40 mt-1 max-h-64 overflow-y-auto rounded-[var(--radius-md)] p-1"
            >
              {modelOptions.map((option, index) => {
                const selected = option.value === modelSelectValue;
                const highlighted = index === modelActiveIndex;
                return (
                  <li
                    key={option.value || "__default__"}
                    id={`ai-model-option-${index}`}
                    role="option"
                    aria-label={option.label}
                    aria-selected={selected}
                    onMouseEnter={() => setModelActiveIndex(index)}
                    onMouseDown={(e) => e.preventDefault()}
                    onClick={() => commitModel(option.value)}
                    className={[
                      "flex cursor-pointer flex-col gap-0.5 rounded-[var(--radius-sm)] px-2 py-1.5 text-left transition-colors",
                      option.isCustom
                        ? "mt-1 border-t border-[var(--border-subtle)] pt-1.5"
                        : "",
                      highlighted
                        ? "bg-[var(--bg-surface1)]"
                        : selected
                          ? "bg-[var(--bg-surface)]"
                          : "bg-transparent",
                    ].join(" ")}
                  >
                    <span className="flex min-w-0 items-center gap-1.5">
                      <span
                        className="min-w-0 flex-1 truncate text-[11.5px] font-medium"
                        style={{
                          color: selected
                            ? "var(--text-primary)"
                            : "var(--text-secondary)",
                        }}
                      >
                        {option.label}
                      </span>
                      {option.recommended ? (
                        <span
                          className="shrink-0 rounded-[2px] border px-1 py-0.5 text-[9.5px] font-semibold uppercase tracking-wide leading-none"
                          style={{
                            backgroundColor: "rgba(217, 38, 75, 0.14)",
                            borderColor: "var(--border-crimson)",
                            color: "var(--accent-crimson-soft)",
                          }}
                        >
                          Recommended
                        </span>
                      ) : null}
                      <span className="flex h-3.5 w-3.5 shrink-0 items-center justify-center">
                        {selected ? (
                          <Check
                            className="h-3 w-3"
                            aria-hidden="true"
                            style={{ color: "var(--accent-crimson-hover)" }}
                          />
                        ) : null}
                      </span>
                    </span>
                    {option.detail ? (
                      <span
                        className="block truncate font-mono text-[10px] leading-tight"
                        style={{ color: "var(--text-muted)" }}
                      >
                        {option.detail}
                      </span>
                    ) : null}
                  </li>
                );
              })}
            </ul>
          ) : null}
        </div>

        <button
          type="button"
          onClick={onRefreshModels}
          disabled={loadingModels || detecting}
          aria-label="Refresh models"
          title="Discover live models from CLI"
          className="glass-pill flex h-7 w-7 shrink-0 items-center justify-center rounded-[var(--radius-sm)] text-[var(--text-secondary)] hover:text-[var(--text-primary)] disabled:opacity-40"
        >
          <RefreshCw
            className={`h-3 w-3 ${loadingModels ? "animate-spin" : ""}`}
            aria-hidden="true"
          />
        </button>
      </div>

      {customModelActive ? (
        <input
          type="text"
          aria-label="Custom model id"
          value={selectedModelId}
          onChange={(event) => onCustomModelChange(event.target.value)}
          placeholder="Custom model id (e.g. claude-sonnet-4-5)"
          className="h-7 w-full rounded-[var(--radius-sm)] border px-2 font-mono text-[11px] outline-none focus:border-[var(--accent-crimson)]"
          style={{
            backgroundColor: "var(--bg-sunken)",
            borderColor: "var(--border-subtle)",
            color: "var(--text-primary)",
          }}
        />
      ) : null}

      {providerError ? (
        <p
          role="alert"
          className="m-0 truncate text-[11px]"
          style={{ color: "var(--accent-crimson-soft)" }}
        >
          {providerError}
        </p>
      ) : null}

      {signInNotice ? (
        <p
          role="status"
          className="m-0 rounded-[var(--radius-sm)] border px-2.5 py-1.5 text-[11px]"
          style={{
            backgroundColor: "rgba(166, 227, 161, 0.12)",
            borderColor: "rgba(166, 227, 161, 0.35)",
            color: "var(--accent-success)",
          }}
        >
          {signInNotice}
        </p>
      ) : null}

      {/* Prominent guided Sign-In callout when selected provider requires authentication */}
      {needsLogin ? (
        <div
          data-testid="chat-signin-banner"
          className="mt-0.5 space-y-2 rounded-[var(--radius-md)] border p-2.5"
          style={{
            backgroundColor: "rgba(17, 17, 27, 0.72)",
            borderColor: "var(--border-crimson)",
          }}
        >
          <div className="flex items-start gap-2">
            <LogIn
              className="mt-0.5 h-3.5 w-3.5 shrink-0"
              style={{ color: "var(--accent-warning)" }}
              aria-hidden="true"
            />
            <div className="min-w-0 flex-1 space-y-0.5">
              <p
                className="m-0 text-xs font-semibold"
                style={{ color: "var(--text-primary)" }}
              >
                Connect your {selectedProvider.displayName} account
              </p>
              <p
                role="note"
                title={selectedStatus.detail}
                className="m-0 text-[11px] leading-snug break-words"
                style={{ color: "var(--text-secondary)" }}
              >
                {selectedStatus.detail}
              </p>
            </div>
          </div>

          <button
            type="button"
            onClick={onSignIn}
            disabled={signingIn}
            aria-label={`Sign in to ${selectedProvider.displayName}`}
            className="glass-cta flex h-8 w-full items-center justify-center gap-1.5 rounded-[var(--radius-sm)] px-3 text-xs font-semibold disabled:opacity-50"
          >
            {signingIn ? (
              <>
                <Loader2
                  className="h-3.5 w-3.5 animate-spin"
                  aria-hidden="true"
                />
                Signing in…
              </>
            ) : (
              <>
                <LogIn className="h-3.5 w-3.5" aria-hidden="true" />
                Sign in to {selectedProvider.displayName}
              </>
            )}
          </button>
        </div>
      ) : null}

      {/* Install guidance when selected provider binary is missing */}
      {isUnavailable ? (
        <div
          role="note"
          title={selectedStatus.detail}
          className="flex items-start justify-between gap-2 rounded-[var(--radius-md)] border px-2.5 py-2 text-[11px] leading-snug"
          style={{
            backgroundColor: "rgba(17, 17, 27, 0.62)",
            borderColor: "var(--border-subtle)",
            color: "var(--text-secondary)",
          }}
        >
          <div className="flex min-w-0 items-start gap-1.5">
            <Info className="mt-0.5 h-3.5 w-3.5 shrink-0" aria-hidden="true" />
            <span className="min-w-0 break-words">{selectedStatus.detail}</span>
          </div>
          {installCommand ? (
            <button
              type="button"
              onClick={handleCopyInstallCmd}
              aria-label="Copy install command"
              title={`Copy: ${installCommand}`}
              className="glass-pill inline-flex h-6 shrink-0 items-center gap-1 rounded-[var(--radius-sm)] px-2 text-[10.5px] font-medium text-[var(--text-primary)]"
            >
              {copiedInstallCmd ? (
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
      ) : null}

      {settingsOpen ? (
        <div
          ref={settingsRef}
          id="provider-settings-panel"
          role="dialog"
          aria-label="Provider custom binary paths"
          className="glass-popover absolute left-2 right-2 top-full z-40 mt-1.5 max-h-[min(70vh,400px)] overflow-y-auto rounded-[var(--radius-md)] p-3"
        >
          <div className="flex items-center justify-between gap-2">
            <h3 className="m-0 text-xs font-semibold">Custom binary paths</h3>
            <button
              type="button"
              onClick={() => setSettingsOpen(false)}
              aria-label="Close provider settings"
              className="flex h-6 w-6 items-center justify-center rounded-[var(--radius-sm)] hover:bg-[var(--bg-surface)]"
              style={{ color: "var(--text-muted)" }}
            >
              <X className="h-3.5 w-3.5" aria-hidden="true" />
            </button>
          </div>
          <p
            className="mt-1 mb-0 text-[11px] leading-relaxed"
            style={{ color: "var(--text-secondary)" }}
          >
            Override the CLI executable path or re-authenticate an installed
            provider.
          </p>

          {selectedProvider.available ? (
            <div
              className="mt-2.5 flex items-center justify-between gap-2 rounded-[var(--radius-sm)] border px-2.5 py-2"
              style={{
                backgroundColor: "rgba(17, 17, 27, 0.55)",
                borderColor: "var(--border-subtle)",
              }}
            >
              <div className="min-w-0">
                <span
                  className="block truncate text-[11px] font-semibold"
                  style={{ color: "var(--text-primary)" }}
                >
                  {selectedProvider.displayName} account
                </span>
                <span
                  className="block text-[10.5px]"
                  style={{ color: selectedStatus.tone }}
                >
                  {selectedStatus.label}
                </span>
              </div>
              <button
                type="button"
                disabled={signingIn}
                onClick={() => {
                  setSettingsOpen(false);
                  onSignIn();
                }}
                className="glass-pill inline-flex h-7 shrink-0 items-center gap-1 rounded-[var(--radius-sm)] px-2.5 text-[11px] font-semibold text-[var(--text-primary)] disabled:opacity-50"
              >
                <LogIn className="h-3 w-3" aria-hidden="true" />
                {needsLogin ? "Sign In" : "Re-sign In"}
              </button>
            </div>
          ) : null}

          <div className="mt-2.5 space-y-2">
            {providers.map((provider) => (
              <label key={provider.id} className="block">
                <span
                  className="mb-0.5 block text-[11px] font-medium"
                  style={{ color: "var(--text-secondary)" }}
                >
                  {provider.displayName}
                </span>
                <input
                  type="text"
                  value={draftPaths[provider.id] ?? ""}
                  onChange={(event) =>
                    setDraftPaths((previous) => ({
                      ...previous,
                      [provider.id]: event.target.value,
                    }))
                  }
                  aria-label={`Custom binary path for ${provider.displayName}`}
                  placeholder={provider.binaryName}
                  className="w-full rounded-[var(--radius-sm)] border px-2 py-1 text-xs outline-none focus:border-[var(--accent-crimson)]"
                  style={{
                    backgroundColor: "var(--bg-sunken)",
                    borderColor: "var(--border-subtle)",
                    color: "var(--text-primary)",
                  }}
                />
              </label>
            ))}
          </div>

          {onOpenSettings ? (
            <button
              type="button"
              onClick={() => {
                setSettingsOpen(false);
                onOpenSettings();
              }}
              className="glass-pill mt-2.5 w-full rounded-[var(--radius-sm)] px-2.5 py-1.5 text-[11px] font-medium text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
            >
              Open app settings
            </button>
          ) : null}

          <div className="mt-2.5 flex items-center justify-between gap-2">
            <button
              type="button"
              onClick={() => setDraftPaths({})}
              className="glass-pill rounded-[var(--radius-sm)] px-2.5 py-1 text-[11px] font-medium text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
            >
              Clear
            </button>
            <button
              type="button"
              onClick={() => {
                onSaveCustomPaths(draftPaths);
                setSettingsOpen(false);
              }}
              className="glass-cta rounded-[var(--radius-sm)] px-3 py-1 text-[11px] font-semibold"
            >
              Save &amp; redetect
            </button>
          </div>
        </div>
      ) : null}
    </div>
  );
}

export default ChatHeader;
