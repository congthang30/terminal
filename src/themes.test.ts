import { describe, expect, it } from "vitest";

import { hexToRgba } from "./theme-apply";
import { applyThemeById, DEFAULT_THEME_ID, getThemeById, THEME_PRESETS } from "./themes";

describe("theme presets and runtime application", () => {
  it("defaults to Nord and includes 12 unique presets with valid hex colors", () => {
    expect(DEFAULT_THEME_ID).toBe("nord");
    expect(THEME_PRESETS).toHaveLength(12);
    const ids = new Set(THEME_PRESETS.map((item) => item.id));
    expect(ids.size).toBe(THEME_PRESETS.length);
    for (const preset of THEME_PRESETS) {
      expect(preset.bgWindow).toMatch(/^#[0-9a-f]{6}$/i);
      expect(preset.accent).toMatch(/^#[0-9a-f]{6}$/i);
      expect(preset.ansi.red).toMatch(/^#[0-9a-f]{6}$/i);
    }
  });

  it("falls back to Nord when given an unknown theme id", () => {
    expect(getThemeById("nonexistent-theme").id).toBe("nord");
    expect(getThemeById("dracula").id).toBe("dracula");
  });

  it("writes CSS variables onto the target style declaration", () => {
    const written = new Map<string, string>();
    const fakeStyle = {
      setProperty: (name: string, value: string) => {
        written.set(name, value);
      },
    } as unknown as CSSStyleDeclaration;

    const applied = applyThemeById("nord", fakeStyle);
    expect(applied.id).toBe("nord");
    expect(written.get("--bg-window")).toBe("#2e3440");
    expect(written.get("--accent-cyan")).toBe("#88c0d0");
    expect(written.get("--ansi-red")).toBe("#bf616a");
    expect(hexToRgba("#88c0d0", 0.5)).toBe("rgba(136, 192, 208, 0.5)");
  });
});
