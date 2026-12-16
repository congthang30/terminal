import {
  PANE_ICONS,
  type PaneIconId,
  UI_ICONS,
  WATERMARK_ICONS,
  type WatermarkId,
} from "../assets/icons";
import type { PaneController } from "./pane";

const ICON_OPTIONS: readonly { id: PaneIconId; label: string }[] = [
  { id: "none", label: "None" },
  { id: "folder", label: "Folder" },
  { id: "file", label: "File" },
  { id: "terminal", label: "Terminal" },
  { id: "cpu", label: "CPU" },
  { id: "bot", label: "Agent" },
  { id: "sparkles", label: "Spark" },
];

const WATERMARK_OPTIONS: readonly { id: WatermarkId; label: string }[] = [
  { id: "none", label: "No watermark" },
  { id: "swirl", label: "Swirl" },
  { id: "terminal", label: "Terminal" },
];

export interface PaneHeaderControlCallbacks {
  readonly getTitle: () => string;
  readonly getIcon: () => PaneIconId;
  readonly getWatermark: () => WatermarkId;
  readonly onRename: (nextTitle: string) => void;
  readonly onIconChange: (nextIcon: PaneIconId) => void;
  readonly onWatermarkChange: (nextWatermark: WatermarkId) => void;
  readonly onClosePane: () => void;
}

export function buildPaneDom(
  icon: PaneIconId,
  title: string,
  watermark: WatermarkId,
): {
  headerElement: HTMLElement;
  iconElement: HTMLElement;
  titleElement: HTMLElement;
  bodyElement: HTMLElement;
  watermarkElement: HTMLElement;
  viewportElement: HTMLElement;
  preeditElement: HTMLElement;
  bannerElement: HTMLButtonElement;
} {
  const headerElement = document.createElement("div");
  headerElement.className = "pane-header";
  const iconElement = document.createElement("span");
  iconElement.className = "pane-header-icon";
  applyMarkupOrHide(iconElement, PANE_ICONS[icon]);
  const titleElement = document.createElement("span");
  titleElement.className = "pane-title";
  titleElement.textContent = title;
  headerElement.append(iconElement, titleElement);

  const bodyElement = document.createElement("div");
  bodyElement.className = "pane-body pane-body-terminal";
  const watermarkElement = document.createElement("div");
  watermarkElement.className = "pane-watermark";
  applyMarkupOrHide(watermarkElement, WATERMARK_ICONS[watermark]);
  const viewportElement = document.createElement("div");
  viewportElement.className = "pane-terminal-viewport";
  const preeditElement = document.createElement("div");
  preeditElement.className = "pane-ime-preedit";
  preeditElement.hidden = true;
  viewportElement.appendChild(preeditElement);
  const bannerElement = document.createElement("button");
  bannerElement.type = "button";
  bannerElement.className = "pane-exit-banner";
  bannerElement.hidden = true;
  bodyElement.append(watermarkElement, viewportElement, bannerElement);

  return {
    headerElement,
    iconElement,
    titleElement,
    bodyElement,
    watermarkElement,
    viewportElement,
    preeditElement,
    bannerElement,
  };
}

export function applyMarkupOrHide(element: HTMLElement, markup: string): void {
  element.innerHTML = markup;
  element.hidden = markup.length === 0;
}

