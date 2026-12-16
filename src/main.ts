import "./styles/fonts.css";
import "./styles/theme.css";
import "./styles/chrome.css";
import "./styles/app.css";
import "./styles/overlays.css";

import { showCloseConfirmationDialog } from "./components/confirm-close";
import { createLayoutPicker } from "./components/layout-picker";
import { createStatusbar } from "./components/statusbar";
import { createTopbar, NAV_TABS } from "./components/topbar";
import {
  closeApplicationWindow,
  mountWindowChrome,
  onWindowCloseRequested,
} from "./components/window-chrome";
import { ptyHasForegroundJobs } from "./ipc";
import { matchGlobalShortcut, type ShortcutAction } from "./shortcuts";
import { createInitialAppState } from "./state";
import { createHomeView, type HomeViewHandle } from "./views/home";

const IME_KEY_CODE = 229;

function bootstrap(): void {
  const root = document.getElementById("app");
  if (root === null) {
    return;
  }

  const state = createInitialAppState();
  const frame = document.createElement("div");
  frame.className = "window-frame";

  const layoutPicker = createLayoutPicker((preset) => {
    homeView.setLayoutPreset(preset);
  });

  const topbar = createTopbar({
    profileName: state.profileName,
    appTitle: state.appTitle,
    activeViewId: state.activeViewId,
    onSelectView: (viewId) => {
      state.activeViewId = viewId;
      topbar.setActiveView(viewId);
    },
    onToggleLayoutPicker: () => layoutPicker.toggle(state.layoutPreset),
    onOpenMenu: () => {
      state.activeViewId = "menu";
      topbar.setActiveView("menu");
    },
    onClose: () => {
      void closeApplicationWindow();
    },
  });

  const homeView: HomeViewHandle = createHomeView(state, {
    isGlobalShortcut: (event) => matchGlobalShortcut(event, state.shortcuts) !== null,
    onStateChanged: () => {
      // WHY: M4 hooks debounced session persistence here.
    },
    onPaneStatusChanged: () => {
      // WHY: M3 updates the live statusbar dot from pane state here.
    },
  });

  const workspaceHost = document.createElement("main");
  workspaceHost.className = "workspace-host";
  workspaceHost.appendChild(homeView.element);

  const statusbar = createStatusbar({
    status: "ready",
    statusLabel: "Ready",
    workspaceRoot: state.workspaceRoot,
    shellName: "bash",
    cpuPercent: "0%",
    ramUsed: "1.2G",
    clockText: "10:24",
  });

  frame.append(topbar.element, layoutPicker.element, workspaceHost, statusbar);
  mountWindowChrome(frame, topbar.element);
  root.appendChild(frame);

  wireGlobalShortcuts(state, topbar.setActiveView, homeView);
  wireCloseConfirmation(frame, homeView);
}

function wireGlobalShortcuts(
  state: ReturnType<typeof createInitialAppState>,
  onSelectView: (viewId: string) => void,
  homeView: HomeViewHandle,
): void {
  window.addEventListener(
    "keydown",
    (event) => {
      if (event.isComposing || event.keyCode === IME_KEY_CODE) {
        return;
      }
      const action = matchGlobalShortcut(event, state.shortcuts);
      if (action === null) {
        return;
      }
      event.preventDefault();
      event.stopPropagation();
      dispatchShortcut(action, state, onSelectView, homeView);
    },
    true,
  );
}

function dispatchShortcut(
  action: ShortcutAction,
  state: ReturnType<typeof createInitialAppState>,
  onSelectView: (viewId: string) => void,
  homeView: HomeViewHandle,
): void {
  if (action === "new_pane") {
    homeView.addPane();
    return;
  }
  if (action === "close_pane") {
    void homeView.closeFocusedPane();
    return;
  }
  if (action === "focus_prev_pane") {
    homeView.focusRelative("prev");
    return;
  }
  if (action === "focus_next_pane") {
    homeView.focusRelative("next");
    return;
  }
  if (action === "zoom_pane") {
    homeView.toggleZoom();
    return;
  }
  if (action.startsWith("view_")) {
    const digit = action.slice("view_".length);
    const tab = NAV_TABS.find((item) => item.digit === digit);
    if (tab !== undefined) {
      state.activeViewId = tab.id;
      onSelectView(tab.id);
    }
  }
}

function wireCloseConfirmation(frame: HTMLElement, homeView: HomeViewHandle): void {
  let isPromptOpen = false;
  onWindowCloseRequested(async () => {
    if (isPromptOpen) {
      return false;
    }
    try {
      const result = await ptyHasForegroundJobs();
      if (result.busyPaneIds.length > 0) {
        isPromptOpen = true;
        const confirmed = await showCloseConfirmationDialog(frame, result.busyPaneIds.length);
        isPromptOpen = false;
        if (!confirmed) {
          return false;
        }
      }
    } catch (error) {
      console.warn(`[ct-terminal] foreground check failed on close: ${String(error)}`);
    }
    await homeView.dispose();
    return true;
  });
}

bootstrap();
