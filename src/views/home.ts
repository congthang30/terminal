import { createTerminalPane, type PaneController } from "../components/pane";
import { attachPaneHeaderControls } from "../components/pane-header-controls";
import { onPtyExit } from "../ipc";
import {
  appendPaneRatio,
  computeLayoutPlan,
  cycleFocusIndex,
  type LayoutPreset,
  removePaneRatio,
} from "../layout";
import {
  type AppStateModel,
  createNewPaneMetadata,
  type NewPaneOptions,
  type PaneMetadata,
} from "../state";
import { mountLayoutTree, updateActiveSplitters } from "./home-layout-dom";

const MIN_FONT_SIZE = 8;
const MAX_FONT_SIZE = 32;
const DEFAULT_FONT_SIZE = 13;

export interface HomeViewCallbacks {
  readonly paneIdPrefix?: string;
  readonly isGlobalShortcut: (event: KeyboardEvent) => boolean;
  readonly onStateChanged: () => void;
  readonly onPaneStatusChanged: () => void;
}

export interface HomeViewHandle {
  readonly element: HTMLElement;
  addPane: (options?: NewPaneOptions) => void;
  closeFocusedPane: () => Promise<void>;
  focusRelative: (direction: "prev" | "next") => void;
  toggleZoom: () => void;
  adjustFontSize: (delta: number) => void;
  resetFontSize: () => void;
  refreshTheme: () => void;
  setLayoutPreset: (preset: LayoutPreset) => void;
  reloadFromState: () => Promise<void>;
  fitAll: () => void;
  focusActivePane: () => void;
  dispose: () => Promise<void>;
}

