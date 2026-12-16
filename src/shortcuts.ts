export type ShortcutAction =
  | "new_pane"
  | "close_pane"
  | "focus_prev_pane"
  | "focus_next_pane"
  | "zoom_pane"
  | "zoom_in"
  | "zoom_out"
  | "zoom_reset"
  | "view_1"
  | "view_2"
  | "view_3"
  | "view_4"
  | "view_5"
  | "view_6"
  | "view_7"
  | "view_8"
  | "view_9"
  | "view_0";

export interface ShortcutMap {
  readonly new_pane: string;
  readonly close_pane: string;
  readonly focus_prev_pane: string;
  readonly focus_next_pane: string;
  readonly zoom_pane: string;
  readonly zoom_in: string;
  readonly zoom_out: string;
  readonly zoom_reset: string;
  readonly view_1: string;
  readonly view_2: string;
  readonly view_3: string;
  readonly view_4: string;
  readonly view_5: string;
  readonly view_6: string;
  readonly view_7: string;
  readonly view_8: string;
  readonly view_9: string;
  readonly view_0: string;
  readonly copy: string;
  readonly paste: string;
  readonly newline_sequence: string;
}

export const DEFAULT_SHORTCUTS: ShortcutMap = {
  new_pane: "Ctrl+Shift+T",
  close_pane: "Ctrl+Shift+W",
  focus_prev_pane: "Ctrl+Shift+Left",
  focus_next_pane: "Ctrl+Shift+Right",
  zoom_pane: "Ctrl+Shift+Z",
  zoom_in: "Ctrl+=",
  zoom_out: "Ctrl+-",
  zoom_reset: "Ctrl+0",
  view_1: "Alt+1",
  view_2: "Alt+2",
  view_3: "Alt+3",
  view_4: "Alt+4",
  view_5: "Alt+5",
  view_6: "Alt+6",
  view_7: "Alt+7",
  view_8: "Alt+8",
  view_9: "Alt+9",
  view_0: "Alt+0",
  copy: "Ctrl+Shift+C",
  paste: "Ctrl+Shift+V",
  newline_sequence: "\x1b\r",
};

const GLOBAL_ACTIONS: readonly ShortcutAction[] = [
  "new_pane",
  "close_pane",
  "focus_prev_pane",
  "focus_next_pane",
  "zoom_pane",
  "zoom_in",
  "zoom_out",
  "zoom_reset",
  "view_1",
  "view_2",
  "view_3",
  "view_4",
  "view_5",
  "view_6",
  "view_7",
  "view_8",
  "view_9",
  "view_0",
];

interface ParsedCombo {
  readonly ctrl: boolean;
  readonly shift: boolean;
  readonly alt: boolean;
  readonly meta: boolean;
  readonly key: string;
}

export function matchGlobalShortcut(
  event: KeyboardEvent,
  shortcuts: ShortcutMap,
): ShortcutAction | null {
  for (const action of GLOBAL_ACTIONS) {
    const binding = shortcuts[action];
    if (matchesShortcutBinding(event, binding)) {
      return action;
    }
  }
  if (isZoomPlusAlias(event, shortcuts.zoom_in)) {
    return "zoom_in";
  }
  return null;
}

function isZoomPlusAlias(event: KeyboardEvent, zoomInBinding: string): boolean {
  if (zoomInBinding !== "Ctrl+=") {
    return false;
  }
  return event.ctrlKey && !event.altKey && !event.metaKey && event.key === "+";
}

export function matchesShortcutBinding(event: KeyboardEvent, combo: string): boolean {
  return matchesCombo(event, parseCombo(combo));
}

function parseCombo(combo: string): ParsedCombo {
  const parts = combo
    .split("+")
    .map((part) => part.trim())
    .filter((part) => part.length > 0);
  let ctrl = false;
  let shift = false;
  let alt = false;
  let meta = false;
  let key = "";

  for (const part of parts) {
    const lower = part.toLowerCase();
    if (lower === "ctrl" || lower === "control") {
      ctrl = true;
    } else if (lower === "shift") {
      shift = true;
    } else if (lower === "alt") {
      alt = true;
    } else if (lower === "meta" || lower === "super") {
      meta = true;
    } else {
      key = normalizeKeyName(part);
    }
  }
  return { ctrl, shift, alt, meta, key };
}

function matchesCombo(event: KeyboardEvent, combo: ParsedCombo): boolean {
  if (combo.key.length === 0) {
    return false;
  }
  if (
    event.ctrlKey !== combo.ctrl ||
    event.shiftKey !== combo.shift ||
    event.altKey !== combo.alt ||
    event.metaKey !== combo.meta
  ) {
    return false;
  }
  return normalizeKeyName(event.key) === combo.key;
}

function normalizeKeyName(rawKey: string): string {
  const lower = rawKey.toLowerCase();
  if (lower === "left" || lower === "arrowleft") {
    return "arrowleft";
  }
  if (lower === "right" || lower === "arrowright") {
    return "arrowright";
  }
  if (lower === "up" || lower === "arrowup") {
    return "arrowup";
  }
  if (lower === "down" || lower === "arrowdown") {
    return "arrowdown";
  }
  return lower;
}
