import { PANE_ICONS, type PaneIconId, WATERMARK_ICONS, type WatermarkId } from "../assets/icons";
import { type AgentCliPresetDto, agentsListAvailable } from "../ipc";

export interface SelectedAgentLaunch {
  readonly title: string;
  readonly icon: PaneIconId;
  readonly watermark: WatermarkId;
  readonly startupCmd?: string;
}

export interface AgentPickerHandle {
  readonly element: HTMLElement;
  toggle: () => void;
  close: () => void;
}

export function createAgentPicker(
  onSelectAgent: (launch: SelectedAgentLaunch) => void,
): AgentPickerHandle {
  const popover = document.createElement("div");
  popover.className = "popover-menu agent-picker";
  popover.hidden = true;
  popover.dataset.noDrag = "true";

  const heading = document.createElement("div");
  heading.className = "agent-picker-title";
  heading.textContent = "Launch AI Agent CLI";

  const list = document.createElement("div");
  list.className = "agent-picker-list";
  popover.append(heading, list);

  document.addEventListener("mousedown", (event) => {
    if (popover.hidden) {
      return;
    }
    const target = event.target;
    if (target instanceof Node && !popover.contains(target)) {
      popover.hidden = true;
    }
  });

  const loadAndRender = async (): Promise<void> => {
    list.textContent = "Detecting CLIs…";
    try {
      const presets = await agentsListAvailable();
      renderPresetList(list, presets, (preset) => {
        popover.hidden = true;
        onSelectAgent({
          title: preset.command.length > 0 ? preset.name : "",
          icon: parseIcon(preset.icon),
          watermark: parseWatermark(preset.watermark),
          startupCmd: preset.command.length > 0 ? preset.command : undefined,
        });
      });
    } catch (error) {
      list.textContent = `Failed to load agents: ${String(error)}`;
    }
  };

  return {
    element: popover,
    toggle: () => {
      const willOpen = popover.hidden;
      popover.hidden = !willOpen;
      if (willOpen) {
        void loadAndRender();
      }
    },
    close: () => {
      popover.hidden = true;
    },
  };
}

function renderPresetList(
  listElement: HTMLElement,
  presets: readonly AgentCliPresetDto[],
  onPick: (preset: AgentCliPresetDto) => void,
): void {
  listElement.replaceChildren();
  for (const preset of presets) {
    const button = document.createElement("button");
    button.type = "button";
    button.className = "popover-item agent-picker-item";
    button.dataset.installed = String(preset.isInstalled);
    button.title = preset.resolvedPath ?? `${preset.command || "shell"} (not found in PATH)`;

    const iconWrap = document.createElement("span");
    iconWrap.className = "pane-header-icon";
    iconWrap.innerHTML = PANE_ICONS[parseIcon(preset.icon)];

    const textWrap = document.createElement("span");
    textWrap.className = "agent-picker-meta";
    const nameEl = document.createElement("span");
    nameEl.className = "agent-picker-name";
    nameEl.textContent = preset.name;
    const cmdEl = document.createElement("span");
    cmdEl.className = "agent-picker-cmd";
    cmdEl.textContent = preset.command.length > 0 ? preset.command : "$SHELL";
    textWrap.append(nameEl, cmdEl);

    const status = document.createElement("span");
    status.className = "agent-picker-badge";
    status.dataset.installed = String(preset.isInstalled);
    status.textContent = preset.isInstalled ? "Ready" : "Missing";

    button.append(iconWrap, textWrap, status);
    button.addEventListener("click", () => onPick(preset));
    listElement.appendChild(button);
  }
}

function parseIcon(raw: string): PaneIconId {
  return raw in PANE_ICONS ? (raw as PaneIconId) : "terminal";
}

function parseWatermark(raw: string): WatermarkId {
  return raw in WATERMARK_ICONS ? (raw as WatermarkId) : "none";
}
