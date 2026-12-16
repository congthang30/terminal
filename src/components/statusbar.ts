import { UI_ICONS } from "../assets/icons";

export type AppStatusLevel = "ready" | "busy" | "error";

export interface StatusbarSnapshot {
  readonly status: AppStatusLevel;
  readonly statusLabel: string;
  readonly workspaceRoot: string;
  readonly shellName: string;
  readonly cpuPercent: string;
  readonly ramUsed: string;
  readonly clockText: string;
}

export function createStatusbar(initial: StatusbarSnapshot): HTMLElement {
  const footer = document.createElement("footer");
  footer.className = "statusbar";

  const leftGroup = document.createElement("div");
  leftGroup.className = "statusbar-group";

  const statusItem = document.createElement("div");
  statusItem.className = "statusbar-item";
  const dot = document.createElement("span");
  dot.className = "status-dot";
  dot.dataset.state = initial.status;
  const statusText = document.createElement("span");
  statusText.textContent = initial.statusLabel;
  statusItem.append(dot, statusText);

  const rootItem = createMetricItem(UI_ICONS.folderSolid, initial.workspaceRoot);
  leftGroup.append(statusItem, createDivider(), rootItem);

  const rightGroup = document.createElement("div");
  rightGroup.className = "statusbar-group statusbar-group-right";
  rightGroup.append(
    createMetricItem(UI_ICONS.shellMonitor, initial.shellName),
    createDivider(),
    createMetricItem(UI_ICONS.cpu, initial.cpuPercent),
    createDivider(),
    createMetricItem(UI_ICONS.ram, initial.ramUsed),
    createDivider(),
    createMetricItem(UI_ICONS.clock, initial.clockText),
  );

  footer.append(leftGroup, rightGroup);
  return footer;
}

function createMetricItem(iconMarkup: string, value: string): HTMLElement {
  const item = document.createElement("div");
  item.className = "statusbar-item";

  const icon = document.createElement("span");
  icon.className = "pane-header-icon";
  icon.innerHTML = iconMarkup;

  const text = document.createElement("span");
  text.textContent = value;

  item.append(icon, text);
  return item;
}

function createDivider(): HTMLElement {
  const divider = document.createElement("span");
  divider.className = "statusbar-divider";
  return divider;
}
