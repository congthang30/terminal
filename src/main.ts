import "./styles/fonts.css";
import "./styles/theme.css";
import "./styles/chrome.css";
import "./styles/app.css";
import "./styles/overlays.css";
import "./styles/views.css";

import { showCloseConfirmationDialog } from "./components/confirm-close";
import { createLayoutPicker } from "./components/layout-picker";
import { createProfileSwitcher } from "./components/profile-switcher";
import { createStatusbar, type StatusbarHandle } from "./components/statusbar";
import { createTopbar, NAV_TABS } from "./components/topbar";
import {
  closeApplicationWindow,
  mountWindowChrome,
  onWindowCloseRequested,
} from "./components/window-chrome";
import {
  onSysStatsUpdate,
  ptyHasForegroundJobs,
  resolveLocalFileSrc,
  sysstatsSnapshot,
} from "./ipc";
import { createDebouncedSessionSaver, hydrateStateFromDisk } from "./persistence";
import { matchGlobalShortcut, type ShortcutAction } from "./shortcuts";
import { type AppStateModel, createInitialAppState } from "./state";
import { createDockerView, type DockerViewHandle } from "./views/docker";
import { createHomeView, type HomeViewHandle } from "./views/home";
import { createPlaceholderView, type PlaceholderViewHandle } from "./views/placeholder";
import { createPortsView, type PortsViewHandle } from "./views/ports";

const IME_KEY_CODE = 229;
const BUSY_POLL_INTERVAL_MS = 2000;

async function bootstrap(): Promise<void> {
  const root = document.getElementById("app");
  if (root === null) {
    return;
  }

  const state = createInitialAppState();
  await hydrateStateFromDisk(state);
  const sessionSaver = createDebouncedSessionSaver(state);

  const frame = document.createElement("div");
  frame.className = "window-frame";

  const layoutPicker = createLayoutPicker((preset) => {
    selectView("home");
    homeView.setLayoutPreset(preset);
  });

  const placeholderView: PlaceholderViewHandle = createPlaceholderView();
  const dockerView: DockerViewHandle = createDockerView();
  const portsView: PortsViewHandle = createPortsView();

  const selectView = (viewId: string): void => {
    const tab = NAV_TABS.find((item) => item.id === viewId);
    if (tab === undefined) {
      return;
    }
    state.activeViewId = tab.id;
    topbar.setActiveView(tab.id);
    placeholderView.hide();
    dockerView.hide();
    portsView.hide();
    if (tab.id === "home") {
      homeView.element.hidden = false;
      homeView.fitAll();
      homeView.focusActivePane();
      return;
    }
    homeView.element.hidden = true;
    if (tab.id === "docker") {
      dockerView.show();
      return;
    }
    if (tab.id === "ports") {
      portsView.show();
      return;
    }
    placeholderView.show(tab.digit, tab.label);
  };

  const profileSwitcher = createProfileSwitcher((workspace) => {
    state.profileName = workspace.name;
    state.workspaceRoot = workspace.rootPath;
    for (const pane of state.panes) {
      pane.cwd = workspace.rootPath;
    }
    topbar.setProfileName(workspace.name);
    statusbar.setWorkspaceRoot(workspace.rootPath);
    sessionSaver.schedule();
    void homeView.reloadFromState();
  });

  const topbar = createTopbar({
    profileName: state.profileName,
    appTitle: state.appTitle,
    activeViewId: state.activeViewId,
    onSelectView: selectView,
    onAddPane: () => {
      selectView("home");
      homeView.addPane();
    },
    onToggleLayoutPicker: () => {
      profileSwitcher.close();
      layoutPicker.toggle(state.layoutPreset);
    },
    onToggleProfileMenu: () => {
      layoutPicker.close();
      profileSwitcher.toggle(state.workspaces, state.profileName);
    },
    onOpenMenu: () => selectView("menu"),
    onClose: () => {
      void closeApplicationWindow();
    },
  });
  if (state.avatarPath !== null && state.avatarPath.trim().length > 0) {
    topbar.setAvatarSrc(resolveLocalFileSrc(state.avatarPath));
  }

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
      statusbar.setStatus(
        busyPaneIds.length > 0 ? "busy" : "ready",
        busyPaneIds.length > 0 ? "Busy" : "Ready",
      );
    } catch (error) {
      console.warn(`[ct-terminal] busy poll failed: ${String(error)}`);
    }
  };

  const homeView: HomeViewHandle = createHomeView(state, {
    isGlobalShortcut: (event) => matchGlobalShortcut(event, state.shortcuts) !== null,
    onStateChanged: () => sessionSaver.schedule(),
    onPaneStatusChanged: () => {
      void refreshStatusDot();
    },
  });

  const workspaceHost = document.createElement("main");
  workspaceHost.className = "workspace-host";
  workspaceHost.append(
    homeView.element,
    dockerView.element,
    portsView.element,
    placeholderView.element,
  );

  frame.append(
    topbar.element,
    profileSwitcher.element,
    layoutPicker.element,
    workspaceHost,
    statusbar.element,
  );
  mountWindowChrome(frame, topbar.element);
  root.appendChild(frame);

  wireSysStats(statusbar);
  const busyTimer = window.setInterval(() => {
    void refreshStatusDot();
  }, BUSY_POLL_INTERVAL_MS);

  wireGlobalShortcuts(state, selectView, homeView);
  wireCloseConfirmation(frame, homeView, async () => {
    window.clearInterval(busyTimer);
    dockerView.dispose();
    portsView.dispose();
    statusbar.dispose();
    await sessionSaver.flushNow();
  });
}

function wireSysStats(statusbar: StatusbarHandle): void {
  void sysstatsSnapshot()
    .then((snapshot) => statusbar.setSysStats(snapshot))
    .catch((error) => {
      console.warn(`[ct-terminal] initial sysstats failed: ${String(error)}`);
    });
  void onSysStatsUpdate((snapshot) => statusbar.setSysStats(snapshot));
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
  if (action === "zoom_in") {
    homeView.adjustFontSize(1);
    return;
  }
  if (action === "zoom_out") {
    homeView.adjustFontSize(-1);
    return;
  }
  if (action === "zoom_reset") {
    homeView.resetFontSize();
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
  onCleanup: () => Promise<void>,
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
    await onCleanup();
    await homeView.dispose();
    return true;
  });
}

void bootstrap();
