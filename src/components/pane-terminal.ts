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

export function createXtermInstance(fontSize?: number): Terminal {
  const computed = getComputedStyle(document.documentElement);
  const readVar = (name: string, fallback: string): string => {
    const value = computed.getPropertyValue(name).trim();
    return value.length > 0 ? value : fallback;
  };
  const theme: ITheme = {
    background: "rgba(0, 0, 0, 0)",
    foreground: readVar("--text-primary", "#f4f8fa"),
    cursor: readVar("--accent-cyan", "#22d3ee"),
    cursorAccent: readVar("--bg-window", "#0c0d11"),
    selectionBackground: readVar("--bg-active-surface", "rgba(34, 211, 238, 0.25)"),
    black: readVar("--ansi-black", "#1e2430"),
    red: readVar("--ansi-red", "#f87171"),
    green: readVar("--ansi-green", "#4ade80"),
    yellow: readVar("--ansi-yellow", "#facc15"),
    blue: readVar("--ansi-blue", "#60a5fa"),
    magenta: readVar("--ansi-magenta", "#c084fc"),
    cyan: readVar("--ansi-cyan", "#22d3ee"),
    white: readVar("--ansi-white", "#e2e8f0"),
    brightBlack: readVar("--ansi-bright-black", "#64748b"),
    brightRed: readVar("--ansi-bright-red", "#fca5a5"),
    brightGreen: readVar("--ansi-bright-green", "#86efac"),
    brightYellow: readVar("--ansi-bright-yellow", "#fde047"),
    brightBlue: readVar("--ansi-bright-blue", "#93c5fd"),
    brightMagenta: readVar("--ansi-bright-magenta", "#d8b4fe"),
    brightCyan: readVar("--ansi-bright-cyan", "#67e8f9"),
    brightWhite: readVar("--ansi-bright-white", "#f8fafc"),
  };
  return new Terminal({
    allowTransparency: true,
    cursorBlink: true,
    drawBoldTextInBrightColors: true,
    scrollback: SCROLLBACK_LINES,
    fontFamily: readVar("--font-mono", "monospace"),
    fontSize: fontSize ?? Number.parseInt(readVar("--font-size-term", "13"), 10),
    theme,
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
