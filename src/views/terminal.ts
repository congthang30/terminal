import { UI_ICONS } from "../assets/icons";
import { createTerminalPane, type PaneController } from "../components/pane";
import { onPtyExit } from "../ipc";
import { cycleFocusIndex } from "../layout";
import type { AppStateModel } from "../state";

const MIN_FONT_SIZE = 8;
const MAX_FONT_SIZE = 32;

interface TerminalTabRecord {
  readonly id: string;
  title: string;
  cwd: string;
  readonly controller: PaneController;
}

export interface TerminalViewHandle {
  readonly element: HTMLElement;
  show: () => void;
  hide: () => void;
  addPane: () => void;
  closeFocusedPane: () => Promise<void>;
  focusRelative: (direction: "prev" | "next") => void;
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

  const root = document.createElement("section");
  root.className = "term-tabs-view";
  const { tabbar, tablist, addButton, stage } = buildTerminalTabShell();
  root.append(tabbar, stage);
  wrapper.appendChild(root);

  const tabs: TerminalTabRecord[] = [];
  let activeTabId: string | null = null;
  let nextTabNumber = 1;
  let fontSize = appState.fontSize;
  let unlistenExit: (() => void) | null = null;

  const ensureExitListener = (): void => {
    if (unlistenExit !== null) {
      return;
    }
    void onPtyExit((event) => {
      const target = tabs.find((item) => item.id === event.paneId);
      if (target !== undefined) {
        target.controller.handleProcessExit(event.exitCode);
        onPaneStatusChanged();
      }
    }).then((unlisten) => {
      unlistenExit = unlisten;
    });
  };

  const applyFontDelta = (delta: 1 | -1): void => {
    const nextSize = Math.max(MIN_FONT_SIZE, Math.min(MAX_FONT_SIZE, fontSize + delta));
    if (nextSize === fontSize) {
      return;
    }
    fontSize = nextSize;
    appState.fontSize = nextSize;
    for (const tab of tabs) {
      tab.controller.setFontSize(nextSize);
    }
  };

  const renderTabs = (): void => {
    tabbar.dataset.singleTab = String(tabs.length <= 1);
    tablist.replaceChildren();
    for (const tab of tabs) {
      const isActive = tab.id === activeTabId;
      tab.controller.element.hidden = !isActive;
      tab.controller.setFocused(isActive);
      const pill = createTabPill(
        tab.title,
        isActive,
        () => activateTab(tab.id),
        () => void closeTabById(tab.id),
      );
      tablist.appendChild(pill);
    }
  };

  const activateTab = (tabId: string): void => {
    const target = tabs.find((item) => item.id === tabId);
    if (target === undefined) {
      return;
    }
    activeTabId = tabId;
    renderTabs();
    requestAnimationFrame(() => {
      target.controller.fit();
      target.controller.focus();
    });
  };

  const openNewTab = (): void => {
    ensureExitListener();
    const id = `term-${nextTabNumber}`;
    nextTabNumber += 1;
    const cwd = appState.workspaceRoot;
    const initialTitle = cwd.length > 0 ? cwd : "bash";
    const controller = createTerminalPane({
      paneId: id,
      title: "",
      icon: "terminal",
      watermark: "none",
      cwd,
      fontSize,
      isDomRendererForced: appState.isDomRendererForced,
      hideHeader: true,
      copyShortcut: appState.shortcuts.copy,
      pasteShortcut: appState.shortcuts.paste,
      newlineSequence: appState.shortcuts.newline_sequence,
      isGlobalShortcut,
      onFocusRequest: () => activateTab(id),
      onTitleChange: (_paneId, nextTitle) => {
        const cleaned = nextTitle.trim();
        const record = tabs.find((item) => item.id === id);
        if (record !== undefined && cleaned.length > 0 && record.title !== cleaned) {
          record.title = cleaned;
          renderTabs();
        }
      },
      onFontSizeDelta: applyFontDelta,
      onSpawnSuccess: () => onPaneStatusChanged(),
      onStatusError: () => onPaneStatusChanged(),
    });
    stage.appendChild(controller.element);
    tabs.push({ id, title: initialTitle, cwd, controller });
    activateTab(id);
  };

