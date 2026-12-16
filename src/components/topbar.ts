import avatarUrl from "../assets/avatar-placeholder.png";
import { UI_ICONS } from "../assets/icons";

export interface NavTabItem {
  readonly digit: string;
  readonly id: string;
  readonly label: string;
}

export const NAV_TABS: readonly NavTabItem[] = [
  { digit: "1", id: "home", label: "Home" },
  { digit: "2", id: "files", label: "Files" },
  { digit: "3", id: "git", label: "Git" },
  { digit: "4", id: "terminal", label: "Terminal" },
  { digit: "5", id: "monitor", label: "Monitor" },
  { digit: "6", id: "docker", label: "Docker" },
  { digit: "7", id: "ports", label: "Ports" },
  { digit: "8", id: "review", label: "Review" },
  { digit: "9", id: "agents", label: "Agents" },
  { digit: "0", id: "menu", label: "Menu" },
];

export interface TopbarOptions {
  readonly profileName: string;
  readonly appTitle: string;
  readonly activeViewId: string;
  readonly onSelectView: (viewId: string) => void;
  readonly onAddPane: () => void;
  readonly onToggleLayoutPicker: () => void;
  readonly onToggleProfileMenu?: () => void;
  readonly onOpenMenu: () => void;
  readonly onClose: () => void;
}

export interface TopbarHandle {
  readonly element: HTMLElement;
  readonly profileAnchor: HTMLElement;
  readonly actionsAnchor: HTMLElement;
  setActiveView: (viewId: string) => void;
  setProfileName: (name: string) => void;
  setAvatarSrc: (src: string) => void;
}

export function createTopbar(options: TopbarOptions): TopbarHandle {
  const header = document.createElement("header");
  header.className = "topbar";

  const { profileButton, profileLabel, profileAvatar } = createProfileButton(
    options.profileName,
    options.onToggleProfileMenu,
  );
  const divider = document.createElement("div");
  divider.className = "topbar-divider";

  const { centerElement, tabButtons } = createCenterSection(
    options.appTitle,
    options.activeViewId,
    options.onSelectView,
  );
  const actionsElement = createActionsSection(
    options.onAddPane,
    options.onToggleLayoutPicker,
    options.onOpenMenu,
    options.onClose,
  );

  header.append(profileButton, divider, centerElement, actionsElement);

  return {
    element: header,
    profileAnchor: profileButton,
    actionsAnchor: actionsElement,
    setActiveView: (viewId: string) => {
      for (const [id, button] of tabButtons) {
        button.dataset.active = String(id === viewId);
      }
    },
    setProfileName: (name: string) => {
      profileLabel.textContent = name;
      profileAvatar.alt = name;
    },
    setAvatarSrc: (src: string) => {
      profileAvatar.src = src;
    },
  };
}

function createProfileButton(
  profileName: string,
  onToggle?: () => void,
): {
  profileButton: HTMLButtonElement;
  profileLabel: HTMLSpanElement;
  profileAvatar: HTMLImageElement;
} {
  const button = document.createElement("button");
  button.type = "button";
  button.className = "profile-trigger";
  button.dataset.noDrag = "true";
  button.addEventListener("click", (event) => {
    event.stopPropagation();
    onToggle?.();
  });

  const avatar = document.createElement("img");
  avatar.className = "profile-avatar";
  avatar.src = avatarUrl;
  avatar.alt = profileName;

  const label = document.createElement("span");
  label.textContent = profileName;

  const chevron = document.createElement("span");
  chevron.className = "pane-header-icon";
  chevron.innerHTML = UI_ICONS.chevronDown;

  button.append(avatar, label, chevron);
  return { profileButton: button, profileLabel: label, profileAvatar: avatar };
}

function createCenterSection(
  appTitle: string,
  activeViewId: string,
  onSelectView: (viewId: string) => void,
): { centerElement: HTMLElement; tabButtons: Map<string, HTMLButtonElement> } {
  const centerElement = document.createElement("div");
  centerElement.className = "topbar-center";

  const title = document.createElement("div");
  title.className = "topbar-title";
  title.textContent = appTitle;

  const nav = document.createElement("nav");
  nav.className = "topbar-nav";
  nav.setAttribute("aria-label", "Primary views");

  const tabButtons = new Map<string, HTMLButtonElement>();
  for (const tab of NAV_TABS) {
    const button = document.createElement("button");
    button.type = "button";
    button.className = "nav-tab";
    button.dataset.noDrag = "true";
    button.dataset.active = String(tab.id === activeViewId);
    button.textContent = `${tab.digit} · ${tab.label}`;
    button.addEventListener("click", () => onSelectView(tab.id));
    tabButtons.set(tab.id, button);
    nav.appendChild(button);
  }

  centerElement.append(title, nav);
  return { centerElement, tabButtons };
}

function createActionsSection(
  onAddPane: () => void,
  onToggleLayoutPicker: () => void,
  onOpenMenu: () => void,
  onClose: () => void,
): HTMLElement {
  const actions = document.createElement("div");
  actions.className = "topbar-actions";

  const addPaneButton = createIconButton("New terminal pane (Ctrl+Shift+T)", UI_ICONS.plus);
  addPaneButton.addEventListener("click", (event) => {
    event.stopPropagation();
    onAddPane();
  });

  const layoutButton = createIconButton("Layout presets", UI_ICONS.layoutGrid);
  layoutButton.addEventListener("click", (event) => {
    event.stopPropagation();
    onToggleLayoutPicker();
  });

  const menuButton = createIconButton("Menu", UI_ICONS.menu);
  menuButton.addEventListener("click", onOpenMenu);

  const closeButton = createIconButton("Close window", UI_ICONS.close);
  closeButton.addEventListener("click", onClose);

  actions.append(addPaneButton, layoutButton, menuButton, closeButton);
  return actions;
}

function createIconButton(ariaLabel: string, iconMarkup: string): HTMLButtonElement {
  const button = document.createElement("button");
  button.type = "button";
  button.className = "icon-btn";
  button.dataset.noDrag = "true";
  button.title = ariaLabel;
  button.setAttribute("aria-label", ariaLabel);
  button.innerHTML = iconMarkup;
  return button;
}
