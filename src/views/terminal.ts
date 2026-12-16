import { onPtyExit } from "../ipc";
import {
  appendPaneRatio,
  computeLayoutPlan,
  cycleFocusIndex,
  type LayoutPreset,
  removePaneRatio,
} from "../layout";
import type { AppStateModel } from "../state";
import { type LayoutStateTarget, mountLayoutTree, updateActiveSplitters } from "./home-layout-dom";
import { createTerminalPaneGroup, type TerminalPaneGroupHandle } from "./terminal-pane-group";

const MIN_FONT_SIZE = 8;
const MAX_FONT_SIZE = 32;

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
  refreshTheme: () => void;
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

  const container = document.createElement("section");
  container.className = "home-view term-workspace";
  wrapper.appendChild(container);

  const groups = new Map<string, TerminalPaneGroupHandle>();
  const paneList: { id: string }[] = [];
  const layoutState: LayoutStateTarget = {
    panes: paneList,
    paneRatios: [],
    mainSplitRatio: 55,
    focusedPaneId: "",
  };
  let layoutPreset: LayoutPreset = "columns";
  let isZoomed = false;
  let workspaceRoot = appState.workspaceRoot;
  let fontSize = appState.fontSize;
  let nextGroupNumber = 1;
  let nextTabNumber = 1;
  let unlistenExit: (() => void) | null = null;

  const ensureExitListener = (): void => {
    if (unlistenExit !== null) {
      return;
    }
    void onPtyExit((event) => {
      for (const group of groups.values()) {
        if (group.handlePtyExit(event.paneId, event.exitCode)) {
          onPaneStatusChanged();
          break;
        }
      }
    }).then((unlisten) => {
      unlistenExit = unlisten;
    });
  };

  const fitAll = (): void => {
    requestAnimationFrame(() => {
      for (const group of groups.values()) {
        group.fit();
      }
    });
  };

  const setFocusedGroup = (groupId: string): void => {
    layoutState.focusedPaneId = groupId;
    for (const [id, group] of groups) {
      group.setFocused(id === groupId);
    }
    groups.get(groupId)?.focus();
    updateActiveSplitters(container, layoutState);
  };

  const renderLayout = (): void => {
    const canCloseLastTab = paneList.length > 1;
    for (const group of groups.values()) {
      group.setCanCloseLastTab(canCloseLastTab);
    }
    const focusedIdx = Math.max(
      0,
      paneList.findIndex((item) => item.id === layoutState.focusedPaneId),
    );
    const plan = computeLayoutPlan(
      layoutPreset,
      paneList.length,
      focusedIdx,
      layoutState.paneRatios,
      layoutState.mainSplitRatio,
      isZoomed,
    );
    container.replaceChildren();
    container.dataset.layout = plan.preset;
    container.dataset.singlePane = String(paneList.length <= 1);
    mountLayoutTree(container, layoutState, plan, groups, fitAll);
    for (const [id, group] of groups) {
      group.setFocused(id === layoutState.focusedPaneId);
    }
    fitAll();
  };

  const applyFontDelta = (delta: 1 | -1): void => {
    const nextSize = Math.max(MIN_FONT_SIZE, Math.min(MAX_FONT_SIZE, fontSize + delta));
    if (nextSize === fontSize) {
      return;
    }
    fontSize = nextSize;
    appState.fontSize = nextSize;
    for (const group of groups.values()) {
      group.setFontSize(nextSize);
    }
  };

  const removeGroupById = async (groupId: string): Promise<void> => {
    const index = paneList.findIndex((item) => item.id === groupId);
    if (index < 0 || paneList.length <= 1) {
      return;
    }
    paneList.splice(index, 1);
    layoutState.paneRatios = removePaneRatio(layoutState.paneRatios, index);
    const group = groups.get(groupId);
    groups.delete(groupId);
    await group?.dispose();
    if (layoutState.focusedPaneId === groupId) {
      layoutState.focusedPaneId = paneList[Math.min(index, paneList.length - 1)]?.id ?? "";
    }
    isZoomed = false;
    renderLayout();
    groups.get(layoutState.focusedPaneId)?.focus();
    onPaneStatusChanged();
  };

  const addPane = (): void => {
    ensureExitListener();
    const groupId = `term-group-${nextGroupNumber}`;
    nextGroupNumber += 1;
    const group = createTerminalPaneGroup({
      groupId,
      appState,
      getFontSize: () => fontSize,
      getCwd: () => workspaceRoot,
      allocateTabId: () => {
        const tabId = `term-${nextTabNumber}`;
        nextTabNumber += 1;
        return tabId;
      },
      isGlobalShortcut,
      onFocusRequest: setFocusedGroup,
      onFontSizeDelta: applyFontDelta,
      onEmptyCloseRequest: removeGroupById,
      onPaneStatusChanged,
    });
    groups.set(groupId, group);
    paneList.push({ id: groupId });
    layoutState.paneRatios = appendPaneRatio(layoutState.paneRatios);
    isZoomed = false;
    layoutState.focusedPaneId = groupId;
    renderLayout();
    group.focus();
  };

  return {
    element: wrapper,
    show: () => {
      wrapper.hidden = false;
      if (paneList.length === 0) {
        addPane();
        return;
      }
      fitAll();
      groups.get(layoutState.focusedPaneId)?.focus();
    },
    hide: () => {
      wrapper.hidden = true;
    },
    addPane,
    closeFocusedPane: async () => {
      const focused = groups.get(layoutState.focusedPaneId);
      if (focused !== undefined) {
        await focused.closeActiveTab();
      }
    },
    focusRelative: (direction) => {
      if (paneList.length <= 1) {
        groups.get(layoutState.focusedPaneId)?.cycleTab(direction);
        return;
      }
      const currentIdx = paneList.findIndex((item) => item.id === layoutState.focusedPaneId);
      const next = paneList[cycleFocusIndex(currentIdx, paneList.length, direction)];
      if (next === undefined) {
        return;
      }
      layoutState.focusedPaneId = next.id;
      if (isZoomed || layoutPreset === "single") {
        renderLayout();
      }
      setFocusedGroup(next.id);
    },
    toggleZoom: () => {
      isZoomed = !isZoomed;
      renderLayout();
      groups.get(layoutState.focusedPaneId)?.focus();
    },
    setLayoutPreset: (preset) => {
      layoutPreset = preset;
      isZoomed = false;
      renderLayout();
      groups.get(layoutState.focusedPaneId)?.focus();
    },
    getLayoutPreset: () => layoutPreset,
    setFontSize: (nextSize: number) => {
      fontSize = nextSize;
      for (const group of groups.values()) {
        group.setFontSize(nextSize);
      }
    },
    refreshTheme: () => {
      for (const group of groups.values()) {
        group.refreshTheme();
      }
    },
    setWorkspaceRoot: (nextRoot: string) => {
      workspaceRoot = nextRoot;
    },
    dispose: async () => {
      unlistenExit?.();
      unlistenExit = null;
      const tasks = [...groups.values()].map((group) => group.dispose());
      groups.clear();
      paneList.length = 0;
      layoutState.paneRatios = [];
      layoutState.focusedPaneId = "";
      container.replaceChildren();
      await Promise.all(tasks);
    },
  };
}
