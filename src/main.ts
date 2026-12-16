import "./styles/fonts.css";
import "./styles/theme.css";
import "./styles/chrome.css";
import "./styles/app.css";
import "./styles/overlays.css";

import { showCloseConfirmationDialog } from "./components/confirm-close";
import { createLayoutPicker } from "./components/layout-picker";
import { createStatusbar, type StatusbarHandle } from "./components/statusbar";
import { createTopbar, NAV_TABS } from "./components/topbar";
import {
  closeApplicationWindow,
  mountWindowChrome,
  onWindowCloseRequested,
} from "./components/window-chrome";
import { onSysStatsUpdate, ptyHasForegroundJobs, sysstatsSnapshot } from "./ipc";
import { matchGlobalShortcut, type ShortcutAction } from "./shortcuts";
import { type AppStateModel, createInitialAppState } from "./state";
import { createHomeView, type HomeViewHandle } from "./views/home";
import { createPlaceholderView, type PlaceholderViewHandle } from "./views/placeholder";

const IME_KEY_CODE = 229;
const BUSY_POLL_INTERVAL_MS = 2000;

function bootstrap(): void {
  const root = document.getElementById("app");
  if (root === null) {
    return;
  }

  const state = createInitialAppState();
  const frame = document.createElement("div");
  frame.className = "window-frame";

  const layoutPicker = createLayoutPicker((preset) => {
    selectView("home");
    homeView.setLayoutPreset(preset);
  });

  const placeholderView: PlaceholderViewHandle = createPlaceholderView();

  const selectView = (viewId: string): void => {
    const tab = NAV_TABS.find((item) => item.id === viewId);
    if (tab === undefined) {
      return;
    }
    state.activeViewId = tab.id;
    topbar.setActiveView(tab.id);
    if (tab.id === "home") {
      placeholderView.hide();
      homeView.element.hidden = false;
      homeView.fitAll();
      homeView.focusActivePane();
      return;
    }
    homeView.element.hidden = true;
    placeholderView.show(tab.digit, tab.label);
  };

  const topbar = createTopbar({
    profileName: state.profileName,
    appTitle: state.appTitle,
    activeViewId: state.activeViewId,
    onSelectView: selectView,
    onToggleLayoutPicker: () => layoutPicker.toggle(state.layoutPreset),
    onOpenMenu: () => selectView("menu"),
    onClose: () => {
      void closeApplicationWindow();
    },
  });

  const statusbar = createStatusbar({
    workspaceRoot: state.workspaceRoot,
    shellName: "bash",
  });

  const refreshStatusDot = async (): Promise<void> => {
    if (state.panes.some((pane) => pane.hasError)) {
      statusbar.setStatus("error", "Error");
      return;
    }
    try {
      const { busyPaneIds } = await ptyHasForegroundJobs();
      if (busyPaneIds.length > 0) {
        statusbar.setStatus("busy", "Busy");
        return;
      }
      statusbar.setStatus("ready", "Ready");
    } catch (error) {
      console.warn(`[ct-terminal] busy poll failed: ${String(error)}`);
    }
  };

  const homeView: HomeViewHandle = createHomeView(state, {
    isGlobalShortcut: (event) => matchGlobalShortcut(event, state.shortcuts) !== null,
    onStateChanged: () => {
      // WHY: M4 hooks debounced session persistence here.
    },
    onPaneStatusChanged: () => {
      void refreshStatusDot();
    },
  });

  const workspaceHost = document.createElement("main");
  workspaceHost.className = "workspace-host";
  workspaceHost.append(homeView.element, placeholderView.element);

  frame.append(topbar.element, layoutPicker.element, workspaceHost, statusbar.element);
  mountWindowChrome(frame, topbar.element);
  root.appendChild(frame);

  wireSysStats(statusbar);
  const busyTimer = window.setInterval(() => {
    void refreshStatusDot();
  }, BUSY_POLL_INTERVAL_MS);

  wireGlobalShortcuts(state, selectView, homeView);
  wireCloseConfirmation(frame, homeView, () => {
    window.clearInterval(busyTimer);
    statusbar.dispose();
  });
}

function wireSysStats(statusbar: StatusbarHandle): void {
  void sysstatsSnapshot()
    .then((snapshot) => statusbar.setSysStats(snapshot))
    .catch((error) => {
      console.warn(`[ct-terminal] initial sysstats failed: ${String(error)}`);
    });
  void onSysStatsUpdate((snapshot) => {
    statusbar.setSysStats(snapshot);
  });
}

function wireGlobalShortcuts(
  state: AppStateModel,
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
      dispatchShortcut(action, onSelectView, homeView);
    },
    true,
  );
}

function dispatchShortcut(
  action: ShortcutAction,
  onSelectView: (viewId: string) => void,
  homeView: HomeViewHandle,
): void {
  if (action === "new_pane") {
    onSelectView("home");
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
      onSelectView(tab.id);
    }
  }
}

function wireCloseConfirmation(
  frame: HTMLElement,
  homeView: HomeViewHandle,
  onCleanup: () => void,
): void {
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
    onCleanup();
    await homeView.dispose();
    return true;
  });
}

bootstrap();
