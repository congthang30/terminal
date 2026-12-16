import {
  type GitCommitItemDto,
  type GitFileChangeDto,
  type GitOverviewDto,
  type GitSyncAction,
  gitCheckoutBranch,
  gitCommit,
  gitCommitDiff,
  gitFileDiff,
  gitOverview,
  gitStageToggle,
  gitSync,
  normalizeIpcError,
} from "../ipc";
import {
  buildGitCommitBox,
  buildGitToolbar,
  createGitBranchRow,
  createGitCommitRow,
  createGitFileRow,
  renderColorizedDiff,
} from "./git-dom";

type SelectedTarget =
  | { readonly kind: "file"; readonly item: GitFileChangeDto }
  | { readonly kind: "commit"; readonly item: GitCommitItemDto }
  | null;

export interface GitViewHandle {
  readonly element: HTMLElement;
  show: () => void;
  hide: () => void;
  setWorkspaceRoot: (nextRoot: string) => void;
}

export function createGitView(initialWorkspaceRoot: string): GitViewHandle {
  let workspaceRoot = initialWorkspaceRoot;
  let overview: GitOverviewDto | null = null;
  let selected: SelectedTarget = null;

  const container = document.createElement("section");
  container.className = "git-view";
  container.hidden = true;

  const { toolbar, branchBadge, aheadBehindBadge, statusNote } = buildGitToolbar(
    (action) => {
      void handleSync(action);
    },
    () => {
      void refreshOverview();
    },
  );

  const body = document.createElement("div");
  body.className = "git-body";

  const sidebar = document.createElement("aside");
  sidebar.className = "git-sidebar";

  const stagedSection = createPanelSection("Staged Changes");
  const unstagedSection = createPanelSection("Changes");
  const commitBox = buildGitCommitBox((message) => {
    void handleCommit(message);
  });
  const branchesSection = createPanelSection("Branches");
  const commitsSection = createPanelSection("Commit Graph · History");

  sidebar.append(
    stagedSection.element,
    unstagedSection.element,
    commitBox.element,
    branchesSection.element,
    commitsSection.element,
  );

  const diffPane = document.createElement("div");
  diffPane.className = "git-diff-pane";
  const diffHeader = document.createElement("div");
  diffHeader.className = "files-preview-bar";
  const diffTitle = document.createElement("span");
  diffTitle.className = "files-breadcrumb";
  diffTitle.textContent = "Select a changed file or commit to inspect diff";
  diffHeader.appendChild(diffTitle);

  const diffBody = document.createElement("div");
  diffBody.className = "git-diff-body";
  diffPane.append(diffHeader, diffBody);

  body.append(sidebar, diffPane);
  container.append(toolbar, body);

  const renderSidebar = (): void => {
    if (overview === null || !overview.isRepo) {
      branchBadge.textContent = "Not a git repo";
      aheadBehindBadge.textContent = "—";
      stagedSection.setCount(0);
      unstagedSection.setCount(0);
      branchesSection.setCount(0);
      commitsSection.setCount(0);
      diffTitle.textContent = `No Git repository found in ${workspaceRoot}`;
      diffBody.replaceChildren();
      return;
    }

    branchBadge.textContent = `⎇ ${overview.branch}`;
    const up = overview.upstream !== null ? `${overview.upstream} ` : "";
    aheadBehindBadge.textContent = `${up}↑${overview.ahead} ↓${overview.behind}`;

    stagedSection.setCount(overview.staged.length);
    stagedSection.list.replaceChildren(
      ...overview.staged.map((item) =>
        createGitFileRow(
          item,
          selected?.kind === "file" && selected.item.path === item.path && selected.item.isStaged,
          () => {
            void selectFileDiff(item);
          },
          () => {
            void toggleStage(item, false);
          },
        ),
      ),
    );

    unstagedSection.setCount(overview.unstaged.length);
    unstagedSection.list.replaceChildren(
      ...overview.unstaged.map((item) =>
        createGitFileRow(
          item,
          selected?.kind === "file" && selected.item.path === item.path && !selected.item.isStaged,
          () => {
            void selectFileDiff(item);
          },
          () => {
            void toggleStage(item, true);
          },
        ),
      ),
    );

    branchesSection.setCount(overview.branches.length);
    branchesSection.list.replaceChildren(
      ...overview.branches.map((branch) =>
        createGitBranchRow(branch, () => {
          void handleCheckout(branch.name);
        }),
      ),
    );

    commitsSection.setCount(overview.commits.length);
    commitsSection.list.replaceChildren(
      ...overview.commits.map((commit) =>
        createGitCommitRow(
          commit,
          selected?.kind === "commit" && selected.item.hash === commit.hash,
          () => {
            void selectCommitDiff(commit);
          },
        ),
      ),
    );
  };

  const selectFileDiff = async (item: GitFileChangeDto): Promise<void> => {
    selected = { kind: "file", item };
    renderSidebar();
    diffTitle.textContent = `${item.isStaged ? "[Staged] " : ""}${item.path}`;
    try {
      const diff = await gitFileDiff(workspaceRoot, item.path, item.isStaged, item.isUntracked);
      renderColorizedDiff(diffBody, diff);
    } catch (error) {
      statusNote.textContent = normalizeIpcError(error).message;
    }
  };

  const selectCommitDiff = async (commit: GitCommitItemDto): Promise<void> => {
    selected = { kind: "commit", item: commit };
    renderSidebar();
    diffTitle.textContent = `${commit.shortHash} · ${commit.subject}`;
    try {
      const diff = await gitCommitDiff(workspaceRoot, commit.hash);
      renderColorizedDiff(diffBody, diff);
    } catch (error) {
      statusNote.textContent = normalizeIpcError(error).message;
    }
  };

  const toggleStage = async (item: GitFileChangeDto, shouldStage: boolean): Promise<void> => {
    try {
      await gitStageToggle(workspaceRoot, item.path, shouldStage);
      statusNote.textContent = `${shouldStage ? "Staged" : "Unstaged"} ${item.path}`;
      await refreshOverview();
    } catch (error) {
      statusNote.textContent = normalizeIpcError(error).message;
    }
  };

  const handleCommit = async (message: string): Promise<void> => {
    try {
      const summary = await gitCommit(workspaceRoot, message);
      commitBox.input.value = "";
      statusNote.textContent = summary;
      await refreshOverview();
    } catch (error) {
      statusNote.textContent = normalizeIpcError(error).message;
    }
  };

  const handleCheckout = async (branch: string): Promise<void> => {
    try {
      await gitCheckoutBranch(workspaceRoot, branch);
      statusNote.textContent = `Switched to ${branch}`;
      await refreshOverview();
    } catch (error) {
      statusNote.textContent = normalizeIpcError(error).message;
    }
  };

  const handleSync = async (action: GitSyncAction): Promise<void> => {
    statusNote.textContent = `git ${action}…`;
    try {
      statusNote.textContent = await gitSync(workspaceRoot, action);
      await refreshOverview();
    } catch (error) {
      statusNote.textContent = normalizeIpcError(error).message;
    }
  };

  const refreshOverview = async (): Promise<void> => {
    try {
      overview = await gitOverview(workspaceRoot);
      renderSidebar();
      if (selected === null && overview.isRepo) {
        const firstChange = overview.unstaged[0] ?? overview.staged[0];
        if (firstChange !== undefined) {
          void selectFileDiff(firstChange);
        } else if (overview.commits[0] !== undefined) {
          void selectCommitDiff(overview.commits[0]);
        }
      }
    } catch (error) {
      statusNote.textContent = normalizeIpcError(error).message;
    }
  };

  return {
    element: container,
    show: () => {
      container.hidden = false;
      void refreshOverview();
    },
    hide: () => {
      container.hidden = true;
    },
    setWorkspaceRoot: (nextRoot: string) => {
      workspaceRoot = nextRoot;
      selected = null;
      if (!container.hidden) {
        void refreshOverview();
      }
    },
  };
}

function createPanelSection(title: string): {
  element: HTMLElement;
  list: HTMLElement;
  setCount: (count: number) => void;
} {
  const element = document.createElement("div");
  element.className = "git-section";
  const header = document.createElement("div");
  header.className = "git-section-header";
  const titleEl = document.createElement("span");
  titleEl.textContent = title;
  const countEl = document.createElement("span");
  countEl.className = "git-section-count";
  countEl.textContent = "0";
  header.append(titleEl, countEl);
  const list = document.createElement("div");
  list.className = "git-section-list";
  element.append(header, list);
  return {
    element,
    list,
    setCount: (count: number) => {
      countEl.textContent = String(count);
    },
  };
}
