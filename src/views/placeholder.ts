export interface PlaceholderViewHandle {
  readonly element: HTMLElement;
  show: (tabDigit: string, tabLabel: string) => void;
  hide: () => void;
}

export function createPlaceholderView(): PlaceholderViewHandle {
  const container = document.createElement("section");
  container.className = "placeholder-view";
  container.hidden = true;

  const card = document.createElement("div");
  card.className = "placeholder-card";

  const badge = document.createElement("span");
  badge.className = "placeholder-badge";

  const title = document.createElement("h2");
  title.className = "placeholder-title";

  const copy = document.createElement("p");
  copy.className = "placeholder-copy";
  copy.textContent =
    "Coming soon in M5+. Your Home terminal sessions stay running in the background — press Alt+1 to return.";

  card.append(badge, title, copy);
  container.appendChild(card);

  return {
    element: container,
    show: (tabDigit: string, tabLabel: string) => {
      badge.textContent = `Alt+${tabDigit}`;
      title.textContent = tabLabel;
      container.hidden = false;
    },
    hide: () => {
      container.hidden = true;
    },
  };
}
