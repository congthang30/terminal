import {
  normalizeIpcError,
  openExternalUrl,
  type PortEntryDto,
  portsKillPid,
  portsList,
} from "../ipc";

type ProtocolFilter = "all" | "tcp" | "udp";

const REFRESH_INTERVAL_MS = 3000;

export interface PortsViewHandle {
  readonly element: HTMLElement;
  show: () => void;
  hide: () => void;
  dispose: () => void;
}

export function createPortsView(): PortsViewHandle {
  const container = document.createElement("section");
  container.className = "ports-view";
  container.hidden = true;

  let entries: PortEntryDto[] = [];
  let filterProto: ProtocolFilter = "all";
  let searchQuery = "";
  let refreshTimer: number | null = null;
  let isVisible = false;

  const { toolbar, countBadge, statusNote, filterButtons } = buildToolbar(
    (nextProto) => {
      filterProto = nextProto;
      updateFilterButtons(filterButtons, filterProto);
      renderRows();
    },
    (nextQuery) => {
      searchQuery = nextQuery.trim().toLowerCase();
      renderRows();
    },
    () => {
      void fetchPorts();
    },
  );

  const tableWrap = document.createElement("div");
  tableWrap.className = "ports-table-wrap";
  const table = document.createElement("table");
  table.className = "ports-table";
  table.innerHTML =
    "<thead><tr><th>PORT</th><th>PROTO</th><th>ADDRESS</th><th>PID</th><th>PROCESS</th><th>COMMAND</th><th>ACTIONS</th></tr></thead>";
  const tbody = document.createElement("tbody");
  table.appendChild(tbody);
  tableWrap.appendChild(table);

  container.append(toolbar, tableWrap);

  const renderRows = (): void => {
    const filtered = entries.filter((entry) => matchesFilter(entry, filterProto, searchQuery));
    countBadge.textContent = `${filtered.length} / ${entries.length} listening`;
    tbody.replaceChildren();

    if (filtered.length === 0) {
      const emptyRow = document.createElement("tr");
      const cell = document.createElement("td");
      cell.colSpan = 7;
      cell.className = "ports-empty";
      cell.textContent = "No listening ports match the current filter.";
      emptyRow.appendChild(cell);
      tbody.appendChild(emptyRow);
      return;
    }

    for (const entry of filtered) {
      tbody.appendChild(
        createPortRow(entry, (pid) => {
          void handleKill(pid);
        }),
      );
    }
  };

  const fetchPorts = async (): Promise<void> => {
    try {
      entries = await portsList();
      statusNote.textContent = "";
      renderRows();
    } catch (error) {
      statusNote.textContent = `Error: ${normalizeIpcError(error).message}`;
    }
  };

  const handleKill = async (pid: number): Promise<void> => {
    try {
      await portsKillPid(pid);
      statusNote.textContent = `Sent SIGTERM to PID ${pid}`;
      await fetchPorts();
    } catch (error) {
      statusNote.textContent = normalizeIpcError(error).message;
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
      void fetchPorts();
      stopTimer();
      refreshTimer = window.setInterval(() => {
        if (isVisible) {
          void fetchPorts();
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

function buildToolbar(
  onProtoChange: (proto: ProtocolFilter) => void,
  onSearch: (query: string) => void,
  onRefresh: () => void,
): {
  toolbar: HTMLElement;
  countBadge: HTMLElement;
  statusNote: HTMLElement;
  filterButtons: Map<ProtocolFilter, HTMLButtonElement>;
} {
  const toolbar = document.createElement("div");
  toolbar.className = "ports-toolbar";

  const titleGroup = document.createElement("div");
  titleGroup.className = "ports-toolbar-group";
  const heading = document.createElement("h2");
  heading.className = "ports-heading";
  heading.textContent = "Listening Ports";
  const countBadge = document.createElement("span");
  countBadge.className = "ports-badge";
  countBadge.textContent = "Loading…";
  const statusNote = document.createElement("span");
  statusNote.className = "ports-status-note";
  titleGroup.append(heading, countBadge, statusNote);

  const controls = document.createElement("div");
  controls.className = "ports-toolbar-group";

  const filterButtons = new Map<ProtocolFilter, HTMLButtonElement>();
  const filters: readonly { id: ProtocolFilter; label: string }[] = [
    { id: "all", label: "All" },
    { id: "tcp", label: "TCP" },
    { id: "udp", label: "UDP" },
  ];
  for (const item of filters) {
    const button = document.createElement("button");
    button.type = "button";
    button.className = "ports-filter-btn";
    button.dataset.active = String(item.id === "all");
    button.textContent = item.label;
    button.addEventListener("click", () => onProtoChange(item.id));
    filterButtons.set(item.id, button);
    controls.appendChild(button);
  }

  const searchInput = document.createElement("input");
  searchInput.type = "search";
  searchInput.className = "ports-search-input";
  searchInput.placeholder = "Filter port, PID, process…";
  searchInput.addEventListener("input", () => onSearch(searchInput.value));

  const refreshBtn = document.createElement("button");
  refreshBtn.type = "button";
  refreshBtn.className = "ports-filter-btn";
  refreshBtn.textContent = "Refresh";
  refreshBtn.addEventListener("click", onRefresh);

  controls.append(searchInput, refreshBtn);
  toolbar.append(titleGroup, controls);
  return { toolbar, countBadge, statusNote, filterButtons };
}

function createPortRow(entry: PortEntryDto, onKill: (pid: number) => void): HTMLTableRowElement {
  const row = document.createElement("tr");

  const portCell = document.createElement("td");
  portCell.className = "ports-port-cell";
  portCell.textContent = String(entry.port);

  const protoCell = document.createElement("td");
  const protoTag = document.createElement("span");
  protoTag.className = "ports-proto-tag";
  protoTag.dataset.proto = entry.protocol.startsWith("TCP") ? "tcp" : "udp";
  protoTag.textContent = entry.protocol;
  protoCell.appendChild(protoTag);

  const addrCell = document.createElement("td");
  addrCell.textContent = entry.address;

  const pidCell = document.createElement("td");
  pidCell.textContent = entry.pid === null ? "—" : String(entry.pid);

  const procCell = document.createElement("td");
  procCell.className = "ports-proc-cell";
  procCell.textContent = entry.processName ?? "system";

  const cmdCell = document.createElement("td");
  cmdCell.className = "ports-cmd-cell";
  cmdCell.title = entry.commandLine ?? "";
  cmdCell.textContent = entry.commandLine ?? "—";

  const actionsCell = document.createElement("td");
  actionsCell.className = "ports-actions-cell";

  if (entry.protocol.startsWith("TCP")) {
    const openBtn = document.createElement("button");
    openBtn.type = "button";
    openBtn.className = "ports-action-btn";
    openBtn.textContent = "Open";
    openBtn.addEventListener("click", () => {
      const host =
        entry.address === "0.0.0.0" || entry.address === "::" ? "127.0.0.1" : entry.address;
      const formattedHost = host.includes(":") ? `[${host}]` : host;
      void openExternalUrl(`http://${formattedHost}:${entry.port}`);
    });
    actionsCell.appendChild(openBtn);
  }

  if (entry.pid !== null) {
    const targetPid = entry.pid;
    const killBtn = document.createElement("button");
    killBtn.type = "button";
    killBtn.className = "ports-action-btn ports-action-danger";
    killBtn.textContent = "Kill";
    killBtn.addEventListener("click", () => onKill(targetPid));
    actionsCell.appendChild(killBtn);
  }

  row.append(portCell, protoCell, addrCell, pidCell, procCell, cmdCell, actionsCell);
  return row;
}

function matchesFilter(entry: PortEntryDto, proto: ProtocolFilter, query: string): boolean {
  if (proto === "tcp" && !entry.protocol.startsWith("TCP")) {
    return false;
  }
  if (proto === "udp" && !entry.protocol.startsWith("UDP")) {
    return false;
  }
  if (query.length === 0) {
    return true;
  }
  const haystack = [
    String(entry.port),
    entry.protocol,
    entry.address,
    entry.pid === null ? "" : String(entry.pid),
    entry.processName ?? "",
    entry.commandLine ?? "",
  ]
    .join(" ")
    .toLowerCase();
  return haystack.includes(query);
}

function updateFilterButtons(
  buttons: Map<ProtocolFilter, HTMLButtonElement>,
  active: ProtocolFilter,
): void {
  for (const [id, button] of buttons) {
    button.dataset.active = String(id === active);
  }
}