export function attachPaneHeaderControls(
  pane: PaneController,
  callbacks: PaneHeaderControlCallbacks,
): void {
  const iconButton = document.createElement("button");
  iconButton.type = "button";
  iconButton.className = "pane-icon-trigger";
  iconButton.title = "Change icon or watermark";
  pane.headerElement.insertBefore(iconButton, pane.titleElement);
  iconButton.appendChild(pane.iconElement);

  const picker = buildIconWatermarkPicker(callbacks, () => {
    picker.hidden = true;
    pane.focus();
  });
  pane.element.appendChild(picker);

  iconButton.addEventListener("click", (event) => {
    event.stopPropagation();
    const willOpen = picker.hidden;
    picker.hidden = !willOpen;
    if (willOpen) {
      syncPickerActiveState(picker, callbacks.getIcon(), callbacks.getWatermark());
    }
  });

  document.addEventListener("mousedown", (event) => {
    if (picker.hidden) {
      return;
    }
    const target = event.target;
    if (target instanceof Node && !picker.contains(target) && !iconButton.contains(target)) {
      picker.hidden = true;
    }
  });

  pane.headerElement.addEventListener("dblclick", (event) => {
    const target = event.target;
    if (target instanceof Element && target.closest("button") !== null) {
      return;
    }
    event.stopPropagation();
    beginInlineRename(pane, callbacks.getTitle(), callbacks.onRename);
  });

  const closeButton = document.createElement("button");
  closeButton.type = "button";
  closeButton.className = "pane-close-btn";
  closeButton.title = "Close pane (Ctrl+Shift+W)";
  closeButton.setAttribute("aria-label", "Close pane");
  closeButton.innerHTML = UI_ICONS.close;
  closeButton.addEventListener("click", (event) => {
    event.stopPropagation();
    callbacks.onClosePane();
  });
  pane.headerElement.appendChild(closeButton);
}

function beginInlineRename(
  pane: PaneController,
  currentTitle: string,
  onRename: (nextTitle: string) => void,
): void {
  const input = document.createElement("input");
  input.type = "text";
  input.className = "pane-title-input";
  input.value = currentTitle;
  input.maxLength = 40;

  pane.titleElement.hidden = true;
  pane.headerElement.appendChild(input);
  input.focus();
  input.select();

  let isDone = false;
  const finish = (shouldSave: boolean): void => {
    if (isDone) {
      return;
    }
    isDone = true;
    const trimmed = input.value.trim();
    input.remove();
    pane.titleElement.hidden = false;
    if (shouldSave && trimmed !== currentTitle) {
      pane.setTitle(trimmed);
      onRename(trimmed);
    }
    pane.focus();
  };

  input.addEventListener("keydown", (event) => {
    if (event.key === "Enter") {
      event.preventDefault();
      finish(true);
    } else if (event.key === "Escape") {
      event.preventDefault();
      finish(false);
    }
  });
  input.addEventListener("blur", () => finish(true));
}

function buildIconWatermarkPicker(
  callbacks: PaneHeaderControlCallbacks,
  onDone: () => void,
): HTMLElement {
  const popover = document.createElement("div");
  popover.className = "popover-menu pane-icon-picker";
  popover.hidden = true;

  const iconRow = document.createElement("div");
  iconRow.className = "pane-picker-grid";
  for (const item of ICON_OPTIONS) {
    const button = document.createElement("button");
    button.type = "button";
    button.className = "popover-chip";
    button.dataset.iconId = item.id;
    button.title = item.label;
    const markup = PANE_ICONS[item.id];
    button.innerHTML = markup.length > 0 ? markup : "—";
    button.addEventListener("click", () => {
      callbacks.onIconChange(item.id);
      onDone();
    });
    iconRow.appendChild(button);
  }

  const watermarkRow = document.createElement("div");
  watermarkRow.className = "pane-picker-watermarks";
  for (const item of WATERMARK_OPTIONS) {
    const button = document.createElement("button");
    button.type = "button";
    button.className = "popover-item";
    button.dataset.watermarkId = item.id;
    const hasGraphic = WATERMARK_ICONS[item.id].length > 0;
    button.textContent = hasGraphic ? `Watermark: ${item.label}` : item.label;
    button.addEventListener("click", () => {
      callbacks.onWatermarkChange(item.id);
      onDone();
    });
    watermarkRow.appendChild(button);
  }

  popover.append(iconRow, watermarkRow);
  return popover;
}

function syncPickerActiveState(
  picker: HTMLElement,
  activeIcon: PaneIconId,
  activeWatermark: WatermarkId,
): void {
  const iconButtons = picker.querySelectorAll<HTMLButtonElement>("[data-icon-id]");
  for (const button of iconButtons) {
    button.dataset.active = String(button.dataset.iconId === activeIcon);
  }
  const wmButtons = picker.querySelectorAll<HTMLButtonElement>("[data-watermark-id]");
  for (const button of wmButtons) {
    button.dataset.active = String(button.dataset.watermarkId === activeWatermark);
  }
}
