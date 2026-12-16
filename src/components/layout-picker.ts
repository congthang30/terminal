import type { LayoutPreset } from "../layout";

interface PresetOption {
  readonly id: LayoutPreset;
  readonly label: string;
}

const PRESET_OPTIONS: readonly PresetOption[] = [
  { id: "columns", label: "Columns" },
  { id: "grid-2x2", label: "2x2 Grid" },
  { id: "main-stack", label: "Main + Stack" },
  { id: "single", label: "Single" },
];

export interface LayoutPickerHandle {
  readonly element: HTMLElement;
  toggle: (activePreset: LayoutPreset) => void;
  close: () => void;
}

export function createLayoutPicker(onSelect: (preset: LayoutPreset) => void): LayoutPickerHandle {
  const popover = document.createElement("div");
  popover.className = "popover-menu layout-picker";
  popover.hidden = true;
  popover.dataset.noDrag = "true";

  const buttons = new Map<LayoutPreset, HTMLButtonElement>();
  for (const option of PRESET_OPTIONS) {
    const button = document.createElement("button");
    button.type = "button";
    button.className = "popover-item";
    button.textContent = option.label;
    button.addEventListener("click", () => {
      popover.hidden = true;
      onSelect(option.id);
    });
    buttons.set(option.id, button);
    popover.appendChild(button);
  }

  document.addEventListener("mousedown", (event) => {
    if (popover.hidden) {
      return;
    }
    const target = event.target;
    if (target instanceof Node && !popover.contains(target)) {
      popover.hidden = true;
    }
  });

  return {
    element: popover,
    toggle: (activePreset: LayoutPreset) => {
      const nextHidden = !popover.hidden;
      popover.hidden = nextHidden;
      if (!nextHidden) {
        for (const [id, button] of buttons) {
          button.dataset.active = String(id === activePreset);
        }
      }
    },
    close: () => {
      popover.hidden = true;
    },
  };
}
