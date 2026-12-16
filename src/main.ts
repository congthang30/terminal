import "./styles/fonts.css";
import "./styles/theme.css";
import "./styles/chrome.css";
import "./styles/app.css";
import "./styles/overlays.css";
import "./styles/views.css";
import "./styles/files.css";
import "./styles/git.css";
import "./styles/terminal-tabs.css";
import "./styles/menu.css";

import { createAgentPicker } from "./components/agent-picker";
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
import { wireGlobalShortcuts } from "./shortcut-router";
import { matchGlobalShortcut } from "./shortcuts";
import { createInitialAppState } from "./state";
import { applyThemeById } from "./themes";
import { createDockerView, type DockerViewHandle } from "./views/docker";
import { createFilesView, type FilesViewHandle } from "./views/files";
import { createGitView, type GitViewHandle } from "./views/git";
import { createHomeView, type HomeViewHandle } from "./views/home";
import { createMenuView, type MenuViewHandle } from "./views/menu";
import { createPlaceholderView, type PlaceholderViewHandle } from "./views/placeholder";
import { createPortsView, type PortsViewHandle } from "./views/ports";
import { createTerminalView, type TerminalViewHandle } from "./views/terminal";

const BUSY_POLL_INTERVAL_MS = 2000;

async function bootstrap(): Promise<void> {
  const root = document.getElementById("app");
  if (root === null) {
    return;
  }

  const state = createInitialAppState();
  await hydrateStateFromDisk(state);
  applyThemeById(state.themeId);
  const sessionSaver = createDebouncedSessionSaver(state);

  const frame = document.createElement("div");
  frame.className = "window-frame";

  const isGlobalShortcut = (event: KeyboardEvent): boolean =>
    matchGlobalShortcut(event, state.shortcuts) !== null;

  const layoutPicker = createLayoutPicker((preset) => {
    if (state.activeViewId === "terminal") {
      terminalView.setLayoutPreset(preset);
      return;
    }
    selectView("home");
    homeView.setLayoutPreset(preset);
  });

  const agentPicker = createAgentPicker((launch) => {
    selectView("home");
    homeView.addPane(launch);
  });

  const placeholderView: PlaceholderViewHandle = createPlaceholderView();
  const filesView: FilesViewHandle = createFilesView(state.workspaceRoot);
  const gitView: GitViewHandle = createGitView(state.workspaceRoot);
  const terminalView: TerminalViewHandle = createTerminalView(state, isGlobalShortcut, () => {
    void refreshStatusDot();
  });
  const dockerView: DockerViewHandle = createDockerView();
  const portsView: PortsViewHandle = createPortsView();
  const menuView: MenuViewHandle = createMenuView(state.themeId, (nextThemeId) => {
    state.themeId = nextThemeId;
    applyThemeById(nextThemeId);
    homeView.refreshTheme();
    terminalView.refreshTheme();
    sessionSaver.schedule();
  });

  const viewMap = new Map<string, { show: () => void; hide: () => void }>([
    ["files", filesView],
    ["git", gitView],
    ["terminal", terminalView],
    ["docker", dockerView],
    ["ports", portsView],
    ["menu", menuView],
  ]);

  const selectView = (viewId: string): void => {
    const tab = NAV_TABS.find((item) => item.id === viewId);
    if (tab === undefined) {
      return;
    }
    state.activeViewId = tab.id;
    topbar.setActiveView(tab.id);
    placeholderView.hide();
    for (const view of viewMap.values()) {
      view.hide();
    }
    if (tab.id === "home") {
      homeView.element.hidden = false;
      homeView.fitAll();
      homeView.focusActivePane();
      return;
    }
    homeView.element.hidden = true;
    const target = viewMap.get(tab.id);
    if (target !== undefined) {
      target.show();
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
    filesView.setWorkspaceRoot(workspace.rootPath);
    gitView.setWorkspaceRoot(workspace.rootPath);
    terminalView.setWorkspaceRoot(workspace.rootPath);
    sessionSaver.schedule();
    void homeView.reloadFromState();
  });

  const topbar = createTopbar({
    profileName: state.profileName,
    appTitle: state.appTitle,
    activeViewId: state.activeViewId,
    onSelectView: selectView,
    onAddPane: () => {
      profileSwitcher.close();
      layoutPicker.close();
      if (state.activeViewId === "terminal") {
        agentPicker.close();
        terminalView.addPane();
        return;
      }
      agentPicker.toggle();
    },
    onToggleLayoutPicker: () => {
      profileSwitcher.close();
      agentPicker.close();
      const activePreset =
        state.activeViewId === "terminal" ? terminalView.getLayoutPreset() : state.layoutPreset;
      layoutPicker.toggle(activePreset);
    },
    onToggleProfileMenu: () => {
      layoutPicker.close();
      agentPicker.close();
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
    isGlobalShortcut,
    onStateChanged: () => {
      terminalView.setFontSize(state.fontSize);
      sessionSaver.schedule();
    },
    onPaneStatusChanged: () => {
      void refreshStatusDot();
    },
  });

  const workspaceHost = document.createElement("main");
  workspaceHost.className = "workspace-host";
  workspaceHost.append(
    homeView.element,
    filesView.element,
    gitView.element,
    terminalView.element,
    dockerView.element,
    portsView.element,
    menuView.element,
    placeholderView.element,
  );

  frame.append(
    topbar.element,
    profileSwitcher.element,
    agentPicker.element,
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

  wireGlobalShortcuts(state, {
    onSelectView: selectView,
    onOpenAgentPicker: () => {
      profileSwitcher.close();
      layoutPicker.close();
      agentPicker.toggle();
    },
    onFontSizeChanged: () => terminalView.setFontSize(state.fontSize),
    homeView,
    terminalView,
  });

  wireCloseConfirmation(frame, homeView, async () => {
    window.clearInterval(busyTimer);
    dockerView.dispose();
    portsView.dispose();
    await terminalView.dispose();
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
