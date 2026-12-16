import type { DockerContainerAction, DockerContainerDto } from "../ipc";

export type DockerStateFilter = "running" | "all" | "stopped";

export function buildDockerToolbar(
  onFilterChange: (filter: DockerStateFilter) => void,
  onSearch: (query: string) => void,
  onRefresh: () => void,
): {
  toolbar: HTMLElement;
  countBadge: HTMLElement;
  statusNote: HTMLElement;
  filterButtons: Map<DockerStateFilter, HTMLButtonElement>;
} {
  const toolbar = document.createElement("div");
  toolbar.className = "ports-toolbar";

  const titleGroup = document.createElement("div");
  titleGroup.className = "ports-toolbar-group";
  const heading = document.createElement("h2");
  heading.className = "ports-heading";
  heading.textContent = "Docker Containers";
  const countBadge = document.createElement("span");
  countBadge.className = "ports-badge";
  countBadge.textContent = "Loading…";
  const statusNote = document.createElement("span");
  statusNote.className = "ports-status-note";
  titleGroup.append(heading, countBadge, statusNote);

  const controls = document.createElement("div");
  controls.className = "ports-toolbar-group";
  const filterButtons = new Map<DockerStateFilter, HTMLButtonElement>();
  const filters: readonly { id: DockerStateFilter; label: string }[] = [
    { id: "running", label: "Running" },
    { id: "all", label: "All" },
    { id: "stopped", label: "Stopped" },
  ];
  for (const item of filters) {
    const button = document.createElement("button");
    button.type = "button";
    button.className = "ports-filter-btn";
    button.dataset.active = String(item.id === "running");
    button.textContent = item.label;
    button.addEventListener("click", () => onFilterChange(item.id));
    filterButtons.set(item.id, button);
    controls.appendChild(button);
  }

  const searchInput = document.createElement("input");
  searchInput.type = "search";
  searchInput.className = "ports-search-input";
  searchInput.placeholder = "Filter name, image, project…";
  searchInput.addEventListener("input", () => onSearch(searchInput.value));

  const refreshBtn = createActionBtn("Refresh", onRefresh);
  refreshBtn.className = "ports-filter-btn";

  controls.append(searchInput, refreshBtn);
  toolbar.append(titleGroup, controls);
  return { toolbar, countBadge, statusNote, filterButtons };
}

export function buildDockerLogsDrawer(
  onRefresh: () => void,
  onClose: () => void,
): { element: HTMLElement; titleElement: HTMLElement; preElement: HTMLElement } {
  const element = document.createElement("div");
  element.className = "docker-logs-drawer";
  element.hidden = true;

  const header = document.createElement("div");
  header.className = "docker-logs-header";
  const titleElement = document.createElement("span");
  titleElement.className = "ports-heading";

  const actions = document.createElement("div");
  actions.className = "ports-toolbar-group";
  actions.append(createActionBtn("Refresh", onRefresh), createActionBtn("Close", onClose));
  header.append(titleElement, actions);

  const preElement = document.createElement("pre");
  preElement.className = "docker-logs-output";

  element.append(header, preElement);
  return { element, titleElement, preElement };
}

export function createDockerRow(
  item: DockerContainerDto,
  onAction: (action: DockerContainerAction) => void,
  onLogs: () => void,
): HTMLTableRowElement {
  const row = document.createElement("tr");

  const nameCell = document.createElement("td");
  nameCell.className = "ports-port-cell";
  nameCell.textContent = item.name;
  if (item.project !== null) {
    const tag = document.createElement("span");
    tag.className = "docker-project-tag";
    tag.textContent = item.project;
    nameCell.appendChild(tag);
  }

  const stateCell = document.createElement("td");
  const stateTag = document.createElement("span");
  stateTag.className = "docker-state-tag";
  stateTag.dataset.state = item.state;
  stateTag.textContent = item.state;
  stateCell.appendChild(stateTag);

  const imageCell = document.createElement("td");
  imageCell.textContent = item.image;

  const statusCell = document.createElement("td");
  statusCell.className = "ports-cmd-cell";
  statusCell.textContent = item.status;

  const portsCell = document.createElement("td");
  portsCell.className = "ports-cmd-cell";
  portsCell.title = item.ports;
  portsCell.textContent = item.ports.length > 0 ? item.ports : "—";

  const actionsCell = document.createElement("td");
  actionsCell.className = "ports-actions-cell";
  if (item.state === "running") {
    actionsCell.append(
      createActionBtn("Restart", () => onAction("restart")),
      createActionBtn("Stop", () => onAction("stop"), true),
    );
  } else {
    actionsCell.append(createActionBtn("Start", () => onAction("start")));
  }
  actionsCell.append(createActionBtn("Logs", onLogs));

  row.append(nameCell, stateCell, imageCell, statusCell, portsCell, actionsCell);
  return row;
}

export function matchesDockerFilter(
  item: DockerContainerDto,
  filter: DockerStateFilter,
  query: string,
): boolean {
  if (filter === "running" && item.state !== "running") {
    return false;
  }
  if (filter === "stopped" && item.state === "running") {
    return false;
  }
  if (query.length === 0) {
    return true;
  }
  const haystack = [item.id, item.name, item.image, item.status, item.ports, item.project ?? ""]
    .join(" ")
    .toLowerCase();
  return haystack.includes(query);
}

function createActionBtn(label: string, onClick: () => void, isDanger = false): HTMLButtonElement {
  const button = document.createElement("button");
  button.type = "button";
  button.className = isDanger ? "ports-action-btn ports-action-danger" : "ports-action-btn";
  button.textContent = label;
  button.addEventListener("click", onClick);
  return button;
}
