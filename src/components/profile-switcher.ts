import type { WorkspaceProfile } from "../state";

export interface ProfileSwitcherHandle {
  readonly element: HTMLElement;
  toggle: (workspaces: readonly WorkspaceProfile[], activeName: string) => void;
  close: () => void;
}

export function createProfileSwitcher(
  onSelectWorkspace: (workspace: WorkspaceProfile) => void,
): ProfileSwitcherHandle {
  const dropdown = document.createElement("div");
  dropdown.className = "popover-menu profile-dropdown";
  dropdown.hidden = true;
  dropdown.dataset.noDrag = "true";

  document.addEventListener("mousedown", (event) => {
    if (dropdown.hidden) {
      return;
    }
    const target = event.target;
    if (target instanceof Node && !dropdown.contains(target)) {
      dropdown.hidden = true;
    }
  });

  return {
    element: dropdown,
    toggle: (workspaces, activeName) => {
      const nextHidden = !dropdown.hidden;
      dropdown.hidden = nextHidden;
      if (nextHidden) {
        return;
      }
      dropdown.replaceChildren();
      for (const workspace of workspaces) {
        const button = document.createElement("button");
        button.type = "button";
        button.className = "popover-item";
        button.dataset.active = String(workspace.name === activeName);
        button.textContent = `${workspace.name} — ${workspace.rootPath}`;
        button.addEventListener("click", () => {
          dropdown.hidden = true;
          onSelectWorkspace(workspace);
        });
        dropdown.appendChild(button);
      }
    },
    close: () => {
      dropdown.hidden = true;
    },
  };
}
