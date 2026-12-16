import "./styles/fonts.css";
import "./styles/theme.css";
import "./styles/chrome.css";
import "./styles/app.css";

import { createStatusbar } from "./components/statusbar";
import { createTopbar } from "./components/topbar";
import { closeApplicationWindow, mountWindowChrome } from "./components/window-chrome";
import { createHomeView } from "./views/home";

const DEFAULT_PROFILE_NAME = "Cong Thang IT";
const DEFAULT_APP_TITLE = "CONG THANG IT";
const DEFAULT_WORKSPACE_ROOT = "/run/media/congthang/Data/Terminal";

function bootstrap(): void {
  const root = document.getElementById("app");
  if (root === null) {
    return;
  }

  const frame = document.createElement("div");
  frame.className = "window-frame";

  const topbar = createTopbar({
    profileName: DEFAULT_PROFILE_NAME,
    appTitle: DEFAULT_APP_TITLE,
    activeViewId: "home",
    onSelectView: (viewId) => {
      topbar.setActiveView(viewId);
    },
    onClose: () => {
      void closeApplicationWindow();
    },
  });

  const workspaceHost = document.createElement("main");
  workspaceHost.className = "workspace-host";
  const homeView = createHomeView(DEFAULT_WORKSPACE_ROOT);
  workspaceHost.appendChild(homeView.element);

  const statusbar = createStatusbar({
    status: "ready",
    statusLabel: "Ready",
    workspaceRoot: DEFAULT_WORKSPACE_ROOT,
    shellName: "bash",
    cpuPercent: "0%",
    ramUsed: "1.2G",
    clockText: "10:24",
  });

  frame.append(topbar.element, workspaceHost, statusbar);
  mountWindowChrome(frame, topbar.element);
  root.appendChild(frame);
}

bootstrap();
