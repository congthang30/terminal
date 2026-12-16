import "@xterm/xterm/css/xterm.css";

import { FitAddon } from "@xterm/addon-fit";
import { WebLinksAddon } from "@xterm/addon-web-links";
import { WebglAddon } from "@xterm/addon-webgl";
import { type ITheme, Terminal } from "@xterm/xterm";

import {
  normalizeIpcError,
  openExternalUrl,
  ptyWrite,
  readClipboardText,
  writeClipboardText,
} from "../ipc";
import { matchesShortcutBinding } from "../shortcuts";

const SCROLLBACK_LINES = 10_000;
const MAX_FRAME_BYTES = 131_072;
const IME_KEY_CODE = 229;
const DEFAULT_COLS = 80;
const DEFAULT_ROWS = 24;
const DEFAULT_NEWLINE_SEQUENCE = "\x1b\r";
const ENCODER = new TextEncoder();

export interface TerminalKeyContext {
  readonly paneId: string;
  readonly copyShortcut?: string;
  readonly pasteShortcut?: string;
  readonly newlineSequence?: string;
  readonly isGlobalShortcut?: (event: KeyboardEvent) => boolean;
  readonly getIsExited: () => boolean;
  readonly onRestart: () => void;
  readonly onError: (message: string) => void;
}

export function buildXtermThemeFromCss(): ITheme {
  const computed = getComputedStyle(document.documentElement);
  const readVar = (name: string, fallback: string): string => {
    const value = computed.getPropertyValue(name).trim();
    return value.length > 0 ? value : fallback;
  };
  return {
    background: "rgba(0, 0, 0, 0)",
    foreground: readVar("--text-primary", "#eceff4"),
    cursor: readVar("--accent-cyan", "#88c0d0"),
    cursorAccent: readVar("--bg-window", "#2e3440"),
    selectionBackground: readVar("--bg-active-surface", "rgba(136, 192, 208, 0.25)"),
    black: readVar("--ansi-black", "#3b4252"),
    red: readVar("--ansi-red", "#bf616a"),
    green: readVar("--ansi-green", "#a3be8c"),
    yellow: readVar("--ansi-yellow", "#ebcb8b"),
    blue: readVar("--ansi-blue", "#81a1c1"),
    magenta: readVar("--ansi-magenta", "#b48ead"),
    cyan: readVar("--ansi-cyan", "#88c0d0"),
    white: readVar("--ansi-white", "#e5e9f0"),
    brightBlack: readVar("--ansi-bright-black", "#4c566a"),
    brightRed: readVar("--ansi-bright-red", "#d08770"),
    brightGreen: readVar("--ansi-bright-green", "#b5d29c"),
    brightYellow: readVar("--ansi-bright-yellow", "#f3d9a4"),
    brightBlue: readVar("--ansi-bright-blue", "#8fbcbb"),
    brightMagenta: readVar("--ansi-bright-magenta", "#c8a5c3"),
    brightCyan: readVar("--ansi-bright-cyan", "#9ad2e1"),
    brightWhite: readVar("--ansi-bright-white", "#eceff4"),
  };
}

export function createXtermInstance(fontSize?: number): Terminal {
  const computed = getComputedStyle(document.documentElement);
  const fontFamily = computed.getPropertyValue("--font-mono").trim() || "monospace";
  const defaultSize = Number.parseInt(
    computed.getPropertyValue("--font-size-term").trim() || "13",
    10,
  );
  return new Terminal({
    allowTransparency: true,
    cursorBlink: true,
    drawBoldTextInBrightColors: true,
    scrollback: SCROLLBACK_LINES,
    fontFamily,
    fontSize: fontSize ?? defaultSize,
    theme: buildXtermThemeFromCss(),
  });
}

export function loadTerminalAddons(
  terminal: Terminal,
  paneId: string,
  isDomRendererForced: boolean,
  onError: (message: string) => void,
): { fitAddon: FitAddon; webglAddon: WebglAddon | null } {
  const fitAddon = new FitAddon();
  const webLinksAddon = new WebLinksAddon((_event, uri) => {
    void openExternalUrl(uri).catch((error) => {
      onError(`Failed to open link: ${normalizeIpcError(error).message}`);
    });
  });
  terminal.loadAddon(fitAddon);
  terminal.loadAddon(webLinksAddon);
  const webglAddon = isDomRendererForced ? null : attachWebglWithFallback(terminal, paneId);
  return { fitAddon, webglAddon };
}

