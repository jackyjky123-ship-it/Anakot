import "@testing-library/jest-dom/vitest";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { useEditorStore } from "../../../store/useEditorStore";
import { createDemoManifest } from "../../../templates/demoProject";
import { TopBar } from "../TopBar";

describe("TopBar (Modern 40px Studio Bar)", () => {
  beforeEach(() => {
    useEditorStore.getState().reset();
    useEditorStore.getState().loadProject(createDemoManifest());
  });

  afterEach(() => {
    cleanup();
    useEditorStore.getState().reset();
  });

  it("renders File menu, Import button, aspect ratio switcher, Undo/Redo, and Export CTA", () => {
    const onOpenExport = vi.fn();
    const onNewProject = vi.fn();
    const onImportMedia = vi.fn();
    render(
      <TopBar
        onOpenTemplates={vi.fn()}
        onNewProject={onNewProject}
        onOpenExport={onOpenExport}
        onImportMedia={onImportMedia}
      />
    );

    expect(screen.getByRole("button", { name: "File" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /Import/i })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "16:9" })).toHaveAttribute(
      "aria-pressed",
      "true"
    );

    // Switch aspect ratio to 9:16
    fireEvent.click(screen.getByRole("button", { name: "9:16" }));
    expect(useEditorStore.getState().manifest?.width).toBe(1080);
    expect(useEditorStore.getState().manifest?.height).toBe(1920);

    fireEvent.click(screen.getByRole("button", { name: /Import/i }));
    expect(onImportMedia).toHaveBeenCalledTimes(1);

    fireEvent.click(screen.getByRole("button", { name: /Export/i }));
    expect(onOpenExport).toHaveBeenCalledTimes(1);

    fireEvent.click(screen.getByRole("button", { name: "File" }));
    fireEvent.click(screen.getByRole("menuitem", { name: /New project/i }));
    expect(onNewProject).toHaveBeenCalledTimes(1);
    expect(screen.queryByRole("menu")).not.toBeInTheDocument();
  });

  it("allows inline renaming of the project and closes menus on Escape", () => {
    render(<TopBar onOpenTemplates={vi.fn()} />);

    fireEvent.click(screen.getByTestId("topbar-project-name"));
    const input = screen.getByLabelText("Project name");
    fireEvent.change(input, { target: { value: "My Launch Cut" } });
    fireEvent.keyDown(input, { key: "Enter" });
    expect(useEditorStore.getState().manifest?.name).toBe("My Launch Cut");

    fireEvent.click(screen.getByRole("button", { name: "File" }));
    expect(screen.getByRole("menu")).toBeInTheDocument();
    fireEvent.keyDown(document, { key: "Escape" });
    expect(screen.queryByRole("menu")).not.toBeInTheDocument();
  });
});
