import {
  type FileEntryDto,
  filesListDir,
  filesReadPreview,
  normalizeIpcError,
  writeClipboardText,
} from "../ipc";
import { buildTreeRowElement, formatRelativePath, renderFilePreviewBody } from "./files-dom";

const MIN_SIDEBAR_PX = 200;
const MAX_SIDEBAR_PX = 560;
const DEFAULT_SIDEBAR_PX = 290;

export interface FilesViewHandle {
  readonly element: HTMLElement;
  show: () => void;
  hide: () => void;
  setWorkspaceRoot: (nextRoot: string) => void;
}

export function createFilesView(initialWorkspaceRoot: string): FilesViewHandle {
  let workspaceRoot = initialWorkspaceRoot;
  let showHidden = true;
  let filterQuery = "";
  let selectedPath: string | null = null;
  let sidebarWidthPx = DEFAULT_SIDEBAR_PX;
  const expandedDirs = new Set<string>();
  const dirCache = new Map<string, FileEntryDto[]>();

  const container = document.createElement("section");
  container.className = "files-view";
  container.hidden = true;

  const sidebar = document.createElement("aside");
  sidebar.className = "files-sidebar";
  sidebar.style.width = `${sidebarWidthPx}px`;

  const { header, rootTitle, hiddenBtn } = buildExplorerHeader(
    basenameOf(workspaceRoot),
    showHidden,
    () => {
      showHidden = !showHidden;
      hiddenBtn.dataset.active = String(showHidden);
      dirCache.clear();
      void refreshTree();
    },
    () => {
      expandedDirs.clear();
      renderTree();
    },
    () => {
      dirCache.clear();
      void refreshTree();
    },
  );

  const searchInput = document.createElement("input");
  searchInput.type = "search";
  searchInput.className = "files-search-input";
  searchInput.placeholder = "Filter files in opened folders…";
  searchInput.addEventListener("input", () => {
    filterQuery = searchInput.value.trim().toLowerCase();
    renderTree();
  });

  const treeContainer = document.createElement("div");
  treeContainer.className = "files-tree";
  sidebar.append(header, searchInput, treeContainer);

  const splitter = createSidebarSplitter(
    () => sidebarWidthPx,
    (nextWidth) => {
      sidebarWidthPx = nextWidth;
      sidebar.style.width = `${sidebarWidthPx}px`;
    },
  );

  const { previewPane, breadcrumb, metaLabel, copyPathBtn, previewBody } = buildPreviewPane();
  copyPathBtn.addEventListener("click", () => {
    if (selectedPath !== null) {
      void writeClipboardText(selectedPath);
    }
  });

  container.append(sidebar, splitter, previewPane);

  const loadDir = async (dirPath: string): Promise<FileEntryDto[]> => {
    const cached = dirCache.get(dirPath);
    if (cached !== undefined) {
      return cached;
    }
    const items = await filesListDir(workspaceRoot, dirPath, showHidden);
    dirCache.set(dirPath, items);
    return items;
  };

  const openFilePreview = async (entry: FileEntryDto): Promise<void> => {
    selectedPath = entry.path;
    renderTree();
    breadcrumb.textContent = formatRelativePath(workspaceRoot, entry.path);
    copyPathBtn.hidden = false;
    metaLabel.textContent = "Loading…";
    try {
      const preview = await filesReadPreview(workspaceRoot, entry.path);
      renderFilePreviewBody(previewBody, metaLabel, preview, entry.extension);
    } catch (error) {
      metaLabel.textContent = "";
      previewBody.replaceChildren();
      const notice = document.createElement("div");
      notice.className = "files-preview-empty";
      notice.textContent = normalizeIpcError(error).message;
      previewBody.appendChild(notice);
    }
  };

  const toggleDirectory = async (entry: FileEntryDto): Promise<void> => {
    selectedPath = entry.path;
    if (expandedDirs.has(entry.path)) {
      expandedDirs.delete(entry.path);
      renderTree();
      return;
    }
    expandedDirs.add(entry.path);
    try {
      await loadDir(entry.path);
    } catch (error) {
      expandedDirs.delete(entry.path);
      metaLabel.textContent = normalizeIpcError(error).message;
    }
    renderTree();
  };

  const renderDirLevel = (dirPath: string, depth: number, fragment: DocumentFragment): void => {
    const items = dirCache.get(dirPath);
    if (items === undefined) {
      return;
    }
    for (const entry of items) {
      const isExpanded = entry.isDir && expandedDirs.has(entry.path);
      const isMatch =
        filterQuery.length === 0 || entry.name.toLowerCase().includes(filterQuery) || isExpanded;
      if (!isMatch) {
        continue;
      }
      const row = buildTreeRowElement(entry, depth, isExpanded, entry.path === selectedPath, () => {
        if (entry.isDir) {
          void toggleDirectory(entry);
        } else {
          void openFilePreview(entry);
        }
      });
      fragment.appendChild(row);
      if (isExpanded) {
        renderDirLevel(entry.path, depth + 1, fragment);
      }
    }
  };

  const renderTree = (): void => {
    const fragment = document.createDocumentFragment();
    renderDirLevel(workspaceRoot, 0, fragment);
    treeContainer.replaceChildren(fragment);
  };

  const refreshTree = async (): Promise<void> => {
    try {
      await loadDir(workspaceRoot);
      const openPaths = [...expandedDirs];
      await Promise.all(
        openPaths.map(async (path) => {
          try {
            await loadDir(path);
          } catch {
            expandedDirs.delete(path);
          }
        }),
      );
      renderTree();
    } catch (error) {
      treeContainer.textContent = normalizeIpcError(error).message;
    }
  };

  return {
    element: container,
    show: () => {
      container.hidden = false;
      void refreshTree();
    },
    hide: () => {
      container.hidden = true;
    },
    setWorkspaceRoot: (nextRoot: string) => {
      workspaceRoot = nextRoot;
      rootTitle.textContent = basenameOf(nextRoot).toUpperCase();
      selectedPath = null;
      expandedDirs.clear();
      dirCache.clear();
      if (!container.hidden) {
        void refreshTree();
      }
    },
  };
}

