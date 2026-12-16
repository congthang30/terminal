import { UI_ICONS } from "../assets/icons";
import { createTerminalPane, type PaneController } from "../components/pane";
import { ptyGetCwd } from "../ipc";
import { cycleFocusIndex } from "../layout";
import type { AppStateModel } from "../state";

interface TerminalTabRecord {
  readonly id: string;
  title: string;
  readonly controller: PaneController;
}

export interface TerminalPaneGroupOptions {
  readonly groupId: string;
  readonly appState: AppStateModel;
  readonly getFontSize: () => number;
  readonly getCwd: () => string;
  readonly allocateTabId: () => string;
  readonly isGlobalShortcut: (event: KeyboardEvent) => boolean;
  readonly onFocusRequest: (groupId: string) => void;
  readonly onFontSizeDelta: (delta: 1 | -1) => void;
  readonly onEmptyCloseRequest: (groupId: string) => Promise<void>;
  readonly onPaneStatusChanged: () => void;
}

export interface TerminalPaneGroupHandle {
  readonly groupId: string;
  readonly element: HTMLElement;
  addTab: () => void;
  closeActiveTab: () => Promise<void>;
  cycleTab: (direction: "prev" | "next") => void;
  setFocused: (isFocused: boolean) => void;
  setCanCloseLastTab: (canClose: boolean) => void;
  setFontSize: (fontSize: number) => void;
  refreshTheme: () => void;
  fit: () => void;
  focus: () => void;
  handlePtyExit: (paneId: string, exitCode: number | null) => boolean;
  dispose: () => Promise<void>;
}

