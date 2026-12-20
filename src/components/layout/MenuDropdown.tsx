import { useEffect, useRef, useState } from "react";
import type { ReactNode } from "react";
import { Check, ChevronDown, ChevronRight } from "lucide-react";

export type MenuDropdownItem =
  | {
      kind: "action";
      label: string;
      ariaLabel?: string;
      icon?: ReactNode;
      shortcut?: string;
      disabled?: boolean;
      checked?: boolean;
      onSelect: () => void;
    }
  | {
      kind: "submenu";
      label: string;
      ariaLabel?: string;
      icon?: ReactNode;
      disabled?: boolean;
      items: readonly MenuDropdownItem[];
    }
  | { kind: "separator" };

export interface MenuDropdownProps {
  label: string;
  items: readonly MenuDropdownItem[];
  className?: string;
}

function getEnabledMenuItems(
  container: HTMLElement | null,
  levelSelector: string
): HTMLButtonElement[] {
  if (!container) return [];
  return Array.from(
    container.querySelectorAll<HTMLButtonElement>(
      `${levelSelector}[role="menuitem"]:not(:disabled)`
    )
  );
}

export function MenuDropdown({
  label,
  items,
  className = "",
}: MenuDropdownProps) {
  const [open, setOpen] = useState(false);
  const [openSubmenuIndex, setOpenSubmenuIndex] = useState<number | null>(null);
  const containerRef = useRef<HTMLDivElement | null>(null);
  const triggerRef = useRef<HTMLButtonElement | null>(null);
  const menuRef = useRef<HTMLDivElement | null>(null);
  const submenuRef = useRef<HTMLDivElement | null>(null);
  const focusSubmenuOnOpenRef = useRef(false);

  useEffect(() => {
    if (!open) {
      setOpenSubmenuIndex(null);
      focusSubmenuOnOpenRef.current = false;
      return;
    }

    const firstItem = getEnabledMenuItems(
      menuRef.current,
      '[data-menu-level="root"]'
    )[0];
    firstItem?.focus();
  }, [open]);

  useEffect(() => {
    if (openSubmenuIndex === null || !focusSubmenuOnOpenRef.current) return;
    focusSubmenuOnOpenRef.current = false;
    const firstSubItem = getEnabledMenuItems(
      submenuRef.current,
      '[data-menu-level="submenu"]'
    )[0];
    firstSubItem?.focus();
  }, [openSubmenuIndex]);

  useEffect(() => {
    if (!open) return;

    const handleMouseDown = (event: MouseEvent) => {
      const container = containerRef.current;
      if (
        container &&
        event.target instanceof Node &&
        container.contains(event.target)
      ) {
        return;
      }
      setOpenSubmenuIndex(null);
      setOpen(false);
    };

    const handleKeyDown = (event: KeyboardEvent) => {
      // Keep global editor shortcuts (Space, Delete, etc.) from firing while
      // a menu is open, even when a menu item has focus.
      event.stopPropagation();

      if (event.key === "Escape") {
        event.preventDefault();
        setOpenSubmenuIndex(null);
        setOpen(false);
        triggerRef.current?.focus();
        return;
      }
      if (event.key === "Tab") {
        setOpenSubmenuIndex(null);
        setOpen(false);
        return;
      }

      const activeEl = document.activeElement as HTMLButtonElement | null;
      const inSubmenu = Boolean(
        submenuRef.current && activeEl && submenuRef.current.contains(activeEl)
      );

      if (inSubmenu) {
        if (event.key === "ArrowLeft") {
          event.preventDefault();
          const parentIdx = openSubmenuIndex;
          setOpenSubmenuIndex(null);
          if (parentIdx !== null) {
            const parentTrigger = menuRef.current?.querySelector<HTMLButtonElement>(
              `[data-submenu-index="${parentIdx}"]`
            );
            parentTrigger?.focus();
          }
          return;
        }
        const subItems = getEnabledMenuItems(
          submenuRef.current,
          '[data-menu-level="submenu"]'
        );
        if (subItems.length === 0) return;
        const activeIndex = activeEl ? subItems.indexOf(activeEl) : -1;
        if (event.key === "ArrowDown" || event.key === "ArrowUp") {
          event.preventDefault();
          const direction = event.key === "ArrowDown" ? 1 : -1;
          const nextIndex =
            activeIndex === -1
              ? direction === 1
                ? 0
                : subItems.length - 1
              : (activeIndex + direction + subItems.length) % subItems.length;
          subItems[nextIndex]?.focus();
        } else if (event.key === "Home") {
          event.preventDefault();
          subItems[0]?.focus();
        } else if (event.key === "End") {
          event.preventDefault();
          subItems[subItems.length - 1]?.focus();
        }
        return;
      }

      if (event.key === "ArrowRight" && activeEl) {
        const rawIndex = activeEl.getAttribute("data-submenu-index");
        if (rawIndex !== null) {
          event.preventDefault();
          const idx = Number(rawIndex);
          if (Number.isInteger(idx)) {
            if (openSubmenuIndex === idx) {
              const firstSub = getEnabledMenuItems(
                submenuRef.current,
                '[data-menu-level="submenu"]'
              )[0];
              firstSub?.focus();
            } else {
              focusSubmenuOnOpenRef.current = true;
              setOpenSubmenuIndex(idx);
            }
          }
          return;
        }
      }

      if (event.key === "ArrowLeft" && openSubmenuIndex !== null) {
        event.preventDefault();
        setOpenSubmenuIndex(null);
        return;
      }

      const rootItems = getEnabledMenuItems(
        menuRef.current,
        '[data-menu-level="root"]'
      );
      if (rootItems.length === 0) return;
      const activeIndex = activeEl ? rootItems.indexOf(activeEl) : -1;
      if (event.key === "ArrowDown" || event.key === "ArrowUp") {
        event.preventDefault();
        const direction = event.key === "ArrowDown" ? 1 : -1;
        const nextIndex =
          activeIndex === -1
            ? direction === 1
              ? 0
              : rootItems.length - 1
            : (activeIndex + direction + rootItems.length) % rootItems.length;
        rootItems[nextIndex]?.focus();
      } else if (event.key === "Home") {
        event.preventDefault();
        rootItems[0]?.focus();
      } else if (event.key === "End") {
        event.preventDefault();
        rootItems[rootItems.length - 1]?.focus();
      }
    };

    document.addEventListener("mousedown", handleMouseDown);
    document.addEventListener("keydown", handleKeyDown);
    return () => {
      document.removeEventListener("mousedown", handleMouseDown);
      document.removeEventListener("keydown", handleKeyDown);
    };
  }, [open, openSubmenuIndex]);

  const closeAll = () => {
    setOpenSubmenuIndex(null);
    setOpen(false);
  };

  return (
    <div ref={containerRef} className={`relative ${className}`}>
      <button
        ref={triggerRef}
        type="button"
        aria-haspopup="menu"
        aria-expanded={open}
        onClick={() => setOpen((value) => !value)}
        className="inline-flex h-7 items-center gap-0.5 rounded-[4px] px-2 text-xs font-medium transition-colors focus:outline-none"
        style={{
          backgroundColor: open ? "var(--bg-elevated)" : "transparent",
          color: open ? "var(--text-primary)" : "var(--text-secondary)",
        }}
        onMouseEnter={(event) => {
          if (!open) {
            event.currentTarget.style.backgroundColor = "var(--bg-elevated)";
          }
        }}
        onMouseLeave={(event) => {
          if (!open) {
            event.currentTarget.style.backgroundColor = "transparent";
          }
        }}
      >
        <span>{label}</span>
        <ChevronDown className="h-3 w-3 opacity-60" aria-hidden="true" />
      </button>

      {open ? (
        <div
          ref={menuRef}
          role="menu"
          aria-label={label}
          className="absolute left-0 top-full z-50 mt-1 min-w-[210px] rounded-[6px] border p-1 shadow-xl"
          style={{
            backgroundColor: "var(--bg-panel)",
            borderColor: "var(--border-strong)",
          }}
        >
          {items.map((item, index) => {
            if (item.kind === "separator") {
              return (
                <div
                  key={`separator-${index}`}
                  role="separator"
                  className="my-1 h-px"
                  style={{ backgroundColor: "var(--border-subtle)" }}
                />
              );
            }

            if (item.kind === "submenu") {
              const isSubOpen = openSubmenuIndex === index && !item.disabled;
              return (
                <div
                  key={`submenu-${item.label}-${index}`}
                  className="relative"
                  onMouseEnter={() => {
                    if (!item.disabled) setOpenSubmenuIndex(index);
                  }}
                >
                  <button
                    type="button"
                    role="menuitem"
                    data-menu-level="root"
                    data-submenu-index={index}
                    aria-haspopup="menu"
                    aria-expanded={isSubOpen}
                    aria-label={item.ariaLabel ?? item.label}
                    disabled={item.disabled}
                    onClick={() => {
                      if (item.disabled) return;
                      setOpenSubmenuIndex((prev) =>
                        prev === index ? null : index
                      );
                    }}
                    className="flex w-full items-center gap-2 rounded-[4px] px-2 py-1.5 text-left text-xs transition-colors hover:bg-[var(--bg-elevated)] focus:bg-[var(--bg-elevated)] focus:outline-none disabled:cursor-not-allowed disabled:opacity-40 disabled:hover:bg-transparent"
                    style={{
                      color: isSubOpen
                        ? "var(--text-primary)"
                        : "var(--text-secondary)",
                      backgroundColor: isSubOpen
                        ? "var(--bg-elevated)"
                        : undefined,
                    }}
                  >
                    <span className="flex h-3.5 w-3.5 shrink-0 items-center justify-center">
                      {item.icon ?? null}
                    </span>
                    <span className="min-w-0 flex-1 truncate">{item.label}</span>
                    <ChevronRight
                      className="h-3 w-3 shrink-0 opacity-60"
                      aria-hidden="true"
                    />
                  </button>

                  {isSubOpen ? (
                    <div
                      ref={submenuRef}
                      role="menu"
                      aria-label={item.ariaLabel ?? item.label}
                      className="absolute left-full top-0 z-50 ml-0.5 min-w-[190px] rounded-[6px] border p-1 shadow-xl"
                      style={{
                        backgroundColor: "var(--bg-panel)",
                        borderColor: "var(--border-strong)",
                      }}
                    >
                      {item.items.map((subItem, subIndex) => {
                        if (subItem.kind === "separator") {
                          return (
                            <div
                              key={`sub-separator-${subIndex}`}
                              role="separator"
                              className="my-1 h-px"
                              style={{ backgroundColor: "var(--border-subtle)" }}
                            />
                          );
                        }
                        if (subItem.kind === "submenu") {
                          // Nested level-3 submenus are not used; render label cleanly if ever passed.
                          return null;
                        }
                        return (
                          <button
                            key={`sub-${subItem.label}-${subIndex}`}
                            type="button"
                            role="menuitem"
                            data-menu-level="submenu"
                            aria-label={subItem.ariaLabel ?? subItem.label}
                            disabled={subItem.disabled}
                            onClick={() => {
                              closeAll();
                              subItem.onSelect();
                            }}
                            className="flex w-full items-center gap-2 rounded-[4px] px-2 py-1.5 text-left text-xs transition-colors hover:bg-[var(--bg-elevated)] focus:bg-[var(--bg-elevated)] focus:outline-none disabled:cursor-not-allowed disabled:opacity-40 disabled:hover:bg-transparent"
                            style={{ color: "var(--text-secondary)" }}
                          >
                            <span className="flex h-3.5 w-3.5 shrink-0 items-center justify-center">
                              {subItem.checked ? (
                                <Check
                                  className="h-3.5 w-3.5"
                                  style={{ color: "var(--accent-blue)" }}
                                  aria-hidden="true"
                                />
                              ) : (
                                subItem.icon ?? null
                              )}
                            </span>
                            <span className="min-w-0 flex-1 truncate">
                              {subItem.label}
                            </span>
                            {subItem.shortcut ? (
                              <span
                                className="shrink-0 font-mono text-[10px] tabular-nums"
                                style={{ color: "var(--text-muted)" }}
                              >
                                {subItem.shortcut}
                              </span>
                            ) : null}
                          </button>
                        );
                      })}
                    </div>
                  ) : null}
                </div>
              );
            }

            return (
              <button
                key={`${item.label}-${index}`}
                type="button"
                role="menuitem"
                data-menu-level="root"
                aria-label={item.ariaLabel ?? item.label}
                disabled={item.disabled}
                onMouseEnter={() => {
                  if (openSubmenuIndex !== null) setOpenSubmenuIndex(null);
                }}
                onClick={() => {
                  closeAll();
                  item.onSelect();
                }}
                className="flex w-full items-center gap-2 rounded-[4px] px-2 py-1.5 text-left text-xs transition-colors hover:bg-[var(--bg-elevated)] focus:bg-[var(--bg-elevated)] focus:outline-none disabled:cursor-not-allowed disabled:opacity-40 disabled:hover:bg-transparent"
                style={{ color: "var(--text-secondary)" }}
              >
                <span className="flex h-3.5 w-3.5 shrink-0 items-center justify-center">
                  {item.checked ? (
                    <Check
                      className="h-3.5 w-3.5"
                      style={{ color: "var(--accent-blue)" }}
                      aria-hidden="true"
                    />
                  ) : (
                    item.icon ?? null
                  )}
                </span>
                <span className="min-w-0 flex-1 truncate">{item.label}</span>
                {item.shortcut ? (
                  <span
                    className="shrink-0 font-mono text-[10px] tabular-nums"
                    style={{ color: "var(--text-muted)" }}
                  >
                    {item.shortcut}
                  </span>
                ) : null}
              </button>
            );
          })}
        </div>
      ) : null}
    </div>
  );
}

export default MenuDropdown;
