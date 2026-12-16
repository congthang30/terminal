import { PANE_ICONS, type PaneIconId, WATERMARK_ICONS, type WatermarkId } from "../assets/icons";

interface StaticPaneSpec {
  readonly title: string;
  readonly icon: PaneIconId;
  readonly widthPercent: number;
  readonly isFocused: boolean;
  readonly watermark: WatermarkId;
  readonly previewHeading: string;
  readonly previewSubtitle: string;
  readonly previewHint: string;
}

const STATIC_PANES: readonly StaticPaneSpec[] = [
  {
    title: "Files",
    icon: "folder",
    widthPercent: 23,
    isFocused: false,
    watermark: "none",
    previewHeading: "Claude Code",
    previewSubtitle: "/run/media/congthang/Data/Terminal",
    previewHint: "> /clear",
  },
  {
    title: "Claude",
    icon: "file",
    widthPercent: 24,
    isFocused: true,
    watermark: "none",
    previewHeading: "Claude Code",
    previewSubtitle: "/run/media/congthang/Data/Terminal",
    previewHint: "> /clear",
  },
  {
    title: "Codex",
    icon: "terminal",
    widthPercent: 28,
    isFocused: false,
    watermark: "swirl",
    previewHeading: "OpenAI Codex",
    previewSubtitle: "/run/media/congthang/Data/Terminal",
    previewHint: "Permissions: Yolo mode",
  },
  {
    title: "GPU",
    icon: "none",
    widthPercent: 25,
    isFocused: false,
    watermark: "none",
    previewHeading: "Antigravity CLI",
    previewSubtitle: "/run/media/congthang/Data/Terminal",
    previewHint: "? for shortcuts",
  },
];

export function createStaticHomeView(): HTMLElement {
  const container = document.createElement("section");
  container.className = "home-view";

  STATIC_PANES.forEach((paneSpec, index) => {
    container.appendChild(createStaticPaneElement(paneSpec));
    if (index < STATIC_PANES.length - 1) {
      const nextSpec = STATIC_PANES[index + 1];
      const isSplitterActive = paneSpec.isFocused || Boolean(nextSpec?.isFocused);
      container.appendChild(createSplitterElement(isSplitterActive));
    }
  });

  return container;
}

function createStaticPaneElement(spec: StaticPaneSpec): HTMLElement {
  const pane = document.createElement("article");
  pane.className = "pane-slot";
  pane.dataset.focused = String(spec.isFocused);
  pane.style.flex = `${spec.widthPercent} 1 0%`;

  const header = document.createElement("div");
  header.className = "pane-header";

  const iconMarkup = PANE_ICONS[spec.icon];
  if (iconMarkup.length > 0) {
    const icon = document.createElement("span");
    icon.className = "pane-header-icon";
    icon.innerHTML = iconMarkup;
    header.appendChild(icon);
  }

  const title = document.createElement("span");
  title.textContent = spec.title;
  header.appendChild(title);

  const body = createStaticBody(spec);
  pane.append(header, body);
  return pane;
}

function createStaticBody(spec: StaticPaneSpec): HTMLElement {
  const body = document.createElement("div");
  body.className = "pane-body";

  const watermarkMarkup = WATERMARK_ICONS[spec.watermark];
  if (watermarkMarkup.length > 0) {
    const watermark = document.createElement("div");
    watermark.className = "pane-watermark";
    watermark.innerHTML = watermarkMarkup;
    body.appendChild(watermark);
  }

  const preview = document.createElement("div");
  preview.className = "pane-static-preview";

  const heading = document.createElement("div");
  heading.className = "pane-static-title";
  heading.textContent = spec.previewHeading;

  const subtitle = document.createElement("div");
  subtitle.textContent = spec.previewSubtitle;

  const hint = document.createElement("div");
  hint.className = "pane-static-accent";
  hint.textContent = spec.previewHint;

  preview.append(heading, subtitle, hint);
  body.appendChild(preview);
  return body;
}

function createSplitterElement(isActive: boolean): HTMLElement {
  const splitter = document.createElement("div");
  splitter.className = "pane-splitter";
  splitter.dataset.active = String(isActive);
  return splitter;
}
