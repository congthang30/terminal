const IME_KEY_CODE = 229;
const DUPLICATE_INPUT_WINDOW_MS = 50;
const NBSP_CHAR = /\u00A0/g;

export interface ImeGuardState {
  isComposing: boolean;
  lastCommittedText: string;
  lastCommitTimestamp: number;
}

export interface ImeGuardCallbacks {
  readonly onCommitText: (text: string) => void;
  readonly onPreeditChange: (text: string) => void;
  readonly getTextarea: () => HTMLTextAreaElement | undefined;
  readonly now?: () => number;
}

export function normalizeTerminalInput(text: string): string {
  // WHY: WebKitGTK/XKB IME layers can emit U+00A0 (NBSP) on Shift+Space, breaking shell word splitting.
  return text.replace(NBSP_CHAR, " ");
}

export function createFifoWriter(
  writeFn: (bytes: Uint8Array) => Promise<void>,
  onError: (error: unknown) => void,
): (bytes: Uint8Array) => void {
  let tail: Promise<void> = Promise.resolve();
  return (bytes: Uint8Array) => {
    if (bytes.byteLength === 0) {
      return;
    }
    tail = tail.then(() => writeFn(bytes)).catch(onError);
  };
}

export function createImeEventHandlers(callbacks: ImeGuardCallbacks): {
  readonly state: ImeGuardState;
  handleCompositionStart: (event: CompositionEvent) => void;
  handleCompositionUpdate: (event: CompositionEvent) => void;
  handleCompositionEnd: (event: CompositionEvent) => void;
  handleInput: (event: InputEvent) => void;
  handleKeyEvent: (event: KeyboardEvent) => void;
} {
  const now = callbacks.now ?? (() => performance.now());
  const state: ImeGuardState = {
    isComposing: false,
    lastCommittedText: "",
    lastCommitTimestamp: 0,
  };

  const clearTextarea = (): void => {
    const textarea = callbacks.getTextarea();
    if (textarea !== undefined) {
      textarea.value = "";
    }
  };

  return {
    state,
    handleCompositionStart: (event) => {
      // WHY: Take ownership of IME lifecycle before xterm.js CompositionHelper's setTimeout(0) races with WebKitGTK + ibus-unikey.
      event.stopImmediatePropagation();
      state.isComposing = true;
      clearTextarea();
      callbacks.onPreeditChange(event.data ?? "");
    },
    handleCompositionUpdate: (event) => {
      event.stopImmediatePropagation();
      state.isComposing = true;
      callbacks.onPreeditChange(event.data ?? "");
    },
    handleCompositionEnd: (event) => {
      event.stopImmediatePropagation();
      const wasComposing = state.isComposing;
      state.isComposing = false;
      callbacks.onPreeditChange("");
      clearTextarea();
      if (!wasComposing) {
        return;
      }
      const committed = normalizeTerminalInput(event.data ?? "");
      if (committed.length === 0) {
        return;
      }
      state.lastCommittedText = committed;
      state.lastCommitTimestamp = now();
      callbacks.onCommitText(committed);
    },
    handleInput: (event) => {
      if (
        state.isComposing ||
        event.inputType === "insertCompositionText" ||
        event.inputType === "deleteCompositionText"
      ) {
        event.stopImmediatePropagation();
        return;
      }
      if (event.inputType === "insertText" && typeof event.data === "string") {
        const normalized = normalizeTerminalInput(event.data);
        const elapsed = now() - state.lastCommitTimestamp;
        if (
          state.lastCommittedText.length > 0 &&
          normalized === state.lastCommittedText &&
          elapsed < DUPLICATE_INPUT_WINDOW_MS
        ) {
          event.stopImmediatePropagation();
          state.lastCommittedText = "";
          clearTextarea();
        }
      }
    },
    handleKeyEvent: (event) => {
      if (state.isComposing || event.isComposing || event.keyCode === IME_KEY_CODE) {
        // WHY: Stop propagation to xterm without preventDefault() so GTK/ibus-unikey still receives keystrokes for Telex composition.
        event.stopImmediatePropagation();
      }
    },
  };
}

export function attachWebkitImeGuard(
  viewportElement: HTMLElement,
  callbacks: ImeGuardCallbacks,
): () => void {
  const handlers = createImeEventHandlers(callbacks);
  const onCompStart = (event: Event): void =>
    handlers.handleCompositionStart(event as CompositionEvent);
  const onCompUpdate = (event: Event): void =>
    handlers.handleCompositionUpdate(event as CompositionEvent);
  const onCompEnd = (event: Event): void =>
    handlers.handleCompositionEnd(event as CompositionEvent);
  const onInput = (event: Event): void => handlers.handleInput(event as InputEvent);
  const onKey = (event: Event): void => handlers.handleKeyEvent(event as KeyboardEvent);

  viewportElement.addEventListener("compositionstart", onCompStart, true);
  viewportElement.addEventListener("compositionupdate", onCompUpdate, true);
  viewportElement.addEventListener("compositionend", onCompEnd, true);
  viewportElement.addEventListener("input", onInput, true);
  viewportElement.addEventListener("keydown", onKey, true);
  viewportElement.addEventListener("keypress", onKey, true);

  return () => {
    viewportElement.removeEventListener("compositionstart", onCompStart, true);
    viewportElement.removeEventListener("compositionupdate", onCompUpdate, true);
    viewportElement.removeEventListener("compositionend", onCompEnd, true);
    viewportElement.removeEventListener("input", onInput, true);
    viewportElement.removeEventListener("keydown", onKey, true);
    viewportElement.removeEventListener("keypress", onKey, true);
  };
}

export function updateInlinePreedit(
  preeditElement: HTMLElement,
  viewportElement: HTMLElement,
  terminal: {
    readonly cols: number;
    readonly rows: number;
    readonly options: { readonly fontSize?: number };
    readonly buffer: { readonly active: { readonly cursorX: number; readonly cursorY: number } };
  },
  text: string,
): void {
  preeditElement.textContent = text;
  preeditElement.hidden = text.length === 0;
  if (text.length === 0) {
    return;
  }
  const screen = viewportElement.querySelector<HTMLElement>(".xterm-screen");
  if (screen === null || terminal.cols <= 0 || terminal.rows <= 0) {
    return;
  }
  const screenRect = screen.getBoundingClientRect();
  const vpRect = viewportElement.getBoundingClientRect();
  const cellWidth = screenRect.width / terminal.cols;
  const cellHeight = screenRect.height / terminal.rows;
  const cursorX = Math.min(terminal.buffer.active.cursorX, terminal.cols - 1);
  const cursorY = Math.min(terminal.buffer.active.cursorY, terminal.rows - 1);

  preeditElement.style.left = `${screenRect.left - vpRect.left + cursorX * cellWidth}px`;
  preeditElement.style.top = `${screenRect.top - vpRect.top + cursorY * cellHeight}px`;
  preeditElement.style.height = `${cellHeight}px`;
  preeditElement.style.lineHeight = `${cellHeight}px`;
  preeditElement.style.fontSize = `${terminal.options.fontSize ?? 13}px`;
}
