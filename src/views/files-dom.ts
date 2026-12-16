import { PANE_ICONS } from "../assets/icons";
import { type FileEntryDto, type FilePreviewDto, resolveLocalFileSrc } from "../ipc";
import { renderHighlightedFragment } from "./syntax-highlight";

const IMAGE_EXTENSIONS = new Set(["png", "jpg", "jpeg", "gif", "webp", "svg", "ico"]);
const CHEVRON_RIGHT = "▸";
const CHEVRON_DOWN = "▾";

export function buildTreeRowElement(
  entry: FileEntryDto,
  depth: number,
  isExpanded: boolean,
  isSelected: boolean,
  onClick: () => void,
): HTMLButtonElement {
  const row = document.createElement("button");
  row.type = "button";
  row.className = "files-tree-row";
  row.dataset.dir = String(entry.isDir);
  row.dataset.selected = String(isSelected);
  row.dataset.hiddenEntry = String(entry.isHidden);
  row.style.setProperty("--tree-depth", String(depth));
  row.title = entry.path;

  const twisty = document.createElement("span");
  twisty.className = "files-twisty";
  twisty.textContent = entry.isDir ? (isExpanded ? CHEVRON_DOWN : CHEVRON_RIGHT) : "";

  const icon = document.createElement("span");
  icon.className = "files-row-icon";
  icon.dataset.kind = entry.isDir ? "folder" : resolveFileKind(entry.extension);
  icon.innerHTML = entry.isDir ? PANE_ICONS.folder : PANE_ICONS.file;

  const label = document.createElement("span");
  label.className = "files-row-name";
  label.textContent = entry.name;

  row.append(twisty, icon, label);
  row.addEventListener("click", onClick);
  return row;
}

export function renderFilePreviewBody(
  body: HTMLElement,
  metaLabel: HTMLElement,
  preview: FilePreviewDto,
  extension: string | null,
): void {
  body.replaceChildren();
  const sizeText = formatBytes(preview.sizeBytes);

  if (extension !== null && IMAGE_EXTENSIONS.has(extension)) {
    metaLabel.textContent = `${sizeText} · image`;
    const wrap = document.createElement("div");
    wrap.className = "files-image-preview";
    const img = document.createElement("img");
    img.src = resolveLocalFileSrc(preview.path);
    img.alt = preview.path;
    wrap.appendChild(img);
    body.appendChild(wrap);
    return;
  }

  if (preview.isBinary) {
    metaLabel.textContent = `${sizeText} · binary`;
    const notice = document.createElement("div");
    notice.className = "files-preview-empty";
    notice.textContent = `Binary file (${sizeText}) — text preview unavailable.`;
    body.appendChild(notice);
    return;
  }

  const lines = preview.content.split("\n");
  const suffix = preview.isTruncated ? " · truncated at 512 KB" : "";
  metaLabel.textContent = `${lines.length} lines · ${sizeText}${suffix}`;

  const codeGrid = document.createElement("div");
  codeGrid.className = "files-code-grid";

  const gutter = document.createElement("pre");
  gutter.className = "files-code-gutter";
  gutter.textContent = lines.map((_, index) => String(index + 1)).join("\n");

  const code = document.createElement("pre");
  code.className = "files-code-content";
  code.appendChild(renderHighlightedFragment(preview.content, extension));

  codeGrid.append(gutter, code);
  body.appendChild(codeGrid);
}

export function formatRelativePath(workspaceRoot: string, fullPath: string): string {
  const prefix = workspaceRoot.endsWith("/") ? workspaceRoot : `${workspaceRoot}/`;
  const relative = fullPath.startsWith(prefix) ? fullPath.slice(prefix.length) : fullPath;
  return relative.split("/").join(" / ");
}

function resolveFileKind(extension: string | null): string {
  if (extension === null) {
    return "plain";
  }
  if (extension === "ts" || extension === "tsx" || extension === "js" || extension === "mjs") {
    return "code";
  }
  if (extension === "rs" || extension === "toml" || extension === "json") {
    return "rust";
  }
  if (extension === "css" || extension === "scss" || extension === "html") {
    return "style";
  }
  if (extension === "md" || extension === "txt") {
    return "doc";
  }
  return "plain";
}

function formatBytes(bytes: number): string {
  if (bytes >= 1024 * 1024) {
    return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
  }
  if (bytes >= 1024) {
    return `${(bytes / 1024).toFixed(1)} KB`;
  }
  return `${bytes} B`;
}

export function buildExplorerHeader(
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
  actions.append(
    hiddenBtn,
    createMiniBtn("⊟", "Collapse all folders", onCollapseAll),
    createMiniBtn("↻", "Refresh explorer", onRefresh),
  );
  header.append(rootTitle, actions);
  return { header, rootTitle, hiddenBtn };
}

export function buildPreviewPane(): {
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

export function createSidebarSplitter(
  minPx: number,
  maxPx: number,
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
      setWidth(Math.max(minPx, Math.min(maxPx, getWidth() + delta)));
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