function attachWebglWithFallback(terminal: Terminal, paneId: string): WebglAddon | null {
  try {
    const webgl = new WebglAddon();
    webgl.onContextLoss(() => {
      console.warn(`[ct-terminal] WebGL context lost on ${paneId}; falling back to DOM renderer`);
      webgl.dispose();
    });
    terminal.loadAddon(webgl);
    return webgl;
  } catch (error) {
    const reason = error instanceof Error ? error.message : String(error);
    console.warn(`[ct-terminal] WebGL init failed on ${paneId} (${reason}); using DOM renderer`);
    return null;
  }
}

export function attachTerminalKeyHandler(terminal: Terminal, ctx: TerminalKeyContext): void {
  const newlineSeq = ctx.newlineSequence ?? DEFAULT_NEWLINE_SEQUENCE;
  terminal.attachCustomKeyEventHandler((event) => {
    if (event.isComposing || event.keyCode === IME_KEY_CODE) {
      return true;
    }
    if (ctx.getIsExited() && event.type === "keydown" && event.key === "Enter") {
      event.preventDefault();
      ctx.onRestart();
      return false;
    }
    if (ctx.isGlobalShortcut?.(event)) {
      return false;
    }
    if (isShiftEnter(event)) {
      return handleShiftEnter(event, ctx.paneId, newlineSeq, ctx.onError);
    }
    return handleClipboardShortcut(
      event,
      terminal,
      ctx.copyShortcut ?? "Ctrl+Shift+C",
      ctx.pasteShortcut ?? "Ctrl+Shift+V",
      ctx.onError,
    );
  });
}

function isShiftEnter(event: KeyboardEvent): boolean {
  return (
    event.key === "Enter" && event.shiftKey && !event.ctrlKey && !event.altKey && !event.metaKey
  );
}

function handleShiftEnter(
  event: KeyboardEvent,
  paneId: string,
  newlineSeq: string,
  onError: (message: string) => void,
): boolean {
  if (event.type === "keydown") {
    event.preventDefault();
    void ptyWrite(paneId, ENCODER.encode(newlineSeq)).catch((error) => {
      onError(normalizeIpcError(error).message);
    });
  }
  return false;
}

function handleClipboardShortcut(
  event: KeyboardEvent,
  terminal: Terminal,
  copyCombo: string,
  pasteCombo: string,
  onError: (message: string) => void,
): boolean {
  if (matchesShortcutBinding(event, copyCombo) && terminal.hasSelection()) {
    if (event.type === "keydown") {
      void writeClipboardText(terminal.getSelection()).catch((error) => {
        onError(normalizeIpcError(error).message);
      });
    }
    return false;
  }
  if (matchesShortcutBinding(event, pasteCombo)) {
    if (event.type === "keydown") {
      void pasteClipboardIntoTerminal(terminal, onError);
    }
    return false;
  }
  return true;
}

export async function pasteClipboardIntoTerminal(
  terminal: Terminal,
  onError: (message: string) => void,
): Promise<void> {
  try {
    const text = await readClipboardText();
    if (text.length > 0) {
      terminal.paste(text);
    }
  } catch (error) {
    onError(normalizeIpcError(error).message);
  }
}

export function drainOutputFrame(
  terminal: Terminal,
  queue: Uint8Array[],
  reschedule: () => void,
): void {
  let bytesWritten = 0;
  while (queue.length > 0 && bytesWritten < MAX_FRAME_BYTES) {
    const chunk = queue.shift();
    if (chunk === undefined) {
      break;
    }
    terminal.write(chunk);
    bytesWritten += chunk.byteLength;
  }
  if (queue.length > 0) {
    reschedule();
  }
}

export function fitAndReadDims(
  fitAddon: FitAddon,
  terminal: Terminal,
): { cols: number; rows: number } {
  try {
    fitAddon.fit();
  } catch (error) {
    if (terminal.cols <= 0 || terminal.rows <= 0) {
      console.warn(`[ct-terminal] fit deferred: ${String(error)}`);
    }
  }
  return {
    cols: Math.max(1, terminal.cols || DEFAULT_COLS),
    rows: Math.max(1, terminal.rows || DEFAULT_ROWS),
  };
}

export function encodeBinaryString(data: string): Uint8Array {
  const bytes = new Uint8Array(data.length);
  for (let index = 0; index < data.length; index += 1) {
    bytes[index] = data.charCodeAt(index) & 0xff;
  }
  return bytes;
}

export function attachZoomWheelListener(
  viewportElement: HTMLElement,
  onFontSizeDelta?: (delta: 1 | -1) => void,
): void {
  if (onFontSizeDelta === undefined) {
    return;
  }
  viewportElement.addEventListener(
    "wheel",
    (event) => {
      if (!event.ctrlKey || event.deltaY === 0) {
        return;
      }
      event.preventDefault();
      onFontSizeDelta(event.deltaY < 0 ? 1 : -1);
    },
    { passive: false },
  );
}