  const closeTabById = async (tabId: string): Promise<void> => {
    const index = tabs.findIndex((item) => item.id === tabId);
    const target = tabs[index];
    if (index < 0 || target === undefined) {
      return;
    }
    if (tabs.length <= 1) {
      await target.controller.restart();
      return;
    }
    tabs.splice(index, 1);
    target.controller.element.remove();
    await target.controller.dispose();
    if (activeTabId === tabId) {
      const fallback = tabs[Math.min(index, tabs.length - 1)];
      activeTabId = fallback?.id ?? null;
    }
    renderTabs();
    if (activeTabId !== null) {
      activateTab(activeTabId);
    }
    onPaneStatusChanged();
  };

  addButton.addEventListener("click", () => openNewTab());

  return {
    element: wrapper,
    show: () => {
      wrapper.hidden = false;
      if (tabs.length === 0) {
        openNewTab();
        return;
      }
      if (activeTabId !== null) {
        activateTab(activeTabId);
      }
    },
    hide: () => {
      wrapper.hidden = true;
    },
    addPane: () => openNewTab(),
    closeFocusedPane: async () => {
      if (activeTabId !== null) {
        await closeTabById(activeTabId);
      }
    },
    focusRelative: (direction) => {
      const currentIdx = tabs.findIndex((item) => item.id === activeTabId);
      const nextIdx = cycleFocusIndex(currentIdx, tabs.length, direction);
      const target = tabs[nextIdx];
      if (target !== undefined) {
        activateTab(target.id);
      }
    },
    setFontSize: (nextSize: number) => {
      fontSize = nextSize;
      for (const tab of tabs) {
        tab.controller.setFontSize(nextSize);
      }
    },
    setWorkspaceRoot: (nextRoot: string) => {
      for (const tab of tabs) {
        tab.cwd = nextRoot;
      }
    },
    dispose: async () => {
      unlistenExit?.();
      unlistenExit = null;
      const tasks = tabs.map((item) => item.controller.dispose());
      tabs.length = 0;
      activeTabId = null;
      stage.replaceChildren();
      tablist.replaceChildren();
      await Promise.all(tasks);
    },
  };
}

function buildTerminalTabShell(): {
  tabbar: HTMLElement;
  tablist: HTMLElement;
  addButton: HTMLButtonElement;
  stage: HTMLElement;
} {
  const tabbar = document.createElement("div");
  tabbar.className = "term-tabbar";
  tabbar.setAttribute("role", "tablist");
  tabbar.dataset.singleTab = "true";

  const tablist = document.createElement("div");
  tablist.className = "term-tablist";

  const addButton = document.createElement("button");
  addButton.type = "button";
  addButton.className = "term-tab-add";
  addButton.title = "New terminal tab (Ctrl+Shift+T)";
  addButton.setAttribute("aria-label", "New terminal tab");
  addButton.innerHTML = UI_ICONS.plus;

  tabbar.append(tablist, addButton);

  const stage = document.createElement("div");
  stage.className = "term-stage";
  return { tabbar, tablist, addButton, stage };
}

function createTabPill(
  title: string,
  isActive: boolean,
  onSelect: () => void,
  onClose: () => void,
): HTMLElement {
  const pill = document.createElement("div");
  pill.className = "term-tab";
  pill.setAttribute("role", "tab");
  pill.setAttribute("aria-selected", String(isActive));
  pill.dataset.active = String(isActive);
  pill.title = title;

  const titleEl = document.createElement("span");
  titleEl.className = "term-tab-title";
  titleEl.textContent = title;

  const closeBtn = document.createElement("button");
  closeBtn.type = "button";
  closeBtn.className = "term-tab-close";
  closeBtn.title = "Close tab (Ctrl+Shift+W)";
  closeBtn.setAttribute("aria-label", "Close tab");
  closeBtn.innerHTML = UI_ICONS.close;
  closeBtn.addEventListener("click", (event) => {
    event.stopPropagation();
    onClose();
  });

  pill.addEventListener("click", () => onSelect());
  pill.addEventListener("auxclick", (event) => {
    if (event.button === 1) {
      event.preventDefault();
      onClose();
    }
  });

  pill.append(titleEl, closeBtn);
  return pill;
}
