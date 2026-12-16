import type { GitBranchItemDto, GitCommitItemDto, GitFileChangeDto, GitSyncAction } from "../ipc";

export function buildGitToolbar(
  onSync: (action: GitSyncAction) => void,
  onRefresh: () => void,
): {
  toolbar: HTMLElement;
  branchBadge: HTMLElement;
  aheadBehindBadge: HTMLElement;
  statusNote: HTMLElement;
} {
  const toolbar = document.createElement("div");
  toolbar.className = "ports-toolbar";

  const left = document.createElement("div");
  left.className = "ports-toolbar-group";
  const heading = document.createElement("h2");
  heading.className = "ports-heading";
  heading.textContent = "Git · GitLens";
  const branchBadge = document.createElement("span");
  branchBadge.className = "git-branch-pill";
  branchBadge.textContent = "—";
  const aheadBehindBadge = document.createElement("span");
  aheadBehindBadge.className = "ports-badge";
  aheadBehindBadge.textContent = "↑0 ↓0";
  const statusNote = document.createElement("span");
  statusNote.className = "ports-status-note";
  left.append(heading, branchBadge, aheadBehindBadge, statusNote);

  const right = document.createElement("div");
  right.className = "ports-toolbar-group";
  right.append(
    makeToolbarBtn("Fetch", () => onSync("fetch")),
    makeToolbarBtn("Pull", () => onSync("pull")),
    makeToolbarBtn("Push", () => onSync("push")),
    makeToolbarBtn("Refresh", onRefresh),
  );
  toolbar.append(left, right);
  return { toolbar, branchBadge, aheadBehindBadge, statusNote };
}

export function buildGitCommitBox(onCommit: (message: string) => void): {
  element: HTMLElement;
  input: HTMLInputElement;
  button: HTMLButtonElement;
} {
  const box = document.createElement("div");
  box.className = "git-commit-box";

  const input = document.createElement("input");
  input.type = "text";
  input.className = "git-commit-input";
  input.placeholder = "Commit message (Ctrl+Enter)…";

  const button = document.createElement("button");
  button.type = "button";
  button.className = "ports-filter-btn git-commit-btn";
  button.textContent = "Commit";

  const submit = (): void => {
    const trimmed = input.value.trim();
    if (trimmed.length > 0) {
      onCommit(trimmed);
    }
  };
  button.addEventListener("click", submit);
  input.addEventListener("keydown", (event) => {
    if (event.key === "Enter" && (event.ctrlKey || event.metaKey)) {
      event.preventDefault();
      submit();
    }
  });

  box.append(input, button);
  return { element: box, input, button };
}

export function createGitFileRow(
  item: GitFileChangeDto,
  isSelected: boolean,
  onSelect: () => void,
  onToggleStage: () => void,
): HTMLElement {
  const row = document.createElement("div");
  row.className = "git-list-row";
  row.dataset.selected = String(isSelected);

  const code = document.createElement("span");
  code.className = "git-status-code";
  code.dataset.kind = item.isUntracked ? "untracked" : item.isStaged ? "staged" : "modified";
  code.textContent = item.code;

  const path = document.createElement("span");
  path.className = "git-row-label";
  path.title = item.path;
  path.textContent = item.path;

  const actionBtn = document.createElement("button");
  actionBtn.type = "button";
  actionBtn.className = "files-mini-btn";
  actionBtn.textContent = item.isStaged ? "−" : "+";
  actionBtn.title = item.isStaged ? "Unstage file" : "Stage file";
  actionBtn.addEventListener("click", (event) => {
    event.stopPropagation();
    onToggleStage();
  });

  row.addEventListener("click", onSelect);
  row.append(code, path, actionBtn);
  return row;
}

export function createGitBranchRow(
  branch: GitBranchItemDto,
  onCheckout: () => void,
): HTMLButtonElement {
  const row = document.createElement("button");
  row.type = "button";
  row.className = "git-branch-row";
  row.dataset.current = String(branch.isCurrent);

  const marker = document.createElement("span");
  marker.className = "git-branch-dot";
  marker.textContent = branch.isCurrent ? "●" : "○";

  const name = document.createElement("span");
  name.className = "git-row-label";
  name.textContent = branch.name;

  const hash = document.createElement("span");
  hash.className = "git-commit-hash";
  hash.textContent = branch.shortHash;

  row.append(marker, name, hash);
  if (!branch.isCurrent) {
    row.addEventListener("click", onCheckout);
  }
  return row;
}

export function createGitCommitRow(
  commit: GitCommitItemDto,
  isSelected: boolean,
  onSelect: () => void,
): HTMLButtonElement {
  const row = document.createElement("button");
  row.type = "button";
  row.className = "git-commit-row";
  row.dataset.selected = String(isSelected);

  const topLine = document.createElement("div");
  topLine.className = "git-commit-top";
  const subject = document.createElement("span");
  subject.className = "git-commit-subject";
  subject.textContent = commit.subject;
  topLine.appendChild(subject);

  if (commit.refs.length > 0) {
    const refTag = document.createElement("span");
    refTag.className = "git-ref-tag";
    refTag.textContent = commit.refs;
    topLine.appendChild(refTag);
  }

  const metaLine = document.createElement("div");
  metaLine.className = "git-commit-meta";
  const hash = document.createElement("span");
  hash.className = "git-commit-hash";
  hash.textContent = commit.shortHash;
  const info = document.createElement("span");
  info.textContent = `${commit.author} · ${commit.relativeDate}`;
  metaLine.append(hash, info);

  row.append(topLine, metaLine);
  row.addEventListener("click", onSelect);
  return row;
}

export function renderColorizedDiff(container: HTMLElement, diffText: string): void {
  container.replaceChildren();
  if (diffText.trim().length === 0) {
    const empty = document.createElement("div");
    empty.className = "files-preview-empty";
    empty.textContent = "No diff changes to display.";
    container.appendChild(empty);
    return;
  }

  const fragment = document.createDocumentFragment();
  for (const line of diffText.split("\n")) {
    const lineEl = document.createElement("div");
    lineEl.className = "git-diff-line";
    lineEl.dataset.kind = classifyDiffLine(line);
    lineEl.textContent = line.length > 0 ? line : " ";
    fragment.appendChild(lineEl);
  }
  container.appendChild(fragment);
}

function classifyDiffLine(line: string): string {
  if (line.startsWith("@@")) {
    return "hunk";
  }
  if (line.startsWith("diff --git") || line.startsWith("+++") || line.startsWith("---")) {
    return "header";
  }
  if (line.startsWith("+")) {
    return "add";
  }
  if (line.startsWith("-")) {
    return "del";
  }
  if (line.startsWith("commit ") || line.startsWith("Author:") || line.startsWith("Date:")) {
    return "meta";
  }
  return "ctx";
}

function makeToolbarBtn(label: string, onClick: () => void): HTMLButtonElement {
  const btn = document.createElement("button");
  btn.type = "button";
  btn.className = "ports-filter-btn";
  btn.textContent = label;
  btn.addEventListener("click", onClick);
  return btn;
}