export function createTerminalPaneGroup(
  options: TerminalPaneGroupOptions,
): TerminalPaneGroupHandle {
  const element = document.createElement("article");
  element.className = "pane-slot term-pane-group";
  element.dataset.paneId = options.groupId;
  element.dataset.focused = "false";

  const { tabbar, tablist, addButton, stage } = buildGroupShell();
  element.append(tabbar, stage);

  const tabs: TerminalTabRecord[] = [];
  let activeTabId: string | null = null;
  let canCloseLastTab = false;

  const renderTabs = (): void => {
    tabbar.dataset.canClose = String(tabs.length > 1 || canCloseLastTab);
    tablist.replaceChildren();
    let activePill: HTMLElement | null = null;
    for (const tab of tabs) {
      const isActive = tab.id === activeTabId;
      tab.controller.element.hidden = !isActive;
      tab.controller.setFocused(isActive);
      const pill = createTabPill(
        tab.title,
        isActive,
        () => {
          activateTab(tab.id);
          options.onFocusRequest(options.groupId);
        },
        () => void closeTabById(tab.id),
      );
      if (isActive) {
        activePill = pill;
      }
      tablist.appendChild(pill);
    }
    activePill?.scrollIntoView({ block: "nearest", inline: "nearest" });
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

  const addTab = (cwdOverride?: string): void => {
    const id = options.allocateTabId();
    const cwd = cwdOverride ?? options.getCwd();
    const initialTitle = cwd.length > 0 ? cwd : "bash";
    const controller = createTerminalPane({
      paneId: id,
      title: "",
      icon: "terminal",
      watermark: "none",
      cwd,
      fontSize: options.getFontSize(),
      isDomRendererForced: options.appState.isDomRendererForced,
      hideHeader: true,
      copyShortcut: options.appState.shortcuts.copy,
      pasteShortcut: options.appState.shortcuts.paste,
      newlineSequence: options.appState.shortcuts.newline_sequence,
      isGlobalShortcut: options.isGlobalShortcut,
      onFocusRequest: () => options.onFocusRequest(options.groupId),
      onTitleChange: (_paneId, nextTitle) => {
        const cleaned = nextTitle.trim();
        const record = tabs.find((item) => item.id === id);
        if (record !== undefined && cleaned.length > 0 && record.title !== cleaned) {
          record.title = cleaned;
          renderTabs();
        }
      },
      onFontSizeDelta: options.onFontSizeDelta,
      onSpawnSuccess: () => options.onPaneStatusChanged(),
      onStatusError: () => options.onPaneStatusChanged(),
    });
    stage.appendChild(controller.element);
    tabs.push({ id, title: initialTitle, controller });
    activateTab(id);
  };

  const closeTabById = async (tabId: string): Promise<void> => {
    const index = tabs.findIndex((item) => item.id === tabId);
    const target = tabs[index];
    if (index < 0 || target === undefined) {
      return;
    }
    if (tabs.length <= 1) {
      if (canCloseLastTab) {
        await options.onEmptyCloseRequest(options.groupId);
      } else {
        await target.controller.restart();
      }
      return;
    }
    tabs.splice(index, 1);
    target.controller.element.remove();
    await target.controller.dispose();
    if (activeTabId === tabId) {
      activeTabId = tabs[Math.min(index, tabs.length - 1)]?.id ?? null;
    }
    renderTabs();
    if (activeTabId !== null) {
      activateTab(activeTabId);
    }
    options.onPaneStatusChanged();
  };

  const openChildTab = async (): Promise<void> => {
    const inheritedCwd = activeTabId ? await fetchLiveCwd(activeTabId) : undefined;
    addTab(inheritedCwd);
    options.onFocusRequest(options.groupId);
  };

  element.addEventListener("mousedown", () => options.onFocusRequest(options.groupId));
  addButton.addEventListener("click", (event) => {
    event.stopPropagation();
    void openChildTab();
  });

  addTab();

  return {
    groupId: options.groupId,
    element,
    addTab,
    closeActiveTab: async () => {
      if (activeTabId !== null) {
        await closeTabById(activeTabId);
      }
    },
    cycleTab: (direction) => {
      const idx = tabs.findIndex((item) => item.id === activeTabId);
      const next = tabs[cycleFocusIndex(idx, tabs.length, direction)];
      if (next !== undefined) {
        activateTab(next.id);
      }
    },
    setFocused: (isFocused) => {
      element.dataset.focused = String(isFocused);
    },
    setCanCloseLastTab: (canClose) => {
      canCloseLastTab = canClose;
      tabbar.dataset.canClose = String(tabs.length > 1 || canCloseLastTab);
    },
    setFontSize: (nextSize) => {
      for (const tab of tabs) {
        tab.controller.setFontSize(nextSize);
      }
    },
    refreshTheme: () => {
      for (const tab of tabs) {
        tab.controller.refreshTheme();
      }
    },
    fit: () => {
      const active = tabs.find((item) => item.id === activeTabId);
      active?.controller.fit();
    },
    focus: () => {
      const active = tabs.find((item) => item.id === activeTabId);
      active?.controller.focus();
    },
    handlePtyExit: (paneId, exitCode) => {
      const target = tabs.find((item) => item.id === paneId);
      if (target === undefined) {
        return false;
      }
      target.controller.handleProcessExit(exitCode);
      return true;
    },
    dispose: async () => {
      const tasks = tabs.map((item) => item.controller.dispose());
      tabs.length = 0;
      activeTabId = null;
      stage.replaceChildren();
      tablist.replaceChildren();
      await Promise.all(tasks);
    },
  };
}

async function fetchLiveCwd(paneId: string): Promise<string | undefined> {
  try {
    const liveCwd = await ptyGetCwd(paneId);
    return liveCwd !== null && liveCwd.length > 0 ? liveCwd : undefined;
  } catch (error) {
    console.warn(`[ct-terminal] pty_get_cwd failed: ${String(error)}`);
    return undefined;
  }
}

function buildGroupShell(): {
  tabbar: HTMLElement;
  tablist: HTMLElement;
  addButton: HTMLButtonElement;
  stage: HTMLElement;
} {
  const tabbar = document.createElement("div");
  tabbar.className = "term-tabbar";
  tabbar.setAttribute("role", "tablist");
  tabbar.dataset.canClose = "false";
  const tablist = document.createElement("div");
  tablist.className = "term-tablist";
  const addButton = document.createElement("button");
  addButton.type = "button";
  addButton.className = "term-tab-add";
  addButton.title = "New tab in this terminal";
  addButton.setAttribute("aria-label", "New tab in this terminal");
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
