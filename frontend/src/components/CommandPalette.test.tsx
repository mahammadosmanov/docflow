import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

import { makeStrings } from "../i18n";
import { CommandPalette, filterPaletteItems, type PaletteItem } from "./CommandPalette";

afterEach(cleanup);

const item = (label: string, keywords = ""): PaletteItem => ({
  id: label,
  group: "Operations",
  label,
  keywords,
  run: vi.fn(),
});

describe("quick search", () => {
  it("matches every word without accents and ranks label matches first", () => {
    const items = [item("Yazdırma", "tarama kuyruğu"), item("Hızlı RFI Taraması")];
    expect(filterPaletteItems(items, "tarama").map((entry) => entry.label)).toEqual([
      "Hızlı RFI Taraması",
      "Yazdırma",
    ]);
    expect(filterPaletteItems(items, "hizli rfi")).toEqual([items[1]]);
    expect(filterPaletteItems(items, "hizli excel")).toEqual([]);
  });

  it("runs the highlighted item with the keyboard and closes first", () => {
    const items = [item("First"), item("Second")];
    const onClose = vi.fn();
    render(<CommandPalette items={items} s={makeStrings("en")} onClose={onClose} />);
    const input = screen.getByRole("combobox");
    expect(input).toHaveFocus();
    fireEvent.keyDown(input, { key: "ArrowDown" });
    expect(screen.getByRole("option", { name: /Second/ })).toHaveAttribute("aria-selected", "true");
    fireEvent.keyDown(input, { key: "Enter" });
    expect(onClose).toHaveBeenCalledOnce();
    expect(items[1].run).toHaveBeenCalledOnce();
    expect(items[0].run).not.toHaveBeenCalled();
  });
});