export function createHomeView(state: AppStateModel, callbacks: HomeViewCallbacks): HomeViewHandle {
  const container = document.createElement("section");
  container.className = "home-view";
  const controllers = new Map<string, PaneController>();

  const setFocusedPane = (paneId: string): void => {
    state.focusedPaneId = paneId;
    for (const [id, ctrl] of controllers) {
      ctrl.setFocused(id === paneId);
    }
    controllers.get(paneId)?.focus();
    updateActiveSplitters(container, state);
    callbacks.onStateChanged();
  };

  const fitAll = (): void => {
    requestAnimationFrame(() => {
      for (const ctrl of controllers.values()) {
        ctrl.fit();
      }
    });
  };

  const applyFontSize = (nextSize: number): void => {
    const clamped = Math.max(MIN_FONT_SIZE, Math.min(MAX_FONT_SIZE, Math.round(nextSize)));
    if (clamped === state.fontSize) {
      return;
    }
    state.fontSize = clamped;
    for (const ctrl of controllers.values()) {
      ctrl.setFontSize(clamped);
    }
    callbacks.onStateChanged();
  };

  const ensurePaneMounted = (meta: PaneMetadata): PaneController => {
    const existing = controllers.get(meta.id);
    if (existing !== undefined) {
      return existing;
    }
    const ctrl = createTerminalPane({
      paneId: meta.id,
      title: meta.title,
      icon: meta.icon,
      watermark: meta.watermark,
      cwd: meta.cwd,
      startupCmd: meta.startupCmd,
      fontSize: state.fontSize,
      isDomRendererForced: state.isDomRendererForced,
      copyShortcut: state.shortcuts.copy,
      pasteShortcut: state.shortcuts.paste,
      newlineSequence: state.shortcuts.newline_sequence,
      isGlobalShortcut: callbacks.isGlobalShortcut,
      onFocusRequest: setFocusedPane,
      onFontSizeDelta: (delta) => applyFontSize(state.fontSize + delta),
      onSpawnSuccess: (paneId) => {
        const record = state.panes.find((item) => item.id === paneId);
        if (record?.hasError) {
          record.hasError = false;
          callbacks.onPaneStatusChanged();
        }
      },
      onStatusError: (paneId) => {
        const record = state.panes.find((item) => item.id === paneId);
        if (record !== undefined) {
          record.hasError = true;
          callbacks.onPaneStatusChanged();
        }
      },
    });
    attachPaneHeaderControls(ctrl, {
      getTitle: () => meta.title,
      getIcon: () => meta.icon,
      getWatermark: () => meta.watermark,
      onRename: (nextTitle) => {
        meta.title = nextTitle;
        callbacks.onStateChanged();
      },
      onIconChange: (nextIcon) => {
        meta.icon = nextIcon;
        ctrl.setIcon(nextIcon);
        callbacks.onStateChanged();
      },
      onWatermarkChange: (nextWatermark) => {
        meta.watermark = nextWatermark;
        ctrl.setWatermark(nextWatermark);
        callbacks.onStateChanged();
      },
      onClosePane: () => {
        void closePaneById(meta.id);
      },
    });
    controllers.set(meta.id, ctrl);
    return ctrl;
  };

  const renderLayout = (): void => {
    for (const meta of state.panes) {
      ensurePaneMounted(meta);
    }
    const focusedIdx = Math.max(
      0,
      state.panes.findIndex((item) => item.id === state.focusedPaneId),
    );
    const plan = computeLayoutPlan(
      state.layoutPreset,
      state.panes.length,
      focusedIdx,
      state.paneRatios,
      state.mainSplitRatio,
      state.isZoomed,
    );
    container.replaceChildren();
    container.dataset.layout = plan.preset;
    container.dataset.singlePane = String(state.panes.length <= 1);
    mountLayoutTree(container, state, plan, controllers, () => {
      callbacks.onStateChanged();
      fitAll();
    });
    for (const [id, ctrl] of controllers) {
      ctrl.setFocused(id === state.focusedPaneId);
    }
    fitAll();
  };

  let unlistenExit: (() => void) | null = null;
  void onPtyExit((event) => {
    controllers.get(event.paneId)?.handleProcessExit(event.exitCode);
    const meta = state.panes.find((item) => item.id === event.paneId);
    if (meta !== undefined) {
      meta.hasError = event.exitCode !== null && event.exitCode !== 0;
      callbacks.onPaneStatusChanged();
    }
  }).then((unlisten) => {
    unlistenExit = unlisten;
  });

  const closePaneById = async (targetPaneId: string): Promise<void> => {
    if (state.panes.length <= 1) {
      await controllers.get(targetPaneId)?.restart();
      return;
    }
    const index = state.panes.findIndex((item) => item.id === targetPaneId);
    const removed = state.panes[index];
    if (index < 0 || removed === undefined) {
      return;
    }
    state.panes.splice(index, 1);
    state.paneRatios = removePaneRatio(state.paneRatios, index);
    const ctrl = controllers.get(removed.id);
    controllers.delete(removed.id);
    await ctrl?.dispose();
    if (state.focusedPaneId === removed.id) {
      const nextFocused = state.panes[Math.min(index, state.panes.length - 1)];
      if (nextFocused !== undefined) {
        state.focusedPaneId = nextFocused.id;
      }
    }
    state.isZoomed = false;
    renderLayout();
    controllers.get(state.focusedPaneId)?.focus();
    callbacks.onStateChanged();
    callbacks.onPaneStatusChanged();
  };

  renderLayout();
  requestAnimationFrame(() => controllers.get(state.focusedPaneId)?.focus());

  return {
    element: container,
    addPane: (options) => {
      const nextMeta = createNewPaneMetadata(
        state.workspaceRoot,
        options,
        callbacks.paneIdPrefix ?? "pane",
      );
      state.panes.push(nextMeta);
      state.paneRatios = appendPaneRatio(state.paneRatios);
      state.isZoomed = false;
      state.focusedPaneId = nextMeta.id;
      renderLayout();
      controllers.get(nextMeta.id)?.focus();
      callbacks.onStateChanged();
    },
    closeFocusedPane: () => closePaneById(state.focusedPaneId),
    focusRelative: (direction) => {
      const currentIdx = state.panes.findIndex((item) => item.id === state.focusedPaneId);
      const nextIdx = cycleFocusIndex(currentIdx, state.panes.length, direction);
      const target = state.panes[nextIdx];
      if (target === undefined) {
        return;
      }
      state.focusedPaneId = target.id;
      if (state.isZoomed || state.layoutPreset === "single") {
        renderLayout();
      }
      setFocusedPane(target.id);
    },
    toggleZoom: () => {
      state.isZoomed = !state.isZoomed;
      renderLayout();
      controllers.get(state.focusedPaneId)?.focus();
      callbacks.onStateChanged();
    },
    adjustFontSize: (delta) => applyFontSize(state.fontSize + delta),
    resetFontSize: () => applyFontSize(DEFAULT_FONT_SIZE),
    refreshTheme: () => {
      for (const ctrl of controllers.values()) {
        ctrl.refreshTheme();
      }
    },
    setLayoutPreset: (preset) => {
      state.layoutPreset = preset;
      state.isZoomed = false;
      renderLayout();
      controllers.get(state.focusedPaneId)?.focus();
      callbacks.onStateChanged();
    },
    reloadFromState: async () => {
      const tasks = [...controllers.values()].map((ctrl) => ctrl.dispose());
      controllers.clear();
      await Promise.all(tasks);
      renderLayout();
      controllers.get(state.focusedPaneId)?.focus();
    },
    fitAll,
    focusActivePane: () => controllers.get(state.focusedPaneId)?.focus(),
    dispose: async () => {
      unlistenExit?.();
      const tasks = [...controllers.values()].map((ctrl) => ctrl.dispose());
      controllers.clear();
      await Promise.all(tasks);
    },
  };
}
