import { THEME_PRESETS, type ThemeDefinition } from "../themes";

const SAMPLE_PREVIEW_TEXT = "The quick brown\nfox jumps over\nthe lazy dog";

export interface MenuViewHandle {
  readonly element: HTMLElement;
  show: () => void;
  hide: () => void;
  setActiveTheme: (themeId: string) => void;
}

export function createMenuView(
  initialThemeId: string,
  onSelectTheme: (themeId: string) => void,
): MenuViewHandle {
  let activeThemeId = initialThemeId;
  let searchQuery = "";

  const container = document.createElement("section");
  container.className = "menu-view";
  container.hidden = true;

  const header = document.createElement("div");
  header.className = "menu-header";

  const left = document.createElement("div");
  left.className = "menu-header-left";
  const heading = document.createElement("span");
  heading.className = "menu-heading";
  heading.textContent = "Appearance · Palette";
  const countBadge = document.createElement("span");
  countBadge.className = "ports-badge";
  countBadge.textContent = `${THEME_PRESETS.length} themes`;
  left.append(heading, countBadge);

  const searchInput = document.createElement("input");
  searchInput.type = "search";
  searchInput.className = "ports-search-input";
  searchInput.placeholder = "Filter themes…";
  searchInput.addEventListener("input", () => {
    searchQuery = searchInput.value.trim().toLowerCase();
    renderCards();
  });

  header.append(left, searchInput);

  const body = document.createElement("div");
  body.className = "menu-body";
  const grid = document.createElement("div");
  grid.className = "palette-grid";
  body.appendChild(grid);

  container.append(header, body);

  const renderCards = (): void => {
    grid.replaceChildren();
    const filtered = THEME_PRESETS.filter(
      (theme) => searchQuery.length === 0 || theme.name.toLowerCase().includes(searchQuery),
    );
    countBadge.textContent = `${filtered.length} / ${THEME_PRESETS.length} themes`;
    for (const theme of filtered) {
      grid.appendChild(
        createThemeCard(theme, theme.id === activeThemeId, () => {
          activeThemeId = theme.id;
          renderCards();
          onSelectTheme(theme.id);
        }),
      );
    }
  };

  renderCards();

  return {
    element: container,
    show: () => {
      container.hidden = false;
      renderCards();
    },
    hide: () => {
      container.hidden = true;
    },
    setActiveTheme: (themeId: string) => {
      activeThemeId = themeId;
      renderCards();
    },
  };
}

function createThemeCard(
  theme: ThemeDefinition,
  isActive: boolean,
  onClick: () => void,
): HTMLButtonElement {
  const card = document.createElement("button");
  card.type = "button";
  card.className = "palette-card";
  card.dataset.active = String(isActive);
  card.style.background = theme.bgWindow;
  card.style.borderColor = isActive ? theme.borderFocused : theme.borderUnfocused;

  const head = document.createElement("div");
  head.className = "palette-card-head";

  const name = document.createElement("span");
  name.className = "palette-card-name";
  name.textContent = theme.name;
  name.style.color = theme.textPrimary;

  const check = document.createElement("span");
  check.className = "palette-card-check";
  check.textContent = "✓";
  check.style.background = theme.accent;
  check.style.color = theme.bgWindow;

  head.append(name, check);

  const sample = document.createElement("div");
  sample.className = "palette-card-sample";
  sample.textContent = SAMPLE_PREVIEW_TEXT;
  sample.style.color = theme.textMuted;

  const swatches = document.createElement("div");
  swatches.className = "palette-swatches";
  const colors = [
    theme.ansi.red,
    theme.ansi.green,
    theme.ansi.yellow,
    theme.ansi.blue,
    theme.ansi.magenta,
    theme.ansi.cyan,
  ];
  for (const color of colors) {
    const pill = document.createElement("span");
    pill.className = "palette-swatch";
    pill.style.background = color;
    swatches.appendChild(pill);
  }

  card.append(head, sample, swatches);
  card.addEventListener("click", onClick);
  return card;
}
