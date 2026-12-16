import { createTerminalPane, type PaneController } from "../components/pane";
import { onPtyExit } from "../ipc";
import type { AppStateModel } from "../state";

const STANDALONE_TERMINAL_PANE_ID = "terminal-tab-main";

export interface TerminalViewHandle {
  readonly element: HTMLElement;
  show: () => void;
  hide: () => void;
  setFontSize: (fontSize: number) => void;
  setWorkspaceRoot: (nextRoot: string) => void;
  dispose: () => Promise<void>;
}

export function createTerminalView(
  state: AppStateModel,
  isGlobalShortcut: (event: KeyboardEvent) => boolean,
): TerminalViewHandle {
  const container = document.createElement("section");
  container.className = "home-view";
  container.hidden = true;

  let pane: PaneController | null = null;
  let unlistenExit: (() => void) | null = null;
  let currentRoot = state.workspaceRoot;

  const ensureMounted = (): PaneController => {
    if (pane !== null) {
      return pane;
    }
    const created = createTerminalPane({
      paneId: STANDALONE_TERMINAL_PANE_ID,
      title: "Terminal",
      icon: "terminal",
      watermark: "none",
      cwd: currentRoot,
      fontSize: state.fontSize,
      isDomRendererForced: state.isDomRendererForced,
      copyShortcut: state.shortcuts.copy,
      pasteShortcut: state.shortcuts.paste,
      newlineSequence: state.shortcuts.newline_sequence,
      isGlobalShortcut,
      onFocusRequest: () => {
        created.setFocused(true);
        created.focus();
      },
    });
    created.element.style.flex = "1 1 0%";
    created.setFocused(true);
    container.appendChild(created.element);
    pane = created;

    void onPtyExit((event) => {
      if (event.paneId === STANDALONE_TERMINAL_PANE_ID) {
        pane?.handleProcessExit(event.exitCode);
      }
    }).then((unlisten) => {
      unlistenExit = unlisten;
    });

    return created;
  };

  return {
    element: container,
    show: () => {
      container.hidden = false;
      const mounted = ensureMounted();
      requestAnimationFrame(() => {
        mounted.fit();
        mounted.focus();
      });
    },
    hide: () => {
      container.hidden = true;
    },
    setFontSize: (fontSize: number) => {
      pane?.setFontSize(fontSize);
    },
    setWorkspaceRoot: (nextRoot: string) => {
      currentRoot = nextRoot;
    },
    dispose: async () => {
      unlistenExit?.();
      if (pane !== null) {
        await pane.dispose();
        pane = null;
      }
    },
  };
}
