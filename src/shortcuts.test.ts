import { describe, expect, it } from "vitest";

import { DEFAULT_SHORTCUTS, matchesShortcutBinding, matchGlobalShortcut } from "./shortcuts";

function fakeKeyEvent(props: {
  key: string;
  ctrlKey?: boolean;
  shiftKey?: boolean;
  altKey?: boolean;
  metaKey?: boolean;
}): KeyboardEvent {
  return {
    key: props.key,
    ctrlKey: Boolean(props.ctrlKey),
    shiftKey: Boolean(props.shiftKey),
    altKey: Boolean(props.altKey),
    metaKey: Boolean(props.metaKey),
  } as KeyboardEvent;
}

describe("shortcut matching", () => {
  it("matches Ctrl+Shift+Left/Right for pane focus and ignores Alt+Arrow", () => {
    expect(
      matchGlobalShortcut(
        fakeKeyEvent({ key: "ArrowLeft", ctrlKey: true, shiftKey: true }),
        DEFAULT_SHORTCUTS,
      ),
    ).toBe("focus_prev_pane");

    expect(
      matchGlobalShortcut(
        fakeKeyEvent({ key: "ArrowRight", ctrlKey: true, shiftKey: true }),
        DEFAULT_SHORTCUTS,
      ),
    ).toBe("focus_next_pane");

    expect(
      matchGlobalShortcut(fakeKeyEvent({ key: "ArrowLeft", altKey: true }), DEFAULT_SHORTCUTS),
    ).toBeNull();
  });

  it("matches Alt+0..9 view switches and custom config overrides", () => {
    expect(matchGlobalShortcut(fakeKeyEvent({ key: "1", altKey: true }), DEFAULT_SHORTCUTS)).toBe(
      "view_1",
    );
    expect(matchGlobalShortcut(fakeKeyEvent({ key: "0", altKey: true }), DEFAULT_SHORTCUTS)).toBe(
      "view_0",
    );

    const custom = { ...DEFAULT_SHORTCUTS, new_pane: "Ctrl+Shift+N" };
    expect(
      matchGlobalShortcut(fakeKeyEvent({ key: "N", ctrlKey: true, shiftKey: true }), custom),
    ).toBe("new_pane");
    expect(
      matchesShortcutBinding(
        fakeKeyEvent({ key: "C", ctrlKey: true, shiftKey: true }),
        custom.copy,
      ),
    ).toBe(true);
  });

  it("matches font zoom shortcuts including Ctrl++ alias", () => {
    expect(matchGlobalShortcut(fakeKeyEvent({ key: "=", ctrlKey: true }), DEFAULT_SHORTCUTS)).toBe(
      "zoom_in",
    );
    expect(
      matchGlobalShortcut(
        fakeKeyEvent({ key: "+", ctrlKey: true, shiftKey: true }),
        DEFAULT_SHORTCUTS,
      ),
    ).toBe("zoom_in");
    expect(matchGlobalShortcut(fakeKeyEvent({ key: "-", ctrlKey: true }), DEFAULT_SHORTCUTS)).toBe(
      "zoom_out",
    );
    expect(matchGlobalShortcut(fakeKeyEvent({ key: "0", ctrlKey: true }), DEFAULT_SHORTCUTS)).toBe(
      "zoom_reset",
    );
  });
});