function buildExplorerHeader(
  rootName: string,
  showHidden: boolean,
  onToggleHidden: () => void,
  onCollapseAll: () => void,
  onRefresh: () => void,
): { header: HTMLElement; rootTitle: HTMLElement; hiddenBtn: HTMLButtonElement } {
  const header = document.createElement("div");
  header.className = "files-explorer-header";

  const rootTitle = document.createElement("span");
  rootTitle.className = "files-root-title";
  rootTitle.textContent = rootName.toUpperCase();

  const actions = document.createElement("div");
  actions.className = "files-header-actions";

  const hiddenBtn = createMiniBtn(".*", "Toggle dotfiles", onToggleHidden);
  hiddenBtn.dataset.active = String(showHidden);
  const collapseBtn = createMiniBtn("⊟", "Collapse all folders", onCollapseAll);
  const refreshBtn = createMiniBtn("↻", "Refresh explorer", onRefresh);

  actions.append(hiddenBtn, collapseBtn, refreshBtn);
  header.append(rootTitle, actions);
  return { header, rootTitle, hiddenBtn };
}

function buildPreviewPane(): {
  previewPane: HTMLElement;
  breadcrumb: HTMLElement;
  metaLabel: HTMLElement;
  copyPathBtn: HTMLButtonElement;
  previewBody: HTMLElement;
} {
  const previewPane = document.createElement("div");
  previewPane.className = "files-preview-pane";

  const bar = document.createElement("div");
  bar.className = "files-preview-bar";
  const breadcrumb = document.createElement("span");
  breadcrumb.className = "files-breadcrumb";
  breadcrumb.textContent = "Select a file from the explorer";

  const right = document.createElement("div");
  right.className = "ports-toolbar-group";
  const metaLabel = document.createElement("span");
  metaLabel.className = "ports-badge";
  metaLabel.textContent = "Read-only preview";
  const copyPathBtn = document.createElement("button");
  copyPathBtn.type = "button";
  copyPathBtn.className = "ports-filter-btn";
  copyPathBtn.textContent = "Copy path";
  copyPathBtn.hidden = true;
  right.append(metaLabel, copyPathBtn);
  bar.append(breadcrumb, right);

  const previewBody = document.createElement("div");
  previewBody.className = "files-preview-body";
  const empty = document.createElement("div");
  empty.className = "files-preview-empty";
  empty.textContent = "Click any folder to expand or any file to inspect its contents.";
  previewBody.appendChild(empty);

  previewPane.append(bar, previewBody);
  return { previewPane, breadcrumb, metaLabel, copyPathBtn, previewBody };
}

function createSidebarSplitter(
  getWidth: () => number,
  setWidth: (width: number) => void,
): HTMLElement {
  const splitter = document.createElement("div");
  splitter.className = "pane-splitter";
  splitter.addEventListener("mousedown", (startEvent) => {
    if (startEvent.button !== 0) {
      return;
    }
    startEvent.preventDefault();
    let lastX = startEvent.clientX;
    splitter.dataset.active = "true";
    const onMove = (moveEvent: MouseEvent): void => {
      const delta = moveEvent.clientX - lastX;
      lastX = moveEvent.clientX;
      setWidth(Math.max(MIN_SIDEBAR_PX, Math.min(MAX_SIDEBAR_PX, getWidth() + delta)));
    };
    const onUp = (): void => {
      splitter.dataset.active = "false";
      document.removeEventListener("mousemove", onMove);
      document.removeEventListener("mouseup", onUp);
    };
    document.addEventListener("mousemove", onMove);
    document.addEventListener("mouseup", onUp);
  });
  return splitter;
}

function createMiniBtn(label: string, title: string, onClick: () => void): HTMLButtonElement {
  const button = document.createElement("button");
  button.type = "button";
  button.className = "files-mini-btn";
  button.textContent = label;
  button.title = title;
  button.addEventListener("click", onClick);
  return button;
}

function basenameOf(path: string): string {
  const parts = path.split("/").filter((part) => part.length > 0);
  return parts[parts.length - 1] ?? path;
}
