import { createTerminalPane, type PaneController } from "../components/pane";
import { onPtyExit } from "../ipc";

export interface HomeViewHandle {
  readonly element: HTMLElement;
  dispose: () => Promise<void>;
}

export function createHomeView(workspaceRoot: string): HomeViewHandle {
  const container = document.createElement("section");
  container.className = "home-view";

  const pane: PaneController = createTerminalPane({
    paneId: "pane-1",
    title: "Terminal",
    icon: "terminal",
    watermark: "swirl",
    cwd: workspaceRoot,
    onFocusRequest: () => {
      pane.setFocused(true);
      pane.focus();
    },
  });
  pane.element.style.flex = "1 1 0%";
  pane.setFocused(true);
  container.appendChild(pane.element);

  let unlistenExit: (() => void) | null = null;
  void onPtyExit((event) => {
    if (event.paneId === pane.paneId) {
      pane.handleProcessExit(event.exitCode);
    }
  }).then((unlisten) => {
    unlistenExit = unlisten;
  });

  requestAnimationFrame(() => {
    pane.fit();
    pane.focus();
  });

  return {
    element: container,
    dispose: async () => {
      unlistenExit?.();
      await pane.dispose();
    },
  };
}
