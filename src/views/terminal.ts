import type { LayoutPreset } from "../layout";
import { type AppStateModel, createInitialAppState } from "../state";
import { createHomeView, type HomeViewHandle } from "./home";

export interface TerminalViewHandle {
  readonly element: HTMLElement;
  show: () => void;
  hide: () => void;
  addPane: () => void;
  closeFocusedPane: () => Promise<void>;
  focusRelative: (direction: "prev" | "next") => void;
  toggleZoom: () => void;
  setLayoutPreset: (preset: LayoutPreset) => void;
  getLayoutPreset: () => LayoutPreset;
  setFontSize: (fontSize: number) => void;
  setWorkspaceRoot: (nextRoot: string) => void;
  dispose: () => Promise<void>;
}

export function createTerminalView(
  appState: AppStateModel,
  isGlobalShortcut: (event: KeyboardEvent) => boolean,
  onPaneStatusChanged: () => void,
): TerminalViewHandle {
  const wrapper = document.createElement("div");
  wrapper.className = "workspace-host";
  wrapper.hidden = true;

  const termState = createInitialAppState();
  termState.workspaceRoot = appState.workspaceRoot;
  termState.fontSize = appState.fontSize;
  termState.isDomRendererForced = appState.isDomRendererForced;
  termState.shortcuts = appState.shortcuts;
  termState.focusedPaneId = "term-1";
  termState.panes = [
    {
      id: "term-1",
      title: "Terminal 1",
      icon: "terminal",
      watermark: "none",
      cwd: appState.workspaceRoot,
      hasError: false,
    },
  ];
  termState.paneRatios = [100];

  let homeHandle: HomeViewHandle | null = null;

  const ensureMounted = (): HomeViewHandle => {
    if (homeHandle !== null) {
      return homeHandle;
    }
    termState.fontSize = appState.fontSize;
    termState.shortcuts = appState.shortcuts;
    const created = createHomeView(termState, {
      paneIdPrefix: "term",
      isGlobalShortcut,
      onStateChanged: () => {
        appState.fontSize = termState.fontSize;
      },
      onPaneStatusChanged,
    });
    wrapper.appendChild(created.element);
    homeHandle = created;
    return created;
  };

  return {
    element: wrapper,
    show: () => {
      wrapper.hidden = false;
      const mounted = ensureMounted();
      mounted.fitAll();
      mounted.focusActivePane();
    },
    hide: () => {
      wrapper.hidden = true;
    },
    addPane: () => {
      ensureMounted().addPane({
        title: `Terminal ${termState.panes.length + 1}`,
        icon: "terminal",
      });
    },
    closeFocusedPane: async () => {
      if (homeHandle !== null) {
        await homeHandle.closeFocusedPane();
      }
    },
    focusRelative: (direction) => {
      homeHandle?.focusRelative(direction);
    },
    toggleZoom: () => {
      homeHandle?.toggleZoom();
    },
    setLayoutPreset: (preset) => {
      ensureMounted().setLayoutPreset(preset);
    },
    getLayoutPreset: () => termState.layoutPreset,
    setFontSize: (fontSize: number) => {
      if (homeHandle !== null && termState.fontSize !== fontSize) {
        homeHandle.adjustFontSize(fontSize - termState.fontSize);
      } else {
        termState.fontSize = fontSize;
      }
    },
    setWorkspaceRoot: (nextRoot: string) => {
      termState.workspaceRoot = nextRoot;
      for (const pane of termState.panes) {
        pane.cwd = nextRoot;
      }
    },
    dispose: async () => {
      if (homeHandle !== null) {
        await homeHandle.dispose();
        homeHandle = null;
      }
    },
  };
}
