import type { ReactNode, Ref } from "react";
import { ChevronDown } from "lucide-react";

export function domId(...parts: string[]): string {
  return parts.join("-").replace(/[^a-zA-Z0-9_-]/g, "_");
}

export function clamp(value: number, min: number, max: number): number {
  return Math.min(max, Math.max(min, value));
}

export function decimalsForStep(step: number | undefined): number {
  if (typeof step !== "number" || !Number.isFinite(step) || step <= 0) {
    return 0;
  }
  const text = step.toString();
  if (text.includes("e-")) {
    const exponent = Number(text.split("e-")[1]);
    return Number.isFinite(exponent)
      ? Math.min(4, Math.max(0, exponent))
      : 0;
  }
  const dot = text.indexOf(".");
  return dot >= 0 ? Math.min(4, text.length - dot - 1) : 0;
}

/**
 * Normalize a CSS hex color string into `#rrggbb` for HTML `<input type="color">`.
 */
export function normalizeHexColor(value: string, fallback = "#000000"): string {
  if (/^#[0-9a-fA-F]{6}$/.test(value)) return value;
  if (/^#[0-9a-fA-F]{3}$/.test(value)) {
    const [, r, g, b] = value;
    return `#${r}${r}${g}${g}${b}${b}`;
  }
  return fallback;
}

export interface InspectorSectionProps {
  title: string;
  hint?: string;
  open: boolean;
  onToggle: () => void;
  sectionRef?: Ref<HTMLElement>;
  children: ReactNode;
}

export function Section({
  title,
  hint,
  open,
  onToggle,
  sectionRef,
  children,
}: InspectorSectionProps) {
  return (
    <section
      ref={sectionRef}
      className="overflow-hidden rounded-[var(--radius-md)] border border-[var(--border-subtle)] bg-[rgba(24,24,37,0.68)]"
      data-section={title}
    >
      <button
        type="button"
        aria-expanded={open}
        onClick={onToggle}
        className="flex w-full items-center justify-between gap-2 bg-[rgba(49,50,68,0.45)] px-2.5 py-1.5 text-left transition-colors hover:bg-[rgba(69,71,90,0.58)]"
      >
        <span className="flex min-w-0 items-center gap-1.5">
          <ChevronDown
            className={`h-3 w-3 shrink-0 transition-transform ${
              open ? "" : "-rotate-90"
            }`}
            aria-hidden="true"
            style={{ color: "var(--accent-crimson-soft)" }}
          />
          <span className="truncate text-[11px] font-semibold text-[var(--text-primary)]">
            {title}
          </span>
        </span>
        {hint ? (
          <span
            aria-hidden="true"
            className="truncate text-[10.5px] text-[var(--text-muted)]"
          >
            {hint}
          </span>
        ) : null}
      </button>
      {open ? (
        <div className="space-y-1.5 border-t border-[var(--border-subtle)] bg-[rgba(30,30,46,0.52)] px-2.5 py-2">
          {children}
        </div>
      ) : null}
    </section>
  );
}

export interface SelectOption {
  value: string;
  label: string;
  disabled?: boolean;
}

export interface SelectRowProps {
  id: string;
  label: string;
  value: string;
  options: readonly SelectOption[];
  disabled?: boolean;
  labelWidthClass?: string;
  onChange: (value: string) => void;
}

export function SelectRow({
  id,
  label,
  value,
  options,
  disabled = false,
  labelWidthClass = "w-[82px]",
  onChange,
}: SelectRowProps) {
  return (
    <div className="flex min-w-0 items-center gap-2">
      <label
        htmlFor={id}
        className={[
          labelWidthClass,
          "shrink-0 truncate text-right text-[11px] font-medium text-[var(--text-secondary)]",
          disabled ? "opacity-50" : "",
        ].join(" ")}
      >
        {label}
      </label>
      <select
        id={id}
        aria-label={label}
        value={value}
        disabled={disabled}
        onChange={(event) => onChange(event.target.value)}
        className="h-[22px] min-w-0 flex-1 rounded-[4px] border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-1.5 text-[11px] text-[var(--text-primary)] outline-none transition-colors focus:border-[var(--accent-blue)] disabled:cursor-not-allowed disabled:opacity-50"
      >
        {options.map((option) => (
          <option
            key={option.value}
            value={option.value}
            disabled={option.disabled}
          >
            {option.label}
          </option>
        ))}
      </select>
    </div>
  );
}

export interface ColorRowProps {
  id: string;
  label: string;
  value: string;
  disabled?: boolean;
  labelWidthClass?: string;
  onChange: (hex: string) => void;
}

export function ColorRow({
  id,
  label,
  value,
  disabled = false,
  labelWidthClass = "w-[82px]",
  onChange,
}: ColorRowProps) {
  const normalized = normalizeHexColor(value);
  return (
    <div className="flex min-w-0 items-center justify-between gap-2">
      <label
        htmlFor={id}
        className={[
          labelWidthClass,
          "shrink-0 truncate text-right text-[11px] font-medium text-[var(--text-secondary)]",
          disabled ? "opacity-50" : "",
        ].join(" ")}
      >
        {label}
      </label>
      <div className="flex min-w-0 flex-1 items-center justify-end gap-1.5">
        <span className="truncate font-mono text-[11px] text-[var(--text-muted)]">
          {value}
        </span>
        <input
          id={id}
          aria-label={label}
          type="color"
          value={normalized}
          disabled={disabled}
          onChange={(event) => onChange(event.target.value)}
          className="h-[22px] w-8 shrink-0 cursor-pointer rounded-[4px] border border-[var(--border-subtle)] bg-[var(--bg-elevated)] p-0.5 outline-none focus:border-[var(--accent-blue)] disabled:cursor-not-allowed disabled:opacity-50"
        />
      </div>
    </div>
  );
}

export interface ReadOnlyRowProps {
  label: string;
  value: string;
  title?: string;
  labelWidthClass?: string;
  testId?: string;
}

export function ReadOnlyRow({
  label,
  value,
  title,
  labelWidthClass = "w-[82px]",
  testId,
}: ReadOnlyRowProps) {
  return (
    <div className="flex min-w-0 items-center gap-2">
      <span
        className={[
          labelWidthClass,
          "shrink-0 truncate text-right text-[11px] font-medium text-[var(--text-muted)]",
        ].join(" ")}
      >
        {label}
      </span>
      <span
        data-testid={testId}
        title={title ?? value}
        className="flex h-[22px] min-w-0 flex-1 items-center justify-end truncate rounded-[4px] border border-[var(--border-subtle)] bg-[var(--bg-sunken)] px-2 font-mono text-[11px] tabular-nums text-[var(--text-secondary)]"
      >
        {value}
      </span>
    </div>
  );
}

export interface ToggleRowProps {
  id: string;
  label: string;
  checked: boolean;
  disabled?: boolean;
  labelWidthClass?: string;
  onChange: (checked: boolean) => void;
}

export function ToggleRow({
  id,
  label,
  checked,
  disabled = false,
  labelWidthClass = "w-[82px]",
  onChange,
}: ToggleRowProps) {
  return (
    <div className="flex min-w-0 items-center gap-2">
      <label
        htmlFor={id}
        className={[
          labelWidthClass,
          "shrink-0 cursor-pointer truncate text-right text-[11px] font-medium text-[var(--text-secondary)]",
          disabled ? "cursor-not-allowed opacity-50" : "",
        ].join(" ")}
      >
        {label}
      </label>
      <div className="flex min-w-0 flex-1 items-center">
        <input
          id={id}
          aria-label={label}
          type="checkbox"
          checked={checked}
          disabled={disabled}
          onChange={(event) => onChange(event.target.checked)}
          className="h-3.5 w-3.5 shrink-0 cursor-pointer accent-[var(--accent-blue)] disabled:cursor-not-allowed disabled:opacity-50"
        />
      </div>
    </div>
  );
}
