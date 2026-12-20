import "@testing-library/jest-dom/vitest";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { MenuDropdown, type MenuDropdownItem } from "../MenuDropdown";

describe("MenuDropdown", () => {
  afterEach(() => cleanup());

  it("opens submenu on hover and ArrowRight, closes submenu on ArrowLeft, and closes both levels on Escape", () => {
    const onGlow = vi.fn();
    const onBlur = vi.fn();
    const onColor = vi.fn();

    const items: MenuDropdownItem[] = [
      { kind: "action", label: "Color", onSelect: onColor },
      {
        kind: "submenu",
        label: "Effect Strip",
        items: [
          { kind: "action", label: "Glow", onSelect: onGlow },
          { kind: "action", label: "Gaussian Blur", onSelect: onBlur },
        ],
      },
    ];

    render(<MenuDropdown label="Add" items={items} />);

    // Open root menu
    fireEvent.click(screen.getByRole("button", { name: "Add" }));
    expect(screen.getByRole("menu", { name: "Add" })).toBeInTheDocument();
    expect(
      screen.queryByRole("menu", { name: "Effect Strip" })
    ).not.toBeInTheDocument();

    // Hover opens submenu
    const subTrigger = screen.getByRole("menuitem", { name: "Effect Strip" });
    fireEvent.mouseEnter(subTrigger);
    expect(
      screen.getByRole("menu", { name: "Effect Strip" })
    ).toBeInTheDocument();

    // Hovering root action closes submenu
    fireEvent.mouseEnter(screen.getByRole("menuitem", { name: "Color" }));
    expect(
      screen.queryByRole("menu", { name: "Effect Strip" })
    ).not.toBeInTheDocument();

    // Keyboard ArrowRight opens submenu and focuses first item
    subTrigger.focus();
    fireEvent.keyDown(subTrigger, { key: "ArrowRight" });
    expect(
      screen.getByRole("menu", { name: "Effect Strip" })
    ).toBeInTheDocument();
    const glowItem = screen.getByRole("menuitem", { name: "Glow" });
    expect(document.activeElement).toBe(glowItem);

    // ArrowLeft closes submenu and returns focus to trigger
    fireEvent.keyDown(glowItem, { key: "ArrowLeft" });
    expect(
      screen.queryByRole("menu", { name: "Effect Strip" })
    ).not.toBeInTheDocument();
    expect(document.activeElement).toBe(subTrigger);

    // Reopen submenu and press Escape -> closes BOTH levels
    fireEvent.keyDown(subTrigger, { key: "ArrowRight" });
    expect(
      screen.getByRole("menu", { name: "Effect Strip" })
    ).toBeInTheDocument();
    fireEvent.keyDown(document.activeElement as HTMLElement, { key: "Escape" });
    expect(
      screen.queryByRole("menu", { name: "Effect Strip" })
    ).not.toBeInTheDocument();
    expect(screen.queryByRole("menu", { name: "Add" })).not.toBeInTheDocument();
  });

  it("suppresses global Space and Delete keydown events on window while open", () => {
    const onWindowKeyDown = vi.fn();
    window.addEventListener("keydown", onWindowKeyDown);

    try {
      const items: MenuDropdownItem[] = [
        { kind: "action", label: "Color", onSelect: vi.fn() },
      ];
      render(<MenuDropdown label="Add" items={items} />);

      fireEvent.click(screen.getByRole("button", { name: "Add" }));
      const colorItem = screen.getByRole("menuitem", { name: "Color" });

      fireEvent.keyDown(colorItem, { key: " " });
      fireEvent.keyDown(colorItem, { key: "Delete" });
      expect(onWindowKeyDown).not.toHaveBeenCalled();

      // Close menu -> global events propagate again
      fireEvent.keyDown(colorItem, { key: "Escape" });
      fireEvent.keyDown(document.body, { key: " " });
      expect(onWindowKeyDown).toHaveBeenCalledTimes(1);
    } finally {
      window.removeEventListener("keydown", onWindowKeyDown);
    }
  });

  it("invokes submenu action onSelect and closes both menu levels", () => {
    const onGlow = vi.fn();
    const items: MenuDropdownItem[] = [
      {
        kind: "submenu",
        label: "Effect Strip",
        items: [{ kind: "action", label: "Glow", onSelect: onGlow }],
      },
    ];
    render(<MenuDropdown label="Add" items={items} />);

    fireEvent.click(screen.getByRole("button", { name: "Add" }));
    fireEvent.mouseEnter(
      screen.getByRole("menuitem", { name: "Effect Strip" })
    );
    fireEvent.click(screen.getByRole("menuitem", { name: "Glow" }));

    expect(onGlow).toHaveBeenCalledTimes(1);
    expect(screen.queryByRole("menu")).not.toBeInTheDocument();
  });
});
