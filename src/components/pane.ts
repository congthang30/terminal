import { PANE_ICONS, type PaneIconId, WATERMARK_ICONS, type WatermarkId } from "../assets/icons";
import { normalizeIpcError, ptyKill, ptyResize, ptySpawn, ptyWrite } from "../ipc";
import {
  attachTerminalKeyHandler,
  attachZoomWheelListener,
  createXtermInstance,
  drainOutputFrame,
  encodeBinaryString,
  fitAndReadDims,
  loadTerminalAddons,
  pasteClipboardIntoTerminal,
} from "./pane-terminal";

const RESIZE_DEBOUNCE_MS = 40;
const DEFAULT_COLS = 80;
const DEFAULT_ROWS = 24;
const ENCODER = new TextEncoder();

export interface PaneMountOptions {
  readonly paneId: string;
  readonly title: string;
  readonly icon: PaneIconId;
  readonly watermark: WatermarkId;
  readonly cwd?: string;
  readonly startupCmd?: string;
  readonly fontSize?: number;
  readonly isDomRendererForced?: boolean;
  readonly copyShortcut?: string;
  readonly pasteShortcut?: string;
  readonly newlineSequence?: string;
  readonly isGlobalShortcut?: (event: KeyboardEvent) => boolean;
  readonly onFocusRequest: (paneId: string) => void;
  readonly onFontSizeDelta?: (delta: 1 | -1) => void;
  readonly onSpawnSuccess?: (paneId: string) => void;
  readonly onStatusError?: (paneId: string, message: string) => void;
}

export interface PaneController {
  readonly paneId: string;
  readonly element: HTMLElement;
  readonly headerElement: HTMLElement;
  readonly iconElement: HTMLElement;
  readonly titleElement: HTMLElement;
  focus: () => void;
  setFocused: (isFocused: boolean) => void;
  setTitle: (title: string) => void;
  setIcon: (icon: PaneIconId) => void;
  setWatermark: (watermark: WatermarkId) => void;
  setFontSize: (fontSize: number) => void;
  fit: () => void;
  handleProcessExit: (exitCode: number | null) => void;
  restart: () => Promise<void>;
  dispose: () => Promise<void>;
}

export function createTerminalPane(options: PaneMountOptions): PaneController {
  const paneElement = document.createElement("article");
  paneElement.className = "pane-slot";
  paneElement.dataset.paneId = options.paneId;
  paneElement.dataset.focused = "false";

  const { headerElement, iconElement, titleElement } = buildHeader(options.icon, options.title);
  const { bodyElement, watermarkElement, viewportElement, bannerElement } = buildBody(
    options.watermark,
  );
  paneElement.append(headerElement, bodyElement);

  const reportError = (message: string): void => {
    options.onStatusError?.(options.paneId, message);
  };
  const terminal = createXtermInstance(options.fontSize);
  terminal.open(viewportElement);
  const { fitAddon, webglAddon } = loadTerminalAddons(
    terminal,
    options.paneId,
    Boolean(options.isDomRendererForced),
    reportError,
  );

  let isExited = false;
  let isDisposed = false;
  let lastCols = DEFAULT_COLS;
  let lastRows = DEFAULT_ROWS;
  let resizeTimer: number | null = null;
  let frameHandle: number | null = null;
  const outputQueue: Uint8Array[] = [];

  const scheduleDrain = (): void => {
    if (frameHandle !== null || isDisposed) {
      return;
    }
    frameHandle = requestAnimationFrame(() => {
      frameHandle = null;
      drainOutputFrame(terminal, outputQueue, scheduleDrain);
    });
  };

  const spawnSession = async (): Promise<void> => {
    isExited = false;
    bannerElement.hidden = true;
    const dims = fitAndReadDims(fitAddon, terminal);
    lastCols = dims.cols;
    lastRows = dims.rows;
    try {
      await ptySpawn({
        paneId: options.paneId,
        cols: dims.cols,
        rows: dims.rows,
        cwd: options.cwd,
        startupCmd: options.startupCmd,
        onOutput: (bytes) => {
          outputQueue.push(bytes);
          scheduleDrain();
        },
      });
      options.onSpawnSuccess?.(options.paneId);
    } catch (error) {
      const ipcError = normalizeIpcError(error);
      showExitBanner(bannerElement, `spawn failed: ${ipcError.message}`);
      reportError(ipcError.message);
      isExited = true;
    }
  };

  const triggerFit = (): void => {
    if (isDisposed || viewportElement.clientWidth === 0 || viewportElement.clientHeight === 0) {
      return;
    }
    const dims = fitAndReadDims(fitAddon, terminal);
    if (dims.cols === lastCols && dims.rows === lastRows) {
      return;
    }
    lastCols = dims.cols;
    lastRows = dims.rows;
    if (!isExited) {
      void ptyResize(options.paneId, dims.cols, dims.rows).catch((error) => {
        reportError(normalizeIpcError(error).message);
      });
    }
  };

  const resizeObserver = new ResizeObserver(() => {
    if (resizeTimer !== null) {
      window.clearTimeout(resizeTimer);
    }
    resizeTimer = window.setTimeout(() => {
      resizeTimer = null;
      triggerFit();
    }, RESIZE_DEBOUNCE_MS);
  });
  resizeObserver.observe(viewportElement);

  const dataDisposable = terminal.onData((text) => {
    if (!isExited && !isDisposed) {
      void ptyWrite(options.paneId, ENCODER.encode(text)).catch((error) => {
        reportError(normalizeIpcError(error).message);
      });
    }
  });
  const binaryDisposable = terminal.onBinary((data) => {
    if (!isExited && !isDisposed) {
      void ptyWrite(options.paneId, encodeBinaryString(data)).catch((error) => {
        reportError(normalizeIpcError(error).message);
      });
    }
  });

  paneElement.addEventListener("mousedown", () => options.onFocusRequest(options.paneId));
  bannerElement.addEventListener("click", () => {
    void spawnSession();
  });
  viewportElement.addEventListener("auxclick", (event) => {
    if (event.button === 1 && !isExited) {
      event.preventDefault();
      void pasteClipboardIntoTerminal(terminal, reportError);
    }
  });
  attachZoomWheelListener(viewportElement, options.onFontSizeDelta);
  attachTerminalKeyHandler(terminal, {
    paneId: options.paneId,
    copyShortcut: options.copyShortcut,
    pasteShortcut: options.pasteShortcut,
    newlineSequence: options.newlineSequence,
    isGlobalShortcut: options.isGlobalShortcut,
    getIsExited: () => isExited,
    onRestart: () => {
      void spawnSession();
    },
    onError: reportError,
  });

  void spawnSession();

  return {
    paneId: options.paneId,
    element: paneElement,
    headerElement,
    iconElement,
    titleElement,
    focus: () => terminal.focus(),
    setFocused: (isFocused: boolean) => {
      paneElement.dataset.focused = String(isFocused);
    },
    setTitle: (title: string) => {
      titleElement.textContent = title;
    },
    setIcon: (icon: PaneIconId) => applyIconMarkup(iconElement, PANE_ICONS[icon]),
    setWatermark: (watermark: WatermarkId) =>
      applyWatermarkMarkup(watermarkElement, WATERMARK_ICONS[watermark]),
    setFontSize: (fontSize: number) => {
      terminal.options.fontSize = fontSize;
      triggerFit();
    },
    fit: triggerFit,
    handleProcessExit: (exitCode: number | null) => {
      isExited = true;
      const codeText = exitCode === null ? "?" : String(exitCode);
      showExitBanner(bannerElement, `[exited: code ${codeText}] — Enter to restart`);
    },
    restart: spawnSession,
    dispose: async () => {
      isDisposed = true;
      resizeObserver.disconnect();
      if (resizeTimer !== null) {
        window.clearTimeout(resizeTimer);
      }
      if (frameHandle !== null) {
        cancelAnimationFrame(frameHandle);
      }
      dataDisposable.dispose();
      binaryDisposable.dispose();
      webglAddon?.dispose();
      terminal.dispose();
      await killPtySafely(options.paneId, reportError);
    },
  };
}

