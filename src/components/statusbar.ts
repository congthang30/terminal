import { UI_ICONS } from "../assets/icons";
import type { SysStatsSnapshot } from "../ipc";

export type AppStatusLevel = "ready" | "busy" | "error";

export interface StatusbarInitial {
  readonly workspaceRoot: string;
  readonly shellName: string;
}

export interface StatusbarHandle {
  readonly element: HTMLElement;
  setStatus: (level: AppStatusLevel, label: string) => void;
  setWorkspaceRoot: (path: string) => void;
  setSysStats: (stats: SysStatsSnapshot) => void;
  dispose: () => void;
}

const BYTES_PER_GIB = 1024 * 1024 * 1024;
const BYTES_PER_MIB = 1024 * 1024;
const CLOCK_INTERVAL_MS = 1000;

export function createStatusbar(initial: StatusbarInitial): StatusbarHandle {
  const footer = document.createElement("footer");
  footer.className = "statusbar";

  const leftGroup = document.createElement("div");
  leftGroup.className = "statusbar-group";

  const statusItem = document.createElement("div");
  statusItem.className = "statusbar-item";
  const dot = document.createElement("span");
  dot.className = "status-dot";
  dot.dataset.state = "ready";
  const statusText = document.createElement("span");
  statusText.textContent = "Ready";
  statusItem.append(dot, statusText);

  const rootMetric = createMetricItem(UI_ICONS.folderSolid, initial.workspaceRoot);
  leftGroup.append(statusItem, createDivider(), rootMetric.element);

  const shellMetric = createMetricItem(UI_ICONS.shellMonitor, initial.shellName);
  const cpuMetric = createMetricItem(UI_ICONS.cpu, "0%");
  const ramMetric = createMetricItem(UI_ICONS.ram, "0.0G");
  const clockMetric = createMetricItem(UI_ICONS.clock, formatLocalClock(new Date()));

  const rightGroup = document.createElement("div");
  rightGroup.className = "statusbar-group statusbar-group-right";
  rightGroup.append(
    shellMetric.element,
    createDivider(),
    cpuMetric.element,
    createDivider(),
    ramMetric.element,
    createDivider(),
    clockMetric.element,
  );

  footer.append(leftGroup, rightGroup);

  const clockTimer = window.setInterval(() => {
    clockMetric.valueElement.textContent = formatLocalClock(new Date());
  }, CLOCK_INTERVAL_MS);

  return {
    element: footer,
    setStatus: (level, label) => {
      dot.dataset.state = level;
      statusText.textContent = label;
    },
    setWorkspaceRoot: (path) => {
      rootMetric.valueElement.textContent = path;
    },
    setSysStats: (stats) => {
      shellMetric.valueElement.textContent = stats.shell;
      cpuMetric.valueElement.textContent = `${Math.round(stats.cpuPercent)}%`;
      ramMetric.valueElement.textContent = formatRamUsed(stats.ramUsedBytes);
    },
    dispose: () => {
      window.clearInterval(clockTimer);
    },
  };
}

export function formatRamUsed(bytes: number): string {
  if (bytes >= BYTES_PER_GIB) {
    return `${(bytes / BYTES_PER_GIB).toFixed(1)}G`;
  }
  return `${Math.round(bytes / BYTES_PER_MIB)}M`;
}

function formatLocalClock(date: Date): string {
  const hours = String(date.getHours()).padStart(2, "0");
  const minutes = String(date.getMinutes()).padStart(2, "0");
  return `${hours}:${minutes}`;
}

function createMetricItem(
  iconMarkup: string,
  value: string,
): { element: HTMLElement; valueElement: HTMLSpanElement } {
  const element = document.createElement("div");
  element.className = "statusbar-item";

  const icon = document.createElement("span");
  icon.className = "pane-header-icon";
  icon.innerHTML = iconMarkup;

  const valueElement = document.createElement("span");
  valueElement.textContent = value;

  element.append(icon, valueElement);
  return { element, valueElement };
}

function createDivider(): HTMLElement {
  const divider = document.createElement("span");
  divider.className = "statusbar-divider";
  return divider;
}
