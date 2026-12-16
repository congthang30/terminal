import {
  type DockerContainerAction,
  type DockerContainerDto,
  dockerContainerAction,
  dockerContainerLogs,
  dockerList,
  normalizeIpcError,
} from "../ipc";
import {
  buildDockerLogsDrawer,
  buildDockerToolbar,
  createDockerRow,
  type DockerStateFilter,
  matchesDockerFilter,
} from "./docker-dom";

const REFRESH_INTERVAL_MS = 3000;
const LOG_TAIL_LINES = 150;

export interface DockerViewHandle {
  readonly element: HTMLElement;
  show: () => void;
  hide: () => void;
  dispose: () => void;
}

export function createDockerView(): DockerViewHandle {
  const container = document.createElement("section");
  container.className = "ports-view";
  container.hidden = true;

  let entries: DockerContainerDto[] = [];
  let stateFilter: DockerStateFilter = "running";
  let searchQuery = "";
  let refreshTimer: number | null = null;
  let isVisible = false;
  let activeLogId: string | null = null;

  const { toolbar, countBadge, statusNote, filterButtons } = buildDockerToolbar(
    (nextFilter) => {
      stateFilter = nextFilter;
      for (const [id, button] of filterButtons) {
        button.dataset.active = String(id === stateFilter);
      }
      renderRows();
    },
    (nextQuery) => {
      searchQuery = nextQuery.trim().toLowerCase();
      renderRows();
    },
    () => {
      void fetchContainers();
    },
  );

  const tableWrap = document.createElement("div");
  tableWrap.className = "ports-table-wrap";
  const table = document.createElement("table");
  table.className = "ports-table";
  table.innerHTML =
    "<thead><tr><th>NAME</th><th>STATE</th><th>IMAGE</th><th>STATUS</th><th>PORTS</th><th>ACTIONS</th></tr></thead>";
  const tbody = document.createElement("tbody");
  table.appendChild(tbody);
  tableWrap.appendChild(table);

  const logsDrawer = buildDockerLogsDrawer(
    () => {
      if (activeLogId !== null) {
        void loadLogs(activeLogId, logsDrawer.titleElement.textContent ?? activeLogId);
      }
    },
    () => {
      activeLogId = null;
      logsDrawer.element.hidden = true;
    },
  );

  container.append(toolbar, tableWrap, logsDrawer.element);

  const renderRows = (): void => {
    const runningCount = entries.filter((item) => item.state === "running").length;
    const filtered = entries.filter((item) => matchesDockerFilter(item, stateFilter, searchQuery));
    countBadge.textContent = `${runningCount} running / ${entries.length} total`;
    tbody.replaceChildren();

    if (filtered.length === 0) {
      const row = document.createElement("tr");
      const cell = document.createElement("td");
      cell.colSpan = 6;
      cell.className = "ports-empty";
      cell.textContent = "No Docker containers match the current filter.";
      row.appendChild(cell);
      tbody.appendChild(row);
      return;
    }

    for (const item of filtered) {
      tbody.appendChild(
        createDockerRow(
          item,
          (action) => {
            void runAction(item.id, item.name, action);
          },
          () => {
            void loadLogs(item.id, item.name);
          },
        ),
      );
    }
  };

  const fetchContainers = async (): Promise<void> => {
    try {
      entries = await dockerList();
      statusNote.textContent = "";
      renderRows();
    } catch (error) {
      statusNote.textContent = `Docker: ${normalizeIpcError(error).message}`;
    }
  };

  const runAction = async (
    id: string,
    name: string,
    action: DockerContainerAction,
  ): Promise<void> => {
    statusNote.textContent = `${action} ${name}…`;
    try {
      await dockerContainerAction(id, action);
      statusNote.textContent = `${action} ${name} done`;
      await fetchContainers();
    } catch (error) {
      statusNote.textContent = normalizeIpcError(error).message;
    }
  };

  const loadLogs = async (id: string, name: string): Promise<void> => {
    activeLogId = id;
    logsDrawer.titleElement.textContent = `Logs · ${name}`;
    logsDrawer.preElement.textContent = "Loading logs…";
    logsDrawer.element.hidden = false;
    try {
      const output = await dockerContainerLogs(id, LOG_TAIL_LINES);
      logsDrawer.preElement.textContent = output.length > 0 ? output : "(no logs)";
      logsDrawer.preElement.scrollTop = logsDrawer.preElement.scrollHeight;
    } catch (error) {
      logsDrawer.preElement.textContent = normalizeIpcError(error).message;
    }
  };

  const stopTimer = (): void => {
    if (refreshTimer !== null) {
      window.clearInterval(refreshTimer);
      refreshTimer = null;
    }
  };

  return {
    element: container,
    show: () => {
      isVisible = true;
      container.hidden = false;
      void fetchContainers();
      stopTimer();
      refreshTimer = window.setInterval(() => {
        if (isVisible) {
          void fetchContainers();
        }
      }, REFRESH_INTERVAL_MS);
    },
    hide: () => {
      isVisible = false;
      container.hidden = true;
      stopTimer();
    },
    dispose: stopTimer,
  };
}