async function killPtySafely(paneId: string, onError: (message: string) => void): Promise<void> {
  try {
    await ptyKill(paneId);
  } catch (error) {
    const ipcError = normalizeIpcError(error);
    if (ipcError.code !== "PTY_NOT_FOUND") {
      onError(ipcError.message);
    }
  }
}

function buildHeader(
  icon: PaneIconId,
  title: string,
): { headerElement: HTMLElement; iconElement: HTMLElement; titleElement: HTMLElement } {
  const headerElement = document.createElement("div");
  headerElement.className = "pane-header";
  const iconElement = document.createElement("span");
  iconElement.className = "pane-header-icon";
  applyIconMarkup(iconElement, PANE_ICONS[icon]);
  const titleElement = document.createElement("span");
  titleElement.className = "pane-title";
  titleElement.textContent = title;
  headerElement.append(iconElement, titleElement);
  return { headerElement, iconElement, titleElement };
}

function buildBody(watermark: WatermarkId): {
  bodyElement: HTMLElement;
  watermarkElement: HTMLElement;
  viewportElement: HTMLElement;
  bannerElement: HTMLButtonElement;
} {
  const bodyElement = document.createElement("div");
  bodyElement.className = "pane-body pane-body-terminal";
  const watermarkElement = document.createElement("div");
  watermarkElement.className = "pane-watermark";
  applyWatermarkMarkup(watermarkElement, WATERMARK_ICONS[watermark]);
  const viewportElement = document.createElement("div");
  viewportElement.className = "pane-terminal-viewport";
  const bannerElement = document.createElement("button");
  bannerElement.type = "button";
  bannerElement.className = "pane-exit-banner";
  bannerElement.hidden = true;
  bodyElement.append(watermarkElement, viewportElement, bannerElement);
  return { bodyElement, watermarkElement, viewportElement, bannerElement };
}

function applyIconMarkup(iconElement: HTMLElement, markup: string): void {
  iconElement.innerHTML = markup;
  iconElement.hidden = markup.length === 0;
}

function applyWatermarkMarkup(watermarkElement: HTMLElement, markup: string): void {
  watermarkElement.innerHTML = markup;
  watermarkElement.hidden = markup.length === 0;
}

function showExitBanner(bannerElement: HTMLButtonElement, text: string): void {
  bannerElement.textContent = text;
  bannerElement.hidden = false;
}
